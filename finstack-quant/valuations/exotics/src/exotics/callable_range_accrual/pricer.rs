//! Hull-White 1F Monte Carlo pricer for callable range accruals.

use crate::exotics::callable_range_accrual::CallableRangeAccrual;
use crate::exotics::hw1f_note::{
    Hw1fNote, Hw1fNotePricer, apply_position_to_estimate, is_zero_volatility, zero_estimate,
};
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_models::monte_carlo::traits::{PathState, Payoff, StateKey};
use finstack_quant_models::rates::clock::model_time;
use finstack_quant_models::rates::hw1f::{
    ExerciseBoundaryPayoff, FittedHullWhite, Hw1fLsmcPricer, Hw1fMcPricer, Hw1fTermForward,
    PeriodForwardCoeffs, ShortRateBasis,
};
use finstack_quant_valuations_core::instruments::PaymentDisposition;
use finstack_quant_valuations_core::instruments::pricing_overrides::ModelConfig;
use finstack_quant_valuations_core::pricer::InstrumentType;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, Default)]
struct CallableRangeAccrualEvent {
    date: Option<Date>,
    is_observation: bool,
    payment_date: Option<Date>,
    /// Present only for observation events, never for call-only dates.
    forward_coeffs: Option<PeriodForwardCoeffs>,
    /// Exact deterministic curve forward for zero-volatility rollback.
    deterministic_forward: Option<f64>,
}

#[derive(Debug, Clone)]
struct CallableRangeAccrualSchedule {
    events: Arc<[CallableRangeAccrualEvent]>,
    terminal_time: f64,
    event_times: Vec<f64>,
    exercise_times: Vec<f64>,
    calls: Arc<[(Date, f64)]>,
    final_call_fraction: Option<f64>,
    future_observations: usize,
}

#[derive(Debug, Clone)]
struct CallableRangeAccrualPayoff {
    lower_bound: f64,
    upper_bound: f64,
    coupon_rate: f64,
    notional: f64,
    events: Arc<[CallableRangeAccrualEvent]>,
    calls: Arc<[(Date, f64)]>,
    final_call_fraction: Option<f64>,
    past_in_range: usize,
    total_past_observations: usize,
    future_observations: usize,
    days_in_range: usize,
    observations_seen: usize,
    next_event: usize,
    /// Integrated short rate at final settlement, absent until the payment event.
    log_bank_at_final_payment: Option<f64>,
    /// LSMC regression basis degree from `Hw1fMcConfig::basis_degree`
    /// (a separate polynomial in the centered rate at each decision).
    basis: ShortRateBasis,
    rate_center: f64,
}

impl CallableRangeAccrualPayoff {
    /// Range coupon earned on `simulated_in_range` path observations plus the
    /// historical ones: the full-life coupon times the share of all
    /// observations that fell in range.
    fn accrued_coupon(&self, simulated_in_range: usize) -> f64 {
        let total_observations = self.total_past_observations + self.future_observations;
        if total_observations == 0 {
            return 0.0;
        }
        let in_range = self.past_in_range + simulated_in_range;
        self.coupon_rate * self.notional * in_range as f64 / total_observations as f64
    }

    fn final_redemption(&self) -> f64 {
        self.notional * self.final_call_fraction.unwrap_or(1.0).min(1.0)
    }

    fn is_in_range(&self, rate: f64) -> bool {
        rate >= self.lower_bound && rate <= self.upper_bound
    }

    /// Pathwise value of the callable range-accrual **note** when it is *not*
    /// called: the range-accrual coupon (a single payment based on the full-life
    /// fraction of observations in range) plus redemption of principal, both at
    /// the final payment date.
    ///
    /// Principal is included so this continuation value is on the same basis
    /// as the call amount returned by [`Self::intrinsic_at`].
    fn note_value(&self) -> Result<f64> {
        let log_bank = self
            .log_bank_at_final_payment
            .ok_or_else(|| Error::Validation("missing final-payment bank account".into()))?;
        finstack_quant_models::rates::hw1f::discount_cash(
            self.accrued_coupon(self.days_in_range) + self.final_redemption(),
            log_bank,
        )
    }
}

