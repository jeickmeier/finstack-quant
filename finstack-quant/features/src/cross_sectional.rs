//! Cross-sectional panel transforms partitioned by timestamp.

use crate::types::{
    at_row, f64_param, finite, impl_op_enum, reject_unknown_params, usize_param, validate_lengths,
    validate_output,
};
use finstack_quant_core::math::scaled::ScaledFloat;
use finstack_quant_core::math::special_functions::standard_normal_inv_cdf;
use finstack_quant_core::math::stats::{
    CenterScale, NORMAL_MAD, RankedOrder, closed_rank, closed_rank_bucket, exact, open_percentile,
    quantile_bounds_sorted, scaled_median_mad_in_place,
};
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Supported cross-sectional transform operation.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CrossSectionalOp {
    /// Population z-score within each partition; `0.0` for constant values.
    Zscore,
    /// Closed-interval percentile rank in `[0, 1]`; ties share the lowest rank.
    Rank,
    /// Open-interval percentile rank using average tied positions.
    PercentileRank,
    /// Integer quantile bucket labels from `0` to `buckets - 1`.
    QuantileBucket,
    /// Difference from partition mean.
    Demean,
    /// Robust z-score using median and MAD with normal-consistency scaling.
    RobustZscore,
    /// Scale finite values to the `[0, 1]` range within each partition.
    MinmaxScale,
    /// Clamp values to explicit lower and upper bounds.
    Clip,
    /// Clamp values to `mean ± sigma * population_std`.
    ClipBySigma,
    /// Map open-interval percentile ranks to standard-normal scores.
    NormalScoreTransform,
    /// Demean signal values and normalize by gross absolute exposure.
    LongShortWeights,
    /// Dollar-neutral, unit-gross weights with a final absolute position cap.
    CapWeights,
    /// Fill missing and non-finite values with a constant.
    FillMissing,
    /// Emit 1.0 for finite inputs and 0.0 otherwise.
    IsFinite,
    /// Emit 1.0 for missing or non-finite inputs and 0.0 otherwise.
    NanMask,
    /// Clamp values to partition quantile bounds.
    Winsorize,
}

impl_op_enum!(
    CrossSectionalOp,
    "cross-sectional",
    [
        Zscore,
        Rank,
        PercentileRank,
        QuantileBucket,
        Demean,
        RobustZscore,
        MinmaxScale,
        Clip,
        ClipBySigma,
        NormalScoreTransform,
        LongShortWeights,
        CapWeights,
        FillMissing,
        IsFinite,
        NanMask,
        Winsorize,
    ]
);

impl CrossSectionalOp {
    /// JSON parameter keys this operation reads; any other key is rejected.
    #[must_use]
    pub fn param_keys(self) -> &'static [&'static str] {
        match self {
            Self::QuantileBucket => &["buckets"],
            Self::Clip | Self::Winsorize => &["lower", "upper"],
            Self::ClipBySigma => &["sigma"],
            Self::CapWeights => &["max_abs"],
            Self::FillMissing => &["value"],
            Self::Zscore
            | Self::Rank
            | Self::PercentileRank
            | Self::Demean
            | Self::RobustZscore
            | Self::MinmaxScale
            | Self::NormalScoreTransform
            | Self::LongShortWeights
            | Self::IsFinite
            | Self::NanMask => &[],
        }
    }
}

