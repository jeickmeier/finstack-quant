//! Asian option payoffs.
//!
//! Asian options depend on the average price over a period rather than
//! just the terminal price.
//!
//! - **Arithmetic Asian**: Average = (1/n) Σ S_i
//! - **Geometric Asian**: Average = (Π S_i)^(1/n)

use crate::monte_carlo::traits::PathState;
use crate::monte_carlo::traits::Payoff;
use crate::types::OptionType;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::validation::{require_finite_f64, validate_f64_finite};
use finstack_quant_core::{Error, Result};
use std::sync::Arc;

fn validate_fixing_schedule(fixing_steps: &[usize], initial_count: usize) -> Result<()> {
    if fixing_steps.is_empty() && initial_count == 0 {
        return Err(Error::Validation(
            "Asian payoff requires at least one fixing step or historical fixing".to_string(),
        ));
    }
    Ok(())
}

/// Asian averaging method.
///
/// Serialized as `"arithmetic"` / `"geometric"`; this is the single definition
/// shared by the Monte Carlo payoffs and the `averaging_method` wire field of
/// the Asian option instruments.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AveragingMethod {
    /// Arithmetic average: (1/n) Σ S_i
    Arithmetic,
    /// Geometric average: (Π S_i)^(1/n)
    Geometric,
}

impl std::fmt::Display for AveragingMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Arithmetic => write!(f, "arithmetic"),
            Self::Geometric => write!(f, "geometric"),
        }
    }
}

impl std::str::FromStr for AveragingMethod {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s {
            "arithmetic" => Ok(Self::Arithmetic),
            "geometric" => Ok(Self::Geometric),
            _ => Err(format!(
                "Unknown averaging method: '{s}'. Valid: arithmetic, geometric"
            )),
        }
    }
}

/// Aggregated contractual observations at a single simulated time.
#[derive(Debug, Clone, Copy, Default)]
struct FixingWeight {
    count: usize,
    total_multiplier: f64,
    log_multiplier: f64,
}

fn fixing_schedule(steps: &[usize], multipliers: &[f64]) -> Result<Vec<(usize, FixingWeight)>> {
    if steps.len() != multipliers.len()
        || multipliers
            .iter()
            .any(|&scale| !scale.is_finite() || scale <= 0.0)
    {
        return Err(Error::Validation(
            "Asian fixing multipliers must be finite, positive, and match the fixing count"
                .to_owned(),
        ));
    }
    let mut pairs: Vec<(usize, f64)> = steps
        .iter()
        .copied()
        .zip(multipliers.iter().copied())
        .collect();
    if !steps.is_sorted() {
        pairs.sort_by_key(|&(step, _)| step);
    }

    let mut schedule: Vec<(usize, FixingWeight)> = Vec::with_capacity(steps.len());
    for (step, scale) in pairs {
        if let Some((last_step, weight)) = schedule.last_mut()
            && *last_step == step
        {
            weight.count += 1;
            weight.total_multiplier += scale;
            weight.log_multiplier += scale.ln();
        } else {
            schedule.push((
                step,
                FixingWeight {
                    count: 1,
                    total_multiplier: scale,
                    log_multiplier: scale.ln(),
                },
            ));
        }
    }
    if schedule.iter().any(|(_, weight)| {
        !weight.total_multiplier.is_finite() || !weight.log_multiplier.is_finite()
    }) {
        return Err(Error::Validation(
            "Asian fixing multiplier aggregates must be finite".to_owned(),
        ));
    }
    Ok(schedule)
}

/// Historical fixings of a seasoned Asian option, restored before every path.
///
/// `Default` is a fresh trade with no past observations.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AsianFixingHistory {
    /// Sum of historical spot levels in spot-price units, used for
    /// arithmetic averaging.
    pub sum: f64,
    /// Sum of the natural logarithms of the positive historical spot levels,
    /// used for geometric averaging.
    pub log_sum: f64,
    /// Number of historical fixings represented by `sum` and `log_sum`; zero
    /// is permitted when future fixings exist.
    pub count: usize,
}

