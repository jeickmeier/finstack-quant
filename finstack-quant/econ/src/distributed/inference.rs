//! PSS conditional-level restrictions and simulated unit-root nulls.
//!
//! Compare the right tail for joint restrictions and the left tail for
//! adjustment. Always preserve I(0), I(1) order even though the second
//! critical point is more negative for the t test.

use super::{
    bounds::{ArdlBoundsSpec, ArdlCase, DistributedOrder},
    critical,
};
use crate::{
    LinearFit, WaldSpec, check_work, check_workspace, ensure_finite_computation, wald_test,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        random::Pcg64Rng,
        stats::{LeastSquares, quantile_sorted},
        summation::scaled_dot,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Source of the I(0) and I(1) critical points.
///
/// Count both branches of an asymmetric driver separately. Only `Simulation`
/// supplies tail probabilities. The other choices classify the observed
/// statistic using the supplied or tabulated cutoffs alone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ArdlReference {
    /// Independent large-sample approximation using 50,000 Gaussian draws
    /// of length 1,000 for 1–10 expanded drivers, at sizes 0.10, 0.05 or 0.01.
    Asymptotic,
    /// Matched published or externally calibrated reference for this exact
    /// deterministic case, expanded driver count, tail size and sample convention.
    Critical {
        /// Right-tail F critical values in I(0), I(1) order, positive and increasing.
        f: [f64; 2],
        /// Left-tail t values in I(0), I(1) order, negative and decreasing.
        /// Required for cases I, III, V and forbidden for cases II and IV.
        #[serde(default)]
        t: Option<[f64; 2]>,
    },
    /// Paired independent Gaussian null simulations with the selected lag orders.
    Simulation {
        /// Number of replications in each bound, with at least ten expected tail draws.
        draws: usize,
        /// Unsigned 32-bit PCG seed. Both bounds share the same independent innovations.
        seed: u32,
        /// Effective regression rows per draw, strictly above the selected equation
        /// rank. Defaults to the estimation sample size.
        #[serde(default)]
        periods: Option<usize>,
    },
}

/// Evidence against the null of no levels relationship at the specified size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArdlDecision {
    /// Strictly beyond both critical values in the rejection direction.
    Reject,
    /// On the nonrejection side of both critical points, excluding ties.
    DoNotReject,
    /// Between the two critical points or tied at a boundary.
    Inconclusive,
}

/// Nonstandard reference for a joint F or signed t statistic.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArdlBoundTest {
    /// Conditional F statistic or signed lagged-outcome t ratio.
    pub statistic: f64,
    /// Number of restrictions defining the statistic.
    pub restrictions: usize,
    /// Tail size used for both critical points.
    pub alpha: f64,
    /// Critical values in I(0), I(1) order. For t the second is more negative.
    pub critical: [f64; 2],
    /// Add-one simulated tail probabilities in the same order, absent for tabulated values.
    pub p_values: Option<[f64; 2]>,
    /// Three-way decision allowing ties and the intermediate region.
    pub decision: ArdlDecision,
}

fn outcome(
    statistic: f64,
    restrictions: usize,
    alpha: f64,
    critical: [f64; 2],
    p_values: Option<[f64; 2]>,
    left: bool,
) -> Result<ArdlBoundTest> {
    let sign = if left { -1. } else { 1. };
    let [lo, hi] = critical.map(|c| c * sign);
    if !(lo > 0. && hi > lo && hi.is_finite()) {
        return Err(Error::Validation("ARDL critical values must be ordered by integration and tail. Increase simulation draws when bounds cross.".into()));
    }
    let decision = if sign * statistic > hi {
        ArdlDecision::Reject
    } else if sign * statistic < lo {
        ArdlDecision::DoNotReject
    } else {
        ArdlDecision::Inconclusive
    };
    Ok(ArdlBoundTest {
        statistic,
        restrictions,
        alpha,
        critical,
        p_values,
        decision,
    })
}

