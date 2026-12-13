//! Central-difference factor sensitivity engine.
//!
use super::credit::shift_credit_curves;
use super::traits::{FactorRepricingPlan, factor_bump, mapping_bumps_fx};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::{
    BumpMode, BumpSpec, BumpType, BumpUnits, MarketBump, MarketDataTarget,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, InputError, Result};
use finstack_quant_factor::{BumpSizeConfig, FactorDefinition, MarketMapping, SensitivityMatrix};
use finstack_quant_valuations::instruments::Instrument;

/// Finite-difference sensitivity engine using central bumps around the base market.
#[derive(Debug, Clone)]
pub struct DeltaBasedEngine {
    bump_config: BumpSizeConfig,
}

impl DeltaBasedEngine {
    /// Create a new delta-based engine with the provided bump configuration.
    ///
    /// # Arguments
    ///
    /// * `bump_config` - Factor-specific central-bump sizes in each factor's
    ///   canonical basis-point or percent convention.
    #[must_use]
    pub fn new(bump_config: BumpSizeConfig) -> Self {
        Self { bump_config }
    }

    fn compute_factor_column(
        bump_config: &BumpSizeConfig,
        positions: &[(String, &dyn Instrument, f64)],
        affected_positions: &[bool],
        factor: &FactorDefinition,
        market: &MarketContext,
        as_of: Date,
        base_currency: Currency,
    ) -> Result<Vec<f64>> {
        let (bump_size, bump_units) = factor_bump(bump_config, factor)?;

        let up_market =
            bump_factor_market(market, &factor.market_mapping, bump_size, bump_units, as_of)?;
        let down_market = bump_factor_market(
            market,
            &factor.market_mapping,
            -bump_size,
            bump_units,
            as_of,
        )?;

        let reconvert_all = mapping_bumps_fx(&factor.market_mapping);
        positions
            .iter()
            .zip(affected_positions)
            .map(|((position_id, instrument, weight), affected)| {
                if !affected && !reconvert_all {
                    return Ok(0.0);
                }
                let pv_up = crate::fx::raw_pv_in_base(*instrument, &up_market, as_of, base_currency)?;
                let pv_down = crate::fx::raw_pv_in_base(*instrument, &down_market, as_of, base_currency)?;
                if !pv_up.is_finite() || !pv_down.is_finite() {
                    return Err(Error::Validation(format!(
                        "minor 15: non-finite bumped PV for position '{position_id}' on factor '{}' (up = {pv_up}, down = {pv_down})",
                        factor.id.as_str()
                    )));
                }
                let delta = (pv_up - pv_down) / (2.0 * bump_size) * *weight;
                if !delta.is_finite() {
                    return Err(Error::Validation(format!(
                        "non-finite weighted sensitivity for position '{position_id}' on factor '{}' ({delta}); check the position weight and bumped PV difference",
                        factor.id.as_str()
                    )));
                }
                Ok(delta)
            })
            .collect()
    }
}

/// The market after a factor shock of `bump_size` (in `bump_units`) along
/// `mapping`.
///
/// Hazard curves named by a `CurveParallel` mapping move by par spread: their
/// CDS quotes are shocked by `bump_size` basis points and the curve is
/// re-solved ([`shift_credit_curves`]), so every credit "1bp" is a par-spread
/// bp. Every other target takes the [`mapping_to_market_bumps`] shock.
///
/// # Arguments
///
/// * `market` - Base market to shock; not modified.
/// * `mapping` - Factor-to-market mapping selecting the targets.
/// * `bump_size` - Signed shock magnitude in `bump_units`; par-spread basis
///   points for hazard curves.
/// * `bump_units` - Unit of `bump_size`; hazard curves require `RateBp`.
/// * `as_of` - Valuation date attached to dated market bumps.
///
/// # Errors
///
/// Fails when a mapped hazard curve has no calibration recipe (naming it) or
/// is bumped in units other than basis points, and propagates
/// [`mapping_to_market_bumps`] and market-bump failures.
pub(crate) fn bump_factor_market(
    market: &MarketContext,
    mapping: &MarketMapping,
    bump_size: f64,
    bump_units: BumpUnits,
    as_of: Date,
) -> Result<MarketContext> {
    let MarketMapping::CurveParallel { curve_ids, units } = mapping else {
        return market.bump(mapping_to_market_bumps(
            market, mapping, bump_size, bump_units, as_of,
        )?);
    };
    let mut hazard = Vec::new();
    let mut other = Vec::new();
    for id in curve_ids {
        if matches!(market.curve_target(id)?, MarketDataTarget::HazardCurve(_)) {
            hazard.push((id.clone(), 1.0));
        } else {
            other.push(id.clone());
        }
    }
    if hazard.is_empty() {
        return market.bump(mapping_to_market_bumps(
            market, mapping, bump_size, bump_units, as_of,
        )?);
    }
    if *units != BumpUnits::RateBp || bump_units != BumpUnits::RateBp {
        return Err(Error::Validation(format!(
            "hazard curves move by CDS par-spread basis points; the mapping declares \
             {units:?} and the factor bumps in {bump_units:?}"
        )));
    }
    let shifted = shift_credit_curves(market, &hazard, bump_size)?;
    if other.is_empty() {
        return Ok(shifted);
    }
    let rest = MarketMapping::CurveParallel {
        curve_ids: other,
        units: *units,
    };
    shifted.bump(mapping_to_market_bumps(
        &shifted, &rest, bump_size, bump_units, as_of,
    )?)
}

