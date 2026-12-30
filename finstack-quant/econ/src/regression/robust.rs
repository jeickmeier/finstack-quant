//! Huber regression with a residual-based scale and optional pairs bootstrap.
//!
//! The scale and fitted values must converge together. Each resample repeats the
//! complete estimation procedure so that scale and observation weights can adapt to the
//! sampled responses.

use crate::regression::bootstrap::bootstrap;
use crate::{
    BootstrapFit, BootstrapSpec, check_names, check_workspace, regression, with_intercept_name,
};
use finstack_quant_core::{
    Error, Result,
    math::scaled::{ScaledFloat, huber_weight},
    math::stats::{LeastSquares, NORMAL_MAD, quantile},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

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
///
/// These controls define the Huber score and stopping rule in [`crate::robust()`]. For
/// other score functions or high-breakdown initialization see [`crate::resistant()`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RobustSpec {
    /// Unique nonblank predictor labels in column order, excluding any implicit intercept.
    pub names: Vec<String>,
    /// Estimate a constant before the slopes.
    pub intercept: bool,
    /// Positive cutoff in residual scale units. Residuals above this absolute threshold
    /// receive reduced weight. Defaults to 1.345.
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
///
/// Weights describe how the final score downweights large residuals. They refer to the
/// training observations. Prediction uses the fitted coefficients alone.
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
    /// Absent unless resampling was requested. A requested run retains its draw
    /// statuses even if too many failures suppress the coefficient-order intervals.
    pub uncertainty: Option<BootstrapFit>,
}

fn select_median(data: &mut [f64]) -> Result<f64> {
    quantile(data, 0.5)?.ok_or_else(|| Error::Validation("robust needs observations".into()))
}

fn response_mad(y: &[f64], intercept: bool, scratch: &mut Vec<f64>) -> Result<f64> {
    let center = if intercept {
        scratch.clear();
        scratch.extend_from_slice(y);
        select_median(scratch)?
    } else {
        0.0
    };
    scratch.clear();
    scratch.extend(y.iter().map(|&v| (v - center).abs()));
    select_median(scratch)
}

// The median is about zero. Once selection permutes the scratch buffer,
// reconstruct weights from the unpermuted residuals in observation order.
fn reweight(
    residuals: &[f64],
    ref_scale: f64,
    spec: &RobustSpec,
    weights: &mut Vec<f64>,
) -> Result<f64> {
    weights.clear();
    weights.extend(residuals.iter().map(|v| v.abs()));
    let mad = select_median(weights)?;
    if mad <= 8.0 * f64::EPSILON * residuals.len() as f64 * ref_scale {
        return Err(Error::Validation(
            "robust residual scale is zero or numerically unresolved".into(),
        ));
    }
    let scale = mad / NORMAL_MAD;
    if !scale.is_finite() {
        return Err(Error::Computation(
            "robust residual scale overflowed".into(),
        ));
    }
    let threshold = ScaledFloat::new(spec.tuning).mul_scaled(ScaledFloat::new(scale));
    for (w, residual) in weights.iter_mut().zip(residuals) {
        *w = huber_weight(residual.abs(), threshold)?;
    }
    Ok(scale)
}

fn workspace_per_row(terms: usize) -> usize {
    terms.saturating_mul(12).saturating_add(24)
}

// Only storage survives across draws. Rank checks and all factorizations
// depend on the selected observations and current weights.
#[derive(Default)]
struct IrlsWorkspace {
    rows: Vec<f64>,
    previous: Vec<f64>,
    fitted: Vec<f64>,
    weights: Vec<f64>,
}

fn solve_irls(
    x: &[f64],
    y: &[f64],
    spec: &RobustSpec,
    work: &mut IrlsWorkspace,
) -> Result<(LeastSquares, f64, usize)> {
    let width = spec.names.len();
    let terms = width + usize::from(spec.intercept);
    check_workspace(y.len().saturating_mul(workspace_per_row(terms)))?;
    let rows = regression::design::design_into(x, y.len(), width, spec.intercept, &mut work.rows)?;
    let ref_scale = response_mad(y, spec.intercept, &mut work.weights)?;
    let mut scale = {
        let initial = LeastSquares::fit(x, width, y, spec.intercept, None)?;
        regression::design::fitted_into(rows, initial.coefficients(), &mut work.previous)?;
        reweight(initial.residuals(), ref_scale, spec, &mut work.weights)?
    };
    for iterations in 1..=spec.max_iterations {
        let update = LeastSquares::fit(x, width, y, spec.intercept, Some(&work.weights))?;
        regression::design::fitted_into(rows, update.coefficients(), &mut work.fitted)?;
        let next_scale = reweight(update.residuals(), ref_scale, spec, &mut work.weights)?;
        // An outlier can inflate the raw residual norm and hide a material
        // change in the fitted response. Measure both changes in MAD units.
        let threshold = spec.tolerance * scale;
        if (next_scale - scale).abs() <= threshold
            && work
                .fitted
                .iter()
                .zip(&work.previous)
                .all(|(a, b)| (a - b).abs() <= threshold)
        {
            return Ok((update, next_scale, iterations));
        }
        std::mem::swap(&mut work.previous, &mut work.fitted);
        scale = next_scale;
    }
    Err(Error::Computation(format!(
        "robust failed to converge after {} iterations",
        spec.max_iterations
    )))
}

