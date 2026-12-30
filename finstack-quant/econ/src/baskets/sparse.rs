//! Continuous support search using a common lag space and small projected blocks.

use super::{direction, project_basket};
use crate::{check_work, cointegration::decompose};
use finstack_quant_core::{
    Error, Result,
    math::{elementary::powi, linalg::BoundedSvd},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Continuous Box–Tiao solution on a greedily selected subset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SparseFit {
    /// Selected column names in order of inclusion.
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

/// Select a sparse continuous basket using [forward selection](https://arxiv.org/abs/0708.3048).
///
/// Compare every pair, then add the best remaining leg at each step. Refit
/// all active coefficients at each step with every lagged column predicting.
/// The best pair is exhaustive. Larger supports are heuristic. A coefficient
/// within the selected support may be zero. No exposure or turnover bounds.
///
/// # Arguments
///
/// * `x` - Finite consecutive equally spaced formation levels, oldest row first
///   flattened in fixed units per leg. Supply at least 2k + 2 rows for k legs.
/// * `names` - Unique nonempty labels in column order.
/// * `max_legs` - Requested support size between two and the column count.
///
/// # Errors
///
/// Rejects invalid or rank-deficient panels, unidentified winning directions,
/// excessive work and unresolved numerical decompositions.
pub fn sparse_basket(x: &[f64], names: &[String], max_legs: usize) -> Result<SparseFit> {
    let k = names.len();
    if !(2..=k).contains(&max_legs) {
        return Err(Error::Validation("Invalid sparse basket size".into()));
    }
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
    let mut work = 0usize;
    let mut selected = Vec::new();
    let mut path = Vec::new();
    for size in 2..=max_legs {
        let count = if size == 2 {
            k * (k - 1) / 2
        } else {
            k - size + 1
        };
        work = work.saturating_add(
            count
                .saturating_mul(k)
                .saturating_mul(size)
                .saturating_mul(size)
                .saturating_mul(5),
        );
        check_work(work, "Sparse basket selection")?;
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
        if size == 2 {
            for i in 0..k {
                for j in i + 1..k {
                    consider(vec![i, j])?;
                }
            }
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
        if size == max_legs {
            let scales: Vec<_> = selected.iter().map(|&i| p.scales[i]).collect();
            let active = direction(&candidate.response, &candidate.model, &scales, n)?;
            let mut weights = vec![0.; k];
            for (&j, w) in selected.iter().zip(active) {
                weights[j] = w;
            }
            return Ok(SparseFit {
                selected: selected.iter().map(|&j| names[j].clone()).collect(),
                weights,
                path,
                lower_bound,
            });
        }
    }
    Err(missing())
}
