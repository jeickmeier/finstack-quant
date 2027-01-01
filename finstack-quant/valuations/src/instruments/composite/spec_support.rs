//! Leg specifications, rebalance policy, weighting methods, resolved state,
//! and shared numeric helpers for composite instruments.

use crate::instruments::Instrument;
use crate::instruments::json_loader::InstrumentJson;
use crate::metrics::MetricId;
use crate::results::composite::ResolvedCompositeLeg;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, HolidayCalendar, Tenor, TenorUnit, adjust,
    calendar_by_id_strict,
};
use finstack_quant_core::expr::Expr;
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::money::{Money, fx::FxQuery};
use finstack_quant_core::types::InstrumentId;
use finstack_quant_core::{Error, Result};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Maximum nesting depth of composite-in-composite trees, counting the root.
pub const MAX_COMPOSITE_DEPTH: usize = 8;
/// Maximum number of leg nodes permitted across one composite tree.
pub const MAX_COMPOSITE_LEGS: usize = 64;

/// One self-contained leg in a composite specification.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompositeLegSpec {
    /// Stable identifier of the embedded instrument; must equal `instrument.id()`.
    pub instrument_id: InstrumentId,
    /// Canonical typed definition of the underlying instrument.
    pub instrument: Box<InstrumentJson>,
    /// Signed leg score: the resolved unit quantity under
    /// [`WeightingMethod::FixedQuantity`] and a scale-free signed target score
    /// that every dynamic method normalizes.
    pub score: f64,
}

impl CompositeLegSpec {
    /// Construct a self-contained composite leg.
    ///
    /// `score` is the resolved quantity under [`WeightingMethod::FixedQuantity`]
    /// and the signed target score for every dynamic method. Validation requires
    /// a finite non-zero value.
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Identifier that must equal `instrument.id()` after
    ///   the embedded definition is boxed.
    /// * `instrument` - Canonical typed underlying instrument; nested
    ///   composites are permitted within [`MAX_COMPOSITE_DEPTH`].
    /// * `score` - Signed fixed quantity or dynamic target score; must be
    ///   finite and non-zero.
    #[must_use]
    pub fn new(
        instrument_id: impl Into<InstrumentId>,
        instrument: InstrumentJson,
        score: f64,
    ) -> Self {
        Self {
            instrument_id: instrument_id.into(),
            instrument: Box::new(instrument),
            score,
        }
    }
}

/// Rule controlling when dynamic quantities may be explicitly recalculated.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RebalanceRule {
    /// Rebalance only when the caller explicitly invokes `rebalance`.
    Manual,
    /// Rebalance on the supplied adjusted dates.
    Dates {
        /// Strictly increasing dates on which the new state becomes eligible.
        #[schemars(with = "Vec<finstack_quant_core::wire::DateWire>")]
        dates: Vec<Date>,
    },
    /// Generate dates from a calendar-aware cadence.
    Calendar {
        /// Unadjusted schedule start.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        start: Date,
        /// Optional final unadjusted schedule date.
        #[serde(default)]
        #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
        end: Option<Date>,
        /// Rebalance cadence as a tenor (for example `1D`, `1W`, `1M`, `3M`).
        frequency: Tenor,
        /// Registered holiday-calendar identifier.
        calendar_id: String,
        /// Business-day adjustment applied to each generated date.
        business_day_convention: BusinessDayConvention,
    },
}

