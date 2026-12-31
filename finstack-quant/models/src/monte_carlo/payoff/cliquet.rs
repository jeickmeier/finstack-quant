//! Cliquet option payoffs for Monte Carlo pricing.
//!
//! Cliquet options have periodic resets where the strike is reset to the current
//! spot at reset dates, effectively creating a series of forward-starting options.

use crate::monte_carlo::traits::PathState;
use crate::monte_carlo::traits::Payoff;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::{
    Error, Result,
    math::{scaled::ScaledFloat, stable_positive_log_ratio, stats::exact::rational},
};

/// Cliquet payoff aggregation type.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CliquetPayoffType {
    /// Additive: Sum of period returns
    Additive,
    /// Multiplicative: Product of (1 + period returns) - 1
    Multiplicative,
}

/// Contract terms of a [`CliquetCallPayoff`], consumed by
/// [`CliquetCallPayoff::new`].
#[derive(Debug, Clone)]
pub struct CliquetCallParams {
    /// Period-end observation times in years, strictly increasing and
    /// strictly positive. Period 1 runs from the contract start to
    /// `reset_dates[0]` and is anchored to `initial_spot`; a t=0 strike-set
    /// reset is NOT a period observation and must be excluded.
    pub reset_dates: Vec<f64>,
    /// Maximum return per period as a decimal (e.g. `0.05`); at least `local_floor`.
    pub local_cap: f64,
    /// Minimum return per period as a decimal (e.g. `0.0`).
    pub local_floor: f64,
    /// Maximum total return as a decimal (e.g. `0.20`); at least `global_floor`.
    pub global_cap: f64,
    /// Minimum total return as a decimal (e.g. `0.0`).
    pub global_floor: f64,
    /// Notional amount in payoff currency units.
    pub notional: Money,
    /// Initial spot price `S_0`.
    pub initial_spot: f64,
    /// Additive or multiplicative aggregation of the period returns.
    pub payoff_type: CliquetPayoffType,
}

/// Cliquet call option payoff.
///
/// A cliquet option accumulates returns over multiple periods with periodic resets.
/// At each reset date, the strike is reset to the current spot, and returns
/// are accumulated subject to local and global caps/floors.
///
/// # Payoff Structure
///
/// Period Return R_i = S_i / S_{i-1} - 1
/// Capped/Floored R_i^* = min(max(R_i, local_floor), local_cap)
/// Global Return G = min(max(Σ R_i^*, global_floor), global_cap)
///
/// Total Payoff = Notional × G
///
/// where:
/// - S_i is spot at reset date i
/// - local_cap/local_floor are limits per period
/// - global_cap/global_floor are limits on total return
/// - the global floor is nonnegative.
#[derive(Debug, Clone)]
pub struct CliquetCallPayoff {
    calendar: Option<std::sync::Arc<[Option<time::Date>]>>,
    /// Reset dates (time in years, must be sorted)
    reset_dates: Vec<f64>,
    /// Local cap per period (e.g., 0.05 for 5% max per period)
    local_cap: f64,
    /// Local floor per period (e.g., 0.0 for 0% min per period)
    local_floor: f64,
    /// Global cap on total return (e.g., 0.20 for 20% max total)
    global_cap: f64,
    /// Global floor on total return (e.g., 0.0 for 0% min total)
    global_floor: f64,
    /// Notional amount
    notional: Money,
    payoff_type: CliquetPayoffType,
    next: usize,
    history: LockedReturns,
    locked: LockedReturns,
}

#[derive(Debug, Clone, Copy)]
struct LockedReturns {
    anchor: f64,
    span_start: f64,
    total: super::accumulator::ScaledAccumulator,
    zero_growth: bool,
    last_return: f64,
}

impl LockedReturns {
    fn add(&mut self, value: f64) {
        self.total.add(ScaledFloat::new(value));
    }
}

