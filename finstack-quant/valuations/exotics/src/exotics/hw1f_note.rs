//! Shared Hull-White 1F Monte Carlo pricer for the structured rate notes.
//!
//! TARNs, snowballs and callable range accruals price off the same HW1F
//! harness: HW1F parameters resolved from the instrument's `model_config`
//! (or an explicit override), a base [`Hw1fMcConfig`] with per-instrument
//! path/seed overrides, and an MC estimate published with its diagnostics.
//! [`Hw1fNotePricer`] owns that shell once; each note supplies its payoff
//! simulation through [`Hw1fNote`].

use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::sync::Arc;

use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, DayCountContext, DayCountContextState, Tenor,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_core::{Error, Result, validation};
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_models::monte_carlo::traits::{PathState, Payoff, PayoffCapture, StateKey};
use finstack_quant_models::rates::clock::model_time;
use finstack_quant_models::rates::hull_white::{HullWhiteCalibrationParams, HullWhiteParams};
use finstack_quant_models::rates::hw1f::{
    FittedHullWhite, Hw1fMcConfig, Hw1fMcPricer, Hw1fTermForward, PeriodForwardCoeffs,
};
use finstack_quant_valuations_core::instruments::pricing::hw1f_params::resolve_cap_floor_hw1f;
use finstack_quant_valuations_core::instruments::pricing_overrides::ModelConfig;
use finstack_quant_valuations_core::instruments::{Instrument, PaymentDisposition, Position};
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;
use rust_decimal::Decimal;

/// Explicit contractual schedule row for one coupon period of a structured rate note.
///
/// Separates the in-advance fixing date, the observed floating index interval
/// `[index_start, index_end]` (with optional distinct index day count), the
/// coupon accrual interval `[accrual_start, accrual_end]`, and the actual
/// coupon payment date so overlapping resets and payments are represented
/// without approximation.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct RateNotePeriod {
    /// In-advance fixing date of the floating reference rate.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub fixing_date: Date,
    /// Value start date of the observed floating index (at or after `fixing_date`).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub index_start: Date,
    /// Maturity date of the observed floating index (strictly after `index_start`).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub index_end: Date,
    /// Contractual coupon accrual start date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub accrual_start: Date,
    /// Contractual coupon accrual end date (strictly after `accrual_start`).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub accrual_end: Date,
    /// Actual coupon payment date (at or after `fixing_date`).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub payment_date: Date,
    /// Optional day-count convention for the floating index period.
    /// Defaults to the note's `day_count` when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_day_count: Option<DayCount>,
}

/// Recorded authorized fixing and optional payment disposition for one elapsed coupon period.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct ObservedCouponFixing {
    /// Contractual fixing date matching the corresponding coupon period.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub fixing_date: Date,
    /// Authorized annual decimal index fixing rate (for example, `0.025` for 2.5%).
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub rate: Decimal,
    /// Explicit payment disposition for this period's coupon on or after its payment date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coupon_status: Option<PaymentDisposition>,
}

/// Outstanding fixed unpaid coupon retained from a processed seasoned prefix.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct PendingNoteCoupon {
    /// Zero-based index of the coupon period in the note schedule.
    pub period_index: usize,
    /// Actual contractual payment date of this pending coupon.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub payment_date: Date,
    /// Applied annual decimal coupon rate for this period.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub coupon_rate: Decimal,
    /// Unsigned holder-perspective coupon cash amount in the note currency.
    pub amount: Money,
    /// Explicit payment disposition on or after `payment_date`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coupon_status: Option<PaymentDisposition>,
}

/// A structured rate note priced by [`Hw1fNotePricer`].
pub trait Hw1fNote: Instrument + Sized + 'static {
    /// Instrument type the pricer is registered under.
    const INSTRUMENT_TYPE: InstrumentType;

    /// Note name used in HW1F parameter-resolution errors (`"TARN"`).
    const LABEL: &'static str;

    /// Instrument identifier, used for per-instrument MC seed overrides.
    fn note_id(&self) -> &InstrumentId;

    /// Exact discount/projection/index identity of the cap/floor calibration used by the note.
    fn hw1f_model_key(&self) -> finstack_quant_core::market_data::context::CapFloorHullWhiteKey;

    /// Instrument-owned model settings (`hw1f_*`, `mc_paths`, seed scenario).
    fn model_config(&self) -> &ModelConfig;

    /// Curve ids attached to a pricing failure's error context.
    fn error_curve_ids(&self) -> Vec<String>;

    /// Simulate the note and return its Monte Carlo PV estimate.
    ///
    /// # Arguments
    ///
    /// * `pricer` - Pricer supplying the effective HW1F parameters and MC
    ///   configuration.
    /// * `market` - Market data holding the note's curves.
    /// * `as_of` - Valuation date.
    ///
    /// # Errors
    ///
    /// Returns an error when the note is invalid, a curve is missing, or the
    /// HW1F parameters cannot be resolved.
    fn hw1f_estimate(
        &self,
        pricer: &Hw1fNotePricer<Self>,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<MoneyEstimate>;
}

