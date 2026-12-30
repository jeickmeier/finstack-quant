//! Normal-score correlations and conditional Gaussian probabilities.

use super::margins;
use crate::{check_work, check_workspace};
use finstack_quant_core::{
    Error, Result,
    math::{
        special_functions::{norm_cdf, standard_normal_inv_cdf},
        stats::correlation,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Frozen rank margins and Gaussian pair-copula fit evaluated on later rows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VineFit {
    /// Conditional probabilities for the last column, starting at the first held-out row.
    pub probabilities: Vec<f64>,
    /// Partial correlations in tree order. Row i contains edges from root i
    /// to columns i+1 onward, conditional on columns before i.
    pub correlations: Vec<Vec<f64>>,
}

/// Evaluate a Gaussian C-vine conditional CDF, including a single pair for two columns.
///
/// Fit empirical margins and each pair correlation on the training prefix only.
/// Midranks divided by n+1 and half steps outside the sample keep quantiles finite.
/// Each tree applies the Gaussian conditional CDF in normal-score coordinates.
/// A small probability indicates a low target given the other observations.
///
/// # Arguments
///
/// * `x` - Finite chronological observations flattened by row. Use aligned
///   returns or comparable stationary measures in fixed units per column.
/// * `names` - Unique column names in conditioning order, target last, at least two.
/// * `training` - Number of formation rows, greater than the number of columns
///   and strictly less than the total number of rows.
///
/// # Errors
///
/// Rejects missing holdout rows, constant or singular training margins,
/// malformed inputs, excessive work and unresolved numerical operations.
pub fn vine_scores(x: &[f64], names: &[String], training: usize) -> Result<VineFit> {
    let (n, k) = super::super::dimensions(x, names)?;
    if training <= k || training >= n {
        return Err(Error::Validation(
            "Vine needs more training rows than legs and a holdout".into(),
        ));
    }
    check_workspace(x.len().saturating_mul(5))?;
    check_work(
        x.len()
            .saturating_mul(k.saturating_add(n.ilog2() as usize + 1)),
        "Gaussian vine",
    )?;
    let mut scores = margins(x, k, training)?;
    for column in &mut scores {
        for z in column.iter_mut() {
            *z = standard_normal_inv_cdf(*z)?;
        }
        // Tied margins have unequal empirical score variances. Partial
        // correlations require unit-variance regression residuals during
        // estimation. Held-out quantiles retain their standard normal scale
        // for the fitted conditional CDF.
        let moments = super::super::spread_scale(&column[..training])?;
        for z in &mut column[..training] {
            *z = super::super::score(&moments, *z)?;
        }
    }
    let mut correlations = Vec::with_capacity(k - 1);
    for i in 0..k - 1 {
        let (roots, children) = scores.split_at_mut(i + 1);
        let root = &roots[i];
        let mut edges = Vec::with_capacity(children.len());
        for target in children {
            let r = correlation(&root[..training], &target[..training])?
                .ok_or_else(|| Error::Validation("Constant vine margin".into()))?;
            let variance = (1. - r) * (1. + r);
            if !variance.is_finite() || variance <= 64. * f64::EPSILON * training as f64 {
                return Err(Error::Validation("Singular Gaussian vine edge".into()));
            }
            for (z, u) in target.iter_mut().zip(root) {
                *z = (-r).mul_add(*u, *z) / variance.sqrt();
            }
            edges.push(r);
        }
        correlations.push(edges);
    }
    let probabilities = scores[k - 1][training..]
        .iter()
        .map(|&v| norm_cdf(v))
        .collect::<Result<_>>()?;
    Ok(VineFit {
        probabilities,
        correlations,
    })
}
