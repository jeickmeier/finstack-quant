//! Simultaneous inference for statistics sharing the same dated observations.
//!
//! Use [`crate::adjust_p_values()`] for a family of marginal probabilities.
//! With access to the original series, [`crate::joint_metric_test()`] resamples
//! complete rows so each statistic sees the same dates and contemporaneous
//! dependence enters the maximum test. See [Romano and Wolf (2005)](https://doi.org/10.1111/j.1468-0262.2005.00615.x).

use crate::{
    check_names, check_workspace,
    regression::bootstrap::{default_level, default_replications},
    series::metric::{
        check_blocks, check_bootstrap_resolution, confidence_bounds, critical_value, draw_rows,
        exceedance_count_with_ties, inclusive_p_value,
    },
};
use finstack_quant_core::{
    Error, Result,
    math::{
        random::Pcg64Rng,
        stats::{covariance, variance},
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Evidence counted against the specified null for all members of a family.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Alternative {
    /// Count departures in either direction using the absolute statistic.
    #[default]
    TwoSided,
    /// Test whether the metric exceeds the null value.
    Greater,
    /// Test whether the metric is below the null value.
    Less,
}

impl Alternative {
    fn score(self, value: f64) -> f64 {
        match self {
            Self::TwoSided => value.abs(),
            Self::Greater => value,
            Self::Less => -value,
        }
    }
}

/// Error control across a prespecified family of hypotheses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PValueAdjustment {
    /// Joint stepdown maximum of standardized bootstrap errors. Requires shared resamples.
    #[default]
    RomanoWolf,
    /// Stepdown family-wise error control for arbitrary dependence.
    Holm,
    /// Single-step family-wise error control for arbitrary dependence.
    Bonferroni,
    /// False discovery rate control for independent or positively dependent tests.
    BenjaminiHochberg,
    /// False discovery rate control for arbitrary dependence.
    BenjaminiYekutieli,
}

/// Adjust the p-values of a family of hypotheses and restore their input order.
///
/// # References
///
/// * Holm (1979), [A Simple Sequentially Rejective Multiple Test Procedure](https://www.jstor.org/stable/4615733).
/// * Benjamini and Hochberg (1995), [Controlling the False Discovery Rate](https://doi.org/10.1111/j.2517-6161.1995.tb02031.x).
/// * Benjamini and Yekutieli (2001), [The Control of the False Discovery Rate in Multiple Testing under Dependency](https://doi.org/10.1214/aos/1013699998).
///
/// # Arguments
///
/// * `p_values` - One finite, unadjusted probability in [0, 1] per hypothesis
///   in the prespecified family. Include all hypotheses, even those above
///   the intended significance threshold. The slice must be nonempty and
///   need not be sorted. Ties count as separate hypotheses.
/// * `adjustment` - Choose a [`crate::PValueAdjustment`] for the desired error
///   criterion. Holm and Bonferroni control family-wise error under arbitrary
///   dependence. For false discovery rate control, use Benjamini–Hochberg
///   under independence or appropriate positive dependence, or
///   Benjamini–Yekutieli under arbitrary dependence. Romano–Wolf requires
///   joint resamples from [`crate::joint_metric_test()`].
///
/// # Returns
///
/// One adjusted probability in [0, 1] for every original hypothesis, in
/// input order. Compare these values directly to the desired error rate.
///
/// # Errors
///
/// Rejects invalid probabilities, excessive workspace and Romano–Wolf, which
/// requires the original observations supplied to [`crate::joint_metric_test()`].
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{PValueAdjustment, adjust_p_values};
///
/// let adjusted = adjust_p_values(&[0.25, 0.125], PValueAdjustment::Bonferroni)?;
/// assert_eq!(adjusted, [0.5, 0.25]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn adjust_p_values(p_values: &[f64], adjustment: PValueAdjustment) -> Result<Vec<f64>> {
    let n = p_values.len();
    if n == 0 || p_values.iter().any(|p| !(0.0..=1.0).contains(p)) {
        return Err(Error::Validation(
            "Expected at least one probability and all values in [0, 1]".into(),
        ));
    }
    check_workspace(n.saturating_mul(2))?;
    if adjustment == PValueAdjustment::RomanoWolf {
        return Err(Error::Validation(
            "Romano-Wolf requires shared draws from joint_metric_test".into(),
        ));
    }
    if adjustment == PValueAdjustment::Bonferroni {
        return Ok(p_values
            .iter()
            .map(|p| (p * n as f64).min(1.0) + 0.0)
            .collect());
    }
    let normalized = |i: usize| p_values[i] + 0.0;
    let mut order: Vec<_> = (0..n).collect();
    order.sort_unstable_by(|&i, &j| normalized(i).total_cmp(&normalized(j)));
    let mut adjusted = vec![0.0; n];
    if adjustment == PValueAdjustment::Holm {
        let mut largest = 0.0_f64;
        for (rank, i) in order.into_iter().enumerate() {
            largest = largest.max(normalized(i) * (n - rank) as f64);
            adjusted[i] = largest.min(1.0) + 0.0;
        }
    } else {
        let correction = if adjustment == PValueAdjustment::BenjaminiYekutieli {
            neumaier_sum((1..=n).map(|r| 1.0 / r as f64))?
        } else {
            1.0
        };
        let mut smallest = 1.0_f64;
        for (rank, i) in order.into_iter().enumerate().rev() {
            smallest = smallest.min(normalized(i) * (n as f64 / (rank + 1) as f64) * correction);
            adjusted[i] = smallest + 0.0;
        }
    }
    Ok(adjusted)
}