/// Hull-White 1F Monte Carlo pricer for a structured rate note `N`.
///
/// Registered under `(N::INSTRUMENT_TYPE, ModelKey::MonteCarloHullWhite1F)`.
/// The default pricer takes HW1F parameters from the instrument's
/// `model_config` or the market's calibrated parameters; instrument MC
/// overrides apply on top of the base configuration.
#[derive(Debug, Clone)]
pub struct Hw1fNotePricer<N> {
    hw_params: Option<HullWhiteCalibrationParams>,
    config: Option<Hw1fMcConfig>,
    training_groups: Option<usize>,
    _note: PhantomData<fn() -> N>,
}

impl<N> Default for Hw1fNotePricer<N> {
    fn default() -> Self {
        Self {
            hw_params: None,
            config: None,
            training_groups: None,
            _note: PhantomData,
        }
    }
}

impl<N: Hw1fNote> Hw1fNotePricer<N> {
    /// Create a pricer with explicit HW1F parameters.
    ///
    /// # Arguments
    ///
    /// * `hw_params` - Mean reversion and volatility used when the instrument's
    ///   `model_config` does not set them.
    pub fn with_hw_params(hw_params: HullWhiteCalibrationParams) -> Self {
        Self {
            hw_params: Some(hw_params),
            ..Self::default()
        }
    }

    /// Set the Monte Carlo configuration (paths, seed, antithetic flag, time
    /// steps) used by this pricer; instrument overrides still apply on top.
    ///
    /// # Arguments
    ///
    /// * `config` - Base Hull-White Monte Carlo configuration. Its literal seed is
    ///   retained unless the instrument selects a seed scenario.
    pub fn with_config(mut self, config: Hw1fMcConfig) -> Self {
        self.config = Some(config);
        self
    }

    /// Set the explicit issuer-LSMC training group count used when the
    /// instrument's `model_config.hw1f_training_groups` is omitted.
    ///
    /// # Arguments
    ///
    /// * `training_groups` - Independent training estimator groups (at least 2)
    ///   used to fit the issuer continuation policy disjoint from pricing groups.
    pub fn with_training_groups(mut self, training_groups: usize) -> Self {
        self.training_groups = Some(training_groups);
        self
    }

    /// Explicit pricer-level issuer-LSMC training group count, if set.
    pub(crate) fn training_groups(&self) -> Option<usize> {
        self.training_groups
    }