/// Asian call or put option.
///
/// Payoff: max(Avg - K, 0) × N for a call and max(K - Avg, 0) × N for a put,
/// where Avg is computed using the specified averaging method.
///
/// Uses Kahan summation for arithmetic averaging to maintain numerical
/// stability when there are many fixing dates (e.g., daily monitoring).
#[derive(Debug, Clone)]
pub struct Asian {
    /// Payoff direction (call or put on the average)
    pub option_type: OptionType,
    /// Strike price
    pub strike: f64,
    /// Notional
    pub notional: f64,
    /// Averaging method
    pub averaging: AveragingMethod,
    /// Fixing indices; each entry contributes one observation, including repeats.
    fixing_steps: Arc<[usize]>,
    /// Sorted `(step, weight)` schedule for O(1) monotonic lookup without hashing.
    fixing_schedule: Arc<[(usize, FixingWeight)]>,
    /// Cursor into `fixing_schedule` for monotonic engine stepping; reset before each path.
    next_fixing_idx: usize,

    sum_spots: f64,     // For arithmetic
    kahan_comp: f64,    // Kahan summation compensation for arithmetic
    product_spots: f64, // For geometric (stored as log-product)
    num_fixings_seen: usize,

    initial_sum_spots: f64,
    initial_product_spots: f64,
    initial_count: usize,
}

impl Asian {
    // Indices and multipliers plus the prepared schedule while its vector
    // is transferred into shared storage. The temporary sorted pairs have
    // already been dropped when this transfer occurs.
    pub(in crate::monte_carlo) const PREPARATION_BYTES_PER_FIXING: usize =
        size_of::<usize>() + size_of::<f64>() + 2 * size_of::<(usize, FixingWeight)>();

    /// Create an Asian option with at least one scheduled fixing and no history.
    ///
    /// Fixing indices may be unsorted or repeated. Each vector entry
    /// contributes once, including repeated indices. The original vector is retained as contract
    /// metadata.
    ///
    /// # Arguments
    ///
    /// * `option_type` - Call pays `max(average - strike, 0)`; put pays
    ///   `max(strike - average, 0)`.
    /// * `strike` - Exercise level in the same price units as simulated spot.
    /// * `notional` - Scalar multiplier applied to the positive difference
    ///   between the fixing average and `strike`; the payoff currency is
    ///   supplied separately to [`Payoff::value`].
    /// * `averaging` - Arithmetic mean of spot levels or geometric mean formed
    ///   from their natural logarithms.
    /// * `fixing_steps` - Owned, nonempty path-step indices at which spot enters
    ///   the average. Step `0` includes the initial spot; later indices refer
    ///   to post-step events and must fit within the pricing engine's grid.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when `fixing_steps` is empty.
    pub fn new(
        option_type: OptionType,
        strike: f64,
        notional: f64,
        averaging: AveragingMethod,
        fixing_steps: Vec<usize>,
    ) -> Result<Self> {
        Self::with_history(
            option_type,
            strike,
            notional,
            averaging,
            fixing_steps,
            AsianFixingHistory::default(),
        )
    }