/// Values returned by a metric calculation on the joint matrix of observations.
#[derive(Clone, Debug, PartialEq)]
pub enum MetricValues {
    /// A single statistic. Its result and null-value key is `value`.
    Scalar(f64),
    /// Nonempty family of statistics with distinct, stable, nonblank labels.
    Named(BTreeMap<String, f64>),
}

/// Hypotheses and circular resampling settings for aligned, consecutive observations.
///
/// Input labels determine the matrix width. Metric labels come from the
/// callback and may be entirely different. Draws resample whole rows to
/// preserve dependence among input columns and all derived statistics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JointMetricSpec {
    /// One nonblank name per input column, unique after trimming.
    /// Include at least one column in the exact order used by the callback.
    pub names: Vec<String>,
    /// PCG seed for the common draw stream.
    pub seed: u32,
    /// Consecutive observations per block, from one to half the row count.
    /// Blocks wrap at the sample end. A length of one resamples individual dates.
    pub block_length: usize,
    /// Number of bootstrap replications B, at least two. Defaults to 999.
    #[serde(default = "default_replications")]
    pub replications: usize,
    /// Pointwise and simultaneous confidence level in (0, B/(B+1)]. Defaults to 0.95.
    #[serde(default = "default_level")]
    pub level: f64,
    /// Finite nulls in metric units keyed by every output label, or empty
    /// for all zeros. A scalar requires the single key `value` if specified.
    #[serde(default)]
    pub null_values: BTreeMap<String, f64>,
    /// Common alternative for all metrics. Defaults to two-sided.
    #[serde(default)]
    pub alternative: Alternative,
    /// Correction for the p-values. Defaults to Romano–Wolf. Simultaneous
    /// intervals always use a single-step maximum, independent of this choice.
    #[serde(default)]
    pub adjustment: PValueAdjustment,
}

/// One component's bootstrap test, with unbounded endpoints represented by null.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JointMetric {
    /// Callback output key, or `value` for a scalar.
    pub name: String,
    /// Estimate on the full original sample.
    pub estimate: f64,
    /// Hypothesized value in output units, zero when the null map is empty.
    pub null_value: f64,
    /// Sample standard deviation across bootstrap estimates.
    pub std_error: f64,
    /// Signed difference from the null divided by the bootstrap standard error.
    pub statistic: f64,
    /// Unadjusted bootstrap probability, including ties and the plus-one correction.
    pub p_value: f64,
    /// Probability adjusted across all returned metrics.
    pub adjusted_p_value: f64,
    /// Pointwise lower confidence bound, absent for a less-than alternative.
    pub lower: Option<f64>,
    /// Pointwise upper confidence bound, absent for a greater-than alternative.
    pub upper: Option<f64>,
    /// Single-step maximum-statistic lower bound, absent for a less-than alternative.
    pub simultaneous_lower: Option<f64>,
    /// Single-step maximum-statistic upper bound, absent for a greater-than alternative.
    pub simultaneous_upper: Option<f64>,
}

