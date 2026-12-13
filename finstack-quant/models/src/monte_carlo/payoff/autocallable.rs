//! Autocallable structured product payoffs for Monte Carlo pricing.
//!
//! Autocallable products have early redemption features where the option
//! is automatically called (redeemed) if certain barrier conditions are met
//! at observation dates.

use crate::monte_carlo::traits::PathState;
use crate::monte_carlo::traits::Payoff;
use finstack_quant_core::Error;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use std::sync::Arc;
use time::Date;

/// Calendar information for identifying the cash that contributes to an expiry-valued payoff.
#[derive(Debug)]
struct AutocallPayments {
    future_payments: Vec<(Date, f64)>,
    expiry: Date,
    pending_coupons: Vec<(Date, f64, f64)>,
}

/// Final payoff type for autocallable products.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum FinalPayoffType {
    /// Capital protection: max(floor, participation_rate * min(S_T/S_0, cap_level))
    CapitalProtection {
        /// Minimum return floor (e.g., 1.0 for 100% protection)
        floor: f64,
        /// Decimal multiplier on the capped performance ratio (1.0 = 100%).
        participation_rate: f64,
    },
    /// Participation: 1 + participation_rate * max(0, min(S_T/S_0, cap_level) - 1)
    Participation {
        /// Decimal multiplier on the capped upside (1.0 = 100% participation).
        participation_rate: f64,
    },
    /// Knock-in put: Put option if barrier breached, otherwise return principal
    KnockInPut {
        /// Put strike as a ratio of the initial level (`1.0` = 100%, the same
        /// units as `final_barrier`); the put loss is
        /// `max(strike_ratio - S_T / S_0, 0)`.
        strike_ratio: f64,
    },
}

/// Contract terms of an [`AutocallablePayoff`], consumed by
/// [`AutocallablePayoff::new`].
///
/// Every per-observation vector has one entry per `observation_dates` entry.
#[derive(Debug, Clone)]
pub struct AutocallableParams {
    /// Positive observation times in model years, strictly increasing.
    pub observation_dates: Vec<f64>,
    /// Autocall thresholds as multiples of the strike-setting spot (1.0 for 100%).
    pub autocall_barriers: Vec<f64>,
    /// Coupon thresholds as multiples of the strike-setting spot (0.75 for 75%).
    pub coupon_barriers: Vec<f64>,
    /// Coupon return amounts at each observation date, as decimal fractions
    /// of notional.
    pub coupons: Vec<f64>,
    /// When `true`, coupons missing their coupon barrier accrue until a later
    /// coupon barrier is met; when `false`, missed coupons lapse.
    pub memory_coupons: bool,
    /// Knock-in threshold as a multiple of the strike-setting spot.
    pub final_barrier: f64,
    /// Final payoff structure applied when the product is not autocalled.
    pub final_payoff_type: FinalPayoffType,
    /// Cap on `S_T / S_0` before participation (1.20 for 20% upside). Ignored for knock-in puts.
    pub cap_level: f64,
    /// Notional amount in payoff currency units.
    pub notional: f64,
    /// Initial spot price `S_0`.
    pub initial_spot: f64,
    /// Ratios `DF(payment_date) / DF(expiry)` for each observation.
    pub payment_df_ratios: Vec<f64>,
}

/// Autocallable structured product payoff.
///
/// At a fixing where the spot ratio reaches its autocall threshold, the
/// product redeems principal. Coupons use their own independent threshold.
///
/// If not autocalled, final payoff depends on FinalPayoffType and barriers.
#[derive(Debug, Clone)]
pub struct AutocallablePayoff {
    calendar: Option<std::sync::Arc<[Option<time::Date>]>>,
    /// Observation dates (time in years from valuation)
    observation_dates: Vec<f64>,
    /// Autocall barrier levels at each observation date
    autocall_barriers: Vec<f64>,
    /// Coupon barrier levels at each observation date
    coupon_barriers: Vec<f64>,
    /// Coupon return amounts at each observation date
    coupons: Vec<f64>,
    /// When `true`, coupons missing their independent coupon barrier accrue
    /// until a later coupon barrier is met. When `false`, missed coupons lapse.
    memory_coupons: bool,
    /// Final barrier level (for knock-in/knock-out)
    final_barrier: f64,
    /// Final payoff structure
    final_payoff_type: FinalPayoffType,
    /// Cap on `S_T / S_0` before participation (1.20 for 20% upside). Ignored for knock-in puts.
    cap_level: f64,
    /// Notional amount
    notional: f64,
    /// Initial spot price
    initial_spot: f64,
    /// Ratios `DF(payment_date) / DF(expiry)` for each observation.
    payment_df_ratios: Vec<f64>,
    /// Seed for `min_spot_observed` from past (already observed) fixings of a
    /// seasoned trade. `f64::INFINITY` for a new trade.
    seed_min_spot: f64,
    /// Seed memory-coupon balance from past missed observations.
    seed_memory_coupon_balance: f64,
    /// Seed discounted coupon payoff ratio already fixed but unpaid at `as_of`.
    seed_discounted_coupon_ratio: f64,

