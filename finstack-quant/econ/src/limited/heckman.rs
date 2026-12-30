//! Normal sample selection by generated-regressor correction or full likelihood.
//!
//! Outcome presence defines the observed selection indicator. The probit
//! uses the full sample. The selected sample identifies the outcome equation
//! and, in the two-step estimator, the inverse Mills ratio coefficient.

use super::common::{Design, budget, inverse_information, log_phi, observed};
use crate::regression::require_score_overlap;
use crate::{check_finite, optimize::minimize_checked, scale::Standardized, with_intercept_name};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, tanh},
        special_functions::log_norm_cdf,
        stats::LeastSquares,
        summation::scaled_dot,
    },
};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Estimation rule for the bivariate normal sample-selection model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HeckmanMethod {
    /// Selection probit followed by augmented OLS with corrected covariance.
    TwoStep,
    /// Joint maximum likelihood with a free error correlation.
    Joint,
}

/// Observed sample with selection identified by the presence of an outcome.
///
/// Keep both designs aligned to the complete sample, including rows with
/// `None` outcomes. Require at least one such row, a varying selection
/// predictor and more than `names.len() + 2` selected observations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HeckmanSpec {
    /// Observed outcomes in input units, with None for each unselected row.
    pub y: Vec<Option<f64>>,
    /// Finite outcome design on all rows, excluding the implicit constant.
    pub x: Vec<Vec<f64>>,
    /// Labels indexing the outcome design columns, excluding the implicit intercept.
    pub names: Vec<String>,
    /// Probit design on all rows, excluding the implicit constant.
    pub selection: Vec<Vec<f64>>,
    /// Labels indexing the probit design columns, excluding the implicit intercept.
    pub selection_names: Vec<String>,
    /// Choose two-step covariance correction or joint likelihood estimation.
    pub method: HeckmanMethod,
}

/// Normal sample-selection estimates with covariance blocks in original units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HeckmanFit {
    /// Fitted estimator determining the covariance and likelihood conventions.
    pub method: HeckmanMethod,
    /// Rows with an observed outcome entering the selected regression.
    pub selected: usize,
    /// Outcome coefficient labels indexing both covariance axes, with intercept first.
    pub names: Vec<String>,
    /// Latent outcome regression in original units.
    pub coefficients: Vec<f64>,
    /// Corrected two-step or joint observed-information covariance for outcome coefficients.
    pub covariance: Vec<Vec<f64>>,
    /// Probit coefficient labels indexing both selection covariance axes, with intercept first.
    pub selection_names: Vec<String>,
    /// Probit coefficients in `selection_names` order, on the unit-normal latent scale.
    pub selection_coefficients: Vec<f64>,
    /// Probit or joint covariance of the selection coefficients.
    pub selection_covariance: Vec<Vec<f64>>,
    /// Standard deviation of the latent outcome disturbance.
    pub sigma: f64,
    /// Correlation between latent outcome and selection disturbances.
    pub rho: f64,
    /// Coefficient on the inverse Mills ratio in the selected conditional mean.
    pub mills_coefficient: f64,
    /// Total joint log likelihood for the joint estimator only.
    pub log_likelihood: Option<f64>,
}

struct Sample {
    indices: Vec<usize>,
    x: Design,
    z: Design,
    y: Standardized,
}

