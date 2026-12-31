//! Vanilla Monte Carlo payoffs.
//!
//! These payoffs are evaluated against a single terminal fixing observed at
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

use crate::monte_carlo::traits::Payoff;
use crate::monte_carlo::traits::{PathState, StateKey};
use crate::types::OptionType;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Result, validation::validate_f64_finite};

// Widen the difference before applying quantity when opposite-signed levels
// overflow. A nonzero intrinsic may not silently disappear in the product.
pub(super) fn signed_difference(left: f64, right: f64, quantity: f64) -> Result<f64> {
    if left.partial_cmp(&right) == Some(std::cmp::Ordering::Equal) || quantity == 0.0 {
        return Ok(0.0);
    }
    let gap = left - right;
    let value = if gap.is_finite() {
        gap * quantity
    } else {
        (0.5 * left - 0.5 * right) * (2.0 * quantity)
    };
    if !value.is_finite() || value == 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "terminal payoff outside numeric range".into(),
        ));
    }
    Ok(value)
}

fn required_fixing(fixing: Option<f64>) -> finstack_quant_core::Result<f64> {
    fixing.ok_or_else(|| {
        finstack_quant_core::Error::Validation("missing terminal observation".into())
    })
}

// `Payoff` for an amount read from the one spot at `maturity_step`. The type's
// `settle` gives the cash amount and `event_at` names what happened.
macro_rules! terminal_payoff {
    ($payoff:ty, $component:literal, $observable:expr $(, $cash:ident)?) => {
        impl Payoff for $payoff {
            observation_methods!($component);

            $(
                fn validate_settlement(&self, currency: Currency, _discount_factor: f64) -> Result<()> {
                    super::check_currency(self.$cash, currency)
                }
            )?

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
                self.maturity_step > 0 && ($observable)(self) == StateKey::Spot
            }

            /// Store the terminal fixing.
            ///
            /// # Errors
            ///
            /// Returns an error when the process did not populate the requested finite
            /// state variable, a wiring bug between process and payoff. A silent
            /// 0.0 would pay the full strike on a put, make a digital put always
            /// pay and settle a forward at ±F × N.
            #[inline]
            fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
                if state.step == self.maturity_step {
                    if self.terminal_spot.is_some() {
                        return Err(finstack_quant_core::Error::Validation(
                            "repeated terminal observation".into(),
                        ));
                    }
                    let key = ($observable)(self);
                    self.terminal_spot = Some(super::require_finite_state(
                        state.get(key),
                        match key {
                            StateKey::ShortRate => "SHORT_RATE",
                            StateKey::Utilization => "UTILIZATION",
                            _ => "SPOT",
                        },
                        state.step,
                    )?);
                }
                Ok(())
            }

            fn max_event_step(&self) -> Option<usize> {
                Some(self.maturity_step)
            }

            fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
                self.settle(required_fixing(self.terminal_spot)?, currency)
            }

            #[inline]
            fn value_amount(&self, currency: Currency) -> finstack_quant_core::Result<f64> {
                self.amount(required_fixing(self.terminal_spot)?, currency)
            }

            fn snapshot(&self, currency: Currency) -> finstack_quant_core::Result<Option<f64>> {
                self.terminal_spot
                    .map(|spot| self.amount(spot, currency))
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
/// `S_T` is spot, a short rate or a drawn fraction, selected at construction.
#[derive(Debug, Clone)]
pub struct European {
    observable: StateKey,
    calendar: Option<std::sync::Arc<[Option<time::Date>]>>,
    /// Call or put payoff
    option_type: OptionType,
    /// Strike price
    strike: f64,
    /// Notional amount
    notional: f64,
    /// Maturity step index
    maturity_step: usize,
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
    pub fn new(
        option_type: OptionType,
        strike: f64,
        notional: f64,
        maturity_step: usize,
    ) -> Result<Self> {
        validate_f64_finite(strike, "European strike")?;
        validate_f64_finite(notional, "European quantity")?;
        Ok(Self {
            observable: StateKey::Spot,
            calendar: None,
            option_type,
            strike,
            notional,
            maturity_step,
            terminal_spot: None,
        })
    }

    /// Observe a terminal drawn fraction and pay its undiscounted intrinsic.
    ///
    /// # Arguments
    ///
    /// * `option_type` - Call for utilization above the strike, put for utilization below.
    /// * `strike` - Finite strike expressed as a decimal drawn fraction.
    /// * `notional` - Finite signed cash amount per unit drawn fraction.
    /// * `maturity_step` - Grid index at which to observe utilization.
    pub fn on_utilization(
        option_type: OptionType,
        strike: f64,
        notional: f64,
        maturity_step: usize,
    ) -> Result<Self> {
        Ok(Self {
            observable: StateKey::Utilization,
            ..Self::new(option_type, strike, notional, maturity_step)?
        })
    }

    /// Observe a signed terminal short rate and pay its undiscounted intrinsic.
    ///
    /// This payoff does not integrate the rate or provide a bank account.
    ///
    /// # Arguments
    ///
    /// * `option_type` - Call for a rate above the strike, put for a rate below.
    /// * `strike` - Finite signed decimal rate on the process clock.
    /// * `notional` - Finite signed cash amount per unit decimal rate.
    /// * `maturity_step` - Grid index at which to observe the short rate.
    pub fn on_short_rate(
        option_type: OptionType,
        strike: f64,
        notional: f64,
        maturity_step: usize,
    ) -> Result<Self> {
        Ok(Self {
            observable: StateKey::ShortRate,
            ..Self::new(option_type, strike, notional, maturity_step)?
        })
    }

    fn settle(&self, spot: f64, currency: Currency) -> Result<Money> {
        Money::from_model_value(
            option_amount(self.option_type, spot, self.strike, self.notional)?,
            currency,
        )
    }

    fn amount(&self, spot: f64, currency: Currency) -> Result<f64> {
        super::model_value_amount(
            option_amount(self.option_type, spot, self.strike, self.notional)?,
            currency,
        )
    }

    fn event_at(&self, spot: f64) -> &'static str {
        if self.option_type.intrinsic(spot, self.strike) > 0.0 {
            "exercise"
        } else {
            "expire"
        }
    }
}