    /// Resume an Asian option after historical fixings have already occurred.
    ///
    /// `history.sum` is the sum of historical fixing levels and
    /// `history.log_sum` is the sum of their natural logarithms. The latter
    /// is used only for geometric averaging. `history.count` is the number of
    /// historical observations included in those aggregates; future simulated
    /// fixing steps are appended to this state.
    ///
    /// The constructor does not validate that the aggregates, count, and
    /// `fixing_steps` describe the same schedule, so callers restoring a
    /// partially observed trade must preserve that invariant.
    ///
    /// # Arguments
    ///
    /// * `option_type` - Call pays `max(average - strike, 0)`; put pays
    ///   `max(strike - average, 0)`.
    /// * `strike` - Exercise level in the same price units as all historical
    ///   and future spot fixings.
    /// * `notional` - Scalar multiplier applied to the positive difference
    ///   between the fixing average and `strike`; [`Payoff::value`] supplies
    ///   the payoff currency separately.
    /// * `averaging` - Arithmetic mean using `history.sum`, or geometric mean
    ///   using `history.log_sum`, combined with future simulated fixings.
    /// * `fixing_steps` - Owned indices of future path events to observe. Step
    ///   `0` includes the initial spot; indices may be unsorted or repeated,
    ///   and every entry contributes once, including repeated indices. An empty
    ///   vector is valid only when `history.count` is positive, for a fully observed contract.
    /// * `history` - Aggregates of the historical fixings (spot-level sum,
    ///   log-spot sum and count), restored before every new path; see
    ///   [`AsianFixingHistory`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when `fixing_steps` is empty and
    /// `history.count` is zero, leaving no observations for the average.
    pub fn with_history(
        option_type: OptionType,
        strike: f64,
        notional: f64,
        averaging: AveragingMethod,
        fixing_steps: Vec<usize>,
        history: AsianFixingHistory,
    ) -> Result<Self> {
        let multipliers = vec![1.0; fixing_steps.len()];
        Self::with_weighted_history(
            option_type,
            strike,
            notional,
            averaging,
            fixing_steps,
            history,
            &multipliers,
        )
    }

    pub(in crate::monte_carlo) fn with_weighted_history(
        option_type: OptionType,
        strike: f64,
        notional: f64,
        averaging: AveragingMethod,
        fixing_steps: Vec<usize>,
        history: AsianFixingHistory,
        multipliers: &[f64],
    ) -> Result<Self> {
        let AsianFixingHistory {
            sum: initial_sum,
            log_sum: initial_product_log,
            count: initial_count,
        } = history;
        validate_fixing_schedule(&fixing_steps, initial_count)?;
        let fixing_schedule = fixing_schedule(&fixing_steps, multipliers)?;
        Ok(Self {
            option_type,
            strike,
            notional,
            averaging,
            fixing_steps: fixing_steps.into(),
            fixing_schedule: fixing_schedule.into(),
            next_fixing_idx: 0,
            sum_spots: initial_sum,
            kahan_comp: 0.0,
            product_spots: initial_product_log,
            num_fixings_seen: initial_count,
            initial_sum_spots: initial_sum,
            initial_product_spots: initial_product_log,
            initial_count,
        })
    }

    /// Apply deterministic scaling to each future fixing's simulated spot.
    ///
    /// This represents distinct dated forwards sharing one diffusion time.
    /// Each observation retains unit weight in the contractual average; only
    /// its observed level is scaled. Historical observations are unchanged.
    ///
    /// # Arguments
    ///
    /// * `multipliers` - Finite positive spot multipliers, in the same order
    ///   and length as `fixing_steps`. Repeated indices may have different
    ///   multipliers while sharing the same simulated random state.
    ///
    /// # Errors
    ///
    /// Returns an error for non-positive or non-finite multipliers, a length
    /// mismatch, or non-finite aggregated weights.
    pub fn with_fixing_multipliers(mut self, multipliers: &[f64]) -> Result<Self> {
        self.fixing_schedule = fixing_schedule(&self.fixing_steps, multipliers)?.into();
        self.next_fixing_idx = 0;
        Ok(self)
    }

    /// Look up fixing weight for `step` using the monotonic cursor, falling
    /// back to binary search if events arrive out of order.
    #[inline]
    fn weight_at(&mut self, step: usize) -> Option<FixingWeight> {
        if let Some(&(next_step, weight)) = self.fixing_schedule.get(self.next_fixing_idx) {
            if step == next_step {
                self.next_fixing_idx += 1;
                return Some(weight);
            }
            if step < next_step {
                return None;
            }
        } else if self
            .fixing_schedule
            .last()
            .is_none_or(|&(last, _)| step > last)
        {
            return None;
        }
        self.fixing_schedule
            .binary_search_by_key(&step, |&(s, _)| s)
            .ok()
            .map(|idx| {
                self.next_fixing_idx = idx + 1;
                self.fixing_schedule[idx].1
            })
    }