    payments: Option<Arc<AutocallPayments>>,
    // State variables (tracked during path simulation)
    /// Raw coupon awarded at the last observed fixing, including released memory.
    last_coupon: Option<f64>,
    /// Index of observation date when autocalled (None if not autocalled)
    autocalled_at: Option<usize>,
    /// Actual simulation step of a call, which need not equal its fixing index.
    call_step: Option<usize>,
    /// Minimum immediately before the most recent contractual observation.
    prior_min: f64,
    /// Index of next observation date to check (ensures each date is only checked once)
    next_obs_idx: usize,
    /// Minimum spot observed (for knock-in barriers)
    min_spot_observed: f64,
    /// Final spot price
    final_spot: Option<f64>,
    /// Current accrued memory-coupon balance.
    memory_coupon_balance: f64,
    /// Coupon payoff ratio converted to expiry-value units.
    discounted_coupon_ratio: f64,
}

impl AutocallablePayoff {
    observation_calendar!();

    /// Create a new autocallable payoff.
    ///
    /// # Arguments
    ///
    /// * `params` - Observation schedule, barriers, coupons, final payoff,
    ///   cap, notional, initial spot and payment discount ratios; see
    ///   [`AutocallableParams`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when a per-observation vector length
    /// differs from `observation_dates` or the schedule is empty or contains times that are not positive, finite and strictly increasing.
    pub fn new(params: AutocallableParams) -> finstack_quant_core::Result<Self> {
        let AutocallableParams {
            observation_dates,
            autocall_barriers,
            coupon_barriers,
            coupons,
            memory_coupons,
            final_barrier,
            final_payoff_type,
            cap_level,
            notional,
            initial_spot,
            payment_df_ratios,
        } = params;
        if observation_dates.is_empty()
            || observation_dates
                .iter()
                .any(|t| !t.is_finite() || *t <= 0.0)
        {
            return Err(Error::Validation(
                "autocallable observations require positive finite times".into(),
            ));
        }
        if observation_dates.len() != autocall_barriers.len() {
            return Err(Error::Validation(format!(
                "AutocallablePayoff: observation_dates ({}) and autocall_barriers ({}) must have the same length",
                observation_dates.len(),
                autocall_barriers.len()
            )));
        }
        if observation_dates.len() != coupon_barriers.len() {
            return Err(Error::Validation(format!(
                "AutocallablePayoff: observation_dates ({}) and coupon_barriers ({}) must have the same length",
                observation_dates.len(),
                coupon_barriers.len()
            )));
        }
        if observation_dates.len() != coupons.len() {
            return Err(Error::Validation(format!(
                "AutocallablePayoff: observation_dates ({}) and coupons ({}) must have the same length",
                observation_dates.len(),
                coupons.len()
            )));
        }
        if observation_dates.len() != payment_df_ratios.len() {
            return Err(Error::Validation(format!(
                "AutocallablePayoff: observation_dates ({}) and payment_df_ratios ({}) must have the same length",
                observation_dates.len(),
                payment_df_ratios.len()
            )));
        }
        for i in 1..observation_dates.len() {
            if observation_dates[i - 1] >= observation_dates[i] {
                return Err(Error::Validation(format!(
                    "AutocallablePayoff: observation_dates must be strictly increasing (index {} = {} >= index {} = {})",
                    i - 1,
                    observation_dates[i - 1],
                    i,
                    observation_dates[i]
                )));
            }
        }

        Ok(Self {
            calendar: None,
            observation_dates,
            autocall_barriers,
            coupon_barriers,
            coupons,
            memory_coupons,
            final_barrier,
            final_payoff_type,
            cap_level,
            notional,
            initial_spot,
            payment_df_ratios,
            seed_min_spot: f64::INFINITY,
            seed_memory_coupon_balance: 0.0,
            seed_discounted_coupon_ratio: 0.0,
            payments: None,
            last_coupon: None,
            autocalled_at: None,
            call_step: None,
            prior_min: f64::INFINITY,
            next_obs_idx: 0,
            min_spot_observed: f64::INFINITY,
            final_spot: None,
            memory_coupon_balance: 0.0,
            discounted_coupon_ratio: 0.0,
        })
    }

    /// Seed the payoff with the deterministic state of a seasoned trade.
    ///
    /// # Arguments
    ///
    /// * `prior_min_spot` — minimum of the observed past
    ///   fixings (discrete knock-in monitoring carries across `as_of`).
    /// * `prior_memory_coupons` — missed coupon balance carried into simulation.
    /// * `discounted_coupon_ratio` — fixed unpaid coupons in expiry-value units.
    #[must_use]
    pub fn with_seasoned_state(
        mut self,
        prior_min_spot: f64,
        prior_memory_coupons: f64,
        discounted_coupon_ratio: f64,
    ) -> Self {
        self.seed_min_spot = prior_min_spot;
        self.seed_memory_coupon_balance = prior_memory_coupons;
        self.seed_discounted_coupon_ratio = discounted_coupon_ratio;
        self.min_spot_observed = prior_min_spot;
        self.memory_coupon_balance = prior_memory_coupons;
        self.discounted_coupon_ratio = discounted_coupon_ratio;
        self
    }

    /// Supply calendar payment information for cashflow capture.
    ///
    /// # Arguments
    ///
    /// * `future_payments` - Contractual payment date and valuation-date discount
    ///   factor for each remaining observation, in fixing order.
    /// * `expiry` - Uncalled principal redemption date.
    /// * `pending_coupons` - Unpaid coupons already fixed at valuation, in
    ///   observation order as payment date, fraction of original notional and
    ///   valuation-date discount factor.
    pub fn with_payment_schedule(
        mut self,
        future_payments: Vec<(Date, f64)>,
        expiry: Date,
        pending_coupons: Vec<(Date, f64, f64)>,
    ) -> finstack_quant_core::Result<Self> {
        if future_payments.len() != self.observation_dates.len() {
            return Err(Error::Validation(
                "autocallable requires one payment date per fixing".into(),
            ));
        }
        self.payments = Some(Arc::new(AutocallPayments {
            future_payments,
            expiry,
            pending_coupons,
        }));
        Ok(self)
    }

