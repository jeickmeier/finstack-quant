//! Horizon total return analysis.
//!
//! Composes [`ScenarioSpec`] application with P&L attribution to answer:
//! "If I hold this instrument under these market assumptions, what is my
//! decomposed total return?"
//!
//! The caller supplies a [`ScenarioSpec`] that may include a
//! [`OperationSpec::TimeRollForward`] (holding period) alongside any market
//! shocks (spread widening, rate shifts, vol changes, etc.).  The engine
//! applies the spec to construct a T₁ market state, then delegates to the
//! existing attribution framework to decompose the P&L.
//!
//! # Quick Start
//!
//! ```no_run
//! use finstack_quant_scenarios::compute_horizon_return;
//! use finstack_quant_scenarios::{OperationSpec, ScenarioSpec, TimeRollMode};
//! use finstack_quant_core::market_data::context::MarketContext;
//! use finstack_quant_valuations::instruments::Instrument;
//! use std::sync::Arc;
//! use time::macros::date;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let instrument: Arc<dyn Instrument> = todo!("your instrument");
//! let market = MarketContext::new();
//! let as_of = date!(2025-01-15);
//!
//! // Hold for 3 months, spreads widen 25bp
//! let scenario = ScenarioSpec {
//!     id: "hold_3m_spread_25".into(),
//!     name: None,
//!     description: None,
//!     operations: vec![
//!         OperationSpec::TimeRollForward {
//!             period: "3M".into(),
//!             apply_shocks: true,
//!             roll_mode: TimeRollMode::WeekendsOnlyModifiedFollowing,
//!             policy: finstack_quant_scenarios::TimeRollPolicy {
//!                 fixings: finstack_quant_scenarios::RollFixings::Project,
//!                 volatility: finstack_quant_scenarios::RollVolatility::Preserve,
//!                 carry: false,
//!                 hazard_rolls: vec![finstack_quant_scenarios::HazardRoll {
//!                     hazard_id: "AAPL-CDS".into(),
//!                     discount_curve_id: "USD-OIS".into(),
//!                     end_date: date!(2035-12-31),
//!                     max_abs_error: 1e-8,
//!                     max_days: 4500,
//!                 }],
//!             },
//!         },
//!         OperationSpec::CurveParallelBp {
//!             curve_kind: finstack_quant_scenarios::CurveKind::ParCDS,
//!             curve_id: "AAPL-CDS".into(),
//!             discount_curve_id: Some("USD-OIS".into()),
//!             bp: 25.0,
//!         },
//!     ],
//!     priority: 0,
//!     template_lineage: Vec::new(),
//!     resolution_mode: Default::default(),
//! };
//!
//! let controls = finstack_quant_scenarios::HorizonControls {
//!     model: None,
//!     method: finstack_quant_attribution::AttributionMethod::Parallel,
//!     execution_policy: finstack_quant_attribution::ExecutionPolicy::Parallel,
//!     full_cross_attribution: false, residual_abs: 1.0, residual_fraction: 0.001,
//!     calendar_id: None,
//! };
//! let result = compute_horizon_return(&instrument, &market, as_of, &scenario, controls, None)?;
//!
//! if let Some(rate) = result.total_return() {
//!     println!("Total return: {:.2}%", rate * 100.0);
//! }
//! println!("Carry: {}", result.get_attribution().carry);
//! println!("Credit P&L: {}", result.get_attribution().credit_curves_pnl);
//! # Ok(())
//! # }
//! ```

use std::sync::Arc;

use finstack_quant_attribution::{
    AttributionFactor, AttributionMethod, AttributionRequest, ExecutionPolicy, HorizonAttribution,
    PnlAttribution, attribute_horizon,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::dates::{Date, HolidayCalendar, calendar_by_id_strict};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};

use finstack_quant_valuations::instruments::{Instrument, PricingOptions};

use crate::engine::expand_hierarchy_operations;
use crate::{ApplicationReport, ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec};

/// Financial and execution elections for a single-instrument horizon.
///
/// Supply the method, scheduling policy, pairwise attribution flag and both
/// residual limits explicitly. Only the model and calendar are optional.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HorizonControls {
    /// Registered model for both endpoints and factor repricings.
    /// Omission uses the authored instrument's default pricing model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<finstack_quant_valuations::pricer::ModelKey>,
    /// Factor algorithm, with the ordered factors or Taylor controls when applicable.
    pub method: AttributionMethod,
    /// Schedule independent factor repricings. Waterfall always executes serially.
    pub execution_policy: ExecutionPolicy,
    /// Include all pairwise interactions in Parallel attribution. False for other methods.
    pub full_cross_attribution: bool,
    /// Inclusive nonnegative absolute residual budget in native mark currency units.
    pub residual_abs: f64,
    /// Inclusive nonnegative fractional budget on absolute headline P&L (0.01 = 1%).
    pub residual_fraction: f64,
    /// Exact built-in calendar identifier for a named adjustment, absent otherwise.
    pub calendar_id: Option<String>,
}

impl HorizonControls {
    // Convert the elected decimal fraction to percentage points exactly.
    // A binary product such as 0.29 * 100 can round below the 29% boundary.
    fn residual_percent(&self) -> crate::Result<f64> {
        use finstack_quant_core::decimal::{decimal_to_f64_nearest, f64_to_decimal};
        let percent = f64_to_decimal(self.residual_fraction)?
            .checked_mul(100.into())
            .ok_or_else(|| {
                crate::Error::Validation("unrepresentable horizon residual percentage".into())
            })?;
        let value = decimal_to_f64_nearest(percent);
        if f64_to_decimal(value)? != percent {
            return Err(crate::Error::Validation(
                "inexact horizon residual percentage".into(),
            ));
        }
        Ok(value)
    }

    fn validate(&self) -> crate::Result<()> {
        if !self.residual_abs.is_finite()
            || self.residual_abs < 0.0
            || !self.residual_fraction.is_finite()
            || self.residual_fraction < 0.0
        {
            return Err(crate::Error::Validation("horizon residual limits must be finite and nonnegative in native units and fractions".into()));
        }
        finstack_quant_core::decimal::f64_to_decimal(self.residual_abs)?;
        self.residual_percent()?;
        if self.full_cross_attribution && self.method != AttributionMethod::Parallel {
            return Err(crate::Error::Validation(
                "full cross attribution requires Parallel".into(),
            ));
        }
        self.method.validate()?;
        Ok(())
    }
}