    #[inline]
    fn observe_spot(&mut self, spot: f64, weight: FixingWeight) -> Result<()> {
        let FixingWeight {
            count,
            total_multiplier,
            log_multiplier,
        } = weight;
        match self.averaging {
            AveragingMethod::Arithmetic => {
                // This also catches overflow in the weighted observation.
                self.kahan_add(spot * total_multiplier);
                validate_f64_finite(self.sum_spots, "Asian arithmetic fixing sum")?;
            }
            AveragingMethod::Geometric => {
                if spot <= 0.0 {
                    self.product_spots = f64::NEG_INFINITY;
                } else {
                    // Store as log-sum for numerical stability
                    self.product_spots += spot.ln() * count as f64 + log_multiplier;
                }
            }
        }
        self.num_fixings_seen += count;
        Ok(())
    }

    /// Compute the average based on accumulated samples.
    fn compute_average(&self) -> Result<f64> {
        if self.num_fixings_seen == 0 {
            return Ok(0.0);
        }

        let average = match self.averaging {
            AveragingMethod::Arithmetic => self.sum_spots / self.num_fixings_seen as f64,
            AveragingMethod::Geometric => {
                // exp(log-sum / n) = (product)^(1/n)
                (self.product_spots / self.num_fixings_seen as f64).exp()
            }
        };
        require_finite_f64(average, "Asian fixing average")
    }

    /// Add a value using Kahan compensated summation.
    ///
    /// Kahan summation reduces floating-point error from O(n*ε) to O(ε)
    /// where ε is machine epsilon. This is critical for options with
    /// many fixing dates (e.g., 252 daily fixings).
    #[inline]
    fn kahan_add(&mut self, value: f64) {
        let y = value - self.kahan_comp;
        let t = self.sum_spots + y;
        self.kahan_comp = (t - self.sum_spots) - y;
        self.sum_spots = t;
    }
}

impl Payoff for Asian {
    fn supports_lrm_greeks(&self) -> bool {
        self.fixing_schedule
            .first()
            .is_some_and(|&(step, _)| step != 0)
    }

    /// Accumulate the spot fixing when the current step is a fixing step.
    ///
    /// # Errors
    /// Returns an error if `SPOT` is missing or non-finite at a fixing step
    /// or the weighted arithmetic fixing sum overflows.
    #[inline]
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        if let Some(weight) = self.weight_at(state.step) {
            let spot = super::require_finite_state(state.spot(), "SPOT", state.step)?;
            self.observe_spot(spot, weight)?;
        }
        Ok(())
    }

    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        let average = self.compute_average()?;
        let intrinsic = self.option_type.intrinsic(average, self.strike);
        Money::from_model_value(intrinsic * self.notional, currency)
    }

    #[inline]
    fn value_amount(&self, currency: Currency) -> finstack_quant_core::Result<f64> {
        let average = self.compute_average()?;
        let intrinsic = self.option_type.intrinsic(average, self.strike);
        super::model_value_amount(intrinsic * self.notional, currency)
    }

    /// The last contracted fixing step: the engine validates that the time
    /// grid reaches it, so configured fixings can never silently fall off
    /// the grid and shrink the average.
    fn max_event_step(&self) -> Option<usize> {
        self.fixing_schedule.last().map(|&(step, _)| step)
    }

    fn reset(&mut self) {
        self.next_fixing_idx = 0;
        self.sum_spots = self.initial_sum_spots;
        self.kahan_comp = 0.0;
        self.product_spots = self.initial_product_spots;
        self.num_fixings_seen = self.initial_count;
    }
}

/// Arithmetic Asian target and geometric control observing the same path.
///
/// Both accumulators only read `PathState`; forwarding an event therefore
/// preserves the independent payoff calculations without a second simulation.
#[derive(Debug, Clone)]
pub(crate) struct AsianPair {
    arithmetic: Asian,
    geometric: Asian,
}

