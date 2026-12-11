//! Cliquet option payoffs for Monte Carlo pricing.
//!
//! Cliquet options have periodic resets where the strike is reset to the current
//! spot at reset dates, effectively creating a series of forward-starting options.

use crate::monte_carlo::traits::PathState;
use crate::monte_carlo::traits::Payoff;
use finstack_quant_core::Error;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;

/// Cliquet payoff aggregation type.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum CliquetPayoffType {
    /// Additive: Sum of period returns
    #[default]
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
    pub notional: f64,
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
/// Total Payoff = Notional × max(G, 0)
///
/// where:
/// - S_i is spot at reset date i
/// - local_cap/local_floor are limits per period
/// - global_cap/global_floor are limits on total return
/// - the outer `max(·, 0)` is the long-call option floor: the holder lets a
///   worthless option expire and never pays the issuer, even when a negative
///   `global_floor` makes the accumulated global return `G` negative.
#[derive(Debug, Clone)]
pub struct CliquetCallPayoff {
    /// Reset dates (time in years, must be sorted)
    pub reset_dates: Vec<f64>,
    /// Local cap per period (e.g., 0.05 for 5% max per period)
    pub local_cap: f64,
    /// Local floor per period (e.g., 0.0 for 0% min per period)
    pub local_floor: f64,
    /// Global cap on total return (e.g., 0.20 for 20% max total)
    pub global_cap: f64,
    /// Global floor on total return (e.g., 0.0 for 0% min total)
    pub global_floor: f64,
    /// Notional amount
    pub notional: f64,
    /// Initial spot price S_0
    pub initial_spot: f64,
    /// Locked-in sum of capped/floored past period returns (seasoned trades;
    /// 0.0 for a new trade). Seeds the additive aggregation.
    prior_locked_sum: f64,
    /// Locked-in growth factor `Π(1 + R_i*)` of past periods (seasoned
    /// trades; 1.0 for a new trade). Seeds the multiplicative aggregation.
    prior_locked_growth: f64,

    // State variables (tracked during path simulation)
    /// Spot prices at reset dates
    reset_spots: Vec<f64>,
    /// Index of next reset date to check
    next_reset_idx: usize,
    /// Payoff type (Additive or Multiplicative)
    pub payoff_type: CliquetPayoffType,
}

impl CliquetCallPayoff {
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
    /// Returns [`Error::Validation`] when the reset dates are not strictly
    /// increasing or a cap is below its floor.
    pub fn new(params: CliquetCallParams) -> finstack_quant_core::Result<Self> {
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
        for i in 1..reset_dates.len() {
            if reset_dates[i - 1] >= reset_dates[i] {
                return Err(Error::Validation(format!(
                    "CliquetCallPayoff: reset_dates must be strictly increasing (index {} = {} >= index {} = {})",
                    i - 1,
                    reset_dates[i - 1],
                    i,
                    reset_dates[i]
                )));
            }
        }
        if local_cap < local_floor {
            return Err(Error::Validation(format!(
                "CliquetCallPayoff: local_cap ({local_cap}) must be >= local_floor ({local_floor})"
            )));
        }
        if global_cap < global_floor {
            return Err(Error::Validation(format!(
                "CliquetCallPayoff: global_cap ({global_cap}) must be >= global_floor ({global_floor})"
            )));
        }

        let reset_spots = Vec::with_capacity(reset_dates.len());
        Ok(Self {
            reset_dates,
            local_cap,
            local_floor,
            global_cap,
            global_floor,
            notional,
            initial_spot,
            prior_locked_sum: 0.0,
            prior_locked_growth: 1.0,
            reset_spots,
            next_reset_idx: 0,
            payoff_type,
        })
    }

    /// Seed the payoff with locked-in past period returns of a seasoned trade.
    ///
    /// * `locked_sum` — sum of capped/floored past period returns (additive).
    /// * `locked_growth` — product `Π(1 + R_i*)` over past periods
    ///   (multiplicative).
    ///
    /// The global cap/floor then applies across the whole contract (past and
    /// simulated periods together), and `initial_spot` should be the level at
    /// the last observed reset so the in-progress period anchors correctly.
    #[must_use]
    pub fn with_prior_locked_returns(mut self, locked_sum: f64, locked_growth: f64) -> Self {
        self.prior_locked_sum = locked_sum;
        self.prior_locked_growth = locked_growth;
        self
    }

