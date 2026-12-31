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
use finstack_quant_core::math::scaled::ScaledFloat;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::math::{MAX_WORKSPACE_BYTES, stable_positive_log_ratio};
use finstack_quant_core::money::Money;
use finstack_quant_core::validation::validate_f64_finite;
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

    fn amount(&self, count: f64, option: OptionType, strike: f64, quantity: f64) -> Result<f64> {
        let base = self
            .base
            .ok_or_else(|| Error::Validation("missing Asian geometric fixings".into()))?;
        let mean = self.log_ratios.get_total()? / count;
        if base == 0.0 || mean == 0.0 {
            return super::vanilla::option_amount(option, base, strike, quantity);
        }
        if strike > 0.0 {
            let relative = stable_positive_log_ratio(base, strike)? + mean;
            if relative.abs() < 0.5 {
                return ScaledFloat::new(strike)
                    .mul_scaled(ScaledFloat::new(option.intrinsic(relative.exp_m1(), 0.0)))
                    .mul_scaled(ScaledFloat::new(quantity))
                    .checked_value();
            }
        }
        // The log ratio spans at most three binary64 log magnitudes
        // (spot, multiplier and base). Its fourth root always fits.
        let root = ScaledFloat::new((mean * 0.25).exp());
        let half = root.mul_scaled(root);
        let level = ScaledFloat::new(base).mul_scaled(half.mul_scaled(half));
        let gap = level.add_scaled(ScaledFloat::new(-strike));
        if option.intrinsic(gap.significand(), 0.) == 0.0 {
            return Ok(0.);
        }
        gap.abs()
            .mul_scaled(ScaledFloat::new(quantity))
            .checked_value()
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(in crate::monte_carlo) struct FixingTotals {
    arithmetic: super::accumulator::ScaledAccumulator,
    geometric: GeometricTotal,
    count: usize,
}

impl FixingTotals {
    fn add_arithmetic(&mut self, spot: f64, multiplier: f64) {
        let level = ScaledFloat::new(spot);
        if multiplier.to_bits() == 1.0_f64.to_bits() {
            self.arithmetic.add(level);
        } else {
            for term in level.mul_exact(ScaledFloat::new(multiplier)) {
                self.arithmetic.add(term);
            }
        }
    }

    fn arithmetic_amount(mut self, option: OptionType, strike: f64, quantity: f64) -> Result<f64> {
        // Subtract n*K before dividing. Preserve the product residual and
        // apply quantity before materializing the amount in ordinary units.
        let count = ScaledFloat::new(self.count as f64);
        for term in ScaledFloat::new(-strike).mul_exact(count) {
            self.arithmetic.add(term);
        }
        let gap = self.arithmetic.sum();
        let pays = match option {
            OptionType::Call => gap.significand() > 0.0,
            OptionType::Put => gap.significand() < 0.0,
        };
        if !pays {
            return Ok(0.0);
        }
        gap.abs()
            .div_scaled(count)
            .mul_scaled(ScaledFloat::new(quantity))
            .checked_value()
    }

    fn from_levels(method: AveragingMethod, levels: &[f64]) -> Result<Self> {
        let mut totals = Self {
            count: levels.len(),
            ..Self::default()
        };
        if method == AveragingMethod::Arithmetic {
            for &level in levels {
                validate_f64_finite(level, "Asian historical fixing")?;
                totals.add_arithmetic(level, 1.0);
            }
            if levels.iter().any(|&level| level <= 0.0) {
                return Ok(totals);
            }
        }
        for &level in levels {
            totals.geometric.add(level, 1.0)?;
        }
        Ok(totals)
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
    observed_levels: Arc<[f64]>,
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
        let totals = Self::validate_schedule(averaging, &fixings, history)?;
        let observed_levels = Arc::from(history);
        Ok(Self {
            option_type,
            strike,
            notional,
            averaging,
            fixings,
            calendar: None,
            observed_levels,
            totals,
            history: totals,
        })
    }

    // Shared with result restoration, where the payoff need not be allocated.
    pub(in crate::monte_carlo) fn validate_schedule(
        averaging: AveragingMethod,
        fixings: &[AsianFixing],
        history: &[f64],
    ) -> Result<FixingTotals> {
        history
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
        validate_multipliers(fixings)?;
        let retained = size_of_val(history) as u128 * 2 + size_of_val(fixings) as u128;
        if retained > MAX_WORKSPACE_BYTES as u128 {
            return Err(Error::Validation(
                "Asian history and fixing rows exceed workspace".into(),
            ));
        }
        FixingTotals::from_levels(averaging, history)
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
                    totals.add_arithmetic(spot, row.multiplier);
                }
                AveragingMethod::Geometric => totals.geometric.add(spot, row.multiplier)?,
            }
        }
        totals.count += rows.len();
        // An oversized sum may still cancel or fit after scaling. Validate
        // its final amount before committing the last node as a group.
        if totals.count == self.history.count + self.fixings.len()
            && self.averaging == AveragingMethod::Arithmetic
            && totals.arithmetic.sum().exponent() > 1024
        {
            totals
                .arithmetic_amount(self.option_type, self.strike, self.notional)
                .map_err(|err| {
                    Error::Validation(format!(
                        "Asian arithmetic fixing sum cannot settle after quantity scaling: {err}"
                    ))
                })?;
        }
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
        match self.averaging {
            AveragingMethod::Arithmetic => {
                self.totals
                    .arithmetic_amount(self.option_type, self.strike, self.notional)
            }
            AveragingMethod::Geometric => {
                self.totals
                    .geometric
                    .amount(count, self.option_type, self.strike, self.notional)
            }
        }
    }
}