/// Project an instrument through a scenario and attribute the resulting P&L.
///
/// # Arguments
///
/// * `instrument` - Instrument to price on the opening and scenario snapshots.
/// * `market` - Opening market snapshot from which the scenario is applied.
/// * `as_of` - Opening valuation date for cash flow accrual, time rolls, and pricing.
/// * `scenario` - Operations applied to the opening market. Instrument shocks are unsupported.
/// * `controls` - Elected attribution, independent schedule, native and fractional
///   residual limits and any named adjustment calendar.
/// * `config` - Numerical and rounding policy shared by scenario and attribution.
///   `None` uses [`FinstackConfig::default`].
///
/// # Errors
///
/// Propagates invalid scenarios, unknown calendars, missing market data, and
/// pricing or attribution failures. Rejects scenarios that mutate the
/// instrument collection (instrument price/spread and structured-credit
/// correlation shocks), because attribution prices one fixed instrument.
pub fn compute_horizon_return(
    instrument: &Arc<dyn Instrument>,
    market: &MarketContext,
    as_of: Date,
    scenario: &ScenarioSpec,
    controls: HorizonControls,
    config: Option<FinstackConfig>,
) -> crate::Result<HorizonResult> {
    let analyzer = HorizonAnalysis::new(controls, config.unwrap_or_default())?;
    analyzer.compute(instrument, market, as_of, scenario)
}

/// Breakeven of a horizon return against one parallel curve move.
///
/// Restoration checks the recorded size against the final direct curve
/// action. Reproducing the root requires the original market, instrument
/// and search interval.
#[derive(Debug, Clone, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HorizonBreakeven {
    /// Size of the parallel move, in basis points, at which the horizon P&L is
    /// zero: the carry over the horizon exactly offsets the move.
    shift_bp: f64,
    /// The horizon result at the breakeven move (the shift is solved to
    /// `1e-6 bp` x-tolerance, not a currency P&L residual tolerance).
    result: HorizonResult,
}

impl<'de> serde::Deserialize<'de> for HorizonBreakeven {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            shift_bp: f64,
            result: HorizonResult,
        }
        let wire = Wire::deserialize(deserializer)?;
        Self::checked(wire.shift_bp, wire.result).map_err(serde::de::Error::custom)
    }
}

impl HorizonBreakeven {
    fn checked(shift_bp: f64, result: HorizonResult) -> crate::Result<Self> {
        let invalid = || {
            crate::Error::Validation(
                "breakeven shift_bp must match the final direct parallel curve action".into(),
            )
        };
        // A validated HorizonResult has already checked each action against
        // its native before/after curve states, including a zero root.
        let report = result.get_scenario_report();
        let (last, prior) = report.actions.split_last().ok_or_else(invalid)?;
        let OperationSpec::CurveParallelBp {
            curve_kind,
            curve_id,
            bp,
            ..
        } = &last.curve.as_ref().ok_or_else(invalid)?.request
        else {
            return Err(invalid());
        };
        if !shift_bp.is_finite()
            || bp.to_bits() != shift_bp.to_bits()
            || report.user_operations.checked_sub(1) != Some(last.operation_index)
            || report
                .hierarchy_selections
                .iter()
                .any(|row| row.operation_index == last.operation_index)
            || prior
                .iter()
                .filter_map(|row| row.curve.as_ref())
                .any(|curve| {
                    matches!(
                        &curve.request,
                        OperationSpec::CurveParallelBp { curve_kind: kind, curve_id: id, .. }
                            if kind == curve_kind && id == curve_id
                    )
                })
        {
            return Err(invalid());
        }
        // Every selected template block must finish before the appended move.
        crate::templates::registry::validate_blocks(
            &report.template_lineage,
            last.operation_index,
            |_, _, _| Ok(()),
        )?;
        Ok(Self { shift_bp, result })
    }

    /// Solved signed parallel move in basis points, including a zero endpoint.
    pub fn get_shift_bp(&self) -> f64 {
        self.shift_bp
    }

    /// Checked horizon calculated with the solved parallel move.
    pub fn get_result(&self) -> &HorizonResult {
        &self.result
    }

    /// Project the breakeven shift and its horizon result into one table row.
    ///
    /// Prepends `shift_bp` (basis points at which horizon P&L is zero) before
    /// the columns of [`HorizonResult::to_table`].
    ///
    /// # Errors
    ///
    /// Rejects an invalid table envelope.
    pub fn to_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let mut columns = vec![TableColumn::new(
            "shift_bp",
            TableColumnData::Float64(vec![self.shift_bp]),
        )];
        columns.extend(self.result.to_table()?.into_parts().0);
        TableEnvelope::new(columns, Default::default())
    }
}