impl RebalanceRule {
    /// Validate ordering, calendar, and schedule bounds.
    ///
    /// Explicit dates must be strictly increasing. Calendar rules must have
    /// `end >= start` when an end date is supplied (`end == start` is a
    /// single rebalance date; `end = None` is an open-ended cadence), and the
    /// named holiday calendar must resolve.
    ///
    /// # Errors
    ///
    /// Returns an error for duplicate or unordered explicit dates, an end
    /// before the start, unknown calendar identifiers, or a bounded cadence
    /// whose dates cannot be generated or business-day adjusted.
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Manual => Ok(()),
            Self::Dates { dates } => {
                if dates.windows(2).any(|pair| pair[0] >= pair[1]) {
                    return Err(Error::Validation(
                        "composite rebalance dates must be strictly increasing".to_string(),
                    ));
                }
                Ok(())
            }
            Self::Calendar {
                start,
                end,
                frequency,
                calendar_id,
                business_day_convention,
            } => {
                if end.is_some_and(|end| end < *start) {
                    return Err(Error::Validation(
                        "composite rebalance calendar end precedes start".to_string(),
                    ));
                }
                let calendar = calendar_by_id_strict(calendar_id)?;
                if let Some(end) = end {
                    cadence_dates(*start, *end, *frequency, calendar, *business_day_convention)?;
                }
                Ok(())
            }
        }
    }

    /// Return eligible rebalance dates up to a supplied horizon.
    ///
    /// [`Self::Manual`] yields an empty list. Explicit dates are filtered to
    /// `date <= horizon`. Calendar dates are the cadence `start + k * frequency`
    /// (`k = 0, 1, ...`, each anchored on `start`) whose unadjusted date is on
    /// or before `min(end, horizon)` (or `horizon` when `end` is omitted),
    /// business-day adjusted and kept when the adjusted date is on or before
    /// `horizon`. The cut-off is not itself a rebalance date unless it falls
    /// on the cadence.
    ///
    /// # Arguments
    ///
    /// * `horizon` - Latest date, inclusive, to include after business-day
    ///   adjustment; dates after this cutoff are omitted.
    ///
    /// # Errors
    ///
    /// Returns an error when the configured calendar is unknown or a cadence
    /// date cannot be generated or adjusted.
    pub fn dates_through(&self, horizon: Date) -> Result<Vec<Date>> {
        match self {
            Self::Manual => Ok(Vec::new()),
            Self::Dates { dates } => Ok(dates
                .iter()
                .copied()
                .take_while(|date| *date <= horizon)
                .collect()),
            Self::Calendar {
                start,
                end,
                frequency,
                calendar_id,
                business_day_convention,
            } => {
                let calendar = calendar_by_id_strict(calendar_id)?;
                let cutoff = end.map_or(horizon, |end| end.min(horizon));
                let mut dates = cadence_dates(
                    *start,
                    cutoff,
                    *frequency,
                    calendar,
                    *business_day_convention,
                )?;
                dates.retain(|date| *date <= horizon);
                Ok(dates)
            }
        }
    }
}

/// Business-day-adjusted cadence `start + k * frequency` for every `k >= 0`
/// whose unadjusted date is on or before `cutoff`.
///
/// Each date is anchored on `start` (not stepped from the previous date), so
/// month-end starts do not drift. Adjacent dates that adjust onto the same
/// business day are reported once. An empty list is returned when `cutoff`
/// precedes `start`.
fn cadence_dates(
    start: Date,
    cutoff: Date,
    frequency: Tenor,
    calendar: &dyn HolidayCalendar,
    business_day_convention: BusinessDayConvention,
) -> Result<Vec<Date>> {
    const MAX_CADENCE_DATES: usize = 100_000;
    let overflow = || Error::Validation("composite rebalance cadence overflows".to_string());
    let mut dates: Vec<Date> = Vec::new();
    for k in 0_i64.. {
        let steps = i64::from(frequency.count())
            .checked_mul(k)
            .ok_or_else(overflow)?;
        let raw = match frequency.unit() {
            TenorUnit::Days => start.add_days(steps)?,
            TenorUnit::Weeks => start.add_days(steps.checked_mul(7).ok_or_else(overflow)?)?,
            TenorUnit::Months => start.add_months(i32::try_from(steps).map_err(|_| overflow())?)?,
            TenorUnit::Years => start.add_months(
                i32::try_from(steps.checked_mul(12).ok_or_else(overflow)?)
                    .map_err(|_| overflow())?,
            )?,
        };
        if raw > cutoff {
            break;
        }
        let adjusted = adjust(raw, business_day_convention, calendar)?;
        if dates.last() != Some(&adjusted) {
            if dates.len() >= MAX_CADENCE_DATES {
                return Err(Error::Validation(format!(
                    "composite rebalance cadence exceeds maximum of {MAX_CADENCE_DATES} dates"
                )));
            }
            dates.push(adjusted);
        }
    }
    Ok(dates)
}

