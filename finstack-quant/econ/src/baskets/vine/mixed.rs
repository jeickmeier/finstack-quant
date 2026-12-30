//! Sequential maximum pseudo-likelihood for an ordered, simplified C-vine.

use super::pair::Pair;
use crate::{check_work, check_workspace, checks::ensure_finite_computation};
use finstack_quant_core::{Error, Result, math::summation::neumaier_sum};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Bivariate copula families. Rotation reflects the root at 90 degrees,
/// both margins at 180 and the child at 270. Rotated strengths are positive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VineFamily {
    /// Independent uniforms, no fitted parameter.
    Independence,
    /// Gaussian copula with fitted correlation.
    Gaussian,
    /// Student t copula with fitted correlation and caller-specified degrees of freedom.
    StudentT,
    /// Lower-tail Clayton.
    Clayton,
    /// Clayton with reflected root.
    Clayton90,
    /// Survival Clayton with both margins reflected.
    Clayton180,
    /// Clayton with reflected child.
    Clayton270,
    /// Upper-tail Gumbel.
    Gumbel,
    /// Gumbel with reflected root.
    Gumbel90,
    /// Survival Gumbel with both margins reflected.
    Gumbel180,
    /// Gumbel with reflected child.
    Gumbel270,
    /// Frank with signed dependence parameter.
    Frank,
}

/// Choice of family at each conditional pair.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum VineSelection {
    /// Fit one specified family per edge.
    PerEdge {
        /// Triangular rows of lengths k−1 down to one. Row i links root i
        /// to each subsequent column conditional on all preceding columns.
        families: Vec<Vec<VineFamily>>,
    },
    /// Select the smallest training AIC on each edge independently.
    Automatic {
        /// Nonempty distinct families. Exact AIC ties favor the first listed.
        families: Vec<VineFamily>,
    },
}

/// Simplified C-vine formation and conditional probability settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VineSpec {
    /// Distinct labels in root order, target last.
    pub names: Vec<String>,
    /// Formation prefix length, greater than column count and leaving a holdout.
    pub training: usize,
    /// Edge-specific family assignments or a shared candidate set.
    pub selection: VineSelection,
    /// Common fixed Student t degrees of freedom, greater than two. Required
    /// exactly when Student t is requested. Omit for other families.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub student_df: Option<f64>,
}

/// Winning conditional pair estimated on the formation prefix.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VineEdge {
    /// Selected or caller-specified family.
    pub family: VineFamily,
    /// Fitted correlation or Archimedean strength. Absent for independence.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameter: Option<f64>,
    /// Sum of log copula densities on the training prefix.
    pub log_likelihood: f64,
    /// Edge pseudo-AIC, counting one free parameter except for independence.
    pub aic: f64,
    /// True when an estimated parameter equals a numerical search endpoint.
    pub at_bound: bool,
}

/// Fitted conditional pairs and held-out target percentiles.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MixedVineFit {
    /// Column labels in conditioning order with target last.
    pub names: Vec<String>,
    /// Number of formation rows.
    pub training: usize,
    /// Fixed degrees of freedom if Student t was among the requested families.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub student_df: Option<f64>,
    /// Triangular rows in root order. Each row links that root to later columns.
    pub edges: Vec<Vec<VineEdge>>,
    /// Target conditional CDF for every row after the training cutoff.
    pub probabilities: Vec<f64>,
}

impl VineSpec {
    fn validate(&self, n: usize) -> Result<()> {
        let k = self.names.len();
        if self.training <= k || self.training >= n {
            return Err(Error::Validation(
                "Vine needs more training rows than legs and a holdout".into(),
            ));
        }
        let pairs = k.saturating_mul(k - 1) / 2;
        let (count, student) = match &self.selection {
            VineSelection::PerEdge { families } => {
                if families.len() != k - 1
                    || families
                        .iter()
                        .enumerate()
                        .any(|(i, row)| row.len() != k - i - 1)
                {
                    return Err(Error::Validation(
                        "Vine families need triangular rows of lengths k-1 through 1".into(),
                    ));
                }
                (
                    pairs,
                    families.iter().any(|v| v.contains(&VineFamily::StudentT)),
                )
            }
            VineSelection::Automatic { families } => {
                if families.is_empty()
                    || families
                        .iter()
                        .enumerate()
                        .any(|(i, f)| families[..i].contains(f))
                {
                    return Err(Error::Validation(
                        "Automatic vine requires distinct candidate families".into(),
                    ));
                }
                (
                    pairs.saturating_mul(families.len()),
                    families.contains(&VineFamily::StudentT),
                )
            }
        };
        if student != self.student_df.is_some()
            || self
                .student_df
                .is_some_and(|v| !v.is_finite() || v <= 2. || v + 1. <= v)
        {
            return Err(Error::Validation(
                "Supply finite student_df above two exactly when fitting Student t".into(),
            ));
        }
        check_workspace(
            n.saturating_mul(k)
                .saturating_mul(8)
                .saturating_add(pairs.saturating_mul(12)),
        )?;
        check_work(
            count
                .saturating_mul(self.training)
                .saturating_mul(96)
                .saturating_add(pairs.saturating_mul(n).saturating_mul(4))
                .saturating_add(n.saturating_mul(k).saturating_mul(n.ilog2() as usize + 1)),
            "Mixed vine",
        )
    }
    fn choices(&self, i: usize, j: usize) -> &[VineFamily] {
        match &self.selection {
            VineSelection::PerEdge { families } => std::slice::from_ref(&families[i][j]),
            VineSelection::Automatic { families } => families,
        }
    }
}

