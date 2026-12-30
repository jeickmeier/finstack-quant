//! Exact or forward continuous support search with one common lag space.
//!
//! The support limits the response weights while the predictor still uses all lagged legs.
//! This keeps fitted variance shares comparable across candidate supports and against the
//! dense lower bound.

use super::{direction, project_basket};
use crate::{check_work, cointegration::decompose};
use finstack_quant_core::{
    Error, Result,
    math::{elementary::powi, linalg::BoundedSvd},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Subset search for continuously weighted baskets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SparseSearch {
    /// Independently enumerate all subsets at each size, in column order.
    Exhaustive,
    /// Start from the best pair and greedily add one leg per step.
    Forward,
}

/// Select how [`crate::sparse_basket()`] expands the candidate set of securities.
/// The support limit constrains the response basket while all lagged columns remain predictors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SparseSpec {
    /// At least two nonblank security labels in panel order, unique after trimming. This order
    /// also indexes the full weight vector.
    pub names: Vec<String>,
    /// Largest support to evaluate, from two through the column count. The path records every
    /// size from two to this cap.
    pub max_legs: usize,
    /// Exact enumeration or greedy expansion from the best pair.
    pub search: SparseSearch,
}

/// Continuous Box–Tiao solution on the selected subset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SparseFit {
    /// Search method used at every size.
    pub search: SparseSearch,
    /// Selected names at each size, aligned with path. Exhaustive subsets need not be nested.
    pub supports: Vec<Vec<String>>,
    /// Subsets evaluated at each size from two through the requested cap.
    pub evaluated: Vec<usize>,
    /// Final selected names in column order for exhaustive search or order of inclusion for forward search.
    pub selected: Vec<String>,
    /// Full column-order weights, zero outside the subset, largest magnitude normalized to +1.
    pub weights: Vec<f64>,
    /// Fitted variance share for each support size from two to the requested cap.
    pub path: Vec<f64>,
    /// Unrestricted fitted variance share, a lower bound for every subset.
    pub lower_bound: f64,
}

struct Candidate {
    indices: Vec<usize>,
    response: BoundedSvd,
    model: BoundedSvd,
    score: f64,
}

// Walk sorted combinations in lexicographic order, retaining one subset at a time.
fn combinations(
    k: usize,
    size: usize,
    mut visit: impl FnMut(Vec<usize>) -> Result<()>,
) -> Result<()> {
    let mut columns: Vec<_> = (0..size).collect();
    loop {
        visit(columns.clone())?;
        let Some(i) = (0..size).rev().find(|&i| columns[i] < k - size + i) else {
            return Ok(());
        };
        columns[i] += 1;
        for j in i + 1..size {
            columns[j] = columns[j - 1] + 1;
        }
    }
}

// Check all requested sizes before running even the first projection. The
// binomial recurrence uses a wider accumulator than the supported work cap.
fn counts(k: usize, max_legs: usize, search: SparseSearch) -> Result<Vec<usize>> {
    let mut count = k as u128;
    let mut work = 0usize;
    let mut out = Vec::with_capacity(max_legs - 1);
    for size in 2..=max_legs {
        count = if size == 2 || search == SparseSearch::Exhaustive {
            count * (k - size + 1) as u128 / size as u128
        } else {
            (k - size + 1) as u128
        };
        let steps = usize::try_from(count)
            .map_err(|_| Error::Validation("Sparse subset count exceeds platform range".into()))?;
        work = work.saturating_add(
            steps
                .saturating_mul(k)
                .saturating_mul(size)
                .saturating_mul(size)
                .saturating_mul(5),
        );
        check_work(work, "Sparse basket selection")?;
        out.push(steps);
    }
    Ok(out)
}