/// Policy used to resolve signed leg quantities at initialization or rebalance.
///
/// Each variant consumes the signed `score` on [`CompositeLegSpec`] as either
/// the quantity itself or a target score. Resolution happens only in
/// [`CompositeSpec::initialize`] / [`CompositeSpec::initialize_fixed`] or
/// [`CompositeInstrument::rebalance`].
///
/// [`CompositeSpec::initialize`]: crate::instruments::composite::CompositeSpec::initialize
/// [`CompositeSpec::initialize_fixed`]: crate::instruments::composite::CompositeSpec::initialize_fixed
/// [`CompositeInstrument::rebalance`]: crate::instruments::composite::CompositeInstrument::rebalance
///
/// # Formulas
///
/// Let `w_i` be the leg score, `G` a positive reporting-currency gross
/// notional, `N_i` the absolute unit notional, `m_i` the unit metric, `s_i`
/// the (optionally neutralized) score, and `σ_i` annualized unit-P&L
/// volatility. With an anchor quantity `q_a`:
///
/// ```text
/// FixedQuantity:     q_i = w_i
/// NotionalWeighted:  q_i = sign(w_i) · G · |w_i| / Σ|w| / N_i
/// MetricWeighted:    q_i = (s_i / s_a) · (q_a · m_a) / m_i
/// VolatilityWeighted:q_i = (w_i / w_a) · q_a · σ_a / σ_i
/// ```
///
/// Neutralization rescales positive scores to sum to `+1` and negative scores
/// to sum to `-1` before metric weighting. User-defined expressions replace
/// these closed forms and must return a finite non-zero quantity per leg.
///
/// # References
///
/// - DV01-neutral and duration-weighted curve trades:
///   `docs/REFERENCES.md#tuckman-serrat-fixed-income`
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WeightingMethod {
    /// Use each leg's signed `score` directly as its resolved quantity.
    FixedQuantity,
    /// Allocate signed scores across a fixed gross reporting-currency notional.
    NotionalWeighted {
        /// Positive gross notional in the composite reporting currency.
        gross_notional: Money,
    },
    /// Target relative per-leg contributions to a valuation metric.
    MetricWeighted {
        /// Metric used as the weighting measure, such as `dv01` or `delta`.
        metric: MetricId,
        /// Leg whose resolved quantity fixes the overall scale.
        anchor_leg_id: InstrumentId,
        /// Non-zero signed quantity assigned to the anchor leg.
        anchor_quantity: f64,
        /// Whether positive and negative scores are normalized to `+1` and `-1`.
        neutralize: bool,
    },
    /// Inverse annualized unit-P&L volatility weighting.
    VolatilityWeighted {
        /// Leg whose resolved quantity fixes the overall scale.
        anchor_leg_id: InstrumentId,
        /// Non-zero signed quantity assigned to the anchor leg.
        anchor_quantity: f64,
        /// Maximum number of most-recent P&L observations used.
        lookback: usize,
        /// Minimum P&L observations required for every active leg.
        min_observations: usize,
        /// Positive periods-per-year factor used to annualize sample volatility.
        annualization_factor: f64,
    },
    /// Deterministic expression-defined quantities.
    UserDefined {
        /// Metrics populated into the expression context for every leg.
        required_metrics: Vec<MetricId>,
        /// One scalar expression per leg, keyed by instrument identifier.
        ///
        /// Available columns: `as_of_days`, `leg.{id}.score`,
        /// `leg.{id}.value`, `leg.{id}.fx_rate`, optional `leg.{id}.notional`,
        /// `leg.{id}.metric.{metric}` for each required metric, and
        /// `leg.{id}.volatility` when history has at least three observations
        /// (annualized with `sqrt(annualization_factor)`). `leg.{id}.notional`
        /// is the signed reporting-currency notional.
        quantity_expressions: IndexMap<String, Expr>,
        /// Positive periods-per-year factor used to annualize the
        /// `leg.{id}.volatility` column (for example `252.0` for daily history).
        annualization_factor: f64,
    },
}

impl WeightingMethod {
    /// Construct parallel-DV01-neutral weighting.
    ///
    /// Equivalent to [`Self::MetricWeighted`] with `metric = dv01` and
    /// `neutralize = true`. Positive and negative score groups are normalized
    /// separately so a steepener or butterfly can split wing risk.
    ///
    /// # Arguments
    ///
    /// * `anchor_leg_id` - Existing leg whose signed quantity fixes overall
    ///   scale; must be present on the specification.
    /// * `anchor_quantity` - Finite non-zero signed quantity assigned to the
    ///   anchor; `q_a · m_a` must have the same sign as the anchor score.
    #[must_use]
    pub fn dv01_neutral(anchor_leg_id: impl Into<InstrumentId>, anchor_quantity: f64) -> Self {
        Self::MetricWeighted {
            metric: MetricId::Dv01,
            anchor_leg_id: anchor_leg_id.into(),
            anchor_quantity,
            neutralize: true,
        }
    }

    /// Construct delta-neutral weighting.
    ///
    /// Equivalent to [`Self::MetricWeighted`] with `metric = delta` and
    /// `neutralize = true`.
    ///
    /// # Arguments
    ///
    /// * `anchor_leg_id` - Existing delta-bearing leg whose signed quantity
    ///   fixes overall scale.
    /// * `anchor_quantity` - Finite non-zero signed quantity assigned to the
    ///   anchor; `q_a · Δ_a` must have the same sign as the anchor score.
    #[must_use]
    pub fn delta_neutral(anchor_leg_id: impl Into<InstrumentId>, anchor_quantity: f64) -> Self {
        Self::MetricWeighted {
            metric: MetricId::Delta,
            anchor_leg_id: anchor_leg_id.into(),
            anchor_quantity,
            neutralize: true,
        }
    }