    /// HW1F parameters for `inst`: its `model_config`, else this pricer's
    /// explicit parameters, else the market's calibrated cap/floor set.
    pub(crate) fn effective_hw_params(
        &self,
        inst: &N,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<HullWhiteParams> {
        resolve_cap_floor_hw1f(
            &inst.hw1f_model_key(),
            inst.model_config(),
            self.hw_params,
            &format!("{} {}", N::LABEL, inst.note_id()),
            market,
            as_of,
        )
    }

    /// The note family uses per-instrument common random numbers. Its
    /// explicit default scenario is "base" for reproducible risk reruns.
    pub(crate) fn effective_config(&self, inst: &N) -> Hw1fMcConfig {
        let model_config = inst.model_config();
        let scenario = model_config
            .mc_seed_scenario
            .as_deref()
            .or_else(|| self.config.is_none().then_some("base"));
        self.config.unwrap_or_default().with_instrument_overrides(
            inst.note_id(),
            model_config.mc_paths,
            scenario,
        )
    }

    /// Monte Carlo PV estimate of `inst`.
    pub(crate) fn price_estimate(
        &self,
        inst: &N,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<MoneyEstimate> {
        inst.hw1f_estimate(self, market, as_of)
    }

    /// Mean Monte Carlo PV of `inst`.
    pub(crate) fn price_internal(
        &self,
        inst: &N,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Money> {
        Ok(self.price_estimate(inst, market, as_of)?.mean)
    }
}

impl<N: Hw1fNote> Pricer for Hw1fNotePricer<N> {
    fn key(&self) -> PricerKey {
        PricerKey::new(N::INSTRUMENT_TYPE, ModelKey::MonteCarloHullWhite1F)
    }

    #[tracing::instrument(
        name = "hw1f_note.mc.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(
            note = N::LABEL,
            inst_id = %instrument.id(),
            as_of = %as_of,
        ),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let note = expect_inst::<N>(instrument, N::INSTRUMENT_TYPE)?;
        let estimate = self.price_estimate(note, market, as_of).map_err(|e| {
            PricingError::from_core(
                e,
                PricingErrorContext::from_instrument(instrument)
                    .model(ModelKey::MonteCarloHullWhite1F)
                    .curve_ids(note.error_curve_ids()),
            )
        })?;

        let mut result = ValuationResult::stamped(note.id(), as_of, estimate.mean);
        finstack_quant_valuations_core::instruments::pricing::monte_carlo::attach_mc_diagnostics(
            &mut result,
            &estimate,
        )?;
        Ok(result)
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, Currency), PricingError> {
        let note = expect_inst::<N>(instrument, N::INSTRUMENT_TYPE)?;
        self.price_internal(note, market, as_of)
            .map(|m| (m.amount(), m.currency()))
            .map_err(|e| {
                PricingError::from_core(
                    e,
                    PricingErrorContext::from_instrument(instrument)
                        .model(ModelKey::MonteCarloHullWhite1F)
                        .curve_ids(note.error_curve_ids()),
                )
            })
    }
}

/// Exact zero estimate of a note with no remaining cashflows.
pub(crate) fn zero_estimate(currency: Currency) -> MoneyEstimate {
    MoneyEstimate::deterministic(Money::from((0_i64, currency)))
}

/// Return true when every Hull-White volatility knot is identically zero.
pub(crate) fn is_zero_volatility(params: &HullWhiteParams) -> bool {
    params.get_values().iter().all(|&sigma| sigma == 0.0)
}

/// Apply the holder `position` sign (`Long` = +1, `Short` = -1) to a holder-view PV estimate.
pub(crate) fn apply_position_to_estimate(
    mut estimate: MoneyEstimate,
    position: Position,
) -> Result<MoneyEstimate> {
    if position == Position::Short {
        estimate.mean = estimate.mean.checked_neg();
        estimate.ci_95 = estimate
            .ci_95
            .map(|(lo, hi)| (hi.checked_neg(), lo.checked_neg()));
        estimate.validate()?;
    }
    Ok(estimate)
}

/// Sign a holder-perspective monetary amount by `position`.
pub(crate) fn signed_money(amount: Money, position: Position) -> Money {
    if position.sign() < 0.0 {
        amount.checked_neg()
    } else {
        amount
    }
}

/// Exact checked Decimal multiplication rejecting overflow and nonzero underflow.
pub(crate) fn checked_decimal_mul(lhs: Decimal, rhs: Decimal) -> Result<Decimal> {
    let product = lhs.checked_mul(rhs).ok_or_else(|| {
        Error::Validation(format!("Decimal multiplication overflow: {lhs} * {rhs}"))
    })?;
    if !lhs.is_zero() && !rhs.is_zero() && product.is_zero() {
        return Err(Error::Validation(format!(
            "Decimal multiplication underflowed to zero: {lhs} * {rhs}"
        )));
    }
    Ok(product)
}

/// Coupon period boundaries: `start_date` followed by every payment date.
///
/// Period `i` accrues over `[boundaries[i], boundaries[i + 1]]`, fixes in
/// advance at `boundaries[i]` and pays at `boundaries[i + 1]`.
pub(crate) fn period_boundaries(start_date: Date, payment_dates: &[Date]) -> Vec<Date> {
    std::iter::once(start_date)
        .chain(payment_dates.iter().copied())
        .collect()
}

/// Validate an explicit [`RateNotePeriod`] schedule against `start_date` and `payment_dates`.
pub(crate) fn validate_rate_note_periods(
    label: &str,
    start_date: Date,
    payment_dates: &[Date],
    periods: &[RateNotePeriod],
) -> Result<()> {
    validation::require_with(!periods.is_empty(), || {
        format!("{label} periods must not be empty")
    })?;
    validation::require_with(periods.len() == payment_dates.len(), || {
        format!(
            "{label} periods length ({}) must match payment_dates length ({})",
            periods.len(),
            payment_dates.len()
        )
    })?;
    let fixing_dates: Vec<Date> = periods.iter().map(|p| p.fixing_date).collect();
    validation::validate_sorted_strict(&fixing_dates, &format!("{label} period fixing_dates"))?;
    let period_payments: Vec<Date> = periods.iter().map(|p| p.payment_date).collect();
    validation::validate_sorted_strict(&period_payments, &format!("{label} period payment_dates"))?;
    for (idx, (period, &expected_payment)) in periods.iter().zip(payment_dates).enumerate() {
        validation::require_with(period.payment_date == expected_payment, || {
            format!(
                "{label} period {idx} payment_date ({}) must match payment_dates[{idx}] ({expected_payment})",
                period.payment_date
            )
        })?;
        validation::require_with(period.index_start >= period.fixing_date, || {
            format!(
                "{label} period {idx} index_start ({}) must be on or after fixing_date ({})",
                period.index_start, period.fixing_date
            )
        })?;
        validation::require_with(period.index_end > period.index_start, || {
            format!(
                "{label} period {idx} index_end ({}) must be strictly after index_start ({})",
                period.index_end, period.index_start
            )
        })?;
        validation::require_with(period.accrual_end > period.accrual_start, || {
            format!(
                "{label} period {idx} accrual_end ({}) must be strictly after accrual_start ({})",
                period.accrual_end, period.accrual_start
            )
        })?;
        validation::require_with(period.payment_date >= period.fixing_date, || {
            format!(
                "{label} period {idx} payment_date ({}) must be on or after fixing_date ({})",
                period.payment_date, period.fixing_date
            )
        })?;
    }
    let first_start = periods[0].fixing_date.min(periods[0].accrual_start);
    validation::require_with(start_date <= first_start, || {
        format!(
            "{label} start_date ({start_date}) must be on or before the first period start ({first_start})"
        )
    })?;
    Ok(())
}

/// Resolve the full per-period schedule for a structured rate note.
///
/// Uses explicit `periods` when supplied; otherwise builds standard consecutive
/// in-advance periods from `start_date`, `payment_dates`, and `index_tenor`.
pub(crate) fn resolve_rate_note_periods(
    start_date: Date,
    payment_dates: &[Date],
    index_tenor: Tenor,
    periods: Option<&[RateNotePeriod]>,
) -> Result<Vec<RateNotePeriod>> {
    if let Some(explicit) = periods {
        return Ok(explicit.to_vec());
    }
    let boundaries = period_boundaries(start_date, payment_dates);
    let mut resolved = Vec::with_capacity(payment_dates.len());
    for window in boundaries.windows(2) {
        let start = window[0];
        let end = window[1];
        let index_end = index_tenor.add_to_date(start, None, BusinessDayConvention::Unadjusted)?;
        resolved.push(RateNotePeriod {
            fixing_date: start,
            index_start: start,
            index_end,
            accrual_start: start,
            accrual_end: end,
            payment_date: end,
            index_day_count: None,
        });
    }
    Ok(resolved)
}

/// Validate a positive, finite coupon accrual fraction for one period.
pub(crate) fn period_accrual_fraction(
    label: &str,
    id: &InstrumentId,
    day_count: DayCount,
    period: &RateNotePeriod,
) -> Result<f64> {
    let yf = day_count.year_fraction(
        period.accrual_start,
        period.accrual_end,
        DayCountContext::default(),
    )?;
    if !yf.is_finite() || yf <= 0.0 {
        return Err(Error::Validation(format!(
            "{label} {} has invalid accrual fraction {yf} for {} to {}",
            id.as_str(),
            period.accrual_start,
            period.accrual_end
        )));
    }
    Ok(yf)
}

/// Validate a positive, finite index year fraction for one period.
pub(crate) fn period_index_fraction(
    label: &str,
    id: &InstrumentId,
    default_day_count: DayCount,
    period: &RateNotePeriod,
) -> Result<f64> {
    let index_day_count = period.index_day_count.unwrap_or(default_day_count);
    let yf = index_day_count.year_fraction(
        period.index_start,
        period.index_end,
        DayCountContext::default(),
    )?;
    if !yf.is_finite() || yf <= 0.0 {
        return Err(Error::Validation(format!(
            "{label} {} has invalid index fraction {yf} for {} to {}",
            id.as_str(),
            period.index_start,
            period.index_end
        )));
    }
    Ok(yf)
}

/// Project the contractual index forward rate for one [`RateNotePeriod`].
pub(crate) fn projected_period_forward(
    label: &str,
    id: &InstrumentId,
    forward_curve: &ForwardCurve,
    default_day_count: DayCount,
    period: &RateNotePeriod,
) -> Result<f64> {
    let index_yf = period_index_fraction(label, id, default_day_count, period)?;
    forward_curve.rate_between_dates(period.index_start, period.index_end, index_yf)
}

/// Build a validated `CFKind::Floating` row with contractual accrual metadata.
pub(crate) fn build_floating_coupon_flow(
    period: &RateNotePeriod,
    day_count: DayCount,
    accrual_fraction: f64,
    effective_rate: f64,
    projected_index_rate: Option<f64>,
    amount: Money,
) -> Result<CashFlow> {
    let accrual = CashFlowAccrual::new(
        period.accrual_start,
        period.accrual_end,
        day_count,
        projected_index_rate,
        DayCountContextState::default(),
    )?;
    CashFlowParams::new(
        period.payment_date,
        Some(period.fixing_date),
        amount,
        CFKind::Floating,
        accrual_fraction,
        Some(effective_rate),
    )
    .with_accrual(accrual)
    .build()
}

/// Build a validated principal redemption row (`CFKind::Notional` or `CFKind::PrePayment`).
pub(crate) fn build_principal_redemption_flow(
    payment_date: Date,
    retired_date: Date,
    cash_amount: Money,
    retired_par: Money,
    kind: CFKind,
) -> Result<CashFlow> {
    CashFlowParams::new(payment_date, None, cash_amount, kind, 0.0, None)
        .with_principal(retired_par.checked_neg(), retired_date)
        .build()
}

/// Zero period cash while no coupon is paid in `(start, end]`.
///
/// Such a note records no coupon fixings, so the amount of a coupon paid
/// inside the window is unknown. Collecting it fails instead of reporting zero.
pub(crate) fn no_coupon_cash(
    id: &InstrumentId,
    payment_dates: &[Date],
    (start, end): (Date, Date),
    base_currency: Currency,
) -> Result<finstack_quant_valuations_core::metrics::PeriodCash> {
    match payment_dates
        .iter()
        .find(|&&date| date > start && date <= end)
    {
        None => Ok(finstack_quant_valuations_core::metrics::PeriodCash::zero(
            base_currency,
        )),
        Some(paid) => Err(Error::Validation(format!(
            "'{id}' pays a coupon on {paid}, inside the window {start} to {end}, but records no \
             coupon fixings, so the amount paid is unknown"
        ))),
    }
}

/// One future stochastic fixing scheduled on a simulation node.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ScheduledFixing {
    /// Zero-based period index in the full contractual schedule.
    pub(crate) period_index: usize,
    /// Contractual payment date for this period's coupon (and any redemption).
    pub(crate) payment_date: Date,
    /// Coupon accrual year fraction under the contract day-count.
    pub(crate) accrual_fraction: f64,
    /// HW1F bond-reconstruction coefficients for the period's floating index.
    pub(crate) forward_coeffs: PeriodForwardCoeffs,
    /// Whether this period is the final scheduled period of the note.
    pub(crate) is_last_period: bool,
}