/// Select continuous weights minimizing fitted variance share on each support.
///
/// Exhaustive search refits every subset at every requested size. Forward
/// selection starts with the best pair and
/// greedily expands it. All lagged legs remain predictors. Exact ties retain
/// the first subset visited. Weights on selected columns may be zero.
/// Exposure and turnover limits belong to the separate integer grid optimizer.
///
/// # Arguments
///
/// * `x` - At least `2k + 2` complete, equally spaced rows of finite formation levels for
///   `k` securities. Flatten oldest row first in `spec.names` order with consistent units
///   per leg. All columns remain lagged predictors, even when excluded from a response
///   basket.
/// * `spec` - [`crate::SparseSpec`] fixes the column labels and the largest support to
///   evaluate, from two through the column count. Choose exhaustive enumeration for an
///   optimum at each size or forward search for a nested sequence starting from the best
///   pair.
///
/// # Returns
///
/// The winning support and full-width signed weights at the requested cap, plus supports,
/// candidate counts and fitted variance shares for each size from two through the cap.
/// Forward search reports its greedy path.
///
/// # Errors
///
/// Rejects invalid or rank-deficient panels, unidentified winning directions,
/// excessive search work and unresolved numerical decompositions. No partial
/// solution or automatic change of method is returned on budget exhaustion.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{SparseSearch, SparseSpec, sparse_basket};
///
/// let levels = [
///     1., 2., 4., 2., 4., 3., 3., 5., 6., 5., 2., 2., 2., 7., 8., 6., 8., 4.,
///     9., 2., 1., 4., 8., 7., 3., 9., 6., 7., 3., 4., 8., 7., 3., 2., 8., 2.,
/// ];
/// let fit = sparse_basket(&levels, &SparseSpec {
///     names: vec!["A".into(), "B".into(), "C".into()],
///     max_legs: 2, search: SparseSearch::Exhaustive,
/// })?;
/// assert_eq!(fit.selected.len(), 2);
/// assert_eq!(fit.weights.len(), 3); // Retains the zero for the excluded column.
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * d’Aspremont (2007). [Identifying Small Mean Reverting
///   Portfolios](https://arxiv.org/abs/0708.3048). The forward method expands a sparse subset
///   greedily. Exact enumeration is also available.
pub fn sparse_basket(x: &[f64], spec: &SparseSpec) -> Result<SparseFit> {
    let names = &spec.names;
    let max_legs = spec.max_legs;
    let k = names.len();
    if !(2..=k).contains(&max_legs) {
        return Err(Error::Validation("Invalid sparse basket size".into()));
    }
    super::dimensions(x, names)?;
    let evaluated = counts(k, max_legs, spec.search)?;
    let p = project_basket(x, names)?;
    let n = x.len() / k - 1;
    let missing = || Error::Computation("Missing sparse basket basis".into());
    // B=U R, R=S V'. All candidate response and fitted norms are preserved
    // by R and H=U_lag' U R. Avoid reprojecting n rows per candidate.
    let mut r = p.response.v_t().ok_or_else(missing)?.clone();
    for (i, &s) in p.response.singular_values().iter().enumerate() {
        r.row_mut(i).scale_mut(s);
    }
    let h = p
        .lag
        .u()
        .ok_or_else(missing)?
        .tr_mul(p.response.u().ok_or_else(missing)?)
        * &r;
    let lower_bound = powi(p.model.singular_values()[k - 1], 2);
    let mut supports = Vec::new();
    let mut selected = Vec::new();
    let mut path = Vec::new();
    for size in 2..=max_legs {
        let mut best: Option<Candidate> = None;
        let mut consider = |indices: Vec<usize>| -> Result<()> {
            let response = decompose(r.select_columns(&indices), true)?;
            // H_S V_S S_S^-1 gives fitted values for orthonormal response coordinates.
            let mut fitted =
                h.select_columns(&indices) * response.v_t().ok_or_else(missing)?.transpose();
            for (j, &s) in response.singular_values().iter().enumerate() {
                fitted.column_mut(j).scale_mut(1. / s);
            }
            let model = decompose(fitted, false)?;
            let score = powi(model.singular_values()[size - 1], 2);
            if !score.is_finite()
                || score + 64. * f64::EPSILON * (n as f64) < lower_bound
                || score > 1. + 64. * f64::EPSILON * n as f64
            {
                return Err(Error::Computation("Unresolved sparse projection".into()));
            }
            if best.as_ref().is_none_or(|b| score < b.score) {
                best = Some(Candidate {
                    indices,
                    response,
                    model,
                    score,
                });
            }
            Ok(())
        };
        if size == 2 || spec.search == SparseSearch::Exhaustive {
            combinations(k, size, consider)?;
        } else {
            for j in 0..k {
                if !selected.contains(&j) {
                    let mut indices = selected.clone();
                    indices.push(j);
                    consider(indices)?;
                }
            }
        }
        let candidate = best.ok_or_else(missing)?;
        path.push(candidate.score);
        selected = candidate.indices;
        let labels: Vec<_> = selected.iter().map(|&j| names[j].clone()).collect();
        supports.push(labels.clone());
        if size == max_legs {
            let scales: Vec<_> = selected.iter().map(|&i| p.scales[i]).collect();
            let active = direction(&candidate.response, &candidate.model, &scales, n)?;
            let mut weights = vec![0.; k];
            for (&j, w) in selected.iter().zip(active) {
                weights[j] = w;
            }
            return Ok(SparseFit {
                selected: labels,
                search: spec.search,
                supports,
                evaluated,
                weights,
                path,
                lower_bound,
            });
        }
    }
    Err(missing())
}
