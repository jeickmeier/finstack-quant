//! Binary logit by damped Fisher scoring on the original predictor scale.

use crate::{
    check_names, check_workspace,
    regression::{design, fitted, predict},
    with_intercept_name,
};
use finstack_quant_core::{
    Error, Result,
    math::{stats::LeastSquares, summation::neumaier_sum},
};
use nalgebra::{DMatrix, DVector, linalg::SVD};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Design and penalty for pooled binary logistic regression.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LogitSpec {
    /// Unique nonblank predictor labels in column order, excluding any implicit intercept.
    pub names: Vec<String>,
    /// Estimate an unpenalized constant before the slopes.
    pub intercept: bool,
    /// Nonnegative multiplier of half the squared slope norm added to summed negative
    /// log likelihood. Defaults to zero. Predictors are not standardized.
    #[serde(default)]
    pub ridge: f64,
}

/// Binary logit coefficients and training diagnostics, reusable with [`predict_logit`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LogitFit {
    /// Coefficient order, with "intercept" first when estimated.
    pub names: Vec<String>,
    /// Whether the first coefficient is the constant.
    pub intercept: bool,
    /// Applied ridge multiplier on the summed likelihood scale.
    pub ridge: f64,
    /// Changes in log odds per unit of the original predictors.
    pub coefficients: Vec<f64>,
    /// Model-based standard errors from inverse Fisher information, absent for positive ridge with slopes.
    pub std_errors: Option<Vec<f64>>,
    /// Number of binary outcomes used in estimation.
    pub n_obs: usize,
    /// Fitted probabilities of outcome one in training row order.
    pub probabilities: Vec<f64>,
    /// Summed Bernoulli log likelihood at the reported coefficients, excluding any penalty.
    pub log_likelihood: f64,
    /// Number of damped Fisher scoring updates.
    pub iterations: usize,
}

fn probability(eta: f64) -> f64 {
    let tail = (-eta.abs()).exp();
    if eta >= 0.0 {
        1.0 / (1.0 + tail)
    } else {
        tail / (1.0 + tail)
    }
}

fn loss(eta: &[f64], y: &[f64]) -> Result<f64> {
    neumaier_sum(eta.iter().zip(y).map(|(&z, &outcome)| {
        let margin = (2.0 * outcome - 1.0) * z;
        (-margin).max(0.0) + (-margin.abs()).exp().ln_1p()
    }))
}

impl LogitSpec {
    fn penalty(&self, beta: &[f64]) -> Result<f64> {
        let scale = self.ridge.sqrt();
        neumaier_sum(
            beta[usize::from(self.intercept)..]
                .iter()
                .map(|b| 0.5 * (scale * b).powi(2)),
        )
    }