/// Find the parallel curve move that makes an instrument's horizon P&L zero.
///
/// Appends `shift`, with its size replaced by the trial size, to the
/// operations of `scenario` and solves for the size at which the horizon P&L
/// of [`compute_horizon_return`] is zero. A `par_cds` shift moves the CDS
/// quotes and recalibrates the hazard curve, so the breakeven is a spread
/// widening on the quote basis. The P&L, not the return, is solved, so the
/// solve also works on a negative mark.
///
/// # Arguments
///
/// * `instrument` - Instrument held over the horizon.
/// * `market` - Opening market snapshot.
/// * `as_of` - Opening valuation date.
/// * `scenario` - The horizon without the move, usually a
///   [`OperationSpec::TimeRollForward`] holding period plus any other fixed
///   moves. It must not already contain a parallel move of the curve `shift`
///   names, directly or through the hierarchy, and a roll must apply shocks.
///   Any [`OperationSpec::CurveNodeBp`] on the same curve is permitted and
///   stays fixed, so the solver finds the additional parallel shift on top of
///   that node move. For a catalogue template or component, first call
///   [`crate::compose_scenarios`] with a distinct trial ID. The result
///   retains that ID and the selected source blocks.
/// * `shift` - A [`OperationSpec::CurveParallelBp`] naming the curve to move.
///   Its `bp` is the far end of the search: the breakeven is sought between
///   0 bp and `bp` (for example 200 bp for a widening up to 200 bp, or
///   -200 bp for a tightening).
/// * `config` - Numerical and rounding policy. `None` uses
///   [`FinstackConfig::default`].
/// * `controls` - Attribution, scheduling, residual admission and calendar
///   applied to every trial and the final solution.
///
/// # Errors
///
/// Returns a validation error when `shift` is not a nonzero
/// `CurveParallelBp`, when `scenario` already moves the same curve in parallel
/// (the solved size would be the extra move, not the breakeven) or holds a roll
/// with `apply_shocks = false` (the engine would skip the move); a solver
/// error when the horizon P&L does not change sign
/// between 0 bp and `bp` (no breakeven in the range), and propagates every
/// error of [`compute_horizon_return`].
pub fn horizon_breakeven(
    instrument: &Arc<dyn Instrument>,
    market: &MarketContext,
    as_of: Date,
    scenario: &ScenarioSpec,
    shift: &OperationSpec,
    controls: HorizonControls,
    config: Option<FinstackConfig>,
) -> crate::Result<HorizonBreakeven> {
    let OperationSpec::CurveParallelBp {
        curve_kind: shift_kind,
        curve_id: shift_id,
        bp: far_bp,
        ..
    } = shift
    else {
        return Err(crate::Error::Validation(format!(
            "horizon_breakeven solves a curve_parallel_bp shift, got {}",
            shift.kind()
        )));
    };
    if !far_bp.is_finite() || *far_bp == 0.0 {
        return Err(crate::Error::Validation(
            "the shift's bp is the far end of the breakeven search and must be finite and nonzero"
                .into(),
        ));
    }
    shift.validate()?;
    scenario.validate()?;
    if !scenario.template_lineage.is_empty()
        && crate::templates::registry::validate_identity(
            &scenario.id,
            &scenario.template_lineage,
            scenario.operations.len(),
        )?
        .is_some()
    {
        return Err(crate::Error::Validation(format!(
            "breakeven appends a move to '{}'. Use compose_scenarios with a distinct scenario ID for the trial and result",
            scenario.id
        )));
    }
    let analyzer = HorizonAnalysis::new(controls, config.unwrap_or_default())?;
    analyzer.resolve_calendar()?;
    validate_market_only(scenario)?;
    let expanded =
        expand_hierarchy_operations(&scenario.operations, market, scenario.resolution_mode)?;
    for operation in expanded.operations.iter() {
        match operation {
            OperationSpec::CurveParallelBp {
                curve_kind,
                curve_id,
                bp,
                ..
            } if curve_kind == shift_kind && curve_id == shift_id => {
                return Err(crate::Error::Validation(format!(
                    "scenario '{}' already shifts {curve_kind:?} curve '{curve_id}' by {bp} bp; \
                     remove that operation and let horizon_breakeven solve for the whole move",
                    scenario.id
                )));
            }
            OperationSpec::TimeRollForward {
                apply_shocks: false,
                ..
            } => {
                return Err(crate::Error::Validation(format!(
                    "scenario '{}' rolls with apply_shocks = false, so the searched shift would \
                     never be applied; set apply_shocks = true",
                    scenario.id
                )));
            }
            _ => {}
        }
    }
    let at = |shift_bp: f64| -> crate::Result<HorizonResult> {
        let mut trial = scenario.clone();
        let mut operation = shift.clone();
        if let OperationSpec::CurveParallelBp { bp, .. } = &mut operation {
            *bp = shift_bp;
        }
        trial.operations.push(operation);
        analyzer.compute(instrument, market, as_of, &trial)
    };
    let solver = finstack_quant_core::math::solver::BrentSolver::new(1e-6, 100)?;
    let shift_bp = solver.solve_in_bracket(
        |shift_bp| {
            at(shift_bp)
                .map(|result| result.attribution.total_pnl.amount())
                .map_err(finstack_quant_core::Error::from)
        },
        0.0,
        *far_bp,
    )?;
    HorizonBreakeven::checked(shift_bp, at(shift_bp)?)
}

/// Reject non-market actions before hierarchy binding, roll or pricing.
fn validate_market_only(scenario: &ScenarioSpec) -> crate::Result<()> {
    if let Some(op) = scenario
        .operations
        .iter()
        .find(|op| op.mutates_instruments() || op.is_statement())
    {
        return Err(crate::Error::Validation(format!(
            "{} is not supported by HorizonAnalysis because attribution prices a fixed instrument under market-only scenarios.",
            op.kind()
        )));
    }
    Ok(())
}

struct HorizonAnalysis {
    controls: HorizonControls,
    engine: ScenarioEngine,
}

impl HorizonAnalysis {
    fn new(controls: HorizonControls, config: FinstackConfig) -> crate::Result<Self> {
        controls.validate()?;
        Ok(Self {
            controls,
            engine: ScenarioEngine::with_config(config),
        })
    }

    /// Pricing options carrying this analyzer's configuration and the
    /// engine's recalibration provider.
    fn pricing_options(&self) -> PricingOptions {
        let mut options = self.engine.pricing_options();
        options.model = self.controls.model;
        options
    }

    /// Resolve the configured calendar identifier against core's built-in calendar registry.
    ///
    /// # Errors
    ///
    /// Propagates core's calendar-not-found error (which includes suggestions)
    /// when the identifier does not name a built-in calendar.
    fn resolve_calendar(&self) -> crate::Result<Option<&'static dyn HolidayCalendar>> {
        let Some(id) = self.controls.calendar_id.as_ref() else {
            return Ok(None);
        };
        Ok(Some(calendar_by_id_strict(id.as_str())?))
    }
}

/// Cash-aware holding return and its ACT/365F annual equivalent.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("required" = ["total_return", "annualized_return"]))]
pub struct HorizonReturns {
    /// Signed P&L divided by positive opening capital, or `None` without a positive base.
    pub total_return: Option<f64>,
    /// Annual decimal return, unavailable without positive elapsed days,
    /// positive opening capital or when losses exceed opening capital.
    pub annualized_return: Option<f64>,
}

