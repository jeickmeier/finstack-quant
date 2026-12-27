//! Cross-sectional panel transforms partitioned by timestamp.

use crate::types::{
    f64_param, finite, impl_op_enum, reject_unknown_params, usize_param, validate_lengths,
    validate_output,
};
use finstack_quant_core::math::special_functions::standard_normal_inv_cdf;
use finstack_quant_core::math::stats::{
    CenterScale, RankedOrder, closed_rank, closed_rank_bucket, exact, open_percentile,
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

    fn apply(
        self,
        values: &[Option<f64>],
        indices: &[usize],
        output: &mut [Option<f64>],
        scratch: &mut PartitionScratch,
    ) -> Result<()> {
        match self {
            Self::Zscore => zscore(values, indices, output)?,
            Self::Rank => ranked(
                values,
                indices,
                output,
                RankMode::ClosedPercentile,
                &mut scratch.order,
            )?,
            Self::PercentileRank => ranked(
                values,
                indices,
                output,
                RankMode::OpenPercentile,
                &mut scratch.order,
            )?,
            Self::QuantileBucket { buckets } => {
                quantile_bucket(values, indices, buckets, output, &mut scratch.order)?
            }
            Self::Demean => demean(values, indices, output)?,
            Self::RobustZscore => robust_zscore(values, indices, output, &mut scratch.sample)?,
            Self::MinmaxScale => minmax_scale(values, indices, output)?,
            Self::Clip { lower, upper } => clip(values, indices, lower, upper, output),
            Self::ClipBySigma { sigma } => clip_by_sigma(values, indices, sigma, output)?,
            Self::Winsorize { lower, upper } => winsorize(values, indices, lower, upper, output)?,
            Self::NormalScoreTransform => ranked(
                values,
                indices,
                output,
                RankMode::NormalScore,
                &mut scratch.order,
            )?,
            Self::LongShortWeights => long_short_weights(values, indices, output, scratch)?,
            Self::CapWeights { max_abs } => cap_weights(values, indices, max_abs, output, scratch)?,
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
        let mut scratch = PartitionScratch::default();
        for indices in partitions.values() {
            self.apply(values, indices, &mut output, &mut scratch)?;
        }
        validate_output(&output)?;
        Ok(output)
    }
}

#[derive(Default)]
struct PartitionScratch {
    order: RankedOrder,
    rows: Vec<usize>,
    sample: Vec<f64>,
    deviations: Vec<f64>,
}

impl PartitionScratch {
    fn gather_weights(&mut self, values: &[Option<f64>], indices: &[usize]) -> Result<()> {
        self.rows.clear();
        self.sample.clear();
        self.deviations.clear();
        for &idx in indices {
            if let Some(value) = finite(values[idx]) {
                self.rows.push(idx);
                self.sample.push(value);
            }
        }
        if !self.sample.is_empty() {
            centered_scaled_deviations(
                &self.sample,
                &CenterScale::fit(&self.sample)?,
                &mut self.deviations,
            )?;
        }
        Ok(())
    }
}

fn finite_entries<'a>(
    values: &'a [Option<f64>],
    indices: &'a [usize],
) -> impl Iterator<Item = (usize, f64)> + 'a {
    indices
        .iter()
        .filter_map(|&idx| finite(values[idx]).map(|value| (idx, value)))
}

fn finite_partition(values: &[Option<f64>], indices: &[usize]) -> Vec<(usize, f64)> {
    finite_entries(values, indices).collect()
}

pub(crate) fn centered_scaled_deviations(
    values: &[f64],
    cs: &CenterScale,
    deviations: &mut Vec<f64>,
) -> Result<()> {
    deviations.clear();
    if cs.is_constant() {
        deviations.resize(values.len(), 0.0);
        return Ok(());
    }
    deviations.reserve(values.len());
    let mut exact_center = None;
    let mut last_tie = None;
    for &value in values {
        let mut d = cs.centered_scaled(value)?;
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
                None => exact_center.insert(exact::DyadicCenter::fit(values, cs.exponent())?),
            };
            d = center.centered(value)?;
            last_tie = Some((value.to_bits(), d));
        }
        deviations.push(d);
    }
    Ok(())
}