/// Inference for an entire family of jointly resampled metrics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JointMetricTest {
    /// Number of complete input rows, each representing one observation date.
    pub n_obs: usize,
    /// Input labels, resampling settings and requested hypotheses.
    pub spec: JointMetricSpec,
    /// Tests in lexicographic order of output labels.
    pub metrics: Vec<JointMetric>,
    /// Square sample covariance of the bootstrap estimates, in products
    /// of output units. Both axes follow `metrics`, independent of input names.
    pub covariance: Vec<Vec<f64>>,
}

impl MetricValues {
    fn checked(self) -> Result<BTreeMap<String, f64>> {
        let values = match self {
            Self::Scalar(x) => BTreeMap::from([("value".to_owned(), x)]),
            Self::Named(values) => values,
        };
        if values.is_empty()
            || values
                .iter()
                .any(|(k, v)| k.trim().is_empty() || !v.is_finite())
        {
            return Err(Error::Validation(
                "Metrics require nonblank labels and finite values on every sample".into(),
            ));
        }
        Ok(values)
    }
}

const FINITE_ERROR: &str = "Joint metric arithmetic exceeded the finite range";

fn bounds(
    estimate: f64,
    radius: f64,
    alternative: Alternative,
) -> Result<(Option<f64>, Option<f64>)> {
    confidence_bounds(
        estimate,
        radius,
        alternative != Alternative::Less,
        alternative != Alternative::Greater,
        "Joint metric arithmetic exceeded the finite range",
    )
}

// Build the covariance before converting each draw to a directional test score.
// A singular *joint* covariance (e.g. identical strategies) is valid because
// the maximum-statistic method only divides by marginal standard errors.
fn summarize(
    observed: BTreeMap<String, f64>,
    errors: &[Vec<f64>],
    resolution_scales: &[f64],
    spec: &JointMetricSpec,
    n_obs: usize,
) -> Result<JointMetricTest> {
    let count = observed.len();
    let mut matrix = vec![vec![0.0; count]; count];
    let mut metrics = Vec::with_capacity(count);
    let scales: Vec<f64> = errors
        .iter()
        .map(|series| crate::scale::power_of_two_scale(crate::max_abs(series)))
        .collect::<Result<Vec<_>>>()?;
    let scaled_errors: Vec<Vec<f64>> = errors
        .iter()
        .zip(&scales)
        .map(|(series, &scale)| series.iter().map(|&v| v / scale).collect())
        .collect();
    for (i, (name, estimate)) in observed.into_iter().enumerate() {
        let null_value = spec.null_values.get(&name).copied().unwrap_or_default();
        let scale_i = scales[i];
        let scaled_var = variance(&scaled_errors[i])?.unwrap_or_default();
        let var = crate::ensure_finite_computation((scaled_var * scale_i) * scale_i, FINITE_ERROR)?;
        let std_error = check_bootstrap_resolution(
            crate::ensure_finite_computation(scaled_var.sqrt() * scale_i, FINITE_ERROR)?,
            resolution_scales[i],
            &format!("No resolvable bootstrap variation for metric {name}"),
        )?;
        matrix[i][i] = var;
        for j in 0..i {
            let scaled_cross = covariance(&scaled_errors[i], &scaled_errors[j])?
                .ok_or_else(|| Error::Internal("Missing joint metric covariance".into()))?;
            let cross = crate::ensure_finite_computation(
                (scaled_cross * scale_i) * scales[j],
                FINITE_ERROR,
            )?;
            matrix[j][i] = cross;
            matrix[i][j] = cross;
        }
        metrics.push(JointMetric {
            name,
            estimate,
            null_value,
            std_error,
            statistic: crate::ensure_finite_computation(
                (estimate - null_value) / std_error,
                FINITE_ERROR,
            )?,
            p_value: 0.0,
            adjusted_p_value: 0.0,
            lower: None,
            upper: None,
            simultaneous_lower: None,
            simultaneous_upper: None,
        });
    }
    Ok(JointMetricTest {
        n_obs,
        spec: spec.clone(),
        metrics,
        covariance: matrix,
    })
}