/// Normalize a holder's cash-aware P&L over a civil-date interval.
///
/// # Arguments
///
/// * `initial_value` - Exact opening holder mark in native currency. A zero or
///   negative mark leaves both returns unavailable.
/// * `total_pnl` - Signed closing less opening holder marks plus settled cash,
///   already in the opening mark's currency. Losses may exceed the opening mark.
/// * `start` - Civil date of the opening mark, excluded from elapsed days.
/// * `end` - Civil date of the closing mark, included in elapsed days. A
///   same-day interval has a holding return but no annual equivalent.
///
/// # Errors
///
/// Rejects mixed currencies and a closing date before the opening date.
/// An unrepresentable annual equivalent, including a positive remainder
/// rounding to a reported total loss, is a computation error.
pub fn normalize_horizon_return(
    initial_value: Money,
    total_pnl: Money,
    start: Date,
    end: Date,
) -> crate::Result<HorizonReturns> {
    use std::cmp::Ordering;
    let days = (end - start).whole_days();
    if days < 0 {
        return Err(crate::Error::Validation(
            "horizon end precedes start".into(),
        ));
    }
    // This comparison checks currency even when the denominator is unavailable.
    // Classify terminal wealth in Money before a ratio can round to -1.
    let growth = total_pnl.checked_cmp(initial_value.checked_neg())?;
    let total_return = holding_ratio(initial_value, total_pnl)?;
    let annualized_return = match (total_return, growth) {
        (None, _) | (_, Ordering::Less) => None,
        _ if days == 0 => None,
        (_, Ordering::Equal) => Some(-1.0),
        (Some(rate), Ordering::Greater) => {
            let years = days as f64 / 365.0;
            let metric = "annualized horizon return";
            let annual = if rate < -0.25 {
                // Recover positive capital before projecting it to binary64.
                let ending = initial_value.checked_add(total_pnl)?;
                finstack_quant_core::math::growth::annualize_positive_ratio(
                    initial_value.amount(),
                    ending.amount(),
                    years,
                    metric,
                )?
            } else {
                // Preserve tiny changes and avoid summing two large gains.
                finstack_quant_core::math::growth::annualize_log_growth(
                    finstack_quant_core::math::elementary::log1p(rate),
                    false,
                    years,
                    metric,
                )?
            };
            Some(annual)
        }
    };
    Ok(HorizonReturns {
        total_return,
        annualized_return,
    })
}

fn holding_ratio(initial_value: Money, value: Money) -> crate::Result<Option<f64>> {
    if initial_value.amount_decimal() <= Default::default() {
        let _ = value.checked_cmp(initial_value)?;
        return Ok(None);
    }
    Ok(Some(value.ratio(initial_value)?))
}

/// Result of a horizon total return computation.
///
/// Wraps a [`PnlAttribution`] with scenario context and convenience
/// accessors for total return percentage and annualized return.
#[derive(Debug, Clone, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HorizonResult {
    /// Full factor-decomposed P&L from the attribution framework.
    attribution: PnlAttribution,
    /// Initial instrument value at (market_t0, as_of_t0).
    initial_value: Money,
    /// Closing instrument value at the simulated market and valuation date.
    terminal_value: Money,
    /// Signed product period cash including principal in native mark currency.
    settlement_cash: Money,
    /// Attribution, scheduling and residual elections used for this result.
    controls: HorizonControls,
    /// Number of calendar days in the horizon (`None` if no time-roll in spec).
    horizon_days: Option<i64>,
    /// Report from scenario engine application.
    scenario_report: ApplicationReport,
    // Derived once from the admitted monetary fields, never restored from the wire.
    #[serde(skip)]
    summary: HorizonSummary,
}

impl<'de> serde::Deserialize<'de> for HorizonResult {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        // Hosts may attach these three display projections. Never treat them as
        // economic inputs, and do not admit any other undeclared report fields.
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            attribution: PnlAttribution,
            initial_value: Money,
            terminal_value: Money,
            settlement_cash: Money,
            controls: HorizonControls,
            horizon_days: Option<i64>,
            scenario_report: ApplicationReport,
            #[serde(rename = "summary")]
            _summary: Option<serde::de::IgnoredAny>,
            #[serde(rename = "explain")]
            _explain: Option<serde::de::IgnoredAny>,
            #[serde(rename = "attributionBuckets")]
            _buckets: Option<serde::de::IgnoredAny>,
        }
        let wire = Wire::deserialize(deserializer)?;
        let result = Self {
            summary: HorizonSummary::compute(wire.initial_value, &wire.attribution)
                .map_err(serde::de::Error::custom)?,
            attribution: wire.attribution,
            initial_value: wire.initial_value,
            terminal_value: wire.terminal_value,
            settlement_cash: wire.settlement_cash,
            controls: wire.controls,
            horizon_days: wire.horizon_days,
            scenario_report: wire.scenario_report,
        };
        result.validate().map_err(serde::de::Error::custom)?;
        Ok(result)
    }
}

