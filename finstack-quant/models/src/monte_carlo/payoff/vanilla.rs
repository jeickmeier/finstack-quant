//! Vanilla Monte Carlo payoffs.
//!
//! These payoffs are evaluated against a single terminal spot observed at
//! `maturity_step`. The generic engine reports discounted present values, but
//! each payoff in this module returns an undiscounted
//! [`finstack_quant_core::money::Money`] amount and relies on the caller or engine to
//! apply discounting externally.
//!
//! # Conventions
//!
//! - `strike`, `forward_price`, and observed spots use the same price units.
//! - `notional` and `payout` scale the terminal payoff linearly in those same units.
//! - `maturity_step` refers to the path step index, not calendar days. For a
//!   vanilla payoff to trigger on the terminal simulation point, it should
//!   usually equal `TimeGrid::num_steps()`.

use crate::monte_carlo::traits::PathState;
use crate::monte_carlo::traits::Payoff;
use crate::types::OptionType;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;

fn required_fixing(fixing: Option<f64>) -> finstack_quant_core::Result<f64> {
    fixing.ok_or_else(|| {
        finstack_quant_core::Error::Validation("missing terminal spot observation".into())
    })
}

// `Payoff` for an amount read from the one spot at `maturity_step`. The type's
// `payoff_at` gives the amount, its `event_at` names what happened, and `$money`
// and `$amount` set how strictly the amount is rounded and checked.
macro_rules! terminal_payoff {
    ($payoff:ty, $component:literal, $money:path, $amount:path) => {
        impl Payoff for $payoff {
            observation_methods!($component);

            fn capture(
                &self,
                state: &PathState,
                _currency: Currency,
                path: &mut crate::monte_carlo::traits::PayoffCapture<'_>,
            ) -> finstack_quant_core::Result<()> {
                if path.request().events && state.step == self.maturity_step {
                    let spot = required_fixing(self.terminal_spot)?;
                    super::record_event(path, state, self.event_at(spot), spot)?;
                }
                Ok(())
            }

            fn supports_lrm_greeks(&self) -> bool {
                self.maturity_step > 0
            }

            /// Store the terminal spot.
            ///
            /// # Errors
            ///
            /// Returns an error when the process did not populate a finite `SPOT`
            /// state variable, a wiring bug between process and payoff. A silent
            /// 0.0 would pay the full strike on a put, make a digital put always
            /// pay and settle a forward at ±F × N.
            #[inline]
            fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
                if state.step == self.maturity_step {
                    self.terminal_spot = Some(super::require_finite_state(
                        state.spot(),
                        "SPOT",
                        state.step,
                    )?);
                }
                Ok(())
            }

            fn max_event_step(&self) -> Option<usize> {
                Some(self.maturity_step)
            }

            fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
                $money(
                    self.payoff_at(required_fixing(self.terminal_spot)?),
                    currency,
                )
            }

            #[inline]
            fn value_amount(&self, currency: Currency) -> finstack_quant_core::Result<f64> {
                $amount(
                    self.payoff_at(required_fixing(self.terminal_spot)?),
                    currency,
                )
            }

            fn snapshot(&self, currency: Currency) -> finstack_quant_core::Result<Option<f64>> {
                self.terminal_spot
                    .map(|spot| $amount(self.payoff_at(spot), currency))
                    .transpose()
            }

            #[inline]
            fn reset(&mut self) {
                self.terminal_spot = None;
            }
        }
    };
}

/// European option payoff.
///
/// Pays `max(S_T - K, 0) * notional` for a call and `max(K - S_T, 0) *
/// notional` for a put at `maturity_step`.
///
/// `S_T` is the spot stored in [`PathState`] at the configured maturity step.
#[derive(Debug, Clone)]
pub struct European {
    calendar: Option<std::sync::Arc<[Option<time::Date>]>>,
    /// Call or put payoff
    pub option_type: OptionType,
    /// Strike price
    pub strike: f64,
    /// Notional amount
    pub notional: f64,
    /// Maturity step index
    pub maturity_step: usize,
    /// Terminal spot (accumulated during simulation)
    terminal_spot: Option<f64>,
}

impl European {
    observation_calendar!();

    /// Create a new European payoff.
    ///
    /// # Arguments
    ///
    /// * `option_type` - Call or put payoff.
    /// * `strike` - Strike price in the same units as the simulated spot.
    /// * `notional` - Linear payoff scaling.
    /// * `maturity_step` - Path step index at which the payoff observes `S_T`.
    ///
    /// # Returns
    ///
    /// A payoff that records the spot when `state.step == maturity_step`.
    pub fn new(option_type: OptionType, strike: f64, notional: f64, maturity_step: usize) -> Self {
        Self {
            calendar: None,
            option_type,
            strike,
            notional,
            maturity_step,
            terminal_spot: None,
        }
    }

