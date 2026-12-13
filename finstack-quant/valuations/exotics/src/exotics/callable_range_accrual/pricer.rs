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
mod tests {
    use super::*;
    use crate::exotics::BermudanCallProvision;
    use crate::exotics::range_accrual::{BoundsType, RangeAccrualTerms};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_models::rates::hull_white::HullWhiteCalibrationParams;
    use finstack_quant_models::rates::hw1f::Hw1fMcConfig;
    use finstack_quant_valuations_core::pricer::Pricer;
    use time::Month;

    fn date(year: i32, month: Month, day: u8) -> Date {
        Date::from_calendar_date(year, month, day).expect("valid date")
    }

    fn test_callable(
        call_dates: Vec<Date>,
        lockout_end: Option<Date>,
        coupon_rate: f64,
    ) -> CallableRangeAccrual {
        let observation_dates = vec![
            date(2025, Month::July, 1),
            date(2026, Month::January, 1),
            date(2026, Month::July, 1),
        ];
        CallableRangeAccrual {
            id: InstrumentId::new("CALLABLE-RA-TEST"),
            range_accrual: RangeAccrualTerms::builder()
                .underlying_ticker("SOFR".to_string())
                .observation_dates(observation_dates)
                .lower_bound(0.02)
                .upper_bound(0.04)
                .bounds_type(BoundsType::Absolute)
                .coupon_rate(coupon_rate)
                .notional(Money::from((1_000_000_i64, Currency::USD)))
                .day_count(DayCount::Act365F)
                .discount_curve_id(CurveId::new("USD-OIS"))
                .start_date(date(2025, Month::January, 1))
                .index_id_opt(Some("SOFR".into()))
                .forward_curve_id_opt(Some(CurveId::new("USD-OIS")))
                .index_tenor_opt(Some(
                    finstack_quant_core::dates::Tenor::new(
                        6,
                        finstack_quant_core::dates::TenorUnit::Months,
                    )
                    .expect("valid tenor fixture"),
                ))
                .spot_id("SOFR-RATE".into())
                .vol_surface_id(CurveId::new("SOFR-VOL"))
                .div_yield_id_opt(None)
                .payment_date_opt(None)
                .past_observations_in_range_opt(None)
                .total_past_observations_opt(None)
                .build()
                .expect("range accrual"),
            call_provision: BermudanCallProvision::new(call_dates, 100.0, lockout_end),
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
        }
    }

    fn market(as_of: Date, discount_rate: f64, short_rate: f64) -> MarketContext {
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (0.5, (-discount_rate * 0.5).exp()),
                (1.5, (-discount_rate * 1.5).exp()),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert_price(
                "SOFR-RATE",
                MarketScalar::unitless(short_rate).expect("valid scalar"),
            )
    }

    fn deterministic_pricer(paths: usize) -> CallableRangeAccrualPricer {
        CallableRangeAccrualPricer::with_hw_params(
            HullWhiteCalibrationParams::new(0.05, 1e-12).expect("hw params"),
        )
        .with_config(Hw1fMcConfig {
            num_paths: paths,
            antithetic: false,
            min_steps_between_events: 1,
            ..Default::default()
        })
    }

    /// `mc_basis_degree` must be a live config surface: degree 3+ switches the
    /// LSMC continuation regression from the quadratic row to the
    /// cubic row, which changes the fitted exercise rule and
    /// therefore the price. Guards against the recurring silently-inert-config
    /// defect class (config parsed and clamped but never read by the pricer).
    #[test]
    fn basis_degree_config_changes_lsmc_price() {
        let as_of = date(2025, Month::January, 1);
        let curves = market(as_of, 0.02, 0.03);
        // One mid-life call date, no lockout, rich coupon so the issuer call
        // is genuinely in play and the regression drives exercise decisions.
        let inst = test_callable(vec![date(2025, Month::July, 1)], None, 0.06);

        let pricer_for_degree = |degree: usize| {
            CallableRangeAccrualPricer::with_hw_params(
                HullWhiteCalibrationParams::new(0.05, 0.01).expect("hw params"),
            )
            .with_config(Hw1fMcConfig {
                num_paths: 256,
                antithetic: false,
                min_steps_between_events: 1,
                basis_degree: degree,
                ..Default::default()
            })
        };

        let pv_deg2 = pricer_for_degree(2)
            .price_estimate(&inst, &curves, as_of)
            .expect("degree 2")
            .mean
            .amount();
        let pv_deg3 = pricer_for_degree(3)
            .price_estimate(&inst, &curves, as_of)
            .expect("degree 3")
            .mean
            .amount();

        assert!(
            (pv_deg2 - pv_deg3).abs() > 1e-9,
            "mc_basis_degree must change the LSMC regression basis and price; \
             got identical PV {pv_deg2} for degrees 2 and 3 (inert config)"
        );
        let rel = (pv_deg2 - pv_deg3).abs() / pv_deg2.abs().max(1.0);
        assert!(
            rel < 0.05,
            "basis change is a regression refinement, not a repricing: deg2={pv_deg2}, deg3={pv_deg3}"
        );
    }

