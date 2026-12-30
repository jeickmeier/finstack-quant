//! Equal-count bins with optional partial regression.
//!
//! Adjust both axes on the same observations, then bin in adjusted horizontal
//! order. Preserve ties before compacting the occupied bins and returning
//! memberships in original row order.

use super::common::{check_xy, control_width, finite, invalid};
use finstack_quant_core::{
    Result,
    math::stats::{LeastSquares, mean},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Binned scatterplot inputs in observation order.
///
/// Omit both controls and groups for raw means. With adjustment, retain
/// more rows than the sum of group count and control width. A single
/// intercept group applies when only linear controls are given.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BinscatterSpec {
    /// One finite horizontal coordinate per response, in a common scale.
    pub x: Vec<f64>,
    /// Finite vertical coordinates aligned with x.
    pub y: Vec<f64>,
    /// Requested number of equal-count bins, from one through sample size.
    pub bins: usize,
    /// Optional linear controls, one row per observation without a constant.
    pub controls: Option<Vec<Vec<f64>>>,
    /// Optional one-way fixed-effect codes, one per observation.
    pub groups: Option<Vec<i32>>,
}

/// Occupied bins in increasing adjusted x order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BinscatterFit {
    /// Bin means in original horizontal units.
    pub x: Vec<f64>,
    /// Bin means in original vertical units.
    pub y: Vec<f64>,
    /// Number of original observations contributing to each occupied bin.
    pub counts: Vec<usize>,
    /// Zero-based occupied-bin index for each input row.
    pub membership: Vec<usize>,
}

fn average(values: &[f64]) -> Result<f64> {
    mean(values)?.ok_or_else(|| invalid("empty binscatter group"))
}

fn adjust(spec: &BinscatterSpec, k: usize) -> Result<(Vec<f64>, Vec<f64>)> {
    let n = spec.x.len();
    if spec.groups.is_none() && k == 0 {
        return Ok((spec.x.clone(), spec.y.clone()));
    }
    let mut groups = BTreeMap::<i32, Vec<usize>>::new();
    for i in 0..n {
        groups
            .entry(spec.groups.as_ref().map_or(0, |g| g[i]))
            .or_default()
            .push(i);
    }
    if groups.len() + k >= n {
        return Err(invalid(
            "binscatter controls leave no residual degrees of freedom",
        ));
    }
    let demean = |values: &mut [f64]| -> Result<()> {
        for group in groups.values() {
            let v: Vec<_> = group.iter().map(|&i| values[i]).collect();
            let center = average(&v)?;
            for &i in group {
                values[i] = finite(values[i] - center)?;
            }
        }
        Ok(())
    };
    let mut design = vec![0.; k * n];
    if let Some(rows) = &spec.controls {
        for j in 0..k {
            let mut column: Vec<_> = rows.iter().map(|row| row[j]).collect();
            demean(&mut column)?;
            for (i, v) in column.into_iter().enumerate() {
                design[i * k + j] = v;
            }
        }
    }
    let residualize = |values: &[f64]| -> Result<Vec<f64>> {
        let center = average(values)?;
        let mut result = values.to_vec();
        demean(&mut result)?;
        if k > 0 {
            let model = LeastSquares::fit(&design, k, &result, false, None)?;
            result.copy_from_slice(model.residuals());
        }
        for v in &mut result {
            *v = finite(*v + center)?;
        }
        Ok(result)
    };
    Ok((residualize(&spec.x)?, residualize(&spec.y)?))
}

/// Compute equal-count bins after residualizing both axes and restoring their means.
/// Tied horizontal values all enter the bin containing their first sorted rank.
///
/// # Arguments
///
/// * `spec` - [`crate::BinscatterSpec`] pairs equally weighted finite horizontal
///   and vertical coordinates by observation. Request between one bin and
///   the sample size. For adjustment, supply one fixed-effect code per row,
///   a rectangular matrix of controls without an intercept, or both.
///   Bins are assigned on the adjusted horizontal axis after restoring
///   its original mean.
///
/// # Returns
///
/// One pair of coordinate means and one count per occupied bin. Ties can
/// leave fewer bins than requested. Each input row's `membership` indexes
/// the compact output vectors, even when the input order differs.
///
/// # Errors
///
/// Rejects misaligned, empty or nonfinite inputs, excessive work, invalid bin
/// counts and unidentified controls after removing group means.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{BinscatterSpec, binscatter};
///
/// let bins = binscatter(&BinscatterSpec {
///     x: vec![2., 1., 1., 3., 4., 5.],
///     y: vec![4., 2., 3., 6., 8., 7.],
///     bins: 3, controls: None, groups: None,
/// })?;
/// assert_eq!(bins.membership.len(), 6);
/// assert_eq!(bins.membership[1], bins.membership[2]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Cattaneo, Crump, Farrell and Feng (2024), [On Binscatter](https://doi.org/10.1257/aer.20221576).
///   For context on interpretation. This function returns descriptive bin means after optional residualization.
pub fn binscatter(spec: &BinscatterSpec) -> Result<BinscatterFit> {
    check_xy(&spec.x, &spec.y)?;
    let n = spec.x.len();
    if spec.bins == 0 || spec.bins > n || spec.groups.as_ref().is_some_and(|g| g.len() != n) {
        return Err(invalid(
            "binscatter requires aligned groups and 1 to n bins",
        ));
    }
    let width = control_width(spec.controls.as_deref(), n)?;
    crate::check_workspace(n.saturating_mul(24 + width.saturating_mul(8)))?;
    crate::check_work(
        n.saturating_mul((width + 1).saturating_pow(2))
            .saturating_mul(2),
        "binscatter",
    )?;
    let (x, y) = adjust(spec, width)?;
    let mut order: Vec<_> = (0..n).collect();
    order.sort_by(|&i, &j| x[i].total_cmp(&x[j]));
    let mut fit = BinscatterFit {
        x: vec![],
        y: vec![],
        counts: vec![],
        membership: vec![0; n],
    };
    let mut start = 0;
    while start < n {
        let label = start as u64 * spec.bins as u64 / n as u64;
        let mut end = start + 1;
        while end < n
            && (end as u64 * spec.bins as u64 / n as u64 == label
                || x[order[end]] <= x[order[end - 1]])
        {
            end += 1;
        }
        let rows = &order[start..end];
        for &i in rows {
            fit.membership[i] = fit.counts.len();
        }
        fit.x
            .push(average(&rows.iter().map(|&i| x[i]).collect::<Vec<_>>())?);
        fit.y
            .push(average(&rows.iter().map(|&i| y[i]).collect::<Vec<_>>())?);
        fit.counts.push(rows.len());
        start = end;
    }
    Ok(fit)
}
