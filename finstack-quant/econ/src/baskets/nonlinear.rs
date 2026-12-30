//! Nonlinear pair formation and frozen out-of-sample regression.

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

/// Formation dependence and single-linkage groups.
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

/// Group related securities by [distance correlation](https://doi.org/10.1214/009053607000000505).
///
/// Connect any pair at or above the cutoff and return connected components.
/// A chain can connect weakly related endpoints. Dependence is unsigned
/// and can capture nonlinear relationships. It does not imply stationarity.
///
/// # Arguments
///
/// * `x` - At least four aligned formation rows of finite observations, flattened
///   row first, in fixed units per column. Use returns for a return similarity screen.
/// * `names` - Unique, nonempty column labels for two or more securities.
/// * `cutoff` - Inclusive distance correlation threshold in `[0, 1]`.
///
/// # Errors
///
/// Rejects invalid inputs, constant columns, excessive quadratic memory or
/// work and numerically unresolved dependence.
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
/// * `x` - Aligned finite rows flattened in chronological order. The last column
///   is the target in fixed units. Earlier columns are contemporaneous predictors.
/// * `names` - Unique column names in panel order, target last, at least two.
/// * `training` - Number of training rows, at least two, leaving one or more later rows.
/// * `bandwidth` - Positive Gaussian length scale after population standardization
///   of each predictor on training rows only.
/// * `penalty` - Positive diagonal ridge added to the kernel matrix for a summed
///   squared error objective. The intercept is unpenalized.
///
/// # Errors
///
/// Rejects invalid shapes, constant training predictors, excessive work,
/// and unresolved numerical solves or predictions.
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