impl Payoff for Asian {
    observation_methods!("asian");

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
                let level = spot * row.multiplier;
                path.event(
                    "asian_fixing",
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

    /// Value the matched geometric contract under the actual constant-volatility process.
    ///
    /// # Arguments
    ///
    /// * `process` - GBM law supplying annual decimal volatility and cumulative log carry.
    /// * `spot` - Positive initial spot in the strike units.
    /// * `grid` - Exact simulated knots in years, ending at payment.
    /// * `discount` - Payment-to-origin factor, strictly positive.
    /// * `currency` - Settlement currency shared by the arithmetic and geometric payoffs.
    pub(crate) fn expectation(
        &self,
        process: &crate::monte_carlo::process::gbm::GbmProcess,
        spot: f64,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
        discount: f64,
        currency: Currency,
    ) -> Result<Money> {
        use crate::closed_form::{AsianPriceParams, AsianProjection, asian_option_price};
        use crate::monte_carlo::discretization::exact::gbm_spot;
        let payoff = &self.geometric;
        let origin = payoff.fixings.partition_point(|row| row.step == 0);
        let observed = payoff.observed_levels.len() + origin;
        let projected = payoff.fixings.len() - origin;
        let bytes = size_of_val(payoff.observed_levels.as_ref()) as u128
            + size_of_val(payoff.fixings.as_ref()) as u128
            + observed as u128 * size_of::<f64>() as u128
            + projected as u128 * size_of::<AsianProjection>() as u128;
        let budget = || Error::Validation("geometric control schedule exceeds workspace".into());
        if bytes > MAX_WORKSPACE_BYTES as u128 {
            return Err(budget());
        }
        let mut observed_fixings = Vec::new();
        observed_fixings
            .try_reserve_exact(observed)
            .map_err(|_| budget())?;
        observed_fixings.extend_from_slice(&payoff.observed_levels);
        let mut projected_fixings = Vec::new();
        projected_fixings
            .try_reserve_exact(projected)
            .map_err(|_| budget())?;
        for row in payoff.fixings.iter() {
            let time = grid.get_time(row.step)?;
            if row.step == 0 {
                observed_fixings.push(spot * row.multiplier);
            } else {
                let carry = match process.drift_schedule() {
                    Some(schedule) => schedule.log_drift_increment(0., time)?,
                    None => process.drift_rate() * time,
                };
                let forward = gbm_spot(spot, carry)? * row.multiplier;
                projected_fixings.push(AsianProjection { time, forward });
            }
        }
        let premium = asian_option_price(&AsianPriceParams {
            strike: payoff.strike,
            option_type: payoff.option_type,
            averaging: AveragingMethod::Geometric,
            volatility: process.volatility(),
            payment_time: grid.get_time(grid.get_num_steps())?,
            payment_df: discount,
            observed_fixings,
            projected_fixings,
        })?;
        Money::from_model_value(premium * payoff.notional, currency)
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
#[path = "tests/asian.rs"]
mod tests;
