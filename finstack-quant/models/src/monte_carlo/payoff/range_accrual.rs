//! Range accrual payoff for Monte Carlo pricing.
//!
//! Range accrual products pay coupons based on the number of days the underlying
//! stays within a specified range.

use crate::monte_carlo::traits::PathState;
use crate::monte_carlo::traits::Payoff;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;

/// Range accrual payoff.
///
/// Accumulates coupon payments based on how many observation dates the
/// underlying spot price stays within a specified range [lower_bound, upper_bound].
///
/// # Payoff Structure
///
/// Payoff = coupon_rate * (days_in_range / total_days) * notional
///
/// where days_in_range is the count of observation dates where lower_bound <= S_t <= upper_bound.
///
/// # Historical Fixings
///
/// For mid-life valuations, use `new_with_history` to include past observations
/// that were known to be in or out of range.
#[derive(Debug, Clone)]
pub struct RangeAccrualPayoff {
    calendar: Option<std::sync::Arc<[Option<time::Date>]>>,
    /// Observation dates (time in years, must be sorted, future only)
    observation_dates: Vec<f64>,
    /// Per-observation carry adjustment to the simulated common spot state.
    observation_multipliers: Vec<f64>,
    /// Lower bound of the range (effective/absolute)
    lower_bound: f64,
    /// Upper bound of the range (effective/absolute)
    upper_bound: f64,
    /// Full-period coupon fraction, including the accrual year fraction.
    coupon_rate: rust_decimal::Decimal,
    /// Notional amount
    notional: Money,

    // Historical fixing info (for mid-life valuations)
    /// Number of past observations that were in range
    past_in_range: usize,
    /// Total number of past observations
    total_past_observations: usize,

    // State variables (tracked during path simulation)
    /// Number of future observation dates where spot was in range
    days_in_range: usize,
    /// Index of next observation date to check
    next_obs_idx: usize,
}

impl RangeAccrualPayoff {
    observation_calendar!();

    /// Create a new range accrual payoff.
    ///
    /// # Arguments
    ///
    /// * `observation_dates` - Future model times for each range check, sorted ascending; repeats retain observation multiplicity
    /// * `lower_bound` - Inclusive lower barrier in absolute spot units.
    /// * `upper_bound` - Inclusive upper barrier in the same units, strictly above `lower_bound`.
    /// * `coupon_rate` - Nonnegative decimal coupon for the accrual period; callers include any year fraction.
    /// * `notional` - Signed principal in the required settlement currency.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if `lower_bound >= upper_bound`,
    /// any input is nonfinite, the coupon is negative, or the observation
    /// schedule is empty, negative or out of order.
    pub fn new(
        observation_dates: Vec<f64>,
        lower_bound: f64,
        upper_bound: f64,
        coupon_rate: f64,
        notional: Money,
    ) -> finstack_quant_core::Result<Self> {
        Self::new_with_history(
            observation_dates,
            lower_bound,
            upper_bound,
            coupon_rate,
            notional,
            0,
            0,
        )
    }