impl HorizonAnalysis {
    /// Compute horizon total return under a scenario.
    ///
    /// Applies the [`ScenarioSpec`] to the provided market context (cloned
    /// internally) and runs P&L attribution between the original and
    /// scenario-modified states.
    ///
    /// The spec may include a [`crate::spec::OperationSpec::TimeRollForward`]
    /// to define the holding period.  If no time-roll is present, the
    /// analysis is a pure mark-to-scenario (carry will be zero, `horizon_days`
    /// will be `None`).
    ///
    /// Horizon analysis supports market-state scenarios. It rejects operations
    /// that mutate the instrument collection itself, including instrument
    /// price/spread shocks and structured-credit correlation shocks, because
    /// attribution prices the same instrument instance at both `t0` and `t1`.
    /// Apply those instrument-scoped changes before calling this method, or use
    /// a market-only horizon scenario.
    ///
    /// Metrics-based attribution calculates the canonical registry's applicable
    /// subset of default attribution metrics at the opening snapshot. Metrics
    /// unsupported by the instrument type are omitted; selected metric
    /// calculation failures propagate. Terminal pricing does not request metrics.
    ///
    /// # Errors
    ///
    /// Returns an error if scenario application or attribution fails (e.g.
    /// missing market data for a curve referenced in the spec), if the
    /// scenario contains an instrument-scoped operation unsupported by horizon
    /// attribution, or if the configured calendar identifier does not name a built-in
    /// calendar.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Instrument whose cash flows, dependencies, or value are evaluated.
    /// * `market_t0` - Opening market snapshot used as the attribution or scenario baseline.
    /// * `as_of_t0` - Opening ISO-8601 valuation date for the attribution interval.
    /// * `scenario` - Scenario definition applied to the baseline model or market state.
    pub(crate) fn compute(
        &self,
        instrument: &Arc<dyn Instrument>,
        market_t0: &MarketContext,
        as_of_t0: Date,
        scenario: &ScenarioSpec,
    ) -> crate::Result<HorizonResult> {
        scenario.validate()?;
        validate_market_only(scenario)?;

        let calendar = self.resolve_calendar()?;
        let mut market_t1 = market_t0.clone();
        let mut ctx = ExecutionContext {
            market: &mut market_t1,
            model: None,
            instruments: None,
            calendar,
            as_of: as_of_t0,
        };

        let (scenario_report, pre_shock) =
            self.engine
                .apply_for_attribution(scenario, &mut ctx, Some(instrument.as_ref()))?;
        let as_of_t1 = ctx.as_of;

        // An explicit identity roll and an omitted roll have distinct provenance.
        let horizon_days = scenario_report.time_roll.as_ref().map(|roll| roll.days);

        let HorizonAttribution {
            attribution,
            settlement_cash,
        } = self.run_attribution(
            instrument,
            market_t0,
            pre_shock.as_ref(),
            &market_t1,
            as_of_t0,
            as_of_t1,
        )?;

        let (Some(initial_value), Some(terminal_value)) = (attribution.pv_t0, attribution.pv_t1)
        else {
            return Err(crate::Error::Internal(
                "attribution did not stamp its endpoint values".into(),
            ));
        };
        let result = HorizonResult {
            summary: HorizonSummary::compute(initial_value, &attribution)?,
            attribution,
            initial_value,
            terminal_value,
            settlement_cash,
            controls: self.controls.clone(),
            horizon_days,
            scenario_report,
        };
        result.validate()?;
        Ok(result)
    }

    /// Dispatch P&L attribution using the elected method and scheduling policy.
    fn run_attribution(
        &self,
        instrument: &Arc<dyn Instrument>,
        market_t0: &MarketContext,
        pre_shock: Option<&MarketContext>,
        market_t1: &MarketContext,
        as_of_t0: Date,
        as_of_t1: Date,
    ) -> crate::Result<HorizonAttribution> {
        let pricing_options = self.pricing_options();
        let request = AttributionRequest {
            execution_policy: self.controls.execution_policy,
            full_cross_attribution: self.controls.full_cross_attribution,
            tolerance_abs: Some(self.controls.residual_abs),
            tolerance_pct: Some(self.controls.residual_percent()?),
            pricing_options: Some(&pricing_options),
            // A roll publishes no closing prices: observed levels stay held.
            simulated_closing: true,
            pre_shock,
            ..AttributionRequest::new(
                instrument,
                market_t0,
                market_t1,
                as_of_t0,
                as_of_t1,
                self.engine.get_config(),
            )
        };
        Ok(attribute_horizon(&self.controls.method, &request)?)
    }
}

/// An omitted Waterfall stage must be proved irrelevant using the declared
/// pricing inputs at both endpoints. Equal marks can mask offsetting changes.
fn changed_factor(
    target: &crate::ScenarioMarketTarget,
    deps: &finstack_quant_valuations::instruments::MarketDependencies,
) -> Option<AttributionFactor> {
    use crate::{CurveKind, ScenarioMarketTarget as Target};
    use AttributionFactor as Factor;
    let (factor, active) = match target {
        Target::Curve {
            curve_kind,
            curve_id,
        } => match curve_kind {
            // A discount source can also own a derived forward projection.
            CurveKind::Discount => (
                Factor::RatesCurves,
                deps.curves.discount_curves.contains(curve_id)
                    || !deps.curves.forward_curves.is_empty()
                    || deps.curves.credit_curves.contains(curve_id),
            ),
            CurveKind::Forward => (
                Factor::RatesCurves,
                deps.curves.forward_curves.contains(curve_id),
            ),
            CurveKind::Commodity => (
                Factor::MarketScalars,
                deps.curves.forward_curves.contains(curve_id),
            ),
            CurveKind::ParCDS | CurveKind::HazardIntensity => (
                Factor::CreditCurves,
                deps.curves.credit_curves.contains(curve_id) || !deps.credit_index_ids.is_empty(),
            ),
            CurveKind::Inflation => (
                Factor::InflationCurves,
                deps.curves.inflation_curves.contains(curve_id),
            ),
        },
        Target::EquityPrice { spot_id } => {
            let scalar = deps
                .market_scalar_ids
                .iter()
                .any(|id| id == spot_id.as_str());
            if !scalar
                && deps
                    .volatility_dependencies
                    .iter()
                    .any(|dep| dep.vol_surface_id.as_str() == spot_id.as_str())
            {
                (Factor::Volatility, true)
            } else {
                (Factor::MarketScalars, scalar)
            }
        }
        Target::VolSurface { vol_surface_id } => (
            Factor::Volatility,
            deps.volatility_dependencies
                .iter()
                .any(|dep| &dep.vol_surface_id == vol_surface_id),
        ),
        // A directed edge can affect an indirect FX quote. Correlation and
        // volatility-index dependencies lack exhaustive declaration keys.
        Target::Fx { .. } => (Factor::Fx, !deps.fx_pairs.is_empty()),
        Target::BaseCorrelation { .. } => (Factor::Correlations, true),
        Target::VolatilityIndex { .. } => (Factor::Volatility, true),
    };
    (active || *deps == Default::default()).then_some(factor)
}

