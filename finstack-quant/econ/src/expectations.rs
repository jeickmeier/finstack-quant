//! Product quadrature for nonlinear forecasts in a small number of dimensions.
use crate::{check_finite, check_work, check_workspace};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, powi},
        integration::{GaussHermiteQuadrature, gauss_legendre_grid},
        linalg::validate_covariance_matrix,
        summation::NeumaierAccumulator,
    },
};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, SQRT_2};

/// Conditional distribution of the forecast coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ForecastLaw {
    /// Jointly Gaussian forecasts in caller-defined units.
    Normal {
        /// Conditional mean of each series in input order.
        mean: Vec<f64>,
        /// Symmetric positive definite covariance in products of those units, by row.
        covariance: Vec<Vec<f64>>,
    },
    /// Independent draws on the unit interval.
    UnitUniform {
        /// Number of independent uniform coordinates.
        dimension: usize,
    },
}

/// One raw moment, optionally multiplied by exp(tilt · x).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastMoment {
    /// Nonnegative integer exponent per coordinate, each at most 24.
    pub powers: Vec<u8>,
    /// Optional exponential loadings in inverse coordinate units. Omit for raw moments.
    pub tilt: Option<Vec<f64>>,
}

/// Nonlinear moments of a forecast distribution by tensor quadrature.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExpectationSpec {
    /// Forecast distribution in the coordinate order used by every term.
    pub law: ForecastLaw,
    /// One or more moment requests, evaluated together at each node.
    pub terms: Vec<ForecastMoment>,
    /// Initial nodes per dimension. Gaussian accepts 5, 7, 10, 15 or 20,
    /// uniform accepts 2, 4, 8 or 16.
    pub order: usize,
    /// Positive absolute/relative refinement target. Omit for a fixed rule.
    pub tolerance: Option<f64>,
}

/// Moment estimates and achieved refinement diagnostics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExpectationFit {
    /// Unnormalized moment expectations in term order.
    pub values: Vec<f64>,
    /// Nodes per dimension in the last rule.
    pub order: usize,
    /// Joint evaluations across every order attempted.
    pub nodes: usize,
    /// Absolute change per term from the preceding order, absent for a fixed rule.
    pub changes: Option<Vec<f64>>,
}

pub(crate) fn normal_nodes(order: usize) -> Result<Vec<(f64, f64)>> {
    let rule = GaussHermiteQuadrature::new(order)?;
    Ok(rule
        .get_points()
        .iter()
        .zip(rule.get_weights())
        .map(|(x, w)| (x * SQRT_2, w / PI.sqrt()))
        .collect())
}

fn invalid(message: &str) -> Error {
    Error::Validation(format!("forecast expectation: {message}"))
}

impl ExpectationSpec {
    fn evaluate(
        &self,
        rule: &[(f64, f64)],
        factor: Option<&DMatrix<f64>>,
        count: usize,
    ) -> Result<Vec<f64>> {
        let n = self.terms[0].powers.len();
        let mut z = vec![0.; n];
        let mut x = vec![0.; n];
        let mut sums = vec![NeumaierAccumulator::default(); self.terms.len()];
        for mut index in 0..count {
            let mut weight = 1.;
            for v in &mut z {
                let (point, w) = rule[index % rule.len()];
                index /= rule.len();
                *v = point;
                weight *= w;
            }
            if let (ForecastLaw::Normal { mean, .. }, Some(l)) = (&self.law, factor) {
                for i in 0..n {
                    x[i] = mean[i] + (0..=i).map(|j| l[(i, j)] * z[j]).sum::<f64>();
                }
            } else {
                x.copy_from_slice(&z);
            }
            for (sum, term) in sums.iter_mut().zip(&self.terms) {
                let product = term
                    .powers
                    .iter()
                    .zip(&x)
                    .map(|(&p, &v)| powi(v, i32::from(p)))
                    .product::<f64>();
                let tilt = term
                    .tilt
                    .as_ref()
                    .map_or(1., |a| exp(a.iter().zip(&x).map(|(a, v)| a * v).sum()));
                sum.add(weight * product * tilt)?;
            }
        }
        sums.iter().map(NeumaierAccumulator::get_total).collect()
    }
}