/// Transform a value column across entities within each time partition.
///
/// `cap_weights` requires `0 < max_abs <= 1` (default 1). It preserves
/// demeaned-signal signs, allocates gross 0.5 to each side, and redistributes
/// capped exposure proportionally on that side. Infeasible side capacity fails;
/// constant signals produce zeros. Signed zeros tie in all rank operations.
///
/// # Arguments
///
/// * `values` - Row-aligned numeric input values; output preserves this row
///   order after independently transforming each partition. `None` and
///   non-finite values are handled according to the selected operation.
/// * `time_key` - Row-aligned partition labels; length must equal `values`.
///   Each distinct label defines one cross-section transformed independently.
/// * `op` - Typed cross-sectional operation that determines the transform and
///   accepted parameter keys.
/// * `params` - Optional operation-specific JSON parameters; omitted keys use
///   the operation's documented defaults. See [`CrossSectionalOp::param_keys`].
/// * `groups` - Optional row-aligned secondary grouping labels; when provided,
///   length must equal `values` and each `(time_key, group)` pair defines an
///   independent sub-partition without string concatenation.
///
/// # Errors
///
/// Returns a validation error when input lengths differ, operation parameters
/// are malformed, a cap is infeasible, or arithmetic produces a non-finite result.
pub fn transform_cross_sectional(
    values: &[Option<f64>],
    time_key: &[String],
    op: CrossSectionalOp,
    params: Option<&Value>,
    groups: Option<&[String]>,
) -> Result<Vec<Option<f64>>> {
    validate_lengths(values.len(), &[("time_key", time_key.len())])?;
    if let Some(groups) = groups {
        validate_lengths(values.len(), &[("groups", groups.len())])?;
    }
    let op = ResolvedCrossSectionalOp::resolve(op, params)?;
    if let Some(groups) = groups {
        let partitions = crate::index::partition_by(
            time_key
                .iter()
                .zip(groups.iter())
                .map(|(time, group)| (time.as_str(), group.as_str())),
        );
        op.apply_partitions(values, &partitions)
    } else {
        let partitions = crate::index::partition_by(time_key.iter().map(String::as_str));
        op.apply_partitions(values, &partitions)
    }
}

/// A cross-sectional operation with its parameters parsed and validated.
#[derive(Clone, Copy)]
pub(crate) enum ResolvedCrossSectionalOp {
    Zscore,
    Rank,
    PercentileRank,
    QuantileBucket { buckets: usize },
    Demean,
    RobustZscore,
    MinmaxScale,
    Clip { lower: f64, upper: f64 },
    ClipBySigma { sigma: f64 },
    NormalScoreTransform,
    LongShortWeights,
    CapWeights { max_abs: f64 },
    FillMissing { value: f64 },
    IsFinite,
    NanMask,
    Winsorize { lower: f64, upper: f64 },
}

impl ResolvedCrossSectionalOp {
    pub(crate) fn resolve(op: CrossSectionalOp, params: Option<&Value>) -> Result<Self> {
        reject_unknown_params(params, &op.name(), op.param_keys())?;
        Ok(match op {
            CrossSectionalOp::Zscore => Self::Zscore,
            CrossSectionalOp::Rank => Self::Rank,
            CrossSectionalOp::PercentileRank => Self::PercentileRank,
            CrossSectionalOp::QuantileBucket => {
                let buckets = usize_param(params, "buckets", 10)?;
                Self::QuantileBucket { buckets }
            }
            CrossSectionalOp::Demean => Self::Demean,
            CrossSectionalOp::RobustZscore => Self::RobustZscore,
            CrossSectionalOp::MinmaxScale => Self::MinmaxScale,
            CrossSectionalOp::Clip | CrossSectionalOp::Winsorize => {
                let quantiles = matches!(op, CrossSectionalOp::Winsorize);
                let lower = f64_param(
                    params,
                    "lower",
                    if quantiles { 0.01 } else { f64::NEG_INFINITY },
                )?;
                let upper = f64_param(
                    params,
                    "upper",
                    if quantiles { 0.99 } else { f64::INFINITY },
                )?;
                if lower > upper
                    || (quantiles
                        && (!(0.0..=1.0).contains(&lower) || !(0.0..=1.0).contains(&upper)))
                {
                    return Err(Error::Validation(
                        "invalid lower/upper bounds for cross-sectional transform".into(),
                    ));
                }
                if quantiles {
                    Self::Winsorize { lower, upper }
                } else {
                    Self::Clip { lower, upper }
                }
            }
            CrossSectionalOp::ClipBySigma => {
                let sigma = f64_param(params, "sigma", 3.0)?;
                if sigma < 0.0 {
                    return Err(Error::Validation(
                        "clip_by_sigma requires sigma >= 0".into(),
                    ));
                }
                Self::ClipBySigma { sigma }
            }
            CrossSectionalOp::CapWeights => {
                let max_abs = f64_param(params, "max_abs", 1.0)?;
                if !(0.0 < max_abs && max_abs <= 1.0) {
                    return Err(Error::Validation(
                        "cap_weights requires 0 < max_abs <= 1".into(),
                    ));
                }
                Self::CapWeights { max_abs }
            }
            CrossSectionalOp::FillMissing => Self::FillMissing {
                value: f64_param(params, "value", 0.0)?,
            },
            CrossSectionalOp::NormalScoreTransform => Self::NormalScoreTransform,
            CrossSectionalOp::LongShortWeights => Self::LongShortWeights,
            CrossSectionalOp::IsFinite => Self::IsFinite,
            CrossSectionalOp::NanMask => Self::NanMask,
        })
    }