impl AsianPair {
    /// Clone an arithmetic contract and change only the control's averaging.
    ///
    /// # Arguments
    ///
    /// * `arithmetic` - Arithmetic target with the contractual fixing schedule,
    ///   historical aggregates, deterministic multipliers and payoff scale.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when the supplied target is geometric.
    pub(crate) fn new(arithmetic: &Asian) -> Result<Self> {
        if arithmetic.averaging != AveragingMethod::Arithmetic {
            return Err(Error::Validation(
                "Asian paired pricing requires an arithmetic target".to_owned(),
            ));
        }
        let mut geometric = arithmetic.clone();
        geometric.averaging = AveragingMethod::Geometric;
        Ok(Self {
            arithmetic: arithmetic.clone(),
            geometric,
        })
    }

    /// Read the undiscounted geometric control after the shared path events.
    ///
    /// # Arguments
    ///
    /// * `currency` - Currency attached to the contract's scalar payoff.
    pub(crate) fn control_value(&self, currency: Currency) -> Result<Money> {
        self.geometric.value(currency)
    }
}

impl Payoff for AsianPair {
    #[inline]
    fn on_event(&mut self, state: &mut PathState) -> Result<()> {
        // Both accumulators share the identical fixing schedule; look up once
        // and forward the observation directly to both.
        if let Some(weight) = self.arithmetic.weight_at(state.step) {
            let spot = super::require_finite_state(state.spot(), "SPOT", state.step)?;
            self.arithmetic.observe_spot(spot, weight)?;
            self.geometric.observe_spot(spot, weight)?;
        }
        Ok(())
    }

    fn value(&self, currency: Currency) -> Result<Money> {
        self.arithmetic.value(currency)
    }

    #[inline]
    fn value_amount(&self, currency: Currency) -> Result<f64> {
        self.arithmetic.value_amount(currency)
    }

    fn max_event_step(&self) -> Option<usize> {
        self.arithmetic
            .max_event_step()
            .max(self.geometric.max_event_step())
    }

