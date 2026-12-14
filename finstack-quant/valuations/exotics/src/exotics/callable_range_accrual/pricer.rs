//! Hull-White 1F Monte Carlo pricer for callable range accruals.

use crate::exotics::callable_range_accrual::CallableRangeAccrual;
use crate::exotics::hw1f_note::{Hw1fNote, Hw1fNotePricer, zero_estimate};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
#[cfg(test)]
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_models::monte_carlo::traits::{PathState, Payoff, StateKey};
use finstack_quant_models::rates::clock::model_time;
use finstack_quant_models::rates::hw1f::{
    ExerciseBoundaryPayoff, FittedHullWhite, Hw1fLsmcPricer, Hw1fMcPricer, Hw1fTermForward,
    PeriodForwardCoeffs, ShortRateBasis,
};
use finstack_quant_valuations_core::instruments::pricing_overrides::ModelConfig;
use finstack_quant_valuations_core::pricer::InstrumentType;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Debug, Clone, Copy)]
struct CallableRangeAccrualEvent {
    is_observation: bool,
    payment_date: Option<Date>,
    /// HW1F bond-reconstruction coefficients for the reference rate tested
    /// against the accrual range.
    ///
    /// A range accrual checks a *term* reference rate (its tenor tracks the
    /// observation frequency), not the instantaneous short rate. These
    /// coefficients turn the simulated `r(t)` at the observation date into
    /// that term rate via the HW1F affine bond formula. Call-only events
    /// (`is_observation == false`) carry an unused passthrough.
    forward_coeffs: PeriodForwardCoeffs,
}

impl Default for CallableRangeAccrualEvent {
    fn default() -> Self {
        Self {
            is_observation: false,
            payment_date: None,
            // Replaced with real reconstructions in `build_schedule`; harmless
            // passthroughs for events that do not need them.
            forward_coeffs: PeriodForwardCoeffs::from_flat_rate(0.0, 0.0),
        }
    }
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
    /// Pathwise bank-account numeraire observed at the final payment event;
    /// 0.0 until recorded.
    bank_at_final_payment: Option<f64>,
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
        let bank = self.bank_at_final_payment.ok_or_else(|| {
            finstack_quant_core::Error::Validation("missing final-payment bank account".into())
        })?;
        Ok((self.accrued_coupon(self.days_in_range) + self.final_redemption()) / bank)
    }
}

impl Payoff for CallableRangeAccrualPayoff {
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        if self.next_event >= self.events.len() {
            return Ok(());
        }

        let event = self.events[self.next_event];
        if event.payment_date.is_some() {
            self.bank_at_final_payment = Some(
                state
                    .get_key(StateKey::BankAccount)
                    .filter(|b| b.is_finite() && *b > 0.0)
                    .ok_or_else(|| {
                        finstack_quant_core::Error::Validation(
                            "invalid final-payment bank account".into(),
                        )
                    })?,
            );
        }