/// Pre-resolved fixed cash from a seasoned or origin (`t = 0`) fixing.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PreFixedPayment {
    /// Zero-based period index.
    pub(crate) period_index: usize,
    /// Actual payment date (`>= as_of`).
    pub(crate) payment_date: Date,
    /// Holder-perspective coupon cash amount (if any).
    pub(crate) coupon: Option<f64>,
    /// Holder-perspective principal cash amount (if redemption occurs on this period).
    pub(crate) principal: Option<f64>,
    /// Whether this fixing was set at `t = 0` (`fixing_date == as_of`) for capture parity.
    pub(crate) from_origin_fixing: bool,
}

/// Chronological actions executing on one positive simulation node (`date > as_of`).
#[derive(Debug, Clone)]
pub(crate) struct NodeAction {
    /// Simulation node date (`> as_of`).
    pub(crate) date: Date,
    /// Period indices fixed strictly before `date` whose payment settles on `date`.
    pub(crate) settle_prior_periods: Vec<usize>,
    /// Stochastic fixings occurring on `date`, in ascending period order.
    pub(crate) fixings: Vec<ScheduledFixing>,
    /// Period indices whose fixing and payment both occur on `date`.
    pub(crate) settle_same_day_periods: Vec<usize>,
}

/// Prepared HW1F event schedule for a live stochastic structured rate note.
pub(crate) struct PreparedNoteSchedule {
    pub(crate) total_periods: usize,
    pub(crate) nodes: Arc<[NodeAction]>,
    pub(crate) event_times: Vec<f64>,
    pub(crate) terminal_time: f64,
    pub(crate) initial_cash_t0: f64,
    pub(crate) initial_pending: Arc<[PreFixedPayment]>,
    pub(crate) hw_params: HullWhiteParams,
    pub(crate) config: Hw1fMcConfig,
}

