//! Full-repricing engine for per-factor scenario P&L profiles.
//!
use super::delta_engine::{bump_factor_market, validate_position_weights};
use super::routing::{FactorRepricingPlan, factor_bump, mapping_bumps_fx, validate_market_factors};
use crate::{Error, Result};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::{
    BumpMode, BumpSpec, BumpType, BumpUnits, MarketDataTarget,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::scaled::ScaledFloat;
use finstack_quant_factor::{
    BumpSizeConfig, FactorCoordinate, FactorDefinition, FactorId, MarketMapping,
};
use finstack_quant_valuations::instruments::Instrument;

/// P&L profile for one factor across a scenario grid.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorPnlProfile {
    /// Reporting currency of all per-position P&L amounts.
    pub base_currency: Currency,
    /// Identifier of the shocked factor.
    pub factor_id: FactorId,
    /// Ordered position identifiers indexing the inner `position_pnls` axis.
    pub position_ids: Vec<String>,
    /// Scenario shift coordinates in bump-size units.
    pub shifts: Vec<f64>,
    /// Size of one shift unit in `bump_units`: the factor's bump from the
    /// `BumpSizeConfig` (for example `25.0` for a 25 bp rates bump). The
    /// market move at a grid point is `shift * bump_size` in `bump_units`.
    pub bump_size: f64,
    /// Financial operation, including relative spot moves and absolute sigma points.
    pub coordinate: FactorCoordinate,
    /// Conversion unit of `bump_size` and every move, checked against `coordinate`.
    /// One percent denotes 0.01 additive sigma for `vol_points`, or a relative
    /// 1% for equity, commodity and FX spot.
    pub bump_units: BumpUnits,
    /// Per-shift P&L vectors indexed as `[shift_idx][position_idx]`.
    pub position_pnls: Vec<Vec<f64>>,
}

impl FactorPnlProfile {
    /// Market move at each grid point, `shift * bump_size`, in
    /// [`Self::bump_units`] (for example `[-50.0, -25.0, 0.0, 25.0, 50.0]` bp
    /// for five points of a 25 bp rates bump), in [`Self::shifts`] order.
    #[must_use]
    pub fn moves(&self) -> Vec<f64> {
        self.shifts
            .iter()
            .map(|shift| shift * self.bump_size)
            .collect()
    }

    /// Validate finite coordinates and P&L values, unique position IDs, and matching axes.
    ///
    /// # Errors
    ///
    /// Returns a validation error for duplicate identifiers, non-finite values, or a row/column mismatch.
    pub fn validate(&self) -> Result<()> {
        self.coordinate.validate()?;
        if self.coordinate.bump_units() != self.bump_units {
            return Err(Error::invalid_input(
                "profile bump units conflict with its factor coordinate",
            ));
        }
        let ids: std::collections::HashSet<_> = self.position_ids.iter().collect();
        if ids.len() != self.position_ids.len()
            || self.factor_id.as_str().trim().is_empty()
            || self.position_ids.iter().any(|id| id.trim().is_empty())
            || self.shifts.len() != self.position_pnls.len()
            || self.shifts.iter().any(|value| !value.is_finite())
            || !self.bump_size.is_finite()
            || self.bump_size <= 0.0
            || self
                .shifts
                .iter()
                .any(|shift| !(shift * self.bump_size).is_finite())
            || self.position_pnls.iter().any(|row| {
                row.len() != self.position_ids.len() || row.iter().any(|value| !value.is_finite())
            })
        {
            return Err(Error::invalid_input(
                "factor P&L profile requires unique position IDs, finite values, a finite positive bump size, and matching axes"
                    .to_string(),
            ));
        }
        Ok(())
    }
}

impl<'de> serde::Deserialize<'de> for FactorPnlProfile {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            base_currency: Currency,
            factor_id: FactorId,
            position_ids: Vec<String>,
            shifts: Vec<f64>,
            bump_size: f64,
            coordinate: FactorCoordinate,
            bump_units: BumpUnits,
            position_pnls: Vec<Vec<f64>>,
        }
        let wire = <Wire as serde::Deserialize>::deserialize(deserializer)?;
        let profile = Self {
            base_currency: wire.base_currency,
            factor_id: wire.factor_id,
            position_ids: wire.position_ids,
            shifts: wire.shifts,
            bump_size: wire.bump_size,
            coordinate: wire.coordinate,
            bump_units: wire.bump_units,
            position_pnls: wire.position_pnls,
        };
        profile.validate().map_err(serde::de::Error::custom)?;
        Ok(profile)
    }
}

/// Symmetric grid of scenario shifts used by the full repricing engine.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ScenarioGrid {
    shifts: Vec<f64>,
}

impl ScenarioGrid {
    /// Minimum number of grid points required for central-difference delta
    /// extraction (need at least -1, 0, +1).
    pub const MIN_POINTS: usize = 3;

    /// Maximum number of grid points. Every point is a full portfolio
    /// repricing per factor, so larger grids are rejected rather than run.
    pub const MAX_POINTS: usize = 1_001;