        if event.is_observation {
            // The accrual range is tested against the *term* reference rate
            // reconstructed from the simulated short rate via the HW1F affine
            // bond formula, not the instantaneous short rate r(t) directly.
            let short_rate = state.get_key(StateKey::ShortRate).ok_or_else(|| {
                finstack_quant_core::Error::Validation("missing observation short rate".into())
            })?;
            let reference_rate = event.forward_coeffs.simple_forward(short_rate);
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
            && event.is_observation
            && let Some(rate) = state.get_key(StateKey::ShortRate)
        {
            let reference = event.forward_coeffs.simple_forward(rate);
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
            path.set_settlement(coupon + redemption);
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
    fn value(
        &self,
        currency: finstack_quant_core::currency::Currency,
    ) -> finstack_quant_core::Result<Money> {
        Money::from_model_value(self.note_value()?, currency)
    }

    fn reset(&mut self) {
        self.days_in_range = 0;
        self.observations_seen = 0;
        self.next_event = 0;
        self.bank_at_final_payment = None;
    }
}

impl ExerciseBoundaryPayoff for CallableRangeAccrualPayoff {
    fn intrinsic_at(
        &self,
        exercise_idx: usize,
        _short_rate: f64,
        currency: finstack_quant_core::currency::Currency,
    ) -> finstack_quant_core::Result<Money> {
        let (_, price) = self.calls.get(exercise_idx).ok_or_else(|| {
            finstack_quant_core::Error::Validation("missing issuer call price".into())
        })?;
        Money::from_model_value(
            price * self.notional + self.accrued_coupon(self.days_in_range),
            currency,
        )
    }

    fn exercise_date(&self, exercise_idx: usize) -> Option<Date> {
        self.calls.get(exercise_idx).map(|&(date, _)| date)
    }

    // All continuation cash (redemption and coupon) is paid at final settlement.
    fn continuation_basis(&self, _exercise_idx: usize, _t_years: f64, short_rate: f64) -> Vec<f64> {
        let mut row = self.basis.row(short_rate - self.rate_center);
        // The current fixing is a function of the current rate. Add the count
        // once past observations contribute information beyond that fixing.
        let current_is_observation = self
            .next_event
            .checked_sub(1)
            .and_then(|index| self.events.get(index))
            .is_some_and(|e| e.is_observation);
        if self.coupon_rate != 0.0 && self.observations_seen > usize::from(current_is_observation) {
            row.push(self.days_in_range as f64);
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

        // A callable range accrual carries the same historical-observation
        // state as its underlying range accrual.  Do not silently treat
        // already-fixed observations as out-of-range when a seasoned trade is
        // valued without that state.
        inst.range_accrual.validate_historical_observations(
            "CallableRangeAccrual",
            &inst.id,
            as_of,
        )?;

        let discount_curve =
            market.get_discounting(inst.range_accrual.discount_curve_id.as_ref())?;
        let hw_params = pricer.effective_hw_params(inst, market)?;
        // HW1F bond-reconstruction built from the discount curve; turns the
        // simulated short rate at each observation into the term reference rate.
        let term_forward = Hw1fTermForward::new(hw_params, discount_curve.as_ref(), as_of)?;
        let schedule = build_schedule(inst, as_of, &term_forward)?;
        if schedule.event_times.is_empty() {
            return Ok(zero_estimate(inst.range_accrual.notional.currency()));
        }

        // The observed spot reference rate (e.g. today's SOFR fixing) scales
        // `RelativeToInitialSpot` accrual bounds — a *contractual* spot, distinct
        // from the HW1F simulation's initial short rate `r0` below.
        let initial_rate = initial_short_rate(inst, market)?;
        let lower_bound = inst.range_accrual.effective_lower_bound(initial_rate);
        let upper_bound = inst.range_accrual.effective_upper_bound(initial_rate);
        let model = FittedHullWhite::new(hw_params.try_into()?, discount_curve, as_of)?;
        let rate_center = model.get_initial_rate()?;
        let config = pricer.effective_config(inst);
        let payoff = CallableRangeAccrualPayoff {
            lower_bound,
            upper_bound,
            coupon_rate: inst.range_accrual.coupon_rate
                * inst.range_accrual.accrual_year_fraction()?,
            notional: inst.range_accrual.notional.amount(),
            events: Arc::clone(&schedule.events),
            calls: Arc::clone(&schedule.calls),
            final_call_fraction: schedule.final_call_fraction,
            past_in_range: inst.range_accrual.past_observations_in_range.unwrap_or(0),
            total_past_observations: inst.range_accrual.total_past_observations.unwrap_or(0),
            future_observations: schedule.future_observations,
            days_in_range: 0,
            observations_seen: 0,
            next_event: 0,
            bank_at_final_payment: None,
            basis: ShortRateBasis::new(config.basis_degree)?,
            rate_center,
        };
        if schedule.exercise_times.is_empty() {
            let mc = Hw1fMcPricer {
                model,
                terminal_time: schedule.terminal_time,
                sampling_times: Vec::new(),
                event_times: schedule.event_times,
                config,
                currency: inst.range_accrual.notional.currency(),
            };
            return mc.price(|| payoff.clone(), None).map(|r| r.estimate);
        }

        let lsmc = Hw1fLsmcPricer {
            model,
            terminal_time: schedule.terminal_time,
            sampling_times: Vec::new(),
            training_groups: self
                .model_config()
                .hw1f_training_groups
                .unwrap_or(config.num_paths),
            rank_tolerance: 1e-12,
            svd_iterations: 1000,
            event_times: schedule.event_times,
            exercise_times: schedule.exercise_times,
            config,
            currency: inst.range_accrual.notional.currency(),
        };
        lsmc.price(|| payoff.clone(), None).map(|r| r.estimate)
    }
}

fn build_schedule(
    inst: &CallableRangeAccrual,
    as_of: Date,
    term_forward: &Hw1fTermForward<'_>,
) -> Result<CallableRangeAccrualSchedule> {
    let range = &inst.range_accrual;
    let final_payment_date = range
        .payment_date
        .or_else(|| range.observation_dates.last().copied())
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "CallableRangeAccrual {} requires at least one observation date",
                inst.id.as_str()
            ))
        })?;

    let index_tenor = range
        .index_tenor
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "CallableRangeAccrual requires index_tenor".to_string(),
            )
        })?
        .to_years_approx();
    if !index_tenor.is_finite() || index_tenor <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CallableRangeAccrual '{}' index_tenor must be positive",
            inst.id
        )));
    }

    let mut event_dates: BTreeMap<Date, CallableRangeAccrualEvent> = BTreeMap::new();
    for &date in &range.observation_dates {
        if date > as_of {
            event_dates.entry(date).or_default().is_observation = true;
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
        return Err(finstack_quant_core::Error::Validation(format!(
            "CallableRangeAccrual '{}' call date {late} is after the final payment date              {final_payment_date}; the note has already redeemed",
            inst.id
        )));
    }
    for &date in &eligible_call_dates {
        if date > as_of {
            event_dates.entry(date).or_default();
        }
    }

    // The final payment date must be a simulation event so the payoff can
    // observe the pathwise bank-account numeraire B(T_pay) there.
    if final_payment_date > as_of {
        event_dates
            .entry(final_payment_date)
            .or_default()
            .payment_date = Some(final_payment_date);
    }

    let mut events = Vec::with_capacity(event_dates.len());
    let mut event_times = Vec::with_capacity(event_dates.len());
    for (date, mut event) in event_dates {
        let t = model_time(as_of, date);
        if t > 0.0 {
            if event.is_observation {
                // Term reference rate over [t, t + index_tenor].
                event.forward_coeffs = term_forward.period_coeffs(t, index_tenor)?;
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

fn initial_short_rate(inst: &CallableRangeAccrual, market: &MarketContext) -> Result<f64> {
    let scalar = market.get_price(inst.range_accrual.spot_id.as_ref())?;
    let rate = scalar
        .get_unitless()
        .or_else(|| scalar.get_price().map(|m| m.amount()))
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation("Unsupported MarketScalar variant".to_string())
        })?;
    if !rate.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CallableRangeAccrual {} initial rate is not finite",
            inst.id.as_str()
        )));
    }
    Ok(rate)
}

#[cfg(test)]
#[path = "tests/pricer.rs"]
mod tests;