/// Inputs required to build a chronological HW1F note event schedule.
pub(crate) struct NoteScheduleInputs<'a> {
    pub(crate) label: &'static str,
    pub(crate) id: &'a InstrumentId,
    pub(crate) discount_curve_id: &'a CurveId,
    pub(crate) forward_curve_id: &'a CurveId,
    pub(crate) index_tenor: Tenor,
    pub(crate) day_count: DayCount,
    pub(crate) periods: &'a [RateNotePeriod],
    pub(crate) first_stochastic_idx: usize,
    pub(crate) initial_cash_t0: f64,
    pub(crate) initial_pending: Vec<PreFixedPayment>,
}

/// Build the chronological simulation nodes from future stochastic fixings and
/// any already-fixed future pending payments.
pub(crate) fn build_note_schedule<N: Hw1fNote>(
    note: &N,
    pricer: &Hw1fNotePricer<N>,
    inputs: NoteScheduleInputs<'_>,
    market: &MarketContext,
    as_of: Date,
) -> Result<PreparedNoteSchedule> {
    let NoteScheduleInputs {
        label,
        id,
        discount_curve_id,
        forward_curve_id,
        index_tenor,
        day_count,
        periods,
        first_stochastic_idx,
        initial_cash_t0,
        initial_pending,
    } = inputs;
    let discount_curve = market.get_discounting(discount_curve_id.as_ref())?;
    market.validate_term_projection(forward_curve_id)?;
    let forward_curve = market.get_forward(forward_curve_id.as_ref())?;
    finstack_quant_valuations_core::instruments::pricing::term_fixings::validate_term_curve_tenor(
        forward_curve.as_ref(),
        index_tenor,
        id.as_str(),
    )?;

    let hw_params = pricer.effective_hw_params(note, market, as_of)?;
    let term_forward = Hw1fTermForward::new(hw_params.clone(), discount_curve.as_ref(), as_of)?;

    let mut node_map: BTreeMap<Date, NodeAction> = BTreeMap::new();
    fn node_entry(map: &mut BTreeMap<Date, NodeAction>, date: Date) -> &mut NodeAction {
        map.entry(date).or_insert_with(|| NodeAction {
            date,
            settle_prior_periods: Vec::new(),
            fixings: Vec::new(),
            settle_same_day_periods: Vec::new(),
        })
    }

    for pending in &initial_pending {
        if pending.payment_date > as_of {
            node_entry(&mut node_map, pending.payment_date)
                .settle_prior_periods
                .push(pending.period_index);
        }
    }

    let last_idx = periods.len().saturating_sub(1);
    for (idx, period) in periods.iter().enumerate().skip(first_stochastic_idx) {
        if period.fixing_date <= as_of {
            return Err(Error::Validation(format!(
                "{label} {} period {idx} fixing date {} is not after valuation date {as_of}",
                id.as_str(),
                period.fixing_date
            )));
        }
        let accrual_fraction = period_accrual_fraction(label, id, day_count, period)?;
        let index_tau = period_index_fraction(label, id, day_count, period)?;
        let fixing_time = model_time(as_of, period.fixing_date);
        let index_start_time = model_time(as_of, period.index_start);
        let index_end_time = model_time(as_of, period.index_end);
        let coeffs = term_forward.projected_period(
            fixing_time,
            index_start_time,
            index_end_time,
            index_tau,
            (
                forward_curve.df_on_date(period.index_start)?,
                forward_curve.df_on_date(period.index_end)?,
            ),
        )?;
        let scheduled = ScheduledFixing {
            period_index: idx,
            payment_date: period.payment_date,
            accrual_fraction,
            forward_coeffs: coeffs,
            is_last_period: idx == last_idx,
        };
        node_entry(&mut node_map, period.fixing_date)
            .fixings
            .push(scheduled);
        if period.payment_date == period.fixing_date {
            node_entry(&mut node_map, period.payment_date)
                .settle_same_day_periods
                .push(idx);
        } else {
            node_entry(&mut node_map, period.payment_date)
                .settle_prior_periods
                .push(idx);
        }
    }

    let nodes: Vec<NodeAction> = node_map.into_values().collect();
    if nodes.is_empty() {
        return Err(Error::Validation(format!(
            "{label} {} has no future events after {as_of}",
            id.as_str()
        )));
    }
    let event_times: Vec<f64> = nodes
        .iter()
        .map(|node| model_time(as_of, node.date))
        .collect();
    let terminal_time = *event_times.last().ok_or_else(|| {
        Error::Validation(format!("{label} {} has empty event schedule", id.as_str()))
    })?;

    Ok(PreparedNoteSchedule {
        total_periods: periods.len(),
        nodes: Arc::from(nodes),
        event_times,
        terminal_time,
        initial_cash_t0,
        initial_pending: Arc::from(initial_pending),
        hw_params,
        config: pricer.effective_config(note),
    })
}