struct Reference {
    f: [f64; 2],
    t: Option<[f64; 2]>,
    fp: Option<[f64; 2]>,
    tp: Option<[f64; 2]>,
}

fn large_sample(s: &ArdlBoundsSpec, k: usize) -> Result<Reference> {
    let index = [0.10_f64, 0.05, 0.01]
        .iter()
        .position(|a| (a - s.alpha).abs() <= f64::EPSILON);
    let Some(a) = index.filter(|_| (1..=10).contains(&k)) else {
        return Err(Error::Validation(
            "large-sample ARDL table needs 1–10 expanded drivers and alpha 0.10, 0.05 or 0.01"
                .into(),
        ));
    };
    let c = match s.case {
        ArdlCase::None => 0,
        ArdlCase::RestrictedConstant => 1,
        ArdlCase::Constant => 2,
        ArdlCase::RestrictedTrend => 3,
        ArdlCase::Trend => 4,
    };
    Ok(Reference {
        f: critical::F[a][c][k - 1],
        t: s.case.t_test().then(|| critical::T[a][c / 2][k - 1]),
        fp: None,
        tp: None,
    })
}

fn null_stats(
    case: ArdlCase,
    order: &DistributedOrder,
    start: usize,
    y: &[f64],
    x: &[Vec<f64>],
) -> Result<(f64, f64)> {
    let (design, response) = order.design(case, start, y, x);
    let width = order.width(case);
    let full = LeastSquares::fit(&design, width, &response, case.intercept(), None)?;
    let rss = full.rss()?;
    let mse = rss / full.residual_dof() as f64;
    let from = 1 + order.q.len();
    let to = width - usize::from(case == ArdlCase::RestrictedTrend);
    let intercept = case.intercept() && case != ArdlCase::RestrictedConstant;
    let restricted = if from == to && !intercept {
        scaled_dot(&response, &response)?
    } else {
        let design: Vec<_> = design
            .chunks_exact(width)
            .flat_map(|r| r[from..to].iter().copied())
            .collect();
        LeastSquares::fit(&design, to - from, &response, intercept, None)?.rss()?
    };
    let f = (restricted - rss) / ((from + usize::from(!case.t_test())) as f64 * mse);
    let t = if case.t_test() {
        let j = usize::from(case.intercept());
        let w = full.coefficient_weights()?;
        let n = response.len();
        let weights = &w[j * n..(j + 1) * n];
        let variance = scaled_dot(weights, weights)? * mse;
        full.coefficients()[j] / variance.sqrt()
    } else {
        0.
    };
    Ok((
        ensure_finite_computation(f, "ARDL simulated F overflow")?,
        ensure_finite_computation(t, "ARDL simulated t overflow")?,
    ))
}