    /// Create a grid centered on zero, e.g. `5 -> [-2, -1, 0, 1, 2]`.
    ///
    /// # Errors
    ///
    /// Returns a validation error when `n_points` is outside
    /// `MIN_POINTS..=MAX_POINTS` or even, because an even number of points
    /// cannot include a center point and symmetric `-1` / `+1` shocks.
    ///
    /// # Arguments
    ///
    /// * `n_points` - Odd number of grid points, including the unshocked center;
    ///   must be in `3..=1001`.
    pub fn new(n_points: usize) -> Result<Self> {
        if n_points > Self::MAX_POINTS {
            return Err(Error::invalid_input(format!(
                "ScenarioGrid accepts at most {} points, got {n_points}",
                Self::MAX_POINTS,
            )));
        }
        if n_points < Self::MIN_POINTS {
            return Err(Error::invalid_input(format!(
                "ScenarioGrid requires at least {} points for central-difference delta extraction, got {n_points}",
                Self::MIN_POINTS,
            )));
        }
        if n_points.is_multiple_of(2) {
            return Err(Error::invalid_input(format!(
                "ScenarioGrid requires an odd number of points for a symmetric grid, got {n_points}"
            )));
        }
        let half = (n_points / 2) as f64;
        let shifts = (0..n_points).map(|idx| idx as f64 - half).collect();
        Ok(Self { shifts })
    }

    /// Return the ordered shift coordinates.
    #[must_use]
    pub fn shifts(&self) -> &[f64] {
        &self.shifts
    }
}

/// Scenario-grid P&L engine for nonlinear factor exposure.
///
/// [`Self::compute_pnl_profiles`] evaluates each configured shift; first-order
/// sensitivity extraction belongs to [`super::DeltaBasedEngine`].
#[derive(Debug, Clone)]
pub(crate) struct FullRepricingEngine {
    bump_config: BumpSizeConfig,
    scenario_grid: ScenarioGrid,
}

impl FullRepricingEngine {
    /// Create a repricing engine using `n_scenario_points` around the base market.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the scenario grid cannot support
    /// central-difference delta extraction.
    ///
    /// # Arguments
    ///
    /// * `bump_config` - Factor-specific bump sizes and units used for each
    ///   repricing scenario.
    /// * `n_scenario_points` - Odd number of grid points, including the base
    ///   market; must be at least three.
    pub fn new(bump_config: BumpSizeConfig, n_scenario_points: usize) -> Result<Self> {
        Ok(Self {
            bump_config,
            scenario_grid: ScenarioGrid::new(n_scenario_points)?,
        })
    }

    /// Reject a grid whose largest move takes a multiplicative mapping (an
    /// equity spot multiplier `1 + k·bump`, a commodity price curve, or an FX
    /// rate move) to −100% or beyond: the shocked price would be zero or
    /// negative, a meaningless P&L row rather than an error.
    fn reject_full_multiplicative_moves(
        &self,
        factor: &FactorDefinition,
        market: &MarketContext,
        bump_size: f64,
        bump_units: BumpUnits,
    ) -> Result<()> {
        let is_multiplicative = match &factor.market_mapping {
            MarketMapping::EquitySpot { .. } | MarketMapping::FxRate { .. } => true,
            MarketMapping::CurveParallel { curve_ids, .. } => curve_ids
                .iter()
                .any(|id| matches!(market.curve_target(id), Ok(MarketDataTarget::PriceCurve(_)))),
            MarketMapping::AssignmentCredit
            | MarketMapping::CreditSpread { .. }
            | MarketMapping::CurveBucketed { .. }
            | MarketMapping::VolShift { .. } => false,
        };
        if !is_multiplicative {
            return Ok(());
        }
        let Some((unit_fraction, _)) = (BumpSpec {
            mode: BumpMode::Additive,
            units: bump_units,
            value: bump_size,
            bump_type: BumpType::Parallel,
        })
        .resolve_standard_values() else {
            return Ok(());
        };
        let max_shift = self
            .scenario_grid
            .shifts()
            .iter()
            .fold(0.0_f64, |max, shift| max.max(shift.abs()));
        let largest_move = (unit_fraction * max_shift).abs();
        if !largest_move.is_finite() || largest_move >= 1.0 {
            return Err(Error::invalid_input(format!(
                "factor '{}': the P&L-profile grid reaches a {:.0}% move (shift {max_shift} × \
                 bump {bump_size} {bump_units:?}); a multiplicative spot, price-curve, or FX move \
                 of 100% or more leaves no positive price. Use fewer grid points or a smaller bump.",
                factor.id,
                largest_move * 100.0
            )));
        }
        Ok(())
    }

    /// Collect unscaled base-currency PVs on the unbumped market.
    ///
    /// Each instrument is priced native via `value_raw_with_currency`, then
    /// converted with the portfolio spot FX helper on this market at `as_of`.
    /// Mixed native currencies are allowed; missing FX fails closed.
    fn collect_base_pvs(
        positions: &[(String, &dyn Instrument, f64)],
        market: &MarketContext,
        as_of: Date,
        base_currency: Currency,
    ) -> Result<Vec<f64>> {
        positions
            .iter()
            .map(|(position_id, instrument, _)| {
                let pv = crate::fx::raw_pv_in_base(*instrument, market, as_of, base_currency)?;
                if !pv.is_finite() {
                    return Err(Error::invalid_input(format!(
                        "non-finite base PV for position '{position_id}' ({pv})"
                    )));
                }
                Ok(pv)
            })
            .collect()
    }