/// Run the shared HW1F Monte Carlo engine over a [`PreparedNoteSchedule`].
pub(crate) fn run_hw1f_note_mc<P: Payoff + Clone + Send + Sync + 'static>(
    discount_curve_id: &CurveId,
    currency: Currency,
    position: Position,
    market: &MarketContext,
    as_of: Date,
    prepared: PreparedNoteSchedule,
    make_payoff: impl FnOnce(usize, Arc<[NodeAction]>, f64, Arc<[PreFixedPayment]>) -> P,
) -> Result<MoneyEstimate> {
    let discount_curve = market.get_discounting(discount_curve_id.as_ref())?;
    let mc = Hw1fMcPricer {
        terminal_time: prepared.terminal_time,
        sampling_times: Vec::new(),
        model: FittedHullWhite::new(prepared.hw_params, discount_curve, as_of)?,
        event_times: prepared.event_times,
        config: prepared.config.sampling(),
        currency,
    };
    let payoff = make_payoff(
        prepared.total_periods,
        prepared.nodes,
        prepared.initial_cash_t0,
        prepared.initial_pending,
    );
    let estimate = mc.price(|| payoff.clone(), None)?.estimate;
    apply_position_to_estimate(estimate, position)
}

#[derive(Debug, Clone, Copy, Default)]
struct PendingSlot {
    payment_date: Option<Date>,
    coupon: Option<f64>,
    principal: Option<f64>,
    from_origin_fixing: bool,
}