    /// Create a new range accrual payoff with historical fixing data.
    ///
    /// Use this for mid-life valuations where some observations have already occurred.
    ///
    /// # Arguments
    ///
    /// * `observation_dates` - Future model times for each range check, sorted ascending; repeats retain observation multiplicity
    /// * `lower_bound` - Inclusive lower barrier in absolute spot units.
    /// * `upper_bound` - Inclusive upper barrier in the same units, strictly above `lower_bound`.
    /// * `coupon_rate` - Nonnegative decimal coupon for the accrual period; callers include any year fraction.
    /// * `notional` - Signed principal in the required settlement currency.
    /// * `past_in_range` - Historical in-range observation count, at most `total_past_observations`.
    /// * `total_past_observations` - All historical observations included in the accrued fraction denominator.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if `lower_bound >= upper_bound`,
    /// an amount is nonfinite, the coupon is negative, history is inconsistent,
    /// the combined observation count is zero or overflows, or
    /// `observation_dates` are not finite, non-negative, and sorted in ascending order.
    pub fn new_with_history(
        observation_dates: Vec<f64>,
        lower_bound: f64,
        upper_bound: f64,
        coupon_rate: f64,
        notional: Money,
        past_in_range: usize,
        total_past_observations: usize,
    ) -> finstack_quant_core::Result<Self> {
        if total_past_observations
            .checked_add(observation_dates.len())
            .is_none_or(|n| n == 0)
            || !lower_bound.is_finite()
            || !upper_bound.is_finite()
            || !coupon_rate.is_finite()
        {
            return Err(finstack_quant_core::Error::Validation("range accrual needs a nonempty observation count and finite band, coupon and notional".into()));
        }
        if lower_bound >= upper_bound {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RangeAccrualPayoff: lower_bound ({lower_bound}) must be strictly less than upper_bound ({upper_bound})"
            )));
        }
        if coupon_rate < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RangeAccrualPayoff: coupon_rate ({coupon_rate}) must be non-negative"
            )));
        }
        if past_in_range > total_past_observations {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RangeAccrualPayoff: past_in_range ({past_in_range}) cannot exceed total_past_observations ({total_past_observations})"
            )));
        }

        // Equal model times retain distinct contractual observations.
        if observation_dates
            .iter()
            .any(|time| !time.is_finite() || *time < 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(
                "RangeAccrualPayoff: observation times must be finite and non-negative".to_owned(),
            ));
        }
        for i in 1..observation_dates.len() {
            if observation_dates[i - 1] > observation_dates[i] {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RangeAccrualPayoff: observation_dates must be sorted ascending; \
                     found {} > {} at index {}",
                    observation_dates[i - 1],
                    observation_dates[i],
                    i
                )));
            }
        }

        let observation_multipliers = vec![1.0; observation_dates.len()];
        Ok(Self {
            calendar: None,
            observation_dates,
            observation_multipliers,
            lower_bound,
            upper_bound,
            coupon_rate: finstack_quant_core::decimal::f64_to_decimal(coupon_rate)?,
            notional,
            past_in_range,
            total_past_observations,
            days_in_range: 0,
            next_obs_idx: 0,
        })
    }

    /// Set the deterministic carry multiplier for each future observation.
    ///
    /// # Arguments
    ///
    /// * `multipliers` - Positive finite multipliers, matching `observation_dates`
    ///   in length and order. Equal-time observations can have different dated
    ///   forwards while sharing the same simulated stochastic state.
    ///
    /// # Errors
    ///
    /// Returns an error when the lengths differ or a multiplier is not finite
    /// and strictly positive, or after a live observation was consumed.
    pub fn with_observation_multipliers(
        mut self,
        multipliers: &[f64],
    ) -> finstack_quant_core::Result<Self> {
        if self.next_obs_idx != 0 {
            return Err(finstack_quant_core::Error::Validation(
                "cannot change range carry after observation".into(),
            ));
        }
        if multipliers.len() != self.observation_dates.len()
            || multipliers
                .iter()
                .any(|&scale| !scale.is_finite() || scale <= 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(
                "Range accrual multipliers must be positive, finite, and match observation dates"
                    .to_owned(),
            ));
        }
        self.observation_multipliers = multipliers.to_vec();
        Ok(self)
    }

    /// Rounding a product can only change an inclusive comparison on a tie.
    /// Resolve that case in the exact binary input geometry, even at zero.
    #[inline]
    fn is_in_range(&self, spot: f64, multiplier: f64) -> finstack_quant_core::Result<bool> {
        use finstack_quant_core::math::stats::exact::rational;
        let level = spot * multiplier;
        if multiplier.to_bits() != 1.0_f64.to_bits()
            && [self.lower_bound, self.upper_bound].contains(&level)
        {
            let product = rational(spot)? * rational(multiplier)?;
            return Ok(
                product >= rational(self.lower_bound)? && product <= rational(self.upper_bound)?
            );
        }
        Ok((self.lower_bound..=self.upper_bound).contains(&level))
    }

    fn accrued(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        if currency != self.notional.currency() {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: currency,
                actual: self.notional.currency(),
            });
        }
        let n = self.total_past_observations + self.observation_dates.len();
        let in_band = self.past_in_range + self.days_in_range;
        self.notional
            .checked_mul_fraction(self.coupon_rate, in_band, n)
    }
}

