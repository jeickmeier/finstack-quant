//! Huber regression with a residual-based scale and optional pairs bootstrap.

use crate::regression::bootstrap::bootstrap;
use crate::{
    BootstrapFit, BootstrapSpec, check_names, check_workspace, regression, with_intercept_name,
};
use finstack_quant_core::{Error, Result, math::stats::LeastSquares};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

// Median absolute deviation about zero for a standard normal error.
const NORMAL_MAD: f64 = 0.674_489_750_196_081_7;

fn default_tuning() -> f64 {
    1.345
}

fn default_tolerance() -> f64 {
    1e-8
}

fn default_iterations() -> usize {
    100
}

/// Huber regression design, cutoff and iteration controls.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RobustSpec {
    /// Unique nonblank predictor labels in column order, excluding any implicit intercept.
    pub names: Vec<String>,
    /// Estimate a constant before the slopes.
    pub intercept: bool,
    /// Positive clipping threshold in residual scale units. Defaults to 1.345.
    #[serde(default = "default_tuning")]
    pub tuning: f64,
    /// Tolerance in (0, 1) for fitted values and scale relative to the previous scale. Defaults to 1e-8.
    #[serde(default = "default_tolerance")]
    pub tolerance: f64,
    /// Positive limit on reweighted solves after initialization. Defaults to 100.
    #[serde(default = "default_iterations")]
    pub max_iterations: usize,
    /// Resample rows or whole clusters for coefficient uncertainty. Omit for estimates alone.
    pub bootstrap: Option<BootstrapSpec>,
}

/// Fitted Huber regression and final observation weights.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RobustFit {
    /// Coefficient labels, with "intercept" first when a constant was estimated.
    pub names: Vec<String>,
    /// Whether the first coefficient represents a constant.
    pub intercept: bool,
    /// Coefficients in the original predictor and response units.
    pub coefficients: Vec<f64>,
    /// Median absolute residual about zero divided by the standard normal 75th percentile.
    pub scale: f64,
    /// Estimated responses in training row order and original response units.
    pub fitted: Vec<f64>,
    /// Observed minus fitted responses in training row order.
    pub residuals: Vec<f64>,
    /// Huber weights in (0, 1] evaluated at the reported residuals and scale.
    pub weights: Vec<f64>,
    /// Number of observations used in the fit.
    pub n_obs: usize,
    /// Number of weighted least-squares updates after the initial ordinary fit.
    pub iterations: usize,
    /// Optional bootstrap standard errors and pointwise intervals in coefficient order.
    pub uncertainty: Option<BootstrapFit>,
}

fn checked_median(values: &[f64]) -> Result<f64> {
    finstack_quant_core::math::stats::median(values)?
        .ok_or_else(|| Error::Validation("robust needs observations".into()))
}

fn response_mad(y: &[f64], intercept: bool, scratch: &mut Vec<f64>) -> Result<f64> {
    let center = if intercept { checked_median(y)? } else { 0.0 };
    scratch.clear();
    scratch.extend(y.iter().map(|&v| (v - center).abs()));
    checked_median(scratch)
}

// The median is taken around the model's target, zero. Reweight from the final
// residuals too, so the reported weights correspond to the reported scale.
fn reweight_into(
    residuals: &[f64],
    ref_scale: f64,
    spec: &RobustSpec,
    weights: &mut Vec<f64>,
) -> Result<f64> {
    weights.clear();
    weights.extend(residuals.iter().map(|v| v.abs()));
    let mad = checked_median(weights)?;
    if mad <= 8.0 * f64::EPSILON * residuals.len() as f64 * ref_scale {
        return Err(Error::Validation(
            "robust residual scale is zero or numerically unresolved".into(),
        ));
    }
    let scale = mad / NORMAL_MAD;
    if !scale.is_finite() {
        return Err(Error::Internal("robust residual scale overflowed".into()));
    }
    for w in weights.iter_mut() {
        *w = if *w == 0.0 {
            1.0
        } else {
            (spec.tuning * (scale / *w)).min(1.0)
        };
        if *w == 0.0 {
            return Err(Error::Internal("robust weight underflowed".into()));
        }
    }
    Ok(scale)
}

fn workspace_per_row(terms: usize) -> usize {
    terms.saturating_mul(12).saturating_add(24)
}

struct IrlsOutcome {
    coefficients: Vec<f64>,
    scale: f64,
    fitted: Vec<f64>,
    residuals: Vec<f64>,
    weights: Vec<f64>,
    iterations: usize,
}

