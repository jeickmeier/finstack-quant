//! Vega calculators for volatility sensitivity.
//!
//! Provides parallel and key-rate vega calculators for instruments with volatility surfaces.

use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::sensitivities::fd_greeks::GenericFdVega;
use finstack_quant_valuations_core::metrics::{
    MetricCalculator, MetricContext, MetricId, VOL_POINTS_PER_ABSOLUTE_VOL,
    clone_with_crn_seed_if_supported, min_grid_vol, volatility_override,
};

/// Key-rate vega calculator: bumps individual `(expiry, strike)` points.
///
/// Calculates volatility sensitivity at individual points on the volatility surface
/// by bumping each `(expiry, strike)` combination and measuring the present value change.
/// Stores each cell as a 3-part composite key
/// `bucketed_vega::<surface>::<expiry>::<strike>`.
#[derive(Default)]
pub struct KeyRateVega {
    expiries: Vec<f64>,
    strikes: Vec<f64>,
}

impl KeyRateVega {
    /// Create a key-rate vega calculator with custom buckets.
    ///
    /// # Arguments
    ///
    /// * `expiries` - Strictly increasing actual source expiries in years; empty selects every source expiry.
    /// * `strikes` - Strictly increasing actual source strikes; empty selects every source strike.
    #[cfg(test)]
    pub(crate) fn new(expiries: Vec<f64>, strikes: Vec<f64>) -> Self {
        Self { expiries, strikes }
    }
}

impl MetricCalculator for KeyRateVega {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let defaults = bump_config::resolve(context)?;

        let vol_surface_ids = {
            let instrument = context.instrument.as_ref();
            let dependencies = instrument.market_dependencies()?;
            let ids = if volatility_override(instrument).is_some() {
                Vec::new()
            } else {
                dependencies.grid_vol_surface_ids(&context.curves)?
            };
            if ids.is_empty() && volatility_override(instrument).is_none() {
                return Err(finstack_quant_core::Error::Validation(
                    "vega requires a vol surface dependency or a volatility override".to_string(),
                ));
            }
            ids
        };

        let target_total = if let Some(existing) = context.computed.get(&MetricId::Vega) {
            *existing
        } else {
            GenericFdVega.calculate(context)?
        };

        let curves = std::sync::Arc::clone(&context.curves);
        let base_ctx = curves.as_ref();
        let vol_surfaces = vol_surface_ids
            .iter()
            .map(|vol_surface_id| {
                Ok((
                    vol_surface_id.clone(),
                    base_ctx.get_surface(vol_surface_id.as_str())?,
                ))
            })
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;

        let as_of = context.as_of;
        let bump_fraction = defaults.vol_bump_decimal;
        let seeded_instrument = clone_with_crn_seed_if_supported(context.instrument.as_ref());
        let instrument = seeded_instrument.as_ref();

        let grids = vol_surfaces
            .iter()
            .map(|(id, surface)| {
                Ok((
                    id,
                    surface,
                    source_grid(&self.expiries, surface.expiries(), "expiry")?,
                    source_grid(&self.strikes, surface.secondary_values(), "strike")?,
                ))
            })
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
        // A union of source strikes lets a single structured matrix retain
        // heterogeneous grids; cells absent from a surface carry zero exposure.
        let mut columns: Vec<f64> = grids
            .iter()
            .flat_map(|(_, _, _, strikes)| strikes.iter().copied())
            .collect();
        columns.sort_by(f64::total_cmp);
        columns.dedup_by(|a, b| a.total_cmp(b).is_eq());
        let mut grid_one_sided = Vec::with_capacity(grids.len());
        for (_, surface, _, _) in &grids {
            grid_one_sided.push(min_grid_vol(surface)?.is_some_and(|vol| vol <= bump_fraction));
        }
        let (raw_matrix, raw_total, row_keys) = context.with_market_scratch(|ctx, scratch| {
            let mut matrix = Vec::new();
            let mut total = NeumaierAccumulator::new();
            let mut row_keys = Vec::new();
            let base_raw = ctx.reprice_instrument_raw(instrument, base_ctx, as_of)?;
            for ((id, _, expiries, strikes), one_sided) in grids.iter().zip(grid_one_sided) {
                for &expiry in expiries {
                    let mut row = vec![0.0; columns.len()];
                    for &strike in strikes {
                        let column = columns
                            .binary_search_by(|value| value.total_cmp(&strike))
                            .map_err(|_| {
                                finstack_quant_core::Error::Internal(
                                    "source strike missing from vega matrix".into(),
                                )
                            })?;
                        let token = scratch.apply_surface_point_absolute_bump_in_place(
                            id.as_str(),
                            expiry,
                            strike,
                            bump_fraction,
                        )?;
                        let up = ctx.reprice_instrument_raw(instrument, scratch, as_of);
                        scratch.revert_scratch_bump(token)?;
                        let up = up?;
                        let vega = if one_sided {
                            (up - base_raw) / (bump_fraction * VOL_POINTS_PER_ABSOLUTE_VOL)
                        } else {
                            let token = scratch.apply_surface_point_absolute_bump_in_place(
                                id.as_str(),
                                expiry,
                                strike,
                                -bump_fraction,
                            )?;
                            let down = ctx.reprice_instrument_raw(instrument, scratch, as_of);
                            scratch.revert_scratch_bump(token)?;
                            (up - down?) / (2.0 * bump_fraction * VOL_POINTS_PER_ABSOLUTE_VOL)
                        };
                        row[column] = vega;
                        total.add(vega)?;
                    }
                    row_keys.push((id.as_str().to_string(), format!("{expiry}y")));
                    matrix.push(row);
                }
            }
            Ok((matrix, total.get_total()?, row_keys))
        })?;