impl Payoff for CallableRangeAccrualPayoff {
    fn observes_short_rate(&self) -> bool {
        self.events
            .get(self.next_event)
            .is_some_and(|event| event.is_observation || event.payment_date.is_none())
    }

    fn on_event(&mut self, state: &mut PathState) -> Result<()> {
        if self.next_event >= self.events.len() {
            return Ok(());
        }

        let event = self.events[self.next_event];
        if event.payment_date.is_some() {
            self.log_bank_at_final_payment = Some(
                state
                    .get(StateKey::LogBankAccount)
                    .filter(|b| b.is_finite())
                    .ok_or_else(|| {
                        Error::Validation("invalid final-payment bank account".into())
                    })?,
            );
        }

        if let Some(coeffs) = event.forward_coeffs {
            // The accrual range is tested against the *term* reference rate
            // reconstructed from the simulated short rate via the HW1F affine
            // bond formula, not the instantaneous short rate r(t) directly.
            let short_rate = state
                .get(StateKey::ShortRate)
                .ok_or_else(|| Error::Validation("missing observation short rate".into()))?;
            let reference_rate = coeffs.simple_forward(short_rate)?;
            if self.is_in_range(reference_rate) {
                self.days_in_range += 1;
            }
            self.observations_seen += 1;
        }
        self.next_event += 1;
        Ok(())
    }

    fn capture(
        &self,
        state: &PathState,
        currency: finstack_quant_core::currency::Currency,
        path: &mut finstack_quant_models::monte_carlo::traits::PayoffCapture<'_>,
    ) -> Result<()> {
        use finstack_quant_models::capture::{CapturedCashflow, PricingEvent};
        let Some(index) = self.next_event.checked_sub(1) else {
            return Ok(());
        };
        let event = self.events[index];
        if path.request().events
            && let Some(coeffs) = event.forward_coeffs
            && let Some(rate) = state.get(StateKey::ShortRate)
        {
            let reference = coeffs.simple_forward(rate)?;
            let kind = if self.is_in_range(reference) {
                "in_range"
            } else {
                "out_of_range"
            };
            path.event(
                kind,
                PricingEvent {
                    step: state.step,
                    time: state.time,
                    value: Some(reference),
                    ..Default::default()
                },
            )?;
        }
        if let Some(date) = event.payment_date {
            let coupon = self.accrued_coupon(self.days_in_range);
            let redemption = self.final_redemption();
            path.set_settlement(Money::from_model_value(coupon + redemption, currency)?);
            if let Some(fraction) = self.final_call_fraction {
                let called = fraction < 1.0;
                if called {
                    path.outcome("call_time", state.time)?;
                }
                path.event(
                    if called { "call" } else { "continue" },
                    PricingEvent {
                        step: state.step,
                        time: state.time,
                        value: Some(coupon + redemption),
                        continuation: Some(coupon + self.notional),
                        exercise: Some(coupon + self.notional * fraction),
                        ..Default::default()
                    },
                )?;
            }
            if path.request().cashflows {
                for (component, amount) in [("coupon", coupon), ("redemption", redemption)] {
                    path.cashflow(
                        component,
                        CapturedCashflow {
                            step: state.step,
                            time: state.time,
                            payment_time: Some(state.time),
                            payment_date: Some(date),
                            discount_factor: path.discount_factor(),
                            amount: Money::from_model_value(amount, currency)?,
                            component: String::new(),
                        },
                    )?;
                }
            }
        }
        Ok(())
    }

    fn value(&self, currency: finstack_quant_core::currency::Currency) -> Result<Money> {
        Money::from_model_value(self.note_value()?, currency)
    }

    fn reset(&mut self) {
        self.days_in_range = 0;
        self.observations_seen = 0;
        self.next_event = 0;
        self.log_bank_at_final_payment = None;
    }
}

impl ExerciseBoundaryPayoff for CallableRangeAccrualPayoff {
    fn intrinsic_at(
        &self,
        exercise_idx: usize,
        _short_rate: f64,
        currency: finstack_quant_core::currency::Currency,
    ) -> Result<Money> {
        let (_, price) = self
            .calls
            .get(exercise_idx)
            .ok_or_else(|| Error::Validation("missing issuer call price".into()))?;
        Money::from_model_value(
            price * self.notional + self.accrued_coupon(self.days_in_range),
            currency,
        )
    }