    fn record_payment(
        &self,
        path: &mut crate::monte_carlo::traits::PayoffCapture<'_>,
        state: &PathState,
        currency: Currency,
        component: &str,
        ratio: f64,
        (payment_date, discount_factor): (Option<Date>, Option<f64>),
    ) -> finstack_quant_core::Result<()> {
        if !path.request().cashflows {
            return Ok(());
        }
        path.cashflow(
            component,
            crate::capture::CapturedCashflow {
                step: state.step,
                time: state.time,
                payment_date,
                payment_time: None,
                amount: Money::from_model_value(ratio * self.notional, currency)?,
                discount_factor,
                component: String::new(),
            },
        )
    }

    fn amount(&self) -> finstack_quant_core::Result<f64> {
        let redemption = if let Some(idx) = self.autocalled_at {
            self.payment_df_ratios[idx]
        } else {
            let fixing = self.final_spot.ok_or_else(|| {
                Error::Validation("missing final autocallable observation".into())
            })?;
            self.final_payoff_type.redemption_ratio(
                fixing,
                self.min_spot_observed,
                self.initial_spot,
                self.final_barrier,
                self.cap_level,
            )
        };
        Ok((redemption + self.discounted_coupon_ratio) * self.notional)
    }
}

impl FinalPayoffType {
    /// Compute uncalled redemption as a fraction of principal.
    ///
    /// # Arguments
    ///
    /// * `final_spot` - Positive spot at the last contractual fixing.
    /// * `min_spot_observed` - Minimum of the qualified discrete fixing levels.
    /// * `initial_spot` - Positive strike-setting reference in the same spot units.
    /// * `final_barrier` - Knock-in threshold as a multiple of the reference.
    /// * `cap_level` - Maximum final-to-initial spot ratio used for participation.
    pub fn redemption_ratio(
        self,
        final_spot: f64,
        min_spot_observed: f64,
        initial_spot: f64,
        final_barrier: f64,
        cap_level: f64,
    ) -> f64 {
        match self {
            FinalPayoffType::CapitalProtection {
                floor,
                participation_rate,
            } => {
                let return_ratio = (final_spot / initial_spot).min(cap_level);
                let participation_term = participation_rate * return_ratio;
                floor.max(participation_term)
            }
            FinalPayoffType::Participation { participation_rate } => {
                let capped_ratio = (final_spot / initial_spot).min(cap_level);
                1.0 + participation_rate * ((capped_ratio - 1.0).max(0.0))
            }
            FinalPayoffType::KnockInPut { strike_ratio } => {
                let barrier_level = initial_spot * final_barrier;
                if min_spot_observed <= barrier_level {
                    // Knocked in: the note holder is short a down-and-in put, so
                    // they receive principal reduced by the put loss, floored at
                    // zero — NOT the bare put intrinsic. A knocked-in path ending
                    // at-the-money returns full principal (put worth ~0).
                    let spot_ratio = final_spot / initial_spot;
                    let put_loss = (strike_ratio - spot_ratio).max(0.0);
                    (1.0 - put_loss).max(0.0)
                } else {
                    1.0
                }
            }
        }
    }
}

impl Payoff for AutocallablePayoff {
    fn observation_dates(&self) -> &[Option<time::Date>] {
        self.calendar.as_deref().unwrap_or_default()
    }

    fn economic_end(&self) -> Option<usize> {
        self.call_step
    }

    fn capture(
        &self,
        state: &PathState,
        currency: Currency,
        path: &mut crate::monte_carlo::traits::PayoffCapture<'_>,
    ) -> finstack_quant_core::Result<()> {
        let payments = self.payments.as_deref();
        let threshold = self.initial_spot * self.final_barrier;
        let monitor = matches!(self.final_payoff_type, FinalPayoffType::KnockInPut { .. });
        if state.step == 0 {
            if monitor && self.seed_min_spot <= threshold {
                super::record_event(path, state, "previous_knock_in", self.seed_min_spot)?;
            }
            if path.request().cashflows
                && let Some(schedule) = payments
            {
                for &(date, ratio, df) in &schedule.pending_coupons {
                    self.record_payment(
                        path,
                        state,
                        currency,
                        "pending_coupon",
                        ratio,
                        (Some(date), Some(df)),
                    )?;
                }
            }
            return Ok(());
        }
        let Some(idx) = self.next_obs_idx.checked_sub(1) else {
            return Ok(());
        };
        if self.observation_dates.get(idx) != Some(&state.time) {
            return Ok(());
        }
        if monitor && self.prior_min > threshold && self.min_spot_observed <= threshold {
            super::record_event(path, state, "knock_in", self.min_spot_observed)?;
        }

        // The actual coupon and early principal use the fixing's payment
        // discount, not the generic expiry multiplier. Direct model callers
        // can instead supply the ratio to expiry without a calendar.
        let payment = if let Some(schedule) = payments {
            let (date, df) = schedule.future_payments[idx];
            (Some(date), Some(df))
        } else {
            (
                None,
                path.discount_factor()
                    .map(|df| self.payment_df_ratios[idx] * df),
            )
        };
        if let Some(coupon) = self.last_coupon {
            super::record_event(path, state, "coupon", coupon * self.notional)?;
            self.record_payment(path, state, currency, "coupon", coupon, payment)?;
        } else {
            super::record_event(
                path,
                state,
                "missed_coupon",
                self.memory_coupon_balance * self.notional,
            )?;
        }
        if self.autocalled_at == Some(idx) {
            super::record_event(path, state, "autocall", self.notional)?;
            self.record_payment(path, state, currency, "principal", 1.0, payment)?;
        } else if let Some(spot) = self.final_spot {
            let ratio = self.final_payoff_type.redemption_ratio(
                spot,
                self.min_spot_observed,
                self.initial_spot,
                self.final_barrier,
                self.cap_level,
            );
            super::record_event(path, state, "maturity", ratio * self.notional)?;
            self.record_payment(
                path,
                state,
                currency,
                "principal",
                ratio,
                (payments.map(|p| p.expiry), path.discount_factor()),
            )?;
        } else {
            super::record_event(
                path,
                state,
                "continue",
                self.memory_coupon_balance * self.notional,
            )?;
        }
        Ok(())
    }