    fn reset(&mut self) {
        self.arithmetic.reset();
        self.geometric.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::traits::state_keys;
    use crate::types::OptionMarketParams;

    fn create_state(step: usize, spot: f64) -> PathState {
        let mut state = PathState::new(step, step as f64 * 0.1);
        state.set(state_keys::SPOT, spot);
        state
    }

    #[test]
    fn asian_pair_matches_separate_payoffs_with_history_and_repeated_fixings() {
        for option_type in [OptionType::Call, OptionType::Put] {
            for notional in [1.0, 250.0] {
                let history = AsianFixingHistory {
                    sum: 193.0,
                    log_sum: 90.0_f64.ln() + 103.0_f64.ln(),
                    count: 2,
                };
                let fixing_steps = vec![2, 0, 2, 4];
                let multipliers = [1.0, 0.95, 1.08, 1.03];
                let mut arithmetic = Asian::with_history(
                    option_type,
                    100.0,
                    notional,
                    AveragingMethod::Arithmetic,
                    fixing_steps.clone(),
                    history,
                )
                .expect("arithmetic contract")
                .with_fixing_multipliers(&multipliers)
                .expect("arithmetic multipliers");
                let mut geometric = Asian::with_history(
                    option_type,
                    100.0,
                    notional,
                    AveragingMethod::Geometric,
                    fixing_steps,
                    history,
                )
                .expect("geometric contract")
                .with_fixing_multipliers(&multipliers)
                .expect("geometric multipliers");
                let mut pair = AsianPair::new(&arithmetic).expect("arithmetic target");
                assert_eq!(pair.max_event_step(), Some(4));

                // Different paths after each reset expose leakage in either
                // accumulator while keeping historical fixings intact.
                for spots in [
                    [100.0, 1_000.0, 140.0, 1_000.0, 120.0],
                    [80.0, 1_000.0, 60.0, 1_000.0, 70.0],
                ] {
                    pair.reset();
                    arithmetic.reset();
                    geometric.reset();
                    for (step, spot) in spots.into_iter().enumerate() {
                        let mut paired_state = create_state(step, spot);
                        let mut arithmetic_state = paired_state.clone();
                        let mut geometric_state = paired_state.clone();
                        pair.on_event(&mut paired_state).expect("paired event");
                        arithmetic
                            .on_event(&mut arithmetic_state)
                            .expect("arithmetic event");
                        geometric
                            .on_event(&mut geometric_state)
                            .expect("geometric event");
                        assert_eq!(paired_state.step, step);
                        assert_eq!(paired_state.time.to_bits(), (step as f64 * 0.1).to_bits());
                        assert_eq!(paired_state.spot(), Some(spot));
                        for (actual, expected) in [
                            (
                                pair.value(Currency::USD).expect("paired target"),
                                arithmetic.value(Currency::USD).expect("separate target"),
                            ),
                            (
                                pair.control_value(Currency::USD).expect("paired control"),
                                geometric.value(Currency::USD).expect("separate control"),
                            ),
                        ] {
                            assert_eq!(actual.currency(), expected.currency());
                            assert_eq!(actual.amount().to_bits(), expected.amount().to_bits());
                        }
                    }
                    assert_eq!(pair.arithmetic.num_fixings_seen, 6);
                    assert_eq!(pair.geometric.num_fixings_seen, 6);
                }
            }
        }
    }

    #[test]
    fn asian_pair_preserves_fully_observed_payoffs_on_reset() {
        for option_type in [OptionType::Call, OptionType::Put] {
            let arithmetic = Asian::with_history(
                option_type,
                100.0,
                1.0,
                AveragingMethod::Arithmetic,
                Vec::new(),
                AsianFixingHistory {
                    sum: 204.0,
                    log_sum: 64.0_f64.ln() + 140.0_f64.ln(),
                    count: 2,
                },
            )
            .expect("fully observed target");
            let mut geometric = arithmetic.clone();
            geometric.averaging = AveragingMethod::Geometric;
            let mut pair = AsianPair::new(&arithmetic).expect("arithmetic target");
            assert_eq!(pair.max_event_step(), None);
            for _ in 0..2 {
                pair.reset();
                // No future fixing needs a spot, even when events occur.
                pair.on_event(&mut PathState::new(0, 0.0))
                    .expect("no fixing at event");
                assert_eq!(
                    pair.value(Currency::USD).expect("paired target"),
                    arithmetic.value(Currency::USD).expect("separate target")
                );
                assert_eq!(
                    pair.control_value(Currency::USD).expect("paired control"),
                    geometric.value(Currency::USD).expect("separate control")
                );
            }
        }
    }

    #[test]
    fn asian_pair_rejects_geometric_target() {
        let geometric = Asian::new(
            OptionType::Call,
            100.0,
            1.0,
            AveragingMethod::Geometric,
            vec![1],
        )
        .expect("geometric contract");
        assert!(matches!(
            AsianPair::new(&geometric),
            Err(Error::Validation(_))
        ));
    }

    #[test]
    fn test_asian_rejects_empty_fixings_without_history() {
        for option_type in [OptionType::Call, OptionType::Put] {
            for averaging in [AveragingMethod::Arithmetic, AveragingMethod::Geometric] {
                let error = Asian::new(option_type, 100.0, 1.0, averaging, Vec::new())
                    .expect_err("an average needs at least one fixing");
                assert!(matches!(error, Error::Validation(_)));

                let error = Asian::with_history(
                    option_type,
                    100.0,
                    1.0,
                    averaging,
                    Vec::new(),
                    AsianFixingHistory {
                        sum: 0.0,
                        log_sum: 0.0,
                        count: 0,
                    },
                )
                .expect_err("empty history does not supply a fixing");
                assert!(matches!(error, Error::Validation(_)));
            }
        }
    }

    #[test]
    fn test_asian_unsorted_duplicate_fixings_preserve_history_on_reset() {
        let fixing_steps = vec![2, 0, 2];
        let mut call = Asian::with_history(
            OptionType::Call,
            100.0,
            1.0,
            AveragingMethod::Arithmetic,
            fixing_steps.clone(),
            AsianFixingHistory {
                sum: 90.0,
                log_sum: 90.0_f64.ln(),
                count: 1,
            },
        )
        .expect("historical and future fixings");
        let mut put = Asian::with_history(
            OptionType::Put,
            120.0,
            1.0,
            AveragingMethod::Arithmetic,
            fixing_steps.clone(),
            AsianFixingHistory {
                sum: 90.0,
                log_sum: 90.0_f64.ln(),
                count: 1,
            },
        )
        .expect("historical and future fixings");

        assert_eq!(call.fixing_steps.as_ref(), fixing_steps.as_slice());
        assert_eq!(put.fixing_steps.as_ref(), fixing_steps.as_slice());
        for _ in 0..2 {
            call.reset();
            put.reset();
            for (step, spot) in [(0, 100.0), (1, 1_000.0), (2, 140.0)] {
                let mut state = create_state(step, spot);
                call.on_event(&mut state).expect("valid call fixing");
                put.on_event(&mut state).expect("valid put fixing");
            }
            assert_eq!(call.num_fixings_seen, 4);
            assert_eq!(put.num_fixings_seen, 4);
            assert_eq!(
                call.value(Currency::USD).expect("valid payoff").amount(),
                17.5
            );
            assert_eq!(
                put.value(Currency::USD).expect("valid payoff").amount(),
                2.5
            );
        }
    }

    #[test]
    fn test_arithmetic_asian_call() {
        let fixing_steps = vec![0, 5, 10];
        let mut asian = Asian::new(
            OptionType::Call,
            100.0,
            1.0,
            AveragingMethod::Arithmetic,
            fixing_steps,
        )
        .expect("nonempty fixing schedule");

        // Simulate fixings: 90, 100, 110 -> average = 100
        let mut s0 = create_state(0, 90.0);
        let mut s1 = create_state(5, 100.0);
        let mut s2 = create_state(10, 110.0);
        asian.on_event(&mut s0).expect("valid payoff event");
        asian.on_event(&mut s1).expect("valid payoff event");
        asian.on_event(&mut s2).expect("valid payoff event");

        let value = asian.value(Currency::USD).expect("valid payoff");
        // Average = 100, strike = 100, payoff = 0
        assert_eq!(value.amount(), 0.0);
    }

    #[test]
    fn test_arithmetic_asian_call_itm() {
        let fixing_steps = vec![0, 5, 10];
        let mut asian = Asian::new(
            OptionType::Call,
            100.0,
            1.0,
            AveragingMethod::Arithmetic,
            fixing_steps,
        )
        .expect("nonempty fixing schedule");

        // Average = (100 + 110 + 120) / 3 = 110
        let mut s1 = create_state(0, 100.0);
        asian.on_event(&mut s1).expect("valid payoff event");
        let mut s2 = create_state(5, 110.0);
        asian.on_event(&mut s2).expect("valid payoff event");
        let mut s3 = create_state(10, 120.0);
        asian.on_event(&mut s3).expect("valid payoff event");

        let value = asian.value(Currency::USD).expect("valid payoff");
        // max(110 - 100, 0) = 10
        assert_eq!(value.amount(), 10.0);
    }

    #[test]
    fn test_geometric_asian_call() {
        let fixing_steps = vec![0, 5, 10];
        let mut asian = Asian::new(
            OptionType::Call,
            100.0,
            1.0,
            AveragingMethod::Geometric,
            fixing_steps,
        )
        .expect("nonempty fixing schedule");

        // Geometric average of (80, 100, 125) = (80*100*125)^(1/3) = 100
        let mut s4 = create_state(0, 80.0);
        asian.on_event(&mut s4).expect("valid payoff event");
        let mut s5 = create_state(5, 100.0);
        asian.on_event(&mut s5).expect("valid payoff event");
        let mut s6 = create_state(10, 125.0);
        asian.on_event(&mut s6).expect("valid payoff event");

        let value = asian.value(Currency::USD).expect("valid payoff");
        let expected_avg = (80.0 * 100.0 * 125.0_f64).powf(1.0 / 3.0);
        let expected_payoff = (expected_avg - 100.0).max(0.0);
        assert!((value.amount() - expected_payoff).abs() < 0.01);
    }

    #[test]
    fn test_asian_put() {
        let fixing_steps = vec![0, 5, 10];
        let mut asian = Asian::new(
            OptionType::Put,
            100.0,
            1.0,
            AveragingMethod::Arithmetic,
            fixing_steps,
        )
        .expect("nonempty fixing schedule");

        // Average = (90 + 95 + 100) / 3 = 95
        let mut s7 = create_state(0, 90.0);
        asian.on_event(&mut s7).expect("valid payoff event");
        let mut s8 = create_state(5, 95.0);
        asian.on_event(&mut s8).expect("valid payoff event");
        let mut s9 = create_state(10, 100.0);
        asian.on_event(&mut s9).expect("valid payoff event");

        let value = asian.value(Currency::USD).expect("valid payoff");
        // max(100 - 95, 0) = 5
        assert_eq!(value.amount(), 5.0);
    }

    #[test]
    fn test_asian_reset() {
        let fixing_steps = vec![0, 5, 10];
        let mut asian = Asian::new(
            OptionType::Call,
            100.0,
            1.0,
            AveragingMethod::Arithmetic,
            fixing_steps,
        )
        .expect("nonempty fixing schedule");

        let mut s10 = create_state(0, 100.0);
        asian.on_event(&mut s10).expect("valid payoff event");
        let mut s11 = create_state(5, 110.0);
        asian.on_event(&mut s11).expect("valid payoff event");
        assert_eq!(asian.num_fixings_seen, 2);

        asian.reset();
        assert_eq!(asian.num_fixings_seen, 0);
        assert_eq!(asian.sum_spots, 0.0);
    }

    #[test]
    fn test_geometric_asian_closed_form() {
        let price = crate::closed_form::geometric_asian_price(
            &OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                volatility: 0.2,
                time_to_expiry: 1.0,
                dividend_yield: 0.02,
                option_type: OptionType::Call,
            },
            12,
        );

        assert!(price > 0.0);
        assert!(price < 10.0);
    }

