//! Shared Hull-White 1F Monte Carlo pricer for the structured rate notes.
//!
//! TARNs, snowballs and callable range accruals price off the same HW1F
//! harness: HW1F parameters resolved from the instrument's `model_config`
//! (or an explicit override), a base [`Hw1fMcConfig`] with per-instrument
//! path/seed overrides, and an MC estimate published with its diagnostics.
//! [`Hw1fNotePricer`] owns that shell once; each note supplies its payoff
//! simulation through [`Hw1fNote`].

use std::marker::PhantomData;
use std::sync::Arc;

use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, DayCountContext, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::ForwardCurve;

use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_models::monte_carlo::traits::{PathState, Payoff, PayoffCapture, StateKey};
use finstack_quant_models::rates::clock::model_time;
use finstack_quant_models::rates::hull_white::{HullWhiteCalibrationParams, HullWhiteParams};
use finstack_quant_models::rates::hw1f::{
    CouponEvent, FittedHullWhite, Hw1fMcConfig, Hw1fMcPricer, Hw1fTermForward, PeriodForwardCoeffs,
};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing::hw1f_params::resolve_cap_floor_hw1f;
use finstack_quant_valuations_core::instruments::pricing_overrides::ModelConfig;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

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
    _note: PhantomData<fn() -> N>,
}

impl<N> Default for Hw1fNotePricer<N> {
    fn default() -> Self {
        Self {
            hw_params: None,
            config: None,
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
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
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
pub(crate) fn zero_estimate(currency: finstack_quant_core::currency::Currency) -> MoneyEstimate {
    MoneyEstimate::deterministic(Money::from((0_i64, currency)))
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
        Some(paid) => Err(finstack_quant_core::Error::Validation(format!(
            "'{id}' pays a coupon on {paid}, inside the window {start} to {end}, but records no \
             coupon fixings, so the amount paid is unknown"
        ))),
    }
}

/// Project the contractual `index_tenor` forward rate starting at `proj_start`.
pub(crate) fn projected_index_forward(
    forward_curve: &ForwardCurve,
    day_count: DayCount,
    proj_start: Date,
    index_tenor: Tenor,
) -> Result<f64> {
    let index_end = index_tenor.add_to_date(proj_start, None, BusinessDayConvention::Unadjusted)?;
    let index_yf = day_count.year_fraction(proj_start, index_end, DayCountContext::default())?;
    forward_curve.rate_between_dates(proj_start, index_end, index_yf)
}

/// Immutable coupon-note metadata needed to build an in-advance HW1F schedule.
pub(crate) struct InAdvanceNoteSpec<'a> {
    pub(crate) label: &'static str,
    pub(crate) id: &'a InstrumentId,
    pub(crate) start_date: Date,
    pub(crate) payment_dates: &'a [Date],
    pub(crate) index_tenor: Tenor,
    pub(crate) forward_curve_id: &'a CurveId,
    pub(crate) discount_curve_id: &'a CurveId,
    pub(crate) day_count: DayCount,
    pub(crate) currency: Currency,
}

/// Prepared in-advance HW1F schedule and simulation inputs for live notes.
pub(crate) struct PreparedInAdvanceSchedule {
    pub(crate) events: Arc<[CouponEvent]>,
    pub(crate) event_times: Vec<f64>,
    pub(crate) hw_params: HullWhiteParams,
    pub(crate) final_coupon_date: Date,
    pub(crate) config: Hw1fMcConfig,
}

/// Build an in-advance coupon event schedule and HW1F parameters for a rate note.
///
/// Returns `Ok(None)` when `as_of >= final_coupon_date`.
pub(crate) fn build_in_advance_coupon_schedule<N: Hw1fNote>(
    note: &N,
    pricer: &Hw1fNotePricer<N>,
    spec: &InAdvanceNoteSpec<'_>,
    market: &MarketContext,
    as_of: Date,
    seasoned_err_msg: &str,
) -> Result<Option<PreparedInAdvanceSchedule>> {
    let first_coupon_date = spec.start_date;
    let final_coupon_date = *spec.payment_dates.last().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!("{} requires payment dates", spec.label))
    })?;
    if as_of >= final_coupon_date {
        return Ok(None);
    }
    if as_of > first_coupon_date {
        return Err(finstack_quant_core::Error::Validation(
            seasoned_err_msg.to_string(),
        ));
    }

    let discount_curve = market.get_discounting(spec.discount_curve_id.as_ref())?;
    market.validate_term_projection(spec.forward_curve_id)?;
    let forward_curve = market.get_forward(spec.forward_curve_id.as_ref())?;
    finstack_quant_valuations_core::instruments::pricing::term_fixings::validate_term_curve_tenor(
        forward_curve.as_ref(),
        spec.index_tenor,
        spec.id.as_str(),
    )?;

    let hw_params = pricer.effective_hw_params(note, market, as_of)?;
    let term_forward = Hw1fTermForward::new(hw_params.clone(), discount_curve.as_ref(), as_of)?;
    let boundaries = period_boundaries(spec.start_date, spec.payment_dates);
    let mut events = Vec::new();
    let mut event_times = Vec::new();

    for period in boundaries.windows(2) {
        let start = period[0];
        let end = period[1];
        if end <= as_of {
            continue;
        }
        let accrual_fraction =
            spec.day_count
                .year_fraction(start, end, DayCountContext::default())?;
        if !accrual_fraction.is_finite() || accrual_fraction <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{} {} has invalid accrual fraction {accrual_fraction} for {start} to {end}",
                spec.label,
                spec.id.as_str()
            )));
        }
        let discount_factor = discount_curve.as_ref().df_between_dates(as_of, end)?;

        let proj_start = start.max(as_of);
        let index_end =
            spec.index_tenor
                .add_to_date(proj_start, None, BusinessDayConvention::Unadjusted)?;
        let accrual_tau =
            spec.day_count
                .year_fraction(proj_start, index_end, DayCountContext::default())?;
        let projected_index_rate =
            forward_curve.rate_between_dates(proj_start, index_end, accrual_tau)?;

        if start > as_of {
            let fixing_time = model_time(as_of, start);
            if !fixing_time.is_finite() || fixing_time <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{} {} has invalid fixing time {fixing_time} for period start {start}",
                    spec.label,
                    spec.id.as_str()
                )));
            }
            event_times.push(fixing_time);
            let coeffs = term_forward.projected_period(
                fixing_time,
                fixing_time,
                model_time(as_of, index_end),
                accrual_tau,
                (
                    forward_curve.df_on_date(proj_start)?,
                    forward_curve.df_on_date(index_end)?,
                ),
            )?;
            events.push(CouponEvent {
                payment_date: end,
                accrual_fraction,
                discount_factor,
                forward_coeffs: coeffs,
                needs_path_sample: true,
            });
        } else {
            events.push(CouponEvent {
                payment_date: end,
                accrual_fraction,
                discount_factor,
                forward_coeffs: PeriodForwardCoeffs::known(projected_index_rate)?,
                needs_path_sample: false,
            });
        }
    }

    if events.is_empty() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{} {} has no future coupon period after {as_of}",
            spec.label,
            spec.id.as_str()
        )));
    }

    Ok(Some(PreparedInAdvanceSchedule {
        events: Arc::from(events),
        event_times,
        hw_params,
        final_coupon_date,
        config: pricer.effective_config(note),
    }))
}

