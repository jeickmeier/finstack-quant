//! Full-repricing engine for per-factor scenario P&L profiles.
//!
use super::delta_engine::{bump_factor_market, validate_position_weights};
use super::traits::{FactorRepricingPlan, factor_bump, mapping_bumps_fx};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::{BumpMode, BumpSpec, BumpType, BumpUnits};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::{Error, Result};
use finstack_quant_factor::{BumpSizeConfig, FactorDefinition, FactorId, MarketMapping};
use finstack_quant_valuations::instruments::Instrument;

/// P&L profile for one factor across a scenario grid.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
    /// Per-shift P&L vectors indexed as `[shift_idx][position_idx]`.
    pub position_pnls: Vec<Vec<f64>>,
}

impl FactorPnlProfile {
    /// Validate finite coordinates and P&L values, unique position IDs, and matching axes.
    ///
    /// # Errors
    ///
    /// Returns a validation error for duplicate identifiers, non-finite values, or a row/column mismatch.
    pub fn validate(&self) -> Result<()> {
        let ids: std::collections::HashSet<_> = self.position_ids.iter().collect();
        if ids.len() != self.position_ids.len()
            || self.shifts.len() != self.position_pnls.len()
            || self.shifts.iter().any(|value| !value.is_finite())
            || self.position_pnls.iter().any(|row| {
                row.len() != self.position_ids.len() || row.iter().any(|value| !value.is_finite())
            })
        {
            return Err(Error::Validation(
                "factor P&L profile requires unique position IDs, finite values, and matching axes"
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
            position_pnls: Vec<Vec<f64>>,
        }
        let wire = <Wire as serde::Deserialize>::deserialize(deserializer)?;
        let profile = Self {
            base_currency: wire.base_currency,
            factor_id: wire.factor_id,
            position_ids: wire.position_ids,
            shifts: wire.shifts,
            position_pnls: wire.position_pnls,
        };
        profile.validate().map_err(serde::de::Error::custom)?;
        Ok(profile)
    }
}

impl FullRepricingEngine {
    /// Reject a grid whose largest move takes a multiplicative mapping (an
    /// equity spot multiplier `1 + k·bump`, an FX rate move) to −100% or
    /// beyond: the shocked price would be zero or negative, a meaningless
    /// P&L row rather than an error.
    fn reject_full_multiplicative_moves(
        &self,
        factor: &FactorDefinition,
        bump_size: f64,
        bump_units: BumpUnits,
    ) -> Result<()> {
        if !matches!(
            factor.market_mapping,
            MarketMapping::EquitySpot { .. } | MarketMapping::FxRate { .. }
        ) {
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
        if largest_move >= 1.0 {
            return Err(Error::Validation(format!(
                "factor '{}': the P&L-profile grid reaches a {:.0}% move (shift {max_shift} × \
                 bump {bump_size} {bump_units:?}); a multiplicative spot or FX move of 100% or \
                 more leaves no positive price. Use fewer grid points or a smaller bump.",
                factor.id,
                largest_move * 100.0
            )));
        }
        Ok(())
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
            return Err(Error::Validation(format!(
                "ScenarioGrid accepts at most {} points, got {n_points}",
                Self::MAX_POINTS,
            )));
        }
        if n_points < Self::MIN_POINTS {
            return Err(Error::Validation(format!(
                "ScenarioGrid requires at least {} points for central-difference delta extraction, got {n_points}",
                Self::MIN_POINTS,
            )));
        }
        if n_points.is_multiple_of(2) {
            return Err(Error::Validation(format!(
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
pub struct FullRepricingEngine {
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
                    return Err(Error::Validation(format!(
                        "minor 15: non-finite base PV for position '{position_id}' ({pv})"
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
    /// Returns validation errors for non-finite weights, base or bumped PVs,
    /// weighted P&L, or a non-finite/zero bump. Propagates market-bump,
    /// instrument-pricing, and FX-conversion failures.
    pub fn compute_pnl_profiles(
        &self,
        positions: &[(String, &dyn Instrument, f64)],
        factors: &[FactorDefinition],
        market: &MarketContext,
        as_of: Date,
        base_currency: Currency,
    ) -> Result<Vec<FactorPnlProfile>> {
        validate_position_weights(positions)?;
        let base_pvs = Self::collect_base_pvs(positions, market, as_of, base_currency)?;
        let repricing_plan = FactorRepricingPlan::build(positions, factors, market);

        let compute_profile = |(factor_index, factor): (usize, &FactorDefinition)| {
            let (bump_size, bump_units) = factor_bump(&self.bump_config, factor)?;
            self.reject_full_multiplicative_moves(factor, bump_size, bump_units)?;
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
                                return Err(Error::Validation(format!(
                                    "minor 15: non-finite bumped PV for position '{position_id}' on factor '{}' at shift {shift} ({pv})",
                                    factor.id.as_str()
                                )));
                            }
                            let pnl = (pv - base_pvs[position_idx]) * *weight;
                            if !pnl.is_finite() {
                                let position_id = &positions[position_idx].0;
                                return Err(Error::Validation(format!(
                                    "non-finite weighted P&L for position '{position_id}' on factor '{}' at shift {shift} ({pnl}); check the position weight and bumped PV difference",
                                    factor.id.as_str()
                                )));
                            }
                            Ok(pnl)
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
mod tests {
    use super::*;
    use crate::sensitivity::DeltaBasedEngine;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::bumps::BumpUnits;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::money::fx::{FxMatrix, FxQuery, SimpleFxProvider};
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::CurveId;
    use finstack_quant_factor::{FactorType, MarketMapping};
    use finstack_quant_valuations::instruments::MarketDependencies;
    use finstack_quant_valuations::pricer::InstrumentType;
    use std::any::Any;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use time::macros::date;

    #[derive(Clone)]
    struct MockInstrument {
        id: String,
        attributes: Attributes,
        curve_id: CurveId,
        tenor_years: f64,
        scale: f64,
        currency: Currency,
        base_value_override: Option<f64>,
        money_value_calls: Option<Arc<AtomicUsize>>,
        raw_value_calls: Option<Arc<AtomicUsize>>,
        dependencies_fail: bool,
        fx_pair: Option<(Currency, Currency)>,
    }

    finstack_quant_valuations::impl_empty_cashflow_provider!(
        MockInstrument,
        finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
    );

    impl MockInstrument {
        fn new(id: &str, curve_id: &str, tenor_years: f64, scale: f64) -> Self {
            Self {
                id: id.to_string(),
                attributes: Attributes::new(),
                curve_id: CurveId::new(curve_id),
                tenor_years,
                scale,
                currency: Currency::USD,
                base_value_override: None,
                money_value_calls: None,
                raw_value_calls: None,
                dependencies_fail: false,
                fx_pair: None,
            }
        }

        fn non_finite_raw(id: &str, curve_id: &str) -> Self {
            Self {
                id: id.to_string(),
                attributes: Attributes::new(),
                curve_id: CurveId::new(curve_id),
                tenor_years: 5.0,
                scale: f64::NAN,
                currency: Currency::USD,
                base_value_override: Some(1.0),
                money_value_calls: None,
                raw_value_calls: None,
                dependencies_fail: false,
                fx_pair: None,
            }
        }

        fn fx_cross(id: &str, base: Currency, quote: Currency, scale: f64) -> Self {
            Self {
                id: id.to_string(),
                attributes: Attributes::new(),
                curve_id: CurveId::new("UNUSED"),
                tenor_years: 0.0,
                scale,
                currency: Currency::USD,
                base_value_override: None,
                money_value_calls: None,
                raw_value_calls: None,
                dependencies_fail: false,
                fx_pair: Some((base, quote)),
            }
        }

        fn with_dependency_failure(mut self) -> Self {
            self.dependencies_fail = true;
            self
        }

        fn raw_value(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
            if let Some((base, quote)) = self.fx_pair {
                return Ok(market
                    .fx_required()?
                    .rate(FxQuery::new(
                        base,
                        quote,
                        as_of,
                        finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
                    ))?
                    .rate
                    * self.scale);
            }
            Ok(market.get_discount(self.curve_id.as_str())?.zero_rate(
                self.tenor_years,
                finstack_quant_core::math::Compounding::Continuous,
            )? * self.scale)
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
            if let Some(calls) = &self.money_value_calls {
                calls.fetch_add(1, Ordering::Relaxed);
            }
            let amount = if let Some(amount) = self.base_value_override {
                amount
            } else {
                self.raw_value(market, as_of)?
            };
            Ok(Money::new(amount, self.currency).expect("valid money fixture"))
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
            if let Some(calls) = &self.raw_value_calls {
                calls.fetch_add(1, Ordering::Relaxed);
            }
            Ok((self.raw_value(market, as_of)?, self.currency))
        }

        fn market_dependencies(&self) -> Result<MarketDependencies> {
            if self.dependencies_fail {
                return Err(Error::Validation(
                    "mock dependency introspection failed".to_string(),
                ));
            }
            let mut dependencies = MarketDependencies::new();
            if let Some((base, quote)) = self.fx_pair {
                dependencies.add_fx_pair(base, quote);
            } else {
                dependencies
                    .curves
                    .discount_curves
                    .push(self.curve_id.clone());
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
            .expect("insert market curve"))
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
    fn profile_deserialization_rejects_bad_axes_unknown_fields_and_duplicate_ids() {
        let valid = serde_json::json!({"base_currency":"USD","factor_id":"rates","position_ids":["p"],"shifts":[0.0],"position_pnls":[[0.0]]});
        assert!(serde_json::from_value::<FactorPnlProfile>(valid.clone()).is_ok());
        for (field, value) in [
            ("position_pnls", serde_json::json!([[]])),
            ("shifts", serde_json::json!([])),
            ("stale", serde_json::json!(true)),
        ] {
            let mut malformed = valid.clone();
            malformed[field] = value;
            assert!(serde_json::from_value::<FactorPnlProfile>(malformed).is_err());
        }
    }

    #[test]
    fn profile_validation_rejects_duplicate_ids_and_non_finite_values() {
        let mut profile = FactorPnlProfile {
            base_currency: Currency::USD,
            factor_id: FactorId::new("rates"),
            position_ids: vec!["p".to_string(), "p".to_string()],
            shifts: vec![0.0],
            position_pnls: vec![vec![0.0, 0.0]],
        };
        assert!(profile.validate().is_err());
        profile.position_ids[1] = "q".to_string();
        assert!(profile.validate().is_ok());
        profile.shifts[0] = f64::INFINITY;
        assert!(profile.validate().is_err());
        profile.shifts[0] = 0.0;
        profile.position_pnls[0][1] = f64::NAN;
        assert!(profile.validate().is_err());
    }

    #[test]
    fn test_scenario_grid_construction() {
        let grid = ScenarioGrid::new(5).expect("five points form a valid symmetric grid");
        assert_eq!(grid.shifts().len(), 5);
        assert!((grid.shifts()[2]).abs() < 1e-12);
    }

    #[test]
    fn test_scenario_grid_minimum_points() {
        let grid = ScenarioGrid::new(3).expect("three points form the minimum valid grid");
        assert_eq!(grid.shifts(), &[-1.0, 0.0, 1.0]);
    }

    #[test]
    fn test_scenario_grid_rejects_too_few_points() {
        assert!(ScenarioGrid::new(2).is_err());
    }

    #[test]
    fn scenario_grid_rejects_more_than_max_points() {
        assert!(ScenarioGrid::new(ScenarioGrid::MAX_POINTS).is_ok());
        let err = ScenarioGrid::new(ScenarioGrid::MAX_POINTS + 2).expect_err("over the cap");
        assert!(err.to_string().contains("at most 1001 points"));
    }

    #[test]
    fn scenario_grid_rejects_even_point_counts() {
        let result = ScenarioGrid::new(4);
        assert!(
            result.is_err(),
            "scenario grid must reject even point counts"
        );
    }

    #[test]
    fn full_repricing_rejects_too_few_points() {
        let result = FullRepricingEngine::new(BumpSizeConfig::default(), 2);
        assert!(
            result.is_err(),
            "full repricing engine must return a validation error instead of panicking"
        );
    }

    #[test]
    fn test_full_repricing_engine_extracts_delta_from_profile() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market(as_of)?;
        let instrument = MockInstrument::new("curve-inst", "USD-OIS", 5.0, 10_000.0);
        let positions = vec![("curve-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
        let factors = vec![FactorDefinition {
            id: FactorId::new("rates"),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }];

        let engine = DeltaBasedEngine::new(BumpSizeConfig::default());
        let matrix =
            engine.compute_sensitivities(&positions, &factors, &market, as_of, Currency::USD)?;

        assert!((matrix.delta(0, 0).expect("in range") - 1.0).abs() < 1e-3);
        Ok(())
    }

    #[test]
    fn full_repricing_reprices_triangulated_fx_cross_for_any_leg_change() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_fx_market()?;
        let instrument = MockInstrument::fx_cross("eur-jpy", Currency::EUR, Currency::JPY, 1.0);
        let positions = vec![("eur-jpy".to_string(), &instrument as &dyn Instrument, 1.0)];
        let factors = vec![FactorDefinition {
            id: FactorId::new("usd-eur"),
            factor_type: FactorType::Fx,
            market_mapping: finstack_quant_factor::MarketMapping::FxRate {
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
    fn test_full_repricing_delta_normalizes_bump_size_override() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market(as_of)?;
        let instrument = MockInstrument::new("curve-inst", "USD-OIS", 5.0, 10_000.0);
        let positions = vec![("curve-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
        let factor_id = FactorId::new("rates");
        let factors = vec![FactorDefinition {
            id: factor_id.clone(),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }];

        let mut bump_config = BumpSizeConfig::default();
        bump_config.overrides.insert(factor_id, 5.0);
        let matrix = DeltaBasedEngine::new(bump_config).compute_sensitivities(
            &positions,
            &factors,
            &market,
            as_of,
            Currency::USD,
        )?;

        assert!(
            (matrix.delta(0, 0).expect("in range") - 1.0).abs() < 1e-3,
            "linear delta should be per bp, not scaled by the 5 bp override"
        );
        Ok(())
    }

    #[test]
    fn test_full_repricing_rejects_zero_bump_size() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market(as_of)?;
        let instrument = MockInstrument::new("curve-inst", "USD-OIS", 5.0, 10_000.0);
        let positions = vec![("curve-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
        let factor_id = FactorId::new("rates");
        let factors = vec![FactorDefinition {
            id: factor_id.clone(),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }];

        let mut bump_config = BumpSizeConfig::default();
        bump_config.overrides.insert(factor_id, 0.0);
        let result = DeltaBasedEngine::new(bump_config).compute_sensitivities(
            &positions,
            &factors,
            &market,
            as_of,
            Currency::USD,
        );

        assert!(
            result.is_err(),
            "zero bump size must return an error instead of a NaN delta"
        );
        Ok(())
    }

    #[test]
    fn full_repricing_reports_factor_errors_in_input_order() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market(as_of)?;
        let instrument = MockInstrument::new("curve-inst", "USD-OIS", 5.0, 10_000.0);
        let positions = vec![("curve-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
        let first_id = FactorId::new("first-invalid");
        let second_id = FactorId::new("second-invalid");
        let factors = vec![
            FactorDefinition {
                id: first_id.clone(),
                factor_type: FactorType::Rates,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![CurveId::new("USD-OIS")],
                    units: BumpUnits::RateBp,
                },
                description: None,
            },
            FactorDefinition {
                id: second_id.clone(),
                factor_type: FactorType::Rates,
                market_mapping: MarketMapping::CurveParallel {
                    curve_ids: vec![CurveId::new("USD-OIS")],
                    units: BumpUnits::RateBp,
                },
                description: None,
            },
        ];
        let mut bump_config = BumpSizeConfig::default();
        bump_config.overrides.insert(first_id, 0.0);
        bump_config.overrides.insert(second_id, 0.0);

        let error = FullRepricingEngine::new(bump_config, 5)?
            .compute_pnl_profiles(&positions, &factors, &market, as_of, Currency::USD)
            .expect_err("both factors are invalid");
        let message = error.to_string();
        assert!(
            message.contains("first-invalid"),
            "logical first factor must win: {message}"
        );
        assert!(
            !message.contains("second-invalid"),
            "later factor error must not win: {message}"
        );
        Ok(())
    }

    #[test]
    fn minor15_full_repricing_rejects_non_finite_base_pv() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market(as_of)?;
        let instrument = MockInstrument::non_finite_raw("bad-inst", "USD-OIS");
        let positions = vec![("bad-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
        let factors = vec![FactorDefinition {
            id: FactorId::new("rates"),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }];

        let err = FullRepricingEngine::new(BumpSizeConfig::default(), 5)?
            .compute_pnl_profiles(&positions, &factors, &market, as_of, Currency::USD)
            .expect_err("minor 15: non-finite base PV must fail fast");
        assert!(
            err.to_string().contains("minor 15"),
            "unexpected error: {err}"
        );
        Ok(())
    }

    #[test]
    fn test_full_repricing_engine_pnl_profiles_include_center_scenario() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market(as_of)?;
        let instrument = MockInstrument::new("curve-inst", "USD-OIS", 5.0, 10_000.0);
        let positions = vec![("curve-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
        let factors = vec![FactorDefinition {
            id: FactorId::new("rates"),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }];

        let profiles = FullRepricingEngine::new(BumpSizeConfig::default(), 5)?
            .compute_pnl_profiles(&positions, &factors, &market, as_of, Currency::USD)?;

        assert_eq!(profiles.len(), 1);
        let profile = &profiles[0];
        assert_eq!(profile.shifts, vec![-2.0, -1.0, 0.0, 1.0, 2.0]);
        assert!((profile.position_pnls[2][0]).abs() < 1e-12);
        Ok(())
    }

    #[test]
    fn full_repricing_reuses_base_pv_for_zero_shift() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market(as_of)?;
        let raw_calls = Arc::new(AtomicUsize::new(0));
        let money_calls = Arc::new(AtomicUsize::new(0));
        let mut instrument = MockInstrument::new("curve-inst", "USD-OIS", 5.0, 10_000.0);
        instrument.raw_value_calls = Some(Arc::clone(&raw_calls));
        instrument.money_value_calls = Some(Arc::clone(&money_calls));
        let positions = vec![("curve-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
        let factors = vec![FactorDefinition {
            id: FactorId::new("rates"),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }];

        let profiles = FullRepricingEngine::new(BumpSizeConfig::default(), 5)?
            .compute_pnl_profiles(&positions, &factors, &market, as_of, Currency::USD)?;

        assert_eq!(profiles[0].position_pnls[2], vec![0.0]);
        assert_eq!(
            raw_calls.load(Ordering::Relaxed),
            5,
            "one combined base raw PV plus four non-zero grid shocks should be priced"
        );
        assert_eq!(
            money_calls.load(Ordering::Relaxed),
            0,
            "currency validation must not trigger a second Money pricing call"
        );
        Ok(())
    }

    #[test]
    fn full_repricing_fails_closed_when_cross_currency_fx_is_missing() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market(as_of)?;
        let usd = MockInstrument::new("usd-inst", "USD-OIS", 5.0, 10_000.0);
        let mut eur = MockInstrument::new("eur-inst", "USD-OIS", 5.0, 10_000.0);
        eur.currency = Currency::EUR;
        let positions = vec![
            ("usd-pos".to_string(), &usd as &dyn Instrument, 1.0),
            ("eur-pos".to_string(), &eur as &dyn Instrument, 1.0),
        ];
        let factors = vec![FactorDefinition {
            id: FactorId::new("rates"),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }];

        let error = FullRepricingEngine::new(BumpSizeConfig::default(), 5)?
            .compute_pnl_profiles(&positions, &factors, &market, as_of, Currency::USD)
            .expect_err("cross-currency conversion without FX must fail");
        let message = error.to_string();
        assert!(
            message.contains("FX matrix") || message.contains("FX conversion"),
            "unexpected error: {message}"
        );
        Ok(())
    }

    #[test]
    fn full_repricing_skips_proven_unaffected_positions_with_parity() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market_with_other_curve(as_of)?;
        let affected_calls = Arc::new(AtomicUsize::new(0));
        let unaffected_calls = Arc::new(AtomicUsize::new(0));
        let mut affected = MockInstrument::new("affected", "USD-OIS", 5.0, 10_000.0);
        affected.raw_value_calls = Some(Arc::clone(&affected_calls));
        let mut unaffected = MockInstrument::new("unaffected", "USD-OTHER", 5.0, 10_000.0);
        unaffected.raw_value_calls = Some(Arc::clone(&unaffected_calls));
        let positions = vec![
            ("affected".to_string(), &affected as &dyn Instrument, 1.0),
            (
                "unaffected".to_string(),
                &unaffected as &dyn Instrument,
                1.0,
            ),
        ];
        let factors = vec![FactorDefinition {
            id: FactorId::new("rates"),
            factor_type: FactorType::Rates,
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
        let reference = MockInstrument::new("reference", "USD-OIS", 5.0, 10_000.0);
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
        assert_eq!(
            affected_calls.load(Ordering::Relaxed),
            2,
            "matrix extraction needs only the two central endpoints"
        );
        assert_eq!(
            unaffected_calls.load(Ordering::Relaxed),
            0,
            "a proven-unaffected sensitivity row needs no endpoint pricing"
        );
        Ok(())
    }

    #[test]
    fn full_repricing_reprices_dependency_failures_conservatively() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market_with_other_curve(as_of)?;
        let calls = Arc::new(AtomicUsize::new(0));
        let mut unresolved =
            MockInstrument::new("unresolved", "USD-OTHER", 5.0, 10_000.0).with_dependency_failure();
        unresolved.raw_value_calls = Some(Arc::clone(&calls));
        let positions = vec![(
            "unresolved".to_string(),
            &unresolved as &dyn Instrument,
            1.0,
        )];
        let factors = vec![FactorDefinition {
            id: FactorId::new("rates"),
            factor_type: FactorType::Rates,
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
            "failed dependency introspection must price both central endpoints"
        );
        Ok(())
    }

    #[test]
    fn full_repricing_routes_curve_mapping_by_actual_market_storage() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market_with_other_curve(as_of)?;
        let calls = Arc::new(AtomicUsize::new(0));
        let mut instrument = MockInstrument::new("custom", "USD-OTHER", 5.0, 10_000.0);
        instrument.raw_value_calls = Some(Arc::clone(&calls));
        let positions = vec![("custom".to_string(), &instrument as &dyn Instrument, 1.0)];
        let factors = vec![FactorDefinition {
            id: FactorId::new("custom"),
            factor_type: FactorType::Custom("curve".to_string()),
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

    #[test]
    fn sensitivity_extraction_prices_two_endpoints_independent_of_profile_grid() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market(as_of)?;
        let calls = Arc::new(AtomicUsize::new(0));
        let mut instrument = MockInstrument::new("counted", "USD-OIS", 5.0, 10_000.0);
        instrument.raw_value_calls = Some(Arc::clone(&calls));
        let positions = vec![("counted".to_string(), &instrument as &dyn Instrument, 1.0)];
        let factors = vec![FactorDefinition {
            id: FactorId::new("rates"),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }];
        let _reference = super::super::DeltaBasedEngine::new(BumpSizeConfig::default())
            .compute_sensitivities(&positions, &factors, &market, as_of, Currency::USD)?;
        assert_eq!(calls.swap(0, Ordering::Relaxed), 2);
        for points in [3, 5, 7] {
            let engine = FullRepricingEngine::new(BumpSizeConfig::default(), points)?;
            let profiles =
                engine.compute_pnl_profiles(&positions, &factors, &market, as_of, Currency::USD)?;
            assert_eq!(profiles[0].position_pnls.len(), points);
            assert_eq!(calls.swap(0, Ordering::Relaxed), points);
        }
        Ok(())
    }

    #[test]
    fn weighted_sensitivity_and_profile_overflow_fail_with_finite_endpoint_pvs() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market(as_of)?;
        let instrument = MockInstrument::new("large-weight", "USD-OIS", 5.0, 100_000.0);
        let positions = [(
            "large-weight".to_string(),
            &instrument as &dyn Instrument,
            1e308,
        )];
        let factors = [FactorDefinition {
            id: FactorId::new("rates"),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: None,
        }];
        let delta = super::super::DeltaBasedEngine::new(BumpSizeConfig::default());
        let error = delta
            .compute_sensitivities(&positions, &factors, &market, as_of, Currency::USD)
            .expect_err("finite endpoints must not produce an infinite weighted sensitivity");
        assert!(
            error
                .to_string()
                .contains("non-finite weighted sensitivity")
        );
        let full = FullRepricingEngine::new(BumpSizeConfig::default(), 5)?;
        let error = full
            .compute_pnl_profiles(&positions, &factors, &market, as_of, Currency::USD)
            .expect_err("weighted profile overflow must fail before JSON serialization");
        assert!(error.to_string().contains("non-finite weighted P&L"));
        Ok(())
    }

    #[test]
    fn non_finite_position_weights_fail_even_with_no_factors() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let market = test_market(as_of)?;
        let instrument = MockInstrument::new("invalid-weight", "USD-OIS", 5.0, 1.0);
        let delta = super::super::DeltaBasedEngine::new(BumpSizeConfig::default());
        let full = FullRepricingEngine::new(BumpSizeConfig::default(), 5)?;
        for weight in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let positions = [(
                "invalid-weight".to_string(),
                &instrument as &dyn Instrument,
                weight,
            )];
            let error = delta
                .compute_sensitivities(&positions, &[], &market, as_of, Currency::USD)
                .expect_err("invalid weight must fail before the empty factor pass");
            assert!(error.to_string().contains("weight must be finite"));
            assert!(
                full.compute_pnl_profiles(&positions, &[], &market, as_of, Currency::USD)
                    .is_err()
            );
        }
        Ok(())
    }
}
