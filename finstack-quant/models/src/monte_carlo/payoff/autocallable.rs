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
    /// Observation times in years from valuation, strictly increasing.
    pub observation_dates: Vec<f64>,
    /// Autocall barrier levels at each observation date, in spot units.
    pub autocall_barriers: Vec<f64>,
    /// Independent coupon barrier levels at each observation date, in spot units.
    pub coupon_barriers: Vec<f64>,
    /// Coupon return amounts at each observation date, as decimal fractions
    /// of notional.
    pub coupons: Vec<f64>,
    /// When `true`, coupons missing their coupon barrier accrue until a later
    /// coupon barrier is met; when `false`, missed coupons lapse.
    pub memory_coupons: bool,
    /// Final barrier level for the knock-in/knock-out final payoff, in spot units.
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
/// At each observation date, if spot >= autocall_barrier, the product
/// is redeemed early with coupon + principal.
///
/// If not autocalled, final payoff depends on FinalPayoffType and barriers.
#[derive(Debug, Clone)]
pub struct AutocallablePayoff {
    /// Observation dates (time in years from valuation)
    pub observation_dates: Vec<f64>,
    /// Autocall barrier levels at each observation date
    pub autocall_barriers: Vec<f64>,
    /// Coupon barrier levels at each observation date
    pub coupon_barriers: Vec<f64>,
    /// Coupon return amounts at each observation date
    pub coupons: Vec<f64>,
    /// When `true`, coupons missing their independent coupon barrier accrue
    /// until a later coupon barrier is met. When `false`, missed coupons lapse.
    pub memory_coupons: bool,
    /// Final barrier level (for knock-in/knock-out)
    pub final_barrier: f64,
    /// Final payoff structure
    pub final_payoff_type: FinalPayoffType,
    /// Cap on `S_T / S_0` before participation (1.20 for 20% upside). Ignored for knock-in puts.
    pub cap_level: f64,
    /// Notional amount
    pub notional: f64,
    /// Initial spot price
    pub initial_spot: f64,
    /// Ratios `DF(payment_date) / DF(expiry)` for each observation.
    pub payment_df_ratios: Vec<f64>,
    /// Seed for `min_spot_observed` from past (already observed) fixings of a
    /// seasoned trade. `f64::INFINITY` for a new trade.
    seed_min_spot: f64,
    /// Seed memory-coupon balance from past missed observations.
    seed_memory_coupon_balance: f64,
    /// Seed discounted coupon payoff ratio already fixed but unpaid at `as_of`.
    seed_discounted_coupon_ratio: f64,

    // State variables (tracked during path simulation)
    /// Index of observation date when autocalled (None if not autocalled)
    autocalled_at: Option<usize>,
    /// Index of next observation date to check (ensures each date is only checked once)
    next_obs_idx: usize,
    /// Minimum spot observed (for knock-in barriers)
    min_spot_observed: f64,
    /// Final spot price
    final_spot: f64,
    /// Current accrued memory-coupon balance.
    memory_coupon_balance: f64,
    /// Coupon payoff ratio converted to expiry-value units.
    discounted_coupon_ratio: f64,
}

impl AutocallablePayoff {
    /// Get the final spot value (for testing/debugging).
    #[cfg(test)]
    pub fn get_final_spot(&self) -> f64 {
        self.final_spot
    }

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
    /// differs from `observation_dates` or the dates are not strictly
    /// increasing.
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
            autocalled_at: None,
            next_obs_idx: 0,
            min_spot_observed: f64::INFINITY,
            final_spot: 0.0, // Will be set when at maturity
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

