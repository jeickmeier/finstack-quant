//! Nonlinear pair formation and frozen out-of-sample regression.
//!
//! Distance correlation screens pairs without a target direction. Kernel regression instead
//! treats the last column as the target and learns the hedge from a prefix of the panel.

use super::{dimensions, score, spread_scale};
use crate::{check_work, check_workspace, checks::ensure_finite_computation, scale::scaled_levels};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, powi},
        stats::CenterScale,
        summation::{neumaier_sum, scaled_dot},
    },
};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Pairwise dependence and connected groups inferred from the same formation sample.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClusterFit {
    /// Symmetric biased sample distance correlations in input column order.
    pub dependence: Vec<Vec<f64>>,
    /// Zero-based group IDs by input column, assigned in order of first appearance.
    pub labels: Vec<usize>,
}

fn distances(values: &[f64]) -> Result<Vec<f64>> {
    let (v, _) = scaled_levels(values)?;
    let n = v.len();
    let mut means = Vec::with_capacity(n);
    for &x in &v {
        means.push(neumaier_sum(v.iter().map(|y| (x - y).abs()))? / n as f64);
    }
    let grand = neumaier_sum(means.iter().copied())? / n as f64;
    let mut out = Vec::with_capacity(n * n);
    for (i, x) in v.iter().enumerate() {
        for (j, y) in v.iter().enumerate() {
            out.push((x - y).abs() - means[i] - means[j] + grand);
        }
    }
    let norm = scaled_dot(&out, &out)?.sqrt();
    if norm == 0. {
        return Err(Error::Validation("Constant clustering margin".into()));
    }
    for v in &mut out {
        *v /= norm;
    }
    Ok(out)
}

/// Group related securities by distance correlation.
///
/// Connect any pair at or above the cutoff and return connected components.
/// A chain can connect weakly related endpoints. Dependence is unsigned
/// and can capture nonlinear relationships. It does not imply stationarity.
///
/// # Arguments
///
/// * `x` - Aligned panel flattened by row with at least four complete observations of every
///   security. Use finite values in fixed units and allow variation in each column. Supply
///   returns to screen return dependence or levels to screen level dependence.
/// * `names` - At least two nonblank security labels, unique after trimming. The order sets
///   the width of each row and maps the returned group labels to securities.
/// * `cutoff` - Minimum distance correlation needed to connect two securities, inclusive and
///   in `[0, 1]`. Securities linked through intermediate names can share a group even when
///   their direct correlation falls below this threshold.
///
/// # Returns
///
/// The square dependence matrix and one connected-component label per column. Labels start
/// at zero and follow first appearance in input order.
///
/// # Errors
///
/// Rejects invalid inputs, constant columns, excessive quadratic memory or
/// work and numerically unresolved dependence.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::pair_clusters;
///
/// let levels = [1., 2., 2., 4., 3., 5., 5., 2., 2., 7., 6., 8.];
/// let clusters = pair_clusters(&levels, &["A".into(), "B".into()], 0.7)?;
/// assert_eq!(clusters.labels.len(), 2);
/// assert_eq!(clusters.dependence.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Székely, Rizzo and Bakirov (2007). [Measuring and Testing Dependence by Correlation of
///   Distances](https://doi.org/10.1214/009053607000000505). Thresholding the sample measure
///   and grouping connected securities is a separate screening choice.
pub fn pair_clusters(x: &[f64], names: &[String], cutoff: f64) -> Result<ClusterFit> {
    let (n, k) = dimensions(x, names)?;
    if n < 4 || !(0.0..=1.).contains(&cutoff) {
        return Err(Error::Validation(
            "Invalid cluster training length or cutoff".into(),
        ));
    }
    let cells = x.len().saturating_mul(n);
    check_workspace(
        cells
            .saturating_add(k.saturating_mul(k))
            .saturating_add(x.len()),
    )?;
    check_work(
        cells.saturating_mul(k.saturating_add(3)),
        "Distance correlation",
    )?;
    let mut dependence = vec![vec![1.; k]; k];
    let mut matrices: Vec<Vec<f64>> = Vec::with_capacity(k);
    for i in 0..k {
        let column: Vec<_> = x.chunks_exact(k).map(|r| r[i]).collect();
        let d = distances(&column)?;
        for (j, other) in matrices.iter().enumerate() {
            let square = scaled_dot(&d, other)?;
            if !(-1e-12..=1. + 1e-12).contains(&square) {
                return Err(Error::Computation("Invalid distance correlation".into()));
            }
            let corr = square.clamp(0., 1.).sqrt();
            dependence[i][j] = corr;
            dependence[j][i] = corr;
        }
        matrices.push(d);
    }
    let mut labels = vec![usize::MAX; k];
    let mut group = 0;
    for root in 0..k {
        if labels[root] != usize::MAX {
            continue;
        }
        labels[root] = group;
        let mut open = vec![root];
        while let Some(i) = open.pop() {
            for (j, label) in labels.iter_mut().enumerate() {
                if *label == usize::MAX && dependence[i][j] >= cutoff {
                    *label = group;
                    open.push(j);
                }
            }
        }
        group += 1;
    }
    Ok(ClusterFit { dependence, labels })
}