impl HorizonResult {
    fn validate(&self) -> crate::Result<()> {
        self.controls.validate()?;
        self.scenario_report.validate_evidence()?;
        if self.scenario_report.statements.is_some()
            || self.scenario_report.applied_shocks.iter().any(|shock| {
                matches!(
                    shock.applies_to,
                    crate::AppliedShockTarget::Instruments { .. }
                )
            })
        {
            return Err(crate::Error::Validation(
                "horizon report contains a non-market action".into(),
            ));
        }
        let calendar_id = self
            .controls
            .calendar_id
            .as_deref()
            .map(finstack_quant_core::dates::canonical_calendar_id)
            .transpose()?;
        if let Some(roll) = &self.scenario_report.time_roll
            && roll.calendar_id != calendar_id
        {
            return Err(crate::Error::Validation(
                "horizon adjustment calendar disagrees with the roll report".into(),
            ));
        }
        let pnl = &self.attribution;
        let meta = &pnl.meta;
        let (Some(opening), Some(closing)) = (&meta.opening_provenance, &meta.closing_provenance)
        else {
            return Err(crate::Error::Validation(
                "missing horizon pricing provenance".into(),
            ));
        };
        if opening
            .scenario_price_shock_decimal
            .is_some_and(|shock| !shock.is_finite() || shock < -1.0)
            || opening.requested_as_of != meta.t0
            || closing.requested_as_of != meta.t1
            || opening.model != closing.model
            || opening.scenario_price_shock_decimal != closing.scenario_price_shock_decimal
            || self
                .controls
                .model
                .is_some_and(|model| model != opening.model)
        {
            return Err(crate::Error::Validation(
                "inconsistent horizon pricing provenance".into(),
            ));
        }
        if let AttributionMethod::Waterfall(order) = &self.controls.method {
            for target in self.scenario_report.net_shock_targets()? {
                for stamp in [opening, closing] {
                    if let Some(factor) = changed_factor(target, &stamp.market_dependencies)
                        && !order.contains(&factor)
                    {
                        return Err(crate::Error::Validation(format!(
                            "horizon waterfall omits changed {factor:?} source {}",
                            target.id_label()
                        )));
                    }
                }
            }
        }
        let span = (meta.t1 - meta.t0).whole_days();
        let dates_match = match (&self.scenario_report.time_roll, self.horizon_days) {
            (Some(roll), Some(days)) => {
                days == span
                    && days >= 0
                    && roll.days == days
                    && roll.old_date == meta.t0
                    && roll.new_date == meta.t1
            }
            (None, None) => span == 0,
            _ => false,
        };
        let execution_policy = match &self.controls.method {
            AttributionMethod::Waterfall(_) => Some(ExecutionPolicy::Serial),
            AttributionMethod::MetricsBased => None,
            AttributionMethod::Parallel | AttributionMethod::Taylor(_) => {
                Some(self.controls.execution_policy)
            }
        };
        if pnl.result_invalid
            || !dates_match
            || meta.instrument_id.trim().is_empty()
            || meta.method != self.controls.method
            || meta.full_cross_attribution
                != (meta.method == AttributionMethod::Parallel)
                    .then_some(self.controls.full_cross_attribution)
            || meta.execution_policy != execution_policy
            || meta.tolerance_abs.to_bits() != self.controls.residual_abs.to_bits()
            || meta.tolerance_pct.to_bits() != self.controls.residual_percent()?.to_bits()
        {
            return Err(crate::Error::Validation(
                "inconsistent horizon dates or attribution elections".into(),
            ));
        }
        let mtm = self.terminal_value.checked_sub(self.initial_value)?;
        if pnl.pv_t0 != Some(self.initial_value)
            || pnl.pv_t1 != Some(self.terminal_value)
            || pnl.mark_to_market_pnl != Some(mtm)
            || mtm.checked_add(self.settlement_cash)? != pnl.total_pnl
            || !pnl.fx_translation_pnl.amount_decimal().is_zero()
            || (span == 0 && !self.settlement_cash.amount_decimal().is_zero())
        {
            return Err(crate::Error::Validation(
                "horizon holder marks and cash do not reconcile".into(),
            ));
        }
        let mut verified = pnl.clone();
        self.validate_method_evidence()?;
        pnl.validate_horizon_cross_factors()?;
        verified.compute_residual()?;
        if verified.residual != pnl.residual || verified.meta.residual_pct != meta.residual_pct {
            return Err(crate::Error::Validation(
                "horizon attribution buckets do not reconcile".into(),
            ));
        }
        if !pnl.residual_within_tolerance(None, None) {
            return Err(crate::Error::Validation(format!(
                "horizon residual {} exceeds both the {} native and {} fractional limits for total {}",
                pnl.residual,
                self.controls.residual_abs,
                self.controls.residual_fraction,
                pnl.total_pnl
            )));
        }
        Ok(())
    }

    // This is a native, single-instrument result. Portfolio aggregations have
    // a different evidence contract and do not pass through this projection.
    fn validate_method_evidence(&self) -> crate::Result<()> {
        let pnl = &self.attribution;
        if pnl.credit_factor_detail.is_some()
            || pnl.credit_carry_decomposition.is_some()
            || !pnl.model_params_pnl.amount_decimal().is_zero()
            || (pnl.meta.t0 == pnl.meta.t1 && !pnl.carry.amount_decimal().is_zero())
        {
            return Err(crate::Error::Validation(
                "unexpected horizon attribution detail for the elected method".into(),
            ));
        }
        // SCENARIOS-015 elects gross holder carry without a quote/yield
        // partition or a financing overlay, for every attribution method.
        let valid_carry = pnl.carry_detail.as_ref().is_some_and(|detail| {
            detail.total == pnl.carry
                && detail.coupon_income.is_none()
                && detail.pull_to_par.is_none()
                && detail.roll_down.is_none()
                && detail.funding_cost.is_none()
        });
        if !valid_carry {
            return Err(crate::Error::Validation(
                "horizon gross carry detail does not reconcile".into(),
            ));
        }
        pnl.validate_horizon_sensitivities(self.settlement_cash)?;
        if let AttributionMethod::Waterfall(order) = &self.controls.method {
            self.validate_waterfall(order)?;
        } else if !pnl.waterfall_steps.is_empty() {
            return Err(crate::Error::Validation(
                "unexpected horizon waterfall steps".into(),
            ));
        }
        Ok(())
    }

