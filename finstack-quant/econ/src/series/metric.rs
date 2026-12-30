//! One-sample and paired inference for a user-supplied performance statistic.
//! The circular block bootstrap samples the same time periods for both strategies.

use crate::regression::bootstrap::{default_level, default_replications};
use finstack_quant_core::{
    Error, Result,
    math::{
        random::Pcg64Rng,
        stats::{exact, std_dev},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Null hypothesis and circular block resampling choices for a metric test.
///
/// A longer block retains more within-block time dependence. For paired
/// strategies the same row positions are sampled throughout both paths.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MetricSpec {
    /// Reproducible seed for the row-index stream shared by the input series.
    pub seed: u32,
    /// Consecutive observations per block, from one (independent rows) to floor(N/2).
    pub block_length: usize,
    /// Number B of bootstrap samples. Defaults to 999. At least two are required.
    #[serde(default = "default_replications")]
    pub replications: usize,
    /// Two-sided confidence level in (0, B/(B+1)]. Defaults to 0.95.
    #[serde(default = "default_level")]
    pub level: f64,
    /// Hypothesized value of the metric or of A minus B, in metric units. Defaults to zero.
    #[serde(default)]
    pub null_value: f64,
}

/// Point estimate and two-sided circular block bootstrap inference in metric units.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MetricTest {
    /// Number of consecutive periods per series.
    pub n_obs: usize,
    /// Metric computed on the first original sample.
    pub estimate_a: f64,
    /// Metric on the paired sample, absent for a one-sample test.
    pub estimate_b: Option<f64>,
    /// Tested quantity, A alone or A minus B.
    pub estimate: f64,
    /// Hypothesized value of the tested quantity.
    pub null_value: f64,
    /// Sample standard deviation of the bootstrap estimates.
    pub std_error: f64,
    /// Two-sided probability from absolute centered bootstrap errors, with a plus-one correction.
    pub p_value: f64,
    /// Lower bound of the symmetric confidence interval for the tested quantity.
    pub lower: f64,
    /// Upper bound of the symmetric confidence interval for the tested quantity.
    pub upper: f64,
    /// Two-sided coverage fraction used to select the absolute-error quantile.
    pub level: f64,
    /// Number of complete bootstrap paths contributing to inference.
    pub replications: usize,
    /// Seed used for the row-index stream.
    pub seed: u32,
    /// Number of consecutive periods per block, truncating the final block as needed.
    pub block_length: usize,
}

/// Validate the shared circular resampling and finite-draw interval settings.
pub(crate) fn check_blocks(n: usize, length: usize, draws: usize, level: f64) -> Result<()> {
    crate::check_level(level)?;
    if length == 0 || length > n / 2 {
        return Err(Error::Validation(
            "Require a block length from one through half the sample size".into(),
        ));
    }
    if draws < 2 || level > draws as f64 / (draws as f64 + 1.0) {
        return Err(Error::Validation(
            "Metric test needs at least two replications and level <= B/(B+1)".into(),
        ));
    }
    crate::check_work(n.saturating_mul(draws), "Metric bootstrap")?;
    Ok(())
}

/// Visit the same circular resample for all columns, truncating the final block.
pub(crate) fn draw_rows(rng: &mut Pcg64Rng, n: usize, length: usize, mut visit: impl FnMut(usize)) {
    for base in (0..n).step_by(length) {
        let start = rng.index(n);
        for offset in 0..length.min(n - base) {
            visit((start + offset) % n);
        }
    }
}

pub(crate) fn critical_value(errors: &mut [f64], level: f64) -> f64 {
    let draws = errors.len();
    let raw = level * (draws + 1) as f64;
    let rounded = raw.round();
    let ceiling = if raw > rounded && raw - rounded <= 16.0 * f64::EPSILON * rounded {
        rounded
    } else {
        raw.ceil()
    };
    let rank = (ceiling as usize).clamp(1, draws);
    *errors.select_nth_unstable_by(rank - 1, f64::total_cmp).1
}

pub(crate) fn check_bootstrap_resolution(
    std_error: f64,
    resolution_scale: f64,
    message: &str,
) -> Result<f64> {
    if !std_error.is_finite() || std_error <= 16.0 * f64::EPSILON * resolution_scale {
        return Err(Error::Validation(message.into()));
    }
    Ok(std_error)
}

fn bootstrap_std_error(errors: &[f64], resolution_scale: f64, message: &str) -> Result<f64> {
    let std_error = std_dev(errors)?.unwrap_or_default();
    check_bootstrap_resolution(std_error, resolution_scale, message)
}