        let residual = target_total - raw_total;
        context
            .computed
            .insert(MetricId::BucketedVegaResidual, residual);
        if residual.abs() > 0.10 * target_total.abs().max(f64::EPSILON) {
            tracing::warn!(
                raw_bucket_total = raw_total,
                parallel_vega = target_total,
                uncovered_residual = residual,
                "point-bump bucketed vega does not span the parallel surface bump"
            );
        }

        let col_labels: Vec<String> = columns.iter().map(ToString::to_string).collect();
        for ((surface_id, expiry_label), row) in row_keys.iter().zip(raw_matrix.iter()) {
            for (col_label, &value) in col_labels.iter().zip(row.iter()) {
                let key = MetricId::composite(
                    &MetricId::BucketedVega,
                    &[
                        surface_id.as_str(),
                        expiry_label.as_str(),
                        col_label.as_str(),
                    ],
                );
                context.computed.insert(key, value);
            }
        }

        Ok(raw_total)
    }

    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::Vega]
    }
}

/// Custom coordinates must identify actual nodes, never nearest-node aliases.
fn source_grid(
    requested: &[f64],
    source: &[f64],
    axis: &str,
) -> finstack_quant_core::Result<Vec<f64>> {
    if requested.is_empty() {
        return Ok(source.to_vec());
    }
    if requested
        .iter()
        .any(|value| !value.is_finite() || !source.contains(value))
        || requested.windows(2).any(|pair| pair[0] >= pair[1])
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "vega {axis} coordinates must be unique increasing actual surface nodes"
        )));
    }
    Ok(requested.to_vec())
}

#[cfg(test)]
mod tests {
    use super::KeyRateVega;
    use crate::{equity_future::EquityFuture, equity_option::EquityOption};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::{
        context::MarketContext,
        scalars::MarketScalar,
        surfaces::{VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis},
        term_structures::DiscountCurve,
    };
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
    use std::sync::Arc;
    use time::macros::date;

    fn one_node_surface() -> VolSurface {
        VolSurface::builder("EQ-VOL")
            .expiry_clock(
                finstack_quant_valuations_test_support::volatility::act365f_clock(date!(
                    2025 - 01 - 01
                )),
            )
            .expiries(&[1.0])
            .secondary_values(&[100.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.20])
            .build()
            .expect("surface")
    }

    fn call_context(surface: VolSurface) -> MetricContext {
        let as_of = date!(2025 - 01 - 01);
        let option = EquityOption::european(crate::equity_option::EquityOptionParams {
            id: "VEGA".into(),
            ticker: "EQ".into(),
            strike: 100.0,
            expiry: date!(2026 - 01 - 01),
            quantity: 1.0,
            currency: Currency::USD,
            option_type: OptionType::Call,
            discount_curve_id: "USD-OIS".into(),
        })
        .expect("call");
        let market = MarketContext::new()
            .insert(DiscountCurve::flat("USD-OIS", as_of, 0.0, DayCount::Act365F).expect("curve"))
            .expect("discount market")
            .insert_surface(surface)
            .insert_price("EQ-SPOT", MarketScalar::unitless(100.0).expect("spot"));
        let base = option.value(&market, as_of).expect("call value");
        MetricContext::new(
            Arc::new(option),
            Arc::new(market),
            as_of,
            base,
            MetricContext::default_config(),
        )
    }