    fn exercise_date(&self, exercise_idx: usize) -> Option<Date> {
        self.calls.get(exercise_idx).map(|&(date, _)| date)
    }

    // All continuation cash (redemption and coupon) is paid at final settlement.
    fn scheduled_cash(
        &self,
        event_idx: usize,
        _log_bank: f64,
        currency: finstack_quant_core::currency::Currency,
    ) -> Result<Option<Money>> {
        if self.events[event_idx].payment_date.is_none() {
            return Ok(None);
        }
        let amount = self.accrued_coupon(self.days_in_range) + self.final_redemption();
        Money::from_model_value(amount, currency).map(Some)
    }

    fn continuation_basis(&self, _exercise_idx: usize, _t_years: f64, short_rate: f64) -> Vec<f64> {
        let x = short_rate - self.rate_center;
        let mut row = self.basis.row(x);
        // The current fixing is a function of the current rate. Add the
        // normalized earned fraction `h = k / n` and its interaction `x * h`
        // once past observations contribute information beyond that fixing
        // (accepted CALLABLE-RANGE-HW Clause 5).
        let current_is_observation = self
            .next_event
            .checked_sub(1)
            .and_then(|index| self.events.get(index))
            .is_some_and(|e| e.is_observation);
        let total_observations = self.total_past_observations + self.future_observations;
        if self.coupon_rate != 0.0
            && total_observations > 0
            && self.observations_seen > usize::from(current_is_observation)
        {
            let h = (self.past_in_range + self.days_in_range) as f64 / total_observations as f64;
            row.push(h);
            row.push(x * h);
        }
        row
    }
}

/// Callable range accrual pricer using shared HW1F MC/LSMC infrastructure.
pub type CallableRangeAccrualPricer = Hw1fNotePricer<CallableRangeAccrual>;

impl Hw1fNote for CallableRangeAccrual {
    const INSTRUMENT_TYPE: InstrumentType = InstrumentType::CallableRangeAccrual;
    const LABEL: &'static str = "CallableRangeAccrual";

    fn note_id(&self) -> &InstrumentId {
        &self.id
    }

    fn hw1f_model_key(&self) -> finstack_quant_core::market_data::context::CapFloorHullWhiteKey {
        let terms = &self.range_accrual;
        let forward = terms
            .forward_curve_id
            .as_ref()
            .unwrap_or(&terms.discount_curve_id);
        finstack_quant_core::market_data::context::CapFloorHullWhiteKey {
            discount_curve_id: terms.discount_curve_id.clone(),
            forward_curve_id: forward.clone(),
            index_id: terms
                .index_id
                .clone()
                .unwrap_or_else(|| forward.as_str().into()),
        }
    }

    fn model_config(&self) -> &ModelConfig {
        &self.instrument_pricing_overrides.model_config
    }

    fn error_curve_ids(&self) -> Vec<String> {
        vec![self.range_accrual.discount_curve_id.as_str().to_string()]
    }