    /// Construct modified-duration weighting without neutrality normalization.
    ///
    /// Equivalent to [`Self::MetricWeighted`] with `metric = duration_mod` and
    /// `neutralize = false`. Scores are used as raw relative weights.
    ///
    /// # Arguments
    ///
    /// * `anchor_leg_id` - Existing duration-bearing leg whose signed quantity
    ///   fixes overall scale.
    /// * `anchor_quantity` - Finite non-zero signed quantity assigned to the
    ///   anchor; `q_a · D_a` must have the same sign as the anchor score.
    #[must_use]
    pub fn duration_weighted(anchor_leg_id: impl Into<InstrumentId>, anchor_quantity: f64) -> Self {
        Self::MetricWeighted {
            metric: MetricId::DurationMod,
            anchor_leg_id: anchor_leg_id.into(),
            anchor_quantity,
            neutralize: false,
        }
    }

    /// Construct inverse unit-P&L-volatility weighting.
    ///
    /// Unit P&L is value change plus signed cashflows on `(t_{k-1}, t_k]`,
    /// converted to the composite reporting currency. Sample volatility uses
    /// Bessel's correction (`n - 1`) and is annualized by
    /// `sqrt(annualization_factor)`. History supplied to `initialize` or
    /// `rebalance` must be strictly increasing and must end on the effective
    /// date.
    ///
    /// # Arguments
    ///
    /// * `anchor_leg_id` - Existing leg whose signed quantity fixes overall
    ///   scale.
    /// * `anchor_quantity` - Finite non-zero signed quantity assigned to the
    ///   anchor; sign must match the anchor score.
    /// * `lookback` - Maximum number of most-recent unit-P&L observations
    ///   retained; must be at least `min_observations`.
    /// * `min_observations` - Minimum finite P&L observations required for
    ///   every active leg; must satisfy `lookback >= min_observations >= 2`.
    /// * `annualization_factor` - Positive periods-per-year factor, such as
    ///   `252.0` for daily observations.
    #[must_use]
    pub fn volatility_weighted(
        anchor_leg_id: impl Into<InstrumentId>,
        anchor_quantity: f64,
        lookback: usize,
        min_observations: usize,
        annualization_factor: f64,
    ) -> Self {
        Self::VolatilityWeighted {
            anchor_leg_id: anchor_leg_id.into(),
            anchor_quantity,
            lookback,
            min_observations,
            annualization_factor,
        }
    }
}

/// Immutable holdings state used by pricing, risk, scenarios, and history.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompositeState {
    /// Date from which the resolved quantities are effective.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub effective_date: Date,
    /// Resolved top-level quantities in specification order.
    pub resolved_legs: Vec<ResolvedCompositeLeg>,
    /// Finite scalar inputs retained for rebalance audit and reproducibility.
    pub weighting_inputs: IndexMap<String, f64>,
}

/// One owner-qualified cashflow actually settled for a single unit of a
/// primitive instrument during `(previous_close, current_close]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompositeSettledCashflow {
    /// Actual settlement date; must satisfy `previous_close < date <= current_close`.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Signed native-currency cash settled per one unit of the primitive instrument.
    pub amount: Money,
    /// Optional settlement-date FX rate translating `amount.currency()` into the
    /// composite reporting currency (`reporting_currency` per 1 unit of
    /// `amount.currency()`).
    ///
    /// Required whenever `amount.currency() != reporting_currency` and
    /// `date < current_close`, because the closing observation snapshot does not
    /// supply an earlier settlement date's FX rate. When `date == current_close`
    /// and `fx_rate` is `None`, the closing observation's FX matrix is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fx_rate: Option<f64>,
}

impl CompositeSettledCashflow {
    /// Construct a settled cashflow entry for a single unit of a primitive instrument.
    ///
    /// # Arguments
    ///
    /// * `date` - Actual settlement date within `(previous_close, current_close]`.
    /// * `amount` - Signed native-currency cash settled per unit of the primitive.
    #[must_use]
    pub fn new(date: Date, amount: Money) -> Self {
        Self {
            date,
            amount,
            fx_rate: None,
        }
    }

    /// Attach an explicit settlement-date FX rate (`reporting_currency` per 1
    /// unit of `amount.currency()`).
    ///
    /// # Arguments
    ///
    /// * `fx_rate` - Strictly positive finite settlement-date FX conversion rate.
    #[must_use]
    pub fn with_fx_rate(mut self, fx_rate: f64) -> Self {
        self.fx_rate = Some(fx_rate);
        self
    }
}

/// One dated, complete market snapshot used by dynamic weighting and history.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompositeMarketObservation {
    /// Observation date; must be strictly increasing within a supplied history.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Complete materialized market state for the observation date.
    pub state: MarketContextState,
    /// Owner-qualified settled cashflows per primitive instrument ID for the
    /// interval `(previous_close, self.date]`.
    ///
    /// Supplying an empty vector for a primitive ID explicitly confirms zero
    /// settled cash during the interval. Omitting an entry is permitted only
    /// when the primitive's schedule at the opening snapshot has
    /// `CashflowRepresentation::Contractual`; `Projected` and `NoResidual`
    /// schedules cannot establish settled coverage and are rejected unless
    /// explicitly recorded here.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub settled_cashflows: IndexMap<String, Vec<CompositeSettledCashflow>>,
}

