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
//!             roll_mode: TimeRollMode::BusinessDays,
//!         },
//!         OperationSpec::CurveParallelBp {
//!             curve_kind: finstack_quant_scenarios::CurveKind::ParCDS,
//!             curve_id: "AAPL-CDS".into(),
//!             discount_curve_id: Some("USD-OIS".into()),
//!             bp: 25.0,
//!         },
//!     ],
//!     priority: 0,
//!     resolution_mode: Default::default(),
//! };
//!
//! let result = compute_horizon_return(&instrument, &market, as_of, &scenario, None, None, None)?;
//!
//! println!("Total return: {:.2}%", result.total_return() * 100.0);
//! println!("Carry: {}", result.attribution.carry);
//! println!("Credit P&L: {}", result.attribution.credit_curves_pnl);
//! # Ok(())
//! # }
//! ```

use std::sync::Arc;

use finstack_quant_attribution::{
    AttributionFactor, AttributionMethod, AttributionRequest, ExecutionPolicy, PnlAttribution,
    attribute_pnl,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::dates::{Date, HolidayCalendar, calendar_by_id_strict};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::types::CalendarId;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};

use crate::engine::{ApplicationReport, expand_hierarchy_operations};
use crate::{ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec};

/// Project an instrument through a scenario and attribute the resulting P&L.
///
/// # Arguments
///
/// * `instrument` - Instrument to price on the opening and scenario snapshots.
/// * `market` - Opening market snapshot from which the scenario is applied.
/// * `as_of` - Opening valuation date for cash flow accrual, time rolls, and pricing.
/// * `scenario` - Operations applied to the opening market. Instrument shocks are unsupported.
/// * `method` - Factor attribution method. `None` uses [`AttributionMethod::default`].
/// * `config` - Numerical and rounding policy shared by scenario and attribution.
///   `None` uses [`FinstackConfig::default`].
/// * `calendar_id` - Built-in holiday calendar for business-day roll adjustment.
///   `None` uses weekends only.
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
    method: Option<AttributionMethod>,
    config: Option<FinstackConfig>,
    calendar_id: Option<&str>,
) -> crate::Result<HorizonResult> {
    let mut analyzer = HorizonAnalysis::new(method.unwrap_or_default(), config.unwrap_or_default());
    if let Some(calendar_id) = calendar_id {
        analyzer = analyzer.with_calendar_id(calendar_id);
    }
    analyzer.compute(instrument, market, as_of, scenario)
}

/// Breakeven of a horizon return against one parallel curve move.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HorizonBreakeven {
    /// Size of the parallel move, in basis points, at which the horizon P&L is
    /// zero: the carry over the horizon exactly offsets the move.
    pub shift_bp: f64,
    /// The horizon result at the breakeven move (the shift is solved to
    /// `1e-6 bp` x-tolerance, not a currency P&L residual tolerance).
    pub result: HorizonResult,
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
///   that node move.
/// * `shift` - A [`OperationSpec::CurveParallelBp`] naming the curve to move.
///   Its `bp` is the far end of the search: the breakeven is sought between
///   0 bp and `bp` (for example 200 bp for a widening up to 200 bp, or
///   -200 bp for a tightening).
/// * `config` - Numerical and rounding policy. `None` uses
///   [`FinstackConfig::default`].
/// * `calendar_id` - Built-in holiday calendar for business-day roll
///   adjustment. `None` uses weekends only.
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
    config: Option<FinstackConfig>,
    calendar_id: Option<&str>,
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
    let mut analyzer =
        HorizonAnalysis::new(AttributionMethod::default(), config.unwrap_or_default());
    if let Some(calendar_id) = calendar_id {
        analyzer = analyzer.with_calendar_id(calendar_id);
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
    Ok(HorizonBreakeven {
        shift_bp,
        result: at(shift_bp)?,
    })
}

/// Horizon total return analyzer.
///
/// Composes scenario application with P&L attribution.  Construct with an
/// [`AttributionMethod`] and [`FinstackConfig`], then call [`compute`] to
/// project an instrument forward under a [`ScenarioSpec`] and decompose the
/// resulting P&L.
///
/// [`compute`]: HorizonAnalysis::compute
#[derive(Debug, Clone)]
pub(crate) struct HorizonAnalysis {
    /// Attribution methodology for decomposing the horizon P&L.
    attribution_method: AttributionMethod,
    /// Scenario engine instance.
    engine: ScenarioEngine,
    /// Holiday calendar used to business-day adjust
    /// [`OperationSpec::TimeRollForward`] targets under
    /// [`crate::TimeRollMode::BusinessDays`].
    ///
    /// `None` falls back to [`finstack_quant_core::dates::WEEKENDS_ONLY`], so
    /// business-day rolls always avoid weekends even when no calendar is named.
    /// Supply an identifier (e.g. `"nyse"`, `"target"`) for holiday awareness.
    calendar_id: Option<CalendarId>,
}

