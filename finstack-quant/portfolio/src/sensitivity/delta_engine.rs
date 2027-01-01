//! Central-difference factor sensitivity engine.
//!
use super::credit::shift_credit_curves;
use super::routing::{FactorRepricingPlan, factor_bump, mapping_bumps_fx, validate_market_factors};
use crate::{Error, Result};
use finstack_quant_core::InputError;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::{
    BumpMode, BumpSpec, BumpType, BumpUnits, MarketBump, MarketDataTarget,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::scaled::ScaledFloat;
use finstack_quant_core::types::CurveId;
use finstack_quant_factor::{BumpSizeConfig, FactorDefinition, MarketMapping, SensitivityMatrix};
use finstack_quant_valuations::instruments::Instrument;

/// Central secant per unit holding. Keep the exponent through weighting:
/// both a PV difference and the full width can exceed the binary64 range.
pub(crate) fn unit_secant(up: f64, down: f64, h: f64) -> ScaledFloat {
    ScaledFloat::new(up)
        .add_scaled(ScaledFloat::new(-down))
        .div_scaled(ScaledFloat::normalize(h, 1))
}

/// Finite-difference sensitivity engine using central bumps around the base market.
#[derive(Debug, Clone)]
pub(crate) struct DeltaBasedEngine {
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
                    return Err(Error::invalid_input(format!(
                        "non-finite bumped PV for position '{position_id}' on factor '{}' (up = {pv_up}, down = {pv_down})",
                        factor.id.as_str()
                    )));
                }
                unit_secant(pv_up, pv_down, bump_size).mul_scaled(ScaledFloat::new(*weight))
                    .checked_value().map_err(|error| Error::invalid_input(format!(
                        "non-finite weighted sensitivity or underflow for position '{position_id}' on factor '{}': {error}",
                        factor.id.as_str()
                    )))
            })
            .collect()
    }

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
    /// Rejects assignment-driven credit hierarchy factors, mappings that name
    /// no market object, non-finite weights, endpoint PVs, and final weighted
    /// sensitivities, invalid bump sizes, and multiplicative shocks that leave
    /// a non-positive spot, price-curve, or FX level. Propagates pricing,
    /// market-bump, and FX failures.
    pub fn compute_sensitivities(
        &self,
        positions: &[(String, &dyn Instrument, f64)],
        factors: &[FactorDefinition],
        market: &MarketContext,
        as_of: Date,
        base_currency: Currency,
    ) -> Result<SensitivityMatrix> {
        validate_position_weights(positions)?;
        validate_market_factors(factors, market, &self.bump_config)?;
        let position_ids = positions.iter().map(|(id, _, _)| id.clone()).collect();
        let factor_ids = factors.iter().map(|factor| factor.id.clone()).collect();
        let mut matrix = SensitivityMatrix::zeros(position_ids, factor_ids)?
            .with_base_currency(base_currency)?
            .with_sensitivity_units(factors.iter().map(FactorDefinition::coordinate).collect())?;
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
                matrix.set_delta(position_idx, factor_idx, *value)?;
            }
        }

        Ok(matrix)
    }
}

/// The market after a factor shock of `bump_size` (in `bump_units`) along
/// `mapping`.
///
/// Direct parallel and bucketed hazard shocks alter annual intensity.
/// An explicit `CreditSpread` mapping replays CDS quotes and recalibrates
/// the hazard curve with the original calibration authority.
///
/// # Arguments
///
/// * `market` - Base market to shock, left unchanged.
/// * `mapping` - Typed mapping selecting targets and the financial operation.
/// * `bump_size` - Signed shock magnitude in `bump_units`.
/// * `bump_units` - Conversion unit. Credit spread and hazard moves use basis points.
/// * `as_of` - Valuation date attached to dated market bumps.
///
/// # Errors
///
/// Propagates invalid targets and bumps. CDS replay additionally requires a
/// lossless calibration recipe and successful repricing of the quote set.
pub(crate) fn bump_factor_market(
    market: &MarketContext,
    mapping: &MarketMapping,
    bump_size: f64,
    bump_units: BumpUnits,
    as_of: Date,
) -> Result<MarketContext> {
    if let MarketMapping::CreditSpread { curve_ids } = mapping {
        if bump_units != BumpUnits::RateBp {
            return Err(Error::invalid_input(
                "CDS par-spread replay requires basis points",
            ));
        }
        let curves: Vec<_> = curve_ids.iter().cloned().map(|id| (id, 1.)).collect();
        return shift_credit_curves(market, &curves, bump_size);
    }
    Ok(market.bump(mapping_to_market_bumps(
        market, mapping, bump_size, bump_units, as_of,
    )?)?)
}