impl CompositeMarketObservation {
    /// Capture a market context as a dated immutable observation.
    ///
    /// The snapshot stores the complete [`MarketContextState`]. Dynamic
    /// weighting and history restore it rather than mutating the live market.
    ///
    /// # Arguments
    ///
    /// * `date` - Observation date; sequences must be strictly increasing and
    ///   volatility history must end on the rebalance date.
    /// * `market` - Complete market context whose curves, prices, and FX
    ///   matrix are materialized for this date.
    ///
    /// # Errors
    ///
    /// Returns an error when the FX provider cannot supply a coherent snapshot.
    pub fn new(date: Date, market: &MarketContext) -> Result<Self> {
        Ok(Self {
            date,
            state: MarketContextState::try_from(market)?,
            settled_cashflows: IndexMap::new(),
        })
    }

    /// Record owner-qualified settled cashflows for one primitive instrument
    /// during the interval ending on `self.date`.
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Primitive instrument identifier owning the settled cash.
    /// * `flows` - Complete list of unit settled cashflows in `(previous_close, self.date]`.
    #[must_use]
    pub fn with_settled_cashflows(
        mut self,
        instrument_id: impl Into<String>,
        flows: Vec<CompositeSettledCashflow>,
    ) -> Self {
        self.settled_cashflows.insert(instrument_id.into(), flows);
        self
    }

    /// Explicitly confirm zero settled cash for one primitive instrument during
    /// the interval ending on `self.date`.
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Primitive instrument identifier confirmed to have zero
    ///   settled cash in `(previous_close, self.date]`.
    #[must_use]
    pub fn with_confirmed_zero_cashflows(mut self, instrument_id: impl Into<String>) -> Self {
        self.settled_cashflows
            .insert(instrument_id.into(), Vec::new());
        self
    }

    /// Explicitly confirm zero settled cash for multiple primitive instruments
    /// during the interval ending on `self.date`.
    ///
    /// # Arguments
    ///
    /// * `instrument_ids` - Primitive instrument identifiers confirmed to have
    ///   zero settled cash in `(previous_close, self.date]`.
    #[must_use]
    pub fn with_confirmed_zero_cashflows_for<I, Id>(mut self, instrument_ids: I) -> Self
    where
        I: IntoIterator<Item = Id>,
        Id: Into<String>,
    {
        for id in instrument_ids {
            self.settled_cashflows.insert(id.into(), Vec::new());
        }
        self
    }

    pub(crate) fn restore(&self) -> Result<MarketContext> {
        MarketContext::try_from(self.state.clone())
    }
}

pub(super) fn normalized_scores(legs: &[CompositeLegSpec], neutralize: bool) -> Result<Vec<f64>> {
    if !neutralize {
        return Ok(legs.iter().map(|leg| leg.score).collect());
    }
    let positive = legs
        .iter()
        .filter(|leg| leg.score > 0.0)
        .map(|leg| leg.score)
        .sum::<f64>();
    let negative = legs
        .iter()
        .filter(|leg| leg.score < 0.0)
        .map(|leg| leg.score.abs())
        .sum::<f64>();
    if !positive.is_finite() || !negative.is_finite() || positive <= 0.0 || negative <= 0.0 {
        return Err(Error::Validation(
            "neutral weighting requires non-zero positive and negative score totals".to_string(),
        ));
    }
    Ok(legs
        .iter()
        .map(|leg| {
            if leg.score > 0.0 {
                leg.score / positive
            } else {
                leg.score / negative
            }
        })
        .collect())
}

pub(super) fn leg_index(legs: &[CompositeLegSpec], id: &InstrumentId) -> Result<usize> {
    legs.iter()
        .position(|leg| leg.instrument_id == *id)
        .ok_or_else(|| Error::Validation(format!("composite anchor leg '{}' is not present", id)))
}

pub(super) fn convert_amount(
    market: &MarketContext,
    amount: f64,
    from: Currency,
    to: Currency,
    as_of: Date,
) -> Result<f64> {
    if from == to {
        return Ok(amount);
    }
    let rate = market.fx_required()?.rate(FxQuery::new(
        from,
        to,
        as_of,
        finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
    ))?;
    Ok(amount * rate.rate)
}