    /// Fill `output` for one partition, whose rows are `indices` in input order.
    fn apply(
        self,
        values: &[Option<f64>],
        indices: &[usize],
        output: &mut [Option<f64>],
        scratch: &mut PartitionScratch,
    ) -> Result<()> {
        let mask = |matched: bool| Some(if matched { 1.0 } else { 0.0 });
        scratch.gather(values, indices);
        let PartitionScratch {
            rows,
            sample,
            work,
            order,
        } = scratch;
        match self {
            // These three also answer for missing rows.
            Self::FillMissing { value } => {
                for &idx in indices {
                    output[idx] = finite(values[idx]).or(Some(value));
                }
                Ok(())
            }
            Self::IsFinite => {
                for &idx in indices {
                    output[idx] = mask(finite(values[idx]).is_some());
                }
                Ok(())
            }
            Self::NanMask => {
                for &idx in indices {
                    output[idx] = mask(finite(values[idx]).is_none());
                }
                Ok(())
            }
            _ if rows.is_empty() => Ok(()),
            Self::Zscore | Self::Demean => {
                write_centered(rows, sample, output, matches!(self, Self::Zscore))
            }
            Self::RobustZscore => {
                work.clone_from(sample);
                let Some(mad) = at_row(rows[0], scaled_median_mad_in_place(work))? else {
                    return Ok(());
                };
                write_rows(rows, sample, output, mad.scorer(NORMAL_MAD)?)
            }
            Self::MinmaxScale => minmax_scale(rows, sample, output),
            Self::Clip { lower, upper } => write_rows(rows, sample, output, |value| {
                Ok(Some(value.clamp(lower, upper)))
            }),
            Self::ClipBySigma { sigma } => clip_by_sigma(rows, sample, sigma, output),
            Self::Winsorize { lower, upper } => {
                work.clone_from(sample);
                work.sort_by(f64::total_cmp);
                let bounds = at_row(rows[0], quantile_bounds_sorted(work, lower, upper))?;
                write_rows(rows, sample, output, |value| {
                    Ok(bounds.map(|(low, high)| value.clamp(low, high)))
                })
            }
            Self::Rank => write_ranks(rows, sample, order, output, |start, _, n| {
                Ok(closed_rank(start, n))
            }),
            Self::PercentileRank => write_ranks(rows, sample, order, output, |start, end, n| {
                Ok(open_percentile(start, end, n))
            }),
            Self::NormalScoreTransform => {
                write_ranks(rows, sample, order, output, |start, end, n| {
                    standard_normal_inv_cdf(open_percentile(start, end, n))
                })
            }
            Self::QuantileBucket { buckets } => {
                write_ranks(rows, sample, order, output, |start, _, n| {
                    closed_rank_bucket(start, n, buckets).map(|bucket| bucket as f64)
                })
            }
            Self::LongShortWeights => {
                if centered_scaled_deviations(rows, sample, &fit(rows, sample)?, work)? {
                    let pairs: Vec<_> = sample.iter().map(|&x| (x, 1.0)).collect();
                    assign_exact_weights(rows, &pairs, output)
                } else {
                    assign_weights(rows, work, output)
                }
            }
            Self::CapWeights { max_abs } => cap_weights(rows, sample, max_abs, output),
        }
    }