    #[test]
    fn grid_and_flat_surfaces_each_have_one_bucket_holding_the_whole_vega() {
        let flat = VolSurface::flat(
            "EQ-VOL",
            0.20,
            VolSurfaceAxis::Strike,
            VolQuoteType::BlackLognormal,
        )
        .expect("flat surface")
        .with_expiry_clock(
            finstack_quant_valuations_test_support::volatility::act365f_clock(date!(
                2025 - 01 - 01
            )),
        );
        for (surface, strike) in [(one_node_surface(), "100"), (flat, "1")] {
            let mut context = call_context(surface);
            let total = KeyRateVega::default()
                .calculate(&mut context)
                .expect("key-rate vega");
            let bucket = MetricId::composite(&MetricId::BucketedVega, &["EQ-VOL", "1y", strike]);
            // QuantLib 1.43 BlackCalculator, USD per vol point over [19%,21%].
            // The 1e-9 tolerance covers rounding of the differenced premiums.
            assert!((total - 0.39695091005383576).abs() < 1e-9, "total {total}");
            assert!((context.computed[&bucket] - 0.39695091005383576).abs() < 1e-9);
            assert_eq!(
                context
                    .computed
                    .keys()
                    .filter(|k| k.decode_components(&MetricId::BucketedVega).is_some())
                    .count(),
                1
            );
            assert!(context.computed[&MetricId::BucketedVegaResidual].abs() < 1e-9);
        }
    }

    #[test]
    fn production_risk_custom_vega_rejects_duplicate_source_nodes() {
        let mut context = call_context(one_node_surface());
        let error = KeyRateVega::new(vec![1.0, 1.0], vec![100.0])
            .calculate(&mut context)
            .expect_err("duplicate expiry");
        assert!(
            error
                .to_string()
                .contains("unique increasing actual surface nodes")
        );
    }

    #[test]
    fn key_rate_vega_includes_every_present_unique_surface() {
        let future = EquityFuture::example().expect("quanto future");
        let as_of = date!(2025 - 12 - 21);
        let market = MarketContext::new()
            .insert(
                DiscountCurve::flat("USD-OIS", as_of, 0.0, DayCount::Act365F).expect("USD curve"),
            )
            .expect("USD market")
            .insert(
                DiscountCurve::flat("EUR-OIS", as_of, 0.0, DayCount::Act365F).expect("EUR curve"),
            )
            .expect("EUR market")
            .insert_price("SX5E-SPOT", MarketScalar::unitless(5200.0).expect("index"))
            .insert_price("SX5E-DIV", MarketScalar::unitless(0.0).expect("yield"))
            .insert_price("EURUSD-SPOT", MarketScalar::unitless(1.1).expect("FX"))
            .insert_surface(
                VolSurface::flat(
                    "SX5E-VOL",
                    0.20,
                    VolSurfaceAxis::Strike,
                    VolQuoteType::BlackLognormal,
                )
                .expect("equity vol"),
            )
            .insert_surface(
                VolSurface::flat(
                    "EURUSD-VOL",
                    0.30,
                    VolSurfaceAxis::Strike,
                    VolQuoteType::BlackLognormal,
                )
                .expect("FX vol"),
            );
        let base = future.value(&market, as_of).expect("future");
        let mut context = MetricContext::new(
            Arc::new(future),
            Arc::new(market),
            as_of,
            base,
            MetricContext::default_config(),
        );
        let total = KeyRateVega::default()
            .calculate(&mut context)
            .expect("key-rate vega");
        // Offline quanto forward S exp(-rho*sigma_eq*sigma_fx*T), rho=-0.25,
        // one year, USD 50 per point. Key rates bump each surface separately
        // by one vol point. Parallel vega moves the primary equity surface
        // alone, so its residual excludes the FX sensitivity.
        let eq = MetricId::composite(&MetricId::BucketedVega, &["SX5E-VOL", "1y", "1"]);
        let fx = MetricId::composite(&MetricId::BucketedVega, &["EURUSD-VOL", "1y", "1"]);
        assert!((context.computed[&eq] - 197.94706615757605).abs() < 1e-9);
        assert!((context.computed[&fx] - 131.9647038985977).abs() < 1e-9);
        assert!((total - 329.91177005617374).abs() < 1e-9);
        let residual = context.computed[&MetricId::BucketedVegaResidual];
        assert!(
            (residual - (-131.96470389857264)).abs() < 1e-9,
            "residual {residual}"
        );
    }
}
