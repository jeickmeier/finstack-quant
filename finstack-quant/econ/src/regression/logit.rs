//! Binary logit by damped Fisher scoring on the original predictor scale.
//!
//! The optimization uses signed margins for stable likelihoods in both tails. Without a
//! slope penalty, convergence also requires an overlap check before returning
//! information-based standard errors.

use crate::{
    check_names, check_workspace,
    regression::{design, fitted, predict},
    with_intercept_name,
};
use finstack_quant_core::math::elementary;
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::{BoundedSvd, SvdOptions},
        special_functions::{logistic, logistic_tails, softplus},
        stats::LeastSquares,
        summation::{neumaier_sum, scaled_dot},
    },
};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const MAX_ITERATIONS: usize = 100;
const MIN_STEP_SCALE: f64 = 1.0 / (1_u64 << 40) as f64;

/// Design and penalty for pooled binary logistic regression.
///
/// Ridge depends on predictor scale and sample size because the objective sums
/// observation losses. Choose scaling on training rows and reuse it for prediction.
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

/// Binary logit coefficients and training diagnostics, reusable with [`crate::predict_logit()`].
///
/// Slope estimates describe log odds per predictor unit. Use [`crate::predict_logit()`]
/// to express a new row on the probability scale.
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

fn probability(eta: f64) -> Result<f64> {
    logistic(eta).map_err(|err| Error::Computation(format!("logit probability failed: {err}")))
}

pub(crate) fn loss(eta: &[f64], y: &[f64]) -> Result<f64> {
    let mut sum = Vec::with_capacity(eta.len());
    for (&z, &outcome) in eta.iter().zip(y) {
        let margin = (2.0 * outcome - 1.0) * z;
        sum.push(softplus(-margin)?);
    }
    neumaier_sum(sum)
}

impl LogitSpec {
    fn penalty(&self, beta: &[f64]) -> Result<f64> {
        let scale = self.ridge.sqrt();
        neumaier_sum(
            beta[usize::from(self.intercept)..]
                .iter()
                .map(|b| 0.5 * elementary::powi(scale * b, 2)),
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
        let whitened_safe = eta
            .iter()
            .zip(y)
            .all(|(&z, &outcome)| -0.5 * (2.0 * outcome - 1.0) * z <= 300.0);
        if whitened_safe {
            self.whitened_step(rows, y, eta, beta)
        } else {
            self.extreme_margin_step(rows, y, eta, beta)
        }
    }

    fn whitened_step(
        &self,
        rows: &[f64],
        y: &[f64],
        eta: &[f64],
        beta: &[f64],
    ) -> Result<Vec<f64>> {
        let k = beta.len();
        let mut target = Vec::with_capacity(y.len() + self.names.len());
        let mut weighted = Vec::with_capacity(rows.len());
        for ((row, &z), &outcome) in rows.chunks_exact(k).zip(eta).zip(y) {
            let tail = elementary::exp(-0.5 * z.abs());
            let root = tail / (1.0 + tail * tail);
            weighted.extend(row.iter().map(|x| root * x));
            // (y - p) / sqrt(p (1 - p)), retaining precision even when p rounds to one.
            let sign = 2.0 * outcome - 1.0;
            target.push(sign * elementary::exp(-0.5 * sign * z));
        }
        if self.ridge > 0.0 {
            let scale = self.ridge.sqrt();
            weighted.resize(rows.len() + k * self.names.len(), 0.0);
            for (j, b) in beta.iter().enumerate().skip(usize::from(self.intercept)) {
                weighted[target.len() * k + j] = scale;
                target.push(-scale * b);
            }
        }
        Ok(LeastSquares::fit(&weighted, k, &target, false, None)?
            .coefficients()
            .to_vec())
    }

    fn normal_equations(
        &self,
        rows: &[f64],
        y: &[f64],
        eta: &[f64],
        beta: &[f64],
    ) -> Result<(DMatrix<f64>, DVector<f64>)> {
        let k = beta.len();
        let mut hessian = DMatrix::<f64>::zeros(k, k);
        let mut grad = DVector::<f64>::zeros(k);
        for ((row, &z), &outcome) in rows.chunks_exact(k).zip(eta).zip(y) {
            let (p_pos, p_neg) = logistic_tails(z)?;
            let w = p_pos * p_neg;
            let sign = 2.0 * outcome - 1.0;
            let residual = sign * if outcome > 0.5 { p_neg } else { p_pos };
            accumulate_observation(&mut hessian, &mut grad, row, residual, w);
        }
        if self.ridge > 0.0 {
            for (j, &b) in beta.iter().enumerate().skip(usize::from(self.intercept)) {
                hessian[(j, j)] += self.ridge;
                grad[j] -= self.ridge * b;
            }
        }
        if !hessian.iter().chain(grad.iter()).all(|v| v.is_finite()) {
            return Err(Error::Computation(
                "logit Hessian or score exceeded finite range".into(),
            ));
        }
        Ok((hessian, grad))
    }

    fn solve_scaled_newton(
        &self,
        hessian: &DMatrix<f64>,
        grad: &DVector<f64>,
        n_obs: usize,
    ) -> Result<Option<DVector<f64>>> {
        let k = grad.len();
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
            let svd = BoundedSvd::compute(h_scaled, SvdOptions::thin())?;
            let max_sv = svd.singular_values()[0];
            let cutoff = 8.0 * f64::EPSILON * n_obs as f64 * max_sv.max(1.0);
            if svd.singular_values().iter().any(|&s| s <= cutoff) {
                if self.ridge == 0.0 {
                    return Err(Error::Validation(
                        "logit Fisher information is rank deficient under large margins".into(),
                    ));
                }
                None
            } else {
                let rhs = DMatrix::from_column_slice(k, 1, g_scaled.as_slice());
                Some(svd.solve(&rhs, cutoff)?.column(0).into_owned())
            }
        };
        if let Some(mut delta) = solved {
            for j in 0..k {
                delta[j] /= scales[j];
            }
            if delta.iter().all(|v| v.is_finite())
                && scaled_dot(grad.as_slice(), delta.as_slice())? >= 0.0
            {
                return Ok(Some(delta));
            }
        }
        Ok(None)
    }