fn infer(
    metrics: &mut [JointMetric],
    errors: &mut [Vec<f64>],
    spec: &JointMetricSpec,
) -> Result<()> {
    let direction = spec.alternative;
    let mut order: Vec<_> = (0..metrics.len()).collect();
    order.sort_unstable_by(|&i, &j| {
        direction
            .score(metrics[i].statistic)
            .total_cmp(&direction.score(metrics[j].statistic))
    });
    let mut maxima = vec![f64::NEG_INFINITY; spec.replications];
    for &i in &order {
        let test = &mut metrics[i];
        let observed = direction.score(test.statistic);
        let tolerance =
            8.0 * f64::EPSILON * observed.abs().max(test.estimate.abs() / test.std_error);
        for (error, maximum) in errors[i].iter_mut().zip(&mut maxima) {
            *error = direction.score(*error / test.std_error);
            *maximum = maximum.max(*error);
        }
        let raw = exceedance_count_with_ties(observed, &errors[i], tolerance);
        let joint = exceedance_count_with_ties(observed, &maxima, tolerance);
        test.p_value = inclusive_p_value(raw, spec.replications);
        test.adjusted_p_value = inclusive_p_value(joint, spec.replications);
        let pointwise = critical_value(&mut errors[i], spec.level);
        (test.lower, test.upper) = bounds(test.estimate, test.std_error * pointwise, direction)?;
    }
    if spec.adjustment == PValueAdjustment::RomanoWolf {
        // Enforce monotonicity from the strongest to the weakest hypothesis.
        let mut largest = 0.0_f64;
        for i in order.into_iter().rev() {
            largest = largest.max(metrics[i].adjusted_p_value);
            metrics[i].adjusted_p_value = largest;
        }
    } else {
        let raw: Vec<_> = metrics.iter().map(|m| m.p_value).collect();
        for (m, p) in metrics
            .iter_mut()
            .zip(adjust_p_values(&raw, spec.adjustment)?)
        {
            m.adjusted_p_value = p;
        }
    }
    let simultaneous = critical_value(&mut maxima, spec.level);
    for test in metrics {
        (test.simultaneous_lower, test.simultaneous_upper) =
            bounds(test.estimate, test.std_error * simultaneous, direction)?;
    }
    Ok(())
}