    /// Final (non-autocalled) payoff as a ratio of notional, given the spot at
    /// the final observation and the discretely-monitored minimum spot.
    ///
    /// Shared between the path payoff (`value`) and the deterministic
    /// all-observations-past branch of the pricer.
    pub fn final_payoff_ratio(&self, final_spot: f64, min_spot_observed: f64) -> f64 {
        match self.final_payoff_type {
            FinalPayoffType::CapitalProtection {
                floor,
                participation_rate,
            } => {
                // Use final_spot directly (defaults to 0.0 if never set, which will hit the floor)
                let return_ratio = (final_spot / self.initial_spot).min(self.cap_level);
                let participation_term = participation_rate * return_ratio;
                floor.max(participation_term)
            }
            FinalPayoffType::Participation { participation_rate } => {
                let capped_ratio = (final_spot / self.initial_spot).min(self.cap_level);
                1.0 + participation_rate * ((capped_ratio - 1.0).max(0.0))
            }
            FinalPayoffType::KnockInPut { strike_ratio } => {
                let barrier_level = self.initial_spot * self.final_barrier;
                if min_spot_observed <= barrier_level {
                    // Knocked in: the note holder is short a down-and-in put, so
                    // they receive principal reduced by the put loss, floored at
                    // zero — NOT the bare put intrinsic. A knocked-in path ending
                    // at-the-money returns full principal (put worth ~0).
                    let spot_ratio = final_spot / self.initial_spot;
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
    #[inline]
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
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

        // Check autocall — and monitor the knock-in barrier — at the discrete
        // observation dates only.
        //
        // The knock-in barrier (`min_spot_observed`) is
        // contractually monitored *discretely* at the observation dates (see
        // the `Barrier Monitoring Convention` section of `types.rs`). Updating
        // it on every MC time step would amount to continuous monitoring on a
        // dense grid, which over-counts barrier breaches and mis-prices the
        // knock-in. The minimum is therefore recorded inside the observation-date
        // loop, one sample per observation date, not once per time step.
        if self.autocalled_at.is_none() {
            // Consume every observation date now due. A single MC time step can
            // jump past multiple observation dates (coarse grid, or final step);
            // each must be evaluated in order so a barrier breach at any of them
            // is not silently skipped.
            while self.next_obs_idx < self.observation_dates.len() {
                let idx = self.next_obs_idx;
                let obs_date = self.observation_dates[idx];
                // Forward-looking check: we're at or past this observation date
                // (avoids missing dates when MC time steps don't align exactly).
                if state.time < obs_date {
                    break;
                }
                self.next_obs_idx = idx + 1;
                // Discrete knock-in monitoring: record the spot at this
                // observation date for the final-barrier check.
                self.min_spot_observed = self.min_spot_observed.min(spot);
                let coupon_level = self.initial_spot * self.coupon_barriers[idx];
                if spot >= coupon_level {
                    let coupon = self.coupons[idx]
                        + if self.memory_coupons {
                            self.memory_coupon_balance
                        } else {
                            0.0
                        };
                    self.discounted_coupon_ratio += coupon * self.payment_df_ratios[idx];
                    self.memory_coupon_balance = 0.0;
                } else if self.memory_coupons {
                    self.memory_coupon_balance += self.coupons[idx];
                }
                let barrier_level = self.initial_spot * self.autocall_barriers[idx];
                if spot >= barrier_level {
                    // Autocall at the first date whose barrier is breached.
                    self.autocalled_at = Some(idx);
                    break;
                }
            }
        }

        // Terminal FIXING: the redemption payoff is fixed on the FINAL
        // OBSERVATION date; a later `expiry` (settlement) only defers payment,
        // it does not re-fix the underlying. The simulation grid includes the
        // observation dates as required times, so the first step at/past the
        // last observation date samples the spot on that date. `final_spot` is
        // frozen there (`reset()` clears it to the 0.0 sentinel; the `spot > 0`
        // filter above guarantees any set value is positive) — later steps out
        // to a post-observation `expiry` must NOT overwrite it with drifted
        // spot.
        if let Some(&last_date) = self.observation_dates.last() {
            if self.final_spot <= 0.0 && state.time >= last_date {
                self.final_spot = spot;
            }
        } else {
            // If no observation dates, use current spot as final
            self.final_spot = spot;
        }
        Ok(())
    }

    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        let redemption_ratio = if let Some(idx) = self.autocalled_at {
            self.payment_df_ratios[idx]
        } else {
            // The MC engine discounts the path value from expiry, the terminal
            // redemption date. Payment-date ratios apply only to coupons and
            // early redemption; the last coupon can settle before expiry.
            self.final_payoff_ratio(self.final_spot, self.min_spot_observed)
        };
        Money::new(
            (redemption_ratio + self.discounted_coupon_ratio) * self.notional,
            currency,
        )
    }

    #[inline]
    fn value_amount(&self, currency: Currency) -> finstack_quant_core::Result<f64> {
        let redemption_ratio = if let Some(idx) = self.autocalled_at {
            self.payment_df_ratios[idx]
        } else {
            self.final_payoff_ratio(self.final_spot, self.min_spot_observed)
        };
        super::strict_money_amount(
            (redemption_ratio + self.discounted_coupon_ratio) * self.notional,
            currency,
        )
    }

    fn reset(&mut self) {
        self.autocalled_at = None;
        self.next_obs_idx = 0;
        // Restore deterministic seasoned state for every path.
        self.min_spot_observed = self.seed_min_spot;
        self.memory_coupon_balance = self.seed_memory_coupon_balance;
        self.discounted_coupon_ratio = self.seed_discounted_coupon_ratio;
        self.final_spot = 0.0;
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
            payoff.get_final_spot()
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
    fn coarse_step_spanning_multiple_observation_dates_evaluates_all() {
        // A single MC time step jumps past three observation dates. The barrier
        // is breached only at the third date; the autocallable must still
        // evaluate dates 0 and 1 (advancing next_obs_idx past them) and then
        // autocall at index 2 rather than silently skipping the due dates.
        let observation_dates = vec![0.25, 0.5, 0.75, 1.0];
        let barriers = vec![2.0, 2.0, 1.05, 2.0];
        let coupons = vec![0.05, 0.06, 0.07, 0.08];

        let mut payoff = AutocallablePayoff::new(AutocallableParams { observation_dates, autocall_barriers: barriers.clone(), coupon_barriers: barriers, coupons, memory_coupons: false, final_barrier: // memory_coupons
            0.75, final_payoff_type: FinalPayoffType::CapitalProtection {
                floor: 0.9,
                participation_rate: 1.0,
            }, cap_level: 1.2, notional: 100_000.0, initial_spot: 100.0, payment_df_ratios: vec![1.0, 1.0, 1.0, 1.0] })
        .expect("test fixture is well-formed");

        // One coarse step lands at t = 0.75, past observation dates 0, 1 and 2.
        let mut state = PathState::new(1, 0.75);
        state.set(state_keys::SPOT, 106.0); // Above 105 barrier (index 2 only)
        payoff.on_event(&mut state).expect("valid payoff event");

        assert_eq!(
            payoff.autocalled_at,
            Some(2),
            "autocall must fire at the first breached due date even when a step spans several"
        );
        assert_eq!(
            payoff.next_obs_idx, 3,
            "skipped due dates 0 and 1 must be consumed before the breached date"
        );
    }

    #[test]
    fn final_step_consumes_all_remaining_observation_dates() {
        // The final MC step lands at maturity, past every observation date.
        // No barrier is breached, so all dates must be consumed without autocall.
        let observation_dates = vec![0.25, 0.5, 0.75, 1.0];
        let barriers = vec![2.0, 2.0, 2.0, 2.0];
        let coupons = vec![0.05, 0.06, 0.07, 0.08];

        let mut payoff = AutocallablePayoff::new(AutocallableParams { observation_dates, autocall_barriers: barriers.clone(), coupon_barriers: barriers, coupons, memory_coupons: false, final_barrier: // memory_coupons
            0.75, final_payoff_type: FinalPayoffType::CapitalProtection {
                floor: 0.9,
                participation_rate: 1.0,
            }, cap_level: 1.2, notional: 100_000.0, initial_spot: 100.0, payment_df_ratios: vec![1.0, 1.0, 1.0, 1.0] })
        .expect("test fixture is well-formed");

        let mut state = PathState::new(1, 1.0);
        state.set(state_keys::SPOT, 110.0); // Below every 200 barrier
        payoff.on_event(&mut state).expect("valid payoff event");

        assert_eq!(payoff.autocalled_at, None);
        assert_eq!(
            payoff.next_obs_idx, 4,
            "every observation date due at the final step must be consumed"
        );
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

        // One coarse step to t = 0.75 breaches only observation index 2.
        let mut state = PathState::new(1, 0.75);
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

        let mut state = PathState::new(1, 0.75);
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