    fn extreme_margin_step(
        &self,
        rows: &[f64],
        y: &[f64],
        eta: &[f64],
        beta: &[f64],
    ) -> Result<Vec<f64>> {
        let (hessian, grad) = self.normal_equations(rows, y, eta, beta)?;
        if let Some(delta) = self.solve_scaled_newton(&hessian, &grad, y.len())? {
            return Ok(delta.as_slice().to_vec());
        }
        Ok(grad.as_slice().to_vec())
    }
}

fn accumulate_observation(
    hessian: &mut DMatrix<f64>,
    grad: &mut DVector<f64>,
    row: &[f64],
    residual: f64,
    weight: f64,
) {
    let k = row.len();
    for a in 0..k {
        grad[a] += residual * row[a];
        for b in 0..=a {
            let add = weight * row[a] * row[b];
            hessian[(a, b)] += add;
            if a != b {
                hessian[(b, a)] += add;
            }
        }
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
        let residual = sign * probability(-sign * z)?;
        scores.extend(row.iter().map(|x| x * residual));
    }
    crate::regression::require_score_overlap(
        &scores,
        k,
        "logit could not establish outcome overlap, check for separation",
    )
}

// For the unpenalized whitened design A, the row norms of its pseudoinverse
// are the square roots of the diagonal entries of (A' A)^-1.
fn standard_errors(rows: &[f64], eta: &[f64], k: usize) -> Result<Vec<f64>> {
    let n = eta.len();
    let mut weighted = Vec::with_capacity(rows.len());
    for (row, &z) in rows.chunks_exact(k).zip(eta) {
        let tail = elementary::exp(-0.5 * z.abs());
        let root = tail / (1.0 + tail * tail);
        weighted.extend(row.iter().map(|x| root * x));
    }
    let dummy = vec![0.0; n];
    let info = LeastSquares::fit(&weighted, k, &dummy, false, None)?;
    info.coefficient_weights()?
        .chunks_exact(n)
        .map(|column| {
            let se = column
                .iter()
                .fold(0.0_f64, |norm, &v| elementary::hypot(norm, v));
            if !se.is_finite() || se == 0.0 {
                return Err(Error::Computation(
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
///
/// * `x` - Finite predictors flattened by observation, one row per outcome and one column
///   per slope in `spec.names` order. Supply raw predictor units without a constant. An
///   intercept-only fit takes an empty slice.
/// * `y` - One numeric class indicator per row, coded exactly 0 or 1. Include both classes.
///   The fitted probabilities refer to the class coded 1.
/// * `spec` - Use [`crate::LogitSpec`] to name the slopes and request an unpenalized
///   intercept. The nonnegative ridge strength applies to the raw slopes under summed loss.
///   A zero penalty requires full rank, more observations than coefficients and overlap
///   between the classes.
///
/// # Returns
///
/// A [`crate::LogitFit`] with the intercept first when requested, probabilities in
/// observation order and the unpenalized log likelihood. A positive ridge penalty with
/// slopes suppresses the usual standard errors.
///
/// # Errors
///
/// Returns a validation error for invalid data, an unidentified ordinary fit or detected
/// separation. Reports numerical failures if a finite solution cannot be resolved.
///
/// # References
///
/// * Friedman, Hastie and Tibshirani (2010), [Regularization Paths for Generalized Linear
///   Models via Coordinate Descent](https://doi.org/10.18637/jss.v033.i01). For the penalized
///   logistic objective. This implementation uses a summed loss, unscaled slopes and joint
///   Fisher scoring.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{LogitSpec, logit, predict_logit};
///
/// let spec = LogitSpec { names: vec![], intercept: true, ridge: 0. };
/// let fit = logit(&[], &[0., 1., 0., 1.], &spec)?;
/// let probability = predict_logit(&fit, &[], &[])?;
/// assert_eq!(probability, [0.5]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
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
    if !y.contains(&0.0)
        || !y.contains(&1.0)
        || y.iter().any(|&v| v != 0.0 && v.total_cmp(&1.0).is_ne())
    {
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
    for iterations in 1..=MAX_ITERATIONS {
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
            if scale < MIN_STEP_SCALE {
                return Err(Error::Computation("logit line search failed".into()));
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
                probabilities: eta
                    .into_iter()
                    .map(probability)
                    .collect::<Result<Vec<_>>>()?,
                iterations,
            });
        }
    }
    if spec.ridge == 0.0 || width == 0 {
        Err(Error::Validation(
            "logit failed to converge, check for separation".into(),
        ))
    } else {
        Err(Error::Computation("ridge logit failed to converge".into()))
    }
}

/// Predict the probability of outcome one for new rows from a stored logit fit.
///
/// # Arguments
///
/// * `fit` - A [`crate::LogitFit`] from [`crate::logit()`] retaining its coefficient labels
///   and intercept choice. The fitted log odds determine the class-1 probabilities for the
///   new rows.
/// * `x` - One or more finite rows flattened by observation, with one value per slope on the
///   original training scale. Omit the constant. For an intercept-only model an empty slice
///   requests one probability.
/// * `names` - Predictor labels for `x` in exactly the fitted slope order. Exclude the
///   intercept and supply an empty list when the model has no slopes.
///
/// # Returns
///
/// One probability in the closed unit interval for each new observation, in input order.
/// At extreme linear predictors a probability can round to zero or one.
///
/// # Errors
///
/// Rejects inconsistent fits, missing or reordered labels, partial rows, nonfinite
/// predictors and unrepresentable linear predictors.
pub fn predict_logit(fit: &LogitFit, x: &[f64], names: &[String]) -> Result<Vec<f64>> {
    validate_fit(fit)?;
    predict(x, names, &fit.names, fit.intercept, &fit.coefficients)?
        .into_iter()
        .map(probability)
        .collect()
}

/// Check the stored training diagnostics and the availability of Fisher errors.
pub(crate) fn validate_fit(fit: &LogitFit) -> Result<()> {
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
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probability_propagates_nan_error_and_handles_extreme_finite_eta() {
        let error = probability(f64::NAN).unwrap_err();
        assert!(matches!(error, Error::Computation(_)), "{error}");
        assert_eq!(probability(0.0).unwrap(), 0.5);
        assert_eq!(probability(1000.0).unwrap(), 1.0);
        assert_eq!(probability(-1000.0).unwrap(), 0.0);
    }
}