impl Sample {
    fn two_step(&self, gamma: &[f64], v: &DMatrix<f64>, out: &mut HeckmanFit) -> Result<()> {
        let n = self.indices.len();
        let k = self.x.transform.nrows();
        let mut augmented = Vec::with_capacity(n * k);
        let mut delta = Vec::with_capacity(n);
        let mut dz = DMatrix::zeros(n, gamma.len());
        for (i, &index) in self.indices.iter().enumerate() {
            let z = &self.z.rows[index];
            let eta = scaled_dot(z, gamma)?;
            let mills = exp(log_phi(eta) - log_norm_cdf(eta)?);
            let d = mills * (mills + eta);
            delta.push(d);
            for j in 0..gamma.len() {
                dz[(i, j)] = d * z[j];
            }
            augmented.extend_from_slice(&self.x.rows[i][1..]);
            augmented.push(mills);
        }
        let ols = LeastSquares::fit(&augmented, k, &self.y.values, true, None)?;
        let lambda = ols.coefficients()[k];
        let variance = (ols.rss()? + lambda * lambda * delta.iter().sum::<f64>()) / n as f64;
        let sigma = variance.sqrt();
        // Heckman (1979), with B the augmented OLS coefficient weights.
        // B diag(sigma² - lambda² delta) B' adds conditional variance;
        // lambda² B diag(delta) Z Vgamma Z' diag(delta) B' propagates probit uncertainty.
        let b = DMatrix::from_row_slice(k + 1, n, &ols.coefficient_weights()?);
        let mut weighted = b.clone();
        for (i, d) in delta.into_iter().enumerate() {
            weighted
                .column_mut(i)
                .scale_mut(variance - lambda * lambda * d);
        }
        let influence = (&b * dz) * lambda;
        let covariance = weighted * b.transpose() + &influence * v * influence.transpose();
        out.sigma = sigma * self.y.scale;
        out.rho = lambda / sigma;
        out.coefficients =
            self.x
                .coefficients(ols.coefficients(), self.y.scale, self.y.location)?;
        out.covariance = self.x.covariance(&covariance, 0, self.y.scale)?;
        out.selection_coefficients = self.z.coefficients(gamma, 1., 0.)?;
        out.selection_covariance = self.z.covariance(v, 0, 1.)?;
        Ok(())
    }

    fn joint(&self, spec: &HeckmanSpec, gamma: &[f64], out: &mut HeckmanFit) -> Result<()> {
        let k = self.x.transform.nrows();
        let s = k + gamma.len();
        let mut start = vec![0.; k];
        start.extend_from_slice(gamma);
        start.extend([0., 0.]);
        let objective = |theta: &[f64]| {
            let sigma = exp(theta[s]);
            let rho = tanh(theta[s + 1]);
            let sd = (1. - rho * rho).sqrt();
            if sd <= 0. || sigma == 0. || !sigma.is_finite() {
                return Ok(f64::INFINITY);
            }
            let mut i = 0;
            let mut ll = 0.;
            for (row, y) in self.z.rows.iter().zip(&spec.y) {
                let eta = scaled_dot(row, &theta[k..s])?;
                ll += if y.is_none() {
                    log_norm_cdf(-eta)?
                } else {
                    let e = (self.y.values[i] - scaled_dot(&self.x.rows[i], &theta[..k])?) / sigma;
                    i += 1;
                    log_phi(e) - theta[s] + log_norm_cdf((eta + rho * e) / sd)?
                };
            }
            Ok(-ll)
        };
        let fit = minimize_checked(&start, objective)?;
        let covariance = observed(&fit.point, objective)?;
        out.sigma = exp(fit.point[s]) * self.y.scale;
        out.rho = tanh(fit.point[s + 1]);
        out.coefficients = self
            .x
            .coefficients(&fit.point, self.y.scale, self.y.location)?;
        out.covariance = self.x.covariance(&covariance, 0, self.y.scale)?;
        out.selection_coefficients = self.z.coefficients(&fit.point[k..s], 1., 0.)?;
        out.selection_covariance = self.z.covariance(&covariance, k, 1.)?;
        out.log_likelihood = Some(-fit.value - self.indices.len() as f64 * self.y.log_scale());
        Ok(())
    }
}