    pub(crate) fn apply_partitions<K: Ord>(
        self,
        values: &[Option<f64>],
        partitions: &BTreeMap<K, Vec<usize>>,
    ) -> Result<Vec<Option<f64>>> {
        let mut output = vec![None; values.len()];
        let mut scratch = PartitionScratch::default();
        for indices in partitions.values() {
            self.apply(values, indices, &mut output, &mut scratch)?;
        }
        validate_output(&mut output)?;
        Ok(output)
    }
}

/// Buffers reused from one partition to the next.
#[derive(Default)]
struct PartitionScratch {
    /// Rows with a finite value, in input order.
    rows: Vec<usize>,
    /// Values of `rows`.
    sample: Vec<f64>,
    /// Per-operation workspace: deviations, or a copy of `sample` to reorder.
    work: Vec<f64>,
    order: RankedOrder,
}

impl PartitionScratch {
    fn gather(&mut self, values: &[Option<f64>], indices: &[usize]) {
        self.rows.clear();
        self.sample.clear();
        for &idx in indices {
            if let Some(value) = finite(values[idx]) {
                self.rows.push(idx);
                self.sample.push(value);
            }
        }
    }
}

/// Center and scale of a nonempty partition sample.
pub(crate) fn fit(rows: &[usize], sample: &[f64]) -> Result<CenterScale> {
    at_row(rows[0], CenterScale::fit(sample))
}

/// Write `evaluate` of each eligible value to its own row.
fn write_rows(
    rows: &[usize],
    sample: &[f64],
    output: &mut [Option<f64>],
    mut evaluate: impl FnMut(f64) -> Result<Option<f64>>,
) -> Result<()> {
    for (&row, &value) in rows.iter().zip(sample) {
        output[row] = at_row(row, evaluate(value))?;
    }
    Ok(())
}

/// Write one score per tie group. `score` takes the group's half-open range of
/// zero-based ranks and the partition size.
fn write_ranks(
    rows: &[usize],
    sample: &[f64],
    order: &mut RankedOrder,
    output: &mut [Option<f64>],
    score: impl Fn(usize, usize, usize) -> Result<f64>,
) -> Result<()> {
    order.refill(rows.iter().copied().zip(sample.iter().copied()))?;
    for group in order.tie_groups() {
        let value = score(group.start, group.end, order.len())?;
        for &(row, _) in &order.entries()[group.start..group.end] {
            output[row] = Some(value);
        }
    }
    Ok(())
}

/// Keep the fitted two-part center for ordinary rows. If subtraction nearly
/// cancels, one exact sum per partition recovers the small deviation before
/// either restoring its units or dividing by the population SD.
fn write_centered(
    rows: &[usize],
    sample: &[f64],
    output: &mut [Option<f64>],
    standardize: bool,
) -> Result<()> {
    let fit = fit(rows, sample)?;
    if fit.is_constant() {
        return write_rows(rows, sample, output, |_| Ok(Some(0.0)));
    }
    let sd = fit.population_std_scaled().ok_or_else(|| {
        Error::Validation("population dispersion requires a nonempty partition".into())
    })?;
    let mut exact_center = None;
    let mut exact_moments = None;
    write_rows(rows, sample, output, |value| {
        let d = fit.centered_scaled(value)?;
        let physical = ScaledFloat::normalize(d, fit.exponent());
        if d.abs() <= f64::EPSILON.sqrt()
            || (!standardize && !(-1021..1024).contains(&physical.exponent()))
        {
            let center = match &exact_center {
                Some(center) => center,
                None => exact_center.insert(exact::DyadicCenter::fit(sample, 0)?),
            };
            if !standardize {
                return center.centered(value).map(Some);
            }
            let deviation = center.centered_unscaled(value)?;
            let scale = ScaledFloat::normalize(sd, fit.exponent());
            let score = deviation.div_scaled(scale);
            if !score.is_zero() && score.exponent() <= -1022 {
                // Round the square root directly on the subnormal grid.
                // Separately rounded deviations and SD can lose a half-unit.
                let moments = match &exact_moments {
                    Some(m) => m,
                    None => exact_moments.insert(exact::exact_pair(sample, sample)?),
                };
                let delta = exact::rational(value)? - &moments.mean_x;
                let square = &delta * &delta * exact::rational(sample.len() as f64)? / &moments.sxx;
                return Ok(Some(
                    exact::rational_sqrt(&square)?.copysign(score.significand()),
                ));
            }
            return score.checked_value().map(Some);
        }
        if standardize {
            Ok(Some(d / sd))
        } else {
            physical.checked_value().map(Some)
        }
    })
}