fn simulated(
    s: &ArdlBoundsSpec,
    o: &DistributedOrder,
    fit: &LinearFit,
    observed: (f64, Option<f64>),
) -> Result<Reference> {
    let ArdlReference::Simulation {
        draws,
        seed,
        periods,
    } = s.reference
    else {
        return Err(Error::Validation("missing ARDL simulation controls".into()));
    };
    let n = periods.unwrap_or(fit.n_obs);
    if n <= fit.rank || draws as f64 * s.alpha < 10. {
        return Err(Error::Validation(
            "ARDL simulation requires residual degrees of freedom and ten expected draws per tail"
                .into(),
        ));
    }
    let start = o.p.max(o.q.iter().copied().max().unwrap_or(0));
    let total = n.saturating_add(start);
    check_workspace(
        total
            .saturating_mul(fit.rank)
            .saturating_mul(20)
            .saturating_add(draws.saturating_mul(5)),
    )?;
    check_work(
        total
            .saturating_mul(fit.rank)
            .saturating_mul(fit.rank)
            .saturating_mul(4)
            .saturating_mul(draws),
        "ARDL null simulation",
    )?;
    let mut rng = Pcg64Rng::new(u64::from(seed), 0);
    let mut y = vec![0.; total];
    let mut x = vec![vec![0.; o.q.len()]; total];
    let mut f = [Vec::with_capacity(draws), Vec::with_capacity(draws)];
    let mut t = [Vec::with_capacity(draws), Vec::with_capacity(draws)];
    for _ in 0..draws {
        for i in 0..total {
            if i > 0 {
                y[i] = y[i - 1] + rng.normal(0., 1.)?;
            }
            for v in &mut x[i] {
                *v = rng.normal(0., 1.)?;
            }
        }
        for root in 0..2 {
            if root == 1 {
                for i in 1..total {
                    let (prior, current) = x.split_at_mut(i);
                    for (v, z) in current[0].iter_mut().zip(&prior[i - 1]) {
                        *v += z;
                    }
                }
            }
            let (joint, signed) = null_stats(s.case, o, start, &y, &x)?;
            f[root].push(joint);
            t[root].push(signed);
        }
    }
    let tails =
        |values: &mut [Vec<f64>; 2], stat: f64, left: bool| -> Result<([f64; 2], [f64; 2])> {
            let mut cv = [0.; 2];
            let mut p = [0.; 2];
            for (j, v) in values.iter_mut().enumerate() {
                v.sort_by(f64::total_cmp);
                let count = if left {
                    v.partition_point(|&x| x <= stat)
                } else {
                    draws - v.partition_point(|&x| x < stat)
                };
                p[j] = (count + 1) as f64 / (draws + 1) as f64;
                cv[j] = quantile_sorted(v, if left { s.alpha } else { 1. - s.alpha })?
                    .ok_or_else(|| Error::Computation("ARDL simulated tail unavailable".into()))?;
            }
            Ok((cv, p))
        };
    let (f, fp) = tails(&mut f, observed.0, false)?;
    let (t, tp) = if let Some(stat) = observed.1 {
        let (cv, p) = tails(&mut t, stat, true)?;
        (Some(cv), Some(p))
    } else {
        (None, None)
    };
    Ok(Reference {
        f,
        t,
        fp: Some(fp),
        tp,
    })
}

pub(super) fn tests(
    s: &ArdlBoundsSpec,
    o: &DistributedOrder,
    fit: &LinearFit,
) -> Result<(ArdlBoundTest, Option<ArdlBoundTest>)> {
    let ci = usize::from(s.case.intercept());
    let mut columns: Vec<_> = (ci..=ci + o.q.len()).collect();
    match s.case {
        ArdlCase::RestrictedConstant => columns.push(0),
        ArdlCase::RestrictedTrend => columns.push(fit.rank - 1),
        _ => {}
    }
    let r = columns.len();
    let restrictions = columns
        .into_iter()
        .map(|i| {
            let mut row = vec![0.; fit.rank];
            row[i] = 1.;
            row
        })
        .collect();
    let f = wald_test(
        fit,
        &WaldSpec {
            restrictions,
            targets: vec![0.; r],
        },
    )?
    .statistic;
    let t = if s.case.t_test() {
        Some(
            fit.statistics[ci]
                .ok_or_else(|| Error::Validation("unidentified ARDL t statistic".into()))?,
        )
    } else {
        None
    };
    let reference = match s.reference {
        ArdlReference::Critical { f, t } => Reference {
            f,
            t,
            fp: None,
            tp: None,
        },
        ArdlReference::Asymptotic => large_sample(s, o.q.len())?,
        ArdlReference::Simulation { .. } => simulated(s, o, fit, (f, t))?,
    };
    let ft = outcome(f, r, s.alpha, reference.f, reference.fp, false)?;
    let tt = match (t, reference.t) {
        (Some(stat), Some(cv)) => Some(outcome(stat, 1, s.alpha, cv, reference.tp, true)?),
        (None, None) => None,
        _ => {
            return Err(Error::Validation(
                "ARDL t bounds are required only for cases I, III and V".into(),
            ));
        }
    };
    Ok((ft, tt))
}