/// Fit correlated normal outcome and selection equations.
///
/// # Arguments
///
/// * `spec` - Give [`crate::HeckmanSpec`] a finite outcome design and a finite
///   selection design in their respective label orders. Keep one row in both designs
///   for every observation and omit both intercepts. Use `None` for each unobserved
///   outcome to identify nonselection. Choose joint estimation or the two-step
///   correction, which needs variation in the inverse Mills ratio beyond the selected
///   outcome regressors.
///
/// # Returns
///
/// Separate outcome and selection coefficient vectors and covariance
/// blocks in original units, plus the latent disturbance scale, correlation
/// and selection adjustment. Only the joint estimator reports log likelihood.
///
/// # Errors
/// Rejects degenerate selection, rank-deficient designs, invalid variance or
/// correlation, and estimation or information matrix failures.
///
/// # References
///
/// Heckman (1979), [Sample Selection Bias as a Specification
/// Error](https://www.jstor.org/stable/1912352) describes the two-step
/// selection correction. The joint alternative estimates the outcome and
/// selection likelihood together.
pub fn heckman(spec: &HeckmanSpec) -> Result<HeckmanFit> {
    let n = spec.y.len();
    let m = spec.selection_names.len() + 1;
    budget(n, m + spec.names.len() + 3)?;
    let indices: Vec<_> = spec
        .y
        .iter()
        .enumerate()
        .filter_map(|(i, v)| v.map(|_| i))
        .collect();
    let selected = indices.len();
    if selected == n
        || selected <= spec.names.len() + 2
        || spec.x.len() != n
        || spec.x.iter().any(|row| row.len() != spec.names.len())
        || m < 2
    {
        return Err(Error::Validation("selection requires a varying predictor, unobserved outcomes, sufficient selected observations and aligned outcome rows".into()));
    }
    check_finite(spec.x.iter().flatten())?;
    let x = Design::new(
        &indices
            .iter()
            .map(|&i| spec.x[i].clone())
            .collect::<Vec<_>>(),
        &spec.names,
        selected,
    )?;
    let y = Standardized::new(&spec.y.iter().flatten().copied().collect::<Vec<_>>())?;
    let z = Design::new(&spec.selection, &spec.selection_names, n)?;
    let probit = |gamma: &[f64]| {
        Ok(-z
            .rows
            .iter()
            .zip(&spec.y)
            .map(|(row, y)| {
                let index = scaled_dot(row, gamma)?;
                log_norm_cdf(if y.is_some() { index } else { -index })
            })
            .sum::<Result<f64>>()?)
    };
    let initial = minimize_checked(&vec![0.; m], probit)?;
    let mut scores = Vec::with_capacity(n * m);
    let mut information = DMatrix::<f64>::zeros(m, m);
    for (row, y) in z.rows.iter().zip(&spec.y) {
        let sign = if y.is_some() { 1. } else { -1. };
        let eta = sign * scaled_dot(row, &initial.point)?;
        let mills = exp(log_phi(eta) - log_norm_cdf(eta)?);
        scores.extend(row.iter().map(|v| sign * mills * v));
        let weight = mills * (mills + eta);
        for i in 0..m {
            for j in 0..m {
                information[(i, j)] += weight * row[i] * row[j];
            }
        }
    }
    require_score_overlap(&scores, m, "separated selection probit")?;
    let v = inverse_information(information)?;
    let sample = Sample { indices, x, z, y };
    let mut fit = HeckmanFit {
        method: spec.method,
        selected,
        names: with_intercept_name(&spec.names, true),
        coefficients: vec![],
        covariance: vec![],
        selection_names: with_intercept_name(&spec.selection_names, true),
        selection_coefficients: vec![],
        selection_covariance: vec![],
        sigma: 0.,
        rho: 0.,
        mills_coefficient: 0.,
        log_likelihood: None,
    };
    match spec.method {
        HeckmanMethod::TwoStep => sample.two_step(&initial.point, &v, &mut fit)?,
        HeckmanMethod::Joint => sample.joint(spec, &initial.point, &mut fit)?,
    }
    fit.mills_coefficient = fit.sigma * fit.rho;
    check_finite(&[
        fit.sigma,
        fit.rho,
        fit.mills_coefficient,
        fit.log_likelihood.unwrap_or_default(),
    ])?;
    if fit.rho.abs() >= 1. || fit.sigma <= 0. {
        return Err(Error::Computation(
            "selection estimate has a degenerate covariance".into(),
        ));
    }
    Ok(fit)
}