fn paired_bootstrap_error(
    first: f64,
    second: Option<f64>,
    estimate_a: f64,
    estimate_b: Option<f64>,
) -> Result<f64> {
    match (second, estimate_b) {
        (Some(second), Some(base_b)) => {
            exact::rational_to_f64(&exact::sum(&[first, -second, -estimate_a, base_b])?)
        }
        (None, None) => {
            let error = first - estimate_a;
            if !error.is_finite() {
                return Err(Error::Computation(
                    "Bootstrap error is unrepresentable".into(),
                ));
            }
            Ok(error)
        }
        _ => Err(Error::Internal(
            "Mismatched paired bootstrap sample configuration".into(),
        )),
    }
}

pub(crate) fn exceedance_count_with_ties(
    observed: f64,
    scores: &[f64],
    tie_tolerance: f64,
) -> usize {
    scores
        .iter()
        .filter(|&&score| observed - score <= tie_tolerance)
        .count()
}

pub(crate) fn inclusive_p_value(exceedances: usize, draws: usize) -> f64 {
    (exceedances + 1) as f64 / (draws + 1) as f64
}

pub(crate) fn confidence_bounds(
    estimate: f64,
    radius: f64,
    include_lower: bool,
    include_upper: bool,
    message: &str,
) -> Result<(Option<f64>, Option<f64>)> {
    let lower = include_lower
        .then(|| crate::ensure_finite_computation(estimate - radius, message))
        .transpose()?;
    let upper = include_upper
        .then(|| crate::ensure_finite_computation(estimate + radius, message))
        .transpose()?;
    Ok((lower, upper))
}