    // Fit a Newton increment using the whitened score and design when all margins fit in IEEE range,
    // falling back to finite normal equations H Δβ = g on extreme margins where 1/sqrt(p(1-p)) overflows.
    fn step_direction(
        &self,
        rows: &[f64],
        y: &[f64],
        eta: &[f64],
        beta: &[f64],
    ) -> Result<Vec<f64>> {
        let k = beta.len();
        let whitened_safe = eta
            .iter()
            .zip(y)
            .all(|(&z, &outcome)| -0.5 * (2.0 * outcome - 1.0) * z <= 300.0);
        if whitened_safe {
            let mut target = Vec::with_capacity(y.len() + self.names.len());
            let mut weighted = Vec::with_capacity(rows.len());
            for ((row, &z), &outcome) in rows.chunks_exact(k).zip(eta).zip(y) {
                let tail = (-0.5 * z.abs()).exp();
                let root = tail / (1.0 + tail * tail);
                weighted.extend(row.iter().map(|x| root * x));
                // (y - p) / sqrt(p (1 - p)), retaining precision even when p rounds to one.
                let sign = 2.0 * outcome - 1.0;
                target.push(sign * (-0.5 * sign * z).exp());
            }
            if self.ridge > 0.0 {
                let scale = self.ridge.sqrt();
                weighted.resize(rows.len() + k * self.names.len(), 0.0);
                for (j, b) in beta.iter().enumerate().skip(usize::from(self.intercept)) {
                    weighted[target.len() * k + j] = scale;
                    target.push(-scale * b);
                }
            }
            return Ok(LeastSquares::fit(&weighted, k, &target, false, None)?
                .coefficients()
                .to_vec());
        }

        let mut hessian = DMatrix::<f64>::zeros(k, k);
        let mut grad = DVector::<f64>::zeros(k);
        for ((row, &z), &outcome) in rows.chunks_exact(k).zip(eta).zip(y) {
            let tail = (-0.5 * z.abs()).exp();
            let root = tail / (1.0 + tail * tail);
            let w = root * root;
            let sign = 2.0 * outcome - 1.0;
            let residual = sign * probability(-sign * z);
            for a in 0..k {
                grad[a] += residual * row[a];
                for b in 0..=a {
                    let add = w * row[a] * row[b];
                    hessian[(a, b)] += add;
                    if a != b {
                        hessian[(b, a)] += add;
                    }
                }
            }
        }
        if self.ridge > 0.0 {
            for (j, &b) in beta.iter().enumerate().skip(usize::from(self.intercept)) {
                hessian[(j, j)] += self.ridge;
                grad[j] -= self.ridge * b;
            }
        }
        if !hessian.iter().chain(grad.iter()).all(|v| v.is_finite()) {
            return Err(Error::Internal(
                "logit Hessian or score exceeded finite range".into(),
            ));
        }
        let scales: Vec<f64> = (0..k)
            .map(|j| {
                let d = hessian[(j, j)].sqrt();
                if d > 0.0 && d.is_finite() { d } else { 1.0 }
            })
            .collect();
        let mut h_scaled = hessian.clone();
        let mut g_scaled = grad.clone();
        for i in 0..k {
            g_scaled[i] /= scales[i];
            for j in 0..k {
                h_scaled[(i, j)] /= scales[i] * scales[j];
            }
        }
        let solved = if let Some(chol) = h_scaled.clone().cholesky() {
            Some(chol.solve(&g_scaled))
        } else {
            let svd = SVD::try_new(h_scaled, true, true, f64::EPSILON, 1000).ok_or_else(|| {
                Error::Internal("logit normal system SVD did not converge".into())
            })?;
            let max_sv = svd.singular_values.amax();
            let cutoff = 8.0 * f64::EPSILON * y.len() as f64 * max_sv.max(1.0);
            if svd.singular_values.iter().any(|&s| s <= cutoff) {
                if self.ridge == 0.0 {
                    return Err(Error::Validation(
                        "logit Fisher information is rank deficient under large margins".into(),
                    ));
                }
                None
            } else {
                Some(svd.solve(&g_scaled, cutoff).map_err(|e| {
                    Error::Internal(format!("logit normal system solve failed: {e}"))
                })?)
            }
        };
        if let Some(mut delta) = solved {
            for j in 0..k {
                delta[j] /= scales[j];
            }
            if delta.iter().all(|v| v.is_finite()) && grad.dot(&delta) >= 0.0 {
                return Ok(delta.as_slice().to_vec());
            }
        }
        Ok(grad.as_slice().to_vec())
    }
}

// Each row of S is the score (y - p) x. At a finite MLE S'1 = 0. Project
// ones onto the orthogonal complement of S to check for a strictly positive
// vector r with S'r = 0. Such a vector rules out a separating direction d:
// if Sd were nonnegative with any positive entry, r'Sd would be positive.
// Scaling by the full score here also exposes directions that the square-root
// Fisher weights can conceal when a subset of fitted probabilities saturates.
fn check_overlap(rows: &[f64], k: usize, y: &[f64], eta: &[f64]) -> Result<()> {
    let mut scores = Vec::with_capacity(rows.len());
    for ((row, &outcome), &z) in rows.chunks_exact(k).zip(y).zip(eta) {
        let sign = 2.0 * outcome - 1.0;
        let residual = sign * probability(-sign * z);
        scores.extend(row.iter().map(|x| x * residual));
    }
    let projection = LeastSquares::fit(&scores, k, &vec![1.0; y.len()], false, None);
    match projection {
        // Exact score balance gives all ones. Require a margin from zero.
        Ok(fit) if fit.residuals().iter().all(|&r| r > 0.5) => Ok(()),
        Err(error) if !matches!(error, Error::Validation(_)) => Err(error),
        _ => Err(Error::Validation(
            "logit could not establish outcome overlap, check for separation".into(),
        )),
    }
}