/// The subtraction and division can each round. Resolve the contractual
/// inequality exactly whenever their rounding intervals can meet a bound.
fn compare_return(spot: f64, anchor: f64, raw: f64, bound: f64) -> Result<std::cmp::Ordering> {
    if raw.next_up().next_up() < bound {
        return Ok(std::cmp::Ordering::Less);
    }
    if raw.next_down().next_down() > bound {
        return Ok(std::cmp::Ordering::Greater);
    }
    if bound == 0.0 {
        return Ok(spot.total_cmp(&anchor));
    }
    if bound.to_bits() == (-1.0_f64).to_bits() {
        return Ok(std::cmp::Ordering::Greater);
    }
    let a = rational(anchor)?;
    Ok((rational(spot)? - &a).cmp(&(a * rational(bound)?)))
}

impl CliquetCallPayoff {
    observation_calendar!();

    /// Create a new cliquet call payoff.
    ///
    /// # Arguments
    ///
    /// * `params` - Reset schedule, local and global caps and floors,
    ///   notional, initial spot and aggregation type; see
    ///   [`CliquetCallParams`].
    ///
    /// # Errors
    ///
    /// Requires a nonempty, strictly increasing sequence of finite positive
    /// model times and each cap at or above its floor.
    pub fn new(params: CliquetCallParams) -> finstack_quant_core::Result<Self> {
        Self::with_history(params, &[])
    }

    /// Replay the observed prefix and prepare the remaining simulation.
    ///
    /// # Arguments
    ///
    /// * `params` - Contractual terms, original strike-set anchor and future
    ///   period ends only. Future periods may be empty for fixed cash.
    /// * `history` - Positive contractual period-end levels from inception,
    ///   in order, excluding the strike-setting observation.
    pub fn with_history(params: CliquetCallParams, history: &[f64]) -> Result<Self> {
        let CliquetCallParams {
            reset_dates,
            local_cap,
            local_floor,
            global_cap,
            global_floor,
            notional,
            initial_spot,
            payoff_type,
        } = params;
        if (history.is_empty() && reset_dates.is_empty())
            || reset_dates.iter().any(|t| !t.is_finite() || *t <= 0.0)
            || reset_dates.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return Err(Error::Validation(
                "cliquet needs at least one period and strictly increasing positive live times"
                    .into(),
            ));
        }
        if !initial_spot.is_finite()
            || initial_spot <= 0.0
            || ![local_floor, local_cap, global_floor, global_cap]
                .iter()
                .all(|x| x.is_finite())
            || local_floor < -1.0
            || local_floor > local_cap
            || global_floor < 0.0
            || global_floor > global_cap
        {
            return Err(Error::Validation(
                "invalid cliquet anchor or return limits".into(),
            ));
        }
        let initial = LockedReturns {
            anchor: initial_spot,
            span_start: initial_spot,
            total: super::accumulator::ScaledAccumulator::default(),
            zero_growth: false,
            last_return: 0.0,
        };
        let mut payoff = Self {
            calendar: None,
            reset_dates,
            local_cap,
            local_floor,
            global_cap,
            global_floor,
            notional,
            payoff_type,
            history: initial,
            locked: initial,
            next: 0,
        };
        for &level in history {
            payoff.lock(level)?;
        }
        payoff.history = payoff.locked;
        Ok(payoff)
    }

    fn lock(&mut self, spot: f64) -> Result<()> {
        if !spot.is_finite() || spot <= 0.0 {
            return Err(Error::Validation(
                "cliquet fixing must be finite and positive".into(),
            ));
        }
        let mut state = self.locked;
        let raw = (spot - state.anchor) / state.anchor;
        let clipped = if compare_return(spot, state.anchor, raw, self.local_floor)?.is_lt() {
            Some(self.local_floor)
        } else if compare_return(spot, state.anchor, raw, self.local_cap)?.is_gt() {
            Some(self.local_cap)
        } else {
            None
        };
        let locked = clipped.unwrap_or(raw);
        match self.payoff_type {
            CliquetPayoffType::Additive => state.add(locked),
            CliquetPayoffType::Multiplicative if !state.zero_growth => {
                // Unclipped consecutive ratios telescope. Close the span only
                // at a clipped return or completion, preserving even a gross
                // factor so small its simple return rounds to -1.
                if clipped.is_some() {
                    if locked.to_bits() == (-1.0_f64).to_bits() {
                        state.zero_growth = true;
                    } else {
                        state.add(stable_positive_log_ratio(state.anchor, state.span_start)?);
                        state.add(locked.ln_1p());
                    }
                    state.span_start = spot;
                }
            }
            CliquetPayoffType::Multiplicative => {}
        }
        state.anchor = spot;
        state.last_return = locked;
        self.locked = state;
        Ok(())
    }

    fn compute_return(&self) -> Result<f64> {
        if self.next != self.reset_dates.len() {
            return Err(Error::Validation("missing cliquet reset".into()));
        }
        let mut state = self.locked;
        let result = match self.payoff_type {
            CliquetPayoffType::Additive => {
                let total = state.total.sum();
                if total
                    .add_scaled(ScaledFloat::new(-self.global_cap))
                    .significand()
                    >= 0.0
                {
                    return Ok(self.global_cap);
                }
                total.checked_value()?
            }
            CliquetPayoffType::Multiplicative if self.locked.zero_growth => -1.0,
            CliquetPayoffType::Multiplicative => {
                state.add(stable_positive_log_ratio(
                    self.locked.anchor,
                    self.locked.span_start,
                )?);
                let log_growth = state.total.sum().checked_value()?;
                if log_growth >= self.global_cap.ln_1p() {
                    return Ok(self.global_cap);
                }
                log_growth.exp_m1()
            }
        };
        Ok(result.clamp(self.global_floor, self.global_cap))
    }
}