/// Launch HW1F Monte Carlo or deterministic exact settlement for a prepared note schedule.
pub(crate) fn run_hw1f_coupon_mc<P: Payoff + Clone + Send + Sync + 'static>(
    spec: &InAdvanceNoteSpec<'_>,
    market: &MarketContext,
    as_of: Date,
    prepared: PreparedInAdvanceSchedule,
    make_payoff: impl FnOnce(Arc<[CouponEvent]>, bool) -> P,
    settle_deterministic: impl FnOnce(&mut P) -> Result<()>,
) -> Result<MoneyEstimate> {
    let config = prepared.config;
    if prepared.event_times.is_empty() {
        let mut payoff = make_payoff(Arc::clone(&prepared.events), false);
        settle_deterministic(&mut payoff)?;
        let pv = payoff.value(spec.currency)?;
        return Ok(MoneyEstimate::deterministic(pv));
    }

    let discount_curve = market.get_discounting(spec.discount_curve_id.as_ref())?;
    let mut event_times = prepared.event_times;
    let terminal_time = model_time(as_of, prepared.final_coupon_date);
    event_times.push(terminal_time);

    let mc = Hw1fMcPricer {
        terminal_time,
        sampling_times: Vec::new(),
        model: FittedHullWhite::new(prepared.hw_params, discount_curve, as_of)?,
        event_times,
        config: config.sampling(),
        currency: spec.currency,
    };

    let payoff = make_payoff(prepared.events, true);
    mc.price(|| payoff.clone(), None).map(|r| r.estimate)
}

/// Shared pending/flush/bank-account state machine for in-advance coupon payoffs.
#[derive(Debug, Clone)]
pub(crate) struct PathwiseCouponLedger {
    events: Arc<[CouponEvent]>,
    pub(crate) discounted_pv: f64,
    next_event: usize,
    pathwise: bool,
    pending: f64,
    // Preserve tied coupon and redemption amounts at the payment knot.
    pending_coupon: Option<f64>,
    pending_principal: Option<f64>,
    paid: [Option<f64>; 2],
    paid_event: Option<usize>,
    pub(crate) redemption_step: Option<usize>,
    redeemed: bool,
}