/// Fill `deviations` with each value's distance from the mean, in the scale of
/// `fit`. Return true when the final normalization needs exact arithmetic
/// instead of using the partially populated buffer.
pub(crate) fn centered_scaled_deviations(
    rows: &[usize],
    sample: &[f64],
    fit: &CenterScale,
    deviations: &mut Vec<f64>,
) -> Result<bool> {
    deviations.clear();
    if fit.is_constant() {
        deviations.resize(sample.len(), 0.0);
        return Ok(false);
    }
    deviations.reserve(sample.len());
    let mut gross = 0.0;
    for (&row, &value) in rows.iter().zip(sample) {
        let d = at_row(row, fit.centered_scaled(value))?;
        gross += d.abs();
        deviations.push(d);
    }
    // With a highly skewed book, a one-ulp error in the mean can be
    // replicated across so many rows that net drift exceeds the 32ε check.
    // Refine the small coordinates when gross per name is below 1/16.
    let guard = if gross < sample.len() as f64 / 16.0 {
        1.0 / 16.0
    } else {
        8.0 * f64::EPSILON
    };
    let mut exact_center = None;
    let mut last_tie = None;
    for ((&row, &value), d) in rows.iter().zip(sample).zip(deviations) {
        if d.abs() <= guard {
            if let Some((previous, refined)) = last_tie
                && previous == value.to_bits()
            {
                *d = refined;
                continue;
            }
            let center = match &exact_center {
                Some(center) => center,
                None => exact_center.insert(at_row(
                    row,
                    exact::DyadicCenter::fit(sample, fit.exponent()),
                )?),
            };
            // A normalized deviation has magnitude at most two. If its
            // share of gross could be subnormal, divide exactly first.
            let delta = at_row(row, center.centered_unscaled(value))?;
            *d = delta.at_exponent(fit.exponent());
            if !delta.is_zero() && d.abs() <= 2.0 * sample.len() as f64 * f64::MIN_POSITIVE {
                return Ok(true);
            }
            last_tie = Some((value.to_bits(), *d));
        }
    }
    Ok(false)
}

fn minmax_scale(rows: &[usize], sample: &[f64], output: &mut [Option<f64>]) -> Result<()> {
    let low = sample.iter().copied().fold(f64::INFINITY, f64::min);
    let high = sample.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    // Subtract the minimum directly. Subtracting a common mean first
    // can erase the entire gap between nearby values at the lower end.
    let distance = |value| ScaledFloat::new(value).add_scaled(ScaledFloat::new(-low));
    let range = distance(high);
    write_rows(rows, sample, output, |value| {
        if range.is_zero() {
            return Ok(Some(0.0));
        }
        let share = distance(value).div_scaled(range);
        // Near underflow, rounding the range before division can land on
        // the wrong side of a midpoint. Recover both differences exactly.
        if !share.is_zero() && share.exponent() <= -1022 {
            let low = exact::rational(low)?;
            let fraction = (exact::rational(value)? - &low) / (exact::rational(high)? - low);
            return exact::rational_to_f64(&fraction).map(Some);
        }
        share.checked_value().map(Some)
    })
}