fn solve_irls_inner(
    x: &[f64],
    y: &[f64],
    spec: &RobustSpec,
    build_outputs: bool,
) -> Result<IrlsOutcome> {
    let n = y.len();
    let width = spec.names.len();
    let terms = width + usize::from(spec.intercept);
    check_workspace(n.saturating_mul(workspace_per_row(terms)))?;
    let rows = regression::design(x, n, width, spec.intercept)?;
    let mut mad_scratch = Vec::with_capacity(n);
    let ref_scale = response_mad(y, spec.intercept, &mut mad_scratch)?;
    let mut weights = Vec::with_capacity(n);
    let mut next_weights = Vec::with_capacity(n);
    let (mut previous, mut scale) = {
        let initial = LeastSquares::fit(x, width, y, spec.intercept, None)?;
        let fitted_init = regression::fitted(&rows, initial.coefficients())?;
        let scale = reweight_into(initial.residuals(), ref_scale, spec, &mut weights)?;
        (fitted_init, scale)
    };
    for iterations in 1..=spec.max_iterations {
        let update = LeastSquares::fit(x, width, y, spec.intercept, Some(&weights))?;
        let next = update.residuals();
        let fitted = regression::fitted(&rows, update.coefficients())?;
        let next_scale = reweight_into(next, ref_scale, spec, &mut next_weights)?;
        // An outlier can inflate the raw residual norm and hide a material
        // change in the fitted response. Measure both changes in MAD units.
        let threshold = spec.tolerance * scale;
        if (next_scale - scale).abs() <= threshold
            && fitted
                .iter()
                .zip(&previous)
                .all(|(a, b)| (a - b).abs() <= threshold)
        {
            return Ok(IrlsOutcome {
                coefficients: update.coefficients().to_vec(),
                scale: next_scale,
                fitted: if build_outputs { fitted } else { Vec::new() },
                residuals: if build_outputs {
                    next.to_vec()
                } else {
                    Vec::new()
                },
                weights: if build_outputs {
                    next_weights
                } else {
                    Vec::new()
                },
                iterations,
            });
        }
        previous = fitted;
        scale = next_scale;
        std::mem::swap(&mut weights, &mut next_weights);
    }
    Err(Error::Internal(format!(
        "robust failed to converge after {} iterations",
        spec.max_iterations
    )))
}

fn solve_irls(x: &[f64], y: &[f64], spec: &RobustSpec) -> Result<IrlsOutcome> {
    solve_irls_inner(x, y, spec, true)
}

fn solve_irls_coefficients(x: &[f64], y: &[f64], spec: &RobustSpec) -> Result<Vec<f64>> {
    Ok(solve_irls_inner(x, y, spec, false)?.coefficients)
}

fn estimate(x: &[f64], y: &[f64], spec: &RobustSpec) -> Result<RobustFit> {
    let outcome = solve_irls(x, y, spec)?;
    Ok(RobustFit {
        names: with_intercept_name(&spec.names, spec.intercept),
        intercept: spec.intercept,
        coefficients: outcome.coefficients,
        scale: outcome.scale,
        fitted: outcome.fitted,
        residuals: outcome.residuals,
        weights: outcome.weights,
        n_obs: y.len(),
        iterations: outcome.iterations,
        uncertainty: None,
    })
}

/// Fit a Huber regression by iteratively reweighted least squares.
///
/// Start at ordinary least squares. Clip residual scores at the tuning constant
/// times the current scale. Stop when every fitted value and the scale
/// change by at most the tolerance times the preceding robust scale.
/// This reduces sensitivity to response outliers.
/// Observations with extreme predictor values can still have high leverage.
///
/// # Arguments
/// * `x` - Finite row-major predictor values, one row per response and one
///   column per slope label. For an intercept alone, pass an empty slice.
/// * `y` - Finite responses in observation order, with more rows than coefficients.
/// * `spec` - Ordered labels, intercept choice, clipping and convergence controls
///   and optional resampling of independent rows or whole clusters.
///
/// # Errors
/// Rejects invalid controls, malformed inputs, rank deficiency, unresolved
/// residual scale and invalid bootstrap settings. Reports a computation
/// error if reweighting fails to converge or a result cannot be represented.
pub fn robust(x: &[f64], y: &[f64], spec: &RobustSpec) -> Result<RobustFit> {
    check_names(&spec.names, spec.intercept)?;
    if !spec.tuning.is_finite() || spec.tuning <= 0.0 {
        return Err(Error::Validation(
            "robust tuning must be finite and positive".into(),
        ));
    }
    if !(spec.tolerance > 0.0 && spec.tolerance < 1.0) || spec.max_iterations == 0 {
        return Err(Error::Validation(
            "robust requires tolerance in (0, 1) and positive max_iterations".into(),
        ));
    }
    let mut fit = estimate(x, y, spec)?;
    if let Some(options) = &spec.bootstrap {
        fit.uncertainty = Some(bootstrap(
            x,
            y,
            spec.names.len(),
            options,
            fit.names.len(),
            workspace_per_row(fit.names.len()),
            |sample_x, sample_y| solve_irls_coefficients(sample_x, sample_y, spec),
        )?);
    }
    Ok(fit)
}

/// Predict responses in the original outcome units from a fitted Huber model.
///
/// # Arguments
/// * `fit` - Result of [`robust`] with ordered coefficients and intercept choice.
/// * `x` - Finite row-major predictors in the training units. An empty slice
///   requests one prediction for a constant-only fit.
/// * `names` - Predictor labels in the exact training order, excluding any constant.
///
/// # Errors
/// Rejects inconsistent fitted arrays, invalid residual scale or weights,
/// mismatched labels, incomplete rows and unrepresentable predictions.
pub fn predict_robust(fit: &RobustFit, x: &[f64], names: &[String]) -> Result<Vec<f64>> {
    if fit.n_obs <= fit.names.len()
        || fit.iterations == 0
        || !fit.scale.is_finite()
        || fit.scale <= 0.0
        || fit.n_obs != fit.weights.len()
        || fit.n_obs != fit.fitted.len()
        || fit.n_obs != fit.residuals.len()
        || fit.weights.iter().any(|&w| !(w > 0.0 && w <= 1.0))
        || fit
            .fitted
            .iter()
            .chain(&fit.residuals)
            .any(|v| !v.is_finite())
    {
        return Err(Error::Validation(
            "inconsistent robust fit, scale or weights".into(),
        ));
    }
    regression::predict(x, names, &fit.names, fit.intercept, &fit.coefficients)
}