impl Payoff for RangeAccrualPayoff {
    observation_methods!("range_coupon");

    fn validate_settlement(
        &self,
        currency: Currency,
        _discount_factor: f64,
    ) -> finstack_quant_core::Result<()> {
        super::check_currency(self.notional, currency)
    }

    fn capture(
        &self,
        state: &PathState,
        _currency: Currency,
        path: &mut crate::monte_carlo::traits::PayoffCapture<'_>,
    ) -> finstack_quant_core::Result<()> {
        if !path.request().events {
            return Ok(());
        }
        let dates = &self.observation_dates[..self.next_obs_idx];
        if dates.last() == Some(&state.time) {
            let spot = super::require_finite_state(state.spot(), "SPOT", state.step)?;
            let start = dates.partition_point(|&date| date < state.time);
            for multiplier in &self.observation_multipliers[start..self.next_obs_idx] {
                let level = spot * multiplier;
                let kind = if self.is_in_range(spot, *multiplier)? {
                    "in_range"
                } else {
                    "out_of_range"
                };
                path.event(
                    kind,
                    crate::capture::PricingEvent {
                        step: state.step,
                        time: state.time,
                        value: (level.is_finite() && (level != 0.0 || spot == 0.0))
                            .then_some(level),
                        ..Default::default()
                    },
                )?;
            }
        }
        Ok(())
    }