fn clip_by_sigma(
    rows: &[usize],
    sample: &[f64],
    sigma: f64,
    output: &mut [Option<f64>],
) -> Result<()> {
    let fit = fit(rows, sample)?;
    if sigma == 0.0 || fit.is_constant() {
        let mean = at_row(rows[0], crate::types::output_mean(sample))?;
        return write_rows(rows, sample, output, |_| Ok(mean));
    }
    // A population score is bounded by sqrt(n). In particular, a huge
    // finite sigma must never force the width into the input units.
    if sigma >= (sample.len() as f64).sqrt() {
        return write_rows(rows, sample, output, |value| Ok(Some(value)));
    }
    let sd = fit.population_std_scaled().ok_or_else(|| {
        Error::Validation("population dispersion requires a nonempty partition".into())
    })?;
    let (lower, upper) = at_row(rows[0], sigma_bounds(sample, &fit, sd, sigma))?;
    let mut rounded = [None; 2];
    write_rows(rows, sample, output, |value| {
        // Only a bound inside the data range can be requested in input units.
        let x = ScaledFloat::new(value);
        let (bound, is_upper) = if lower.add_scaled(x.neg_scaled()).significand() > 0.0 {
            (lower, false)
        } else if upper.add_scaled(x.neg_scaled()).significand() < 0.0 {
            (upper, true)
        } else {
            return Ok(Some(value));
        };
        let result = &mut rounded[usize::from(is_upper)];
        if result.is_none() {
            *result = Some(round_sigma_bound(sample, sigma, bound, is_upper)?);
        }
        Ok(*result)
    })
}

// Rounding the SD before restoring a subnormal cutoff can cross a
// half-unit boundary. Compare the exact squared band with the distance
// to each rounding midpoint. The scaled calculation supplies the sign.
fn round_sigma_bound(
    sample: &[f64],
    sigma: f64,
    bound: ScaledFloat,
    is_upper: bool,
) -> Result<f64> {
    if bound.is_zero() || bound.exponent() > -1021 {
        return bound.checked_value();
    }
    let moments = exact::exact_pair(sample, sample)?;
    let multiplier = exact::rational(sigma)?;
    let width_sq = moments.sxx * &multiplier * &multiplier / exact::rational(sample.len() as f64)?;
    if moments.mean_x == exact::rational(0.0)? {
        return Ok(exact::rational_sqrt(&width_sq)?.copysign(bound.significand()));
    }
    // Reflect a negative cutoff so the bit patterns increase with magnitude.
    let negative = bound.significand().is_sign_negative();
    let mean = if negative {
        -moments.mean_x
    } else {
        moments.mean_x
    };
    let add_width = is_upper != negative;
    let two = exact::rational(2.0)?;
    let mut lo = 0_u64;
    let mut hi = f64::MAX.to_bits();
    while lo < hi {
        let i = lo.midpoint(hi);
        let left = exact::rational(f64::from_bits(i))?;
        let right = exact::rational(f64::from_bits(i + 1))?;
        let midpoint = (left + right) / &two;
        let distance = &midpoint - &mean;
        let squared = &distance * &distance;
        let order = if add_width && midpoint >= mean {
            width_sq.cmp(&squared)
        } else if !add_width && midpoint <= mean {
            squared.cmp(&width_sq)
        } else {
            mean.cmp(&midpoint)
        };
        if order.is_gt() || (order.is_eq() && i % 2 == 1) {
            lo = i + 1;
        } else {
            hi = i;
        }
    }
    if lo == 0 {
        return Err(Error::Internal(
            "nonzero sigma cutoff underflowed binary64".into(),
        ));
    }
    Ok(f64::from_bits(lo).copysign(bound.significand()))
}

fn sigma_bounds(
    sample: &[f64],
    fit: &CenterScale,
    sd: f64,
    sigma: f64,
) -> Result<(ScaledFloat, ScaledFloat)> {
    let width = ScaledFloat::normalize(sd, fit.exponent()).mul_scaled(ScaledFloat::new(sigma));
    let offset = ScaledFloat::normalize(fit.mean_scaled(), fit.exponent());
    let origin = ScaledFloat::new(fit.origin());
    // Add the origin before rounding subnormal displacements to the input grid.
    let lower = origin.add_scaled(offset.add_scaled(width.neg_scaled()));
    let upper = origin.add_scaled(offset.add_scaled(width));
    let smaller = lower
        .abs()
        .at_exponent(fit.exponent())
        .min(upper.abs().at_exponent(fit.exponent()));
    if smaller > f64::EPSILON.sqrt() {
        return Ok((lower, upper));
    }
    // Cancellation can make the smaller cutoff look like zero even when
    // it should clip a material observation. L * U = mean² - sigma² * Var.
    // Compute that product exactly and divide by the non-cancelling cutoff.
    let moments = exact::exact_pair(sample, sample)?;
    let variance = moments.sxx / exact::rational(sample.len() as f64)?;
    let multiplier = exact::rational(sigma)?;
    let product = &moments.mean_x * &moments.mean_x - &multiplier * &multiplier * variance;
    let product = exact::rational_to_scaled_float(&product)?;
    let mean = exact::rational_to_scaled_float(&moments.mean_x)?;
    if mean.significand() >= 0.0 {
        let upper = mean.add_scaled(width);
        Ok((product.div_scaled(upper), upper))
    } else {
        let lower = mean.add_scaled(width.neg_scaled());
        Ok((lower, product.div_scaled(lower)))
    }
}