    #[test]
    fn repeated_asian_fixings_allow_distinct_forward_multipliers() {
        for averaging in [AveragingMethod::Arithmetic, AveragingMethod::Geometric] {
            let mut call = Asian::with_history(
                OptionType::Call,
                95.0,
                1.0,
                averaging,
                vec![2, 2],
                AsianFixingHistory {
                    sum: 90.0,
                    log_sum: 90.0_f64.ln(),
                    count: 1,
                },
            )
            .expect("call")
            .with_fixing_multipliers(&[1.0, 1.1])
            .expect("scales");
            let average = match averaging {
                AveragingMethod::Arithmetic => 100.0,
                AveragingMethod::Geometric => {
                    ((90.0_f64.ln() + 100.0_f64.ln() + 110.0_f64.ln()) / 3.0).exp()
                }
            };
            for _ in 0..2 {
                call.reset();
                call.on_event(&mut create_state(2, 100.0)).expect("fixings");
                assert_eq!(call.num_fixings_seen, 3);
                assert!(
                    (call.value(Currency::USD).expect("payoff").amount() - (average - 95.0)).abs()
                        < 1e-12
                );
            }
        }
    }

    #[test]
    fn asian_fixing_multipliers_reject_malformed_vectors() {
        for multipliers in [
            vec![],
            vec![0.0],
            vec![-1.0],
            vec![f64::NAN],
            vec![f64::INFINITY],
        ] {
            assert!(
                Asian::new(
                    OptionType::Call,
                    100.0,
                    1.0,
                    AveragingMethod::Arithmetic,
                    vec![1]
                )
                .expect("call")
                .with_fixing_multipliers(&multipliers)
                .is_err()
            );
        }
    }
}
