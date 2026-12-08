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
//! use finstack_quant_scenarios::HorizonAnalysis;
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
//!             discount_curve_id: None,
//!             bp: 25.0,
//!         },
//!     ],
//!     priority: 0,
//!     resolution_mode: Default::default(),
//! };
//!
//! let analyzer = HorizonAnalysis::default();
//! let result = analyzer.compute(&instrument, &market, as_of, &scenario)?;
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
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::PricingOptions;
use finstack_quant_valuations::recalibration::RecalibrationProvider;

use crate::engine::ApplicationReport;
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
/// pricing or attribution failures from [`HorizonAnalysis::compute`].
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

/// Horizon total return analyzer.
///
/// Composes scenario application with P&L attribution.  Construct with an
/// [`AttributionMethod`] and [`FinstackConfig`], then call [`compute`] to
/// project an instrument forward under a [`ScenarioSpec`] and decompose the
/// resulting P&L.
///
/// [`compute`]: HorizonAnalysis::compute
#[derive(Debug, Clone)]
pub struct HorizonAnalysis {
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

impl Default for HorizonAnalysis {
    fn default() -> Self {
        Self::new(AttributionMethod::default(), FinstackConfig::default())
    }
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
    pub fn new(attribution_method: AttributionMethod, config: FinstackConfig) -> Self {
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
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_scenarios::HorizonAnalysis;
    ///
    /// let analyzer = HorizonAnalysis::default().with_calendar_id("nyse");
    /// let _analyzer = analyzer;
    /// ```
    ///
    /// # Arguments
    ///
    /// * `calendar_id` - Registry identifier of the holiday calendar used for adjustments
    #[must_use]
    pub fn with_calendar_id(mut self, calendar_id: impl Into<CalendarId>) -> Self {
        self.calendar_id = Some(calendar_id.into());
        self
    }

    /// Replace the internal scenario engine's default quote-recalibration
    /// provider (a fresh `CachedRecalibrationProvider`) with a shared one.
    ///
    /// The same provider is threaded into the [`PricingOptions`] used by the
    /// metrics-based attribution path, so quote-replay operations and the
    /// pricing they feed share one cache for the whole horizon computation.
    ///
    /// # Arguments
    ///
    /// * `provider` - Shared recalibration service used by quote-replay
    ///   scenario operations and by instrument pricing during attribution.
    #[must_use]
    pub fn with_recalibration_provider(mut self, provider: Arc<dyn RecalibrationProvider>) -> Self {
        self.engine = self.engine.with_recalibration_provider(provider);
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
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
    pub fn compute(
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
                let schedule = instrument.cashflow_schedule(market_t0, as_of_t0)?;
                market_t1 = finstack_quant_cashflows::fixings::materialize_fixings(
                    market_t0,
                    [&schedule],
                    as_of_t0,
                    horizon_date,
                )?;
            }
        }
        let mut ctx = ExecutionContext {
            market: &mut market_t1,
            model: None,
            instruments: None,
            rate_bindings: None,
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
        let days = self.horizon_days? as f64;
        if days <= 0.0 {
            return None;
        }
        let tr = self.total_return();
        if !tr.is_finite() || tr < -1.0 {
            return None;
        }
        if tr <= -1.0 {
            return Some(-1.0);
        }
        let out = (1.0 + tr).powf(365.0 / days) - 1.0;
        out.is_finite().then_some(out)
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
    /// Endpoint values and P&L retain their original amounts. The currency
    /// column identifies the opening value's currency. Returns are decimal
    /// fractions. Undefined total return is NaN, and absent annualized return
    /// and horizon days are null.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the columns cannot form an envelope.
    pub fn to_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let report = &self.scenario_report;
        let scalar = |name, value| TableColumn::new(name, TableColumnData::Float64(vec![value]));
        let count = |name, value| {
            TableColumn::new(
                name,
                TableColumnData::Int64(vec![i64::try_from(value).unwrap_or(i64::MAX)]),
            )
        };
        TableEnvelope::new(
            vec![
                scalar("initial_value", self.initial_value.amount()),
                scalar("terminal_value", self.terminal_value.amount()),
                TableColumn::new(
                    "currency",
                    TableColumnData::String(vec![self.initial_value.currency().to_string()]),
                ),
                scalar("total_pnl", self.attribution.total_pnl.amount()),
                scalar("total_return", self.total_return()),
                TableColumn::new(
                    "annualized_return",
                    TableColumnData::NullableFloat64(vec![self.annualized_return()]),
                ),
                TableColumn::new(
                    "horizon_days",
                    TableColumnData::NullableInt64(vec![self.horizon_days]),
                ),
                count("user_operations", report.user_operations),
                count("expanded_operations", report.expanded_operations),
                count("operations_applied", report.operations_applied),
                count("warning_count", report.warning_count()),
            ],
            Default::default(),
        )
    }
}

/// Derived horizon returns computed by the [`HorizonResult`] accessors.
///
/// Every value comes from [`HorizonResult::total_return`],
/// [`HorizonResult::annualized_return`] and
/// [`HorizonResult::factor_contribution`]. A value those accessors report as
/// NaN (currency mismatch, zero or negative initial value) is `None` here, so
/// it serializes as JSON `null`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
    /// horizon length, initial/terminal values, and the carry / rates /
    /// credit / residual legs of the attribution.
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
        writeln!(f, "Total P&L: {}", self.attribution.total_pnl)?;
        writeln!(f, "  Carry: {}", self.attribution.carry)?;
        writeln!(f, "  Rates: {}", self.attribution.rates_curves_pnl)?;
        writeln!(f, "  Credit: {}", self.attribution.credit_curves_pnl)?;
        writeln!(f, "  Residual: {}", self.attribution.residual)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
    use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
    use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
    use time::macros::date;