#[derive(Debug, Clone, Copy)]
struct PaidCaptureRecord {
    payment_date: Date,
    coupon: Option<f64>,
    principal: Option<f64>,
    from_origin_fixing: bool,
}

/// Shared multi-pending event ledger for structured rate note payoffs.
///
/// Tracks every period's pending coupon and redemption independently so
/// overlapping reset/payment dates, co-dated events, and seasoned pending
/// claims settle on their exact contractual payment dates.
#[derive(Debug, Clone)]
pub(crate) struct PathwiseCouponLedger {
    nodes: Arc<[NodeAction]>,
    initial_cash_t0: f64,
    initial_pending: Arc<[PreFixedPayment]>,
    pending_slots: Vec<PendingSlot>,
    pub(crate) discounted_pv: f64,
    next_node: usize,
    last_paid: Vec<PaidCaptureRecord>,
    last_fixed: Vec<(f64, Option<f64>)>,
    pub(crate) redemption_step: Option<usize>,
    redeemed: bool,
    initial_redeemed: bool,
}

impl PathwiseCouponLedger {
    /// Construct a new multi-pending ledger over a prepared node schedule.
    pub(crate) fn new(
        total_periods: usize,
        nodes: Arc<[NodeAction]>,
        initial_cash_t0: f64,
        initial_pending: Arc<[PreFixedPayment]>,
        initial_redeemed: bool,
    ) -> Self {
        let mut ledger = Self {
            nodes,
            initial_cash_t0,
            initial_pending,
            pending_slots: vec![PendingSlot::default(); total_periods],
            discounted_pv: 0.0,
            next_node: 0,
            last_paid: Vec::new(),
            last_fixed: Vec::new(),
            redemption_step: None,
            redeemed: initial_redeemed,
            initial_redeemed,
        };
        ledger.populate_initial();
        ledger
    }

    fn populate_initial(&mut self) {
        self.discounted_pv = self.initial_cash_t0;
        for slot in &mut self.pending_slots {
            *slot = PendingSlot::default();
        }
        for &p in self.initial_pending.iter() {
            if let Some(slot) = self.pending_slots.get_mut(p.period_index) {
                slot.payment_date = Some(p.payment_date);
                slot.coupon = p.coupon;
                slot.principal = p.principal;
                slot.from_origin_fixing = p.from_origin_fixing;
            }
        }
    }

    /// Record one fixed coupon (and optional principal redemption) in its period slot.
    pub(crate) fn schedule_period_payment(
        &mut self,
        fixing: ScheduledFixing,
        coupon: f64,
        notional: f64,
        target_reached: bool,
        reached_target_value: Option<f64>,
    ) {
        let redeems_here = target_reached || fixing.is_last_period;
        if redeems_here {
            self.redeemed = true;
        }
        if let Some(slot) = self.pending_slots.get_mut(fixing.period_index) {
            slot.payment_date = Some(fixing.payment_date);
            slot.coupon = Some(coupon);
            if redeems_here {
                slot.principal = Some(notional);
            }
            slot.from_origin_fixing = false;
        }
        self.last_fixed.push((coupon, reached_target_value));
    }

    pub(crate) fn observes_short_rate(&self) -> bool {
        !self.redeemed
            && self
                .nodes
                .get(self.next_node)
                .is_some_and(|node| !node.fixings.is_empty())
    }

    fn settle_slot(&mut self, period_index: usize, log_bank: f64, step: usize) -> Result<()> {
        let Some(slot) = self.pending_slots.get_mut(period_index) else {
            return Ok(());
        };
        let coupon = slot.coupon.take();
        let principal = slot.principal.take();
        let payment_date = slot.payment_date.take();
        let from_origin_fixing = slot.from_origin_fixing;
        slot.from_origin_fixing = false;
        if coupon.is_none() && principal.is_none() {
            return Ok(());
        }
        if principal.is_some() {
            self.redemption_step = Some(step);
        }
        let cash = coupon.unwrap_or(0.0) + principal.unwrap_or(0.0);
        if cash != 0.0 {
            self.discounted_pv +=
                finstack_quant_models::rates::hw1f::discount_cash(cash, log_bank)?;
        }
        if let Some(date) = payment_date {
            self.last_paid.push(PaidCaptureRecord {
                payment_date: date,
                coupon,
                principal,
                from_origin_fixing,
            });
        }
        Ok(())
    }