impl Payoff for CliquetCallPayoff {
    observation_methods!("cliquet");

    fn validate_settlement(&self, currency: Currency, _discount_factor: f64) -> Result<()> {
        super::check_currency(self.notional, currency)
    }

    fn capture(
        &self,
        state: &PathState,
        _currency: Currency,
        path: &mut crate::monte_carlo::traits::PayoffCapture<'_>,
    ) -> Result<()> {
        if path.request().events
            && self.next > 0
            && self.reset_dates[self.next - 1].to_bits() == state.time.to_bits()
        {
            super::record_event(path, state, "cliquet_reset", self.locked.last_return)?;
        }
        Ok(())
    }

    fn event_times(&self) -> &[f64] {
        &self.reset_dates
    }

    fn on_event(&mut self, state: &mut PathState) -> Result<()> {
        if super::event_due(&self.reset_dates, self.next, state.time)? {
            self.lock(super::require_finite_state(
                state.spot(),
                "SPOT",
                state.step,
            )?)?;
            self.next += 1;
        }
        Ok(())
    }

    fn value(&self, currency: Currency) -> Result<Money> {
        if self.notional.currency() != currency {
            return Err(Error::CurrencyMismatch {
                expected: currency,
                actual: self.notional.currency(),
            });
        }
        self.notional.checked_mul_f64(self.compute_return()?)
    }

    fn snapshot(&self, currency: Currency) -> Result<Option<f64>> {
        if self.next == self.reset_dates.len() {
            return self.value_amount(currency).map(Some);
        }
        Ok(None)
    }