/// Hazard curves move by par spread through [`bump_factor_market`]; a raw
/// intensity bump would be a second, undocumented "credit bp".
fn reject_hazard_target(target: &MarketDataTarget) -> Result<()> {
    match target {
        MarketDataTarget::HazardCurve(id) => Err(Error::Validation(format!(
            "hazard curve '{id}' takes parallel par-spread bumps only \
             (MarketMapping::CurveParallel); a bucketed or intensity bump has no \
             par-spread meaning"
        ))),
        _ => Ok(()),
    }
}

/// Convert a `MarketMapping` into concrete `MarketBump`s that can be applied
/// to a market.
///
/// Hazard curves are not bumped here: [`bump_factor_market`] moves them by
/// par spread. A hazard curve reaching this function (a `CurveBucketed`
/// mapping, or a direct caller) is rejected rather than bumped in intensity.
///
/// `bump_size` is the magnitude and `bump_units` its core [`BumpUnits`]
/// (`RateBp`, `Percent`, `Fraction` or `Factor`); the factor engines pass the
/// factor type's canonical unit ([`FactorType::bump_units`]). Making the unit
/// explicit prevents silent 100× errors where a rates-bp magnitude is fed into
/// the `EquitySpot` branch (which applies a fractional multiplier), or vice
/// versa.
///
/// Branches that carry their own `BumpUnits` (`CurveParallel`, `VolShift`)
/// require `bump_units` to equal the mapping's declared units, and
/// `CurveBucketed` requires `RateBp`; mismatches are rejected with
/// [`Error::Validation`] so the disagreement surfaces at bump construction
/// rather than propagating a silently mis-scaled shock.
///
/// Price curves use a multiplicative percent shock (`5` moves `80` to `84`).
/// `EquitySpot`, `FxRate`, and `VolShift` reduce the additive magnitude to a
/// fraction (`RateBp` ÷ 10 000, `Percent` ÷ 100, `Fraction` as is) before
/// applying the multiplier / FX percent / native `BumpUnits::Fraction`
/// surface vol delta.
///
/// [`FactorType::bump_units`]: finstack_quant_factor::FactorType::bump_units
///
/// # Errors
///
/// Returns [`Error::Validation`] if `bump_units` conflicts with a curve/vol
/// mapping's declared units, if a bucketed curve is not bumped in basis
/// points, or if `Factor` units reach a spot/FX mapping. Invalid bump
/// specifications produced by the underlying market types are also propagated.
///
/// # Arguments
///
/// * `market` - Market context used to resolve canonical curve, scalar, and series target variants.
/// * `mapping` - Mapping specification from factor definition to market identifiers.
/// * `bump_size` - Requested bump magnitude expressed in `bump_units`.
/// * `bump_units` - Unit of `bump_size`; it must equal the units declared by
///   curve or volatility mappings.
/// * `as_of` - Valuation date attached to generated dated market bumps.
pub(crate) fn mapping_to_market_bumps(
    market: &MarketContext,
    mapping: &MarketMapping,
    bump_size: f64,
    bump_units: BumpUnits,
    as_of: Date,
) -> Result<Vec<MarketBump>> {
    let require_units = |mapping_units: BumpUnits| -> Result<()> {
        if bump_units == mapping_units {
            Ok(())
        } else {
            Err(Error::Validation(format!(
                "factor bump units {bump_units:?} incompatible with MarketMapping units {mapping_units:?}"
            )))
        }
    };
    let additive_fraction = || -> Result<f64> {
        BumpSpec {
            mode: BumpMode::Additive,
            units: bump_units,
            value: bump_size,
            bump_type: BumpType::Parallel,
        }
        .resolve_standard_values()
        .map(|(fraction, _)| fraction)
        .ok_or_else(|| {
            Error::Validation(format!(
                "factor bump units {bump_units:?} cannot express an additive fractional shift"
            ))
        })
    };

    match mapping {
        MarketMapping::CurveParallel { curve_ids, units } => {
            require_units(*units)?;
            let spec = BumpSpec {
                mode: BumpMode::Additive,
                units: *units,
                value: bump_size,
                bump_type: BumpType::Parallel,
            };
            curve_ids
                .iter()
                .map(|id| {
                    let target = market.curve_target(id)?;
                    reject_hazard_target(&target)?;
                    // The factor magnitude has declared reporting units. Correlation
                    // sources accept changes only in their native decimal fraction.
                    let native = if matches!(target, MarketDataTarget::PriceCurve(_)) {
                        require_units(BumpUnits::Percent)?;
                        BumpSpec {
                            mode: BumpMode::Multiplicative,
                            ..spec
                        }
                    } else if matches!(target, MarketDataTarget::BaseCorrelation(_)) {
                        let fraction = additive_fraction()?;
                        if bump_size != 0.0 && fraction == 0.0 {
                            return Err(Error::Validation(
                                "correlation factor bump underflow".into(),
                            ));
                        }
                        BumpSpec {
                            units: BumpUnits::Fraction,
                            value: fraction,
                            ..spec
                        }
                    } else {
                        spec
                    };
                    Ok(target.into_bump(native))
                })
                .collect()
        }
        MarketMapping::CurveBucketed {
            curve_id,
            tenor_weights,
        } => {
            // Bucketed bumps are always bp-scaled per
            // `BumpSpec::triangular_key_rate_bucket_bp`.
            if bump_units != BumpUnits::RateBp {
                return Err(Error::Validation(format!(
                    "MarketMapping::CurveBucketed requires RateBp bump units, got {bump_units:?}"
                )));
            }
            let target = market.curve_target(curve_id)?;
            reject_hazard_target(&target)?;
            Ok(tenor_weights
                .iter()
                .enumerate()
                .map(|(idx, &(target_bucket, weight))| {
                    // Use half-triangle wings (prev = None / next = None) at
                    // the first and last buckets so the bump-set partitions
                    // unity across the full curve and `Σ bucketed_dv01`
                    // matches the parallel bump. A finite `prev = 0.0` at
                    // the first bucket would produce a rising triangle from
                    // t=0 and understate short-end sensitivity.
                    let scaled_bp = bump_size * weight;
                    let spec = BumpSpec::triangular_key_rate_bucket_bp(
                        idx.checked_sub(1).map(|prev| tenor_weights[prev].0),
                        target_bucket,
                        tenor_weights.get(idx + 1).map(|&(next, _)| next),
                        scaled_bp,
                    );
                    target.clone().into_bump(spec)
                })
                .collect())
        }
        MarketMapping::EquitySpot { tickers } => {
            // Equity spot expects a *multiplicative* shock: reduce the
            // additive magnitude to a fraction, then wrap as `1.0 + fraction`.
            let fraction = additive_fraction()?;
            let spec = BumpSpec::multiplier(1.0 + fraction);
            tickers
                .iter()
                .map(|ticker| {
                    if let Ok(scalar) = market.get_price(ticker.as_str()) {
                        if scalar.is_price() {
                            Ok(MarketBump::PriceScalar {
                                id: CurveId::new(ticker),
                                spec,
                            })
                        } else {
                            Ok(MarketBump::UnitlessScalar {
                                id: CurveId::new(ticker),
                                spec,
                            })
                        }
                    } else if market.get_series(ticker.as_str()).is_ok() {
                        Ok(MarketBump::Series {
                            id: CurveId::new(ticker),
                            spec,
                        })
                    } else {
                        Err(Error::Input(InputError::NotFound { id: ticker.clone() }))
                    }
                })
                .collect()
        }
        MarketMapping::FxRate { pair } => {
            // `MarketBump::FxPct::pct` is a *percent* scalar, so convert
            // the additive magnitude to percent (fraction × 100).
            let pct = additive_fraction()? * 100.0;
            Ok(vec![MarketBump::FxPct {
                base: pair.0,
                quote: pair.1,
                pct,
                as_of,
                policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            }])
        }
        MarketMapping::VolShift {
            vol_surface_ids,
            units,
        } => {
            require_units(*units)?;
            let delta = additive_fraction()?;
            Ok(vol_surface_ids
                .iter()
                .map(|vol_surface_id| MarketBump::VolSurface {
                    id: CurveId::new(vol_surface_id),
                    spec: BumpSpec {
                        mode: BumpMode::Additive,
                        units: BumpUnits::Fraction,
                        value: delta,
                        bump_type: BumpType::Parallel,
                    },
                })
                .collect())
        }
    }
}