    fn hw1f_estimate(
        &self,
        pricer: &CallableRangeAccrualPricer,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<MoneyEstimate> {
        let inst = self;
        inst.validate()?;
        let ccy = inst.range_accrual.notional.currency();
        let final_payment_date = inst.final_payment_date()?;

        // Branch 1: Issuer already exercised on an eligible call date.
        if let Some((call_date, due)) = inst.validate_elapsed_call_state(as_of)? {
            if !PaymentDisposition::payable(inst.payment_status, due, as_of)? {
                return Ok(zero_estimate(ccy));
            }
            let (coupon, redemption, _, _) = inst.fixed_call_coupon_and_redemption(call_date)?;
            let df = if due == as_of {
                1.0
            } else {
                market
                    .get_discounting(inst.range_accrual.discount_curve_id.as_ref())?
                    .df_between_dates(as_of, due)?
            };
            let pv = inst.position.sign() * (coupon.amount() + redemption.amount()) * df;
            return Ok(MoneyEstimate::deterministic(Money::from_model_value(
                pv, ccy,
            )?));
        }

        // Branch 2: On or after final payment date (not called).
        if as_of >= final_payment_date {
            if !PaymentDisposition::payable(inst.payment_status, final_payment_date, as_of)? {
                return Ok(zero_estimate(ccy));
            }
            inst.range_accrual.validate_historical_observations(
                "CallableRangeAccrual",
                &inst.id,
                as_of,
            )?;
            let (coupon, _, _) = inst.fixed_maturity_coupon()?;
            let pv =
                inst.position.sign() * (coupon.amount() + inst.range_accrual.notional.amount());
            return Ok(MoneyEstimate::deterministic(Money::from_model_value(
                pv, ccy,
            )?));
        }

        // A callable range accrual carries the same historical-observation
        // state as its underlying range accrual. Do not silently treat
        // already-fixed observations as out-of-range when a seasoned trade is
        // valued without that state.
        inst.range_accrual.validate_historical_observations(
            "CallableRangeAccrual",
            &inst.id,
            as_of,
        )?;

        let discount_curve =
            market.get_discounting(inst.range_accrual.discount_curve_id.as_ref())?;

        // Branch 3: All observations already fixed and no future early call dates remain.
        let has_future_obs = inst
            .range_accrual
            .observation_dates
            .iter()
            .any(|&d| d > as_of);
        let eligible_calls = inst.call_provision.eligible_call_dates();
        let has_future_early_call = eligible_calls
            .iter()
            .any(|&d| d > as_of && d < final_payment_date);
        if !has_future_obs && !has_future_early_call {
            let (coupon, _, _) = inst.fixed_maturity_coupon()?;
            let final_call_frac = if eligible_calls.contains(&final_payment_date) {
                (inst.call_provision.price_pct_of_par / 100.0).min(1.0)
            } else {
                1.0
            };
            let redemption = inst.range_accrual.notional.amount() * final_call_frac;
            let df = discount_curve.df_between_dates(as_of, final_payment_date)?;
            let pv = inst.position.sign() * (coupon.amount() + redemption) * df;
            return Ok(MoneyEstimate::deterministic(Money::from_model_value(
                pv, ccy,
            )?));
        }

        let hw_params = pricer.effective_hw_params(inst, market, as_of)?;
        // HW1F bond-reconstruction built from the discount curve; turns the
        // simulated short rate at each observation into the term reference rate.
        let term_forward = Hw1fTermForward::new(hw_params.clone(), discount_curve.as_ref(), as_of)?;
        let schedule = build_schedule(inst, as_of, &term_forward)?;
        if schedule.event_times.is_empty() {
            return Ok(zero_estimate(ccy));
        }

        let (lower_bound, upper_bound) = inst.range_accrual.effective_bounds()?;
        let effective_coupon =
            inst.range_accrual.coupon_rate * inst.range_accrual.accrual_year_fraction()?;
        let notional = inst.range_accrual.notional.amount();
        let past_in_range = inst.range_accrual.past_observations_in_range.unwrap_or(0);
        let total_past_observations = inst.range_accrual.total_past_observations.unwrap_or(0);

        // Branch 4: Exact deterministic rollback at zero volatility (zero simulated work).
        if is_zero_volatility(&hw_params) {
            let holder_pv = price_deterministic_rollback(DeterministicRollbackInputs {
                schedule: &schedule,
                discount_curve: discount_curve.as_ref(),
                as_of,
                final_payment_date,
                bounds: (lower_bound, upper_bound),
                effective_coupon,
                notional,
                past_in_range,
                total_past_observations,
            })?;
            return Ok(MoneyEstimate::deterministic(Money::from_model_value(
                inst.position.sign() * holder_pv,
                ccy,
            )?));
        }

        let model = FittedHullWhite::new(hw_params, discount_curve, as_of)?;
        let rate_center = model.get_initial_rate()?;
        let config = pricer.effective_config(inst);
        let payoff = CallableRangeAccrualPayoff {
            lower_bound,
            upper_bound,
            coupon_rate: effective_coupon,
            notional,
            events: Arc::clone(&schedule.events),
            calls: Arc::clone(&schedule.calls),
            final_call_fraction: schedule.final_call_fraction,
            past_in_range,
            total_past_observations,
            future_observations: schedule.future_observations,
            days_in_range: 0,
            observations_seen: 0,
            next_event: 0,
            log_bank_at_final_payment: None,
            basis: ShortRateBasis::new(config.basis_degree)?,
            rate_center,
        };
        if schedule.exercise_times.is_empty() {
            let mc = Hw1fMcPricer {
                model,
                terminal_time: schedule.terminal_time,
                sampling_times: Vec::new(),
                event_times: schedule.event_times,
                config: config.sampling(),
                currency: ccy,
            };
            let estimate = mc.price(|| payoff.clone(), None)?.estimate;
            return apply_position_to_estimate(estimate, inst.position);
        }

        let training_groups = self
            .model_config()
            .hw1f_training_groups
            .or_else(|| pricer.training_groups())
            .ok_or_else(|| {
                Error::Validation(format!(
                    "CallableRangeAccrual '{}' with live issuer call dates requires explicit \
                     hw1f_training_groups (via instrument_pricing_overrides.model_config.hw1f_training_groups \
                     or pricer.with_training_groups)",
                    inst.id
                ))
            })?;

        let lsmc = Hw1fLsmcPricer {
            model,
            terminal_time: schedule.terminal_time,
            sampling_times: Vec::new(),
            training_groups,
            rank_tolerance: 1e-12,
            svd_iterations: 1000,
            event_times: schedule.event_times,
            exercise_times: schedule.exercise_times,
            config: config.sampling(),
            currency: ccy,
        };
        let estimate = lsmc.price(|| payoff.clone(), None)?.estimate;
        apply_position_to_estimate(estimate, inst.position)
    }
}

struct DeterministicRollbackInputs<'a> {
    schedule: &'a CallableRangeAccrualSchedule,
    discount_curve: &'a dyn Discounting,
    as_of: Date,
    final_payment_date: Date,
    bounds: (f64, f64),
    effective_coupon: f64,
    notional: f64,
    past_in_range: usize,
    total_past_observations: usize,
}