terminal_payoff!(European, "option", |p: &European| p.observable);

pub(super) fn option_amount(
    kind: OptionType,
    spot: f64,
    strike: f64,
    quantity: f64,
) -> Result<f64> {
    match kind {
        OptionType::Call if spot > strike => signed_difference(spot, strike, quantity),
        OptionType::Put if spot < strike => signed_difference(strike, spot, quantity),
        _ => Ok(0.0),
    }
}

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
    strike: f64,
    /// Payout amount (if condition met)
    payout: Money,
    /// Maturity step index
    maturity_step: usize,
    /// Is this a call (true) or put (false)?
    is_call: bool,
    /// Terminal spot
    terminal_spot: Option<f64>,
}

impl Digital {
    observation_calendar!();

    /// Create a digital call that pays `payout` when `S_T > strike`.
    ///
    /// # Arguments
    ///
    /// * `strike` - Finite trigger level in spot units, with equality a miss.
    /// * `payout` - Signed fixed cash in the run currency.
    /// * `maturity_step` - Zero-based index of the sole spot fixing.
    pub fn call(strike: f64, payout: Money, maturity_step: usize) -> Result<Self> {
        validate_f64_finite(strike, "digital strike")?;
        Ok(Self {
            calendar: None,
            strike,
            payout,
            maturity_step,
            is_call: true,
            terminal_spot: None,
        })
    }

    /// Create a digital put that pays `payout` when `S_T < strike`.
    ///
    /// # Arguments
    ///
    /// * `strike` - Finite trigger level in spot units, with equality a miss.
    /// * `payout` - Signed fixed cash in the run currency.
    /// * `maturity_step` - Zero-based index of the sole spot fixing.
    pub fn put(strike: f64, payout: Money, maturity_step: usize) -> Result<Self> {
        Ok(Self {
            is_call: false,
            ..Self::call(strike, payout, maturity_step)?
        })
    }