    fn event_times(&self) -> &[f64] {
        &self.observation_dates
    }

    #[inline]
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        let idx = self.next_obs_idx;
        if self.autocalled_at.is_some()
            || !super::event_due(&self.observation_dates, idx, state.time)?
        {
            return Ok(());
        }
        let spot = state.spot().ok_or_else(|| {
            Error::Validation(format!(
                "AutocallablePayoff requires SPOT at step {}",
                state.step
            ))
        })?;
        if !spot.is_finite() || spot <= 0.0 {
            return Err(Error::Validation(format!(
                "AutocallablePayoff SPOT must be finite and positive at step {}, got {spot}",
                state.step
            )));
        }

        self.next_obs_idx += 1;
        self.prior_min = self.min_spot_observed;
        self.min_spot_observed = self.min_spot_observed.min(spot);
        self.last_coupon = None;
        if spot >= self.initial_spot * self.coupon_barriers[idx] {
            let coupon = self.coupons[idx]
                + if self.memory_coupons {
                    self.memory_coupon_balance
                } else {
                    0.0
                };
            self.last_coupon = Some(coupon);
            self.discounted_coupon_ratio += coupon * self.payment_df_ratios[idx];
            self.memory_coupon_balance = 0.0;
        } else if self.memory_coupons {
            self.memory_coupon_balance += self.coupons[idx];
        }
        if spot >= self.initial_spot * self.autocall_barriers[idx] {
            self.autocalled_at = Some(idx);
            self.call_step = Some(state.step);
        }
        if self.next_obs_idx == self.observation_dates.len() {
            self.final_spot = Some(spot);
        }
        Ok(())
    }

    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        Money::new(self.amount()?, currency)
    }

    fn value_amount(&self, currency: Currency) -> finstack_quant_core::Result<f64> {
        super::strict_money_amount(self.amount()?, currency)
    }

    fn snapshot(&self, currency: Currency) -> finstack_quant_core::Result<Option<f64>> {
        if self.autocalled_at.is_some() || self.final_spot.is_some() {
            return super::strict_money_amount(self.amount()?, currency).map(Some);
        }
        Ok(None)
    }

    fn reset(&mut self) {
        self.last_coupon = None;
        self.autocalled_at = None;
        self.call_step = None;
        self.prior_min = self.seed_min_spot;
        self.next_obs_idx = 0;
        // Restore deterministic seasoned state for every path.
        self.min_spot_observed = self.seed_min_spot;
        self.memory_coupon_balance = self.seed_memory_coupon_balance;
        self.discounted_coupon_ratio = self.seed_discounted_coupon_ratio;
        self.final_spot = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::traits::state_keys;

    #[test]
    fn test_autocallable_creation() {
        let observation_dates = vec![0.25, 0.5, 0.75, 1.0];
        let barriers = vec![1.05, 1.05, 1.05, 1.05];
        let coupons = vec![0.08, 0.08, 0.08, 0.10];

        let payoff = AutocallablePayoff::new(AutocallableParams {
            observation_dates,
            autocall_barriers: barriers.clone(),
            coupon_barriers: barriers,
            coupons,
            memory_coupons: false,
            final_barrier: 0.75,
            final_payoff_type: FinalPayoffType::CapitalProtection {
                floor: 0.9,
                participation_rate: 1.0,
            },
            cap_level: 1.2,
            notional: 100_000.0,
            initial_spot: 100.0,
            payment_df_ratios: vec![1.0, 1.0, 1.0, 1.0],
        })
        .expect("test fixture is well-formed");

        assert_eq!(payoff.observation_dates.len(), 4);
        assert_eq!(payoff.initial_spot, 100.0);
        assert!(payoff.autocalled_at.is_none());
    }

    #[test]
    fn test_autocallable_early_exercise() {
        let observation_dates = vec![0.25, 0.5];
        let barriers = vec![1.05, 1.05];
        let coupons = vec![0.08, 0.10];

        let mut payoff = AutocallablePayoff::new(AutocallableParams { observation_dates, autocall_barriers: barriers.clone(), coupon_barriers: barriers, coupons, memory_coupons: false, final_barrier: // memory_coupons
            0.75, final_payoff_type: FinalPayoffType::CapitalProtection {
                floor: 0.9,
                participation_rate: 1.0,
            }, cap_level: 1.2, notional: 100_000.0, initial_spot: 100.0, payment_df_ratios: vec![1.0, 1.0] })
        .expect("test fixture is well-formed");

        let mut early = PathState::new(9, 0.25_f64.next_down());
        early.set(state_keys::SPOT, 106.0);
        payoff.on_event(&mut early).unwrap();
        assert!(payoff.autocalled_at.is_none());

        // Simulate first observation date with spot above barrier
        let mut state = PathState::new(10, 0.25);
        state.set(state_keys::SPOT, 106.0); // Above 105 barrier

        payoff.on_event(&mut state).expect("valid payoff event");

        assert_eq!(payoff.autocalled_at, Some(0));

        let value = payoff.value(Currency::USD).expect("valid payoff");
        // Should be coupon (0.08) + principal (1.0) = 1.08 * notional
        assert!((value.amount() - 108_000.0).abs() < 1e-6);
    }

    #[test]
    fn capture_preserves_coupon_memory_payment_dates_and_stops_at_call() {
        use time::macros::date;
        let dates = [
            date!(2026 - 04 - 03),
            date!(2026 - 07 - 03),
            date!(2026 - 10 - 05),
        ];
        let mut payoff = AutocallablePayoff::new(AutocallableParams {
            observation_dates: vec![0.25, 0.50, 0.75],
            autocall_barriers: vec![1.10; 3],
            coupon_barriers: vec![0.90; 3],
            coupons: vec![0.02, 0.03, 0.04],
            memory_coupons: true,
            final_barrier: 0.70,
            final_payoff_type: FinalPayoffType::Participation {
                participation_rate: 1.0,
            },
            cap_level: 1.5,
            notional: 1000.0,
            initial_spot: 100.0,
            payment_df_ratios: vec![1.02, 1.01, 1.00],
        })
        .unwrap()
        .with_payment_schedule(
            dates.into_iter().zip([0.969, 0.9595, 0.95]).collect(),
            dates[2],
            vec![],
        )
        .unwrap();
        let mut path = crate::capture::CapturedPath::new(0);
        let request = crate::capture::PathRequest::all();
        let budget = std::sync::atomic::AtomicUsize::new(8192);
        let mut writer = crate::monte_carlo::traits::PayoffCapture::new(
            &mut path,
            &request,
            &budget,
            Some(0.95),
        );
        for (step, spot) in [100., 80., 120., 125.].into_iter().enumerate() {
            let mut node = PathState::new(step, step as f64 * 0.25);
            node.set(state_keys::SPOT, spot);
            payoff.on_event(&mut node).unwrap();
            payoff.capture(&node, Currency::USD, &mut writer).unwrap();
        }
        assert_eq!(payoff.economic_end(), Some(2));
        let pv = path
            .cashflows
            .iter()
            .map(|flow| flow.amount.amount() * flow.discount_factor.unwrap())
            .sum::<f64>();
        assert!((pv - payoff.value(Currency::USD).unwrap().amount() * 0.95).abs() < 1e-10);
        assert_eq!(path.cashflows.len(), 2);
        assert_eq!(path.cashflows[0].amount.amount(), 50.0);
        assert_eq!(path.cashflows[1].amount.amount(), 1000.0);
        assert!(
            path.cashflows
                .iter()
                .all(|f| f.step == 2 && f.payment_date == Some(dates[1]))
        );
        assert_eq!(
            path.events
                .iter()
                .map(|e| e.kind.as_str())
                .collect::<Vec<_>>(),
            ["missed_coupon", "continue", "coupon", "autocall"]
        );
        assert!((payoff.value(Currency::USD).unwrap().amount() - 1050.0 * 1.01).abs() < 1e-10);
    }

    #[test]
    fn test_autocallable_capital_protection() {
        let observation_dates = vec![1.0];
        let barriers = vec![1.20]; // Very high barrier, unlikely to hit
        let coupons = vec![0.0];

        let mut payoff = AutocallablePayoff::new(AutocallableParams { observation_dates, autocall_barriers: barriers.clone(), coupon_barriers: barriers, coupons, memory_coupons: false, final_barrier: // memory_coupons
            0.75, final_payoff_type: FinalPayoffType::CapitalProtection {
                floor: 0.9,
                participation_rate: 1.0,
            }, cap_level: 1.2, notional: 100_000.0, initial_spot: 100.0, payment_df_ratios: vec![1.0] })
        .expect("test fixture is well-formed");

        // Not autocalled, final spot is below initial
        let mut state = PathState::new(100, 1.0);
        state.set(state_keys::SPOT, 80.0); // Below initial

        // Verify spot is set correctly
        assert_eq!(state.spot(), Some(80.0), "Spot should be set to 80.0");

        payoff.on_event(&mut state).expect("valid payoff event");

        let value = payoff.value(Currency::USD).expect("valid payoff");

        // Capital protection: max(0.9, 1.0 * 0.8) = 0.9
        // Expected: 90_000.0 (0.9 * 100_000.0)
        assert!(
            (value.amount() - 90_000.0).abs() < 1e-6,
            "Expected 90_000.0 but got {}. final_spot={}",
            value.amount(),
            payoff.final_spot.unwrap()
        );
    }

    #[test]
    fn missing_spot_event_returns_error() {
        let mut payoff = AutocallablePayoff::new(AutocallableParams { observation_dates: vec![1.0], autocall_barriers: vec![2.0], coupon_barriers: vec![2.0], coupons: vec![0.0], memory_coupons: false, final_barrier: // memory_coupons
            0.75, final_payoff_type: FinalPayoffType::Participation {
                participation_rate: 1.0,
            }, cap_level: 1.5, notional: 100_000.0, initial_spot: 100.0, payment_df_ratios: vec![1.0] })
        .expect("test fixture is well-formed");

        let mut state = PathState::new(100, 1.0);
        let error = payoff
            .on_event(&mut state)
            .expect_err("missing spot must fail the path");
        assert!(error.to_string().contains("requires SPOT"));
    }

    #[test]
    fn test_autocallable_reset() {
        let observation_dates = vec![0.25];
        let barriers = vec![1.05];
        let coupons = vec![0.08];

        let mut payoff = AutocallablePayoff::new(AutocallableParams { observation_dates, autocall_barriers: barriers.clone(), coupon_barriers: barriers, coupons, memory_coupons: false, final_barrier: // memory_coupons
            0.75, final_payoff_type: FinalPayoffType::CapitalProtection {
                floor: 0.9,
                participation_rate: 1.0,
            }, cap_level: 1.2, notional: 100_000.0, initial_spot: 100.0, payment_df_ratios: vec![1.0] })
        .expect("test fixture is well-formed");

        let mut state = PathState::new(10, 0.25);
        state.set(state_keys::SPOT, 106.0);
        payoff.on_event(&mut state).expect("valid payoff event");
        assert!(payoff.autocalled_at.is_some());

        payoff.reset();
        assert!(payoff.autocalled_at.is_none());
        assert_eq!(payoff.min_spot_observed, f64::INFINITY);
    }

    #[test]
    fn test_final_knock_in_barrier_scales_from_initial_spot() {
        let notional = 100_000.0;
        let mut payoff = AutocallablePayoff::new(AutocallableParams { observation_dates: vec![1.0], autocall_barriers: vec![2.0], coupon_barriers: vec![2.0], coupons: vec![0.0], memory_coupons: false, final_barrier: // memory_coupons
            0.6, final_payoff_type: FinalPayoffType::KnockInPut { strike_ratio: 1.0 }, cap_level: 1.2, notional, initial_spot: 100.0, payment_df_ratios: vec![1.0] })
        .expect("test fixture is well-formed");

        let mut state = PathState::new(100, 1.0);
        state.set(state_keys::SPOT, 55.0);
        payoff.on_event(&mut state).expect("valid payoff event");

        let value = payoff.value(Currency::USD).expect("valid payoff");
        // Knocked in at spot=55, strike_ratio=1.0, S0=100: put loss = max(1.0 - 0.55, 0)
        // = 0.45, and the note pays principal - put_loss = 1.0 - 0.45 = 0.55.
        let expected = 0.55 * notional;
        assert!(
            (value.amount() - expected).abs() < 1e-6,
            "A 60% final barrier should knock in when spot hits 55 on a 100 initial spot, \
             paying principal minus the put loss (0.55 x notional); got {}",
            value.amount()
        );
    }

    /// `KnockInPut.strike_ratio` is a ratio of the initial level, like
    /// `final_barrier`: on a 200 initial spot a 1.0 strike ratio puts the
    /// strike at 200. Reference: the term-sheet payoff
    /// `1 - max(K/S0 - S_T/S0, 0)` evaluated by hand, 1 - (1.0 - 110/200) =
    /// 0.55; 1e-9 relative covers the two f64 divisions.
    #[test]
    fn knock_in_put_strike_is_a_ratio_of_initial_spot() {
        let notional = 100_000.0;
        let mut payoff = AutocallablePayoff::new(AutocallableParams { observation_dates: vec![1.0], autocall_barriers: vec![2.0], coupon_barriers: vec![2.0], coupons: vec![0.0], memory_coupons: false, final_barrier: // memory_coupons
            0.6, final_payoff_type: FinalPayoffType::KnockInPut { strike_ratio: 1.0 }, cap_level: 1.2, notional, initial_spot: 200.0, payment_df_ratios: vec![1.0] })
        .expect("test fixture is well-formed");

        let mut state = PathState::new(100, 1.0);
        state.set(state_keys::SPOT, 110.0);
        payoff.on_event(&mut state).expect("valid payoff event");

        let value = payoff.value(Currency::USD).expect("valid payoff");
        let expected = (1.0 - (1.0 - 110.0 / 200.0)) * notional;
        assert!(
            (value.amount() - expected).abs() <= 1e-9 * expected,
            "strike_ratio 1.0 on S0=200 must strike at 200: got {}, expected {expected}",
            value.amount()
        );
    }

    #[test]
    fn skipped_observations_are_not_filled_from_a_later_spot() {
        let observation_dates = vec![0.25, 0.5, 0.75, 1.0];
        let barriers = vec![2.0, 2.0, 1.05, 2.0];
        let coupons = vec![0.05, 0.06, 0.07, 0.08];

        let mut payoff = AutocallablePayoff::new(AutocallableParams { observation_dates, autocall_barriers: barriers.clone(), coupon_barriers: barriers, coupons, memory_coupons: false, final_barrier: // memory_coupons
            0.75, final_payoff_type: FinalPayoffType::CapitalProtection {
                floor: 0.9,
                participation_rate: 1.0,
            }, cap_level: 1.2, notional: 100_000.0, initial_spot: 100.0, payment_df_ratios: vec![1.0, 1.0, 1.0, 1.0] })
        .expect("test fixture is well-formed");

        let mut state = PathState::new(1, 0.75);
        state.set(state_keys::SPOT, 106.0);
        assert!(payoff.on_event(&mut state).is_err());
        assert_eq!(payoff.next_obs_idx, 0);
        assert!(payoff.value(Currency::USD).is_err());
    }

    #[test]
    fn participation_caps_the_spot_ratio_before_applying_the_rate() {
        let mut payoff = AutocallablePayoff::new(AutocallableParams {
            observation_dates: vec![1.0],
            autocall_barriers: vec![2.0],
            coupon_barriers: vec![2.0],
            coupons: vec![0.0],
            memory_coupons: false,
            final_barrier: 0.6,
            final_payoff_type: FinalPayoffType::Participation {
                participation_rate: 0.5,
            },
            cap_level: 1.2,
            notional: 100_000.0,
            initial_spot: 100.0,
            payment_df_ratios: vec![1.0],
        })
        .expect("test fixture is well-formed");

        let mut state = PathState::new(100, 1.0);
        state.set(state_keys::SPOT, 150.0);
        payoff.on_event(&mut state).expect("valid payoff event");

        let value = payoff.value(Currency::USD).expect("valid payoff");
        let expected = 1.1 * 100_000.0;
        assert!(
            (value.amount() - expected).abs() < 1e-6,
            "50% of 20% capped upside should pay 110% of notional: expected {expected}, got {}",
            value.amount()
        );
    }

    /// The knock-in barrier is monitored *discretely* at the observation dates
    /// only (see `types.rs` barrier-monitoring convention). A spot excursion
    /// below the barrier on a non-observation time step must NOT knock the note
    /// in. Before the fix, `on_event` updated `min_spot_observed` on every MC
    /// time step, so an intermediate-step dip wrongly triggered the knock-in.
    #[test]
    fn knock_in_barrier_monitored_only_at_discrete_observation_dates() {
        // Single observation date at t = 1.0; final knock-in barrier 60%.
        let observation_dates = vec![1.0];
        let barriers = vec![2.0]; // unreachable autocall barrier
        let coupons = vec![0.0];

        let mut payoff = AutocallablePayoff::new(AutocallableParams { observation_dates, autocall_barriers: barriers.clone(), coupon_barriers: barriers, coupons, memory_coupons: false, final_barrier: 0.6, final_payoff_type: // 60% knock-in barrier => barrier level = 60.0
            FinalPayoffType::KnockInPut { strike_ratio: 1.0 }, cap_level: 1.5, notional: 100_000.0, initial_spot: 100.0, payment_df_ratios: vec![1.0] })
        .expect("test fixture is well-formed");

        // Intermediate (non-observation) time step at t = 0.5 with spot = 40,
        // which is *below* the 60.0 knock-in barrier. Because t = 0.5 is not an
        // observation date, this excursion must be ignored for knock-in.
        let mut mid = PathState::new(1, 0.5);
        mid.set(state_keys::SPOT, 40.0);
        payoff.on_event(&mut mid).expect("valid payoff event");

        // The dip must NOT have been recorded — discrete monitoring only.
        assert_eq!(
            payoff.min_spot_observed,
            f64::INFINITY,
            "an intermediate-step dip must not be recorded for discrete knock-in monitoring"
        );

        // Observation date at t = 1.0 with spot = 95 (well above the barrier).
        let mut obs = PathState::new(1, 1.0);
        obs.set(state_keys::SPOT, 95.0);
        payoff.on_event(&mut obs).expect("valid payoff event");

        let value = payoff.value(Currency::USD).expect("valid payoff");
        // Knock-in monitored only at t=1.0 where spot=95 > 60 barrier => NOT
        // knocked in => full principal returned.
        assert!(
            (value.amount() - 100_000.0).abs() < 1e-6,
            "with discrete monitoring the note is not knocked in (obs-date spot 95 \
             > 60 barrier); expected full principal 100_000, got {}",
            value.amount()
        );
    }

    /// Memory ("Phoenix") feature: when the product autocalls at a later
    /// observation date, every coupon from earlier observation dates whose
    /// barrier was not met must be accrued and paid in full on the autocall
    /// date. Before the fix, only the coupon at the autocall date was paid and
    /// the earlier missed coupons were silently lost, underpricing the note.
    #[test]
    fn memory_coupons_accrue_unpaid_earlier_coupons_on_autocall() {
        // Three observation dates. Barriers 0 and 1 are unreachable (200%),
        // barrier 2 is 105%. The path breaches only at observation 2.
        let observation_dates = vec![0.25, 0.5, 0.75];
        let barriers = vec![2.0, 2.0, 1.05];
        let coupons = vec![0.03, 0.04, 0.05];

        let mut payoff = AutocallablePayoff::new(AutocallableParams {
            observation_dates,
            autocall_barriers: barriers.clone(),
            coupon_barriers: barriers,
            coupons,
            memory_coupons: true,
            final_barrier: 0.6,
            final_payoff_type: FinalPayoffType::Participation {
                participation_rate: 1.0,
            },
            cap_level: 1.5,
            notional: 100_000.0,
            initial_spot: 100.0,
            payment_df_ratios: vec![1.0, 1.0, 1.0],
        })
        .expect("test fixture is well-formed");

        for (step, time) in [(1, 0.25), (2, 0.5)] {
            let mut state = PathState::new(step, time);
            state.set(state_keys::SPOT, 100.0);
            payoff.on_event(&mut state).unwrap();
        }
        let mut state = PathState::new(3, 0.75);
        state.set(state_keys::SPOT, 110.0); // above the 105% barrier at index 2
        payoff.on_event(&mut state).expect("valid payoff event");
        assert_eq!(payoff.autocalled_at, Some(2));

        let value = payoff.value(Currency::USD).expect("valid payoff");
        // Memory: accrued coupons = 0.03 + 0.04 + 0.05 = 0.12, plus principal.
        // Payoff = (0.12 + 1.0) * 100_000 = 112_000.
        let expected = (0.03 + 0.04 + 0.05 + 1.0) * 100_000.0;
        assert!(
            (value.amount() - expected).abs() < 1e-6,
            "memory autocallable must pay the cumulative accrued coupons \
             (0.12 + principal); expected {expected}, got {}",
            value.amount()
        );
    }

    /// Regression guard: with `memory_coupons = false` (the default), an
    /// autocall must still pay ONLY the coupon at the autocall date — earlier
    /// missed coupons are not accrued. This pins the non-memory pricing so the
    /// memory feature cannot leak into ordinary autocallables.
    #[test]
    fn non_memory_autocall_pays_only_the_autocall_date_coupon() {
        let observation_dates = vec![0.25, 0.5, 0.75];
        let barriers = vec![2.0, 2.0, 1.05];
        let coupons = vec![0.03, 0.04, 0.05];

        let mut payoff = AutocallablePayoff::new(AutocallableParams { observation_dates, autocall_barriers: barriers.clone(), coupon_barriers: barriers, coupons, memory_coupons: false, final_barrier: // memory_coupons DISABLED
            0.6, final_payoff_type: FinalPayoffType::Participation {
                participation_rate: 1.0,
            }, cap_level: 1.5, notional: 100_000.0, initial_spot: 100.0, payment_df_ratios: vec![1.0, 1.0, 1.0] })
        .expect("test fixture is well-formed");

        for (step, time) in [(1, 0.25), (2, 0.5)] {
            let mut state = PathState::new(step, time);
            state.set(state_keys::SPOT, 100.0);
            payoff.on_event(&mut state).unwrap();
        }
        let mut state = PathState::new(3, 0.75);
        state.set(state_keys::SPOT, 110.0);
        payoff.on_event(&mut state).expect("valid payoff event");
        assert_eq!(payoff.autocalled_at, Some(2));

        let value = payoff.value(Currency::USD).expect("valid payoff");
        // Non-memory: only coupon[2] = 0.05 is paid, plus principal.
        let expected = (0.05 + 1.0) * 100_000.0;
        assert!(
            (value.amount() - expected).abs() < 1e-6,
            "non-memory autocallable must pay only the autocall-date coupon \
             (0.05 + principal); expected {expected}, got {}",
            value.amount()
        );
    }
    #[test]
    fn coupon_barrier_releases_memory_without_autocall() {
        let mut payoff = AutocallablePayoff::new(AutocallableParams {
            observation_dates: vec![0.5, 1.0],
            autocall_barriers: vec![2.0, 2.0],
            coupon_barriers: vec![0.95, 0.95],
            coupons: vec![0.03, 0.04],
            memory_coupons: true,
            final_barrier: 0.6,
            final_payoff_type: FinalPayoffType::Participation {
                participation_rate: 1.0,
            },
            cap_level: 1.5,
            notional: 100_000.0,
            initial_spot: 100.0,
            payment_df_ratios: vec![1.0, 1.0],
        })
        .expect("payoff");

        let mut first = PathState::new(1, 0.5);
        first.set(state_keys::SPOT, 90.0);
        payoff.on_event(&mut first).expect("first observation");
        assert_eq!(payoff.autocalled_at, None);

        let mut second = PathState::new(2, 1.0);
        second.set(state_keys::SPOT, 100.0);
        payoff.on_event(&mut second).expect("second observation");
        assert_eq!(payoff.autocalled_at, None);
        assert_eq!(
            payoff.value(Currency::USD).expect("valid payoff").amount(),
            107_000.0
        );
    }

    #[test]
    fn autocall_redemption_uses_contractual_payment_discount_ratio() {
        let mut payoff = AutocallablePayoff::new(AutocallableParams {
            observation_dates: vec![0.5],
            autocall_barriers: vec![1.0],
            coupon_barriers: vec![2.0],
            coupons: vec![0.0],
            memory_coupons: false,
            final_barrier: 0.6,
            final_payoff_type: FinalPayoffType::Participation {
                participation_rate: 1.0,
            },
            cap_level: 1.5,
            notional: 100_000.0,
            initial_spot: 100.0,
            payment_df_ratios: vec![0.97],
        })
        .expect("payoff");
        let mut state = PathState::new(1, 0.5);
        state.set(state_keys::SPOT, 110.0);
        payoff.on_event(&mut state).expect("autocall observation");

        assert_eq!(
            payoff.value(Currency::USD).expect("valid payoff").amount(),
            97_000.0
        );
    }
}
