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
#[path = "tests/autocallable.rs"]
mod tests;
