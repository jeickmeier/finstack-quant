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
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::math::{MAX_WORKSPACE_BYTES, stable_positive_log_ratio};
use finstack_quant_core::money::Money;
use finstack_quant_core::validation::{require_finite_f64, validate_f64_finite};
use finstack_quant_core::{Error, Result};
use std::sync::Arc;

/// One observation of the simulated spot on an Asian option's model grid.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct AsianFixing {
    /// Zero-based grid index. Step zero observes the initial spot and is ineligible for LRM.
    pub step: usize,
    /// Finite, strictly positive level multiplier. Each row counts once in the average.
    pub multiplier: f64,
}

fn validate_multipliers(fixings: &[AsianFixing]) -> Result<()> {
    if fixings
        .iter()
        .any(|row| !row.multiplier.is_finite() || row.multiplier <= 0.)
    {
        return Err(Error::Validation(
            "Asian fixing multipliers must be finite and positive".into(),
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

/// Store ratios to the first observed level, so identical levels (including
/// a single fixing) never pass through exp(log(level)). A literal zero
/// absorbs the product but does not exempt later observations from validation.
#[derive(Debug, Clone, Copy, Default)]
struct GeometricTotal {
    base: Option<f64>,
    log_ratios: NeumaierAccumulator,
}

impl GeometricTotal {
    fn add(&mut self, spot: f64, multiplier: f64) -> Result<()> {
        if spot < 0.0 || !spot.is_finite() {
            return Err(Error::Validation(
                "geometric Asian fixings must be finite and nonnegative".into(),
            ));
        }
        // Retain identical contractual levels exactly. Only split the logarithm
        // when the product itself falls outside the normal range.
        let product = spot * multiplier;
        let (level, log_multiplier) = if product.is_normal() || spot == 0.0 {
            (product, 0.)
        } else {
            (spot, multiplier.ln())
        };
        if level == 0.0 {
            self.base = Some(0.0);
        }
        let base = *self.base.get_or_insert(level);
        if base != 0.0 {
            self.log_ratios
                .add(stable_positive_log_ratio(level, base)? + log_multiplier)?;
        }
        Ok(())
    }

    fn gap(&self, count: f64, strike: f64) -> Result<f64> {
        let base = self
            .base
            .ok_or_else(|| Error::Validation("missing Asian geometric fixings".into()))?;
        let mean = self.log_ratios.get_total()? / count;
        if base == 0.0 || mean == 0.0 {
            return Ok(base - strike);
        }
        if strike > 0.0 {
            let relative = stable_positive_log_ratio(base, strike)? + mean;
            if relative.abs() < 0.5 {
                return Ok(strike * relative.exp_m1());
            }
        }
        let level = crate::monte_carlo::discretization::exact::gbm_spot(base, mean)?;
        Ok(level - strike)
    }
}

// At most 2^53 observations contribute. Keep the ordinary compensated sum
// unchanged, including subnormals, and scale only terms that could overflow
// it. A power of two preserves the significand of the large observations.
const MAX_UNSCALED_LEVEL: f64 = f64::MAX / (1_u64 << 53) as f64;

fn sum_scale(count: usize) -> f64 {
    1. / (count as u64).next_power_of_two() as f64
}

#[derive(Debug, Clone, Copy, Default)]
struct FixingTotals {
    arithmetic: f64,
    compensation: f64,
    scaled: NeumaierAccumulator,
    geometric: GeometricTotal,
    count: usize,
}

impl FixingTotals {
    fn add_arithmetic(&mut self, spot: f64, multiplier: f64, count: usize) -> Result<()> {
        let level = spot * multiplier;
        if level.abs() <= MAX_UNSCALED_LEVEL {
            // Keep the established Kahan order of the simulated observations
            // for bitwise replay of ordinary paths and captured payoffs.
            let y = level - self.compensation;
            let sum = self.arithmetic + y;
            self.compensation = (sum - self.arithmetic) - y;
            self.arithmetic = sum;
            return Ok(());
        }
        let scale = sum_scale(count);
        let scaled = if level.is_finite() {
            level * scale
        } else {
            (spot * scale) * multiplier
        };
        validate_f64_finite(scaled, "Asian arithmetic fixing sum")?;
        self.scaled.add(scaled)
    }

    fn arithmetic_gap(mut self, strike: f64, mut ordinary: NeumaierAccumulator) -> Result<f64> {
        let count = self.count as f64;
        ordinary.add(self.arithmetic)?;
        if self.scaled.get_total()? == 0.0 {
            let average = ordinary.get_total()? / count;
            let gap = average - strike;
            if gap.abs() > f64::EPSILON * average.abs() {
                return Ok(gap);
            }
        }
        // Within a rounding step of the strike, subtract before dividing.
        // Carry both the summation correction and the product residual.
        ordinary.add(-self.compensation)?;
        let (sum, weight) = if strike.abs() > MAX_UNSCALED_LEVEL {
            (&mut self.scaled, count * sum_scale(self.count))
        } else {
            (&mut ordinary, count)
        };
        let target = strike * weight;
        sum.add(-target)?;
        sum.add((-strike).mul_add(weight, target))?;
        let ordinary = ordinary.get_total()?;
        let large = self.scaled.get_total()?;
        if large == 0.0 {
            return Ok(ordinary / count);
        }
        let scale = sum_scale(self.count);
        Ok((large + ordinary * scale) / (count * scale))
    }

    fn from_levels(
        method: AveragingMethod,
        levels: &[f64],
        count: usize,
    ) -> Result<(Self, NeumaierAccumulator)> {
        let mut observed_sum = NeumaierAccumulator::new();
        let mut totals = Self {
            count: levels.len(),
            ..Self::default()
        };
        if method == AveragingMethod::Arithmetic {
            // Signed contractual observations may cancel. Only a strictly
            // positive history is also eligible for the geometric control.
            for &level in levels {
                if level.abs() > MAX_UNSCALED_LEVEL {
                    totals.scaled.add(level * sum_scale(count))?;
                } else {
                    observed_sum.add(level)?;
                }
            }
            if levels.iter().any(|&level| level <= 0.) {
                return Ok((totals, observed_sum));
            }
        }
        for &level in levels {
            totals.geometric.add(level, 1.)?;
        }
        Ok((totals, observed_sum))
    }
}

/// Asian call or put option.
///
/// Payoff: max(Avg - K, 0) × N for a call and max(K - Avg, 0) × N for a put,
/// where Avg is computed using the specified averaging method.
///
/// Uses compensated summation for arithmetic averaging to maintain numerical
/// stability when there are many fixing dates (e.g., daily monitoring).
#[derive(Debug, Clone)]
pub struct Asian {
    option_type: OptionType,
    strike: f64,
    notional: f64,
    averaging: AveragingMethod,
    /// Each ordered row contributes one observation, including repeated indices.
    fixings: Arc<[AsianFixing]>,
    calendar: Option<Arc<[Option<time::Date>]>>,
    totals: FixingTotals,
    history: FixingTotals,
    observed_sum: NeumaierAccumulator,
}

impl Asian {
    observation_calendar!();

    /// Create an Asian option with at least one scheduled fixing and no history.
    ///
    /// Fixing indices must be nondecreasing. Every repeated index contributes
    /// an additional observation at the same simulated spot.
    ///
    /// # Arguments
    ///
    /// * `option_type` - Call pays `max(average - strike, 0)`; put pays
    ///   `max(strike - average, 0)`.
    /// * `strike` - Finite signed exercise level in the same price units as simulated spot.
    /// * `notional` - Finite signed multiplier applied to the positive difference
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
    /// Rejects nonfinite strike or quantity and empty, unordered or oversized schedules.
    pub fn new(
        option_type: OptionType,
        strike: f64,
        notional: f64,
        averaging: AveragingMethod,
        fixing_steps: Vec<usize>,
    ) -> Result<Self> {
        Self::with_history(option_type, strike, notional, averaging, fixing_steps, &[])
    }

    /// Resume an Asian option after historical fixings have already occurred.
    ///
    /// Prepare the observed levels once and restore them before each path.
    ///
    /// # Arguments
    ///
    /// * `option_type` - Call pays `max(average - strike, 0)`; put pays
    ///   `max(strike - average, 0)`.
    /// * `strike` - Finite signed exercise level in the same price units as all historical
    ///   and future spot fixings.
    /// * `notional` - Finite signed multiplier applied to the positive difference
    ///   between the fixing average and `strike`; [`Payoff::value`] supplies
    ///   the payoff currency separately.
    /// * `averaging` - Arithmetic or geometric mean across all observations.
    /// * `fixing_steps` - Nondecreasing future path indices. Step zero
    ///   observes initial spot. Tied indices count individually. Supply an
    ///   empty vector for a fully observed contract.
    /// * `history` - Ordered finite contractual observations in strike units.
    ///   Arithmetic allows signed levels. Geometric requires nonnegative levels.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite terms, invalid history, unordered steps and empty or oversized contracts.
    pub fn with_history(
        option_type: OptionType,
        strike: f64,
        notional: f64,
        averaging: AveragingMethod,
        fixing_steps: Vec<usize>,
        history: &[f64],
    ) -> Result<Self> {
        // Include the input indices, temporary rows and the shared slice
        // under construction, before expanding a caller-owned schedule.
        const BYTES_PER_STEP: usize = size_of::<usize>() + 2 * size_of::<AsianFixing>();
        if fixing_steps.len() > MAX_WORKSPACE_BYTES / BYTES_PER_STEP {
            return Err(Error::Validation(
                "Asian fixing schedule exceeds the workspace budget".into(),
            ));
        }
        let fixings = fixing_steps
            .into_iter()
            .map(|step| AsianFixing {
                step,
                multiplier: 1.,
            })
            .collect();
        Self::from_fixings(option_type, strike, notional, averaging, fixings, history)
    }

    pub(in crate::monte_carlo) fn from_fixings(
        option_type: OptionType,
        strike: f64,
        notional: f64,
        averaging: AveragingMethod,
        fixings: Arc<[AsianFixing]>,
        history: &[f64],
    ) -> Result<Self> {
        validate_f64_finite(strike, "Asian strike")?;
        validate_f64_finite(notional, "Asian quantity")?;
        let count = history
            .len()
            .checked_add(fixings.len())
            .filter(|&n| n > 0 && n as u64 <= (1u64 << 53))
            .ok_or_else(|| {
                Error::Validation("Asian averaging requires between 1 and 2^53 observations".into())
            })?;
        if !fixings.is_sorted_by_key(|row| row.step) {
            return Err(Error::Validation(
                "Asian fixing indices must be nondecreasing".into(),
            ));
        }
        validate_multipliers(&fixings)?;
        let (history, observed_sum) = FixingTotals::from_levels(averaging, history, count)?;
        Ok(Self {
            option_type,
            strike,
            notional,
            averaging,
            fixings,
            calendar: None,
            observed_sum,
            totals: history,
            history,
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
    /// mismatch, or a change after observations have started.
    pub fn with_fixing_multipliers(mut self, multipliers: &[f64]) -> Result<Self> {
        if multipliers.len() != self.fixings.len() || self.totals.count != self.history.count {
            return Err(Error::Validation(
                "Asian multipliers must cover all future fixings before the first observation"
                    .into(),
            ));
        }
        for (row, &scale) in Arc::make_mut(&mut self.fixings).iter_mut().zip(multipliers) {
            row.multiplier = scale;
        }
        validate_multipliers(&self.fixings)?;
        Ok(self)
    }

    /// Read the next node's rows in contractual order without advancing the
    /// cursor. A failed observation leaves both the cursor and totals intact.
    #[inline]
    fn rows_at(&self, step: usize) -> Result<&[AsianFixing]> {
        let next = self.totals.count - self.history.count;
        if next > 0 && step <= self.fixings[next - 1].step {
            return Err(Error::Validation(
                "repeated or out-of-order Asian fixing".into(),
            ));
        }
        let remaining = &self.fixings[next..];
        if let Some(first) = remaining.first()
            && step > first.step
        {
            return Err(Error::Validation(format!(
                "missing Asian fixing at step {}",
                first.step
            )));
        }
        let count = remaining.iter().take_while(|row| row.step == step).count();
        Ok(&remaining[..count])
    }

    #[inline]
    fn observed(&self, spot: f64, rows: &[AsianFixing]) -> Result<FixingTotals> {
        let mut totals = self.totals;
        for row in rows {
            match self.averaging {
                AveragingMethod::Arithmetic => {
                    totals.add_arithmetic(
                        spot,
                        row.multiplier,
                        self.history.count + self.fixings.len(),
                    )?;
                }
                AveragingMethod::Geometric => totals.geometric.add(spot, row.multiplier)?,
            }
        }
        totals.count += rows.len();
        Ok(totals)
    }

    fn complete(&self) -> bool {
        self.totals.count - self.history.count == self.fixings.len()
    }

    fn settlement(&self) -> Result<f64> {
        if !self.complete() {
            return Err(Error::Validation(
                "Asian payoff requires all scheduled fixings".into(),
            ));
        }
        let count = self.totals.count as f64;
        let gap = match self.averaging {
            AveragingMethod::Arithmetic => {
                self.totals.arithmetic_gap(self.strike, self.observed_sum)?
            }
            AveragingMethod::Geometric => self.totals.geometric.gap(count, self.strike)?,
        };
        require_finite_f64(gap, "Asian fixing gap")?;
        Ok(self.option_type.intrinsic(gap, 0.0) * self.notional)
    }
}

impl Payoff for Asian {
    fn observation_dates(&self) -> &[Option<time::Date>] {
        self.calendar.as_deref().unwrap_or_default()
    }

    fn capture_settlement(
        &self,
        step: usize,
        time: f64,
        amount: Money,
        path: &mut crate::monte_carlo::traits::PayoffCapture<'_>,
    ) -> finstack_quant_core::Result<()> {
        super::record_settlement(path, step, time, None, amount, "asian")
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
        // A knot can carry multiple contractual observations with distinct
        // forward multipliers. Read only the rows just applied by on_event.
        let end = self.totals.count - self.history.count;
        let rows = &self.fixings[..end];
        if rows.last().is_some_and(|row| row.step == state.step) {
            let spot = super::require_finite_state(state.spot(), "SPOT", state.step)?;
            let start = rows.partition_point(|row| row.step < state.step);
            for row in &rows[start..] {
                super::record_event(path, state, "asian_fixing", spot * row.multiplier)?;
            }
        }
        Ok(())
    }

    fn supports_lrm_greeks(&self) -> bool {
        self.fixings.first().is_some_and(|row| row.step != 0)
    }

    /// Accumulate the spot fixing when the current step is a fixing step.
    ///
    /// # Errors
    /// Returns an error if `SPOT` is missing or non-finite at a fixing step
    /// or the scaled arithmetic fixing sum overflows.
    #[inline]
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        let rows = self.rows_at(state.step)?;
        if !rows.is_empty() {
            let spot = super::require_finite_state(state.spot(), "SPOT", state.step)?;
            self.totals = self.observed(spot, rows)?;
        }
        Ok(())
    }

    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        Money::from_model_value(self.settlement()?, currency)
    }

    #[inline]
    fn value_amount(&self, currency: Currency) -> finstack_quant_core::Result<f64> {
        super::model_value_amount(self.settlement()?, currency)
    }

    fn snapshot(&self, currency: Currency) -> Result<Option<f64>> {
        self.complete()
            .then(|| super::model_value_amount(self.settlement()?, currency))
            .transpose()
    }

    /// The last contracted fixing step: the engine validates that the time
    /// grid reaches it, so configured fixings can never silently fall off
    /// the grid and shrink the average.
    fn max_event_step(&self) -> Option<usize> {
        self.fixings.last().map(|row| row.step)
    }

    fn reset(&mut self) {
        self.totals = self.history;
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
    ///   historical observations, deterministic multipliers and payoff scale.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for a geometric target or nonpositive history.
    pub(crate) fn new(arithmetic: &Asian) -> Result<Self> {
        if arithmetic.averaging != AveragingMethod::Arithmetic {
            return Err(Error::Validation(
                "Asian paired pricing requires an arithmetic target".to_owned(),
            ));
        }
        if arithmetic.history.count > 0 && arithmetic.history.geometric.base.is_none() {
            return Err(Error::Validation(
                "Asian geometric control requires strictly positive history".into(),
            ));
        }
        let mut arithmetic = arithmetic.clone();
        arithmetic.reset();
        let mut geometric = arithmetic.clone();
        geometric.averaging = AveragingMethod::Geometric;
        Ok(Self {
            arithmetic,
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
    fn observation_dates(&self) -> &[Option<time::Date>] {
        self.arithmetic.observation_dates()
    }

    fn capture_settlement(
        &self,
        step: usize,
        time: f64,
        amount: Money,
        path: &mut crate::monte_carlo::traits::PayoffCapture<'_>,
    ) -> finstack_quant_core::Result<()> {
        self.arithmetic.capture_settlement(step, time, amount, path)
    }

    fn capture(
        &self,
        state: &PathState,
        currency: Currency,
        path: &mut crate::monte_carlo::traits::PayoffCapture<'_>,
    ) -> finstack_quant_core::Result<()> {
        if !path.request().events {
            return Ok(());
        }
        self.arithmetic.capture(state, currency, path)
    }

    fn snapshot(&self, currency: Currency) -> Result<Option<f64>> {
        self.arithmetic.snapshot(currency)
    }

    #[inline]
    fn on_event(&mut self, state: &mut PathState) -> Result<()> {
        // Both accumulators share the identical fixing schedule; look up once
        // and forward the observation directly to both.
        let rows = self.arithmetic.rows_at(state.step)?;
        if !rows.is_empty() {
            let spot = super::require_finite_state(state.spot(), "SPOT", state.step)?;
            if spot <= 0.0 {
                return Err(Error::Validation(
                    "Asian geometric control requires a positive spot".into(),
                ));
            }
            let arithmetic = self.arithmetic.observed(spot, rows)?;
            self.geometric.totals = self.geometric.observed(spot, rows)?;
            self.arithmetic.totals = arithmetic;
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
        self.arithmetic.max_event_step()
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

    fn create_state(step: usize, spot: f64) -> PathState {
        let mut state = PathState::new(step, step as f64 * 0.1);
        state.set(state_keys::SPOT, spot);
        state
    }

    #[test]
    fn averaging_wire_accepts_only_canonical_names() {
        for method in [AveragingMethod::Arithmetic, AveragingMethod::Geometric] {
            let name = method.to_string();
            let wire = serde_json::json!(name);
            assert_eq!(serde_json::to_value(method).unwrap(), wire);
            assert_eq!(
                serde_json::from_value::<AveragingMethod>(wire).unwrap(),
                method
            );
            for invalid in [name.to_uppercase(), name[..3].to_owned()] {
                assert!(serde_json::from_value::<AveragingMethod>(invalid.into()).is_err());
            }
        }
    }

    #[test]
    fn observed_levels_qualify_the_target_and_control_separately() {
        let observed = |method, history: &[f64]| {
            Asian::with_history(OptionType::Call, 0.0, 1.0, method, vec![], history)
        };
        let signed = observed(AveragingMethod::Arithmetic, &[1e16, 1., -1e16]).unwrap();
        assert_eq!(signed.settlement().unwrap(), 1. / 3.);
        assert!(AsianPair::new(&signed).is_err());
        let zero = observed(AveragingMethod::Arithmetic, &[0., 100.]).unwrap();
        assert!(AsianPair::new(&zero).is_err());
        let product = observed(AveragingMethod::Geometric, &[0., 100.]).unwrap();
        assert_eq!(product.settlement().unwrap(), 0.);
        for invalid in [f64::INFINITY, f64::NAN, -1.] {
            assert!(observed(AveragingMethod::Geometric, &[0., invalid]).is_err());
        }
    }

    #[test]
    fn asian_terms_are_finite_and_the_geometric_control_requires_a_positive_spot() {
        let arithmetic = |strike, quantity| {
            Asian::new(
                OptionType::Call,
                strike,
                quantity,
                AveragingMethod::Arithmetic,
                vec![1],
            )
        };
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(arithmetic(invalid, 1.0).is_err());
            assert!(arithmetic(1.0, invalid).is_err());
        }
        let mut paired = AsianPair::new(&arithmetic(-1.0, -2.0).unwrap()).unwrap();
        assert!(paired.on_event(&mut create_state(1, 0.0)).is_err());
        paired.on_event(&mut create_state(1, 2.0)).unwrap();
        assert_eq!(paired.arithmetic.settlement().unwrap(), -6.0);
        assert_eq!(paired.geometric.settlement().unwrap(), -6.0);
    }

    #[test]
    fn arithmetic_gap_keeps_half_a_spacing_before_quantity_scaling() {
        let mut payoff = Asian::with_history(
            OptionType::Call,
            1.0,
            2.0,
            AveragingMethod::Arithmetic,
            vec![1],
            &[1.0],
        )
        .unwrap();
        payoff
            .on_event(&mut create_state(1, 1.0_f64.next_up()))
            .unwrap();
        assert_eq!(payoff.settlement().unwrap(), f64::EPSILON);
    }

    #[test]
    fn observed_correction_survives_cancellation_with_a_future_fixing() {
        let mut call = Asian::with_history(
            OptionType::Call,
            0.,
            1.,
            AveragingMethod::Arithmetic,
            vec![1],
            &[-1e16, 1.],
        )
        .unwrap();
        for _ in 0..2 {
            call.reset();
            call.on_event(&mut create_state(1, 1e16)).unwrap();
            assert_eq!(call.settlement().unwrap(), 1. / 3.);
        }
    }

    #[test]
    fn tied_scaled_levels_match_observed_levels_exactly() {
        let strike = 3e15;
        for direction in [OptionType::Call, OptionType::Put] {
            let mut payoff = Asian::with_history(
                direction,
                strike,
                1.,
                AveragingMethod::Geometric,
                vec![1, 1],
                &[strike, strike],
            )
            .unwrap()
            .with_fixing_multipliers(&[0.3, 0.3])
            .unwrap();
            for _ in 0..2 {
                payoff.reset();
                payoff.on_event(&mut create_state(1, 1e16)).unwrap();
                assert_eq!(payoff.settlement().unwrap(), 0.);
            }
        }
    }

    #[test]
    fn asian_requires_ordered_rows_and_updates_a_whole_node_atomically() {
        let payoff =
            |steps| Asian::new(OptionType::Call, 0., 1., AveragingMethod::Arithmetic, steps);
        assert!(payoff(vec![1, 0]).is_err());
        let mut call = payoff(vec![1, 1])
            .unwrap()
            .with_fixing_multipliers(&[1., 3.])
            .unwrap();
        assert!(call.on_event(&mut create_state(1, f64::MAX)).is_err());
        assert!(call.settlement().is_err());
        call.on_event(&mut create_state(1, 3.)).unwrap();
        assert_eq!(call.settlement().unwrap(), 6.);
    }

    #[test]
    fn representable_arithmetic_averages_survive_oversized_sums_and_products() {
        for observed in 0..=2 {
            let mut call = Asian::with_history(
                OptionType::Call,
                0.,
                1.,
                AveragingMethod::Arithmetic,
                vec![1; 2 - observed],
                &[f64::MAX; 2][..observed],
            )
            .unwrap();
            call.on_event(&mut create_state(1, f64::MAX)).unwrap();
            assert_eq!(call.settlement().unwrap(), f64::MAX);
        }
        // Two individually unrepresentable products cancel. The remaining
        // level contributes one unit to the three-fixing average.
        let mut call = Asian::new(
            OptionType::Call,
            0.75,
            2.,
            AveragingMethod::Arithmetic,
            vec![1, 2, 3],
        )
        .unwrap()
        .with_fixing_multipliers(&[2., 2., 1.])
        .unwrap();
        for _ in 0..2 {
            call.reset();
            for (step, spot) in [(1, f64::MAX), (2, -f64::MAX), (3, 3.)] {
                call.on_event(&mut create_state(step, spot)).unwrap();
            }
            assert_eq!(call.settlement().unwrap(), 0.5);
        }
    }

    #[test]
    fn asian_pair_matches_separate_payoffs_with_history_and_repeated_fixings() {
        for option_type in [OptionType::Call, OptionType::Put] {
            for notional in [1.0, 250.0] {
                let history = &[90.0, 103.0];
                let fixing_steps = vec![0, 2, 2, 4];
                let multipliers = [0.95, 1.0, 1.08, 1.03];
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
                        if step < 4 {
                            assert!(pair.value(Currency::USD).is_err());
                            assert!(pair.control_value(Currency::USD).is_err());
                            assert_eq!(arithmetic.snapshot(Currency::USD).unwrap(), None);
                            continue;
                        }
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
                    assert_eq!(pair.arithmetic.totals.count, 6);
                    assert_eq!(pair.geometric.totals.count, 6);
                }
            }
        }
    }

    #[test]
    fn asian_pair_preserves_fully_observed_payoffs_on_reset() {
        for option_type in [OptionType::Call, OptionType::Put] {
            let observed = |averaging| {
                Asian::with_history(
                    option_type,
                    100.0,
                    1.0,
                    averaging,
                    Vec::new(),
                    &[64.0, 140.0],
                )
                .expect("fully observed contract")
            };
            let arithmetic = observed(AveragingMethod::Arithmetic);
            let geometric = observed(AveragingMethod::Geometric);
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

                let error =
                    Asian::with_history(option_type, 100.0, 1.0, averaging, Vec::new(), &[])
                        .expect_err("empty history does not supply a fixing");
                assert!(matches!(error, Error::Validation(_)));
            }
        }
    }

    #[test]
    fn test_asian_duplicate_fixings_preserve_history_on_reset() {
        let fixing_steps = vec![0, 2, 2];
        let mut call = Asian::with_history(
            OptionType::Call,
            100.0,
            1.0,
            AveragingMethod::Arithmetic,
            fixing_steps.clone(),
            &[90.0],
        )
        .expect("historical and future fixings");
        let mut put = Asian::with_history(
            OptionType::Put,
            120.0,
            1.0,
            AveragingMethod::Arithmetic,
            fixing_steps,
            &[90.0],
        )
        .expect("historical and future fixings");

        for _ in 0..2 {
            call.reset();
            put.reset();
            for (step, spot) in [(0, 100.0), (1, 1_000.0), (2, 140.0)] {
                let mut state = create_state(step, spot);
                call.on_event(&mut state).expect("valid call fixing");
                put.on_event(&mut state).expect("valid put fixing");
            }
            assert_eq!(call.totals.count, 4);
            assert_eq!(put.totals.count, 4);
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
    fn asian_requires_all_distinct_nodes_once_before_settlement() {
        let mut payoff = Asian::new(
            OptionType::Put,
            100.0,
            1.0,
            AveragingMethod::Arithmetic,
            vec![1, 1, 3],
        )
        .unwrap();
        assert!(payoff.on_event(&mut create_state(3, 100.0)).is_err());
        payoff.on_event(&mut create_state(1, 70.0)).unwrap();
        assert!(payoff.on_event(&mut create_state(1, 70.0)).is_err());
        assert!(payoff.value(Currency::USD).is_err());
        assert!(payoff.snapshot(Currency::USD).unwrap().is_none());
        payoff.on_event(&mut create_state(3, 100.0)).unwrap();
        assert_eq!(payoff.snapshot(Currency::USD).unwrap(), Some(20.0));
        assert_eq!(payoff.value(Currency::USD).unwrap().amount(), 20.0);
    }

    #[test]
    fn reset_discards_a_partially_observed_path() {
        let mut asian = Asian::new(
            OptionType::Call,
            100.0,
            1.0,
            AveragingMethod::Arithmetic,
            vec![0, 5, 10],
        )
        .unwrap();
        asian.on_event(&mut create_state(0, 100.0)).unwrap();
        asian.on_event(&mut create_state(5, 110.0)).unwrap();
        asian.reset();
        assert!(asian.snapshot(Currency::USD).unwrap().is_none());
        for step in [0, 5, 10] {
            asian.on_event(&mut create_state(step, 120.0)).unwrap();
        }
        assert_eq!(asian.value_amount(Currency::USD).unwrap(), 20.0);
    }

    #[test]
    fn repeated_asian_fixings_allow_distinct_forward_multipliers() {
        for averaging in [AveragingMethod::Arithmetic, AveragingMethod::Geometric] {
            let mut call =
                Asian::with_history(OptionType::Call, 95.0, 1.0, averaging, vec![2, 2], &[90.0])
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
                assert_eq!(call.totals.count, 3);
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