    fn payoff_at(&self, spot: f64) -> f64 {
        self.option_type.intrinsic(spot, self.strike) * self.notional
    }

    fn event_at(&self, spot: f64) -> &'static str {
        if self.option_type.intrinsic(spot, self.strike) > 0.0 {
            "exercise"
        } else {
            "expire"
        }
    }
}

terminal_payoff!(
    European,
    "option",
    Money::from_model_value,
    super::model_value_amount
);

/// Digital (binary) option payoff.
///
/// Pays a fixed `payout` amount if the terminal spot satisfies the strike test
/// at `maturity_step`.
///
/// # Variants
///
/// - Call: pays if `S_T > K`
/// - Put: pays if `S_T < K`
#[derive(Debug, Clone)]
pub struct Digital {
    calendar: Option<std::sync::Arc<[Option<time::Date>]>>,
    /// Strike price
    pub strike: f64,
    /// Payout amount (if condition met)
    pub payout: f64,
    /// Maturity step index
    pub maturity_step: usize,
    /// Is this a call (true) or put (false)?
    pub is_call: bool,
    /// Terminal spot
    terminal_spot: Option<f64>,
}

impl Digital {
    observation_calendar!();

    /// Create a digital call that pays `payout` when `S_T > strike`.
    pub fn call(strike: f64, payout: f64, maturity_step: usize) -> Self {
        Self {
            calendar: None,
            strike,
            payout,
            maturity_step,
            is_call: true,
            terminal_spot: None,
        }
    }

    /// Create a digital put that pays `payout` when `S_T < strike`.
    pub fn put(strike: f64, payout: f64, maturity_step: usize) -> Self {
        Self {
            calendar: None,
            strike,
            payout,
            maturity_step,
            is_call: false,
            terminal_spot: None,
        }
    }

    fn is_hit(&self, spot: f64) -> bool {
        if self.is_call {
            spot > self.strike
        } else {
            spot < self.strike
        }
    }

    fn payoff_at(&self, spot: f64) -> f64 {
        if self.is_hit(spot) { self.payout } else { 0.0 }
    }

    fn event_at(&self, spot: f64) -> &'static str {
        if self.is_hit(spot) {
            "digital_hit"
        } else {
            "digital_miss"
        }
    }
}

terminal_payoff!(Digital, "digital", Money::new, super::strict_money_amount);

/// Forward contract payoff.
///
/// Pays `(S_T - F) * notional` for a long position and `(F - S_T) * notional`
/// for a short position.
///
/// Unlike an option payoff, this amount can be negative.
#[derive(Debug, Clone)]
pub struct Forward {
    calendar: Option<std::sync::Arc<[Option<time::Date>]>>,
    /// Forward price
    pub forward_price: f64,
    /// Notional amount
    pub notional: f64,
    /// Maturity step index
    pub maturity_step: usize,
    /// Is this a long (true) or short (false) position?
    pub is_long: bool,
    /// Terminal spot
    terminal_spot: Option<f64>,
}

impl Forward {
    observation_calendar!();

    /// Create a long forward position.
    pub fn long(forward_price: f64, notional: f64, maturity_step: usize) -> Self {
        Self {
            calendar: None,
            forward_price,
            notional,
            maturity_step,
            is_long: true,
            terminal_spot: None,
        }
    }

    /// Create a short forward position.
    pub fn short(forward_price: f64, notional: f64, maturity_step: usize) -> Self {
        Self {
            calendar: None,
            forward_price,
            notional,
            maturity_step,
            is_long: false,
            terminal_spot: None,
        }
    }

    fn payoff_at(&self, spot: f64) -> f64 {
        let diff = spot - self.forward_price;
        (if self.is_long { diff } else { -diff }) * self.notional
    }

    fn event_at(&self, _spot: f64) -> &'static str {
        "forward_fixing"
    }
}