    fn reset(&mut self) {
        self.next = 0;
        self.locked = self.history;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn observe(payoff: &mut CliquetCallPayoff, spots: &[f64]) {
        assert_eq!(payoff.reset_dates.len(), spots.len());
        for (index, &spot) in spots.iter().enumerate() {
            let mut state = PathState::new(index + 1, payoff.reset_dates[index]);
            state.set(crate::monte_carlo::traits::StateKey::Spot, spot);
            payoff.on_event(&mut state).unwrap();
        }
    }

    #[test]
    fn replay_and_live_share_the_contractual_anchor() {
        // Decision 21, 100 -> 120 -> 114. The first return caps at 10%.
        for (payoff_type, expected) in [
            (CliquetPayoffType::Additive, 50.0),
            (CliquetPayoffType::Multiplicative, 45.0),
        ] {
            let mut terms = CliquetCallParams {
                reset_dates: vec![0.5],
                local_cap: 0.1,
                local_floor: -0.1,
                global_cap: 0.2,
                global_floor: 0.0,
                notional: Money::from((1000_i64, Currency::USD)),
                initial_spot: 100.0,
                payoff_type,
            };
            let mut remaining = CliquetCallPayoff::with_history(terms.clone(), &[120.0]).unwrap();
            for _ in 0..2 {
                observe(&mut remaining, &[114.0]);
                assert!((remaining.value_amount(Currency::USD).unwrap() - expected).abs() < 1e-12);
                remaining.reset();
            }
            terms.reset_dates.clear();
            let known = CliquetCallPayoff::with_history(terms, &[120.0, 114.0]).unwrap();
            assert!((known.value_amount(Currency::USD).unwrap() - expected).abs() < 1e-12);
        }
    }

    #[test]
    fn additive_return_clamps_after_an_oversized_sum() {
        // Two 1e308 gains and one unit loss exceed the 200% global cap.
        // The signed USD 100 short pays the capped amount.
        let payoff = CliquetCallPayoff::with_history(
            CliquetCallParams {
                reset_dates: vec![],
                local_cap: 1e308,
                local_floor: -1.0,
                global_cap: 2.0,
                global_floor: 0.0,
                notional: Money::from((-100_i64, Currency::USD)),
                initial_spot: 1.0,
                payoff_type: CliquetPayoffType::Additive,
            },
            &[1e308, 1.0, 1e308],
        )
        .unwrap();
        assert_eq!(payoff.value_amount(Currency::USD).unwrap(), -200.);
    }

    #[test]
    fn positive_gross_return_survives_a_simple_return_rounded_to_minus_one() {
        // Decision 21. 1 -> 2^-60 -> 2, no clipping.
        let payoff = CliquetCallPayoff::with_history(
            CliquetCallParams {
                reset_dates: vec![],
                local_cap: f64::from_bits(0x43c0_0000_0000_0000), // exactly 2^61
                local_floor: -1.0,
                global_cap: 2.0,
                global_floor: 0.0,
                notional: Money::from((1_i64, Currency::USD)),
                initial_spot: 1.0,
                payoff_type: CliquetPayoffType::Multiplicative,
            },
            &[8.673617379884035e-19, 2.0],
        )
        .unwrap();
        assert_eq!(payoff.value_amount(Currency::USD).unwrap(), 1.0);
    }

    #[test]
    fn test_cliquet_creation() {
        let reset_dates = vec![0.25, 0.5, 0.75, 1.0];
        let cliquet = CliquetCallPayoff::new(CliquetCallParams {
            reset_dates,
            local_cap: 0.10,
            local_floor: 0.0,
            global_cap: 0.30,
            global_floor: 0.0,
            notional: Money::from((100_000_i64, Currency::USD)),
            initial_spot: 100.0,
            payoff_type: CliquetPayoffType::Additive,
        })
        .expect("test fixture is well-formed");

        assert_eq!(cliquet.reset_dates.len(), 4);
        assert_eq!(cliquet.local_cap, 0.10);
        assert_eq!(cliquet.local_floor, 0.0);
        assert_eq!(cliquet.global_cap, 0.30);
        assert_eq!(cliquet.global_floor, 0.0);
    }

    #[test]
    fn test_cliquet_compute_return() {
        let reset_dates = vec![0.25, 0.5];
        let mut cliquet = CliquetCallPayoff::new(CliquetCallParams {
            reset_dates,
            local_cap: 0.10,
            local_floor: 0.0,
            global_cap: 0.30,
            global_floor: 0.0,
            notional: Money::from((1_i64, Currency::USD)),
            initial_spot: 100.0,
            payoff_type: CliquetPayoffType::Additive,
        })
        .expect("test fixture is well-formed");

        // Simulate resets: 100 -> 110 -> 115
        observe(&mut cliquet, &[110.0, 115.0]);

        let return_val = cliquet.compute_return().unwrap();
        // Period 1: min(max(110/100 - 1, 0), 0.10) = min(0.10, 0.10) = 0.10
        // Period 2: min(max(115/110 - 1, 0), 0.10) = min(0.0454545..., 0.10) = 0.0454545...
        // Total: 0.10 + 0.0454545... = 0.1454545...
        assert!((return_val - 0.14545454545454542).abs() < 1e-10);
    }

    #[test]
    fn test_cliquet_local_cap_floor() {
        let reset_dates = vec![0.25, 0.5];
        let mut cliquet = CliquetCallPayoff::new(CliquetCallParams {
            reset_dates,
            local_cap: 0.10,
            local_floor: -0.05,
            global_cap: 0.30,
            global_floor: 0.0,
            notional: Money::from((1_i64, Currency::USD)),
            initial_spot: 100.0,
            payoff_type: CliquetPayoffType::Additive,
        })
        .expect("test fixture is well-formed");

        // Simulate: 100 -> 150 (hit cap) -> 100 (drop 33%, hit floor)
        observe(&mut cliquet, &[150.0, 100.0]);

        let return_val = cliquet.compute_return().unwrap();
        // Period 1: 150/100 - 1 = 0.50 -> capped at 0.10
        // Period 2: 100/150 - 1 = -0.333... -> floored at -0.05
        // Total: 0.10 - 0.05 = 0.05
        assert!((return_val - 0.05).abs() < 1e-10);
    }

    #[test]
    fn test_cliquet_global_cap() {
        let reset_dates = vec![0.25, 0.5, 0.75, 1.0];
        let mut cliquet = CliquetCallPayoff::new(CliquetCallParams {
            reset_dates,
            local_cap: 0.10,
            local_floor: 0.0,
            global_cap: 0.30,
            global_floor: 0.0,
            notional: Money::from((1_i64, Currency::USD)),
            initial_spot: 100.0,
            payoff_type: CliquetPayoffType::Additive,
        })
        .expect("test fixture is well-formed");

        // Simulate 4 periods each hitting local cap: 4 * 10% = 40%, but capped at 30%
        observe(&mut cliquet, &[110.0, 121.0, 133.1, 146.41]);

        let return_val = cliquet.compute_return().unwrap();
        // Total uncapped: 0.10 + 0.10 + 0.10 + 0.10 = 0.40
        // But global cap: min(0.40, 0.30) = 0.30
        assert!((return_val - 0.30).abs() < 1e-10);
    }

    #[test]
    fn skipped_reset_is_not_replaced_with_a_later_spot() {
        use crate::monte_carlo::traits::StateKey;
        let reset_dates = vec![0.25, 0.5, 0.75, 1.0];
        let mut cliquet = CliquetCallPayoff::new(CliquetCallParams {
            reset_dates,
            local_cap: 0.10,
            local_floor: 0.0,
            global_cap: 0.30,
            global_floor: 0.0,
            notional: Money::from((100_000_i64, Currency::USD)),
            initial_spot: 100.0,
            payoff_type: CliquetPayoffType::Additive,
        })
        .expect("test fixture is well-formed");

        let mut state = PathState::new(1, 0.5);
        state.set(StateKey::Spot, 110.0);
        assert!(cliquet.on_event(&mut state).is_err());
        assert_eq!(cliquet.next, 0);
        assert!(cliquet.value(Currency::USD).is_err());
    }

    #[test]
    fn negative_global_floor_is_not_a_cliquet_option() {
        let reset_dates = vec![0.25, 0.5];
        let invalid = CliquetCallPayoff::new(CliquetCallParams {
            reset_dates,
            local_cap: 0.10,
            local_floor: -0.30,
            global_cap: 0.30,
            global_floor: -0.20,
            notional: Money::from((100_000_i64, Currency::USD)),
            initial_spot: 100.0,
            payoff_type: CliquetPayoffType::Additive,
        });
        assert!(invalid.is_err());
    }

    #[test]
    fn test_cliquet_reset() {
        let reset_dates = vec![0.25];
        let mut cliquet = CliquetCallPayoff::new(CliquetCallParams {
            reset_dates,
            local_cap: 0.10,
            local_floor: 0.0,
            global_cap: 0.30,
            global_floor: 0.0,
            notional: Money::from((1_i64, Currency::USD)),
            initial_spot: 100.0,
            payoff_type: CliquetPayoffType::Additive,
        })
        .expect("test fixture is well-formed");

        observe(&mut cliquet, &[110.0]);

        cliquet.reset();

        assert_eq!(cliquet.next, 0);
        assert!(cliquet.value(Currency::USD).is_err());
    }
}