/// Exact zero-volatility issuer backward induction on the deterministic curve.
///
/// Counts in-range observations along the deterministic forward curve, then
/// rolls backward from final settlement across eligible calls: calls only when
/// immediate holder cash is strictly below continuation (continues at equality).
fn price_deterministic_rollback(inputs: DeterministicRollbackInputs<'_>) -> Result<f64> {
    let (lower, upper) = inputs.bounds;
    let total_observations = inputs.total_past_observations + inputs.schedule.future_observations;
    let coupon_for = |sim_hits: usize| -> f64 {
        if total_observations == 0 {
            0.0
        } else {
            inputs.effective_coupon * inputs.notional * (inputs.past_in_range + sim_hits) as f64
                / total_observations as f64
        }
    };

    let mut hits_by_date: BTreeMap<Date, usize> = BTreeMap::new();
    let mut cumulative_hits = 0usize;
    for event in inputs.schedule.events.iter() {
        if let Some(fwd) = event.deterministic_forward
            && fwd >= lower
            && fwd <= upper
        {
            cumulative_hits += 1;
        }
        if let Some(date) = event.date {
            hits_by_date.insert(date, cumulative_hits);
        }
    }

    let mut next_date = inputs.final_payment_date;
    let mut next_value = coupon_for(cumulative_hits)
        + inputs.notional * inputs.schedule.final_call_fraction.unwrap_or(1.0).min(1.0);

    for &(call_date, call_fraction) in inputs.schedule.calls.iter().rev() {
        let df_ratio = inputs
            .discount_curve
            .df_between_dates(inputs.as_of, next_date)?
            / inputs
                .discount_curve
                .df_between_dates(inputs.as_of, call_date)?;
        let continuation = next_value * df_ratio;
        let hits_at_call = hits_by_date
            .range(..=call_date)
            .next_back()
            .map_or(0, |(_, &h)| h);
        let immediate = call_fraction * inputs.notional + coupon_for(hits_at_call);
        if immediate < continuation {
            next_value = immediate;
            next_date = call_date;
        }
    }

    let df = inputs
        .discount_curve
        .df_between_dates(inputs.as_of, next_date)?;
    Ok(next_value * df)
}