terminal_payoff!(
    Forward,
    "forward",
    Money::from_model_value,
    super::model_value_amount
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::traits::StateKey;

    fn create_terminal_state(step: usize, time: f64, spot: f64) -> PathState {
        let mut state = PathState::new(step, time);
        state.set(StateKey::Spot, spot);
        state
    }

    #[test]
    fn test_european_call() {
        let mut call = European::new(OptionType::Call, 100.0, 1.0, 10);

        // Simulate path with terminal spot = 110
        let mut state = create_terminal_state(10, 1.0, 110.0);
        call.on_event(&mut state).expect("valid payoff event");
        assert_eq!(call.terminal_spot, Some(110.0));

        let value = call.value(Currency::USD).expect("valid payoff");
        assert_eq!(value.amount(), 10.0); // max(110 - 100, 0)
        assert_eq!(value.currency(), Currency::USD);

        call.reset();
        assert_eq!(call.terminal_spot, None);
    }

    #[test]
    fn test_european_call_otm() {
        let mut call = European::new(OptionType::Call, 100.0, 1.0, 10);

        // Out of the money
        let mut state = create_terminal_state(10, 1.0, 90.0);
        call.on_event(&mut state).expect("valid payoff event");

        let value = call.value(Currency::USD).expect("valid payoff");
        assert_eq!(value.amount(), 0.0); // max(90 - 100, 0) = 0
    }

    #[test]
    fn test_european_put() {
        let mut put = European::new(OptionType::Put, 100.0, 1.0, 10);

        // In the money
        let mut state = create_terminal_state(10, 1.0, 90.0);
        put.on_event(&mut state).expect("valid payoff event");

        let value = put.value(Currency::USD).expect("valid payoff");
        assert_eq!(value.amount(), 10.0); // max(100 - 90, 0)
    }

    #[test]
    fn test_digital_call() {
        let mut digital = Digital::call(100.0, 50.0, 10);

        // Above strike
        let mut state = create_terminal_state(10, 1.0, 110.0);
        digital.on_event(&mut state).expect("valid payoff event");

        let value = digital.value(Currency::USD).expect("valid payoff");
        assert_eq!(value.amount(), 50.0);

        // Reset and test below strike
        digital.reset();
        let mut state2 = create_terminal_state(10, 1.0, 90.0);
        digital.on_event(&mut state2).expect("valid payoff event");

        let value2 = digital.value(Currency::USD).expect("valid payoff");
        assert_eq!(value2.amount(), 0.0);
    }

    #[test]
    fn test_digital_put() {
        let mut digital = Digital::put(100.0, 50.0, 10);

        // Below strike
        let mut state = create_terminal_state(10, 1.0, 90.0);
        digital.on_event(&mut state).expect("valid payoff event");

        let value = digital.value(Currency::USD).expect("valid payoff");
        assert_eq!(value.amount(), 50.0);
    }

    #[test]
    fn test_forward_long() {
        let mut forward = Forward::long(100.0, 1.0, 10);

        // Spot above forward price
        let mut state = create_terminal_state(10, 1.0, 110.0);
        forward.on_event(&mut state).expect("valid payoff event");

        let value = forward.value(Currency::USD).expect("valid payoff");
        assert_eq!(value.amount(), 10.0); // 110 - 100
    }

    #[test]
    fn test_forward_short() {
        let mut forward = Forward::short(100.0, 1.0, 10);

        // Spot above forward price (loss for short)
        let mut state = create_terminal_state(10, 1.0, 110.0);
        forward.on_event(&mut state).expect("valid payoff event");

        let value = forward.value(Currency::USD).expect("valid payoff");
        assert_eq!(value.amount(), -10.0); // -(110 - 100)
    }

    #[test]
    fn missing_terminal_fixing_cannot_settle_as_zero_spot() {
        fn check(mut payoff: impl Payoff) {
            assert!(payoff.value(Currency::USD).is_err());
            assert!(payoff.value_amount(Currency::USD).is_err());
            assert_eq!(payoff.snapshot(Currency::USD).unwrap(), None);
            payoff
                .on_event(&mut create_terminal_state(1, 0.1, 0.0))
                .unwrap();
            assert_eq!(payoff.snapshot(Currency::USD).unwrap(), Some(100.0));
            assert_eq!(payoff.value(Currency::USD).unwrap().amount(), 100.0);
            payoff.reset();
            assert!(payoff.value(Currency::USD).is_err());
        }
        check(European::new(OptionType::Put, 100.0, 1.0, 1));
        check(Digital::put(100.0, 100.0, 1));
        check(Forward::short(100.0, 1.0, 1));
    }

    #[test]
    fn test_notional_scaling() {
        let mut call = European::new(OptionType::Call, 100.0, 10.0, 10);

        let mut state = create_terminal_state(10, 1.0, 110.0);
        call.on_event(&mut state).expect("valid payoff event");

        let value = call.value(Currency::USD).expect("valid payoff");
        assert_eq!(value.amount(), 100.0);
        assert_eq!(call.value_amount(Currency::USD).unwrap(), 100.);
        assert_eq!(call.snapshot(Currency::USD).unwrap(), Some(100.));
    }
}