impl DeltaBasedEngine {
    /// Compute a sensitivity matrix for `positions` against `factors` using two
    /// central endpoint prices per affected position.
    ///
    /// Each cell is a central difference of **base-currency** PVs:
    /// `(PV_up_base − PV_down_base) / (2h) * weight`. Native PVs are converted
    /// with the portfolio spot FX helper on the **bumped** market at `as_of`.
    /// When the caller wraps a [`crate::Portfolio`], `weight` is
    /// [`crate::position::Position::scale_factor`].
    ///
    /// # Arguments
    ///
    /// * `positions` - Ordered `(id, instrument, weight)` rows; weights are finite,
    ///   signed instrument-unit multipliers applied to the unscaled central delta.
    /// * `factors` - Ordered factor definitions selecting the market inputs to bump.
    /// * `market` - Base market snapshot used to construct both endpoint markets.
    /// * `as_of` - Valuation date for instrument pricing and spot FX lookup.
    /// * `base_currency` - Reporting currency for all converted endpoint PVs.
    ///
    /// # Errors
    ///
    /// Rejects non-finite weights, endpoint PVs, and final weighted sensitivities,
    /// and invalid bump sizes. Propagates pricing, market-bump, and FX failures.
    pub fn compute_sensitivities(
        &self,
        positions: &[(String, &dyn Instrument, f64)],
        factors: &[FactorDefinition],
        market: &MarketContext,
        as_of: Date,
        base_currency: Currency,
    ) -> Result<SensitivityMatrix> {
        validate_position_weights(positions)?;
        let position_ids = positions.iter().map(|(id, _, _)| id.clone()).collect();
        let factor_ids = factors.iter().map(|factor| factor.id.clone()).collect();
        let mut matrix = SensitivityMatrix::zeros(position_ids, factor_ids);
        let repricing_plan = FactorRepricingPlan::build(positions, factors, market);

        let compute_column = |(factor_index, factor): (usize, &FactorDefinition)| {
            DeltaBasedEngine::compute_factor_column(
                &self.bump_config,
                positions,
                repricing_plan.affected(factor_index),
                factor,
                market,
                as_of,
                base_currency,
            )
        };

        let columns = finstack_quant_core::parallel::try_map_ordered(0..factors.len(), |index| {
            compute_column((index, &factors[index]))
        })?;

        for (factor_idx, column) in columns.iter().enumerate() {
            for (position_idx, value) in column.iter().enumerate() {
                matrix.set_delta(position_idx, factor_idx, *value);
            }
        }

        Ok(matrix)
    }
}