fn estimate(x: &[f64], y: &[f64], spec: &RobustSpec) -> Result<RobustFit> {
    let mut work = IrlsWorkspace::default();
    let (fit, scale, iterations) = solve_irls(x, y, spec, &mut work)?;
    Ok(RobustFit {
        names: with_intercept_name(&spec.names, spec.intercept),
        intercept: spec.intercept,
        coefficients: fit.coefficients().to_vec(),
        scale,
        fitted: work.fitted,
        residuals: fit.residuals().to_vec(),
        weights: work.weights,
        n_obs: y.len(),
        iterations,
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
///
/// * `x` - Finite predictors flattened by observation in `spec.names` order, with one row
///   per response. Exclude any constant and use an empty slice for an intercept alone. The
///   initial least-squares design must be full rank.
/// * `y` - One finite response per observation in the units used for residual scale. Supply
///   more rows than terms, including any intercept, with enough residual spread for a
///   positive median absolute residual.
/// * `spec` - Use [`crate::RobustSpec`] to name slopes, request a constant and set a
///   positive clipping threshold in residual scale units. The stopping tolerance controls
///   changes in both fitted values and scale. Omit `bootstrap` to skip coefficient inference
///   or supply a shared row or cluster resampling schedule.
///
/// # Returns
///
/// A [`crate::RobustFit`] with the converged scale, training responses fitted in row
/// order, and final observation weights. A requested bootstrap can report failed draws
/// and suppress uncertainty while retaining the point fit.
///
/// # Errors
///
/// Rejects invalid controls, malformed inputs, rank deficiency, unresolved
/// residual scale and invalid bootstrap settings. Reports a computation
/// error if reweighting fails to converge or a result cannot be represented.
///
/// # References
///
/// * Huber (1964), [Robust Estimation of a Location
///   Parameter](https://doi.org/10.1214/aoms/1177703732). The regression fit applies the Huber
///   score to residuals scaled by the iterated MAD.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{RobustSpec, predict_robust, robust};
///
/// let spec = RobustSpec {
///     names: vec![], intercept: true, tuning: 1.345,
///     tolerance: 1e-8, max_iterations: 100, bootstrap: None,
/// };
/// let fit = robust(&[], &[-10., -1., 0., 1., 10.], &spec)?;
/// assert!(fit.weights[0] < fit.weights[1]);
/// let center = predict_robust(&fit, &[], &[])?;
/// assert!(center[0].abs() < 1e-12);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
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
            |sample_x, sample_y, work| {
                let (fit, _, _) = solve_irls(sample_x, sample_y, spec, work)?;
                Ok(fit.coefficients().to_vec())
            },
        )?);
    }
    Ok(fit)
}

/// Predict responses in the original outcome units from a fitted Huber model.
///
/// # Arguments
///
/// * `fit` - A [`crate::RobustFit`] from [`crate::robust()`] preserving the original
///   coefficient labels and intercept choice. Prediction applies those coefficients
///   directly, without using the training weights or resampling.
/// * `x` - One or more finite predictor rows flattened by observation, with one value per
///   slope in training units. Exclude the constant. For a constant-only fit an empty slice
///   requests one prediction.
/// * `names` - Column labels for `x` in exactly the fitted slope order. Supply an empty list
///   for an intercept-only model.
///
/// # Returns
///
/// One fitted location per supplied predictor row in input order. The result excludes
/// resampling intervals and future response noise.
///
/// # Errors
///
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

#[cfg(test)]
mod scale_tests {
    use super::*;

    #[test]
    fn storage_survives_a_rank_failure_and_shorter_draw() -> Result<()> {
        let spec = RobustSpec {
            names: vec!["x".into()],
            intercept: true,
            tuning: 1.345,
            tolerance: 1e-8,
            max_iterations: 100,
            bootstrap: None,
        };
        let mut work = IrlsWorkspace::default();
        // Symmetric pairs around y = 3 + 2 x. All residuals have magnitude
        // one half, so no observation is clipped and one update is sufficient.
        let (first, _, updates) = solve_irls(
            &[-2., -2., -1., -1., 0., 0., 1., 1., 2., 2.],
            &[-1.5, -0.5, 0.5, 1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 7.5],
            &spec,
            &mut work,
        )?;
        assert_eq!(updates, 1);
        assert!((first.coefficients()[0] - 3.).abs() < 1e-12);
        assert!(solve_irls(&[1.; 6], &[1., 2., 3., 4., 5., 6.], &spec, &mut work).is_err());
        let (last, _, updates) =
            solve_irls(&[0., 0., 1., 1.], &[2.5, 3.5, 4.5, 5.5], &spec, &mut work)?;
        assert_eq!(updates, 1);
        assert!((last.coefficients()[1] - 2.).abs() < 1e-12);
        assert_eq!(work.weights, [1.; 4]);
        assert_eq!(work.fitted.len(), 4);
        for (got, want) in work.fitted.iter().zip([3., 3., 5., 5.]) {
            assert!((got - want).abs() < 1e-12);
        }
        Ok(())
    }

    #[test]
    fn reweight_uses_interpolated_absolute_median() -> Result<()> {
        let spec = RobustSpec {
            names: vec![],
            intercept: true,
            tuning: f64::MAX,
            tolerance: 1e-8,
            max_iterations: 100,
            bootstrap: None,
        };
        let mut weights = Vec::new();
        let scale = reweight(&[-4., 1., -3., 2.], 1., &spec, &mut weights)?;
        // Type-7 median 2.5 divided by the standard normal upper quartile.
        assert!((scale - 3.706505546264005).abs() < 1e-15);
        assert_eq!(weights, [1.0; 4]);
        // The first residual alone exceeds the threshold of 2 / Phi^-1(0.75).
        let clipped = RobustSpec { tuning: 1., ..spec };
        reweight(&[-10., 1., 2.], 1., &clipped, &mut weights)?;
        assert!((weights[0] - 0.2965204437011204).abs() < 1e-15);
        assert_eq!(&weights[1..], &[1., 1.]);
        Ok(())
    }
}
