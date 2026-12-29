//! Cross-sectional panel transforms partitioned by timestamp.

use crate::types::{
    at_row, f64_param, finite, impl_op_enum, reject_unknown_params, usize_param, validate_lengths,
    validate_output,
};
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
            Self::Zscore => {
                let fit = fit(rows, sample)?;
                write_rows(rows, sample, output, |value| {
                    if fit.is_constant() {
                        return Ok(Some(0.0));
                    }
                    fit.standardize_population(value)
                })
            }
            Self::Demean => {
                let fit = fit(rows, sample)?;
                write_rows(rows, sample, output, |value| fit.centered(value).map(Some))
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
                centered_scaled_deviations(rows, sample, &fit(rows, sample)?, work)?;
                assign_weights(rows, work, output)
            }
            Self::CapWeights { max_abs } => {
                centered_scaled_deviations(rows, sample, &fit(rows, sample)?, work)?;
                cap_weights(rows, work, max_abs, output)
            }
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
        validate_output(&output)?;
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
    evaluate: impl Fn(f64) -> Result<Option<f64>>,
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

/// Fill `deviations` with each value's distance from the mean, in the scale of
/// `fit`.
pub(crate) fn centered_scaled_deviations(
    rows: &[usize],
    sample: &[f64],
    fit: &CenterScale,
    deviations: &mut Vec<f64>,
) -> Result<()> {
    deviations.clear();
    if fit.is_constant() {
        deviations.resize(sample.len(), 0.0);
        return Ok(());
    }
    deviations.reserve(sample.len());
    let mut exact_center = None;
    let mut last_tie = None;
    for (&row, &value) in rows.iter().zip(sample) {
        let mut d = at_row(row, fit.centered_scaled(value))?;
        // The middle rank of an odd sample often coincides with the
        // rounded mean. Resolve just the ambiguous coordinates against one
        // exact sum, retaining the original power-of-two scale throughout.
        if d.abs() <= 8.0 * f64::EPSILON {
            if let Some((previous, refined)) = last_tie
                && previous == value.to_bits()
            {
                deviations.push(refined);
                continue;
            }
            let center = match &exact_center {
                Some(center) => center,
                None => exact_center.insert(at_row(
                    row,
                    exact::DyadicCenter::fit(sample, fit.exponent()),
                )?),
            };
            d = at_row(row, center.centered(value))?;
            last_tie = Some((value.to_bits(), d));
        }
        deviations.push(d);
    }
    Ok(())
}

fn minmax_scale(rows: &[usize], sample: &mut [f64], output: &mut [Option<f64>]) -> Result<()> {
    let fit = fit(rows, sample)?;
    // The scaled range of a finite sample cannot overflow.
    for (&row, value) in rows.iter().zip(sample.iter_mut()) {
        *value = at_row(row, fit.centered_scaled(*value))?;
    }
    let low = sample.iter().copied().fold(f64::INFINITY, f64::min);
    let high = sample.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    write_rows(rows, sample, output, |value| {
        Ok(Some(if high > low {
            (value - low) / (high - low)
        } else {
            0.0
        }))
    })
}

fn clip_by_sigma(
    rows: &[usize],
    sample: &[f64],
    sigma: f64,
    output: &mut [Option<f64>],
) -> Result<()> {
    let fit = fit(rows, sample)?;
    if sigma == 0.0 && !fit.is_constant() {
        return write_rows(rows, sample, output, |_| Ok(Some(fit.mean())));
    }
    // A cutoff outside the finite range leaves its side unconstrained.
    let lower = fit.inverse_population(-sigma).unwrap_or(f64::NEG_INFINITY);
    let upper = fit.inverse_population(sigma).unwrap_or(f64::INFINITY);
    write_rows(rows, sample, output, |value| {
        Ok(Some(value.clamp(lower, upper)))
    })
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
            return Err(Error::Validation(
                "nonzero signal weight underflowed".into(),
            ));
        }
        output[row] = Some(weight);
    }
    check_weights(rows, output, 1.0)
}

fn check_weights(rows: &[usize], output: &[Option<f64>], cap: f64) -> Result<()> {
    let mut net = NeumaierAccumulator::new();
    let mut total = NeumaierAccumulator::new();
    for weight in rows.iter().filter_map(|&row| output[row]) {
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
    centered: &[f64],
    max_abs: f64,
    output: &mut [Option<f64>],
) -> Result<()> {
    let mut long = Vec::new();
    let mut short = Vec::new();
    for (&row, &value) in rows.iter().zip(centered) {
        output[row] = Some(0.0);
        if value > 0.0 {
            long.push((row, value));
        } else if value < 0.0 {
            short.push((row, -value));
        }
    }
    if long.is_empty() && short.is_empty() {
        return Ok(());
    }
    for (side, sign) in [(&mut long, 1.0), (&mut short, -1.0)] {
        // Round the required cap once, in the same units as the input.
        // A tolerance on n * cap also admits the preceding binary64 value.
        let required = 0.5 / side.len() as f64;
        if max_abs < required {
            return Err(Error::Validation(
                "cap_weights is infeasible: each signal side must support gross exposure 0.5 at max_abs".into(),
            ));
        }
        if max_abs.total_cmp(&required).is_eq() {
            for &(row, _) in side.iter() {
                output[row] = Some(sign * max_abs);
            }
            continue;
        }
        side.sort_by(|left, right| right.1.total_cmp(&left.1));
        // Suffix sums avoid cancellation when a dominant position is capped.
        let mut suffix = vec![0.0; side.len() + 1];
        let mut acc = NeumaierAccumulator::new();
        for i in (0..side.len()).rev() {
            acc.add(side[i].1)?;
            suffix[i] = acc.get_total()?;
        }
        // Once a position fits, every smaller position uses the same
        // allocation fraction. Divide by the tail before scaling so a
        // tiny tail can still absorb a representable amount of gross.
        let mut pool = None;
        for (i, &(row, magnitude)) in side.iter().enumerate() {
            let (remaining, total) =
                *pool.get_or_insert_with(|| (0.5 - i as f64 * max_abs, suffix[i]));
            let mut weight = remaining * (magnitude / total);
            if weight > max_abs {
                weight = max_abs;
                pool = None;
            }
            if !weight.is_finite() || weight <= 0.0 {
                return Err(Error::Validation(
                    "nonzero capped weight outside range".into(),
                ));
            }
            output[row] = Some(sign * weight);
        }
    }
    check_weights(rows, output, max_abs)
}