/// Test a scalar performance metric against a target or compare two matched strategies.
///
/// Each resample concatenates independently selected circular blocks of the
/// original observations. Paired series use identical block starts. Recompute
/// the metric on each full path before differencing. The two-sided test counts
/// absolute bootstrap errors at least as large as the observed distance from
/// the null, adding one to both count and draw total.
///
/// The approximation requires stationary, weakly dependent data and a metric
/// with a regular bootstrap distribution. Block length should reflect dependence.
/// Check validity separately for path extrema, rare events and unstable ratios.
///
/// # Arguments
///
/// * `a` - At least two finite, consecutive observations in time order, measured in
///   the units the callback expects, such as per-period decimal returns. Block
///   lengths count rows at this frequency.
/// * `b` - Optional finite observations of a second strategy in the same units and
///   on exactly the same dates as `a`. Supply it to test the first metric minus the
///   second with paired draws. Omit it to test the first metric alone.
/// * `metric` - Deterministic callback mapping each full original or resampled path
///   to one finite number. Apply any cash adjustment or annualization consistently.
///   The first callback error aborts inference.
/// * `spec` - Set the null value in metric units in [`crate::MetricSpec`]. Use
///   blocks of one through half the sample length, rounded down. The seed controls
///   paired starts. Choose at least two draws B and a positive two-sided coverage
///   fraction no greater than `B / (B + 1)`.
///
/// # Returns
///
/// A [`crate::MetricTest`] in the callback's units. For a paired test the
/// estimate and symmetric confidence bounds refer to A minus B. For one
/// series the estimate is A and the second estimate is absent. Failed
/// callback evaluations abort the entire test.
///
/// # Examples
///
/// ```
/// use finstack_quant_core::{Error, math::stats::mean};
/// use finstack_quant_econ::{MetricSpec, metric_test};
///
/// let returns = [0.01, -0.02, 0.03, 0.02, 0.01, -0.01];
/// let settings = MetricSpec {
///     seed: 7, block_length: 2, replications: 999, level: 0.95, null_value: 0.,
/// };
/// let test = metric_test(&returns, None, |path| {
///     mean(path)?.ok_or_else(|| Error::Validation("Empty sample".into()))
/// }, &settings)?;
/// assert!(test.estimate_b.is_none());
/// assert_eq!(test.replications, 999);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects mismatched or nonfinite samples, invalid settings, excess work or
/// memory, undefined metric values, numerically unresolved bootstrap variation
/// and unrepresentable results. Propagates errors from the metric.
///
/// # References
///
/// - Politis and Romano (1992),
///   [A Circular Block-Resampling Procedure for Stationary Data](https://statistics.stanford.edu/technical-reports/circular-block-resampling-procedure-stationary-data).
pub fn metric_test(
    a: &[f64],
    b: Option<&[f64]>,
    mut metric: impl FnMut(&[f64]) -> Result<f64>,
    spec: &MetricSpec,
) -> Result<MetricTest> {
    let n = a.len();
    let draws = spec.replications;
    check_blocks(n, spec.block_length, draws, spec.level)?;
    if b.is_some_and(|x| x.len() != n)
        || n < 2
        || a.iter()
            .chain(b.unwrap_or_default())
            .any(|x| !x.is_finite())
    {
        return Err(Error::Validation(
            "Metric tests require at least two aligned finite observations".into(),
        ));
    }
    if !spec.null_value.is_finite() {
        return Err(Error::Validation("Require a finite null value".into()));
    }
    crate::check_workspace(n.saturating_mul(2).saturating_add(draws))?;

    let mut evaluate = |values: &[f64]| {
        let value = metric(values)?;
        if !value.is_finite() {
            return Err(Error::Validation(
                "Metric must return a finite value on every sample".into(),
            ));
        }
        Ok(value)
    };
    let estimate_a = evaluate(a)?;
    let estimate_b = b.map(&mut evaluate).transpose()?;
    let estimate = match estimate_b {
        Some(base_b) => exact::rational_to_f64(&exact::sum(&[estimate_a, -base_b])?)?,
        None => estimate_a,
    };
    let distance = (estimate - spec.null_value).abs();
    if !distance.is_finite() {
        return Err(Error::Computation(
            "Metric difference is unrepresentable".into(),
        ));
    }

    let mut rng = Pcg64Rng::new(u64::from(spec.seed), 0);
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(if b.is_some() { n } else { 0 });
    let mut errors = Vec::with_capacity(draws);
    let mut scale = estimate_a.abs().max(estimate_b.unwrap_or_default().abs());
    for _ in 0..draws {
        left.clear();
        right.clear();
        draw_rows(&mut rng, n, spec.block_length, |i| {
            left.push(a[i]);
            if let Some(other) = b {
                right.push(other[i]);
            }
        });
        let first = evaluate(&left)?;
        let second = b.is_some().then(|| evaluate(&right)).transpose()?;
        scale = scale.max(first.abs()).max(second.unwrap_or_default().abs());
        let error = paired_bootstrap_error(first, second, estimate_a, estimate_b)?;
        errors.push(error);
    }
    let std_error = bootstrap_std_error(
        &errors,
        scale,
        "Metric bootstrap has no resolvable variation",
    )?;
    // Treat numerically equal distances as ties. For example, expressing
    // a return in decimals can otherwise exclude one of two symmetric tails.
    let tie_tolerance = 8.0 * f64::EPSILON * estimate.abs().max(distance);
    for e in &mut errors {
        *e = e.abs();
    }
    let extreme = exceedance_count_with_ties(distance, &errors, tie_tolerance);
    // Invert the same finite-draw test. Selection needs no full sort.
    let radius = critical_value(&mut errors, spec.level);
    let lower =
        crate::ensure_finite_computation(estimate - radius, "Metric interval is unrepresentable")?;
    let upper =
        crate::ensure_finite_computation(estimate + radius, "Metric interval is unrepresentable")?;
    Ok(MetricTest {
        n_obs: n,
        estimate_a,
        estimate_b,
        estimate,
        null_value: spec.null_value,
        std_error,
        p_value: inclusive_p_value(extreme, draws),
        lower,
        upper,
        level: spec.level,
        replications: draws,
        seed: spec.seed,
        block_length: spec.block_length,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn critical_value_snaps_ulp_roundoff_above_exact_integer_ranks() {
        let mut draws_99: Vec<f64> = (1..=99).rev().map(|i| i as f64).collect();
        // 0.14 * 100 = 14.000000000000002 -> exact rank 14 (not 15).
        assert_eq!(critical_value(&mut draws_99, 0.14), 14.0);
        // 0.28 * 100 = 28.000000000000004 -> exact rank 28 (not 29).
        assert_eq!(critical_value(&mut draws_99, 0.28), 28.0);
        // Genuine fraction above 14 still rounds up to rank 15.
        assert_eq!(critical_value(&mut draws_99, 0.140_000_000_001), 15.0);

        let mut draws_4999: Vec<f64> = (1..=4999).rev().map(|i| i as f64).collect();
        // 0.14 * 5000 = 700.0000000000001 -> exact rank 700 (not 701).
        assert_eq!(critical_value(&mut draws_4999, 0.14), 700.0);

        let mut draws_9: Vec<f64> = (1..=9).map(|i| i as f64).collect();
        assert_eq!(critical_value(&mut draws_9, 0.75), 8.0);
        assert_eq!(critical_value(&mut draws_9, 0.001), 1.0);
    }
}