// For the unpenalized whitened design A, the row norms of its pseudoinverse
// are the square roots of the diagonal entries of (A' A)^-1.
fn standard_errors(rows: &[f64], eta: &[f64], k: usize) -> Result<Vec<f64>> {
    let n = eta.len();
    let mut weighted = Vec::with_capacity(rows.len());
    for (row, &z) in rows.chunks_exact(k).zip(eta) {
        let tail = (-0.5 * z.abs()).exp();
        let root = tail / (1.0 + tail * tail);
        weighted.extend(row.iter().map(|x| root * x));
    }
    let dummy = vec![0.0; n];
    let info = LeastSquares::fit(&weighted, k, &dummy, false, None)?;
    info.coefficient_weights()?
        .chunks_exact(n)
        .map(|column| {
            let se = column.iter().fold(0.0_f64, |norm, &v| norm.hypot(v));
            if !se.is_finite() || se == 0.0 {
                return Err(Error::Internal(
                    "logit information is numerically singular".into(),
                ));
            }
            Ok(se)
        })
        .collect()
}

/// Fit pooled binary logit by maximum likelihood or explicit ridge regularization.
///
/// Ordinary inference assumes independent observations and a correctly specified logit.
/// Select training rows and apply any time or availability cutoff before fitting.
///
/// # Arguments
/// * `x` - Finite row-major predictors, one row per outcome and one column per label.
///   Supply an empty slice for a constant-only model.
/// * `y` - Numeric outcomes coded exactly zero or one. Both classes must be present.
/// * `spec` - Ordered labels, intercept choice and nonnegative penalty on raw slopes.
///   Zero requires a full rank design and more observations than coefficients.
///
/// # Errors
/// Returns a validation error for invalid data, an unidentified ordinary fit or detected
/// separation. Reports numerical failures if a finite solution cannot be resolved.
pub fn logit(x: &[f64], y: &[f64], spec: &LogitSpec) -> Result<LogitFit> {
    check_names(&spec.names, spec.intercept)?;
    let n = y.len();
    let width = spec.names.len();
    let k = width + usize::from(spec.intercept);
    if !spec.ridge.is_finite() || spec.ridge < 0.0 {
        return Err(Error::Validation(
            "logit ridge must be finite and nonnegative".into(),
        ));
    }
    if k == 0 || ((spec.ridge == 0.0 || width == 0) && n <= k) {
        return Err(Error::Validation(
            "logit needs at least one coefficient and more observations than coefficients without ridge".into(),
        ));
    }
    if !y.contains(&0.0) || !y.contains(&1.0) || y.iter().any(|&v| v != 0.0 && v != 1.0) {
        return Err(Error::Validation(
            "logit requires binary outcomes with both zero and one".into(),
        ));
    }
    let extra = if spec.ridge > 0.0 { width } else { 0 };
    check_workspace(
        n.saturating_add(extra)
            .saturating_mul(k.saturating_mul(12).saturating_add(24)),
    )?;
    let rows = design(x, n, width, spec.intercept)?;
    let mut beta = vec![0.0; k];
    let mut eta = vec![0.0; n];
    let mut objective = loss(&eta, y)?;
    for iterations in 1..=100 {
        let delta = spec.step_direction(&rows, y, &eta, &beta)?;
        let change = fitted(&rows, &delta)?;
        // A saturated row can have a very large logit even at a finite optimum.
        let small = change
            .iter()
            .zip(&eta)
            .all(|(d, z)| d.abs() <= 1e-10 * (1.0 + z.abs()));
        // A direction that improves at least one margin and worsens none
        // rules out a finite MLE, including under quasi-complete separation.
        if (spec.ridge == 0.0 || width == 0)
            && !small
            && change
                .iter()
                .zip(y)
                .all(|(d, v)| d * (2.0 * v - 1.0) >= 0.0)
        {
            return Err(Error::Validation(
                "logit separation prevents a finite maximum likelihood estimate".into(),
            ));
        }
        let mut scale = 1.0;
        loop {
            let trial: Vec<_> = beta
                .iter()
                .zip(&delta)
                .map(|(b, d)| b + scale * d)
                .collect();
            let values = fitted(&rows, &trial)?;
            let next = loss(&values, y)? + spec.penalty(&trial)?;
            if next <= objective + 16.0 * f64::EPSILON * objective {
                beta = trial;
                eta = values;
                objective = next;
                break;
            }
            scale *= 0.5;
            if scale < 2.0_f64.powi(-40) {
                return Err(Error::Internal("logit line search failed".into()));
            }
        }
        let penalty_small = spec.penalty(&delta)? <= 1e-20 * (1.0 + spec.penalty(&beta)?);
        if small && penalty_small {
            if spec.ridge == 0.0 || width == 0 {
                check_overlap(&rows, k, y, &eta)?;
            }
            let unpenalized = spec.ridge == 0.0 || width == 0;
            return Ok(LogitFit {
                names: with_intercept_name(&spec.names, spec.intercept),
                intercept: spec.intercept,
                ridge: spec.ridge,
                std_errors: unpenalized
                    .then(|| standard_errors(&rows, &eta, k))
                    .transpose()?,
                coefficients: beta,
                n_obs: n,
                log_likelihood: -loss(&eta, y)?,
                probabilities: eta.into_iter().map(probability).collect(),
                iterations,
            });
        }
    }
    if spec.ridge == 0.0 || width == 0 {
        Err(Error::Validation(
            "logit failed to converge, check for separation".into(),
        ))
    } else {
        Err(Error::Internal("ridge logit failed to converge".into()))
    }
}

