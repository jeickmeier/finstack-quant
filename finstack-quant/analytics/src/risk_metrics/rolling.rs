//! Compact right-labelled observation-count rolling return and risk metrics.
//!
//! Centered/scaled incremental states rebuild after 1,024 slides or earlier
//! cancellation. Scalar same-estimator recovery handles inadequate intermediate
//! scales without converting positive risk to measured zero.

use finstack_quant_core::dates::Date;
use finstack_quant_core::math::elementary::{expm1, log1p};
use finstack_quant_core::math::stats::CenterScale;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::{Error, Result};

const ROLLING_KERNEL_RECOMPUTE_INTERVAL: usize = 1024;
// Upper limit of the compensated fit proof, independent of the slide
// count and ticker count.
pub(super) fn certified_width(width: usize) -> bool {
    width <= 1 << 24
}

/// The metric a rolling [`DatedSeries`] carries.
///
/// Serialized as its lowercase name (`"volatility"`, `"sortino"`,
/// `"sharpe"`, `"return"`), which hosts also use as the value-column label.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RollingMetric {
    /// Annualized sample volatility (`Performance::rolling_volatility`).
    Volatility,
    /// Annualized Sortino ratio (`Performance::rolling_sortino`).
    Sortino,
    /// Annualized Sharpe ratio (`Performance::rolling_sharpe`).
    Sharpe,
    /// Compounded simple return over the window (`Performance::rolling_returns`).
    Return,
}

impl RollingMetric {
    /// The metric's wire name, identical to its serde form.
    ///
    /// # Returns
    ///
    /// `"volatility"`, `"sortino"`, `"sharpe"` or `"return"`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Volatility => "volatility",
            Self::Sortino => "sortino",
            Self::Sharpe => "sharpe",
            Self::Return => "return",
        }
    }
}

impl std::fmt::Display for RollingMetric {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A dated time-series column: scalar values aligned with window-end dates.
///
/// Shared carrier type for rolling analytics outputs. Concrete metrics
/// (rolling Sharpe, Sortino, volatility, returns) reuse this struct so they
/// share field names, serde shape, and helper methods; `value_column` names
/// the metric that produced the values.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatedSeries {
    /// Computed metric values, one per completed rolling window. Undefined
    /// estimates (singleton sample risk or a zero-over-zero ratio) are `NaN`;
    /// genuine zero-risk ratios can be signed infinity. JSON preserves each
    /// nonfinite value with the corresponding string sentinel.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64_seq")]
    #[schemars(with = "Vec<finstack_quant_core::wire::NonFiniteF64Wire>")]
    pub values: Vec<f64>,
    /// Window-end dates aligned 1:1 with `values`.
    #[schemars(with = "Vec<finstack_quant_core::wire::DateWire>")]
    pub dates: Vec<Date>,
    /// Metric carried by `values`; hosts use its name as the value-column label.
    pub value_column: RollingMetric,
}