/// Normalize before rounding when a ratio or a weight is near underflow.
pub(crate) fn assign_exact_weights(
    rows: &[usize],
    pairs: &[(f64, f64)],
    output: &mut [Option<f64>],
) -> Result<()> {
    let weights = at_row(rows[0], exact::unit_gross_ratios(pairs))?;
    let constant = weights.iter().all(|w| *w == 0.0);
    for (&row, weight) in rows.iter().zip(weights) {
        output[row] = Some(weight);
    }
    if constant {
        return Ok(());
    }
    at_row(rows[0], check_weights(rows, output, 1.0))
}

/// Populate one aligned partition from eligible rows. Both ordinary and
/// inverse-risk signals use the same gross normalization and checks.
pub(crate) fn assign_weights(
    rows: &[usize],
    centered: &[f64],
    output: &mut [Option<f64>],
) -> Result<()> {
    let mut gross = NeumaierAccumulator::new();
    for deviation in centered {
        gross.add(deviation.abs())?;
    }
    let gross = gross.get_total()?;
    if gross == 0.0 {
        for &row in rows {
            output[row] = Some(0.0);
        }
        return Ok(());
    }
    for (&row, &value) in rows.iter().zip(centered) {
        let weight = if value == 0.0 { 0.0 } else { value / gross };
        if value != 0.0 && weight == 0.0 {
            return Err(Error::Validation(format!(
                "nonzero signal weight underflowed at row {row}"
            )));
        }
        output[row] = Some(weight);
    }
    at_row(rows[0], check_weights(rows, output, 1.0))
}

fn check_weights(rows: &[usize], output: &[Option<f64>], cap: f64) -> Result<()> {
    let mut net = NeumaierAccumulator::new();
    let mut total = NeumaierAccumulator::new();
    for &row in rows {
        let weight = output[row]
            .ok_or_else(|| Error::Internal("missing weight for an eligible signal".into()))?;
        if weight.abs() > cap {
            return Err(Error::Internal(
                "signal weight exceeded position cap".into(),
            ));
        }
        net.add(weight)?;
        total.add(weight.abs())?;
    }
    // Centering, compensated reduction and final division each contribute
    // rounding in unit-gross coordinates.
    if net.get_total()?.abs() > 32.0 * f64::EPSILON
        || (total.get_total()? - 1.0).abs() > 8.0 * f64::EPSILON
    {
        return Err(Error::Internal(
            "signal weights failed net or gross conservation".into(),
        ));
    }
    Ok(())
}

fn cap_weights(
    rows: &[usize],
    sample: &[f64],
    max_abs: f64,
    output: &mut [Option<f64>],
) -> Result<()> {
    // A cap can redistribute material weight even to a position smaller
    // than the least subnormal in the largest position's scale. Keep the
    // exponent of every deviation until the uncapped pool is known.
    let center = at_row(rows[0], exact::DyadicCenter::fit(sample, 0))?;
    let mut long = Vec::new();
    let mut short = Vec::new();
    for (idx, (&row, &value)) in rows.iter().zip(sample).enumerate() {
        let deviation = at_row(row, center.centered_unscaled(value))?;
        if deviation.is_zero() {
            output[row] = Some(0.0);
        } else if deviation.significand() > 0.0 {
            long.push((idx, deviation));
        } else {
            short.push((idx, deviation.abs()));
        }
    }
    if long.is_empty() && short.is_empty() {
        return Ok(());
    }
    allocate_side(&mut long, 1.0, max_abs, rows, sample, output)?;
    allocate_side(&mut short, -1.0, max_abs, rows, sample, output)?;
    at_row(rows[0], check_weights(rows, output, max_abs))
}