impl HorizonAnalysis {
    /// Create a new analyzer with the given attribution method and config.
    ///
    /// The config is also threaded into the internal [`ScenarioEngine`] so the
    /// rounding policy stamped into the scenario report reflects the active
    /// configuration. No holiday calendar is set; use
    /// [`with_calendar_id`](Self::with_calendar_id) to name one.
    ///
    /// # Arguments
    ///
    /// - `attribution_method`: Canonical factor attribution method applied to horizon P&L.
    /// - `config`: Shared rounding and numerical policy used by the scenario engine, pricing and attribution.
    pub(crate) fn new(attribution_method: AttributionMethod, config: FinstackConfig) -> Self {
        let engine = ScenarioEngine::with_config(config);
        Self {
            attribution_method,
            engine,
            calendar_id: None,
        }
    }

    /// Set the holiday calendar used for business-day roll adjustment.
    ///
    /// The identifier is resolved against core's built-in calendar registry
    /// during [`compute`](Self::compute); unknown identifiers surface there as
    /// an error listing near matches rather than being silently ignored.
    ///
    /// # Arguments
    ///
    /// * `calendar_id` - Registry identifier of the holiday calendar used for adjustments
    #[must_use]
    pub(crate) fn with_calendar_id(mut self, calendar_id: impl Into<CalendarId>) -> Self {
        self.calendar_id = Some(calendar_id.into());
        self
    }

    /// Pricing options carrying this analyzer's configuration and the
    /// engine's recalibration provider.
    fn pricing_options(&self) -> PricingOptions {
        PricingOptions::default()
            .with_config(self.engine.get_config())
            .with_recalibration_provider(Arc::clone(self.engine.get_recalibration_provider()))
    }

    /// Resolve the configured calendar identifier against core's built-in calendar registry.
    ///
    /// # Errors
    ///
    /// Propagates core's calendar-not-found error (which includes suggestions)
    /// when the identifier does not name a built-in calendar.
    fn resolve_calendar(&self) -> crate::Result<Option<&'static dyn HolidayCalendar>> {
        let Some(id) = self.calendar_id.as_ref() else {
            return Ok(None);
        };
        Ok(Some(calendar_by_id_strict(id.as_str())?))
    }
}

