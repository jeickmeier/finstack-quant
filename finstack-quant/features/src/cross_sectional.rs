//! Cross-sectional panel transforms partitioned by timestamp.

use crate::types::{
    f64_param, finite, impl_op_enum, reject_unknown_params, usize_param, validate_lengths,
    validate_output,
};
use finstack_quant_core::math::special_functions::standard_normal_inv_cdf;
use finstack_quant_core::math::stats::{mean, population_std, quantile_sorted};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// Supported cross-sectional transform operation.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Deserialize, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
) -> Result<Vec<Option<f64>>> {
    validate_lengths(values.len(), &[("time_key", time_key.len())])?;
    let op = ResolvedCrossSectionalOp::resolve(op, params)?;
    let partitions = crate::index::partition_by(time_key.iter().map(String::as_str));
    op.apply_partitions(values, &partitions)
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
            CrossSectionalOp::QuantileBucket => Self::QuantileBucket {
                buckets: usize_param(params, "buckets", 10)?,
            },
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

    pub(crate) fn apply(
        self,
        values: &[Option<f64>],
        indices: &[usize],
        output: &mut [Option<f64>],
    ) -> Result<()> {
        match self {
            Self::Zscore => zscore(values, indices, output)?,
            Self::Rank => ranked(values, indices, output, RankMode::ClosedPercentile),
            Self::PercentileRank => ranked(values, indices, output, RankMode::OpenPercentile),
            Self::QuantileBucket { buckets } => quantile_bucket(values, indices, buckets, output),
            Self::Demean => demean(values, indices, output)?,
            Self::RobustZscore => robust_zscore(values, indices, output)?,
            Self::MinmaxScale => minmax_scale(values, indices, output),
            Self::Clip { lower, upper } => clip(values, indices, lower, upper, output),
            Self::ClipBySigma { sigma } => clip_by_sigma(values, indices, sigma, output)?,
            Self::Winsorize { lower, upper } => winsorize(values, indices, lower, upper, output)?,
            Self::NormalScoreTransform => normal_score_transform(values, indices, output)?,
            Self::LongShortWeights => long_short_weights(values, indices, output)?,
            Self::CapWeights { max_abs } => cap_weights(values, indices, max_abs, output)?,
            Self::FillMissing { value } => fill_missing(values, indices, value, output),
            Self::IsFinite => finite_mask(values, indices, false, output),
            Self::NanMask => finite_mask(values, indices, true, output),
        }
        Ok(())
    }

    pub(crate) fn apply_partitions<K: Ord>(
        self,
        values: &[Option<f64>],
        partitions: &BTreeMap<K, Vec<usize>>,
    ) -> Result<Vec<Option<f64>>> {
        let mut output = vec![None; values.len()];
        for indices in partitions.values() {
            self.apply(values, indices, &mut output)?;
        }
        validate_output(&output)?;
        Ok(output)
    }
}

fn finite_partition(values: &[Option<f64>], indices: &[usize]) -> Vec<(usize, f64)> {
    indices
        .iter()
        .filter_map(|idx| finite(values[*idx]).map(|value| (*idx, value)))
        .collect()
}

fn centered_deviations(values: &[f64]) -> Result<Vec<f64>> {
    let Some(&first) = values.first() else {
        return Ok(Vec::new());
    };
    let overflow = values.iter().any(|&v| !(v - first).is_finite());
    if overflow {
        let scale = values.iter().copied().map(f64::abs).fold(0.0, f64::max);
        let scaled: Vec<f64> = values.iter().map(|&v| v / scale).collect();
        let center = mean(&scaled)?.unwrap_or(0.0);
        Ok(scaled.into_iter().map(|v| v - center).collect())
    } else {
        let shifted: Vec<f64> = values.iter().map(|&v| v - first).collect();
        let center = mean(&shifted)?.unwrap_or(0.0);
        Ok(shifted.into_iter().map(|v| v - center).collect())
    }
}

fn zscore(values: &[Option<f64>], indices: &[usize], output: &mut [Option<f64>]) -> Result<()> {
    let finite_values = finite_partition(values, indices);
    let sample = finite_values
        .iter()
        .map(|(_, value)| *value)
        .collect::<Vec<_>>();
    let Some(center) = mean(&sample)? else {
        return Ok(());
    };
    let Some(std) = population_std(&sample)? else {
        return Ok(());
    };
    for (idx, value) in finite_values {
        output[idx] = if std <= 0.0 {
            Some(0.0)
        } else {
            let diff = value - center;
            Some(if diff.is_finite() {
                diff / std
            } else {
                value / std - center / std
            })
        };
    }
    Ok(())
}