/// Test one statistic or a family of statistics on jointly resampled observations.
///
/// Resample circular blocks of complete rows. Each centered bootstrap error
/// is divided by the corresponding sample standard deviation across draws.
/// The maximum of the absolute (two-sided) or directed (one-sided) errors
/// gives simultaneous intervals. Romano–Wolf p-values use stepdown maxima.
/// Other corrections use only marginal p-values and leave the simultaneous
/// intervals unchanged. All probabilities include ties and a plus-one correction.
///
/// Use regular statistics of stationary, weakly dependent observations. Very
/// small denominators, extremes, path-dependent metrics and changing regimes
/// can invalidate bootstrap inference. Include the full prespecified family.
///
/// # References
///
/// * Politis and Romano (1992), [A Circular Block-Resampling Procedure for Stationary Data](https://statistics.stanford.edu/technical-reports/circular-block-resampling-procedure-stationary-data).
/// * Romano and Wolf (2005), [Stepwise Multiple Testing as Formalized Data Snooping](https://doi.org/10.1111/j.1468-0262.2005.00615.x).
///   The stepdown procedure applies to adjusted probabilities. Simultaneous
///   limits use the single-step maximum.
///
/// # Arguments
///
/// * `data` - Flat row-major matrix of at least two consecutive, equally spaced
///   dates, oldest first. Each row must contain exactly one finite value per
///   name in `spec.names`, in that order. Align all columns before calling.
///   Use the units the metric expects, for example per-period decimal returns.
/// * `metric` - Deterministic callback run once on the original matrix and
///   once per common draw with the same layout and length. Return a finite
///   [`crate::MetricValues`] scalar or a nonempty set of finite named values.
///   Keep the variant and labels identical across calls. Apply benchmark
///   adjustments or annualization inside the callback. Errors stop resampling.
/// * `spec` - A [`crate::JointMetricSpec`] defining the ordered columns, seed
///   and circular block length from one through half the date count. Choose
///   at least two draws B and confidence in (0, B/(B+1)]. Key finite nulls
///   in output units by metric label (`value` for a scalar), or leave the
///   map empty for all zeros. Direction and adjustment apply to the entire
///   family. Defaults on deserialization are 999 draws, 0.95 confidence,
///   two-sided tests and Romano–Wolf adjustment.
///
/// # Returns
///
/// Full-sample estimates, tests and confidence bounds in metric units,
/// with the covariance of the resampled estimates. A scalar callback gives
/// one row named `value`. Named outputs are sorted by their keys. Only the
/// endpoint in the unbounded direction is absent for a one-sided interval.
///
/// # Errors
///
/// Rejects invalid data or settings, changing or nonfinite callback outputs,
/// mismatched nulls, unresolved variation, unrepresentable arithmetic and
/// excess work or memory. A callback failure stops the test without retries.
///
/// # Examples
///
/// ```
/// use finstack_quant_core::{Error, math::stats::mean};
/// use finstack_quant_econ::{
///     Alternative, JointMetricSpec, MetricValues, PValueAdjustment, joint_metric_test,
/// };
///
/// let spec = JointMetricSpec {
///     names: vec!["sales".into()], seed: 7, replications: 99, block_length: 1,
///     null_values: Default::default(), level: 0.9,
///     adjustment: PValueAdjustment::RomanoWolf, alternative: Alternative::TwoSided,
/// };
/// let fit = joint_metric_test(
///     &[1., 3., 2., 7., 5., 4., 6., 9.],
///     |sample| mean(sample)?.map(MetricValues::Scalar)
///         .ok_or_else(|| Error::Validation("empty sample".into())),
///     &spec,
/// )?;
/// assert_eq!(fit.n_obs, 8);
/// assert_eq!(fit.metrics[0].name, "value");
/// assert!(fit.metrics[0].simultaneous_lower.is_some());
/// # Ok::<(), Error>(())
/// ```
pub fn joint_metric_test(
    data: &[f64],
    mut metric: impl FnMut(&[f64]) -> Result<MetricValues>,
    spec: &JointMetricSpec,
) -> Result<JointMetricTest> {
    let width = spec.names.len();
    if width == 0 || !data.len().is_multiple_of(width) || data.iter().any(|x| !x.is_finite()) {
        return Err(Error::Validation(
            "Supply complete finite rows in the named series order".into(),
        ));
    }
    let n_obs = data.len() / width;
    let draws = spec.replications;
    check_blocks(n_obs, spec.block_length, draws, spec.level)?;
    crate::check_work(data.len().saturating_mul(draws), "Joint metric bootstrap")?;
    check_workspace(data.len().saturating_add(width.saturating_mul(8)))?;
    check_names(&spec.names, false)?;
    if spec
        .null_values
        .iter()
        .any(|(name, v)| name.trim().is_empty() || !v.is_finite())
    {
        return Err(Error::Validation(
            "Null values require nonblank labels and finite targets".into(),
        ));
    }
    let original = metric(data)?;
    let scalar = matches!(original, MetricValues::Scalar(_));
    let observed = original.checked()?;
    if !spec.null_values.is_empty() && spec.null_values.keys().ne(observed.keys()) {
        return Err(Error::Validation(
            "Supply a finite null for every metric or omit all null values".into(),
        ));
    }
    let count = observed.len();
    let square = count.saturating_mul(count);
    crate::check_work(square.saturating_mul(draws), "Joint metric covariance")?;
    // The covariance routine may need exact rational temporaries for a
    // nearly zero off-diagonal entry.
    check_workspace(
        data.len()
            .saturating_add(square)
            .saturating_add(count.saturating_mul(32))
            .saturating_add(draws.saturating_mul(count + if count > 1 { 64 } else { 1 })),
    )?;
    let mut sample = Vec::with_capacity(data.len());
    let mut errors: Vec<_> = (0..count).map(|_| Vec::with_capacity(draws)).collect();
    let mut resolution_scales: Vec<f64> = observed.values().map(|v| v.abs()).collect();
    let mut rng = Pcg64Rng::new(u64::from(spec.seed), 0);
    for _ in 0..draws {
        sample.clear();
        draw_rows(&mut rng, n_obs, spec.block_length, |i| {
            sample.extend_from_slice(&data[i * width..(i + 1) * width]);
        });
        let values = metric(&sample)?;
        let same_shape = matches!(values, MetricValues::Scalar(_)) == scalar;
        let values = values.checked()?;
        if !same_shape || observed.keys().ne(values.keys()) {
            return Err(Error::Validation(
                "Metric output type and labels must be identical on every sample".into(),
            ));
        }
        for (((column, res_scale), &draw), &estimate) in errors
            .iter_mut()
            .zip(&mut resolution_scales)
            .zip(values.values())
            .zip(observed.values())
        {
            *res_scale = res_scale.max(draw.abs());
            column.push(crate::ensure_finite_computation(
                draw - estimate,
                FINITE_ERROR,
            )?);
        }
    }
    let mut result = summarize(observed, &errors, &resolution_scales, spec, n_obs)?;
    infer(&mut result.metrics, &mut errors, spec)?;
    Ok(result)
}