    /// Build a simple 2-year fixed-rate bond for testing.
    fn test_bond(base_date: Date) -> crate::Result<Arc<dyn Instrument>> {
        let bond = Bond::builder()
            .id("TEST-BOND".into())
            .notional(Money::from((100_i64, Currency::USD)))
            .issue_date(base_date)
            .maturity(base_date + time::Duration::days(730))
            .cashflow_spec(
                CashflowSpec::fixed(
                    0.05,
                    finstack_quant_core::dates::Tenor::annual(),
                    DayCount::Thirty360,
                )
                .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                std::num::NonZeroU32::MIN,
            ))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .credit_curve_id_opt(None)
            .instrument_pricing_overrides(InstrumentPricingOverrides::default())
            .attributes(Attributes::new())
            .build()?;
        Ok(Arc::new(bond))
    }

    /// Build a market with a flat discount curve.
    fn test_market(base_date: Date) -> crate::Result<MarketContext> {
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .knots(vec![(0.0, 1.0), (1.0, 0.98), (2.0, 0.95), (5.0, 0.90)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()?;
        Ok(MarketContext::new()
            .insert(curve)
            .expect("insert market curve"))
    }

    #[test]
    fn no_op_scenario_returns_zero_pnl() -> crate::Result<()> {
        let as_of = date!(2025 - 01 - 15);
        let instrument = test_bond(as_of)?;
        let market = test_market(as_of)?;

        let scenario = ScenarioSpec {
            id: "no_op".into(),
            name: None,
            description: None,
            operations: vec![],
            priority: 0,
            resolution_mode: Default::default(),
        };

        let analyzer = HorizonAnalysis::default();
        let result = analyzer.compute(&instrument, &market, as_of, &scenario)?;

        assert!(
            result.attribution.total_pnl.amount().abs() < 1e-10,
            "no-op scenario should produce zero P&L, got {}",
            result.attribution.total_pnl.amount()
        );
        assert!(result.horizon_days.is_none());
        assert!(result.annualized_return().is_none());
        assert!((result.total_return()).abs() < 1e-10);
        Ok(())
    }

    #[test]
    fn time_roll_only_has_horizon_days_and_carry() -> crate::Result<()> {
        let as_of = date!(2025 - 01 - 15);
        let instrument = test_bond(as_of)?;
        let market = test_market(as_of)?;

        let scenario = ScenarioSpec {
            id: "roll_1m".into(),
            name: None,
            description: None,
            operations: vec![crate::OperationSpec::TimeRollForward {
                period: "1M".into(),
                apply_shocks: false,
                roll_mode: crate::TimeRollMode::BusinessDays,
            }],
            priority: 0,
            resolution_mode: Default::default(),
        };

        let analyzer = HorizonAnalysis::default();
        let result = analyzer.compute(&instrument, &market, as_of, &scenario)?;

        assert!(matches!(result.horizon_days, Some(days) if days > 0));
        assert!(result.annualized_return().is_some());

        // Carry should be non-zero since the bond accrues over the holding period.
        let carry = result.attribution.carry.amount();
        assert!(
            carry.abs() > 1e-6,
            "time-roll only: carry should be non-zero, got {carry}"
        );

        // Factor decomposition should be coherent
        let a = &result.attribution;
        let sum_of_factors = a.carry.amount()
            + a.rates_curves_pnl.amount()
            + a.credit_curves_pnl.amount()
            + a.inflation_curves_pnl.amount()
            + a.correlations_pnl.amount()
            + a.fx_pnl.amount()
            + a.vol_pnl.amount()
            + a.cross_factor_pnl.amount()
            + a.model_params_pnl.amount()
            + a.market_scalars_pnl.amount()
            + a.residual.amount();
        assert!(
            (a.total_pnl.amount() - sum_of_factors).abs() < 1e-8,
            "factors + residual ({sum_of_factors}) should equal total ({})",
            a.total_pnl.amount()
        );
        Ok(())
    }

    #[test]
    fn combined_time_roll_and_shock() -> crate::Result<()> {
        let as_of = date!(2025 - 01 - 15);
        let instrument = test_bond(as_of)?;
        let market = test_market(as_of)?;

        let scenario = ScenarioSpec {
            id: "roll_and_shock".into(),
            name: None,
            description: None,
            operations: vec![
                crate::OperationSpec::TimeRollForward {
                    period: "1M".into(),
                    apply_shocks: true,
                    roll_mode: crate::TimeRollMode::BusinessDays,
                },
                crate::OperationSpec::CurveParallelBp {
                    curve_kind: crate::CurveKind::Discount,
                    curve_id: "USD-OIS".into(),
                    discount_curve_id: None,
                    bp: 50.0,
                },
            ],
            priority: 0,
            resolution_mode: Default::default(),
        };

        let analyzer = HorizonAnalysis::default();
        let result = analyzer.compute(&instrument, &market, as_of, &scenario)?;

        // Horizon present
        assert!(result.horizon_days.is_some());

        // Both carry and rates should be non-zero
        assert!(
            result.attribution.carry.amount().abs() > 1e-6,
            "combined: carry should be non-zero"
        );
        assert!(
            result.attribution.rates_curves_pnl.amount().abs() > 1e-6,
            "combined: rates P&L should be non-zero"
        );

        // Factor decomposition should be coherent: sum of factors + residual = total
        let a = &result.attribution;
        let sum_of_factors = a.carry.amount()
            + a.rates_curves_pnl.amount()
            + a.credit_curves_pnl.amount()
            + a.inflation_curves_pnl.amount()
            + a.correlations_pnl.amount()
            + a.fx_pnl.amount()
            + a.vol_pnl.amount()
            + a.cross_factor_pnl.amount()
            + a.model_params_pnl.amount()
            + a.market_scalars_pnl.amount()
            + a.residual.amount();
        assert!(
            (a.total_pnl.amount() - sum_of_factors).abs() < 1e-8,
            "factors + residual ({sum_of_factors}) should equal total ({})",
            a.total_pnl.amount()
        );
        Ok(())
    }

    #[test]
    fn shock_only_has_no_horizon_and_zero_carry() -> crate::Result<()> {
        let as_of = date!(2025 - 01 - 15);
        let instrument = test_bond(as_of)?;
        let market = test_market(as_of)?;

        let scenario = ScenarioSpec {
            id: "rate_shock".into(),
            name: None,
            description: None,
            operations: vec![crate::OperationSpec::CurveParallelBp {
                curve_kind: crate::CurveKind::Discount,
                curve_id: "USD-OIS".into(),
                discount_curve_id: None,
                bp: 50.0,
            }],
            priority: 0,
            resolution_mode: Default::default(),
        };

        let analyzer = HorizonAnalysis::default();
        let result = analyzer.compute(&instrument, &market, as_of, &scenario)?;

        assert!(result.horizon_days.is_none());
        assert!(result.annualized_return().is_none());

        assert!(
            result.attribution.carry.amount().abs() < 1e-10,
            "shock-only: carry should be zero, got {}",
            result.attribution.carry.amount()
        );

        assert!(
            result.attribution.rates_curves_pnl.amount().abs() > 1e-6,
            "shock-only: rates P&L should be non-zero"
        );
        Ok(())
    }

    #[test]
    fn instrument_scoped_shocks_are_rejected_in_horizon_analysis() -> crate::Result<()> {
        let as_of = date!(2025 - 01 - 15);
        let instrument = test_bond(as_of)?;
        let market = test_market(as_of)?;

        let scenario = ScenarioSpec {
            id: "instrument_shock".into(),
            name: None,
            description: None,
            operations: vec![crate::OperationSpec::InstrumentPricePctByType {
                instrument_types: vec![finstack_quant_valuations::pricer::InstrumentType::Bond],
                pct: -10.0,
            }],
            priority: 0,
            resolution_mode: Default::default(),
        };

        let analyzer = HorizonAnalysis::default();
        let err = analyzer
            .compute(&instrument, &market, as_of, &scenario)
            .expect_err("instrument-scoped horizon shocks should fail loudly");

        assert!(
            err.to_string().contains("instrument_price_pct_by_type")
                && err.to_string().contains("not supported by HorizonAnalysis"),
            "unexpected error: {err}"
        );
        Ok(())
    }

    #[test]
    fn total_return_matches_pnl_over_initial() -> crate::Result<()> {
        let as_of = date!(2025 - 01 - 15);
        let instrument = test_bond(as_of)?;
        let market = test_market(as_of)?;

        let scenario = ScenarioSpec {
            id: "rate_shock".into(),
            name: None,
            description: None,
            operations: vec![crate::OperationSpec::CurveParallelBp {
                curve_kind: crate::CurveKind::Discount,
                curve_id: "USD-OIS".into(),
                discount_curve_id: None,
                bp: 50.0,
            }],
            priority: 0,
            resolution_mode: Default::default(),
        };

        let analyzer = HorizonAnalysis::default();
        let result = analyzer.compute(&instrument, &market, as_of, &scenario)?;

        let expected_pct = result.attribution.total_pnl.amount() / result.initial_value.amount();
        assert!(
            (result.total_return() - expected_pct).abs() < 1e-12,
            "total_return() should match manual calculation"
        );
        Ok(())
    }

    fn empty_report() -> ApplicationReport {
        ApplicationReport {
            operations_applied: 0,
            user_operations: 0,
            expanded_operations: 0,
            changes: Default::default(),
            applied_shocks: Vec::new(),
            warnings: vec![],
            meta: None,
            time_roll: None,
        }
    }

    fn synthetic_result(
        initial_currency: Currency,
        initial_amount: f64,
        pnl_currency: Currency,
        pnl_amount: f64,
        days: i64,
    ) -> HorizonResult {
        let attribution = PnlAttribution::new(
            Money::new(pnl_amount, pnl_currency).expect("valid money fixture"),
            "TEST",
            date!(2025 - 01 - 15),
            date!(2025 - 01 - 15) + time::Duration::days(days),
            AttributionMethod::Parallel,
        );
        HorizonResult {
            attribution,
            initial_value: Money::new(initial_amount, initial_currency)
                .expect("valid money fixture"),
            terminal_value: Money::new(initial_amount + pnl_amount, initial_currency)
                .expect("valid money fixture"),
            horizon_days: Some(days),
            scenario_report: empty_report(),
        }
    }

    /// Currency mismatch between initial value and total P&L must surface as
    /// NaN rather than a silently wrong ratio.
    #[test]
    fn total_return_currency_mismatch_returns_nan() {
        let result = synthetic_result(Currency::USD, 100.0, Currency::EUR, 10.0, 30);

        assert!(result.total_return().is_nan());
        assert!(result.annualized_return().is_none());
        assert!(
            result
                .factor_contribution(&AttributionFactor::Carry)
                .is_nan()
        );
        let table = result.to_table().expect("horizon table");
        assert!(matches!(
            table.column("total_return").map(|column| &column.data),
            Some(TableColumnData::Float64(values))
                if matches!(values.as_slice(), [value] if value.is_nan())
        ));
        assert_eq!(
            table.column("annualized_return").map(|column| &column.data),
            Some(&TableColumnData::NullableFloat64(vec![None])),
        );
    }

    /// A negative initial value (payer swap, short protection, any liability
    /// mark) must not produce a sign-inverted return. Dividing a gain by a
    /// negative denominator previously reported a profitable horizon as a
    /// loss, and could drive `annualized_return` to a spurious `-100%`.
    #[test]
    fn negative_initial_value_returns_nan_rather_than_inverted_sign() {
        // +$5 of P&L against a -$100 mark.
        let gain_on_liability = synthetic_result(Currency::USD, -100.0, Currency::USD, 5.0, 30);

        assert!(
            gain_on_liability.total_return().is_nan(),
            "return on a negative mark is undefined, must not report -5%"
        );
        assert!(
            gain_on_liability.annualized_return().is_none(),
            "non-finite total return must not annualize"
        );
        assert!(
            gain_on_liability
                .factor_contribution(&AttributionFactor::Carry)
                .is_nan()
        );
    }

    #[test]
    fn zero_initial_value_has_undefined_return_even_with_pnl() {
        for pnl in [0.0, 5.0, -5.0] {
            let result = synthetic_result(Currency::USD, 0.0, Currency::USD, pnl, 30);
            assert!(result.total_return().is_nan());
            assert!(
                result
                    .factor_contribution(&AttributionFactor::Carry)
                    .is_nan()
            );
            assert!(result.annualized_return().is_none());
        }
    }

    #[test]
    fn summary_reports_the_accessor_values_with_nan_as_none() {
        let result = synthetic_result(Currency::USD, 100.0, Currency::USD, 5.0, 30);
        let summary = result.summary();
        assert_eq!(summary.total_return, Some(result.total_return()));
        assert_eq!(summary.annualized_return, result.annualized_return());
        assert_eq!(summary.currency, Currency::USD);
        assert_eq!(summary.factor_contributions.len(), 9);
        assert_eq!(
            summary.factor_contributions[&AttributionFactor::Carry],
            Some(result.factor_contribution(&AttributionFactor::Carry))
        );

        let mismatch = synthetic_result(Currency::USD, 100.0, Currency::EUR, 10.0, 30).summary();
        assert_eq!(mismatch.total_return, None);
        assert_eq!(mismatch.annualized_return, None);

        let report = serde_json::to_value(result.report()).expect("serialize report");
        let plain = serde_json::to_value(&result).expect("serialize result");
        for (key, value) in plain.as_object().expect("object") {
            assert_eq!(&report[key], value, "flattened field {key}");
        }
        assert_eq!(report["summary"]["total_return"], serde_json::json!(0.05));
        assert!(report["summary"]["factor_contributions"]["carry"].is_number());
    }

    /// An unknown calendar identifier must fail loudly at compute time rather
    /// than silently degrading to an unadjusted roll.
    #[test]
    fn unknown_calendar_id_is_rejected() -> crate::Result<()> {
        let as_of = date!(2025 - 01 - 15);
        let instrument = test_bond(as_of)?;
        let market = test_market(as_of)?;

        let scenario = ScenarioSpec {
            id: "roll_1m".into(),
            name: None,
            description: None,
            operations: vec![crate::OperationSpec::TimeRollForward {
                period: "1M".into(),
                apply_shocks: false,
                roll_mode: crate::TimeRollMode::BusinessDays,
            }],
            priority: 0,
            resolution_mode: Default::default(),
        };

        let analyzer = HorizonAnalysis::default().with_calendar_id("not_a_real_calendar");
        let err = analyzer
            .compute(&instrument, &market, as_of, &scenario)
            .expect_err("unknown calendar id should fail loudly");
        assert!(
            err.to_string().contains("not_a_real_calendar"),
            "error should name the bad calendar: {err}"
        );
        Ok(())
    }

    /// A named holiday calendar must actually reach the time-roll adapter: a
    /// roll targeting a market holiday has to land past it.
    #[test]
    fn named_calendar_adjusts_horizon_past_a_holiday() -> crate::Result<()> {
        // Thu 2025-06-19 (Juneteenth) is an NYSE holiday, and is the
        // unadjusted 1M target from Mon 2025-05-19.
        let as_of = date!(2025 - 05 - 19);
        let instrument = test_bond(as_of)?;
        let market = test_market(as_of)?;

        let scenario = ScenarioSpec {
            id: "roll_1m".into(),
            name: None,
            description: None,
            operations: vec![crate::OperationSpec::TimeRollForward {
                period: "1M".into(),
                apply_shocks: false,
                roll_mode: crate::TimeRollMode::BusinessDays,
            }],
            priority: 0,
            resolution_mode: Default::default(),
        };

        // Weekends-only fallback: 2025-06-19 is a Thursday, so no adjustment.
        let weekends_only = HorizonAnalysis::default();
        let base = weekends_only.compute(&instrument, &market, as_of, &scenario)?;
        assert_eq!(base.horizon_days, Some(31));

        // NYSE: Juneteenth is a holiday, so ModifiedFollowing carries to Fri 06-20.
        let nyse = HorizonAnalysis::default().with_calendar_id("nyse");
        let adjusted = nyse.compute(&instrument, &market, as_of, &scenario)?;
        assert_eq!(
            adjusted.horizon_days,
            Some(32),
            "NYSE calendar should push the horizon past Juneteenth"
        );
        Ok(())
    }

    /// Exactly a total loss annualizes to `-100%`; losses beyond initial
    /// capital have no compounded annualized return.
    #[test]
    fn annualized_return_total_loss_returns_minus_one() {
        let total_loss = synthetic_result(Currency::USD, 100.0, Currency::USD, -100.0, 30);
        assert_eq!(total_loss.total_return(), -1.0);
        assert_eq!(total_loss.annualized_return(), Some(-1.0));

        // A loss beyond initial capital has a negative accumulation factor
        // and cannot be annualized as a compounded capital return.
        let blown_up = synthetic_result(Currency::USD, 100.0, Currency::USD, -120.0, 30);
        assert!(blown_up.annualized_return().is_none());
    }

    #[test]
    fn json_view_contains_canonical_returns_and_null_undefined_values() -> serde_json::Result<()> {
        let result = synthetic_result(Currency::USD, 100.0, Currency::USD, 10.0, 365);
        let json = serde_json::to_value(result.report())?;
        assert_eq!(
            json["initial_value"],
            serde_json::to_value(result.initial_value)?
        );
        assert_eq!(json["summary"]["total_return"], 0.1);
        assert!(
            (json["summary"]["annualized_return"]
                .as_f64()
                .expect("annual return")
                - 0.1)
                .abs()
                < 1e-12
        );
        let factors = json["summary"]["factor_contributions"]
            .as_object()
            .expect("factor map");
        assert_eq!(factors.len(), 9);
        assert_eq!(factors["carry"], 0.0);
        assert_eq!(factors["model_parameters"], 0.0);

        for result in [
            synthetic_result(Currency::USD, 0.0, Currency::USD, 10.0, 365),
            synthetic_result(Currency::USD, -100.0, Currency::USD, 10.0, 365),
            synthetic_result(Currency::USD, 100.0, Currency::EUR, 10.0, 365),
        ] {
            let json = serde_json::to_value(result.report())?;
            assert!(json["summary"]["total_return"].is_null());
            assert!(json["summary"]["annualized_return"].is_null());
            assert!(json["summary"]["factor_contributions"]["carry"].is_null());
        }
        let leveraged_loss = synthetic_result(Currency::USD, 100.0, Currency::USD, -220.0, 365);
        let json = serde_json::to_value(leveraged_loss.report())?;
        assert_eq!(json["summary"]["total_return"], -2.2);
        assert!(json["summary"]["annualized_return"].is_null());
        Ok(())
    }

    #[test]
    fn floating_horizon_materializes_crossed_fixing_for_all_methods() -> crate::Result<()> {
        use finstack_quant_core::dates::Tenor;
        use finstack_quant_core::market_data::term_structures::ForwardCurve;

        let origin = date!(2025 - 01 - 02);
        let horizon = date!(2025 - 01 - 06);
        for (issue_date, after_release) in [
            (origin, false),
            (date!(2025 - 01 - 03), false),
            (origin, true),
            (horizon, false),
            (horizon, true),
        ] {
            let mut bond = Bond::floating(
                finstack_quant_valuations::instruments::fixed_income::bond::FloatingBondParams {
                    id: "HORIZON-FRN".into(),
                    notional: Money::from((1_000_000_i64, Currency::USD)),
                    forward_curve_id: "USD-SOFR-3M".into(),
                    spread_bp: 150.into(),
                    issue_date,
                    maturity: date!(2026 - 01 - 03),
                    frequency: Tenor::quarterly(),
                    quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
                    day_count: DayCount::Act360,
                    discount_curve_id: "USD-OIS".into(),
                },
            )?;
            if let CashflowSpec::Floating(spec) = &mut bond.cashflow_spec {
                spec.rate_spec.reset_lag_days = 0;
            }
            let instrument: Arc<dyn Instrument> = Arc::new(bond);
            let mut market = MarketContext::new()
                .insert(
                    DiscountCurve::builder("USD-OIS")
                        .base_date(origin)
                        .knots([(0.0, 1.0), (1.0, 0.95), (2.0, 0.9)])
                        .day_count(finstack_quant_core::dates::DayCount::Act365F)
                        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                        .extrapolation(
                            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                        )
                        .build()?,
                )
                .expect("insert market curve")
                .insert(ForwardCurve::flat(
                    "USD-SOFR-3M",
                    origin,
                    0.03,
                    DayCount::Act360,
                )?)
                .expect("insert market curve");
            if after_release {
                use finstack_quant_core::market_data::scalars::{
                    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
                };
                market = market.with_published_fixings(origin, vec!["USD-SOFR-3M".into()])?;
                market.insert_fixing(
                    "USD-SOFR-3M",
                    ScalarTimeSeries::new(
                        "FIXING:USD-SOFR-3M",
                        vec![(origin, 0.075)],
                        None,
                        SeriesInterpolation::Step,
                        SeriesExtrapolation::Error,
                    )?,
                )?;
            }
            let expected_opening = instrument.value(&market, origin)?;
            let scenario = ScenarioSpec {
                id: "crossed-reset".into(),
                operations: vec![OperationSpec::TimeRollForward {
                    period: "4D".into(),
                    apply_shocks: false,
                    roll_mode: crate::TimeRollMode::CalendarDays,
                }],
                ..Default::default()
            };
            let mut expected_market = market.clone();
            let mut inventory = vec![instrument.clone_box()];
            let mut ctx = ExecutionContext {
                market: &mut expected_market,
                as_of: origin,
                model: None,
                instruments: Some(&mut inventory),
                rate_bindings: None,
                calendar: None,
            };
            ScenarioEngine::new().apply(&scenario, &mut ctx)?;
            let expected_value = instrument.value(&expected_market, horizon)?;
            let closing_fixing = expected_market
                .get_series("FIXING:USD-SOFR-3M")
                .ok()
                .and_then(|s| s.get_value_exact(issue_date).ok());
            assert_eq!(
                closing_fixing.is_some(),
                issue_date < horizon || after_release
            );
            if after_release && issue_date == origin {
                assert_eq!(closing_fixing, Some(0.075));
            } else if let Some(projected) = closing_fixing {
                assert!((0.029..0.031).contains(&projected));
            }

            for method in [
                AttributionMethod::Parallel,
                AttributionMethod::Waterfall(finstack_quant_attribution::default_waterfall_order()),
                AttributionMethod::MetricsBased,
                AttributionMethod::Taylor(Default::default()),
            ] {
                let result = HorizonAnalysis::new(method.clone(), FinstackConfig::default())
                    .compute(&instrument, &market, origin, &scenario)?;
                assert_eq!(result.horizon_days, Some(4), "{method}");
                assert_eq!(result.initial_value, expected_opening, "{method}");
                assert_eq!(result.terminal_value, expected_value, "{method}");
                assert!(result.total_return().is_finite(), "{method}");
                assert!(
                    result
                        .attribution
                        .meta
                        .notes
                        .iter()
                        .all(|note| !note.contains("theta factor failed")),
                    "{method}: {:?}",
                    result.attribution.meta.notes
                );
                assert!(
                    result.scenario_report.warnings.is_empty(),
                    "{method}: {:?}",
                    result.scenario_report.warnings
                );
            }
            assert_eq!(
                market.get_series("FIXING:USD-SOFR-3M").is_ok(),
                after_release
            );
        }
        Ok(())
    }

    #[derive(Clone)]
    struct CountingEndpoints {
        attributes: Attributes,
        origin: Date,
        initial_prices: Arc<std::sync::atomic::AtomicUsize>,
        all_prices: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl finstack_quant_cashflows::CashflowScheduleSource for CountingEndpoints {
        fn raw_cashflow_schedule(
            &self,
            _: &MarketContext,
            _: Date,
        ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule>
        {
            finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
                Vec::new(),
                finstack_quant_cashflows::builder::Notional::par(100.0, Currency::USD)?,
                DayCount::Act365F,
                Default::default(),
            )
        }
    }

    impl Instrument for CountingEndpoints {
        fn includes_valuation_date_cashflows(&self) -> bool {
            true
        }
        fn id(&self) -> &str {
            "COUNT-ENDPOINTS"
        }
        fn key(&self) -> finstack_quant_valuations::pricer::InstrumentType {
            finstack_quant_valuations::pricer::InstrumentType::Bond
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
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
        fn base_value(
            &self,
            market: &MarketContext,
            as_of: Date,
        ) -> finstack_quant_core::Result<Money> {
            use std::sync::atomic::Ordering;
            market.get_discount("USD-OIS")?;
            if as_of == self.origin {
                self.initial_prices.fetch_add(1, Ordering::Relaxed);
            }
            self.all_prices.fetch_add(1, Ordering::Relaxed);
            Money::new(100.0, Currency::USD)
        }
        fn market_dependencies(
            &self,
        ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
        {
            Ok(Default::default())
        }
    }

    #[test]
    fn horizon_prices_each_endpoint_once() -> crate::Result<()> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let origin = date!(2025 - 01 - 15);
        let initial_prices = Arc::new(AtomicUsize::new(0));
        let all_prices = Arc::new(AtomicUsize::new(0));
        let instrument: Arc<dyn Instrument> = Arc::new(CountingEndpoints {
            attributes: Attributes::new(),
            origin,
            initial_prices: Arc::clone(&initial_prices),
            all_prices: Arc::clone(&all_prices),
        });
        let scenario = ScenarioSpec {
            id: "count-endpoints".into(),
            operations: vec![OperationSpec::TimeRollForward {
                period: "1M".into(),
                apply_shocks: false,
                roll_mode: crate::TimeRollMode::CalendarDays,
            }],
            ..Default::default()
        };
        let result = HorizonAnalysis::default().compute(
            &instrument,
            &test_market(origin)?,
            origin,
            &scenario,
        )?;
        assert_eq!(result.initial_value, result.terminal_value);
        // Each endpoint is priced once and the horizon adds no pricing of its
        // own. The opening endpoint is the only T0 call. At T1 there are three:
        // the closing endpoint, carry (the opening curves conditioned to T1)
        // and the rates-family restore (the mock declares nothing, so every
        // family counts, and only rates has data). Carry and the closing endpoint both price on T1-based
        // curves, so they cannot be told apart by curve date; the total pins
        // that no extra endpoint valuation happens.
        assert_eq!(initial_prices.load(Ordering::Relaxed), 1);
        assert_eq!(all_prices.load(Ordering::Relaxed), 4);
        Ok(())
    }
}