impl PathwiseCouponLedger {
    /// Construct a new ledger over shared coupon events.
    pub(crate) fn new(events: Arc<[CouponEvent]>, pathwise: bool) -> Self {
        Self {
            events,
            discounted_pv: 0.0,
            next_event: 0,
            pathwise,
            pending: 0.0,
            pending_coupon: None,
            pending_principal: None,
            paid: [None; 2],
            paid_event: None,
            redemption_step: None,
            redeemed: false,
        }
    }

    fn next_event(&self) -> Option<CouponEvent> {
        self.events.get(self.next_event).copied()
    }

    /// Settle one fixing and its principal, if due, on the same payment date.
    /// A target reached on the final coupon triggers a single redemption.
    pub(crate) fn settle_coupon(
        &mut self,
        coupon: f64,
        notional: f64,
        discount_factor: f64,
        target_reached: bool,
    ) {
        self.next_event += 1;
        self.redeemed = target_reached || self.next_event == self.events.len();
        if self.pathwise {
            self.pending += coupon;
            self.pending_coupon = Some(coupon);
            if self.redeemed {
                self.pending += notional;
                self.pending_principal = Some(notional);
            }
        } else {
            self.discounted_pv += coupon * discount_factor;
            if self.redeemed {
                self.discounted_pv += notional * discount_factor;
            }
        }
    }

    pub(crate) fn capture(
        &self,
        state: &PathState,
        currency: Currency,
        path: &mut PayoffCapture<'_>,
        reached_target: Option<f64>,
    ) -> Result<()> {
        use finstack_quant_models::capture::{CapturedCashflow, PricingEvent};
        let paid_event = self.paid_event.map(|i| &self.events[i]);
        // A known first fixing is processed just before its first payment.
        // Only that payment's principal can identify a target reached at zero.
        // The new coupon fixed at this same knot may itself hit the target.
        if let Some(coupon) = self.paid[0]
            && paid_event.is_some_and(|event| !event.needs_path_sample)
        {
            Self::capture_fixing(
                path,
                0,
                0.0,
                coupon,
                reached_target.filter(|_| self.paid[1].is_some()),
            )?;
        }
        if let [Some(coupon), Some(principal)] = self.paid {
            path.set_settlement(Money::from_model_value(coupon + principal, currency)?);
        }
        for (amount, component) in self.paid.iter().zip(["coupon", "redemption"]) {
            if let Some(value) = *amount {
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
                            payment_date: paid_event.map(|event| event.payment_date),
                            discount_factor: path.discount_factor(),
                            amount: Money::from_model_value(value, currency)?,
                            component: String::new(),
                        },
                    )?;
                }
            }
        }
        if let Some(coupon) = self.pending_coupon {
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

    pub(crate) fn drain_seasoned(
        &mut self,
        mut settle: impl FnMut(&mut Self, CouponEvent, f64) -> Result<()>,
    ) -> Result<()> {
        while !self.redeemed
            && let Some(event) = self.next_event()
            && !event.needs_path_sample
        {
            settle(self, event, 0.0)?;
        }
        Ok(())
    }

    pub(crate) fn observes_short_rate(&self) -> bool {
        !self.redeemed
            && self.events[self.next_event..]
                .iter()
                .any(|event| event.needs_path_sample)
    }

    pub(crate) fn step_event(
        &mut self,
        state: &mut PathState,
        mut settle: impl FnMut(&mut Self, CouponEvent, f64) -> Result<()>,
    ) -> Result<()> {
        self.drain_seasoned(&mut settle)?;
        let log_bank = state
            .get(StateKey::LogBankAccount)
            .filter(|v| v.is_finite())
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "missing or invalid payment bank account".into(),
                )
            })?;
        self.paid_event = self.next_event.checked_sub(1);
        self.paid = [self.pending_coupon.take(), self.pending_principal.take()];
        if self.paid[1].is_some() {
            self.redemption_step = Some(state.step);
        }
        if self.pending != 0.0 {
            self.discounted_pv +=
                finstack_quant_models::rates::hw1f::discount_cash(self.pending, log_bank)?;
            self.pending = 0.0;
        }
        if !self.redeemed
            && let Some(event) = self.next_event()
        {
            let short_rate = state
                .get(StateKey::ShortRate)
                .filter(|r| r.is_finite())
                .ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "missing or invalid fixing short rate".into(),
                    )
                })?;
            settle(self, event, short_rate)?;
        }
        Ok(())
    }

    pub(crate) fn value(&self, currency: Currency) -> Result<Money> {
        if !self.redeemed || self.pending_coupon.is_some() || self.pending_principal.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "incomplete coupon or redemption settlement".into(),
            ));
        }
        Money::from_model_value(self.discounted_pv, currency)
    }

    pub(crate) fn reset(&mut self) {
        self.discounted_pv = 0.0;
        self.next_event = 0;
        self.pending = 0.0;
        self.pending_coupon = None;
        self.pending_principal = None;
        self.paid = [None; 2];
        self.paid_event = None;
        self.redemption_step = None;
        self.redeemed = false;
    }
}