/// Estimate raw and exponentially tilted moments of a conditional forecast.
///
/// The correlated rule uses a lower Cholesky factor in the declared order.
/// For refinement, each successive change must be at most the tolerance
/// times the larger of one and the new absolute estimate. This measures
/// successive-rule agreement, without providing a rigorous error bound.
///
/// # Arguments
///
/// * `spec` - Forecast law, coordinate powers, optional exponential loadings,
///   starting quadrature order and optional tolerance. Each rule is limited
///   to one million joint nodes and the shared work budget.
///
/// # Errors
///
/// Rejects malformed laws or terms, singular covariance, unsupported orders,
/// excessive work, numerical overflow and exhaustion before convergence.
pub fn expectation(spec: &ExpectationSpec) -> Result<ExpectationFit> {
    let (n, orders): (usize, &[usize]) = match &spec.law {
        ForecastLaw::Normal { mean, .. } => (mean.len(), &[5, 7, 10, 15, 20]),
        ForecastLaw::UnitUniform { dimension } => (*dimension, &[2, 4, 8, 16]),
    };
    let start = orders
        .iter()
        .position(|v| *v == spec.order)
        .ok_or_else(|| invalid("unsupported order"))?;
    if n == 0
        || n > 19
        || spec.terms.is_empty()
        || spec.tolerance.is_some_and(|v| !v.is_finite() || v <= 0.)
    {
        return Err(invalid("invalid dimension, terms or tolerance"));
    }
    // Two accumulator words plus previous, current and change vectors.
    check_workspace(spec.terms.len().saturating_mul(5))?;
    for term in &spec.terms {
        if term.powers.len() != n
            || term.powers.iter().any(|&p| p > 24)
            || term
                .tilt
                .as_ref()
                .is_some_and(|a| a.len() != n || a.iter().any(|v| !v.is_finite()))
        {
            return Err(invalid("expected aligned powers in 0..=24 and finite tilt"));
        }
    }
    let factor = match &spec.law {
        ForecastLaw::Normal { mean, covariance } => {
            check_finite(mean)?;
            if covariance.len() != n || covariance.iter().any(|row| row.len() != n) {
                return Err(invalid("covariance must be square and match the mean"));
            }
            let cov = DMatrix::from_fn(n, n, |i, j| covariance[i][j]);
            validate_covariance_matrix(cov.as_slice(), n)?;
            Some(
                cov.cholesky()
                    .ok_or_else(|| invalid("covariance must be positive definite"))?
                    .l(),
            )
        }
        ForecastLaw::UnitUniform { .. } => None,
    };
    let mut previous: Option<Vec<f64>> = None;
    let mut nodes = 0usize;
    for &order in &orders[start..] {
        let count = order.saturating_pow(n as u32);
        if count > 1_000_000 {
            return Err(invalid("joint quadrature exceeds one million nodes"));
        }
        nodes += count;
        check_work(
            nodes
                .saturating_mul(n)
                .saturating_mul(n.saturating_add(spec.terms.len())),
            "forecast moments",
        )?;
        let rule = if factor.is_some() {
            normal_nodes(order)?
        } else {
            gauss_legendre_grid(0., 1., order, 1)?
        };
        let values = spec.evaluate(&rule, factor.as_ref(), count)?;
        let changes = previous.map(|prev| {
            values
                .iter()
                .zip(prev)
                .map(|(a, b)| (a - b).abs())
                .collect::<Vec<_>>()
        });
        if let Some(delta) = &changes {
            check_finite(delta)?;
        }
        if spec.tolerance.is_none_or(|tol| {
            changes.as_ref().is_some_and(|delta| {
                delta
                    .iter()
                    .zip(&values)
                    .all(|(&d, &v)| d <= tol * v.abs().max(1.))
            })
        }) {
            return Ok(ExpectationFit {
                values,
                order,
                nodes,
                changes,
            });
        }
        previous = Some(values);
    }
    Err(Error::Computation(
        "forecast expectation did not converge at the highest order".into(),
    ))
}