fn demean(values: &[Option<f64>], indices: &[usize], output: &mut [Option<f64>]) -> Result<()> {
    let finite_values = finite_partition(values, indices);
    let sample = finite_values
        .iter()
        .map(|(_, value)| *value)
        .collect::<Vec<_>>();
    let Some(mean) = mean(&sample)? else {
        return Ok(());
    };
    for (idx, value) in finite_values {
        output[idx] = Some(value - mean);
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum RankMode {
    ClosedPercentile,
    OpenPercentile,
}

fn ranked(values: &[Option<f64>], indices: &[usize], output: &mut [Option<f64>], mode: RankMode) {
    for (idx, rank) in partition_ranks(values, indices, mode) {
        output[idx] = Some(rank);
    }
}

fn partition_ranks(values: &[Option<f64>], indices: &[usize], mode: RankMode) -> Vec<(usize, f64)> {
    let mut finite_values = finite_partition(values, indices);
    finite_values.sort_by(|left, right| {
        left.1
            .total_cmp(&right.1)
            .then_with(|| left.0.cmp(&right.0))
    });
    let n = finite_values.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        let rank = match mode {
            RankMode::ClosedPercentile => 0.0,
            RankMode::OpenPercentile => 0.5,
        };
        return vec![(finite_values[0].0, rank)];
    }

    let mut output = Vec::with_capacity(n);
    let mut pos = 0;
    while pos < n {
        let mut end = pos + 1;
        while end < n && finite_values[end].1.total_cmp(&finite_values[pos].1) == Ordering::Equal {
            end += 1;
        }
        let percentile = match mode {
            RankMode::ClosedPercentile => pos as f64 / (n - 1) as f64,
            RankMode::OpenPercentile => {
                let avg_pos = (pos + end - 1) as f64 / 2.0;
                (avg_pos + 1.0) / (n + 1) as f64
            }
        };
        for (idx, _) in &finite_values[pos..end] {
            output.push((*idx, percentile));
        }
        pos = end;
    }
    output
}

fn quantile_bucket(
    values: &[Option<f64>],
    indices: &[usize],
    buckets: usize,
    output: &mut [Option<f64>],
) {
    for (idx, rank) in partition_ranks(values, indices, RankMode::ClosedPercentile) {
        let bucket = (rank * buckets as f64).floor().min((buckets - 1) as f64);
        output[idx] = Some(bucket);
    }
}

fn robust_zscore(
    values: &[Option<f64>],
    indices: &[usize],
    output: &mut [Option<f64>],
) -> Result<()> {
    let finite_values = finite_partition(values, indices);
    let mut sample = finite_values
        .iter()
        .map(|(_, value)| *value)
        .collect::<Vec<_>>();
    let scale = sample
        .iter()
        .copied()
        .map(f64::abs)
        .fold(0.0, f64::max)
        .max(f64::MIN_POSITIVE);
    for value in &mut sample {
        *value /= scale;
    }
    sample.sort_by(f64::total_cmp);
    let Some(center) = quantile_sorted(&sample, 0.5)? else {
        return Ok(());
    };
    let mut deviations = sample
        .iter()
        .map(|value| (*value - center).abs())
        .collect::<Vec<_>>();
    deviations.sort_by(f64::total_cmp);
    let Some(mad) = quantile_sorted(&deviations, 0.5)? else {
        return Ok(());
    };
    for (idx, value) in finite_values {
        output[idx] = if mad <= 0.0 {
            Some(0.0)
        } else {
            Some(crate::types::PHI_INV_075 * (value / scale - center) / mad)
        };
    }
    Ok(())
}

fn minmax_scale(values: &[Option<f64>], indices: &[usize], output: &mut [Option<f64>]) {
    let finite_values = finite_partition(values, indices);
    let Some(((_, first), rest)) = finite_values.split_first() else {
        return;
    };
    let scale = finite_values
        .iter()
        .map(|(_, v)| v.abs())
        .fold(0.0, f64::max);
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let mut min_value = *first / scale;
    let mut max_value = *first / scale;
    for (_, value) in rest {
        min_value = min_value.min(*value / scale);
        max_value = max_value.max(*value / scale);
    }
    let range = max_value - min_value;
    for (idx, value) in finite_values {
        output[idx] = if range <= 0.0 {
            Some(0.0)
        } else {
            Some((value / scale - min_value) / range)
        };
    }
}

fn clip(
    values: &[Option<f64>],
    indices: &[usize],
    lower: f64,
    upper: f64,
    output: &mut [Option<f64>],
) {
    for (idx, value) in finite_partition(values, indices) {
        output[idx] = Some(value.clamp(lower, upper));
    }
}

fn clip_by_sigma(
    values: &[Option<f64>],
    indices: &[usize],
    sigma: f64,
    output: &mut [Option<f64>],
) -> Result<()> {
    let finite_values = finite_partition(values, indices);
    let sample = finite_values
        .iter()
        .map(|(_, value)| *value)
        .collect::<Vec<_>>();
    let Some(center) = mean(&sample)? else {
        return Ok(());
    };
    let Some(std) = population_std(&sample)? else {
        return Ok(());
    };
    let lower = center - sigma * std;
    let upper = center + sigma * std;
    if !lower.is_finite() || !upper.is_finite() {
        return Err(Error::Validation("non-finite clip_by_sigma bounds".into()));
    }
    for (idx, value) in finite_values {
        output[idx] = Some(value.clamp(lower, upper));
    }
    Ok(())
}

fn normal_score_transform(
    values: &[Option<f64>],
    indices: &[usize],
    output: &mut [Option<f64>],
) -> Result<()> {
    for (idx, rank) in partition_ranks(values, indices, RankMode::OpenPercentile) {
        output[idx] = Some(standard_normal_inv_cdf(rank)?);
    }
    Ok(())
}

fn long_short_weights(
    values: &[Option<f64>],
    indices: &[usize],
    output: &mut [Option<f64>],
) -> Result<()> {
    let finite_values = finite_partition(values, indices);
    let sample: Vec<_> = finite_values.iter().map(|(_, value)| *value).collect();
    let centered = centered_deviations(&sample)?;
    let gross = centered.iter().map(|value| value.abs()).sum::<f64>();
    for ((idx, _), weight) in finite_values.iter().zip(centered) {
        output[*idx] = Some(if gross > 0.0 { weight / gross } else { 0.0 });
    }
    Ok(())
}

fn cap_weights(
    values: &[Option<f64>],
    indices: &[usize],
    max_abs: f64,
    output: &mut [Option<f64>],
) -> Result<()> {
    let finite_values = finite_partition(values, indices);
    let sample: Vec<_> = finite_values.iter().map(|(_, value)| *value).collect();
    let centered = centered_deviations(&sample)?;
    let mut long = Vec::new();
    let mut short = Vec::new();
    for ((idx, _), value) in finite_values.iter().zip(centered) {
        output[*idx] = Some(0.0);
        if value > 0.0 {
            long.push((*idx, value));
        } else if value < 0.0 {
            short.push((*idx, -value));
        }
    }
    if long.is_empty() && short.is_empty() {
        return Ok(());
    }
    for (side, sign) in [(&mut long, 1.0), (&mut short, -1.0)] {
        if (side.len() as f64) * max_abs < 0.5 {
            return Err(Error::Validation(
                "cap_weights is infeasible: each signal side must support gross exposure 0.5 at max_abs".into(),
            ));
        }
        side.sort_by(|left, right| right.1.total_cmp(&left.1));
        // Suffix sums avoid cancellation when a dominant position is capped.
        let mut suffix = vec![0.0; side.len() + 1];
        for i in (0..side.len()).rev() {
            suffix[i] = suffix[i + 1] + side[i].1;
        }
        let mut remaining = 0.5;
        for (i, &(idx, magnitude)) in side.iter().enumerate() {
            let weight = (remaining * (magnitude / suffix[i])).min(max_abs);
            output[idx] = Some(sign * weight);
            remaining = (remaining - weight).max(0.0);
        }
    }
    Ok(())
}

fn fill_missing(
    values: &[Option<f64>],
    indices: &[usize],
    fill_value: f64,
    output: &mut [Option<f64>],
) {
    for &idx in indices {
        output[idx] = Some(finite(values[idx]).unwrap_or(fill_value));
    }
}

fn finite_mask(
    values: &[Option<f64>],
    indices: &[usize],
    invert: bool,
    output: &mut [Option<f64>],
) {
    for &idx in indices {
        let matched = finite(values[idx]).is_none() == invert;
        output[idx] = Some(if matched { 1.0 } else { 0.0 });
    }
}

fn winsorize(
    values: &[Option<f64>],
    indices: &[usize],
    lower: f64,
    upper: f64,
    output: &mut [Option<f64>],
) -> Result<()> {
    let finite_values = finite_partition(values, indices);
    let mut sorted = finite_values
        .iter()
        .map(|(_, value)| *value)
        .collect::<Vec<_>>();
    sorted.sort_by(f64::total_cmp);
    let Some(lower_bound) = quantile_sorted(&sorted, lower)? else {
        return Ok(());
    };
    let Some(upper_bound) = quantile_sorted(&sorted, upper)? else {
        return Ok(());
    };
    for (idx, value) in finite_values {
        output[idx] = Some(value.clamp(lower_bound, upper_bound));
    }
    Ok(())
}