fn allocate_side(
    side: &mut [(usize, ScaledFloat)],
    sign: f64,
    cap: f64,
    rows: &[usize],
    sample: &[f64],
    output: &mut [Option<f64>],
) -> Result<()> {
    // Compare in the cap's units so that a cap rounded down from exact
    // side capacity is feasible, but the preceding binary64 value is not.
    if side.is_empty() {
        return Err(Error::Validation(
            "cap_weights is infeasible on an empty side".into(),
        ));
    }
    let required = 0.5 / side.len() as f64;
    if cap < required {
        return Err(Error::Validation(
            "cap_weights is infeasible: each signal side must support gross exposure 0.5 at max_abs".into(),
        ));
    }
    if cap.total_cmp(&required).is_eq() {
        for &(idx, _) in side.iter() {
            output[rows[idx]] = Some(sign * cap);
        }
        return Ok(());
    }
    side.sort_by(|(_, a), (_, b)| {
        b.exponent()
            .cmp(&a.exponent())
            .then_with(|| b.significand().total_cmp(&a.significand()))
    });
    // Grow the uncapped suffix from smallest to largest. At index i, m
    // fits iff (0.5 - (i+1)*cap)*m <= cap*sum(smaller). One fused operation
    // retains the remaining gross even if (i+1)*cap rounds to 0.5.
    let mut pool = None;
    let mut scale = side[side.len() - 1].1.exponent();
    let mut suffix = NeumaierAccumulator::new();
    for (i, &(_, magnitude)) in side.iter().enumerate().rev() {
        // Leave room for both the sample count (<= 2^53) and the next
        // multiplication. Rebase only when the current scale needs it.
        if magnitude.exponent() - scale > 512 {
            let tail = ScaledFloat::normalize(suffix.get_total()?, scale);
            scale = magnitude.exponent();
            suffix = NeumaierAccumulator::new();
            suffix.add(tail.at_exponent(scale))?;
        }
        let m = magnitude.at_exponent(scale);
        let after = (-cap).mul_add((i + 1) as f64, 0.5);
        if after * m > cap * suffix.get_total()? {
            break;
        }
        suffix.add(m)?;
        let remaining = (-cap).mul_add(i as f64, 0.5);
        if remaining > 0.0 {
            pool = Some((
                i,
                remaining,
                ScaledFloat::normalize(suffix.get_total()?, scale),
            ));
        }
    }
    let (first, remaining, total) = pool.ok_or_else(|| {
        Error::Validation("no feasible uncapped weights at the requested cap".into())
    })?;
    for &(idx, _) in &side[..first] {
        output[rows[idx]] = Some(sign * cap);
    }
    let active = &side[first..];
    let share = |m: ScaledFloat| m.div_scaled(total).mul_scaled(ScaledFloat::new(remaining));
    if share(active[active.len() - 1].1).exponent() <= -1021 {
        // At a subnormal midpoint the omitted low bits of the pool can
        // decide which lattice point wins. Reconstruct the active side in
        // original units, including the exact remaining cap budget.
        let mean = exact::sum(sample)? / exact::rational(sample.len() as f64)?;
        let tail: Vec<_> = active.iter().map(|&(idx, _)| sample[idx]).collect();
        let mass = exact::sum(&tail)? - &mean * exact::rational(tail.len() as f64)?;
        let budget = exact::rational(0.5)? - exact::rational(first as f64)? * exact::rational(cap)?;
        for &(idx, _) in active {
            let weight = (exact::rational(sample[idx])? - &mean) * &budget / &mass;
            let w = at_row(rows[idx], exact::rational_to_f64(&weight))?;
            output[rows[idx]] = Some(sign * w.min(cap));
        }
    } else {
        for &(idx, magnitude) in active {
            let w = at_row(rows[idx], share(magnitude).checked_value())?;
            output[rows[idx]] = Some(sign * w.min(cap));
        }
    }
    Ok(())
}