/// Reject position weights that cannot produce a finite risk representation.
///
/// # Arguments
///
/// * `positions` - Typed position rows with finite signed instrument-unit weights.
///   Zero and negative weights are accepted; NaN and infinities are rejected.
///
/// # Errors
///
/// Returns a validation error naming the first non-finite weight's position.
pub(super) fn validate_position_weights(
    positions: &[(String, &dyn Instrument, f64)],
) -> Result<()> {
    for (position_id, _, weight) in positions {
        if !weight.is_finite() {
            return Err(Error::Validation(format!(
                "position '{position_id}' weight must be finite, got {weight}"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::money::fx::{FxMatrix, FxQuery, SimpleFxProvider};
    use finstack_quant_core::types::Attributes;
    use finstack_quant_valuations::instruments::MarketDependencies;
    use finstack_quant_valuations::pricer::InstrumentType;
    use std::any::Any;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use time::macros::date;

    #[derive(Clone)]
    enum MockKind {
        CurveZero { curve_id: CurveId, tenor_years: f64 },
        Spot { spot_id: String },
        FxCross { base: Currency, quote: Currency },
        NonFiniteRaw,
    }

    #[derive(Clone)]
    struct MockInstrument {
        id: String,
        attributes: Attributes,
        kind: MockKind,
        scale: f64,
        raw_value_calls: Option<Arc<AtomicUsize>>,
        dependencies_fail: bool,
    }

    finstack_quant_valuations::impl_empty_cashflow_provider!(
        MockInstrument,
        finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
    );

    impl MockInstrument {
        fn curve_zero(id: &str, curve_id: &str, tenor_years: f64, scale: f64) -> Self {
            Self {
                id: id.to_string(),
                attributes: Attributes::new(),
                kind: MockKind::CurveZero {
                    curve_id: CurveId::new(curve_id),
                    tenor_years,
                },
                scale,
                raw_value_calls: None,
                dependencies_fail: false,
            }
        }

        fn spot(id: &str, spot_id: &str, scale: f64) -> Self {
            Self {
                id: id.to_string(),
                attributes: Attributes::new(),
                kind: MockKind::Spot {
                    spot_id: spot_id.to_string(),
                },
                scale,
                raw_value_calls: None,
                dependencies_fail: false,
            }
        }

        fn non_finite_raw(id: &str) -> Self {
            Self {
                id: id.to_string(),
                attributes: Attributes::new(),
                kind: MockKind::NonFiniteRaw,
                scale: 1.0,
                raw_value_calls: None,
                dependencies_fail: false,
            }
        }

        fn fx_cross(id: &str, base: Currency, quote: Currency, scale: f64) -> Self {
            Self {
                id: id.to_string(),
                attributes: Attributes::new(),
                kind: MockKind::FxCross { base, quote },
                scale,
                raw_value_calls: None,
                dependencies_fail: false,
            }
        }

        fn with_raw_value_calls(mut self, calls: Arc<AtomicUsize>) -> Self {
            self.raw_value_calls = Some(calls);
            self
        }

        fn with_dependency_failure(mut self) -> Self {
            self.dependencies_fail = true;
            self
        }

        fn raw_value(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
            match &self.kind {
                MockKind::CurveZero {
                    curve_id,
                    tenor_years,
                } => Ok(market.get_discount(curve_id.as_str())?.zero_rate(
                    *tenor_years,
                    finstack_quant_core::math::Compounding::Continuous,
                )? * self.scale),
                MockKind::Spot { spot_id } => {
                    let price = market.get_price(spot_id)?;
                    let value = price
                        .get_unitless()
                        .or_else(|| price.get_price().map(|money| money.amount()))
                        .ok_or_else(|| {
                            finstack_quant_core::Error::Validation(format!(
                                "unsupported scalar for '{spot_id}'"
                            ))
                        })?;
                    Ok(value * self.scale)
                }
                MockKind::FxCross { base, quote } => Ok(market
                    .fx_required()?
                    .rate(FxQuery::new(
                        *base,
                        *quote,
                        as_of,
                        finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
                    ))?
                    .rate
                    * self.scale),
                MockKind::NonFiniteRaw => Ok(f64::NAN),
            }
        }
    }

    impl Instrument for MockInstrument {
        fn includes_valuation_date_cashflows(&self) -> bool {
            true
        }
        fn id(&self) -> &str {
            &self.id
        }

        fn key(&self) -> InstrumentType {
            InstrumentType::Bond
        }

        fn as_any(&self) -> &dyn Any {
            self
        }

        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }

        fn attributes(&self) -> &Attributes {
            &self.attributes
        }

        fn attributes_mut(&mut self) -> &mut Attributes {
            &mut self.attributes
        }

        fn clone_box(&self) -> Box<dyn Instrument> {
            Box::new(self.clone())
        }

        fn base_value(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
            let amount = if matches!(self.kind, MockKind::NonFiniteRaw) {
                1.0
            } else {
                self.raw_value(market, as_of)?
            };
            Ok(Money::new(amount, Currency::USD).expect("valid money fixture"))
        }

        fn base_value_raw(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
            if let Some(calls) = &self.raw_value_calls {
                calls.fetch_add(1, Ordering::Relaxed);
            }
            self.raw_value(market, as_of)
        }

        fn base_value_raw_with_currency(
            &self,
            market: &MarketContext,
            as_of: Date,
        ) -> Result<(f64, Currency)> {
            Ok((self.base_value_raw(market, as_of)?, Currency::USD))
        }

        fn market_dependencies(&self) -> Result<MarketDependencies> {
            if self.dependencies_fail {
                return Err(Error::Validation(
                    "mock dependency introspection failed".to_string(),
                ));
            }
            let mut dependencies = MarketDependencies::new();
            match &self.kind {
                MockKind::CurveZero { curve_id, .. } => {
                    dependencies.curves.discount_curves.push(curve_id.clone());
                }
                MockKind::Spot { spot_id } => dependencies.market_scalar_ids.push(spot_id.clone()),
                MockKind::FxCross { base, quote } => {
                    dependencies.add_fx_pair(*base, *quote);
                }
                MockKind::NonFiniteRaw => dependencies
                    .curves
                    .discount_curves
                    .push(CurveId::new("USD-OIS")),
            }
            Ok(dependencies)
        }
    }

    fn test_market(as_of: Date) -> Result<MarketContext> {
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .interp(InterpStyle::MonotoneConvex)
            .knots([(0.0, 1.0), (1.0, 0.97), (5.0, 0.80), (10.0, 0.60)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()?;

        Ok(MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
            .insert_price("SPOT", MarketScalar::unitless(100.0).expect("valid scalar")))
    }

    fn test_market_with_other_curve(as_of: Date) -> Result<MarketContext> {
        let other_curve = DiscountCurve::builder("USD-OTHER")
            .base_date(as_of)
            .interp(InterpStyle::MonotoneConvex)
            .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.75), (10.0, 0.55)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()?;
        test_market(as_of)?.insert(other_curve)
    }

    fn test_fx_market() -> Result<MarketContext> {
        let provider = Arc::new(SimpleFxProvider::new());
        provider.set_quotes(&[
            (Currency::EUR, Currency::USD, 1.10),
            (Currency::USD, Currency::JPY, 150.0),
        ])?;
        Ok(MarketContext::new().insert_fx(FxMatrix::new(provider, Some(Currency::USD))))
    }

    #[test]
    fn commodity_factor_moves_price_knots_by_relative_percent() -> Result<()> {
        use finstack_quant_core::market_data::term_structures::{PriceCurve, PriceCurveKind};

        let as_of = date!(2025 - 01 - 01);
        let curve = PriceCurve::builder("WTI")
            .kind(PriceCurveKind::Price)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .base_date(as_of)
            .knots([(0.0, 80.0), (1.0, 100.0)])
            .interp(InterpStyle::Linear)
            .build()?;
        let market = MarketContext::new().insert(curve)?;
        let factor = FactorDefinition {
            id: finstack_quant_factor::FactorId::new("commodity::wti"),
            factor_type: finstack_quant_factor::FactorType::Commodity,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("WTI")],
                units: BumpUnits::Percent,
            },
            description: None,
        };
        let bumps = BumpSizeConfig {
            equity_pct: 5.0,
            ..Default::default()
        };
        let (size, units) = factor_bump(&bumps, &factor)?;
        let up = bump_factor_market(&market, &factor.market_mapping, size, units, as_of)?;
        assert_eq!(up.get_price_curve("WTI")?.prices(), &[84.0, 105.0]);
        let down = bump_factor_market(&market, &factor.market_mapping, -size, units, as_of)?;
        assert_eq!(down.get_price_curve("WTI")?.prices(), &[76.0, 95.0]);
        Ok(())
    }

    #[test]
    fn test_mapping_to_market_bumps_curve_parallel() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market(as_of)?;
        let mapping = MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        };

        let bumps = mapping_to_market_bumps(&market, &mapping, 1.0, BumpUnits::RateBp, as_of)?;

        assert_eq!(bumps.len(), 1);
        assert!(matches!(bumps[0], MarketBump::DiscountCurve { .. }));
        if let MarketBump::DiscountCurve { id, spec } = &bumps[0] {
            assert_eq!(id.as_str(), "USD-OIS");
            assert_eq!(spec.value, 1.0);
            assert_eq!(spec.units, BumpUnits::RateBp);
        }
        Ok(())
    }

    #[test]
    fn test_mapping_to_market_bumps_curve_bucketed() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market(as_of)?;
        let mapping = MarketMapping::CurveBucketed {
            curve_id: CurveId::new("USD-OIS"),
            tenor_weights: vec![(2.0, 0.5), (5.0, 1.0), (10.0, 0.5)],
        };

        let bumps = mapping_to_market_bumps(&market, &mapping, 1.0, BumpUnits::RateBp, as_of)?;

        assert_eq!(bumps.len(), 3);
        assert!(matches!(bumps[1], MarketBump::DiscountCurve { .. }));
        if let MarketBump::DiscountCurve { spec, .. } = &bumps[1] {
            assert_eq!(spec.value, 1.0);
            assert_eq!(
                spec.bump_type,
                BumpType::TriangularKeyRate {
                    prev_bucket: Some(2.0),
                    target_bucket: 5.0,
                    next_bucket: Some(10.0),
                }
            );
        }
        Ok(())
    }

    /// `mapping_to_market_bumps` must reject a factor-unit that
    /// disagrees with the mapping's declared `BumpUnits`, so a
    /// rates-bp magnitude routed into a percent-denominated mapping
    /// fails at bump construction instead of scaling the shock 100×
    /// silently.
    #[test]
    fn mapping_rejects_bump_unit_mismatch_on_curve_parallel() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market(as_of)?;
        let mapping = MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        };
        let result = mapping_to_market_bumps(&market, &mapping, 1.0, BumpUnits::Percent, as_of);
        assert!(result.is_err(), "unit mismatch must be rejected");
        let msg = result.err().map(|e| e.to_string()).unwrap_or_default();
        assert!(
            msg.contains("factor bump units") && msg.contains("incompatible"),
            "error should name the offending unit: {msg}"
        );
        Ok(())
    }

    /// `EquitySpot` must accept any unit and convert to a fractional
    /// multiplier, so a 2 % shock and a 0.02 fractional shock produce
    /// the same `1.02` multiplier (closing the old hardcoded
    /// `bump_size / 100.0` assumption that required callers to speak
    /// percent).
    #[test]
    fn equity_spot_converts_any_unit_to_fractional_multiplier() -> Result<()> {
        let market = MarketContext::new()
            .insert_price("SPX", MarketScalar::unitless(100.0).expect("valid scalar"));
        let mapping = MarketMapping::EquitySpot {
            tickers: vec!["SPX".into()],
        };
        let pct = mapping_to_market_bumps(
            &market,
            &mapping,
            2.0,
            BumpUnits::Percent,
            date!(2025 - 01 - 01),
        )?;
        let frac = mapping_to_market_bumps(
            &market,
            &mapping,
            0.02,
            BumpUnits::Fraction,
            date!(2025 - 01 - 01),
        )?;
        // Both should yield a multiplier bump of 1.02.
        for bumps in [&pct, &frac] {
            assert_eq!(bumps.len(), 1);
            let spec = match &bumps[0] {
                MarketBump::UnitlessScalar { spec, .. } => spec,
                other => {
                    return Err(Error::Validation(format!(
                        "expected UnitlessScalar bump, got {other:?}"
                    )));
                }
            };
            assert!(
                (spec.value - 1.02).abs() < 1e-12,
                "expected 1.02 multiplier, got {}",
                spec.value
            );
        }
        Ok(())
    }

    #[test]
    fn test_delta_based_engine_curve_parallel_sensitivity() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market(as_of)?;
        let instrument = MockInstrument::curve_zero("curve-inst", "USD-OIS", 5.0, 10_000.0);
        let positions = vec![("curve-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
        let factors = vec![FactorDefinition {
            id: finstack_quant_factor::FactorId::new("rates"),
            factor_type: finstack_quant_factor::FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }];

        let matrix = DeltaBasedEngine::new(BumpSizeConfig::default()).compute_sensitivities(
            &positions,
            &factors,
            &market,
            as_of,
            Currency::USD,
        )?;

        assert_eq!(matrix.n_positions(), 1);
        assert_eq!(matrix.n_factors(), 1);
        assert!((matrix.delta(0, 0).expect("in range") - 1.0).abs() < 1e-3);
        Ok(())
    }

    #[test]
    fn minor15_delta_engine_rejects_non_finite_bumped_pv() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market(as_of)?;
        let instrument = MockInstrument::non_finite_raw("bad-inst");
        let positions = vec![("bad-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
        let factors = vec![FactorDefinition {
            id: finstack_quant_factor::FactorId::new("rates"),
            factor_type: finstack_quant_factor::FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }];

        let err = DeltaBasedEngine::new(BumpSizeConfig::default())
            .compute_sensitivities(&positions, &factors, &market, as_of, Currency::USD)
            .expect_err("minor 15: non-finite bumped PV must fail fast");
        assert!(
            err.to_string().contains("minor 15"),
            "unexpected error: {err}"
        );
        Ok(())
    }

    #[test]
    fn delta_engine_reports_factor_errors_in_input_order() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market(as_of)?;
        let instrument = MockInstrument::curve_zero("curve-inst", "USD-OIS", 5.0, 10_000.0);
        let positions = vec![("curve-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
        let factors = vec![
            FactorDefinition {
                id: finstack_quant_factor::FactorId::new("first-factor"),
                factor_type: finstack_quant_factor::FactorType::Rates,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![CurveId::new("MISSING-FIRST")],
                    units: BumpUnits::RateBp,
                },
                description: None,
            },
            FactorDefinition {
                id: finstack_quant_factor::FactorId::new("second-factor"),
                factor_type: finstack_quant_factor::FactorType::Rates,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![CurveId::new("MISSING-SECOND")],
                    units: BumpUnits::RateBp,
                },
                description: None,
            },
        ];

        let error = DeltaBasedEngine::new(BumpSizeConfig::default())
            .compute_sensitivities(&positions, &factors, &market, as_of, Currency::USD)
            .expect_err("both factor mappings reference missing curves");
        let message = error.to_string();
        assert!(
            message.contains("MISSING-FIRST"),
            "logical first factor must win: {message}"
        );
        assert!(
            !message.contains("MISSING-SECOND"),
            "later factor error must not win: {message}"
        );
        Ok(())
    }

    #[test]
    fn test_delta_based_engine_equity_spot_sensitivity() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market(as_of)?;
        let instrument = MockInstrument::spot("spot-inst", "SPOT", 1.0);
        let positions = vec![("spot-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
        let factors = vec![FactorDefinition {
            id: finstack_quant_factor::FactorId::new("equity"),
            factor_type: finstack_quant_factor::FactorType::Equity,
            market_mapping: MarketMapping::EquitySpot {
                tickers: vec!["SPOT".to_string()],
            },
            description: None,
        }];

        let matrix = DeltaBasedEngine::new(BumpSizeConfig::default()).compute_sensitivities(
            &positions,
            &factors,
            &market,
            as_of,
            Currency::USD,
        )?;

        assert!((matrix.delta(0, 0).expect("in range") - 1.0).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn delta_engine_reprices_triangulated_fx_cross_for_any_leg_change() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_fx_market()?;
        let instrument = MockInstrument::fx_cross("eur-jpy", Currency::EUR, Currency::JPY, 1.0);
        let positions = vec![("eur-jpy".to_string(), &instrument as &dyn Instrument, 1.0)];
        let factors = vec![FactorDefinition {
            id: finstack_quant_factor::FactorId::new("usd-eur"),
            factor_type: finstack_quant_factor::FactorType::Fx,
            market_mapping: MarketMapping::FxRate {
                pair: (Currency::USD, Currency::EUR),
            },
            description: None,
        }];

        let matrix = DeltaBasedEngine::new(BumpSizeConfig::default()).compute_sensitivities(
            &positions,
            &factors,
            &market,
            as_of,
            Currency::USD,
        )?;

        assert!(
            matrix.delta(0, 0).expect("in range").abs() > 1e-12,
            "a USD/EUR leg bump must move the triangulated EUR/JPY cross"
        );
        Ok(())
    }

    #[test]
    fn delta_engine_skips_proven_unaffected_positions_with_parity() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market_with_other_curve(as_of)?;
        let affected_calls = Arc::new(AtomicUsize::new(0));
        let unaffected_calls = Arc::new(AtomicUsize::new(0));
        let affected = MockInstrument::curve_zero("affected", "USD-OIS", 5.0, 10_000.0)
            .with_raw_value_calls(Arc::clone(&affected_calls));
        let unaffected = MockInstrument::curve_zero("unaffected", "USD-OTHER", 5.0, 10_000.0)
            .with_raw_value_calls(Arc::clone(&unaffected_calls));
        let positions = vec![
            ("affected".to_string(), &affected as &dyn Instrument, 1.0),
            (
                "unaffected".to_string(),
                &unaffected as &dyn Instrument,
                1.0,
            ),
        ];
        let factors = vec![FactorDefinition {
            id: finstack_quant_factor::FactorId::new("rates"),
            factor_type: finstack_quant_factor::FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }];

        let matrix = DeltaBasedEngine::new(BumpSizeConfig::default()).compute_sensitivities(
            &positions,
            &factors,
            &market,
            as_of,
            Currency::USD,
        )?;
        let reference = MockInstrument::curve_zero("reference", "USD-OIS", 5.0, 10_000.0);
        let reference_positions =
            vec![("reference".to_string(), &reference as &dyn Instrument, 1.0)];
        let reference_matrix = DeltaBasedEngine::new(BumpSizeConfig::default())
            .compute_sensitivities(
                &reference_positions,
                &factors,
                &market,
                as_of,
                Currency::USD,
            )?;

        assert!(
            (matrix.delta(0, 0).expect("in range")
                - reference_matrix.delta(0, 0).expect("in range"))
            .abs()
                < 1e-12
        );
        assert_eq!(matrix.delta(1, 0).expect("in range"), 0.0);
        assert_eq!(affected_calls.load(Ordering::Relaxed), 2);
        assert_eq!(
            unaffected_calls.load(Ordering::Relaxed),
            0,
            "a resolved position on another curve must not be bumped"
        );
        Ok(())
    }

    #[test]
    fn delta_engine_reprices_dependency_failures_conservatively() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market_with_other_curve(as_of)?;
        let calls = Arc::new(AtomicUsize::new(0));
        let unresolved = MockInstrument::curve_zero("unresolved", "USD-OTHER", 5.0, 10_000.0)
            .with_dependency_failure()
            .with_raw_value_calls(Arc::clone(&calls));
        let positions = vec![(
            "unresolved".to_string(),
            &unresolved as &dyn Instrument,
            1.0,
        )];
        let factors = vec![FactorDefinition {
            id: finstack_quant_factor::FactorId::new("rates"),
            factor_type: finstack_quant_factor::FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }];

        let matrix = DeltaBasedEngine::new(BumpSizeConfig::default()).compute_sensitivities(
            &positions,
            &factors,
            &market,
            as_of,
            Currency::USD,
        )?;

        assert_eq!(matrix.delta(0, 0).expect("in range"), 0.0);
        assert_eq!(
            calls.load(Ordering::Relaxed),
            2,
            "failed dependency introspection must fall back to full repricing"
        );
        Ok(())
    }

    #[test]
    fn delta_engine_routes_curve_mapping_by_actual_market_storage() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market_with_other_curve(as_of)?;
        let calls = Arc::new(AtomicUsize::new(0));
        let instrument = MockInstrument::curve_zero("custom", "USD-OTHER", 5.0, 10_000.0)
            .with_raw_value_calls(Arc::clone(&calls));
        let positions = vec![("custom".to_string(), &instrument as &dyn Instrument, 1.0)];
        let factors = vec![FactorDefinition {
            id: finstack_quant_factor::FactorId::new("custom"),
            factor_type: finstack_quant_factor::FactorType::Custom("curve".to_string()),
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }];

        DeltaBasedEngine::new(BumpSizeConfig::default()).compute_sensitivities(
            &positions,
            &factors,
            &market,
            as_of,
            Currency::USD,
        )?;

        assert_eq!(
            calls.load(Ordering::Relaxed),
            0,
            "declared factor type must not override the exact stored curve role"
        );
        Ok(())
    }
}