/// Result of a horizon total return computation.
///
/// Wraps a [`PnlAttribution`] with scenario context and convenience
/// accessors for total return percentage and annualized return.
// Intentionally omits `#[serde(deny_unknown_fields)]`: WASM `horizonResult*`
// deserializes `HorizonReport` (flattened `HorizonResult` + `summary`) here.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct HorizonResult {
    /// Full factor-decomposed P&L from the attribution framework.
    pub attribution: PnlAttribution,
    /// Initial instrument value at (market_t0, as_of_t0).
    pub initial_value: Money,
    /// Final instrument value at (market_t1, as_of_t1).
    pub terminal_value: Money,
    /// Number of calendar days in the horizon (`None` if no time-roll in spec).
    pub horizon_days: Option<i64>,
    /// Report from scenario engine application.
    pub scenario_report: ApplicationReport,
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
        if let Some(op) = scenario
            .operations
            .iter()
            .find(|op| op.mutates_instruments())
        {
            return Err(crate::Error::Validation(format!(
                "{} is not supported by HorizonAnalysis because attribution uses one \
                 instrument instance for both t0 and t1 pricing. Apply instrument-scoped \
                 shocks before calling horizon analysis or use a market-only horizon scenario.",
                op.kind()
            )));
        }

        let calendar = self.resolve_calendar()?;
        let mut market_t1 = market_t0.clone();
        if let Some((period, mode)) = scenario.operations.iter().find_map(|op| match op {
            OperationSpec::TimeRollForward {
                period, roll_mode, ..
            } => Some((period, *roll_mode)),
            _ => None,
        }) {
            let (horizon_date, _) =
                crate::adapters::time_roll::resolve_roll_dates(as_of_t0, period, mode, calendar)?;
            if horizon_date > as_of_t0 {
                let observations = instrument.projected_fixing_observations(market_t0, as_of_t0)?;
                market_t1 = finstack_quant_cashflows::fixings::materialize_fixings(
                    market_t0,
                    &observations,
                    as_of_t0,
                    horizon_date,
                )?;
            }
        }
        let mut ctx = ExecutionContext {
            market: &mut market_t1,
            model: None,
            instruments: None,
            calendar,
            as_of: as_of_t0,
        };

        let scenario_report = self.engine.apply(scenario, &mut ctx)?;
        let as_of_t1 = ctx.as_of;

        let diff_days = (as_of_t1 - as_of_t0).whole_days();
        let horizon_days = if diff_days > 0 { Some(diff_days) } else { None };

        let (initial_value, terminal_value, attribution) =
            self.run_attribution(instrument, market_t0, &market_t1, as_of_t0, as_of_t1)?;

        Ok(HorizonResult {
            attribution,
            initial_value,
            terminal_value,
            horizon_days,
            scenario_report,
        })
    }

    /// Dispatch P&L attribution for `self.attribution_method`.
    fn run_attribution(
        &self,
        instrument: &Arc<dyn Instrument>,
        market_t0: &MarketContext,
        market_t1: &MarketContext,
        as_of_t0: Date,
        as_of_t1: Date,
    ) -> crate::Result<(Money, Money, PnlAttribution)> {
        let pricing_options = self.pricing_options();
        let request = AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            strict_validation: false,
            pricing_options: Some(&pricing_options),
            // A roll publishes no closing prices: observed levels stay held.
            simulated_closing: true,
            ..AttributionRequest::new(
                instrument,
                market_t0,
                market_t1,
                as_of_t0,
                as_of_t1,
                self.engine.get_config(),
            )
        };
        let attribution = attribute_pnl(&self.attribution_method, &request)?;
        // Every method stamps the endpoint values it priced.
        match (attribution.pv_t0, attribution.pv_t1) {
            (Some(initial_value), Some(terminal_value)) => {
                Ok((initial_value, terminal_value, attribution))
            }
            _ => Err(crate::Error::Internal(
                "attribution did not stamp its endpoint values".to_string(),
            )),
        }
    }
}

impl HorizonResult {
    /// Total return as a decimal fraction (e.g. `0.05` = 5%).
    ///
    /// Computed as `total_pnl / initial_value`. Returns:
    /// - [`f64::NAN`] when `initial_value` is zero (return requires a positive capital base),
    /// - [`f64::NAN`] when `initial_value` and `total_pnl` are denominated in
    ///   different currencies. Multi-currency results require an explicit
    ///   base-currency conversion policy that this helper does not apply, and
    /// - [`f64::NAN`] when `initial_value` is negative. A return on a negative
    ///   mark (payer swaps, short protection, any liability position) is not
    ///   defined by this ratio: dividing by a negative denominator inverts the
    ///   sign, so a profitable horizon would report as a loss. Compute a return
    ///   on notional or on an explicit capital base instead.
    pub fn total_return(&self) -> f64 {
        if self.initial_value.currency() != self.attribution.total_pnl.currency() {
            return f64::NAN;
        }
        let iv = self.initial_value.amount();
        if iv <= 0.0 {
            return f64::NAN;
        }
        self.attribution.total_pnl.amount() / iv
    }

    /// Annualized total return.
    ///
    /// Uses `(1 + total_return)^(365 / horizon_days) - 1`.
    ///
    /// Returns `None` when there is no time-roll in the scenario, when total
    /// return is not finite (e.g. multi-currency result), or when the
    /// compounded result would not be finite. A return below `-100%` has a
    /// negative accumulation factor and cannot be compounded as a capital
    /// return, so it also returns `None`. Exactly `-100%` remains `Some(-1.0)`.
    pub fn annualized_return(&self) -> Option<f64> {
        let days = self.horizon_days?;
        if days <= 0 || self.initial_value.currency() != self.attribution.total_pnl.currency() {
            return None;
        }
        let zero = Money::zero(self.initial_value.currency());
        if self.initial_value.checked_cmp(zero).ok()? != std::cmp::Ordering::Greater {
            return None;
        }
        let ending = self
            .initial_value
            .checked_add(self.attribution.total_pnl)
            .ok()?;
        match ending.checked_cmp(zero).ok()? {
            std::cmp::Ordering::Less => return None,
            std::cmp::Ordering::Equal => return Some(-1.0),
            std::cmp::Ordering::Greater => {}
        }
        let iv = self.initial_value.amount();
        let ev = ending.amount();
        let tr = self.total_return();
        let years = days as f64 / 365.0;
        if tr.is_finite() && tr.abs() <= 0.25 {
            finstack_quant_core::math::growth::annualize_log_growth(
                finstack_quant_core::math::elementary::log1p(tr),
                false,
                years,
                "annualized horizon return",
            )
            .ok()
        } else {
            finstack_quant_core::math::growth::annualize_positive_ratio(
                iv,
                ev,
                years,
                "annualized horizon return",
            )
            .ok()
        }
    }