fn build_schedule(
    inst: &CallableRangeAccrual,
    as_of: Date,
    term_forward: &Hw1fTermForward<'_>,
) -> Result<CallableRangeAccrualSchedule> {
    let range = &inst.range_accrual;
    let final_payment_date = inst.final_payment_date()?;

    let index_tenor = range.index_tenor.ok_or_else(|| {
        Error::Validation("CallableRangeAccrual requires index_tenor".to_string())
    })?;
    let approx_tenor = index_tenor.to_years_approx();
    if !approx_tenor.is_finite() || approx_tenor <= 0.0 {
        return Err(Error::Validation(format!(
            "CallableRangeAccrual '{}' index_tenor must be positive",
            inst.id
        )));
    }

    let mut event_dates: BTreeMap<Date, CallableRangeAccrualEvent> = BTreeMap::new();
    for &date in &range.observation_dates {
        if date > as_of {
            let entry = event_dates.entry(date).or_default();
            entry.date = Some(date);
            entry.is_observation = true;
        }
    }

    let mut eligible_call_dates = inst.call_provision.eligible_call_dates();
    // On the payment date the full coupon is paid under both branches.
    // Choose the cheaper known redemption exactly, without a fitted decision.
    let final_call_fraction = eligible_call_dates
        .contains(&final_payment_date)
        .then_some(inst.call_provision.price_pct_of_par / 100.0);
    eligible_call_dates.retain(|d| *d != final_payment_date);
    if let Some(late) = eligible_call_dates
        .iter()
        .find(|date| **date > final_payment_date)
    {
        return Err(Error::Validation(format!(
            "CallableRangeAccrual '{}' call date {late} is after the final payment date {final_payment_date}; the note has already redeemed",
            inst.id
        )));
    }
    for &date in &eligible_call_dates {
        if date > as_of {
            event_dates.entry(date).or_default().date = Some(date);
        }
    }

    // The final payment date must be a simulation event so the payoff can
    // observe the pathwise bank-account numeraire B(T_pay) there.
    if final_payment_date > as_of {
        let entry = event_dates.entry(final_payment_date).or_default();
        entry.date = Some(final_payment_date);
        entry.payment_date = Some(final_payment_date);
    }

    let mut events = Vec::with_capacity(event_dates.len());
    let mut event_times = Vec::with_capacity(event_dates.len());
    for (date, mut event) in event_dates {
        let t = model_time(as_of, date);
        if t > 0.0 {
            if event.is_observation {
                // Term reference rate over [date, date + index_tenor]:
                // bond reconstruction uses ACT/365F model_tau, while the
                // simple-forward denominator uses range.day_count accrual_tau.
                let index_end =
                    index_tenor.add_to_date(date, None, BusinessDayConvention::Unadjusted)?;
                let model_tau = model_time(as_of, index_end) - t;
                let accrual_tau =
                    range
                        .day_count
                        .year_fraction(date, index_end, DayCountContext::default())?;
                if model_tau <= 0.0 || accrual_tau <= 0.0 {
                    return Err(Error::Validation(format!(
                        "CallableRangeAccrual '{}' index_tenor must produce a positive forward period at {date}",
                        inst.id
                    )));
                }
                event.forward_coeffs = Some(term_forward.period_coeffs(
                    t,
                    model_time(as_of, index_end),
                    accrual_tau,
                )?);
                event.deterministic_forward =
                    Some(term_forward.curve_forward(t, model_tau, accrual_tau)?);
            }
            events.push(event);
            event_times.push(t);
        }
    }

    let mut exercise_times = Vec::new();
    let mut calls = Vec::new();
    for date in eligible_call_dates.into_iter().filter(|d| *d > as_of) {
        let t = model_time(as_of, date);
        if t <= 0.0 {
            continue;
        }
        exercise_times.push(t);
        // Percent of par on the wire, fraction of notional in the payoff.
        calls.push((date, inst.call_provision.price_pct_of_par / 100.0));
    }

    let future_observations = events.iter().filter(|event| event.is_observation).count();
    Ok(CallableRangeAccrualSchedule {
        terminal_time: model_time(as_of, final_payment_date),
        events: Arc::from(events),
        event_times,
        exercise_times,
        calls: Arc::from(calls),
        final_call_fraction,
        future_observations,
    })
}

#[cfg(test)]
#[path = "tests/pricer.rs"]
mod tests;