// Bounded scalar likelihood. Locate a bracket on a coarse mesh, refine
// with golden-section search and retain the endpoints as actual candidates.
fn maximize(lo: f64, hi: f64, objective: impl Fn(f64) -> Result<f64>) -> Result<(f64, f64)> {
    let step = (hi - lo) / 32.;
    let mut best = (lo, objective(lo)?);
    for i in 1..=32 {
        let x = if i == 32 {
            hi
        } else {
            lo + step * f64::from(i)
        };
        let value = objective(x)?;
        if value > best.1 {
            best = (x, value);
        }
    }
    let (mut a, mut b) = ((best.0 - step).max(lo), (best.0 + step).min(hi));
    let ratio = 0.618_033_988_749_894_9;
    let mut l = b - ratio * (b - a);
    let mut r = a + ratio * (b - a);
    let (mut left, mut right) = (objective(l)?, objective(r)?);
    for _ in 0..52 {
        if left > best.1 {
            best = (l, left);
        }
        if right > best.1 {
            best = (r, right);
        }
        if left > right {
            b = r;
            r = l;
            right = left;
            l = b - ratio * (b - a);
            left = objective(l)?;
        } else {
            a = l;
            l = r;
            left = right;
            r = a + ratio * (b - a);
            right = objective(r)?;
        }
    }
    Ok(best)
}

fn fit(f: VineFamily, root: &[f64], child: &[f64], df: Option<f64>) -> Result<VineEdge> {
    let Some((lo, hi)) = f.bounds() else {
        return Ok(VineEdge {
            family: f,
            parameter: None,
            log_likelihood: 0.,
            aic: 0.,
            at_bound: false,
        });
    };
    let pairs = root
        .iter()
        .zip(child)
        .map(|(&u, &v)| Pair::new(f, u, v, df))
        .collect::<Result<Vec<_>>>()?;
    let (p, ll) = maximize(lo, hi, |p| {
        let sum = neumaier_sum(pairs.iter().map(|row| row.log_density(p)))?;
        ensure_finite_computation(sum, "Unresolved copula likelihood")
    })?;
    Ok(VineEdge {
        family: f,
        parameter: Some(p),
        log_likelihood: ll,
        aic: 2. - 2. * ll,
        at_bound: p <= lo || p >= hi,
    })
}

/// Fit a simplified mixed-family C-vine and score the final column given all peers.
///
/// Formation midranks define frozen margins. At each tree, fit the conditional
/// pairs on training rows only and apply their h-functions before the next tree.
/// Automatic selection minimizes edge pseudo-AIC, with no search over root orders.
/// Parameter bounds are ±0.999 for correlation, 0 to 30 for Clayton, 1 to 30 for
/// Gumbel and ±35 for Frank. Intermediate probabilities are bounded away from
/// zero and one by 1e-12 for subsequent quantiles. Final CDFs are untrimmed.
///
/// # Arguments
///
/// * `x` - Aligned finite chronological observations flattened by row, in
///   consistent units per column. Use stationary measures such as returns.
/// * `spec` - At least two ordered labels, training cutoff, edge assignments
///   or candidate families and fixed degrees of freedom when using Student t.
///
/// # Errors
///
/// Rejects invalid shapes, constant margins, malformed family requests,
/// excessive work and unresolved likelihoods or probabilities.
pub fn mixed_vine(x: &[f64], spec: &VineSpec) -> Result<MixedVineFit> {
    let (n, k) = super::super::dimensions(x, &spec.names)?;
    spec.validate(n)?;
    let t = spec.training;
    let mut columns = super::margins(x, k, t)?;
    let mut edges = Vec::with_capacity(k - 1);
    for i in 0..k - 1 {
        let (roots, children) = columns.split_at_mut(i + 1);
        let root = &roots[i];
        let mut tree = Vec::with_capacity(children.len());
        for (j, child) in children.iter_mut().enumerate() {
            let mut best: Option<VineEdge> = None;
            for &family in spec.choices(i, j) {
                let edge = fit(family, &root[..t], &child[..t], spec.student_df)?;
                if best.as_ref().is_none_or(|b| edge.aic < b.aic) {
                    best = Some(edge);
                }
            }
            let edge = best.ok_or_else(|| Error::Validation("No copula candidates".into()))?;
            if let Some(parameter) = edge.parameter {
                for (&u, v) in root.iter().zip(child) {
                    let cdf =
                        Pair::new(edge.family, u, *v, spec.student_df)?.conditional(parameter)?;
                    if !(0.0..=1.).contains(&cdf) {
                        return Err(Error::Computation(
                            "Unresolved conditional probability".into(),
                        ));
                    }
                    *v = if i + 2 == k {
                        cdf
                    } else {
                        cdf.clamp(1e-12, 1. - 1e-12)
                    };
                }
            }
            tree.push(edge);
        }
        edges.push(tree);
    }
    Ok(MixedVineFit {
        names: spec.names.clone(),
        training: t,
        student_df: spec.student_df,
        edges,
        probabilities: columns[k - 1][t..].to_vec(),
    })
}