    /// The default estimator count and antithetic convention must reach the
    /// pricer unchanged. Same-seed replay verifies the current numerical engine
    /// without pinning a retired RNG or discretization's historical output.
    #[test]
    fn rate_exotic_defaults_match_explicit_estimator_configuration() {
        let as_of = date(2025, Month::January, 1);
        let curves = market(as_of, 0.02, 0.03);
        let inst = test_callable(vec![date(2025, Month::July, 1)], None, 0.06);
        let hw_params = HullWhiteCalibrationParams::new(0.05, 0.015).expect("hw params");
        let default = CallableRangeAccrualPricer::with_hw_params(hw_params)
            .price_estimate(&inst, &curves, as_of)
            .expect("default price");
        let explicit_config = Hw1fMcConfig {
            num_paths: 10_000,
            seed: 42,
            antithetic: true,
            min_steps_between_events: 4,
            basis_degree: 2,
            oos_lsmc: false,
        };
        let explicit = CallableRangeAccrualPricer::with_hw_params(hw_params)
            .with_config(explicit_config)
            .price_estimate(&inst, &curves, as_of)
            .expect("explicit default price");
        assert_eq!(
            default.mean.amount().to_bits(),
            explicit.mean.amount().to_bits()
        );
        assert_eq!(
            default.stderr.expect("standard error").to_bits(),
            explicit.stderr.expect("standard error").to_bits()
        );
        assert_eq!(default.ci_95, explicit.ci_95);
        assert_eq!(default.num_paths, 10_000);
        assert_eq!(explicit.num_paths, 10_000);
        assert_eq!(default.num_simulated_paths, 20_000);
        assert_eq!(explicit.num_simulated_paths, 20_000);

        // Unlike the replay above, this changes both estimator count and path
        // pairing, proving the explicit configuration is consumed.
        let reduced = CallableRangeAccrualPricer::with_hw_params(hw_params)
            .with_config(Hw1fMcConfig {
                num_paths: 127,
                antithetic: false,
                ..explicit_config
            })
            .price_estimate(&inst, &curves, as_of)
            .expect("reduced unpaired sample");
        assert_eq!(reduced.num_paths, 127);
        assert_eq!(reduced.num_simulated_paths, 127);
        assert_ne!(
            default.mean.amount().to_bits(),
            reduced.mean.amount().to_bits()
        );
    }

    /// A larger issuer redemption amount increases the holder's value under
    /// the same stochastic paths and fitted exercise-policy convention.
    #[test]
    fn higher_call_price_increases_stochastic_note_value() {
        let as_of = date(2025, Month::January, 1);
        let curves = market(as_of, 0.02, 0.03);
        let mut inst = test_callable(vec![date(2025, Month::July, 1)], None, 0.06);
        inst.call_provision.price_pct_of_par = 102.0;
        let pricer = || {
            CallableRangeAccrualPricer::with_hw_params(
                HullWhiteCalibrationParams::new(0.05, 0.015).expect("hw params"),
            )
        };
        let pv = pricer()
            .price_estimate(&inst, &curves, as_of)
            .expect("price")
            .mean
            .amount();
        let at_par = pricer()
            .price_estimate(
                &test_callable(vec![date(2025, Month::July, 1)], None, 0.06),
                &curves,
                as_of,
            )
            .expect("par price")
            .mean
            .amount();
        assert!(
            pv - at_par > 1e-6,
            "a higher issuer call price must increase value: {pv} vs {at_par}"
        );
    }

    #[test]
    fn implied_volatility_is_not_used_as_hw1f_sigma() {
        let as_of = date(2025, Month::January, 1);
        let curves = market(as_of, 0.02, 0.03);
        let no_iv = test_callable(
            vec![date(2025, Month::July, 1)],
            Some(date(2030, Month::January, 1)),
            0.06,
        );
        let mut with_iv = no_iv.clone();
        with_iv
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.20);

