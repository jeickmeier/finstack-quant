//! One-sample and paired inference for a user-supplied performance statistic.
//! The circular block bootstrap samples the same time periods for both strategies.

use crate::regression::bootstrap::{default_level, default_replications};
use finstack_quant_core::{
    Error, Result,
    math::{random::Pcg64Rng, stats::std_dev},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Null hypothesis and circular block resampling choices for a metric test.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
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
    /// Requested pointwise confidence level.
    pub level: f64,
    /// Number of bootstrap samples evaluated.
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
    if n.saturating_mul(draws) > 1_000_000_000 {
        return Err(Error::Validation(
            "Metric bootstrap exceeds the observation work limit".into(),
        ));
    }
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
    let rank = (level * (draws + 1) as f64).ceil() as usize;
    *errors
        .select_nth_unstable_by(rank.min(draws) - 1, f64::total_cmp)
        .1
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
/// * `a` - At least two finite, equally spaced observations, oldest first, in
///   the units the metric expects, for example per-period decimal returns.
/// * `b` - Optional second strategy aligned to the same dates as `a`. Omit
///   for a one-sample test. Supplying it tests metric(A) minus metric(B).
/// * `metric` - Deterministic, synchronous calculation returning one finite
///   number for each original and resampled series. Apply any cash adjustment
///   or annualization consistently. Errors stop the test on the first failure.
/// * `spec` - Null value in the metric's own units, coverage, seed, number
///   of draws and block length in observation periods.
///
/// # Errors
///
/// Rejects mismatched or nonfinite samples, invalid settings, excess work or
/// memory, undefined metric values, numerically unresolved bootstrap variation
/// and unrepresentable results. Propagates errors from the metric.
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
    let estimate = estimate_a - estimate_b.unwrap_or_default();
    let distance = (estimate - spec.null_value).abs();
    if !distance.is_finite() {
        return Err(Error::Internal(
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
        let second = if b.is_some() { evaluate(&right)? } else { 0.0 };
        scale = scale.max(first.abs()).max(second.abs());
        let error = (first - second) - estimate;
        if !error.is_finite() {
            return Err(Error::Internal("Bootstrap error is unrepresentable".into()));
        }
        errors.push(error);
    }
    let std_error = std_dev(&errors)?.unwrap_or_default();
    if std_error <= 16.0 * f64::EPSILON * scale {
        return Err(Error::Validation(
            "Metric bootstrap has no resolvable variation".into(),
        ));
    }
    // Treat numerically equal distances as ties. For example, expressing
    // a return in decimals can otherwise exclude one of two symmetric tails.
    let tie_tolerance = 8.0 * f64::EPSILON * estimate.abs().max(distance);
    let mut extreme = 0;
    for e in &mut errors {
        *e = e.abs();
        extreme += usize::from(distance - *e <= tie_tolerance);
    }
    // Invert the same finite-draw test. Selection needs no full sort.
    let radius = critical_value(&mut errors, spec.level);
    let lower = estimate - radius;
    let upper = estimate + radius;
    if !lower.is_finite() || !upper.is_finite() {
        return Err(Error::Internal("Metric interval is unrepresentable".into()));
    }
    Ok(MetricTest {
        n_obs: n,
        estimate_a,
        estimate_b,
        estimate,
        null_value: spec.null_value,
        std_error,
        p_value: (extreme + 1) as f64 / (draws + 1) as f64,
        lower,
        upper,
        level: spec.level,
        replications: draws,
        seed: spec.seed,
        block_length: spec.block_length,
    })
}