    /// Compute cliquet return from reset spots.
    ///
    /// Returns accumulated return subject to local and global caps/floors.
    fn compute_return(&self) -> f64 {
        if self.reset_spots.is_empty() {
            return 0.0;
        }

        match self.payoff_type {
            CliquetPayoffType::Additive => {
                let mut total_return = self.prior_locked_sum;
                let mut prev_spot = self.initial_spot;

                for &spot in &self.reset_spots {
                    // Period return: S_i / S_{i-1} - 1
                    let raw_return = spot / prev_spot - 1.0;
                    // Apply local floor and cap
                    let period_return = raw_return.max(self.local_floor).min(self.local_cap);
                    total_return += period_return;
                    prev_spot = spot;
                }

                // Apply global floor and cap
                total_return.max(self.global_floor).min(self.global_cap)
            }
            CliquetPayoffType::Multiplicative => {
                let mut total_growth = self.prior_locked_growth;
                let mut prev_spot = self.initial_spot;

                for &spot in &self.reset_spots {
                    let raw_return = spot / prev_spot - 1.0;
                    let period_return = raw_return.max(self.local_floor).min(self.local_cap);
                    total_growth *= 1.0 + period_return;
                    prev_spot = spot;
                }

                let total_return = total_growth - 1.0;
                total_return.max(self.global_floor).min(self.global_cap)
            }
        }
    }
}