    fn event_times(&self) -> &[f64] {
        &self.observation_dates
    }

    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        if !super::event_due(&self.observation_dates, self.next_obs_idx, state.time)? {
            return Ok(());
        }
        let spot = super::require_finite_state(state.spot(), "SPOT", state.step)?;
        // Test every tied row against its own carry before committing the node.
        let mut end = self.next_obs_idx;
        let mut hits = 0;
        while self.observation_dates.get(end) == Some(&state.time) {
            hits += usize::from(self.is_in_range(spot, self.observation_multipliers[end])?);
            end += 1;
        }
        self.days_in_range += hits;
        self.next_obs_idx = end;
        Ok(())
    }

    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        if self.next_obs_idx != self.observation_dates.len() {
            return Err(finstack_quant_core::Error::Validation(
                "missing range accrual observation".into(),
            ));
        }
        self.accrued(currency)
    }

    // Accrued cash uses all scheduled observations in the denominator.
    fn snapshot(&self, currency: Currency) -> finstack_quant_core::Result<Option<f64>> {
        if self.total_past_observations + self.next_obs_idx == 0 {
            return Ok(None);
        }
        match self.accrued(currency) {
            Ok(cash) => Ok(Some(cash.amount())),
            // A partial coupon below Money precision does not prevent a
            // later in-band fixing from making the final coupon payable.
            Err(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::DecimalUnderflow,
            )) => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn reset(&mut self) {
        // Reset only the simulation state, not the historical data
        self.days_in_range = 0;
        self.next_obs_idx = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::traits::StateKey;

    #[test]
    fn scaled_ties_use_the_unrounded_product() {
        // Decision 22. The first product exceeds the rounded upper bound
        // by 2^-104. The next product is positive despite rounding to zero.
        for (spot, scale, lower, upper) in [
            (
                1.0000000000000002,
                1.0000000000000002,
                0.0,
                1.0000000000000004,
            ),
            (f64::from_bits(1), 0.5, -1.0, 0.0),
            (f64::MAX, 2.0, 0.0, f64::MAX),
        ] {
            let mut payoff = RangeAccrualPayoff::new(
                vec![0.5],
                lower,
                upper,
                1.0,
                Money::from((100_i64, Currency::USD)),
            )
            .unwrap()
            .with_observation_multipliers(&[scale])
            .unwrap();
            let mut state = PathState::new(1, 0.5);
            state.set(StateKey::Spot, spot);
            payoff.on_event(&mut state).unwrap();
            assert_eq!(
                payoff.value(Currency::USD).unwrap(),
                Money::zero(Currency::USD)
            );
        }
    }

    #[test]
    fn tied_group_keeps_exact_notional_and_certified_prefix() {
        // Decision 22. Two inclusive boundary hits and one miss, with 1/2 history.
        let mut payoff = RangeAccrualPayoff::new_with_history(
            vec![0.5, 0.5, 0.5],
            87.5,
            112.5,
            0.08,
            Money::from((1000_i64, Currency::USD)),
            1,
            2,
        )
        .unwrap()
        .with_observation_multipliers(&[0.875, 1.125, 1.25])
        .unwrap();
        let mut state = PathState::new(1, 0.5);
        for bad in [f64::NAN, f64::INFINITY] {
            state.set(StateKey::Spot, bad);
            assert!(payoff.on_event(&mut state).is_err());
            assert_eq!(payoff.snapshot(Currency::USD).unwrap(), Some(16.0));
        }
        state.set(StateKey::Spot, 100.0);
        payoff.on_event(&mut state).unwrap();
        assert_eq!(payoff.value_amount(Currency::USD).unwrap(), 48.0);
        assert!(payoff.value(Currency::EUR).is_err());
        assert!(payoff.with_observation_multipliers(&[1.0; 3]).is_err());
    }

    #[test]
    fn complete_fraction_preserves_decimal_digits() {
        let payoff = RangeAccrualPayoff::new_with_history(
            vec![],
            0.0,
            1.0,
            1.0,
            Money::from_decimal_str("-9007199254740993", Currency::USD).unwrap(),
            1,
            3,
        )
        .unwrap();
        assert_eq!(
            payoff.value(Currency::USD).unwrap(),
            Money::from((-3002399751580331_i64, Currency::USD))
        );
    }

    #[test]
    fn test_range_accrual_creation() {
        let observation_dates = vec![0.25, 0.5, 0.75, 1.0];
        let accrual = RangeAccrualPayoff::new(
            observation_dates,
            95.0,  // Lower bound
            105.0, // Upper bound
            0.08,  // 8% coupon
            Money::from((100_000_i64, Currency::USD)),
        )
        .expect("valid range accrual inputs");

        assert_eq!(accrual.observation_dates.len(), 4);
        assert_eq!(accrual.lower_bound, 95.0);
        assert_eq!(accrual.upper_bound, 105.0);
    }

    #[test]
    fn test_range_accrual_in_range() {
        let observation_dates = vec![0.25, 0.5];
        let mut accrual = RangeAccrualPayoff::new(
            observation_dates,
            95.0,
            105.0,
            0.08,
            Money::from((100_000_i64, Currency::EUR)),
        )
        .expect("valid range accrual inputs");

        let mut early = PathState::new(9, 0.25_f64.next_down());
        early.set(StateKey::Spot, 120.0);
        accrual.on_event(&mut early).unwrap();
        assert_eq!(accrual.next_obs_idx, 0);

        // Both observations in range
        let mut state1 = PathState::new(10, 0.25);
        state1.set(StateKey::Spot, 100.0);
        accrual.on_event(&mut state1).expect("valid payoff event");

        let mut state2 = PathState::new(20, 0.5);
        state2.set(StateKey::Spot, 98.0);
        accrual.on_event(&mut state2).expect("valid payoff event");

        let value = accrual.value(Currency::EUR).expect("valid payoff");
        assert_eq!(value.currency(), Currency::EUR);
        // 2 days in range / 2 total = 1.0 fraction
        // Payoff = 0.08 * 1.0 * 100_000 = 8_000
        assert!((value.amount() - 8_000.0).abs() < 1e-6);
    }

    #[test]
    fn test_range_accrual_partial() {
        let observation_dates = vec![0.25, 0.5, 0.75];
        let mut accrual = RangeAccrualPayoff::new(
            observation_dates,
            95.0,
            105.0,
            0.08,
            Money::from((100_000_i64, Currency::USD)),
        )
        .expect("valid range accrual inputs");

        // Only 2 out of 3 in range
        let mut state1 = PathState::new(10, 0.25);
        state1.set(StateKey::Spot, 100.0); // In range
        accrual.on_event(&mut state1).expect("valid payoff event");

        let mut state2 = PathState::new(20, 0.5);
        state2.set(StateKey::Spot, 110.0); // Out of range
        accrual.on_event(&mut state2).expect("valid payoff event");

        let mut state3 = PathState::new(30, 0.75);
        state3.set(StateKey::Spot, 98.0); // In range
        accrual.on_event(&mut state3).expect("valid payoff event");

        let value = accrual.value(Currency::USD).expect("valid payoff");
        // 2 days in range / 3 total = 2/3 fraction
        // Payoff = 0.08 * (2/3) * 100_000 = 5_333.33...
        assert!((value.amount() - 5_333.333333).abs() < 1.0);
    }

    #[test]
    fn test_range_accrual_boundary() {
        let observation_dates = vec![0.25];
        let mut accrual = RangeAccrualPayoff::new(
            observation_dates,
            95.0,
            105.0,
            0.08,
            Money::from((100_000_i64, Currency::USD)),
        )
        .expect("valid range accrual inputs");

        // Exactly at lower boundary (should be in range)
        let mut state = PathState::new(10, 0.25);
        state.set(StateKey::Spot, 95.0);
        accrual.on_event(&mut state).expect("valid payoff event");

        assert_eq!(accrual.days_in_range, 1);

        // Exactly at upper boundary (should be in range)
        accrual.reset();
        state.set(StateKey::Spot, 105.0);
        accrual.on_event(&mut state).expect("valid payoff event");

        assert_eq!(accrual.days_in_range, 1);
    }

    #[test]
    fn test_range_accrual_reset() {
        let observation_dates = vec![0.25];
        let mut accrual = RangeAccrualPayoff::new(
            observation_dates,
            95.0,
            105.0,
            0.08,
            Money::from((100_000_i64, Currency::USD)),
        )
        .expect("valid range accrual inputs");

        let mut state = PathState::new(10, 0.25);
        state.set(StateKey::Spot, 100.0);
        accrual.on_event(&mut state).expect("valid payoff event");

        assert_eq!(accrual.days_in_range, 1);
        assert_eq!(accrual.next_obs_idx, 1);

        accrual.reset();

        assert_eq!(accrual.days_in_range, 0);
        assert_eq!(accrual.next_obs_idx, 0);
    }

    #[test]
    fn test_range_accrual_with_history() {
        // Simulate mid-life valuation: 2 past observations (1 in range), 2 future
        let future_observation_dates = vec![0.25, 0.5]; // Future observations
        let mut accrual = RangeAccrualPayoff::new_with_history(
            future_observation_dates,
            95.0,
            105.0,
            0.08,
            Money::from((100_000_i64, Currency::USD)),
            1, // 1 past observation in range
            2, // 2 total past observations
        )
        .expect("valid range accrual inputs");

        // Simulate 1 future observation in range
        let mut state1 = PathState::new(10, 0.25);
        state1.set(StateKey::Spot, 100.0); // In range
        accrual.on_event(&mut state1).expect("valid payoff event");

        // Simulate 1 future observation out of range
        let mut state2 = PathState::new(20, 0.5);
        state2.set(StateKey::Spot, 110.0); // Out of range
        accrual.on_event(&mut state2).expect("valid payoff event");

        let value = accrual.value(Currency::USD).expect("valid payoff");
        // Total: 2 in range (1 past + 1 future) / 4 total (2 past + 2 future) = 0.5 fraction
        // Payoff = 0.08 * 0.5 * 100_000 = 4_000
        assert!((value.amount() - 4_000.0).abs() < 1e-6);
    }

    #[test]
    fn test_range_accrual_history_preserved_on_reset() {
        let observation_dates = vec![0.25];
        let mut accrual = RangeAccrualPayoff::new_with_history(
            observation_dates,
            95.0,
            105.0,
            0.08,
            Money::from((100_000_i64, Currency::USD)),
            3, // 3 past in range
            5, // 5 total past
        )
        .expect("valid range accrual inputs");

        let mut state = PathState::new(10, 0.25);
        state.set(StateKey::Spot, 100.0);
        accrual.on_event(&mut state).expect("valid payoff event");

        accrual.reset();

        // Historical data should be preserved
        assert_eq!(accrual.past_in_range, 3);
        assert_eq!(accrual.total_past_observations, 5);
        // Simulation state should be reset
        assert_eq!(accrual.days_in_range, 0);
        assert_eq!(accrual.next_obs_idx, 0);
    }

    #[test]
    fn missing_or_skipped_observation_never_enters_the_accrual() {
        let mut payoff = RangeAccrualPayoff::new(
            vec![0.25, 0.5],
            95.0,
            105.0,
            0.08,
            Money::from((100_000_i64, Currency::USD)),
        )
        .unwrap();
        assert!(payoff.on_event(&mut PathState::new(1, 0.25)).is_err());
        let mut state = PathState::new(2, 0.5);
        state.set(StateKey::Spot, 100.0);
        assert!(payoff.on_event(&mut state).is_err());
        assert!(payoff.value(Currency::USD).is_err());
        assert_eq!(payoff.next_obs_idx, 0);
    }

    #[test]
    fn test_range_accrual_rejects_degenerate_inputs() {
        assert!(
            RangeAccrualPayoff::new(
                vec![],
                95.0,
                105.0,
                0.08,
                Money::from((100_i64, Currency::USD))
            )
            .is_err()
        );
        assert!(
            RangeAccrualPayoff::new_with_history(
                vec![0.5],
                95.0,
                105.0,
                0.08,
                Money::from((100_i64, Currency::USD)),
                0,
                usize::MAX
            )
            .is_err()
        );

        // Inverted bounds: lower >= upper.
        assert!(
            RangeAccrualPayoff::new(
                vec![0.25, 0.5],
                105.0,
                95.0,
                0.08,
                Money::from((100_000_i64, Currency::USD)),
            )
            .is_err()
        );

        // Negative coupon rate.
        assert!(
            RangeAccrualPayoff::new(
                vec![0.25, 0.5],
                95.0,
                105.0,
                -0.01,
                Money::from((100_000_i64, Currency::USD)),
            )
            .is_err()
        );

        // Unsorted observation dates.
        assert!(
            RangeAccrualPayoff::new(
                vec![0.5, 0.25],
                95.0,
                105.0,
                0.08,
                Money::from((100_000_i64, Currency::USD)),
            )
            .is_err()
        );

        // past_in_range exceeds total_past_observations.
        assert!(
            RangeAccrualPayoff::new_with_history(
                vec![0.25],
                95.0,
                105.0,
                0.08,
                Money::from((100_000_i64, Currency::USD)),
                3,
                2,
            )
            .is_err()
        );
    }
    #[test]
    fn equal_time_range_observations_keep_distinct_carry_and_counts() {
        let mut payoff = RangeAccrualPayoff::new(
            vec![0.5, 0.5],
            95.0,
            105.0,
            0.1,
            Money::from((1000_i64, Currency::USD)),
        )
        .expect("payoff")
        .with_observation_multipliers(&[1.0, 0.9])
        .expect("multipliers");
        for _ in 0..2 {
            payoff.reset();
            let mut state = PathState::new(1, 0.5);
            state.set(StateKey::Spot, 100.0);
            payoff.on_event(&mut state).expect("observations");
            assert!(payoff.on_event(&mut state).is_err());
            assert_eq!(payoff.next_obs_idx, 2);
            assert_eq!(payoff.days_in_range, 1);
            assert_eq!(payoff.value(Currency::USD).expect("payoff").amount(), 50.0);
        }
    }
}