/// Return held-out target minus prediction from Gaussian kernel ridge regression.
///
/// Fit an unpenalized intercept and a nonlinear function of all earlier columns.
/// Scores use contemporaneous predictors and become available after the row closes.
/// The regression is frozen at the formation cutoff.
///
/// # Arguments
///
/// * `x` - Finite panel flattened oldest row first with one column per name. The last column
///   is the dependent level in the desired residual units. All preceding columns are
///   contemporaneous predictors, each with positive training dispersion.
/// * `names` - Nonblank column labels, unique after trimming, with at least one predictor
///   followed by the target. Their count defines the row width of `x`.
/// * `training` - Number of leading rows used to fit predictor scales and the regression.
///   Supply at least two and leave at least one later row for scoring.
/// * `bandwidth` - Finite positive Gaussian length scale in population-standardized
///   predictor units. Increasing it makes the kernel decay more slowly with distance from a
///   training observation.
/// * `penalty` - Finite positive ridge added to the kernel diagonal for a summed squared
///   error objective. A larger value penalizes the fitted nonlinear component more strongly.
///   The intercept remains unpenalized.
///
/// # Returns
///
/// One signed error in target units per holdout row, starting at zero-based row `training`.
/// Positive values indicate a target above its contemporaneous fitted value.
///
/// # Errors
///
/// Rejects invalid shapes, constant training predictors, excessive work,
/// and unresolved numerical solves or predictions.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::kernel_residuals;
///
/// let panel = [1., 2., 2., 4., 3., 8., 2.5, 5., 3.5, 9.];
/// let errors = kernel_residuals(&panel, &["factor".into(), "target".into()], 3, 1., 0.1)?;
/// assert_eq!(errors.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Saunders, Gammerman and Vovk (1998). [Ridge Regression Learning Algorithm in Dual
///   Variables](https://eprints.soton.ac.uk/258942/1/Dualrr_ICML98.pdf). The Gaussian kernel
///   fit here also includes an unpenalized intercept.
pub fn kernel_residuals(
    x: &[f64],
    names: &[String],
    training: usize,
    bandwidth: f64,
    penalty: f64,
) -> Result<Vec<f64>> {
    let (n, k) = dimensions(x, names)?;
    if !(2..n).contains(&training)
        || !bandwidth.is_finite()
        || bandwidth <= 0.
        || !penalty.is_finite()
        || penalty <= 0.
    {
        return Err(Error::Validation(
            "Invalid kernel training length, bandwidth or penalty".into(),
        ));
    }
    let square = training.saturating_mul(training);
    check_workspace(
        square
            .saturating_mul(3)
            .saturating_add(x.len().saturating_mul(4)),
    )?;
    check_work(
        square
            .saturating_mul(training)
            .saturating_add(x.len().saturating_mul(training)),
        "Kernel regression",
    )?;
    if 1. + penalty <= 1. {
        return Err(Error::Computation("Kernel penalty below resolution".into()));
    }
    let mut predictors = DMatrix::zeros(k - 1, n);
    for j in 0..k - 1 {
        let col: Vec<_> = x.chunks_exact(k).take(training).map(|r| r[j]).collect();
        let cs = spread_scale(&col)?;
        for (i, r) in x.chunks_exact(k).enumerate() {
            predictors[(j, i)] = score(&cs, r[j])?;
        }
    }
    let target: Vec<_> = x.chunks_exact(k).map(|r| r[k - 1]).collect();
    let center = CenterScale::fit(&target[..training])?;
    let centered = target
        .iter()
        .map(|&v| center.centered(v))
        .collect::<Result<Vec<_>>>()?;
    let kernel = |i: usize, j: usize| {
        let d2 = (0..k - 1)
            .map(|l| powi((predictors[(l, i)] - predictors[(l, j)]) / bandwidth, 2))
            .sum::<f64>();
        exp(-0.5 * d2)
    };
    let gram = DMatrix::from_fn(training, training, |i, j| {
        if i == j { 1. + penalty } else { kernel(i, j) }
    });
    let factor = gram
        .cholesky()
        .ok_or_else(|| Error::Computation("Singular regularized kernel".into()))?;
    let y = factor.solve(&DVector::from_column_slice(&centered[..training]));
    let ones = factor.solve(&DVector::from_element(training, 1.));
    let intercept = ensure_finite_computation(
        neumaier_sum(y.iter().copied())? / neumaier_sum(ones.iter().copied())?,
        "Kernel intercept",
    )?;
    let alpha = y - ones * intercept;
    (training..n)
        .map(|i| {
            let fitted = neumaier_sum((0..training).map(|j| kernel(i, j) * alpha[j]))?;
            ensure_finite_computation(centered[i] - intercept - fitted, "Kernel residual")
        })
        .collect()
}