impl Payoff for CliquetCallPayoff {
    #[inline]
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        let spot = state.spot().ok_or_else(|| {
            Error::Validation(format!(
                "CliquetCallPayoff requires SPOT at step {}",
                state.step
            ))
        })?;
        if !spot.is_finite() || spot <= 0.0 {
            return Err(Error::Validation(format!(
                "CliquetCallPayoff SPOT must be finite and positive at step {}, got {spot}",
                state.step
            )));
        }
        // Capture every reset date now due. A single MC time step can span
        // multiple reset dates (coarse grid); each due reset must record a spot
        // so period returns are computed against the correct number of resets.
        while self.next_reset_idx < self.reset_dates.len()
            && state.time >= self.reset_dates[self.next_reset_idx]
        {
            self.reset_spots.push(spot);
            self.next_reset_idx += 1;
        }
        Ok(())
    }

    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        let total_return = self.compute_return();

        // A long cliquet *call* holder cannot pay the issuer. When a negative
        // global floor is configured, `total_return` can be negative, but the
        // option payoff is `max(total_return, 0)` — the holder simply lets the
        // worthless option expire. Without this floor a negative global floor
        // would make the long call pay a negative amount.
        let payoff_return = total_return.max(0.0);
        Money::from_model_value(payoff_return * self.notional, currency)
    }

    #[inline]
    fn value_amount(&self, currency: Currency) -> finstack_quant_core::Result<f64> {
        let payoff_return = self.compute_return().max(0.0);
        super::model_value_amount(payoff_return * self.notional, currency)
    }

    fn reset(&mut self) {
        self.reset_spots.clear();
        self.next_reset_idx = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cliquet_creation() {
        let reset_dates = vec![0.0, 0.25, 0.5, 0.75, 1.0];
        let cliquet = CliquetCallPayoff::new(
            CliquetCallParams { reset_dates, local_cap: 0.10, local_floor: // 10% local cap
            0.0, global_cap: // 0% local floor
            0.30, global_floor: // 30% global cap
            0.0, notional: // 0% global floor
            100_000.0, initial_spot: 100.0, payoff_type: CliquetPayoffType::Additive },
        )
        .expect("test fixture is well-formed");

        assert_eq!(cliquet.reset_dates.len(), 5);
        assert_eq!(cliquet.local_cap, 0.10);
        assert_eq!(cliquet.local_floor, 0.0);
        assert_eq!(cliquet.global_cap, 0.30);
        assert_eq!(cliquet.global_floor, 0.0);
    }

    #[test]
    fn test_cliquet_compute_return() {
        let reset_dates = vec![0.0, 0.25, 0.5];
        let mut cliquet = CliquetCallPayoff::new(
            CliquetCallParams { reset_dates, local_cap: 0.10, local_floor: // 10% local cap
            0.0, global_cap: // 0% local floor
            0.30, global_floor: // 30% global cap
            0.0, notional: // 0% global floor
            1.0, initial_spot: 100.0, payoff_type: CliquetPayoffType::Additive },
        )
        .expect("test fixture is well-formed");

        // Simulate resets: 100 -> 110 -> 115
        cliquet.reset_spots = vec![110.0, 115.0];

        let return_val = cliquet.compute_return();
        // Period 1: min(max(110/100 - 1, 0), 0.10) = min(0.10, 0.10) = 0.10
        // Period 2: min(max(115/110 - 1, 0), 0.10) = min(0.0454545..., 0.10) = 0.0454545...
        // Total: 0.10 + 0.0454545... = 0.1454545...
        assert!((return_val - 0.14545454545454542).abs() < 1e-10);
    }

    #[test]
    fn test_cliquet_local_cap_floor() {
        let reset_dates = vec![0.0, 0.25, 0.5];
        let mut cliquet = CliquetCallPayoff::new(
            CliquetCallParams { reset_dates, local_cap: 0.10, local_floor: // 10% local cap
            -0.05, global_cap: // -5% local floor
            0.30, global_floor: // 30% global cap
            -0.20, notional: // -20% global floor
            1.0, initial_spot: 100.0, payoff_type: CliquetPayoffType::Additive },
        )
        .expect("test fixture is well-formed");

        // Simulate: 100 -> 150 (hit cap) -> 100 (drop 33%, hit floor)
        cliquet.reset_spots = vec![150.0, 100.0];

        let return_val = cliquet.compute_return();
        // Period 1: 150/100 - 1 = 0.50 -> capped at 0.10
        // Period 2: 100/150 - 1 = -0.333... -> floored at -0.05
        // Total: 0.10 - 0.05 = 0.05
        assert!((return_val - 0.05).abs() < 1e-10);
    }

    #[test]
    fn test_cliquet_global_cap() {
        let reset_dates = vec![0.0, 0.25, 0.5, 0.75];
        let mut cliquet = CliquetCallPayoff::new(
            CliquetCallParams { reset_dates, local_cap: 0.10, local_floor: // 10% local cap
            0.0, global_cap: // 0% local floor
            0.30, global_floor: // 30% global cap
            0.0, notional: // 0% global floor
            1.0, initial_spot: 100.0, payoff_type: CliquetPayoffType::Additive },
        )
        .expect("test fixture is well-formed");

        // Simulate 4 periods each hitting local cap: 4 * 10% = 40%, but capped at 30%
        cliquet.reset_spots = vec![110.0, 121.0, 133.1, 146.41];

        let return_val = cliquet.compute_return();
        // Total uncapped: 0.10 + 0.10 + 0.10 + 0.10 = 0.40
        // But global cap: min(0.40, 0.30) = 0.30
        assert!((return_val - 0.30).abs() < 1e-10);
    }

    #[test]
    fn coarse_step_spanning_multiple_reset_dates_captures_all() {
        use crate::monte_carlo::traits::state_keys;

        // A coarse MC grid has steps that each span several reset dates. Every
        // due reset must record a spot so reset_spots has one entry per reset.
        let reset_dates = vec![0.25, 0.5, 0.75, 1.0];
        let mut cliquet = CliquetCallPayoff::new(CliquetCallParams {
            reset_dates: reset_dates.clone(),
            local_cap: 0.10,
            local_floor: 0.0,
            global_cap: 0.30,
            global_floor: 0.0,
            notional: 100_000.0,
            initial_spot: 100.0,
            payoff_type: CliquetPayoffType::Additive,
        })
        .expect("test fixture is well-formed");

        let mut early = PathState::new(1, 0.25_f64.next_down());
        early.set(state_keys::SPOT, 200.0);
        cliquet.on_event(&mut early).unwrap();
        assert_eq!(cliquet.next_reset_idx, 0);

        // First coarse step at t = 0.5 spans reset dates 0 (0.25) and 1 (0.5).
        let mut state = PathState::new(1, 0.5);
        state.set(state_keys::SPOT, 105.0);
        cliquet.on_event(&mut state).expect("valid payoff event");
        assert_eq!(
            cliquet.next_reset_idx, 2,
            "a step spanning two reset dates must consume both"
        );

        // Second coarse step at t = 1.0 spans reset dates 2 (0.75) and 3 (1.0).
        let mut state = PathState::new(2, 1.0);
        state.set(state_keys::SPOT, 110.0);
        cliquet.on_event(&mut state).expect("valid payoff event");

        assert_eq!(
            cliquet.next_reset_idx, 4,
            "all reset dates must be consumed after the coarse grid completes"
        );
        assert_eq!(
            cliquet.reset_spots.len(),
            reset_dates.len(),
            "reset_spots must hold exactly one spot per reset date"
        );
        assert_eq!(cliquet.reset_spots, vec![105.0, 105.0, 110.0, 110.0]);
    }

    /// A long cliquet *call* with a negative global floor must never pay the
    /// issuer. `compute_return` can return a negative accumulated return when
    /// `global_floor < 0`, but the option payoff `value()` must floor at zero —
    /// the holder lets the worthless option expire. Before the fix, `value()`
    /// returned `total_return * notional` with no `max(·, 0)`, so the long call
    /// holder paid the issuer a negative amount.
    #[test]
    fn negative_global_floor_long_call_payoff_floored_at_zero() {
        let reset_dates = vec![0.25, 0.5];
        let mut cliquet = CliquetCallPayoff::new(
            CliquetCallParams { reset_dates, local_cap: 0.10, local_floor: // local cap
            -0.30, global_cap: // local floor (allows large negative period returns)
            0.30, global_floor: // global cap
            -0.20, notional: // NEGATIVE global floor
            100_000.0, initial_spot: 100.0, payoff_type: CliquetPayoffType::Additive },
        )
        .expect("test fixture is well-formed");

        // Two sharply negative periods: 100 -> 80 -> 64, each -20%.
        cliquet.reset_spots = vec![80.0, 64.0];

        // Accumulated return: -0.20 + -0.20 = -0.40, clamped to global floor -0.20.
        let accumulated = cliquet.compute_return();
        assert!(
            (accumulated - (-0.20)).abs() < 1e-12,
            "accumulated return should hit the negative global floor: got {accumulated}"
        );

        // The long call payoff must be floored at zero — NOT -0.20 * notional.
        let value = cliquet.value(Currency::USD).expect("valid payoff");
        assert!(
            value.amount() >= 0.0,
            "a long cliquet call must never pay the issuer; got {}",
            value.amount()
        );
        assert!(
            (value.amount() - 0.0).abs() < 1e-9,
            "negative-global-floor cliquet call payoff must be exactly zero, got {}",
            value.amount()
        );
    }

    #[test]
    fn test_cliquet_reset() {
        let reset_dates = vec![0.0, 0.25];
        let mut cliquet = CliquetCallPayoff::new(CliquetCallParams {
            reset_dates,
            local_cap: 0.10,
            local_floor: 0.0,
            global_cap: 0.30,
            global_floor: 0.0,
            notional: 1.0,
            initial_spot: 100.0,
            payoff_type: CliquetPayoffType::Additive,
        })
        .expect("test fixture is well-formed");

        cliquet.reset_spots = vec![110.0];
        cliquet.next_reset_idx = 1;

        cliquet.reset();

        assert!(cliquet.reset_spots.is_empty());
        assert_eq!(cliquet.next_reset_idx, 0);
        assert_eq!(cliquet.compute_return(), 0.0);
    }
}