pub(crate) fn validate_history(
    history: &[CompositeMarketObservation],
    latest_allowed: Option<Date>,
) -> Result<()> {
    if history.windows(2).any(|pair| pair[0].date >= pair[1].date) {
        return Err(Error::Validation(
            "composite market observations must be strictly increasing".to_string(),
        ));
    }
    if latest_allowed.is_some_and(|latest| {
        history
            .last()
            .is_some_and(|observation| observation.date > latest)
    }) {
        return Err(Error::Validation(
            "composite history contains observations after the rebalance date".to_string(),
        ));
    }
    Ok(())
}

pub(super) fn unit_pnl_series(
    instrument_json: &InstrumentJson,
    reporting_currency: Currency,
    history: &[CompositeMarketObservation],
) -> Result<Vec<f64>> {
    validate_history(history, None)?;
    if history.len() < 2 {
        return Ok(Vec::new());
    }
    let instrument = instrument_json.clone().into_boxed()?;
    let mut values = Vec::with_capacity(history.len());
    let mut markets = Vec::with_capacity(history.len());
    for observation in history {
        let market = observation.restore()?;
        let value = instrument.value(&market, observation.date)?;
        values.push(convert_amount(
            &market,
            value.amount(),
            value.currency(),
            reporting_currency,
            observation.date,
        )?);
        markets.push(market);
    }
    let mut pnl = Vec::with_capacity(history.len() - 1);
    for index in 1..history.len() {
        let start = history[index - 1].date;
        let end = history[index].date;
        let ctx = IntervalCashflowContext {
            reporting_currency,
            start_market: &markets[index - 1],
            end_observation: &history[index],
            end_market: &markets[index],
            start,
            end,
        };
        let cashflow_total = match instrument_json {
            InstrumentJson::Composite(nested) => {
                let primitives = nested.flatten_primitives()?;
                let amounts = primitives
                    .iter()
                    .map(|primitive| {
                        let primitive_instrument =
                            primitive.instrument.as_deref().ok_or_else(|| {
                                Error::Internal(
                                    "primitive exposure lost its runtime instrument".to_string(),
                                )
                            })?;
                        cashflows_between(primitive_instrument, primitive.quantity, &ctx)
                    })
                    .collect::<Result<Vec<_>>>()?;
                neumaier_sum(amounts)?
            }
            _ => cashflows_between(instrument.as_ref(), 1.0, &ctx)?,
        };
        pnl.push(values[index] - values[index - 1] + cashflow_total);
    }
    Ok(pnl)
}

/// Dated interval context for resolving owner-qualified settled cashflows on `(start, end]`.
pub(crate) struct IntervalCashflowContext<'a> {
    /// Composite reporting currency.
    pub(crate) reporting_currency: Currency,
    /// Opening market snapshot at `start` (never project from the closing snapshot).
    pub(crate) start_market: &'a MarketContext,
    /// Closing observation at `end`, carrying any explicit settled-cash records.
    pub(crate) end_observation: &'a CompositeMarketObservation,
    /// Closing market snapshot at `end`, used only for FX on flows settling at `end`.
    pub(crate) end_market: &'a MarketContext,
    /// Opening close date (exclusive lower bound).
    pub(crate) start: Date,
    /// Closing close date (inclusive upper bound).
    pub(crate) end: Date,
}

fn translate_settled_flow(
    instrument_id: &str,
    flow_date: Date,
    amount: Money,
    explicit_fx: Option<f64>,
    ctx: &IntervalCashflowContext<'_>,
) -> Result<f64> {
    if amount.currency() == ctx.reporting_currency {
        if let Some(rate) = explicit_fx
            && (!rate.is_finite() || (rate - 1.0).abs() > 0.0)
        {
            return Err(Error::Validation(format!(
                "settled cashflow for '{instrument_id}' on {flow_date} is already in reporting currency {} but supplied fx_rate {rate}",
                ctx.reporting_currency
            )));
        }
        return Ok(amount.amount());
    }
    if let Some(rate) = explicit_fx {
        finstack_quant_core::validation::validate_f64_positive(rate, "settled cashflow fx_rate")?;
        return Ok(amount.amount() * rate);
    }
    if flow_date == ctx.end {
        return convert_amount(
            ctx.end_market,
            amount.amount(),
            amount.currency(),
            ctx.reporting_currency,
            flow_date,
        );
    }
    Err(Error::Validation(format!(
        "cross-currency settled cashflow for '{instrument_id}' on {flow_date} (before close {}) \
         requires an explicit settlement-date fx_rate on the observation",
        ctx.end
    )))
}