    fn is_hit(&self, spot: f64) -> bool {
        if self.is_call {
            spot > self.strike
        } else {
            spot < self.strike
        }
    }

    fn settle(&self, spot: f64, currency: Currency) -> Result<Money> {
        if self.payout.currency() != currency {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: currency,
                actual: self.payout.currency(),
            });
        }
        Ok(if self.is_hit(spot) {
            self.payout
        } else {
            Money::zero(currency)
        })
    }

    fn amount(&self, spot: f64, currency: Currency) -> Result<f64> {
        Ok(self.settle(spot, currency)?.amount())
    }

    fn event_at(&self, spot: f64) -> &'static str {
        if self.is_hit(spot) {
            "digital_hit"
        } else {
            "digital_miss"
        }
    }
}

terminal_payoff!(Digital, "digital", |_: &Digital| StateKey::Spot, payout);

/// Forward contract payoff.
///
/// Pays `(S_T - F) * notional` for a signed position.
///
/// Unlike an option payoff, this amount can be negative.
#[derive(Debug, Clone)]
pub struct Forward {
    calendar: Option<std::sync::Arc<[Option<time::Date>]>>,
    /// Forward price
    forward_price: f64,
    /// Notional amount
    notional: f64,
    /// Maturity step index
    maturity_step: usize,
    /// Terminal spot
    terminal_spot: Option<f64>,
}

impl Forward {
    observation_calendar!();

    /// Create a cash-settled forward position.
    ///
    /// # Arguments
    ///
    /// * `forward_price` - Finite delivery level in spot units.
    /// * `notional` - Signed quantity, positive for long and negative for short.
    /// * `maturity_step` - Zero-based index of the sole spot fixing.
    pub fn new(forward_price: f64, notional: f64, maturity_step: usize) -> Result<Self> {
        validate_f64_finite(forward_price, "delivery price")?;
        validate_f64_finite(notional, "forward quantity")?;
        Ok(Self {
            calendar: None,
            forward_price,
            notional,
            maturity_step,
            terminal_spot: None,
        })
    }

    fn settle(&self, spot: f64, currency: Currency) -> Result<Money> {
        Money::from_model_value(
            signed_difference(spot, self.forward_price, self.notional)?,
            currency,
        )
    }

    fn amount(&self, spot: f64, currency: Currency) -> Result<f64> {
        super::model_value_amount(
            signed_difference(spot, self.forward_price, self.notional)?,
            currency,
        )
    }

    fn event_at(&self, _spot: f64) -> &'static str {
        "forward_fixing"
    }
}