    /// Execute one simulation node in contractual phase order:
    /// 1. Settle payments fixed strictly before this node.
    /// 2. Run stochastic fixings on this node (while not redeemed).
    /// 3. Settle any payment whose fixing and payment share this node.
    pub(crate) fn step_node(
        &mut self,
        state: &mut PathState,
        mut on_fixing: impl FnMut(&mut Self, ScheduledFixing, f64) -> Result<()>,
    ) -> Result<()> {
        let Some(node_idx) = (self.next_node < self.nodes.len()).then_some(self.next_node) else {
            return Ok(());
        };
        self.next_node += 1;
        self.last_paid.clear();
        self.last_fixed.clear();

        let log_bank = state
            .get(StateKey::LogBankAccount)
            .filter(|v| v.is_finite())
            .ok_or_else(|| Error::Validation("missing or invalid payment bank account".into()))?;

        let nodes = Arc::clone(&self.nodes);
        let node = &nodes[node_idx];

        // Phase 1: settle prior-fixed payments due on this date.
        for &period_index in &node.settle_prior_periods {
            self.settle_slot(period_index, log_bank, state.step)?;
        }

        // Phase 2: execute fixings on this date while the note has not redeemed.
        if !self.redeemed && !node.fixings.is_empty() {
            let short_rate = state
                .get(StateKey::ShortRate)
                .filter(|r| r.is_finite())
                .ok_or_else(|| Error::Validation("missing or invalid fixing short rate".into()))?;
            for &fixing in &node.fixings {
                if self.redeemed {
                    break;
                }
                on_fixing(self, fixing, short_rate)?;
            }
        }

        // Phase 3: settle same-day-fixed payments due on this date.
        for &period_index in &node.settle_same_day_periods {
            self.settle_slot(period_index, log_bank, state.step)?;
        }

        Ok(())
    }

    pub(crate) fn capture(
        &self,
        state: &PathState,
        currency: Currency,
        path: &mut PayoffCapture<'_>,
    ) -> Result<()> {
        use finstack_quant_models::capture::{CapturedCashflow, PricingEvent};
        for record in &self.last_paid {
            if let Some(coupon) = record.coupon
                && record.from_origin_fixing
            {
                Self::capture_fixing(path, 0, 0.0, coupon, None)?;
            }
            if let (Some(coupon), Some(principal)) = (record.coupon, record.principal) {
                path.set_settlement(Money::from_model_value(coupon + principal, currency)?);
            }
            for (amount, component) in [(record.coupon, "coupon"), (record.principal, "redemption")]
            {
                if let Some(value) = amount {
                    path.event(
                        component,
                        PricingEvent {
                            step: state.step,
                            time: state.time,
                            value: Some(value),
                            ..Default::default()
                        },
                    )?;
                    if path.request().cashflows {
                        path.cashflow(
                            component,
                            CapturedCashflow {
                                step: state.step,
                                time: state.time,
                                payment_time: Some(state.time),
                                payment_date: Some(record.payment_date),
                                discount_factor: path.discount_factor(),
                                amount: Money::from_model_value(value, currency)?,
                                component: String::new(),
                            },
                        )?;
                    }
                }
            }
        }
        for &(coupon, reached_target) in &self.last_fixed {
            Self::capture_fixing(path, state.step, state.time, coupon, reached_target)?;
        }
        Ok(())
    }

    fn capture_fixing(
        path: &mut PayoffCapture<'_>,
        step: usize,
        time: f64,
        coupon: f64,
        reached_target: Option<f64>,
    ) -> Result<()> {
        for (kind, value) in [
            ("coupon_fixing", Some(coupon)),
            ("target_reached", reached_target),
        ] {
            if value.is_none() {
                continue;
            }
            path.event(
                kind,
                finstack_quant_models::capture::PricingEvent {
                    step,
                    time,
                    value,
                    ..Default::default()
                },
            )?;
        }
        Ok(())
    }

    pub(crate) fn value(&self, currency: Currency) -> Result<Money> {
        let any_unsettled = self
            .pending_slots
            .iter()
            .any(|slot| slot.coupon.is_some() || slot.principal.is_some());
        if !self.redeemed || any_unsettled {
            return Err(Error::Validation(
                "incomplete coupon or redemption settlement".into(),
            ));
        }
        Money::from_model_value(self.discounted_pv, currency)
    }

    pub(crate) fn reset(&mut self) {
        self.next_node = 0;
        self.last_paid.clear();
        self.last_fixed.clear();
        self.redemption_step = None;
        self.redeemed = self.initial_redeemed;
        self.populate_initial();
    }
}