/// Predict the probability of outcome one for new rows from a stored logit fit.
///
/// # Arguments
/// * `fit` - A complete [`logit`] result, including its original coefficient labels.
/// * `x` - Finite row-major predictors on the training scale. For a constant-only
///   model, an empty slice requests one probability.
/// * `names` - Predictor labels matching the training order exactly, omitting the constant.
///
/// # Errors
/// Rejects inconsistent fits, missing or reordered labels, partial rows, nonfinite
/// predictors and unrepresentable linear predictors.
pub fn predict_logit(fit: &LogitFit, x: &[f64], names: &[String]) -> Result<Vec<f64>> {
    let k = fit.coefficients.len();
    let unpenalized = fit.ridge == 0.0 || (fit.intercept && k == 1);
    if !fit.ridge.is_finite()
        || fit.ridge < 0.0
        || fit.n_obs < 2
        || (unpenalized && fit.n_obs <= k)
        || fit.n_obs != fit.probabilities.len()
        || fit.probabilities.iter().any(|v| !(0.0..=1.0).contains(v))
        || !fit.log_likelihood.is_finite()
        || fit.log_likelihood > 0.0
        || fit.iterations == 0
        || fit.std_errors.is_some() != unpenalized
        || fit
            .std_errors
            .as_ref()
            .is_some_and(|s| s.len() != k || s.iter().any(|v| !v.is_finite() || *v <= 0.0))
    {
        return Err(Error::Validation(
            "inconsistent logit fit or coefficient dimensions".into(),
        ));
    }
    Ok(
        predict(x, names, &fit.names, fit.intercept, &fit.coefficients)?
            .into_iter()
            .map(probability)
            .collect(),
    )
}