terminal_payoff!(Forward, "forward", |_: &Forward| StateKey::Spot);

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
    fn signed_terminal_cash_and_strict_digital_ties() {
        // Independent cases in decision 17.
        let cash = Money::from_decimal_str("-9007199254740993", Currency::USD).unwrap();
        let mut call = European::new(OptionType::Call, -10.0, -2.0, 1).unwrap();
        let mut forward = Forward::new(-10.0, -2.0, 1).unwrap();
        let mut state = create_terminal_state(1, 1.0, -5.0);
        call.on_event(&mut state).unwrap();
        forward.on_event(&mut state).unwrap();
        assert_eq!(call.value_amount(Currency::USD).unwrap(), -10.0);
        assert_eq!(forward.value_amount(Currency::USD).unwrap(), -10.0);
        for mut digital in [
            Digital::call(-10.0, cash, 1).unwrap(),
            Digital::put(-10.0, cash, 1).unwrap(),
        ] {
            digital
                .on_event(&mut create_terminal_state(1, 1.0, -10.0))
                .unwrap();
            assert!(digital.on_event(&mut state).is_err());
            assert_eq!(
                digital.value(Currency::USD).unwrap(),
                Money::zero(Currency::USD)
            );
            assert!(digital.value(Currency::EUR).is_err());
        }
        let mut signed = Digital::call(-10.0, cash, 1).unwrap();
        signed.on_event(&mut state).unwrap();
        assert_eq!(signed.value(Currency::USD).unwrap(), cash);
        assert!(Digital::put(f64::NAN, cash, 1).is_err());
        assert!(European::new(OptionType::Put, 10.0, f64::INFINITY, 1).is_err());
    }

    #[test]
    fn widened_difference_survives_quantity_scaling() {
        let mut call = European::new(OptionType::Call, -1.2e308, 1e-300, 1).unwrap();
        call.on_event(&mut create_terminal_state(1, 1.0, 1.2e308))
            .unwrap();
        assert!((call.value_amount(Currency::USD).unwrap() - 2.4e8).abs() < 1e-6);
    }

    #[test]
    fn test_european_call() {
        let mut call = European::new(OptionType::Call, 100.0, 1.0, 10).expect("valid payoff");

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
        let mut call = European::new(OptionType::Call, 100.0, 1.0, 10).expect("valid payoff");

        // Out of the money
        let mut state = create_terminal_state(10, 1.0, 90.0);
        call.on_event(&mut state).expect("valid payoff event");

        let value = call.value(Currency::USD).expect("valid payoff");
        assert_eq!(value.amount(), 0.0); // max(90 - 100, 0) = 0
    }

    #[test]
    fn test_european_put() {
        let mut put = European::new(OptionType::Put, 100.0, 1.0, 10).expect("valid payoff");

        // In the money
        let mut state = create_terminal_state(10, 1.0, 90.0);
        put.on_event(&mut state).expect("valid payoff event");

        let value = put.value(Currency::USD).expect("valid payoff");
        assert_eq!(value.amount(), 10.0); // max(100 - 90, 0)
    }

    #[test]
    fn test_digital_call() {
        let mut digital =
            Digital::call(100.0, Money::new(50.0, Currency::USD).unwrap(), 10).unwrap();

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
        let mut digital =
            Digital::put(100.0, Money::new(50.0, Currency::USD).unwrap(), 10).unwrap();

        // Below strike
        let mut state = create_terminal_state(10, 1.0, 90.0);
        digital.on_event(&mut state).expect("valid payoff event");

        let value = digital.value(Currency::USD).expect("valid payoff");
        assert_eq!(value.amount(), 50.0);
    }

    #[test]
    fn test_forward_long() {
        let mut forward = Forward::new(100.0, 1.0, 10).expect("valid payoff");

        // Spot above forward price
        let mut state = create_terminal_state(10, 1.0, 110.0);
        forward.on_event(&mut state).expect("valid payoff event");

        let value = forward.value(Currency::USD).expect("valid payoff");
        assert_eq!(value.amount(), 10.0); // 110 - 100
    }

    #[test]
    fn test_forward_short() {
        let mut forward = Forward::new(100.0, -1.0, 10).expect("valid payoff");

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
        check(European::new(OptionType::Put, 100.0, 1.0, 1).expect("valid payoff"));
        check(Digital::put(100.0, Money::new(100.0, Currency::USD).unwrap(), 1).unwrap());
        check(Forward::new(100.0, -1.0, 1).expect("valid payoff"));
    }

    #[test]
    fn test_notional_scaling() {
        let mut call = European::new(OptionType::Call, 100.0, 10.0, 10).expect("valid payoff");

        let mut state = create_terminal_state(10, 1.0, 110.0);
        call.on_event(&mut state).expect("valid payoff event");

        let value = call.value(Currency::USD).expect("valid payoff");
        assert_eq!(value.amount(), 100.0);
        assert_eq!(call.value_amount(Currency::USD).unwrap(), 100.);
        assert_eq!(call.snapshot(Currency::USD).unwrap(), Some(100.));
    }
}