/// Convert direct market operations into atomic context bumps.
/// Credit spread replay has a separate calibration path in [`bump_factor_market`].
///
/// `bump_size` is the magnitude and `bump_units` its core [`BumpUnits`]
/// (`RateBp`, `Percent`, `Fraction` or `Factor`); the factor engines pass the
/// factor type's canonical unit ([`FactorType::bump_units`]). Making the unit
/// explicit prevents silent 100× errors where a rates-bp magnitude is fed into
/// the `EquitySpot` branch (which applies a fractional multiplier), or vice
/// versa.
///
/// `CurveParallel` requires the mapping's declared units, `VolShift`
/// requires absolute percentage points, and
/// `CurveBucketed` requires `RateBp`; mismatches are rejected with
/// [`Error::InvalidInput`] so the disagreement surfaces at bump construction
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
/// Returns [`Error::InvalidInput`] if `bump_units` conflicts with a curve/vol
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
            Err(Error::invalid_input(format!(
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
            Error::invalid_input(format!(
                "factor bump units {bump_units:?} cannot express an additive fractional shift"
            ))
        })
    };
    let positive_multiplier = |fraction: f64, target_label: &str| -> Result<f64> {
        let multiplier = 1.0 + fraction;
        if bump_size != 0.0 && multiplier.to_bits() == 1.0f64.to_bits() {
            return Err(Error::invalid_input(format!(
                "{target_label} shock rounds to a unit multiplier"
            )));
        }
        if !fraction.is_finite() || !multiplier.is_finite() || multiplier <= 0.0 {
            return Err(Error::invalid_input(format!(
                "{target_label} multiplicative bump must satisfy 1.0 + fraction > 0.0 \
                 (got {bump_size} {bump_units:?}, multiplier {multiplier})"
            )));
        }
        Ok(multiplier)
    };

    match mapping {
        MarketMapping::AssignmentCredit | MarketMapping::CreditSpread { .. } => Err(
            Error::invalid_input("credit spread factors require issuer quote replay"),
        ),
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
                    // The factor magnitude has declared reporting units. Correlation
                    // sources accept changes only in their native decimal fraction.
                    let native = if matches!(target, MarketDataTarget::PriceCurve(_)) {
                        require_units(BumpUnits::Percent)?;
                        positive_multiplier(additive_fraction()?, &format!("price curve '{id}'"))?;
                        BumpSpec {
                            mode: BumpMode::Multiplicative,
                            ..spec
                        }
                    } else if matches!(target, MarketDataTarget::BaseCorrelation(_)) {
                        let fraction = additive_fraction()?;
                        if bump_size != 0.0 && fraction == 0.0 {
                            return Err(Error::invalid_input("correlation factor bump underflow"));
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
                return Err(Error::invalid_input(format!(
                    "MarketMapping::CurveBucketed requires RateBp bump units, got {bump_units:?}"
                )));
            }
            let target = market.curve_target(curve_id)?;
            tenor_weights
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
                    if !scaled_bp.is_finite()
                        || (bump_size != 0.0 && weight != 0.0 && scaled_bp * 1.0e-4 == 0.0)
                    {
                        return Err(Error::invalid_input(
                            "unrepresentable weighted bucket shift",
                        ));
                    }
                    let spec = BumpSpec::triangular_key_rate_bucket_bp(
                        idx.checked_sub(1).map(|prev| tenor_weights[prev].0),
                        target_bucket,
                        tenor_weights.get(idx + 1).map(|&(next, _)| next),
                        scaled_bp,
                    );
                    Ok(target.clone().into_bump(spec))
                })
                .collect()
        }
        MarketMapping::EquitySpot { tickers } => {
            // Equity spot expects a *multiplicative* shock: reduce the
            // additive magnitude to a fraction, validate `1.0 + fraction > 0.0`,
            // then wrap as a multiplier.
            let multiplier = positive_multiplier(additive_fraction()?, "equity spot")?;
            let spec = BumpSpec::multiplier(multiplier);
            tickers
                .iter()
                .map(|ticker| {
                    if let Ok(scalar) = market.get_price(ticker.as_str()) {
                        if scalar.is_price() {
                            Ok(MarketDataTarget::PriceScalar(CurveId::new(ticker)).into_bump(spec))
                        } else {
                            Ok(MarketDataTarget::UnitlessScalar(CurveId::new(ticker))
                                .into_bump(spec))
                        }
                    } else if market.get_series(ticker.as_str()).is_ok() {
                        Ok(MarketDataTarget::Series(CurveId::new(ticker)).into_bump(spec))
                    } else {
                        Err(finstack_quant_core::Error::Input(InputError::NotFound {
                            id: ticker.clone(),
                        })
                        .into())
                    }
                })
                .collect()
        }
        MarketMapping::FxRate { pair } => {
            // `MarketBump::FxPct::pct` is a *percent* scalar, so validate
            // positivity and convert the additive magnitude to percent (fraction × 100).
            let fraction = additive_fraction()?;
            positive_multiplier(fraction, &format!("FX rate {}/{}", pair.0, pair.1))?;
            let pct = fraction * 100.0;
            if !pct.is_finite() {
                return Err(Error::invalid_input(format!(
                    "FX rate {}/{} bump percent overflowed ({bump_size} {bump_units:?})",
                    pair.0, pair.1
                )));
            }
            Ok(vec![MarketBump::FxPct {
                base: pair.0,
                quote: pair.1,
                pct,
                as_of,
                policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            }])
        }
        MarketMapping::VolShift { vol_surface_ids } => {
            // One vol point is an absolute 0.01 shift of annual sigma.
            require_units(BumpUnits::Percent)?;
            let delta = additive_fraction()?;
            if bump_size != 0.0 && delta == 0.0 {
                return Err(Error::invalid_input("volatility factor bump underflow"));
            }
            Ok(vol_surface_ids
                .iter()
                .map(|vol_surface_id| {
                    MarketDataTarget::VolSurface(CurveId::new(vol_surface_id)).into_bump(BumpSpec {
                        mode: BumpMode::Additive,
                        units: BumpUnits::Fraction,
                        value: delta,
                        bump_type: BumpType::Parallel,
                    })
                })
                .collect())
        }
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
    let mut ids = std::collections::HashSet::with_capacity(positions.len());
    for (position_id, _, weight) in positions {
        if position_id.trim().is_empty() || !ids.insert(position_id) {
            return Err(Error::invalid_input(
                "position identifiers must be unique and nonblank",
            ));
        }
        if !weight.is_finite() {
            return Err(Error::invalid_input(format!(
                "position '{position_id}' weight must be finite, got {weight}"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/delta_engine.rs"]
mod tests;