    fn validate_waterfall(&self, order: &[AttributionFactor]) -> crate::Result<()> {
        let pnl = &self.attribution;
        if pnl.waterfall_steps.len() != order.len()
            || pnl.cross_factor_detail.is_some()
            || finstack_quant_attribution::default_waterfall_order()
                .iter()
                .any(|factor| {
                    !order.contains(factor)
                        && !pnl.get_factor_pnl(factor).amount_decimal().is_zero()
                })
        {
            return Err(crate::Error::Validation(
                "horizon waterfall does not cover the elected factors".into(),
            ));
        }
        let mut running = self.initial_value;
        for (index, (step, factor)) in pnl.waterfall_steps.iter().zip(order).enumerate() {
            // The simulated ledger is fixed at opening. All settled cash is
            // included once in Carry, outside the price-only running values.
            let all_in = if *factor == AttributionFactor::Carry {
                step.step_pnl.checked_add(self.settlement_cash)?
            } else {
                step.step_pnl
            };
            if step.step_index != index
                || &step.factor != factor
                || step.pv_before != running
                || step.pv_after.checked_sub(step.pv_before)? != step.step_pnl
                || pnl.get_factor_pnl(factor) != all_in
            {
                return Err(crate::Error::Validation(format!(
                    "inconsistent horizon waterfall step {index}"
                )));
            }
            running = step.pv_after;
        }
        if running != self.terminal_value || !pnl.residual.amount_decimal().is_zero() {
            return Err(crate::Error::Validation(
                "horizon waterfall does not reach the closing holder value".into(),
            ));
        }
        Ok(())
    }

    /// Factor attribution underlying the admitted product marks and period cash.
    pub fn get_attribution(&self) -> &PnlAttribution {
        &self.attribution
    }

    /// Signed opening instrument mark in the instrument's native currency.
    pub fn get_initial_value(&self) -> Money {
        self.initial_value
    }

    /// Closing instrument mark at the simulated valuation date.
    pub fn get_terminal_value(&self) -> Money {
        self.terminal_value
    }

    /// Signed product period cash in the native currency, including principal.
    pub fn get_settlement_cash(&self) -> Money {
        self.settlement_cash
    }

    /// Pricing and attribution elections used to qualify this result.
    pub fn get_controls(&self) -> &HorizonControls {
        &self.controls
    }

    /// Elapsed civil days, including zero for an identity roll and absent without a roll.
    pub fn get_horizon_days(&self) -> Option<i64> {
        self.horizon_days
    }

    /// Operations, evidence, warnings and any roll used to prepare the closing market.
    pub fn get_scenario_report(&self) -> &ApplicationReport {
        &self.scenario_report
    }

    /// Cash-aware P&L as a decimal fraction of positive opening capital.
    ///
    /// A zero or negative opening mark leaves this unavailable. The monetary
    /// P&L remains available, including losses beyond opening capital.
    pub fn total_return(&self) -> Option<f64> {
        self.summary.total_return
    }

    /// ACT/365F annual equivalent of the holder return.
    ///
    /// Unavailable without positive opening capital and elapsed days, or
    /// when losses exceed opening capital. Exact wipeout gives `Some(-1.0)`.
    /// An unrepresentable calculation fails the horizon request on admission.
    pub fn annualized_return(&self) -> Option<f64> {
        self.summary.annualized_return
    }

    /// A single factor's signed P&L divided by positive opening capital.
    ///
    /// Unavailable for a zero or negative opening mark.
    ///
    /// # Arguments
    /// * `factor` - Attribution component to normalize in the opening mark's currency.
    pub fn factor_contribution(&self, factor: &AttributionFactor) -> Option<f64> {
        self.summary
            .factor_contributions
            .get(factor)
            .copied()
            .flatten()
    }

    /// Project the horizon result and its scenario counters into one table row.
    ///
    /// The row of [`Self::compare`] for this result alone.
    ///
    /// # Errors
    ///
    /// Rejects an invalid table envelope.
    pub fn to_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        Self::compare([self])
    }

    /// Project several horizon results side by side, one row each in input order.
    ///
    /// Columns: `initial_value`, `terminal_value`, `currency` (of the opening
    /// value), `total_pnl`, `total_return`, `annualized_return`,
    /// `horizon_days`, then `<factor>_contribution` for every
    /// [`AttributionFactor`] in the default waterfall order (`carry`,
    /// `rates_curves`, `credit_curves`, `inflation_curves`, `correlations`,
    /// `fx`, `volatility`, `model_parameters`, `market_scalars`): the factor's
    /// P&L as a decimal fraction of the initial value, as
    /// [`Self::factor_contribution`] reports it. Next come the scenario
    /// counters `user_operations`, `expanded_operations`,
    /// `operations_applied` and `warning_count`, followed by cross-factor,
    /// residual and reporting FX contributions and the FX translation flag.
    /// Endpoint values and P&L keep their original amounts. Unavailable
    /// returns, contributions and omitted horizon days are null.
    ///
    /// # Arguments
    ///
    /// * `results` - Horizon results in the intended row order. An empty
    ///   input gives the same columns with zero rows.
    ///
    /// # Errors
    ///
    /// Rejects an invalid table envelope.
    pub fn compare<'a>(
        results: impl IntoIterator<Item = &'a Self>,
    ) -> finstack_quant_core::Result<TableEnvelope> {
        let rows: Vec<&Self> = results.into_iter().collect();
        let floats = |name: &str, value: &dyn Fn(&Self) -> f64| {
            TableColumn::new(
                name,
                TableColumnData::Float64(rows.iter().map(|row| value(row)).collect()),
            )
        };
        let count = |name: &str, value: &dyn Fn(&ApplicationReport) -> usize| {
            TableColumn::new(
                name,
                TableColumnData::Int64(
                    rows.iter()
                        .map(|row| i64::try_from(value(&row.scenario_report)).unwrap_or(i64::MAX))
                        .collect(),
                ),
            )
        };
        let mut columns = vec![
            floats("initial_value", &|row| row.initial_value.amount()),
            floats("terminal_value", &|row| row.terminal_value.amount()),
            TableColumn::new(
                "currency",
                TableColumnData::String(
                    rows.iter()
                        .map(|row| row.initial_value.currency().to_string())
                        .collect(),
                ),
            ),
            floats("total_pnl", &|row| row.attribution.total_pnl.amount()),
            TableColumn::new(
                "total_return",
                TableColumnData::NullableFloat64(
                    rows.iter().map(|row| row.total_return()).collect(),
                ),
            ),
            TableColumn::new(
                "annualized_return",
                TableColumnData::NullableFloat64(
                    rows.iter().map(|row| row.annualized_return()).collect(),
                ),
            ),
            TableColumn::new(
                "horizon_days",
                TableColumnData::NullableInt64(rows.iter().map(|row| row.horizon_days).collect()),
            ),
        ];
        for factor in finstack_quant_attribution::default_waterfall_order() {
            columns.push(TableColumn::new(
                format!("{}_contribution", factor.as_str()),
                TableColumnData::NullableFloat64(
                    rows.iter()
                        .map(|row| row.factor_contribution(&factor))
                        .collect(),
                ),
            ));
        }
        columns.extend([
            count("user_operations", &|report| report.user_operations),
            count("expanded_operations", &|report| report.expanded_operations),
            count("operations_applied", &|report| report.operations_applied),
            count("warning_count", &|report| report.warning_count()),
        ]);
        let contribution = |name: &str, bucket: fn(&HorizonSummary) -> Option<f64>| {
            TableColumn::new(
                name,
                TableColumnData::NullableFloat64(
                    rows.iter().map(|row| bucket(&row.summary)).collect(),
                ),
            )
        };
        columns.extend([
            contribution("cross_factor_contribution", |a| a.cross_factor_contribution),
            contribution("residual_contribution", |a| a.residual_contribution),
            TableColumn::new(
                "fx_translation_contribution",
                TableColumnData::NullableFloat64(vec![None; rows.len()]),
            ),
            TableColumn::new(
                "fx_translation_active",
                TableColumnData::Boolean(vec![false; rows.len()]),
            ),
        ]);
        TableEnvelope::new(columns, Default::default())
    }
}