    /// A single factor's P&L as a fraction of initial value.
    ///
    /// Returns [`f64::NAN`] if initial value is zero or the factor
    /// P&L currency does not match the initial value currency or if initial
    /// value is negative (see [`total_return`](Self::total_return) for
    /// why a negative denominator is rejected rather than divided through).
    ///
    /// # Arguments
    /// * `factor` - Attribution component whose P&L is divided by positive initial value.
    pub fn factor_contribution(&self, factor: &AttributionFactor) -> f64 {
        let factor_money = self.attribution.get_factor_pnl(factor);
        if self.initial_value.currency() != factor_money.currency() {
            return f64::NAN;
        }
        let iv = self.initial_value.amount();
        if iv <= 0.0 {
            return f64::NAN;
        }
        factor_money.amount() / iv
    }

    /// Project the horizon result and its scenario counters into one table row.
    ///
    /// The row of [`Self::compare`] for this result alone.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the columns cannot form an envelope.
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
    /// [`Self::factor_contribution`] reports it. Last come the scenario
    /// counters `user_operations`, `expanded_operations`,
    /// `operations_applied` and `warning_count`. Endpoint values and P&L keep
    /// their original amounts. Undefined total return is NaN; absent
    /// annualized return and horizon days, and undefined contributions, are
    /// null.
    ///
    /// # Arguments
    ///
    /// * `results` - Horizon results in the intended row order. An empty
    ///   input gives the same columns with zero rows.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the columns cannot form an envelope.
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
            floats("total_return", &|row| row.total_return()),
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
                        .map(|row| {
                            let value = row.factor_contribution(&factor);
                            value.is_finite().then_some(value)
                        })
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
        TableEnvelope::new(columns, Default::default())
    }
}

/// Derived horizon returns computed by the [`HorizonResult`] accessors.
///
/// Every value comes from [`HorizonResult::total_return`],
/// [`HorizonResult::annualized_return`] and
/// [`HorizonResult::factor_contribution`]. A value those accessors report as
/// NaN (currency mismatch, zero or negative initial value) is `None` here, so
/// it serializes as JSON `null`.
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
}

/// Wire view of a [`HorizonResult`] with its derived [`HorizonSummary`].
///
/// Serializes the result's own fields flat, plus a `summary` object. This is
/// the shape host bindings return when they cannot call the result's methods
/// (WASM); [`HorizonResult`]'s own serde shape is unchanged.
#[derive(Debug, Clone, serde::Serialize)]
pub struct HorizonReport<'a> {
    /// The horizon result being reported.
    #[serde(flatten)]
    pub result: &'a HorizonResult,
    /// Derived returns computed from `result`.
    pub summary: HorizonSummary,
}

impl HorizonResult {
    /// The derived returns of this result, with undefined (NaN) values as `None`.
    ///
    /// # Returns
    ///
    /// A [`HorizonSummary`] holding the total, annualized and per-factor
    /// returns for every [`AttributionFactor`] (in the default waterfall
    /// order, which lists each factor once).
    #[must_use]
    pub fn summary(&self) -> HorizonSummary {
        let finite = |value: f64| value.is_finite().then_some(value);
        HorizonSummary {
            total_return: finite(self.total_return()),
            annualized_return: self.annualized_return(),
            currency: self.initial_value.currency(),
            factor_contributions: finstack_quant_attribution::default_waterfall_order()
                .into_iter()
                .map(|factor| {
                    let contribution = finite(self.factor_contribution(&factor));
                    (factor, contribution)
                })
                .collect(),
        }
    }

    /// Borrow this result together with its [`summary`](Self::summary) for
    /// serialization.
    ///
    /// # Returns
    ///
    /// A [`HorizonReport`] that serializes the result fields flat plus
    /// `summary`.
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
        writeln!(
            f,
            "Horizon Total Return: {:.4}%",
            self.total_return() * 100.0
        )?;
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