fn zscore(values: &[Option<f64>], indices: &[usize], output: &mut [Option<f64>]) -> Result<()> {
    let finite_values = finite_partition(values, indices);
    let sample = finite_values
        .iter()
        .map(|(_, value)| *value)
        .collect::<Vec<_>>();
    if sample.is_empty() {
        return Ok(());
    }
    let cs = CenterScale::fit(&sample)?;
    if cs.is_constant() {
        for (idx, _) in finite_values {
            output[idx] = Some(0.0);
        }
        return Ok(());
    }
    for (idx, value) in finite_values {
        output[idx] = cs.standardize_population(value)?;
    }
    Ok(())
}

fn demean(values: &[Option<f64>], indices: &[usize], output: &mut [Option<f64>]) -> Result<()> {
    let finite_values = finite_partition(values, indices);
    let sample = finite_values
        .iter()
        .map(|(_, value)| *value)
        .collect::<Vec<_>>();
    if sample.is_empty() {
        return Ok(());
    }
    let cs = CenterScale::fit(&sample)?;
    for (idx, value) in finite_values {
        output[idx] = Some(cs.centered(value)?);
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum RankMode {
    ClosedPercentile,
    OpenPercentile,
    NormalScore,
}

fn ranked(
    values: &[Option<f64>],
    indices: &[usize],
    output: &mut [Option<f64>],
    mode: RankMode,
    order: &mut RankedOrder,
) -> Result<()> {
    order.refill(finite_entries(values, indices))?;
    let n = order.len();
    for group in order.tie_groups() {
        let rank = match mode {
            RankMode::ClosedPercentile => closed_rank(group.start, n),
            RankMode::OpenPercentile => open_percentile(group.start, group.end, n),
            RankMode::NormalScore => {
                standard_normal_inv_cdf(open_percentile(group.start, group.end, n))?
            }
        };
        for &(idx, _) in &order.entries()[group.start..group.end] {
            output[idx] = Some(rank);
        }
    }
    Ok(())
}

fn quantile_bucket(
    values: &[Option<f64>],
    indices: &[usize],
    buckets: usize,
    output: &mut [Option<f64>],
    order: &mut RankedOrder,
) -> Result<()> {
    order.refill(finite_entries(values, indices))?;
    let n = order.len();
    if n == 0 {
        return Ok(());
    }
    let entries = order.entries();
    for group in order.tie_groups() {
        let bucket = closed_rank_bucket(group.start, n, buckets)? as f64;
        for &(idx, _) in &entries[group.start..group.end] {
            output[idx] = Some(bucket);
        }
    }
    Ok(())
}

fn robust_zscore(
    values: &[Option<f64>],
    indices: &[usize],
    output: &mut [Option<f64>],
    sample: &mut Vec<f64>,
) -> Result<()> {
    sample.clear();
    sample.extend(finite_entries(values, indices).map(|(_, x)| x));
    let Some(mad) = scaled_median_mad_in_place(sample)? else {
        return Ok(());
    };
    let score = mad.scorer(crate::types::PHI_INV_075)?;
    for (idx, value) in finite_entries(values, indices) {
        output[idx] = score(value).map_err(|err| crate::types::map_numeric_error(idx, err))?;
    }
    Ok(())
}

fn minmax_scale(
    values: &[Option<f64>],
    indices: &[usize],
    output: &mut [Option<f64>],
) -> Result<()> {
    let finite_values = finite_partition(values, indices);
    let sample = finite_values
        .iter()
        .map(|(_, value)| *value)
        .collect::<Vec<_>>();
    if sample.is_empty() {
        return Ok(());
    }
    let cs = CenterScale::fit(&sample)?;
    if cs.is_constant() {
        for (idx, _) in finite_values {
            output[idx] = Some(0.0);
        }
        return Ok(());
    }
    let mut scaled = Vec::with_capacity(sample.len());
    let mut min_z = f64::INFINITY;
    let mut max_z = f64::NEG_INFINITY;
    for value in sample {
        let z = cs.centered_scaled(value)?;
        min_z = min_z.min(z);
        max_z = max_z.max(z);
        scaled.push(z);
    }
    let range = max_z - min_z;
    for ((idx, _), z) in finite_values.into_iter().zip(scaled) {
        output[idx] = if range <= 0.0 {
            Some(0.0)
        } else {
            Some((z - min_z) / range)
        };
    }
    Ok(())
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
    if sample.is_empty() {
        return Ok(());
    }
    let cs = CenterScale::fit(&sample)?;
    if cs.is_constant() {
        for (idx, value) in finite_values {
            output[idx] = Some(value);
        }
        return Ok(());
    }
    if sigma == 0.0 {
        let mean_val = cs.mean();
        for (idx, _) in finite_values {
            output[idx] = Some(mean_val);
        }
        return Ok(());
    }
    // Cutoffs outside finite f64 range leave that side unconstrained.
    let lower = cs.inverse_population(-sigma).unwrap_or(f64::NEG_INFINITY);
    let upper = cs.inverse_population(sigma).unwrap_or(f64::INFINITY);
    for (idx, value) in finite_values {
        output[idx] = Some(value.clamp(lower, upper));
    }
    Ok(())
}

/// Populate one aligned partition from eligible rows. Both ordinary and
/// inverse-risk signals use the same gross normalization and checks.
pub(crate) fn assign_weights(
    indices: &[usize],
    centered: &[f64],
    output: &mut [Option<f64>],
) -> Result<()> {
    let mut gross = NeumaierAccumulator::new();
    for deviation in centered {
        gross.add(deviation.abs())?;
    }
    let gross = gross.get_total()?;
    if gross == 0.0 {
        for &idx in indices {
            output[idx] = Some(0.0);
        }
        return Ok(());
    }
    for (&idx, &value) in indices.iter().zip(centered) {
        let weight = if value == 0.0 { 0.0 } else { value / gross };
        if value != 0.0 && weight == 0.0 {
            return Err(Error::Validation(
                "nonzero signal weight underflowed".into(),
            ));
        }
        output[idx] = Some(weight);
    }
    check_weights(indices.iter().map(|&idx| output[idx]), 1.0)
}

fn check_weights(weights: impl Iterator<Item = Option<f64>>, cap: f64) -> Result<()> {
    let mut net = NeumaierAccumulator::new();
    let mut total = NeumaierAccumulator::new();
    for weight in weights {
        let weight = weight.ok_or_else(|| Error::Internal("missing eligible weight".into()))?;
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

fn long_short_weights(
    values: &[Option<f64>],
    indices: &[usize],
    output: &mut [Option<f64>],
    scratch: &mut PartitionScratch,
) -> Result<()> {
    scratch.gather_weights(values, indices)?;
    assign_weights(&scratch.rows, &scratch.deviations, output)
}

fn cap_weights(
    values: &[Option<f64>],
    indices: &[usize],
    max_abs: f64,
    output: &mut [Option<f64>],
    scratch: &mut PartitionScratch,
) -> Result<()> {
    scratch.gather_weights(values, indices)?;
    let mut long = Vec::new();
    let mut short = Vec::new();
    for (idx, &value) in scratch.rows.iter().zip(&scratch.deviations) {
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
        // A cap entered as 0.5 / n, and its product with n, can each round
        // down. Neither rounding makes an exactly sufficient side infeasible.
        if (side.len() as f64) * max_abs < 0.5 - f64::EPSILON {
            return Err(Error::Validation(
                "cap_weights is infeasible: each signal side must support gross exposure 0.5 at max_abs".into(),
            ));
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
        for (i, &(idx, magnitude)) in side.iter().enumerate() {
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
            output[idx] = Some(sign * weight);
        }
    }
    check_weights(scratch.rows.iter().map(|&idx| output[idx]), max_abs)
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
    let Some((lower_bound, upper_bound)) = quantile_bounds_sorted(&sorted, lower, upper)? else {
        return Ok(());
    };
    for (idx, value) in finite_values {
        output[idx] = Some(value.clamp(lower_bound, upper_bound));
    }
    Ok(())
}