/// Derived horizon returns computed once during [`HorizonResult`] admission.
///
/// Every value comes from [`HorizonResult::total_return`],
/// [`HorizonResult::annualized_return`] and
/// [`HorizonResult::factor_contribution`]. Unavailable values serialize as JSON `null`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HorizonSummary {
    /// Total return as a decimal fraction (`0.05` = +5%); `None` when undefined.
    pub total_return: Option<f64>,
    /// Annualized total return as a decimal fraction; `None` without a time
    /// roll or when the total return is undefined.
    pub annualized_return: Option<f64>,
    /// ISO-4217 currency of the initial and terminal values.
    pub currency: finstack_quant_core::currency::Currency,
    /// Each attribution factor's P&L as a fraction of the initial value, keyed
    /// by the factor's serde name in the default waterfall order; `None` when
    /// undefined.
    pub factor_contributions: indexmap::IndexMap<AttributionFactor, Option<f64>>,
    /// Cross-factor interaction P&L divided by positive opening capital.
    pub cross_factor_contribution: Option<f64>,
    /// Unexplained P&L divided by positive opening capital.
    pub residual_contribution: Option<f64>,
    /// Reporting FX contribution, inactive on the native horizon basis.
    /// Pricing FX exposure remains in the `fx` factor.
    pub fx_translation_contribution: Option<f64>,
    /// Whether a reporting currency translation was elected.
    pub fx_translation_active: bool,
}

impl HorizonSummary {
    fn compute(initial: Money, pnl: &PnlAttribution) -> crate::Result<Self> {
        let returns = normalize_horizon_return(initial, pnl.total_pnl, pnl.meta.t0, pnl.meta.t1)?;
        let mut factor_contributions = indexmap::IndexMap::new();
        for factor in finstack_quant_attribution::default_waterfall_order() {
            let contribution = holding_ratio(initial, pnl.get_factor_pnl(&factor))?;
            factor_contributions.insert(factor, contribution);
        }
        Ok(Self {
            total_return: returns.total_return,
            annualized_return: returns.annualized_return,
            currency: initial.currency(),
            cross_factor_contribution: holding_ratio(initial, pnl.cross_factor_pnl)?,
            residual_contribution: holding_ratio(initial, pnl.residual)?,
            fx_translation_contribution: None,
            fx_translation_active: false,
            factor_contributions,
        })
    }
}

/// Immutable wire projection of a checked result and its derived summary.
#[derive(Debug, Clone, serde::Serialize)]
pub struct HorizonReport<'a> {
    #[serde(flatten)]
    result: &'a HorizonResult,
    summary: &'a HorizonSummary,
}

impl HorizonResult {
    /// The admitted total, annualized and factor returns. Unavailable values are `None`.
    #[must_use]
    pub fn summary(&self) -> &HorizonSummary {
        &self.summary
    }

    /// Borrow the result and its checked summary for flat serialization.
    #[must_use]
    pub fn report(&self) -> HorizonReport<'_> {
        HorizonReport {
            result: self,
            summary: self.summary(),
        }
    }
}

impl std::fmt::Display for HorizonResult {
    /// Multi-line human-readable summary: total and annualized return,
    /// horizon length, initial/terminal values, then the attribution tree of
    /// [`PnlAttribution::explain`] (without zero buckets). The tree lists every
    /// bucket that is not effectively zero under the attribution's rounding
    /// policy, including cross-factor, FX translation and residual, so its
    /// lines sum to the total P&L.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(rate) = self.total_return() {
            writeln!(f, "Horizon Total Return: {:.4}%", rate * 100.0)?;
        } else {
            writeln!(f, "Horizon Total Return: unavailable")?;
        }
        if let Some(ann) = self.annualized_return() {
            writeln!(f, "Annualized: {:.4}%", ann * 100.0)?;
        }
        if let Some(days) = self.horizon_days {
            writeln!(f, "Horizon: {days} days")?;
        }
        writeln!(f, "Initial Value: {}", self.initial_value)?;
        writeln!(f, "Terminal Value: {}", self.terminal_value)?;
        writeln!(f, "{}", self.attribution.explain(false))
    }
}