        let pv_no_iv = deterministic_pricer(8)
            .price_estimate(&no_iv, &curves, as_of)
            .expect("no iv")
            .mean
            .amount();
        let pv_with_iv = deterministic_pricer(8)
            .price_estimate(&with_iv, &curves, as_of)
            .expect("with iv")
            .mean
            .amount();

        assert!(
            (pv_with_iv - pv_no_iv).abs() < 1e-9,
            "implied_volatility must not alter callable range accrual HW1F sigma: no_iv={pv_no_iv}, with_iv={pv_with_iv}"
        );
    }

    #[test]
    fn no_eligible_call_dates_prices_like_noncallable_note() {
        let as_of = date(2025, Month::January, 1);
        let curves = market(as_of, 0.02, 0.03);
        // Lockout of 10 periods makes the single call date ineligible, so the note
        // is never called and prices as a bullet: coupon + principal redemption.
        let inst = test_callable(
            vec![date(2025, Month::July, 1)],
            Some(date(2030, Month::January, 1)),
            0.06,
        );
        let maturity = *inst
            .range_accrual
            .observation_dates
            .last()
            .expect("maturity");
        let df = curves
            .get_discount("USD-OIS")
            .expect("discount")
            .df_between_dates(as_of, maturity)
            .expect("df");
        // All observations are in range (deterministic short rate ≈ 3%). The
        // coupon is quoted annually and scales by the contractual accrual year
        // fraction; principal redeems at par.
        let expected = inst.range_accrual.notional.amount()
            * (inst.range_accrual.coupon_rate
                * inst
                    .range_accrual
                    .accrual_year_fraction()
                    .expect("accrual factor")
                + 1.0)
            * df;

        let estimate = deterministic_pricer(8)
            .price_estimate(&inst, &curves, as_of)
            .expect("price");

        assert!((estimate.mean.amount() - expected).abs() < 1.0);
    }

    #[test]
    fn issuer_call_reduces_value_below_bullet_at_realistic_coupon() {
        let as_of = date(2025, Month::January, 1);
        let curves = market(as_of, 0.02, 0.03);
        let call_date = date(2025, Month::July, 1);
        // Callable: one eligible call date (no lockout) at a realistic 6% coupon.
        let callable = test_callable(vec![call_date], None, 0.06);
        // Bullet: the same note but the call is locked out, so it never fires.
        let bullet = test_callable(vec![call_date], Some(date(2030, Month::January, 1)), 0.06);

        let callable_pv = deterministic_pricer(8)
            .price_estimate(&callable, &curves, as_of)
            .expect("callable")
            .mean
            .amount();
        let bullet_pv = deterministic_pricer(8)
            .price_estimate(&bullet, &curves, as_of)
            .expect("bullet")
            .mean
            .amount();

        // The issuer call strips value from the holder: a realistic-coupon
        // callable note must price strictly below the otherwise-identical bullet.
        // (Before the principal-inclusion fix the call never fired and the two
        // were identical.)
        assert!(
            callable_pv < bullet_pv - 1.0,
            "issuer call must reduce note value: callable={callable_pv}, bullet={bullet_pv}"
        );
    }

    #[test]
    fn range_capture_discounts_the_issuer_call_or_delayed_final_cash_at_payment() {
        use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
        let as_of = date(2025, Month::January, 1);
        let early_date = date(2025, Month::July, 1);
        let payment_date = date(2026, Month::September, 1);
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (0.5, 0.988), (1.5, 0.958), (3.0, 0.91)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        let market = MarketContext::new()
            .insert(discount)
            .unwrap()
            .insert_price("SOFR-RATE", MarketScalar::unitless(0.03).unwrap());
        let pricer = CallableRangeAccrualPricer::with_hw_params(
            HullWhiteCalibrationParams::new(0.05, 0.005).unwrap(),
        )
        .with_config(Hw1fMcConfig {
            num_paths: 32,
            ..Default::default()
        });

        for (date, percent) in [
            (early_date, 50.0),
            (payment_date, 95.0),
            (payment_date, 102.0),
        ] {
            let mut inst = test_callable(vec![date], None, 0.06);
            inst.call_provision.price_pct_of_par = percent;
            inst.range_accrual.payment_date = Some(payment_date);
            let price = || pricer.price_estimate(&inst, &market, as_of);
            let plain = price().unwrap();
            for details in [false, true] {
                let request = CaptureRequest {
                    paths: Some(PathRequest {
                        events: details,
                        states: details,
                        ..PathRequest::all()
                    }),
                    tree: None,
                };
                let (estimate, result) = with_capture(Some(&request), price).unwrap();
                assert_eq!(estimate, plain);
                for path in result.unwrap().paths.unwrap().paths {
                    let early = date == early_date;
                    assert_eq!(path.cashflows.len(), if early { 1 } else { 2 });
                    assert_eq!(path.termination_step, early.then_some(1));
                    if details {
                        let decision = path.events.last().unwrap();
                        assert_eq!(
                            decision.kind,
                            if percent < 100.0 { "call" } else { "continue" }
                        );
                        assert_eq!(path.times.last(), Some(&model_time(as_of, date)));
                    } else {
                        assert!(path.states.is_empty() && path.events.is_empty());
                    }
                    let mut pv = 0.0;
                    for flow in &path.cashflows {
                        assert_eq!(flow.payment_date, Some(date));
                        assert_eq!(flow.payment_time, Some(model_time(as_of, date)));
                        let df = flow.discount_factor.unwrap();
                        if details {
                            assert_eq!(df, path.states[2 * flow.step + 1].recip());
                        }
                        pv += flow.amount.amount() * df;
                    }
                    assert!((pv - path.pv).abs() < 1e-8);
                }
            }
        }
    }

    #[test]
    fn forced_call_redeems_percent_of_par_on_the_call_date() {
        let as_of = date(2025, Month::January, 1);
        let discount_rate = 0.02;
        let curves = market(as_of, discount_rate, 0.03);
        let call_date = date(2025, Month::July, 1);
        // A 200% coupon makes continuation more expensive to the issuer than
        // either redemption amount. The validated HW APIs require positive
        // sigma, so the end-to-end MC check below is only near deterministic;
        // it still includes numerical theta/bank-account integration.
        let mut inst = test_callable(vec![call_date], None, 2.0);
        let discount = curves.get_discount("USD-OIS").expect("discount");
        let call_df = discount.df_between_dates(as_of, call_date).expect("df");
        let term_forward = Hw1fTermForward::new(
            HullWhiteCalibrationParams::new(0.05, 1e-12).expect("hw params"),
            discount.as_ref(),
            as_of,
        )
        .expect("term forward");
        let notional = inst.range_accrual.notional.amount();
        // The call pays the coupon accrued to the call date: one of the three
        // observations has been made, and it is in range.
        let accrued = notional
            * inst.range_accrual.coupon_rate
            * inst
                .range_accrual
                .accrual_year_fraction()
                .expect("accrual factor")
            / 3.0;
        let mut deterministic_prices = [0.0; 2];
        for (slot, percent_of_par) in deterministic_prices.iter_mut().zip([100.0, 102.0]) {
            inst.call_provision.price_pct_of_par = percent_of_par;
            let mc_price = deterministic_pricer(4)
                .price_estimate(&inst, &curves, as_of)
                .expect("forced call price")
                .mean
                .amount();
            let expected = notional * percent_of_par / 100.0 * call_df;
            // Keep the original end-to-end PV budget. This rejects redemption
            // at maturity without treating positive-sigma MC as exact. The
            // called note also pays the coupon accrued to the call date.
            let expected_called = expected + accrued * call_df;
            assert!(
                (mc_price - expected_called).abs() < 1.0,
                "called note {mc_price} should be worth the call price plus accrued \
                 at the call date {expected_called}"
            );

            // Isolate redemption units and scheduled payment timing from MC
            // (a fresh payoff has seen no observation, so no coupon is accrued):
            // evaluate the production schedule/payoff on an exact flat-rate
            // bank account, with no random draws or fitted theta involved.
            let schedule = build_schedule(&inst, as_of, &term_forward).expect("callable schedule");
            assert_eq!(schedule.exercise_times.len(), 1);
            let call_time = schedule.exercise_times[0];
            let payoff = CallableRangeAccrualPayoff {
                lower_bound: 0.02,
                upper_bound: 0.04,
                coupon_rate: inst.range_accrual.coupon_rate
                    * inst.range_accrual.accrual_year_fraction().expect("accrual"),
                notional,
                events: schedule.events,
                calls: schedule.calls,
                final_call_fraction: schedule.final_call_fraction,
                past_in_range: 0,
                total_past_observations: 0,
                future_observations: schedule.future_observations,
                days_in_range: 0,
                observations_seen: 0,
                next_event: 0,
                bank_at_final_payment: None,
                basis: ShortRateBasis::new(2).expect("basis"),
                rate_center: discount_rate,
            };
            let redemption = payoff
                .intrinsic_at(0, discount_rate, Currency::USD)
                .expect("redemption")
                .amount();
            let bank_at_call = (discount_rate * call_time).exp();
            *slot = redemption / bank_at_call;
            assert!((*slot - expected).abs() < 1e-6);
        }
        // A 102% redemption pays exactly 2% extra notional on the eligible
        // call date. This check is deterministic and independent of the RNG.
        let expected_premium = 0.02 * notional * call_df;
        assert!(
            (deterministic_prices[1] - deterministic_prices[0] - expected_premium).abs() < 1e-6,
            "redemption premium {}, expected {expected_premium}",
            deterministic_prices[1] - deterministic_prices[0]
        );
    }

    /// A call on the final payment date changes nothing: the holder receives
    /// par and the whole range coupon either way. A call that forfeited the
    /// coupon would price this note as a zero-coupon bond.
    #[test]
    fn call_on_the_final_payment_date_matches_the_noncallable_note() {
        let as_of = date(2025, Month::January, 1);
        let curves = market(as_of, 0.02, 0.03);
        let final_date = date(2026, Month::July, 1);
        let callable = test_callable(vec![final_date], None, 0.06);
        let bullet = test_callable(vec![final_date], Some(date(2030, Month::January, 1)), 0.06);

        let price = |inst: &CallableRangeAccrual| {
            deterministic_pricer(8)
                .price_estimate(inst, &curves, as_of)
                .expect("price")
                .mean
                .amount()
        };
        let (callable_pv, bullet_pv) = (price(&callable), price(&bullet));
        assert!(
            (callable_pv - bullet_pv).abs() < 1e-6,
            "callable at the final date {callable_pv} should equal the bullet {bullet_pv}"
        );
        let zero_coupon = callable.range_accrual.notional.amount()
            * curves
                .get_discount("USD-OIS")
                .expect("discount")
                .df_between_dates(as_of, final_date)
                .expect("df");
        assert!(
            callable_pv > zero_coupon + 50_000.0,
            "the coupon must not be forfeited: {callable_pv} vs zero-coupon {zero_coupon}"
        );
    }

    #[test]
    fn call_date_after_the_final_payment_is_rejected() {
        let as_of = date(2025, Month::January, 1);
        let curves = market(as_of, 0.02, 0.03);
        let inst = test_callable(vec![date(2027, Month::January, 1)], None, 0.06);

        let error = deterministic_pricer(4)
            .price_estimate(&inst, &curves, as_of)
            .expect_err("a call after redemption is not a valid contract");
        assert!(
            error.to_string().contains("after the final payment date"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn price_dyn_returns_mc_measures() {
        let as_of = date(2025, Month::January, 1);
        let curves = market(as_of, 0.02, 0.03);
        let inst = test_callable(
            vec![date(2025, Month::July, 1)],
            Some(date(2030, Month::January, 1)),
            0.06,
        );
        let result = deterministic_pricer(8)
            .price_dyn(&inst, &curves, as_of)
            .expect("price");

        assert!(result.value.amount() > 0.0);
        assert!(result.measures.contains_key(
            &finstack_quant_valuations_core::metrics::MetricId::custom("mc_num_paths")
        ));
    }

    #[test]
    fn missing_discount_curve_surfaces_as_not_found() {
        let as_of = date(2025, Month::January, 1);
        let market = market(as_of, 0.02, 0.03);
        let mut callable = test_callable(vec![date(2026, Month::January, 1)], None, 0.05);
        let pricer = deterministic_pricer(16);

        // The single-curve guard is an input error, not a model failure.
        callable.range_accrual.discount_curve_id = CurveId::new("MISSING-DISC");
        let err = finstack_quant_core::Error::from(
            pricer
                .price_dyn(&callable, &market, as_of)
                .expect_err("curve mismatch"),
        );
        assert!(
            matches!(err, finstack_quant_core::Error::Validation(_)),
            "single-curve guard must stay Validation, got {err:?}"
        );

        callable.range_accrual.forward_curve_id = Some(CurveId::new("MISSING-DISC"));
        let errors = [
            pricer
                .price_dyn(&callable, &market, as_of)
                .expect_err("missing curve"),
            pricer
                .price_raw_dyn(&callable, &market, as_of)
                .expect_err("missing curve"),
        ];
        for err in errors {
            let err = finstack_quant_core::Error::from(err);
            assert!(
                matches!(
                    err,
                    finstack_quant_core::Error::Input(
                        finstack_quant_core::InputError::NotFound { .. }
                    )
                ),
                "missing discount curve must stay NotFound, got {err:?}"
            );
        }
    }
}