    /// Compute full-repricing scenario P&L profiles for every factor.
    ///
    /// Each factor is evaluated over this engine's ordered scenario grid. A
    /// profile row holds `weight * (PV_bumped_base - PV_base)` for each input
    /// position. Native PVs are converted with the portfolio spot FX helper
    /// on the scenario market at `as_of`, so FX factors flow through the
    /// bumped spot matrix.
    ///
    /// # Arguments
    ///
    /// * `positions` - `(id, instrument, weight)` rows in profile order. Weights
    ///   are finite signed unit multipliers applied after each PV difference.
    /// * `factors` - Factor definitions that select the market bumps.
    /// * `market` - Unbumped market snapshot; each grid point bumps it.
    /// * `as_of` - Valuation date for pricing and spot FX lookup.
    /// * `base_currency` - Reporting currency for every converted PV.
    ///
    /// # Errors
    ///
    /// Returns validation errors for assignment-driven credit hierarchy
    /// factors, mappings that name no market object, grids whose largest move
    /// reaches 100% of a multiplicative spot, price-curve, or FX mapping,
    /// non-finite weights, base or bumped PVs, weighted P&L, or a
    /// non-finite/zero bump. Propagates market-bump, instrument-pricing, and
    /// FX-conversion failures.
    pub fn compute_pnl_profiles(
        &self,
        positions: &[(String, &dyn Instrument, f64)],
        factors: &[FactorDefinition],
        market: &MarketContext,
        as_of: Date,
        base_currency: Currency,
    ) -> Result<Vec<FactorPnlProfile>> {
        validate_position_weights(positions)?;
        validate_market_factors(factors, market, &self.bump_config)?;
        if factors.is_empty() {
            return Ok(Vec::new());
        }
        let base_pvs = Self::collect_base_pvs(positions, market, as_of, base_currency)?;
        let repricing_plan = FactorRepricingPlan::build(positions, factors, market);

        let compute_profile = |(factor_index, factor): (usize, &FactorDefinition)| {
            let (bump_size, bump_units) = factor_bump(&self.bump_config, factor)?;
            self.reject_full_multiplicative_moves(factor, market, bump_size, bump_units)?;
            let affected_positions = repricing_plan.affected(factor_index);
            let reconvert_all = mapping_bumps_fx(&factor.market_mapping);
            let mut position_pnls = Vec::with_capacity(self.scenario_grid.shifts().len());

            for &shift in self.scenario_grid.shifts() {
                if shift == 0.0 {
                    position_pnls.push(vec![0.0; positions.len()]);
                    continue;
                }
                let bumped_market = bump_factor_market(
                    market,
                    &factor.market_mapping,
                    bump_size * shift,
                    bump_units,
                    as_of,
                )?;

                let pnl_row: Vec<f64> = positions
                        .iter()
                        .zip(affected_positions)
                        .enumerate()
                        .map(
                            |(position_idx, ((_, instrument, weight), affected))| {
                                if !affected && !reconvert_all {
                                    return Ok(0.0);
                                }
                            let pv = crate::fx::raw_pv_in_base(*instrument, &bumped_market, as_of, base_currency)?;
                            if !pv.is_finite() {
                                let position_id = &positions[position_idx].0;
                                return Err(Error::invalid_input(format!(
                                    "non-finite bumped PV for position '{position_id}' on factor '{}' at shift {shift} ({pv})",
                                    factor.id.as_str()
                                )));
                            }
                            ScaledFloat::new(pv)
                                .add_scaled(ScaledFloat::new(-base_pvs[position_idx]))
                                .mul_scaled(ScaledFloat::new(*weight))
                                .checked_value()
                                .map_err(|error| {
                                    let position_id = &positions[position_idx].0;
                                    Error::invalid_input(format!(
                                        "non-finite weighted P&L or underflow for position '{position_id}' on factor '{}' at shift {shift}: {error}",
                                        factor.id.as_str()
                                    ))
                                })
                            },
                        )
                        .collect::<Result<_>>()?;
                position_pnls.push(pnl_row);
            }

            let profile = FactorPnlProfile {
                base_currency,
                factor_id: factor.id.clone(),
                position_ids: positions.iter().map(|(id, _, _)| id.clone()).collect(),
                shifts: self.scenario_grid.shifts().to_vec(),
                bump_size,
                coordinate: factor.coordinate(),
                bump_units,
                position_pnls,
            };
            profile.validate()?;
            Ok(profile)
        };

        finstack_quant_core::parallel::try_map_ordered(0..factors.len(), |index| {
            compute_profile((index, &factors[index]))
        })
    }
}

#[cfg(test)]
#[path = "tests/repricing_engine.rs"]
mod tests;