pub(crate) fn cashflows_between(
    instrument: &dyn Instrument,
    quantity: f64,
    ctx: &IntervalCashflowContext<'_>,
) -> Result<f64> {
    if let Some(settled_flows) = ctx.end_observation.settled_cashflows.get(instrument.id()) {
        let mut amounts = Vec::with_capacity(settled_flows.len());
        for flow in settled_flows {
            if flow.date <= ctx.start || flow.date > ctx.end {
                return Err(Error::Validation(format!(
                    "settled cashflow for '{}' on {} falls outside interval ({}, {}]",
                    instrument.id(),
                    flow.date,
                    ctx.start,
                    ctx.end
                )));
            }
            let converted =
                translate_settled_flow(instrument.id(), flow.date, flow.amount, flow.fx_rate, ctx)?;
            let scaled = converted * quantity;
            if !scaled.is_finite() {
                return Err(Error::Validation(format!(
                    "scaled settled cashflow for '{}' on {} is non-finite",
                    instrument.id(),
                    flow.date
                )));
            }
            amounts.push(scaled);
        }
        return neumaier_sum(amounts);
    }

    // No explicit settled-cash record: evaluate the schedule at the opening
    // snapshot (never projecting from the closing market) and admit ONLY
    // complete Contractual schedules. Projected and NoResidual schedules cannot
    // establish settled coverage or zero cash.
    let schedule = instrument.cashflow_schedule(ctx.start_market, ctx.start)?;
    match schedule.get_meta().representation {
        finstack_quant_cashflows::builder::CashflowRepresentation::Contractual => {}
        finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual => {
            return Err(Error::Validation(format!(
                "instrument '{}' has a NoResidual cashflow schedule and cannot establish zero \
                 settled cash on ({}, {}]; supply explicit settled_cashflows (or confirmed zero) \
                 on the {} observation",
                instrument.id(),
                ctx.start,
                ctx.end,
                ctx.end
            )));
        }
        finstack_quant_cashflows::builder::CashflowRepresentation::Projected => {
            return Err(Error::Validation(format!(
                "instrument '{}' has a Projected cashflow schedule and cannot establish settled \
                 cash on ({}, {}] by endpoint projection; supply explicit settled_cashflows on \
                 the {} observation",
                instrument.id(),
                ctx.start,
                ctx.end,
                ctx.end
            )));
        }
    }

    let cashflows = schedule.get_settlements(ctx.start, false)?;
    let amounts = cashflows
        .into_iter()
        .filter(|(date, _)| *date > ctx.start && *date <= ctx.end)
        .map(|(date, amount)| {
            translate_settled_flow(instrument.id(), date, amount, None, ctx)
                .map(|converted| converted * quantity)
        })
        .collect::<Result<Vec<_>>>()?;
    neumaier_sum(amounts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::types::{Attributes, InstrumentId};
    use finstack_quant_valuations_equity::real_estate::{
        RealEstateAsset, RealEstateValuationMethod,
    };
    use finstack_quant_valuations_rates::deposit::Deposit;
    use time::macros::date;

    #[test]
    fn cashflows_between_rejects_projected_and_no_residual_without_settled_history() {
        let start = date!(2025 - 01 - 01);
        let mid1 = date!(2025 - 03 - 15);
        let mid2 = date!(2025 - 06 - 15);
        let end = date!(2025 - 09 - 15);
        let after = date!(2025 - 12 - 15);

        // Projected schedule (RealEstateAsset) must be rejected without explicit settled_cashflows.
        let asset = RealEstateAsset::builder()
            .id(InstrumentId::new("RE-PROJECTED"))
            .currency(Currency::USD)
            .valuation_method(RealEstateValuationMethod::Dcf)
            .noi_schedule(vec![
                (start, 50.0),
                (mid1, 100.0),
                (mid2, 200.0),
                (end, 300.0),
                (after, 400.0),
            ])
            .discount_rate_opt(Some(0.05))
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
            .expect("asset");
        let market = MarketContext::new();
        let obs_missing = CompositeMarketObservation::new(end, &market).expect("obs");
        let ctx_missing = IntervalCashflowContext {
            reporting_currency: Currency::USD,
            start_market: &market,
            end_observation: &obs_missing,
            end_market: &market,
            start,
            end,
        };
        let err = cashflows_between(&asset, 2.0, &ctx_missing)
            .expect_err("Projected schedule without settled history must fail");
        assert!(err.to_string().contains("Projected"), "{err}");

        // With explicit owner-qualified settled cashflows in (start, end], it succeeds.
        let obs_settled = obs_missing.clone().with_settled_cashflows(
            "RE-PROJECTED",
            vec![
                CompositeSettledCashflow::new(mid1, Money::from((100_i64, Currency::USD))),
                CompositeSettledCashflow::new(mid2, Money::from((200_i64, Currency::USD))),
                CompositeSettledCashflow::new(end, Money::from((300_i64, Currency::USD))),
            ],
        );
        let ctx_settled = IntervalCashflowContext {
            reporting_currency: Currency::USD,
            start_market: &market,
            end_observation: &obs_settled,
            end_market: &market,
            start,
            end,
        };
        let total = cashflows_between(&asset, 2.0, &ctx_settled).expect("settled cash");
        assert!((total - 1_200.0).abs() < 1e-12, "got {total}");

        // Settled cashflow on `start` (excluded) or after `end` must be rejected.
        let obs_oob = obs_missing.clone().with_settled_cashflows(
            "RE-PROJECTED",
            vec![CompositeSettledCashflow::new(
                start,
                Money::from((50_i64, Currency::USD)),
            )],
        );
        let ctx_oob = IntervalCashflowContext {
            reporting_currency: Currency::USD,
            start_market: &market,
            end_observation: &obs_oob,
            end_market: &market,
            start,
            end,
        };
        assert!(cashflows_between(&asset, 2.0, &ctx_oob).is_err());

        // NoResidual schedule (Equity) without explicit confirmation must be rejected.
        let equity =
            crate::instruments::equity::spot::Equity::new("EQ-1", "EQ", Currency::USD, 1.0, "USD")
                .with_quantity(1.0)
                .with_quoted_spot(100.0);
        let err_eq = cashflows_between(&equity, 1.0, &ctx_missing)
            .expect_err("NoResidual schedule without confirmed zero must fail");
        assert!(err_eq.to_string().contains("NoResidual"), "{err_eq}");

        // Confirmed zero cash on NoResidual schedule returns exact 0.0.
        let obs_zero = obs_missing.with_confirmed_zero_cashflows("EQ-1");
        let ctx_zero = IntervalCashflowContext {
            reporting_currency: Currency::USD,
            start_market: &market,
            end_observation: &obs_zero,
            end_market: &market,
            start,
            end,
        };
        assert_eq!(
            cashflows_between(&equity, 1.0, &ctx_zero).expect("confirmed zero"),
            0.0
        );
    }

    #[test]
    fn cashflows_between_admits_contractual_schedule_from_start_market_and_checks_fx_dates() {
        let start = date!(2025 - 01 - 01);
        let maturity = date!(2025 - 07 - 01);
        let end = date!(2025 - 09 - 01);

        // Same-currency fixed Contractual deposit settling inside (start, end]:
        // Principal 1000 + simple Act/360 interest for 181 days at 5% = 1000 * (1 + 0.05 * 181/360)
        // Offline 60-digit Decimal: 1025.138888888888888888888888888888...
        let deposit = Deposit::builder()
            .id(InstrumentId::new("DEP-USD"))
            .notional(Money::from((1_000_i64, Currency::USD)))
            .start_date(start)
            .maturity(maturity)
            .day_count(DayCount::Act360)
            .business_day_convention(BusinessDayConvention::Unadjusted)
            .fixed_rate_opt(Some(rust_decimal::Decimal::new(5, 2)))
            .discount_curve_id("USD-OIS".into())
            .build()
            .expect("deposit");
        let market = MarketContext::new();
        let obs = CompositeMarketObservation::new(end, &market).expect("obs");
        let ctx = IntervalCashflowContext {
            reporting_currency: Currency::USD,
            start_market: &market,
            end_observation: &obs,
            end_market: &market,
            start,
            end,
        };
        let total = cashflows_between(&deposit, 2.0, &ctx).expect("contractual cash");
        // 2 * 1025.138888888889 = 2050.277777777778
        assert!((total - 2_050.277_777_777_778).abs() < 1e-9, "got {total}");

        // Cross-currency intermediate settled flow without explicit settlement-date fx_rate fails.
        let obs_no_fx = obs.clone().with_settled_cashflows(
            "DEP-USD",
            vec![CompositeSettledCashflow::new(
                maturity,
                Money::from((100_i64, Currency::EUR)),
            )],
        );
        let ctx_no_fx = IntervalCashflowContext {
            reporting_currency: Currency::USD,
            start_market: &market,
            end_observation: &obs_no_fx,
            end_market: &market,
            start,
            end,
        };
        let err = cashflows_between(&deposit, 1.0, &ctx_no_fx)
            .expect_err("cross-currency intermediate flow without fx_rate must fail");
        assert!(err.to_string().contains("fx_rate"), "{err}");

        // With explicit settlement-date fx_rate = 1.15 -> 100 * 1.15 = 115.0.
        let obs_with_fx = obs.with_settled_cashflows(
            "DEP-USD",
            vec![
                CompositeSettledCashflow::new(maturity, Money::from((100_i64, Currency::EUR)))
                    .with_fx_rate(1.15),
            ],
        );
        let ctx_with_fx = IntervalCashflowContext {
            reporting_currency: Currency::USD,
            start_market: &market,
            end_observation: &obs_with_fx,
            end_market: &market,
            start,
            end,
        };
        let translated = cashflows_between(&deposit, 1.0, &ctx_with_fx).expect("fx translated");
        assert!((translated - 115.0).abs() < 1e-12, "got {translated}");
    }
}