impl DatedSeries {
    /// Allocate an empty series of `metric` with capacity for `cap` points.
    #[inline]
    #[must_use]
    fn with_capacity(metric: RollingMetric, cap: usize) -> Self {
        Self {
            values: Vec::with_capacity(cap),
            dates: Vec::with_capacity(cap),
            value_column: metric,
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct DatedSeriesWire {
    #[serde(with = "finstack_quant_core::wire::non_finite_f64_seq")]
    values: Vec<f64>,
    dates: Vec<Date>,
    value_column: RollingMetric,
}

impl<'de> serde::Deserialize<'de> for DatedSeries {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let wire = DatedSeriesWire::deserialize(deserializer)?;
        validate_alignment(&wire.values, &wire.dates).map_err(serde::de::Error::custom)?;
        let admitted = |value: &f64| match wire.value_column {
            RollingMetric::Volatility => value.is_nan() || (value.is_finite() && *value >= 0.0),
            RollingMetric::Return => value.is_finite() && *value >= -1.0,
            RollingMetric::Sortino | RollingMetric::Sharpe => true,
        };
        if !wire.values.iter().all(admitted) {
            return Err(serde::de::Error::custom(format!(
                "rolling {} holds a value outside its domain: volatility is nonnegative or undefined, and a compounded return is finite and at least -1",
                wire.value_column
            )));
        }
        Ok(Self {
            values: wire.values,
            dates: wire.dates,
            value_column: wire.value_column,
        })
    }
}

fn validate_alignment(values: &[f64], dates: &[Date]) -> Result<()> {
    if values.len() != dates.len() {
        return Err(Error::Validation(
            "Rolling values and dates must have equal lengths".into(),
        ));
    }
    if dates.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(Error::Validation(
            "Rolling dates must be strictly increasing".into(),
        ));
    }
    Ok(())
}

fn validate_request(returns: &[f64], dates: &[Date], window: usize) -> Result<()> {
    validate_alignment(returns, dates)?;
    if window == 0 {
        return Err(Error::Validation("Rolling window must be positive".into()));
    }
    crate::returns::validate_history(returns)
}

fn unavailable(metric: RollingMetric, dates: &[Date]) -> DatedSeries {
    DatedSeries {
        values: vec![f64::NAN; dates.len()],
        dates: dates.to_vec(),
        value_column: metric,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Refit {
    Scheduled,
    Invalid,
    Peak,
    Precision,
}

/// Centered scaled moments. The absolute forward-error bounds are expressed
/// in units of EPSILON in the same coordinates, never in physical squared
/// units.
struct RollingMoments {
    anchor: f64,
    scale: f64,
    inv_scale: f64,
    mean: f64,
    m2: f64,
    peak: f64,
    mean_error: f64,
    m2_error: f64,
}

impl RollingMoments {
    // A numerical fit failure leaves no state to slide. Resolve the
    // affected projection exactly and refit from the next raw window.
    fn fit(window: &[f64]) -> Result<Option<Self>> {
        if !certified_width(window.len()) {
            return Ok(None);
        }
        match Self::rebuild(window) {
            Ok(state) => Ok(Some(state)),
            Err(Error::Internal(_)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    #[inline(never)]
    fn rebuild(window: &[f64]) -> Result<Self> {
        // Rebuild from the raw slice. A physical rounded mean would erase
        // sub-ULP offsets, so keep Core's origin and scaled displacement.
        let fit = CenterScale::fit(window)?;
        let n = fit.count() as f64;
        let exponent = fit.exponent().clamp(-1022, 1023);
        let scale = if fit.is_constant() {
            0.0
        } else {
            f64::from_bits(((exponent + 1023) as u64) << 52)
        };
        // For extreme inputs the exact power of two or its reciprocal may
        // not be representable. Shift both coordinates together. The shift
        // lies in [-51, 1], so its square is an exact normal number.
        let shift = f64::from_bits(((1023 + fit.exponent() - exponent) as u64) << 52);
        let mean = fit.mean_scaled() * shift;
        let m2 = fit.sample_variance_scaled().ok_or_else(|| {
            Error::Internal("Rolling moments require at least two observations".into())
        })? * (n - 1.0)
            * (shift * shift);
        let state = Self {
            anchor: fit.origin(),
            scale,
            inv_scale: if scale > 0.0 { 1.0 / scale } else { 0.0 },
            mean,
            m2,
            peak: m2,
            mean_error: if fit.is_constant() { 0.0 } else { 3.0 * shift },
            m2_error: 5.0 * m2 + 2.0 * (m2 * (m2 + n * mean * mean)).sqrt(),
        };
        if !state.valid() || (state.m2 == 0.0 && !fit.is_constant()) {
            return Err(Error::Internal("Invalid scaled rolling fit".into()));
        }
        Ok(state)
    }

    // Keep divisions off the ordinary path. A trending series can hit
    // a new maximum on every slide, so this remains constant work.
    #[inline(never)]
    fn scale_factors(old: f64, scale: f64) -> (f64, f64) {
        let reciprocal = 1.0 / scale;
        (
            old / scale,
            if reciprocal.is_finite() {
                reciprocal
            } else {
                0.0
            },
        )
    }

    #[cold]
    #[inline(never)]
    fn divide_deltas(outgoing: f64, incoming: f64, scale: f64) -> (f64, f64) {
        (outgoing / scale, incoming / scale)
    }

    #[inline(always)]
    fn slide(&mut self, outgoing: f64, window: &[f64], inv_count: f64) -> Option<Refit> {
        let incoming = window[window.len() - 1];
        let new_delta = incoming - self.anchor;
        if new_delta.abs() > self.scale {
            let (ratio, inv_scale) = Self::scale_factors(self.scale, new_delta.abs());
            // A squared scale ratio can vanish while the ratio itself
            // survives. Do not carry a zeroed moment or uncertainty forward.
            let square = ratio * ratio;
            if self.scale != 0.0 && !square.is_normal() {
                return Some(Refit::Precision);
            }
            self.mean *= ratio;
            self.m2 *= square;
            self.peak *= square;
            self.mean_error =
                self.mean_error * ratio + 2.0 * self.mean.abs() + 32.0 * f64::MIN_POSITIVE;
            self.m2_error = self.m2_error * square + 3.0 * self.m2 + 32.0 * f64::MIN_POSITIVE;
            self.scale = new_delta.abs();
            self.inv_scale = inv_scale;
        }
        if self.scale == 0.0 {
            return None;
        }
        if window.len() <= 3 && self.inv_scale > 0.0 {
            // At widths two and three, a replacement can cancel nearly
            // the entire previous dispersion at every step. Use the exact
            // identity M2 = sum_{i<j} (x_i - x_j)^2 / n in scaled units.
            // The peak and clock still track the same anchored window.
            let coordinate = |x: f64| (x - self.anchor) * self.inv_scale;
            let mut total = coordinate(window[0]) + coordinate(window[1]);
            let ab = (window[0] - window[1]) * self.inv_scale;
            let squares = if window.len() == 2 {
                ab * ab
            } else {
                total += coordinate(incoming);
                let ac = (window[0] - incoming) * self.inv_scale;
                let bc = (window[1] - incoming) * self.inv_scale;
                ab * ab + ac * ac + bc * bc
            };
            self.mean = total * inv_count;
            self.mean_error = 16.0;
            self.m2 = squares * inv_count;
            // This projection has no dependence on earlier estimates.
            // A subnormal reciprocal costs up to two epsilons per
            // coordinate. Include it twice in each squared difference.
            self.m2_error = 16.0 * self.m2 + 32.0 * f64::MIN_POSITIVE;
        } else if outgoing.partial_cmp(&incoming) != Some(std::cmp::Ordering::Equal) {
            self.replace(outgoing, new_delta, inv_count);
        }
        if self.m2 > self.peak {
            self.peak = self.m2;
        }
        if !self.valid() {
            Some(Refit::Invalid)
        } else if self.peak > 0.0 && self.m2 <= f64::EPSILON.sqrt() * self.peak {
            Some(Refit::Peak)
        } else if !self.m2.is_normal() || self.m2_error > 128.0 * self.m2 {
            // At most 64 epsilons of relative error in the square root.
            // The peak safeguard alone cannot limit cancellation error.
            Some(Refit::Precision)
        } else {
            None
        }
    }

    #[inline(always)]
    fn replace(&mut self, outgoing: f64, new_delta: f64, inv_count: f64) {
        let (outgoing, incoming) = if self.inv_scale > 0.0 {
            (
                (outgoing - self.anchor) * self.inv_scale,
                new_delta * self.inv_scale,
            )
        } else {
            Self::divide_deltas(outgoing - self.anchor, new_delta, self.scale)
        };
        // Fixed-size replacement form of the centered Welford recurrence.
        // Evaluate both deviations in the same anchored coordinate system.
        // This avoids a transient (n-1)-point mean and a second M2 rounding.
        let change = incoming - outgoing;
        let old_deviation = outgoing - self.mean;
        self.mean += change * inv_count;
        let new_deviation = incoming - self.mean;
        let deviations = old_deviation + new_deviation;
        let correction = change * deviations;
        self.m2 += correction;

        // Bound absolute errors in units of EPSILON. The common zero
        // anchor / binary scale is exact apart from gradual underflow.
        // A nearest-rounded ordinary operation costs at most 0.51 units
        // on its computed magnitude. Keep both old and new mean errors.
        let previous_error = self.mean_error;
        let drift = change.abs();
        if self.anchor == 0.0 && self.scale.to_bits() & ((1 << 52) - 1) == 0 {
            self.mean_error +=
                0.51 * (3.0 * inv_count * drift + self.mean.abs()) + 32.0 * f64::MIN_POSITIVE;
            // Three |h| terms cover rounding the sum of deviations h,
            // the subtraction giving d, and the final product d*h.
            let deviations_error = previous_error
                + self.mean_error
                + 0.51 * (old_deviation.abs() + new_deviation.abs() + 3.0 * deviations.abs());
            self.m2_error +=
                drift * deviations_error + 0.51 * self.m2.abs() + 256.0 * f64::MIN_POSITIVE;
        } else {
            // General anchor and scale, including subnormal reciprocal.
            let coordinates = 4.0 * (outgoing.abs() + incoming.abs());
            let change_error = coordinates + drift;
            self.mean_error += (change_error + 2.0 * drift) * inv_count
                + self.mean.abs()
                + 32.0 * f64::MIN_POSITIVE;
            let deviations_error = coordinates
                + previous_error
                + self.mean_error
                + old_deviation.abs()
                + new_deviation.abs()
                + deviations.abs();
            self.m2_error += (drift + f64::EPSILON * change_error) * deviations_error
                + deviations.abs() * change_error
                + correction.abs()
                + self.m2.abs()
                + 32.0 * f64::MIN_POSITIVE;
        }
    }

    #[inline]
    fn valid(&self) -> bool {
        (self.mean.abs() <= f64::MAX)
            & (0.0..=f64::MAX).contains(&self.m2)
            & (0.0..=f64::MAX).contains(&self.mean_error)
            & (0.0..=f64::MAX).contains(&self.m2_error)
            & (0.0..=f64::MAX).contains(&self.scale)
            & (0.0..=f64::MAX).contains(&self.inv_scale)
            & (0.0..=f64::MAX).contains(&self.peak)
    }

    // sqrt(1 + x) - 1 = x / (1 + sqrt(1 + x)). The 0.51 factor
    // covers both signs, reciprocal use, and bound-arithmetic rounding.
    #[inline]
    fn sd_error(&self) -> f64 {
        0.51 * self.m2_error / self.m2
    }

    // Sharpe needs the physical sample SD. Charge the reciprocal,
    // product, root and restoration before dividing by that SD.
    #[inline]
    fn sample_sd(&self, inv_dof: f64) -> (f64, f64) {
        (
            self.scale * (self.m2 * inv_dof).sqrt(),
            self.sd_error() + 3.0,
        )
    }

    #[inline]
    fn scaled_sd_with(&self, multiplier: f64) -> f64 {
        self.scale * (self.m2.sqrt() * multiplier)
    }
}

#[inline(always)]
fn moment_series<F>(
    returns: &[f64],
    dates: &[Date],
    window: usize,
    metric: RollingMetric,
    mut evaluate: F,
) -> Result<DatedSeries>
where
    F: FnMut(&[f64], Option<&RollingMoments>, Option<f64>) -> Result<f64>,
{
    let n = returns.len();
    if n < window {
        return Ok(DatedSeries::with_capacity(metric, 0));
    }
    if window == 1 {
        return Ok(unavailable(metric, dates));
    }
    let out_len = n - window + 1;
    let mut values = Vec::with_capacity(out_len);
    // Rebuild operates on finite, bounded normalized displacements and
    // each slide checks the updated mean and second moment. Both metric
    // callbacks can therefore use the state without validating it again.
    let mut state = RollingMoments::fit(&returns[..window])?;
    let mut slides = 0;
    let inv_count = 1.0 / window as f64;
    values.push(evaluate(&returns[..window], state.as_ref(), None)?);
    for (&expired, current) in returns.iter().zip(returns.windows(window).skip(1)) {
        slides += 1;
        // A scheduled rebuild always replaces both states and resets
        // the clock, even when the discarded slide would have collapsed.
        let refit = if slides >= ROLLING_KERNEL_RECOMPUTE_INTERVAL {
            Some(Refit::Scheduled)
        } else {
            match state.as_mut() {
                Some(state) => state.slide(expired, current, inv_count),
                None => Some(Refit::Invalid),
            }
        };
        if refit.is_some() {
            state = RollingMoments::fit(current)?;
            slides = 0;
        }
        // Rebuild any auxiliary running state on the same raw window.
        let outgoing = (slides != 0).then_some(expired);
        values.push(evaluate(current, state.as_ref(), outgoing)?);
    }
    Ok(DatedSeries {
        values,
        dates: dates[window - 1..].to_vec(),
        value_column: metric,
    })
}

/// Frequency-annualized sample SD of one history of at least two observations.
///
/// Uses the moments, error bound and exact fallback of a rolling window.
pub(super) fn sample_volatility(values: &[f64], ann_factor: f64) -> Result<f64> {
    let state = RollingMoments::fit(values)?;
    window_volatility(values, state.as_ref(), ann_factor, |state| {
        state.scale * (state.m2 / (values.len() - 1) as f64).sqrt() * ann_factor.sqrt()
    })
}

#[inline(always)]
fn window_volatility(
    values: &[f64],
    state: Option<&RollingMoments>,
    ann_factor: f64,
    project: impl FnOnce(&RollingMoments) -> f64,
) -> Result<f64> {
    match state {
        Some(state) if state.scale == 0.0 => Ok(0.0),
        Some(state) if state.scale.is_normal() => super::return_based::project_volatility(
            values,
            ann_factor,
            project(state),
            state.sd_error(),
        ),
        _ => super::return_based::exact_volatility(values, ann_factor),
    }
}

/// Frequency-annualized sample SD of each complete trailing window.
pub(crate) fn rolling_volatility(
    returns: &[f64],
    dates: &[Date],
    window: usize,
    ann_factor: f64,
) -> Result<DatedSeries> {
    validate_request(returns, dates, window)?;
    finstack_quant_core::validation::validate_f64_positive(ann_factor, "observation frequency")?;
    let sqrt_inv_denom = if window > 1 {
        (1.0 / (window - 1) as f64).sqrt()
    } else {
        1.0
    };
    let multiplier = sqrt_inv_denom * ann_factor.sqrt();
    moment_series(
        returns,
        dates,
        window,
        RollingMetric::Volatility,
        |values, state, _| {
            window_volatility(values, state, ann_factor, |state| {
                state.scaled_sd_with(multiplier)
            })
        },
    )
}

// Accumulate the actual excesses, avoiding reconstruction from the risk
// anchor. A failed accumulator delegates the whole window to scaled Core.
#[inline(never)]
fn reward_sum(window: &[f64], cash: f64) -> Option<NeumaierAccumulator> {
    let mut sum = NeumaierAccumulator::new();
    for &value in window {
        sum.add(value - cash).ok()?;
    }
    Some(sum)
}

// Removing and adding separately retains small insertions. A failed
// partial operation invalidates the accumulator for this window.
fn slide_reward(
    mut sum: NeumaierAccumulator,
    outgoing: f64,
    incoming: f64,
    cash: f64,
) -> Option<NeumaierAccumulator> {
    let failed_removal = sum.add(cash - outgoing).is_err();
    if failed_removal || sum.add(incoming - cash).is_err() {
        return None;
    }
    Some(sum)
}

/// Arithmetic excess-return Sharpe on already-validated return and date slices.
pub(crate) fn rolling_sharpe_prevalidated(
    returns: &[f64],
    dates: &[Date],
    window: usize,
    ann_factor: f64,
    risk_free_rate: f64,
) -> Result<DatedSeries> {
    let cash = crate::returns::periodic_risk_free_rate(risk_free_rate, ann_factor)?;
    let multiplier = ann_factor.sqrt();
    // Compensated-history allowance in EPSILON units. For ordinary
    // widths this is already covered by project_sharpe's additive term.
    let reward_error = if window > 65_536 {
        let terms = (window as f64) + 2.0 * ROLLING_KERNEL_RECOMPUTE_INTERVAL as f64;
        terms * terms * (75_000.0 * f64::EPSILON)
    } else {
        0.0
    };
    let mut reward: Option<NeumaierAccumulator> = None;
    let inv_count = 1.0 / window as f64;
    let inv_dof = if window > 1 {
        1.0 / (window - 1) as f64
    } else {
        0.0
    };
    moment_series(
        returns,
        dates,
        window,
        RollingMetric::Sharpe,
        // Keep risk and reward in registers across ordinary slides.
        #[inline(always)]
        move |values, state, outgoing| {
            let Some(state) = state else {
                return super::return_based::exact_sharpe(values, cash, ann_factor);
            };
            reward = match (outgoing, reward.take()) {
                (Some(old), Some(sum)) => slide_reward(sum, old, values[window - 1], cash),
                _ => reward_sum(values, cash),
            };
            if let Some(ref sum) = reward
                && (f64::MIN_POSITIVE..=f64::MAX).contains(&state.scale)
                && state.m2_error <= 128.0 * state.m2
            {
                let Ok(total) = sum.get_total() else {
                    return super::return_based::checked_sharpe(values, cash, ann_factor);
                };
                let mean = total * inv_count;
                let (sd, sd_error) = state.sample_sd(inv_dof);
                // By Cauchy-Schwarz, mean |excess| is at most |mean| + SD.
                // Departed terms cancel in pairs. The residual correction
                // rounding over the entire fit history is bounded separately.
                if let Some(ratio) =
                    super::return_based::fast_sharpe(mean, mean.abs() + sd, sd, multiplier)
                {
                    let mut error = sd_error;
                    if reward_error > 0.0 {
                        error += reward_error * (1.0 + multiplier / ratio.abs());
                    }
                    return super::return_based::project_sharpe(
                        values, cash, ann_factor, ratio, error,
                    );
                }
            }
            super::return_based::checked_sharpe(values, cash, ann_factor)
        },
    )
}

struct RollingDownside {
    scale: f64,
    sum: NeumaierAccumulator,
    downside: NeumaierAccumulator,
    peak: f64,
    below: usize,
    above: usize,
    non_finite: bool,
}

impl RollingDownside {
    fn rebuild(window: &[f64], mar: f64) -> Self {
        let scale = window
            .iter()
            .fold(mar.abs(), |scale, value| scale.max(value.abs()));
        // Reserve scale headroom so a gradual trend does not require a full
        // rebuild at every observation. The finite cap still admits f64::MAX.
        let scale = if scale <= f64::MAX / 2.0 {
            scale * 2.0
        } else {
            f64::MAX
        };
        let mut state = Self {
            scale,
            sum: NeumaierAccumulator::new(),
            downside: NeumaierAccumulator::new(),
            peak: 0.0,
            below: 0,
            above: 0,
            non_finite: false,
        };
        if scale > 0.0 {
            for &value in window {
                state.update(value, mar, 1.0);
            }
        }
        state.peak = state.downside.get_total().unwrap_or(f64::NAN);
        if !state.peak.is_finite() {
            state.non_finite = true;
        }
        state
    }

    fn update(&mut self, value: f64, mar: f64, sign: f64) {
        // Sum observation-level differences directly. Subtracting MAR from
        // an already averaged return loses a small but representable reward
        // when every observation lies only a few ulps below a large hurdle.
        let difference = value - mar;
        let excess = if difference.is_finite() {
            difference / self.scale
        } else {
            value / self.scale - mar / self.scale
        };
        if self.sum.add(sign * excess).is_err() {
            self.non_finite = true;
        }
        if value > mar {
            if sign > 0.0 {
                self.above += 1;
            } else {
                self.above -= 1;
            }
        }
        if value < mar {
            if sign > 0.0 {
                self.below += 1;
            } else {
                self.below -= 1;
            }
            let shortfall = -excess;
            if self.downside.add(sign * shortfall * shortfall).is_err() {
                self.non_finite = true;
            }
        }
    }

    fn valid(&self) -> bool {
        if self.non_finite {
            return false;
        }
        let Ok(sum) = self.sum.get_total() else {
            return false;
        };
        let Ok(downside) = self.downside.get_total() else {
            return false;
        };
        sum.is_finite() && downside.is_finite() && downside >= 0.0
    }

    fn slide(&mut self, outgoing: f64, incoming: f64, mar: f64) -> bool {
        if self.scale == 0.0 && incoming == 0.0 {
            return true;
        }
        if incoming.abs() > self.scale {
            return false;
        }
        self.update(incoming, mar, 1.0);
        let Ok(downside_mid) = self.downside.get_total() else {
            self.non_finite = true;
            return false;
        };
        self.peak = self.peak.max(downside_mid);
        self.update(outgoing, mar, -1.0);
        self.valid()
            && self
                .downside
                .get_total()
                .is_ok_and(|d| !(self.peak > 0.0 && d <= f64::EPSILON.sqrt() * self.peak))
    }
}

/// Full-observation downside Sortino with explicit per-observation MAR.
pub(crate) fn rolling_sortino(
    returns: &[f64],
    dates: &[Date],
    window: usize,
    ann_factor: f64,
    mar: f64,
) -> Result<DatedSeries> {
    validate_request(returns, dates, window)?;
    finstack_quant_core::validation::validate_f64_positive(ann_factor, "observation frequency")?;
    if !mar.is_finite() {
        return Err(Error::Validation(
            "Rolling Sortino MAR must be finite".into(),
        ));
    }
    if returns.len() < window {
        return Ok(DatedSeries::with_capacity(RollingMetric::Sortino, 0));
    }
    if window == 1 {
        return Ok(unavailable(RollingMetric::Sortino, dates));
    }
    let mut output = DatedSeries::with_capacity(RollingMetric::Sortino, returns.len() - window + 1);
    let mut state = RollingDownside::rebuild(&returns[..window], mar);
    let mut slides = 0;
    for end in window..=returns.len() {
        let current = &returns[end - window..end];
        if end > window {
            slides += 1;
            if !state.slide(returns[end - window - 1], returns[end - 1], mar)
                || slides >= ROLLING_KERNEL_RECOMPUTE_INTERVAL
            {
                state = RollingDownside::rebuild(current, mar);
                slides = 0;
            }
        }
        if state.below == 0 {
            output.values.push(if state.above == 0 {
                f64::NAN
            } else {
                f64::INFINITY
            });
            output.dates.push(dates[end - 1]);
            continue;
        }
        let downside_sum = state.downside.get_total();
        let downside_normal = downside_sum
            .as_ref()
            .is_ok_and(|&d| d.is_normal() && (d / window as f64).is_normal());
        let downside = downside_sum.map_or(f64::NAN, |d| (d / window as f64).sqrt());
        let reward = state
            .sum
            .get_total()
            .map_or(f64::NAN, |s| s / window as f64);
        let value = (reward / downside) * ann_factor.sqrt();
        // Mean absolute excess equals reward plus twice mean shortfall.
        // RMS bounds that shortfall even with a nonzero MAR. Recheck
        // ambiguous signs against the raw, unscaled observations.
        let reliable = super::return_based::reliable_reward(reward, reward.abs() + 2.0 * downside);
        let value = if !state.valid()
            || !downside_normal
            || downside == 0.0
            || !reliable
            || !value.is_finite()
            || value == 0.0
        {
            super::return_based::sortino(current, mar, ann_factor)?
        } else {
            value
        };
        output.values.push(value);
        output.dates.push(dates[end - 1]);
    }
    Ok(output)
}

fn log_sum(window: &[f64]) -> Result<(NeumaierAccumulator, usize, f64)> {
    let mut sum = NeumaierAccumulator::new();
    let mut terminals = 0;
    let mut abs_sum = 0.0_f64;
    for &value in window {
        if value <= -1.0 {
            terminals += 1;
        } else {
            let lg = log1p(value);
            abs_sum += lg.abs();
            sum.add(lg)?;
        }
    }
    Ok((sum, terminals, abs_sum))
}

/// Compound one nonempty window on its original observations.
fn exact_window_return(window: &[f64]) -> Result<f64> {
    finstack_quant_core::math::growth::compound_total(window)?
        .ok_or_else(|| Error::Internal("rolling return window holds no observations".into()))
}

/// Compounded return from each trailing window's own unit baseline.
pub(crate) fn rolling_returns(
    returns: &[f64],
    dates: &[Date],
    window: usize,
) -> Result<DatedSeries> {
    validate_request(returns, dates, window)?;
    if returns.len() < window {
        return Ok(DatedSeries::with_capacity(RollingMetric::Return, 0));
    }
    let mut output = DatedSeries::with_capacity(RollingMetric::Return, returns.len() - window + 1);
    let (mut state, mut terminals, mut abs_sum) = log_sum(&returns[..window])?;
    let mut slides = 0;
    for end in window..=returns.len() {
        let current = &returns[end - window..end];
        if end > window {
            let incoming = returns[end - 1];
            let outgoing = returns[end - window - 1];
            let mut add_err = false;
            if incoming <= -1.0 {
                terminals += 1;
            } else {
                let lg = log1p(incoming);
                abs_sum += lg.abs();
                add_err |= state.add(lg).is_err();
            }
            if outgoing <= -1.0 {
                terminals -= 1;
            } else {
                add_err |= state.add(-log1p(outgoing)).is_err();
            }
            slides += 1;
            if add_err
                || !abs_sum.is_finite()
                || state.get_total().map_or(true, |v| !v.is_finite())
                || slides >= ROLLING_KERNEL_RECOMPUTE_INTERVAL
            {
                (state, terminals, abs_sum) = log_sum(current)?;
                slides = 0;
            }
        }
        let value = if terminals > 0 {
            -1.0
        } else {
            let total_log = state.get_total()?;
            if total_log.abs() <= 1e-4 * abs_sum || total_log == 0.0 && abs_sum > 0.0 {
                exact_window_return(current)?
            } else {
                let candidate = expm1(total_log);
                if !candidate.is_finite() || candidate <= -1.0 {
                    exact_window_return(current)?
                } else {
                    candidate
                }
            }
        };
        output.values.push(value);
        output.dates.push(dates[end - 1]);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_test_utils::assert::{
        contains_eps, matches_risk, matches_risk_abs, matches_risk_rel,
    };
    use time::{Duration, Month};
    fn dates(count: usize) -> Vec<Date> {
        let start = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        (0..count)
            .map(|i| start + Duration::days(i as i64))
            .collect()
    }

    #[test]
    fn certified_states_enclose_independent_scaled_moments_and_physical_risk() {
        // W4, so the input reciprocal of the sample divisor is RN(1/3).
        // References use exact binary rationals and integer-root bounds
        // prepared separately.
        let check = |state: &RollingMoments, mean: &str, m2: &str, low: &str, high: &str| {
            assert!(contains_eps(
                state.mean,
                state.mean_error,
                false,
                mean,
                mean
            ));
            assert!(contains_eps(state.m2, state.m2_error, false, m2, m2));
            let (sd, radius) = state.sample_sd(0.3333333333333333);
            assert!(contains_eps(sd, radius, true, low, high));
        };
        let shifted = [0.125, 0.25, 0.375, 0.5, 0.875];
        let mut state = RollingMoments::rebuild(&shifted[..4]).unwrap();
        assert_eq!((state.anchor, state.scale), (0.125, 0.5));
        check(
            &state,
            "3/8",
            "5/16",
            "161374306091975703549136/1000000000000000000000000",
            "161374306091975703549137/1000000000000000000000000",
        );
        assert!(state.slide(0.125, &shifted[1..], 0.25).is_none());
        assert_eq!((state.anchor, state.scale), (0.125, 0.75));
        check(
            &state,
            "1/2",
            "7/18",
            "270030862433660842956915/1000000000000000000000000",
            "270030862433660842956916/1000000000000000000000000",
        );
        check_annual_windows(
            &shifted,
            4,
            0.0,
            &[
                (0.1613743060919757, 1.9364916731037085),
                (0.27003086243366087, 1.8516401995451028),
            ],
        );

        let centered = [-0.5, -0.25, 0.5, 1.0, 1.5];
        let mut state = RollingMoments::rebuild(&centered[..4]).unwrap();
        assert_eq!((state.anchor, state.scale), (0.0, 2.0));
        check(
            &state,
            "3/32",
            "91/256",
            "688446318410762752575726/1000000000000000000000000",
            "688446318410762752575727/1000000000000000000000000",
        );
        assert!(state.slide(-0.5, &centered[1..], 0.25).is_none());
        check(
            &state,
            "11/32",
            "107/256",
            "746519702798704882693596/1000000000000000000000000",
            "746519702798704882693597/1000000000000000000000000",
        );
        check_annual_windows(
            &centered,
            4,
            0.0,
            &[
                (0.6884463184107628, 0.2723523897009611),
                (0.7465197027987048, 0.9209401941068135),
            ],
        );

        let tiny = [1.0, 1.0, 1.0, 1.0000000000000002];
        let state = RollingMoments::rebuild(&tiny).unwrap();
        check(
            &state,
            "1/8",
            "3/16",
            "1/9007199254740992",
            "1/9007199254740992",
        );
        check_annual_windows(
            &tiny,
            4,
            0.0,
            &[(1.1102230246251565e-16, 9007199254740992.0)],
        );
    }

    #[test]
    fn fit_domain_and_failed_scale_transfer_require_reconstruction() {
        // More days than the calendar can represent. Exercise the
        // production dispatch predicate without making synthetic dates.
        assert!(certified_width(16_777_216));
        assert!(!certified_width(16_777_217));
        let history = [1e-200, 0.0, 0.0, 0.0, 1.0];
        let mut state = RollingMoments::rebuild(&history[..4]).unwrap();
        assert!(matches!(
            state.slide(1e-200, &history[1..], 0.25),
            Some(Refit::Precision)
        ));
        check_annual_windows(&history, 4, 0.0, &[(5e-201, 0.5), (0.5, 0.5)]);

        let mut state = RollingMoments::rebuild(&[1.0, 0.0, 0.0, 0.0]).unwrap();
        assert!(matches!(
            state.slide(1.0, &[0.0; 4], 0.25),
            Some(Refit::Peak)
        ));
        check_annual_windows(
            &[1.0, 0.0, 0.0, 0.0, 0.0],
            4,
            0.0,
            &[(0.5, 0.5), (0.0, f64::NAN)],
        );
    }

    #[test]
    fn compensated_reward_recovers_expired_large_terms_and_small_insertions() {
        // Exact dyadic sums. Insertion of cash isolates removal, then
        // another slide adds a term smaller than the expired one's ULP.
        let prefix = [9007199254740992.0, 0.0, 0.25, -0.125];
        let sum = reward_sum(&prefix, 0.0).unwrap();
        assert_eq!(sum.get_total().unwrap(), 9007199254740992.0);
        let sum = slide_reward(sum, 9007199254740992.0, 0.0, 0.0).unwrap();
        assert_eq!(sum.get_total().unwrap(), 0.125);
        let sum = slide_reward(sum, 0.0, 0.0625, 0.0).unwrap();
        assert_eq!(sum.get_total().unwrap(), 0.1875);
        let isolated = reward_sum(&[0.25, -0.125, 0.0, 0.0625], 0.0).unwrap();
        assert_eq!(isolated.get_total().unwrap(), 0.1875);
    }

    // Calculated offline at 110 Decimal digits from the exact binary64
    // inputs. Sample dispersion, daily frequency and zero annual cash.
    fn eviction_witness(window: usize, spread: f64, targets: [(f64, f64); 4]) {
        use finstack_quant_core::dates::PeriodKind;
        use time::macros::date;

        let values: Vec<_> = std::iter::once(1.1)
            .chain([0.0, spread].into_iter().cycle())
            .take(window + 3)
            .collect();
        let grid: Vec<_> = (0..=values.len())
            .map(|offset| date!(2023 - 12 - 31) + Duration::days(offset as i64))
            .collect();
        for (start, end) in [(1, window + 1), (0, window + 1), (0, window + 3)] {
            let panel = crate::performance::returns_panel(
                grid[start..=end].to_vec(),
                vec![values[start..end].to_vec()],
                vec!["daily".into()],
                None,
                PeriodKind::Daily,
            );
            let perf = crate::Performance::new(&panel).unwrap();
            let risk = perf.rolling_volatility(0, window).unwrap();
            let ratio = perf.rolling_sharpe(0, window, 0.0).unwrap();
            let expected = &targets[start..=end - window];
            for result in [&risk, &ratio] {
                assert_eq!(result.dates, grid[start + window..=end]);
                assert_eq!(result.values.len(), expected.len());
            }
            assert_eq!(risk.value_column, RollingMetric::Volatility);
            assert_eq!(ratio.value_column, RollingMetric::Sharpe);
            for (i, &(sd, sharpe)) in expected.iter().enumerate() {
                assert!(
                    (risk.values[i] - sd).abs() < 3e-14 && (ratio.values[i] - sharpe).abs() < 1e-12,
                    "first mismatch on {}: {risk:?} {ratio:?}",
                    risk.dates[i],
                );
            }
        }
    }

    #[test]
    fn eviction_w4() {
        eviction_witness(
            4,
            0.0001220703125,
            [
                (8.730656406613175, 7.938428361146968),
                (0.001118792894276328, 13.74772708486752),
                (0.001118792894276328, 13.74772708486752),
                (0.001118792894276328, 13.74772708486752),
            ],
        );
    }

    #[test]
    fn eviction_w63() {
        eviction_witness(
            63,
            0.00006103515625,
            [
                (2.199939018184613, 2.0034956982635457),
                (0.00048828125, 15.5),
                (0.00048828125, 16.0),
                (0.00048828125, 15.5),
            ],
        );
    }

    // Independent 100-digit Decimal worksheet using the exact binary64
    // observations. Annual periods let the cash subtraction remain exact.
    fn check_annual_windows(returns: &[f64], window: usize, cash: f64, expected: &[(f64, f64)]) {
        check_windows(returns, window, 1.0, cash, expected)
    }

    fn check_windows(
        returns: &[f64],
        window: usize,
        frequency: f64,
        annual_cash: f64,
        expected: &[(f64, f64)],
    ) {
        let labels = dates(returns.len());
        let risk = rolling_volatility(returns, &labels, window, frequency).unwrap();
        let ratio =
            rolling_sharpe_prevalidated(returns, &labels, window, frequency, annual_cash).unwrap();
        for result in [&risk, &ratio] {
            assert_eq!(result.dates, labels[window - 1..]);
            assert_eq!(result.values.len(), expected.len());
        }
        for (slide, (&(sd, sharpe), sample)) in
            expected.iter().zip(returns.windows(window)).enumerate()
        {
            for (actual, target) in [
                (risk.values[slide], sd),
                (ratio.values[slide], sharpe),
                (
                    super::super::return_based::volatility(sample, frequency).unwrap(),
                    sd,
                ),
                (
                    super::super::return_based::sharpe(sample, annual_cash, frequency).unwrap(),
                    sharpe,
                ),
            ] {
                // Intersect the independent strict policy with every
                // tighter legacy limit, using exact comparison arithmetic.
                let admitted = if !target.is_normal() {
                    matches_risk(actual, target)
                } else if target.abs() > 1e3 {
                    matches_risk_rel(actual, target, 4, 10_u128.pow(15), true)
                } else if target.abs() <= 1.0 {
                    matches_risk_rel(actual, target, 1, 10_u128.pow(12), true)
                } else {
                    matches_risk_abs(actual, target, 1, 10_u128.pow(12), true)
                };
                assert!(admitted, "slide {slide}: {actual:e} vs {target:e}");
            }
        }
    }

    #[test]
    fn extreme_eviction_preserves_annual_volatility_rounding() {
        // Fraction + 160-digit Decimal, independently rounded with the
        // annual factor inside the square root. A single ULP exceeds 1e-12.
        let returns = [1e50, -0.99, 0.02, 1e10, 1.1, 0.0, 0.0001220703125];
        let targets: [f64; 4] = [
            7.937253933193772e50,
            79372539331.59377,
            79372539328.97447,
            79372539329.02707,
        ];
        let result = rolling_volatility(&returns, &dates(7), 4, 252.0).unwrap();
        assert_eq!(result.dates, dates(7)[3..]);
        assert_eq!(result.values, targets);
        for (window, expected) in returns.windows(4).zip(targets) {
            let scalar = super::super::return_based::volatility(window, 252.0).unwrap();
            assert_eq!(scalar.to_bits(), expected.to_bits());
        }
    }

    #[test]
    fn removal_and_final_total_overflow_recover_on_the_original_window() {
        // The first slide must remove a negative term before inserting
        // another. The transient four-term sum overflows while the final
        // five-term mean, risk and excess ratio remain representable.
        let h = 8.98846567431158e307;
        check_annual_windows(
            &[0., h, h, h, h, 0., h],
            5,
            4.49423283715579e307,
            &[(4.0197640522368353e307, 0.6708203932499369); 3],
        );

        // Two additions of 2^969 leave MAX unchanged but the correction
        // reaches the half-ULP tie at overflow on the second slide's sum.
        let b = 4.9896007738368e291;
        check_annual_windows(
            &[0., f64::MAX, b, b, 0., 0.],
            3,
            0.,
            &[
                (1.0378986153331002e308, 0.5773502691896258),
                (1.0378986153331002e308, 0.5773502691896258),
                (2.880747349923441e291, 1.1547005383792515),
                (2.880747349923441e291, 0.5773502691896257),
            ],
        );
    }

    #[test]
    fn equality_and_neighbors_of_the_peak_reward_and_exact_guards() {
        // W2. The middle difference is exactly 2^-13 of the original
        // spread, hence M2 / peak is exactly sqrt(EPSILON).
        for (x, sd, ratio) in [
            (1.0001220703124998, 8.631674575015396e-5, 11585.944609762655),
            (1.0001220703125, 8.631674575031098e-5, 11585.94460974158),
            (1.0001220703125002, 8.631674575046799e-5, 11585.944609720507),
        ] {
            let half = std::f64::consts::FRAC_1_SQRT_2;
            check_annual_windows(&[0., 1., x], 2, 0., &[(half, half), (sd, ratio)]);
        }

        // At the middle point the rounded product 1e-3*(|mean|+SD)
        // equals the exact mean 0.000152587890625. Equality retries.
        for (lo, hi, sd, ratio) in [
            (
                -0.10763544836507581,
                0.10794062414632581,
                0.15243530273437497,
                0.0010010010010010012,
            ),
            (
                -0.10763544836507583,
                0.10794062414632583,
                0.152435302734375,
                0.001001001001001001,
            ),
            (
                -0.10763544836507585,
                0.10794062414632585,
                0.15243530273437503,
                0.0010010010010010008,
            ),
        ] {
            check_annual_windows(&[lo, hi], 2, 0., &[(sd, ratio)]);
        }
        // With symmetric returns the middle cash value is exactly the
        // rounded 1e-6*(1+cash) ambiguity threshold in Core coordinates.
        for (cash, ratio) in [
            (1.0000010000009997e-6, -1.4142149765880711e-6),
            (1.000001000001e-6, -1.4142149765880715e-6),
            (1.0000010000010001e-6, -1.4142149765880717e-6),
        ] {
            check_annual_windows(
                &[-0.5, 0.5],
                2,
                cash,
                &[(std::f64::consts::FRAC_1_SQRT_2, ratio)],
            );
        }
    }

    #[test]
    fn signed_zero_constant_and_varying_windows_keep_their_classifications() {
        let half = std::f64::consts::FRAC_1_SQRT_2;
        check_annual_windows(
            &[0., -0., -0.5, -0.5, 0.5, 0.5, 0., -0.],
            2,
            0.,
            &[
                (0., f64::NAN),
                (0.3535533905932738, -half),
                (0., f64::NEG_INFINITY),
                (half, 0.),
                (0., f64::INFINITY),
                (0.3535533905932738, half),
                (0., f64::NAN),
            ],
        );
    }

    #[test]
    fn scaled_replacement_alternates_between_exact_cash_and_outlier_risk() {
        // Four ordinary windows have exact mean 0.3125. The outlier
        // enters on slide 4, erasing the squared rescale factor, and
        // leaves on slide 8. Each transition repeats across 256 cycles.
        let history = [0.125, 0.25, 0.375, 0.5, 0.125, 0.25, 0.375, 1e300].repeat(256);
        let ordinary = (0.1613743060919757, 0.0);
        let large = (5e299, 0.5);
        let targets: Vec<_> = [
            ordinary, ordinary, ordinary, ordinary, large, large, large, large,
        ]
        .into_iter()
        .cycle()
        .take(2045)
        .collect();
        check_annual_windows(&history, 4, 0.3125, &targets);
    }

    #[test]
    fn rescaling_recovers_small_risk_after_an_anchor_is_evicted() {
        // In the first case the square of old/new vanishes. In the second
        // it survives in the subnormal band. The large point then leaves.
        for (tiny, sd) in [
            (1e-200, 7.071067811865475e-201),
            (1e-159, 7.071067811865475e-160),
        ] {
            let small = (sd, std::f64::consts::FRAC_1_SQRT_2);
            let large = (0.08838834764831845, std::f64::consts::FRAC_1_SQRT_2);
            check_annual_windows(
                &[0., tiny, 0.125, 0., tiny],
                2,
                0.,
                &[small, large, large, small],
            );
        }
        check_annual_windows(
            &[0.25, 0.25, 0.5, 0.25, 0.25],
            2,
            0.0,
            &[
                (0., f64::INFINITY),
                (0.1767766952966369, 2.1213203435596424),
                (0.1767766952966369, 2.1213203435596424),
                (0., f64::INFINITY),
            ],
        );
    }

    #[test]
    fn excess_recovers_after_compensated_addition_overflow() {
        // The second reward sum exceeds MAX. Its mean, SD and ratio fit.
        check_annual_windows(
            &[0.0, 1e308, 9e307, 0., 0.5],
            2,
            0.0,
            &[
                (7.071067811865476e307, std::f64::consts::FRAC_1_SQRT_2),
                (7.071067811865473e306, 13.435028842544408),
                (6.363961030678928e307, std::f64::consts::FRAC_1_SQRT_2),
                (0.3535533905932738, std::f64::consts::FRAC_1_SQRT_2),
            ],
        );
        // 10^15 plus and minus exactly one quarter.
        check_annual_windows(
            &[
                1e15,
                f64::from_bits(0x430c_6bf5_2634_0002),
                f64::from_bits(0x430c_6bf5_2633_fffe),
                1e15,
            ],
            3,
            1e15,
            &[(0.25, 0.0); 2],
        );
    }

    #[test]
    fn outlier_before_scheduled_rebuild_moves_the_next_rebuild() {
        let mut returns = [0.25, 0.5, 0.75].repeat(700);
        returns[1025] = 1e20;
        // Three windows contain the outlier, with its eviction on slide
        // 1026. The next scheduled reconstruction occurs on slide 2050.
        let mut references = vec![(0.25, 2.0); 2098];
        references[1023..1026].fill((5.773502691896258e19, 0.5773502691896257));
        check_annual_windows(&returns, 3, 0., &references);
    }

    #[test]
    fn reward_reliability_and_ambiguity_boundary_windows() {
        // Either side of the rolling 1e-3 reliability threshold and the
        // 1e-6 scaled Core ambiguity threshold. Independent binary64
        // Decimal references at 100 digits, unit annualization.
        for (hi, risk, ratio) in [
            (0.5014, 0.7080967306802086, 0.0009885655019583944),
            (0.50145, 0.708132086019268, 0.0010238202932951815),
            (0.50000195, 0.7071081600447708, 1.378855534565499e-6),
            (0.50000205, 0.7071082307554489, 1.4495659298050712e-6),
        ] {
            check_annual_windows(&[-0.5, hi, -0.5], 2, 0.0, &[(risk, ratio); 2]);
        }
    }

    #[test]
    fn reward_history_allowance_spans_the_width_boundary() {
        // Independent 110-digit Decimal worksheet. Each window contains
        // one of the two orders of the same two dyadic observations.
        for (width, expected) in [
            (
                65_535,
                [
                    (0.25000190737046096, 1.9999694822472502),
                    (0.25000190737046096, 2.0000000000582085),
                ],
            ),
            (65_536, [(0.25000190737046096, 1.9999847411527294); 2]),
            (
                65_537,
                [
                    (0.25000190731225375, 1.999969483178555),
                    (0.25000190731225375, 2.000000000058205),
                ],
            ),
        ] {
            let input = [0.25, 0.75].repeat(32_769);
            check_annual_windows(&input[..=width], width, 0.0, &expected);
        }
    }

    #[test]
    fn monotone_and_alternating_series_cross_multiple_rebuilds() {
        // Every triple of consecutive positive integers has unit sample
        // deviation, with the middle integer as annual Sharpe.
        let increasing = (1..=4096).map(f64::from).collect::<Vec<_>>();
        let targets = (2..=4095).map(|x| (1.0, f64::from(x))).collect::<Vec<_>>();
        check_annual_windows(&increasing, 3, 0., &targets);
        let alternating = [0.125, 0.375].repeat(2048);
        let references = vec![(0.1767766952966369, std::f64::consts::SQRT_2); 4095];
        check_annual_windows(&alternating, 2, 0., &references);
    }

    #[test]
    fn terminal_return_and_compact_labels() {
        let dates = dates(3);
        let output = rolling_returns(&[0.01, 0.02, -1.0], &dates, 2).expect("valid");
        assert!((output.values[0] - 0.0302).abs() < 1e-15);
        assert_eq!(output.values[1], -1.0);
        assert_eq!(output.dates, dates[1..]);
        assert_eq!(output.value_column, RollingMetric::Return);
        assert!(rolling_returns(&[-1.0, 0.0], &dates[..2], 3).is_err());
        assert!(rolling_returns(&[0.01], &dates[..1], 0).is_err());
        assert!(rolling_returns(&[1.0e308; 2], &dates[..2], 2).is_err());
    }

    // Decimal worksheet, 90 significant digits, exact binary64 inputs,
    // arithmetic excess over sample SD, annualised only after division.
    #[test]
    fn sharpe_reference_cases_cover_scalar_first_slide_and_rebuilt_windows() {
        use super::super::return_based::sharpe;
        for (sample, expected, tolerance) in [
            ([0.01, -0.01, 1e-20], 5.291502622129181e-18, 2e-32),
            ([-0.01, 0.01, -1e-20], -5.291502622129181e-18, 2e-32),
            ([0.01, -0.01, 0.0], 0.0, 0.0),
            ([0.01, 0.02, 0.03], 31.74901573277509, 4e-12),
        ] {
            let scalar = sharpe(&sample, 0.0, 252.0).expect("scalar");
            assert!((scalar - expected).abs() <= tolerance, "{scalar:e}");
            // Each window is a permutation of the same observations, including
            // slides 255..257, 1023..1025 and a second scheduled rebuild.
            let history = sample.repeat(700);
            let result =
                rolling_sharpe_prevalidated(&history, &dates(history.len()), 3, 252.0, 0.0)
                    .expect("rolling");
            assert_eq!(result.values.len(), 2098);
            for (i, value) in result.values.iter().enumerate() {
                assert!(
                    (value - expected).abs() <= tolerance,
                    "slide {i}: {value:e}"
                );
            }
        }
        let outlier =
            rolling_sharpe_prevalidated(&[1e20, 0.01, -0.01, 1e-20], &dates(4), 3, 252.0, 0.0)
                .expect("outlier eviction");
        assert!((outlier.values[0] - 9.16515138991168).abs() <= 4e-14);
        assert!((outlier.values[1] - 5.291502622129181e-18).abs() <= 2e-32);
        let terminal = rolling_sharpe_prevalidated(&[0.01, -0.01, -1.0], &dates(3), 3, 252.0, 0.0)
            .expect("terminal");
        assert!((terminal.values[0] + 9.163776926449742).abs() <= 4e-14);
    }

    #[test]
    fn sharpe_preserves_scaled_quotient_and_zero_risk_outcomes() {
        use super::super::return_based::sharpe;
        let u = f64::from_bits(1);
        for (sample, periods, cash, expected, tolerance) in [
            ([0.0, u], 252.0, 0.0, 11.224972160321824, 4e-14),
            ([0.0, -u], 252.0, 0.0, -11.224972160321824, 4e-14),
            ([0.0, u], 1.0, 0.0, std::f64::consts::FRAC_1_SQRT_2, 3e-16),
            ([0.0, -u], 1.0, 0.0, -std::f64::consts::FRAC_1_SQRT_2, 3e-16),
            (
                [0.01, 0.010000000000000002],
                1.0,
                0.01,
                std::f64::consts::FRAC_1_SQRT_2,
                3e-16,
            ),
            (
                [1e16, 10000000000000002.0],
                252.0,
                0.0,
                1.1224972160321826e17,
                32.0,
            ),
        ] {
            let scalar = sharpe(&sample, cash, periods).expect("scalar");
            let rolling =
                rolling_sharpe_prevalidated(&sample, &dates(2), 2, periods, cash).expect("rolling");
            assert!((scalar - expected).abs() <= tolerance, "{scalar:e}");
            assert!(
                (rolling.values[0] - expected).abs() <= tolerance,
                "{rolling:?}"
            );
        }
        for (sample, expected) in [
            ([0.02, 0.0, 0.010000000000000002], 5.782411586589357e-17),
            ([0.02, 0.0, 0.009999999999999998], -5.782411586589357e-17),
        ] {
            let scalar = sharpe(&sample, 0.01, 1.0).expect("annual cash");
            let rolling =
                rolling_sharpe_prevalidated(&sample, &dates(3), 3, 1.0, 0.01).expect("annual cash");
            for actual in [scalar, rolling.values[0]] {
                assert!((actual - expected).abs() <= 2e-31, "{actual:e}");
            }
        }
        for (sample, expected) in [
            ([0.01, 0.01], f64::INFINITY),
            ([-0.01, -0.01], f64::NEG_INFINITY),
            ([0.0, 0.0], f64::NAN),
        ] {
            let scalar = sharpe(&sample, 0.0, 252.0).expect("scalar");
            let rolling =
                rolling_sharpe_prevalidated(&sample, &dates(2), 2, 252.0, 0.0).expect("rolling");
            for actual in [scalar, rolling.values[0]] {
                assert!(actual == expected || (expected.is_nan() && actual.is_nan()));
            }
        }
    }

    #[test]
    fn validation_precedes_empty_and_singleton_outputs() {
        let dates = dates(2);
        assert!(rolling_volatility(&[0.1], &dates, 5, 252.0).is_err());
        assert!(rolling_volatility(&[0.1, 0.2], &[dates[0]; 2], 5, 252.0).is_err());
        assert!(rolling_volatility(&[], &[], 5, 0.0).is_err());
        assert!(rolling_sharpe_prevalidated(&[], &[], 5, 252.0, -1.0).is_err());
        assert!(
            rolling_sharpe_prevalidated(&[], &[], 5, 252.0, 0.0)
                .expect("empty")
                .values
                .is_empty()
        );
        assert!(rolling_sortino(&[], &[], 5, 252.0, f64::NAN).is_err());
        let series =
            rolling_sharpe_prevalidated(&[0.01, 0.02], &dates, 1, 252.0, 0.0).expect("valid");
        assert_eq!(series.values.len(), 2);
        assert!(series.values.iter().all(|value| value.is_nan()));
        let empty = rolling_sortino(&[], &[], 5, 252.0, 0.0).expect("empty");
        assert!(empty.values.is_empty());
        assert_eq!(empty.value_column, RollingMetric::Sortino);
    }

    #[test]
    fn sortino_distinguishes_exact_cancellation_from_one_ulp_neighbors() {
        // Exact binary64 sums are -2^-58, zero and +2^-58. Independent
        // 155-digit Decimal roots with one downside and 21 observations.
        let labels = dates(22);
        for (loss, target) in [
            (-0.020000000000000004, -6.009258394948636e-16),
            (-0.02, 0.0),
            (-0.019999999999999997, 6.009258394948638e-16),
        ] {
            let mut history = [0.001; 22];
            history[21] = loss;
            let result = rolling_sortino(&history, &labels, 21, 252.0, 0.0).unwrap();
            assert_eq!(result.dates, labels[20..]);
            assert_eq!(result.values.len(), 2);
            assert_eq!(result.values[0], f64::INFINITY);
            let isolated = rolling_sortino(&history[1..], &labels[1..], 21, 252.0, 0.0).unwrap();
            assert_eq!(isolated.dates, labels[21..]);
            assert_eq!(isolated.values.len(), 1);
            for ratio in [
                result.values[1],
                isolated.values[0],
                super::super::return_based::sortino(&history[1..], 0.0, 252.0).unwrap(),
            ] {
                if target == 0.0 {
                    assert_eq!(ratio.to_bits(), 0);
                } else {
                    assert!((ratio - target).abs() < 2e-30);
                }
            }
        }
    }

    #[test]
    fn scaled_risk_survives_underflow_and_outlier_departure() {
        let tiny = 1.0e-200;
        let returns = [0.1, tiny, 0.0, tiny, 0.0];
        let output = rolling_volatility(&returns, &dates(5), 2, 1.0).expect("scaled risk");
        // Independent two-observation sample deviations, no annual scaling.
        let expected = 7.071067811865475e-201;
        assert_eq!(output.dates, dates(5)[1..]);
        assert_eq!(output.values.len(), 4);
        assert!((output.values[0] - 0.07071067811865475).abs() < 1e-14);
        for &value in &output.values[1..] {
            assert!(matches_risk(value, expected), "{value}");
        }
        let output =
            rolling_sortino(&[-tiny, tiny], &dates(2), 2, 1.0, 0.0).expect("scaled downside");
        assert_eq!(output.values[0], 0.0);
        let output =
            rolling_sortino(&[-tiny, 3e-200], &dates(2), 2, 1.0, 0.0).expect("scaled ratio");
        assert!((output.values[0] - std::f64::consts::SQRT_2).abs() < 1e-12);

        let mar = 0.005;
        let returns = [mar - 0.03, mar - 0.01, mar - 1e-18, mar - 1e-18];
        let output = rolling_sortino(&returns, &dates(4), 2, 252.0, mar)
            .expect("small reward relative to MAR");
        // A constant observation below MAR has equal-magnitude reward and
        // downside, however small its difference from the hurdle.
        assert!((output.values[2] + 15.874507866387544).abs() < 1e-12);
    }

    #[test]
    fn requested_ratios_survive_unrequested_annual_mean_overflow() {
        let output = rolling_sharpe_prevalidated(&[0.0, 1.0e308], &dates(2), 2, 12.0, 0.0)
            .expect("representable Sharpe");
        assert!((output.values[0] - 2.449489742783178).abs() < 1e-12);
        let constant = rolling_sharpe_prevalidated(&[1.0e308; 2], &dates(2), 2, 12.0, 0.0)
            .expect("genuine zero risk");
        assert_eq!(constant.values[0], f64::INFINITY);
        let flat = rolling_sortino(&[0.0; 2], &dates(2), 2, 12.0, 0.0).expect("zero-over-zero");
        assert!(flat.values[0].is_nan());
        assert!(rolling_volatility(&[0.0, 1.0e308], &dates(2), 2, 12.0).is_err());
    }

    #[test]
    fn high_offset_and_rebuild_boundary_have_independent_sample_sd() {
        // Decimal sample SD of the exact binary64 observations.
        let returns = [100_000_000.0, 100_000_000.001, 100_000_000.002].repeat(700);
        let output = rolling_volatility(&returns, &dates(2100), 3, 1.0).unwrap();
        assert_eq!(output.dates, dates(2100)[2..]);
        assert_eq!(output.values.len(), 2098);
        let expected = 0.0010000020265579224;
        for value in output.values {
            assert!((value / expected - 1.0).abs() < 1e-10);
        }
    }

    #[test]
    fn restoration_checks_shape_dates_and_preserves_sentinels() {
        let output =
            rolling_sharpe_prevalidated(&[0.0, 0.0], &dates(2), 1, 252.0, 0.0).expect("singleton");
        let json = serde_json::to_value(&output).expect("serialize");
        assert_eq!(json["values"][0], "nan");
        let restored: DatedSeries = serde_json::from_value(json.clone()).expect("restore");
        assert!(restored.values.iter().all(|value| value.is_nan()));
        let mut invalid = json.clone();
        invalid["dates"] = serde_json::json!([]);
        assert!(serde_json::from_value::<DatedSeries>(invalid).is_err());
        let mut invalid = json;
        invalid["dates"][1] = invalid["dates"][0].clone();
        assert!(serde_json::from_value::<DatedSeries>(invalid).is_err());
        let json = serde_json::json!({"values":["inf","-inf"],"dates":["2025-01-01","2025-01-02"],"value_column":"sortino"});
        let restored: DatedSeries = serde_json::from_value(json).expect("infinite ratios");
        assert_eq!(restored.values, [f64::INFINITY, f64::NEG_INFINITY]);
    }

    #[test]
    fn subnormal_rolling_volatility_and_opposing_rolling_returns_match_scalar() {
        let u = f64::from_bits(1);
        let d = dates(3);
        let vol = rolling_volatility(&[0.0, u, 0.0], &d, 2, 252.0).expect("subnormal vol");
        assert_eq!(vol.values, vec![f64::from_bits(11), f64::from_bits(11)]);
        assert_eq!(
            f64::from_bits(11),
            super::super::return_based::volatility(&[0.0, u], 252.0).expect("scalar subnormal vol")
        );

        let cancel = [-0.1, 0.11111111111111112, 1e-17];
        let ret = rolling_returns(&cancel, &d, 2).expect("rolling cancel");
        assert!((ret.values[0] - 7.709882115452477e-19).abs() < 1e-32);
    }
}
