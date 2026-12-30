//! Bai–Ng ICp, Ahn–Horenstein ratios and Onatski's edge distribution rule.
//!
//! The rank cap restricts the candidates. The spectrum must also support the
//! eigenvalues used to evaluate a candidate at the cap.
use crate::PcaFit;
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{log, log1p, pow},
        stats::LeastSquares,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Retained dimension of one centered block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum FactorRank {
    /// Retain a given positive number of axes, subject to the block cap.
    Fixed {
        /// Number of axes in decreasing singular value order.
        rank: usize,
    },
    /// Bai–Ng log residual variance with ICp1 penalty.
    BaiNg1,
    /// Bai–Ng log residual variance with ICp2 penalty.
    BaiNg2,
    /// Bai–Ng log residual variance with ICp3 penalty.
    BaiNg3,
    /// Maximum successive eigenvalue ratio from rank one. Requires one
    /// positive eigenvalue beyond the cap.
    EigenRatio,
    /// Maximum ratio of successive log residual variance reductions.
    /// Requires two positive eigenvalues beyond the cap.
    GrowthRatio,
    /// Iterated Onatski edge gaps. Requires at least five positive eigenvalues
    /// beyond the cap for the initial edge fit.
    Onatski,
}

pub(super) fn invalid(s: &str) -> Error {
    Error::Validation(s.into())
}

fn edge(lambda: &[f64], cap: usize) -> Result<usize> {
    if cap.saturating_add(5) > lambda.len() {
        return Err(invalid(
            "Onatski needs five positive eigenvalues beyond the cap",
        ));
    }
    let mut k = cap;
    for _ in 0..64 {
        let x = [k, k + 1, k + 2, k + 3, k + 4].map(|v| pow(v as f64, 2. / 3.));
        let slope = LeastSquares::fit(&x, 1, &lambda[k..k + 5], true, None)?.coefficients()[1];
        let r = (1..=cap)
            .rev()
            .find(|&r| lambda[r - 1] - lambda[r] >= 2. * slope.abs() && lambda[r - 1] > lambda[r])
            .unwrap_or(0);
        if r == k {
            return Ok(r);
        }
        k = r;
    }
    Err(Error::Computation(
        "Onatski edge rank failed to stabilize".into(),
    ))
}

pub(crate) fn select_rank(fit: &PcaFit, cap: usize, method: FactorRank) -> Result<usize> {
    let n = fit.n_obs as f64;
    let p = fit.names.len() as f64;
    let v = &fit.eigenvalues;
    if fit.components != fit.rank
        || v.len() != fit.rank
        || cap == 0
        || cap > fit.names.len().min(fit.n_obs.saturating_sub(1))
    {
        return Err(invalid(
            "rank selection needs a full spectrum and admissible positive cap",
        ));
    }
    let mut residual = vec![0.; v.len() + 1];
    for j in (0..v.len()).rev() {
        residual[j] = residual[j + 1] + v[j] / v[0];
    }
    let rank = match method {
        FactorRank::Fixed { rank } => {
            if rank == 0 || rank > cap.min(fit.rank) {
                return Err(invalid(
                    "fixed factor rank exceeds available variation or cap",
                ));
            }
            rank
        }
        FactorRank::Onatski => edge(v, cap)?,
        FactorRank::EigenRatio | FactorRank::GrowthRatio => {
            if cap + 1 + usize::from(method == FactorRank::GrowthRatio) > v.len() {
                return Err(invalid(
                    "factor ratio needs positive eigenvalues beyond the cap",
                ));
            }
            let growth = |j: usize| log1p(v[j] / v[0] / residual[j + 1]);
            let mut best = 1;
            let mut max = 0.;
            for r in 1..=cap {
                let ratio = if method == FactorRank::EigenRatio {
                    v[r - 1] / v[r]
                } else {
                    growth(r - 1) / growth(r)
                };
                if ratio > max {
                    max = ratio;
                    best = r
                }
            }
            best
        }
        FactorRank::BaiNg1 | FactorRank::BaiNg2 | FactorRank::BaiNg3 => {
            let h = n * p / (n + p);
            let penalty = if method == FactorRank::BaiNg1 {
                log(h) / h
            } else if method == FactorRank::BaiNg2 {
                log(n.min(p)) / h
            } else {
                log(n.min(p)) / n.min(p)
            };
            let mut k = 0;
            let mut best = log(residual[0]);
            for (r, &loss) in residual.iter().enumerate().take(cap + 1).skip(1) {
                if loss <= 0. {
                    k = r;
                    break;
                }
                let ic = log(loss) + r as f64 * penalty;
                if ic < best {
                    best = ic;
                    k = r
                }
            }
            k
        }
    };
    let singular = &fit.singular_values;
    if rank > 0
        && rank < fit.rank
        && singular[rank - 1] - singular[rank] <= 8. * f64::EPSILON * n.max(p) * singular[0]
    {
        return Err(invalid("factor count splits a repeated singular subspace"));
    }
    Ok(rank)
}
