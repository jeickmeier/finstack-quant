//! Linear quantile solver selection and pointwise inference.
//!
//! The primal-dual solution supplies a check-loss certificate even for the reweighted
//! solver. Analytic inference uses an estimated density at zero residual. Paired
//! inference draws one common sample for the full quantile grid.
use super::common::{controls, design, sandwich};
use crate::{
    BootstrapFit, BootstrapSpec, QuantileFit, QuantileSpec, check_workspace, normal_critical,
    quantile,
    regression::{
        self,
        bootstrap::bootstrap,
        quantile::{check_loss, workspace_per_row},
    },
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{cbrt, powi},
        special_functions::{norm_pdf, standard_normal_inv_cdf},
        stats::{LeastSquares, quantile_copy},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Check-loss minimization method.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum QuantileSolver {
    /// Primal-dual solver, with exact order statistics for the intercept alone.
    InteriorPoint,
    /// Iteratively reweighted least squares, certified against the primal-dual fit.
    Irls {
        /// Maximum updates per quantile, including smoothed steps.
        max_iterations: usize,
        /// Positive relative update and objective tolerance below one.
        tolerance: f64,
    },
}

/// Inference for each requested probability.
///
/// Choose an analytic method for one covariance matrix per probability or resample pairs
/// to preserve dependence among estimates across the grid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum QuantileInference {
    /// IID error sparsity using the 95% Hall–Sheather probability bandwidth. Both
    /// band endpoints must lie in (0, 1) with positive residual quantile spacing.
    HallSheather,
    /// Powell sandwich with a Gaussian residual kernel.
    Powell {
        /// Positive kernel standard deviation in response units.
        bandwidth: f64,
    },
    /// Paired row or whole-cluster resampling across quantiles.
    Pairs {
        /// Configure [`crate::BootstrapSpec`] for paired rows or whole clusters.
        /// Cluster resampling needs at least two distinct groups.
        settings: BootstrapSpec,
    },
}

/// Common regression sample, solver and uncertainty selection.
///
/// Provide more rows than fitted coefficients. Each conditional quantile uses the same
/// predictors and response rows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuantileInferenceSpec {
    /// Finite predictors flattened by observation in `names` order, excluding the
    /// constant. For an intercept-only fit supply no values or labels.
    pub x: Vec<f64>,
    /// One finite response per design row. Each probability uses the full response
    /// vector.
    pub y: Vec<f64>,
    /// Unique labels in predictor column order.
    pub names: Vec<String>,
    /// Estimate a leading constant.
    pub intercept: bool,
    /// One or more strictly increasing probabilities in (0, 1). Each probability defines
    /// a separate conditional quantile.
    pub quantiles: Vec<f64>,
    /// Numerical method for all point estimates and resamples.
    pub solver: QuantileSolver,
    /// Pointwise analytic or pairs-bootstrap inference.
    pub inference: QuantileInference,
}

/// Unconstrained quantile estimates and inference, in increasing probability order.
///
/// Index the outer vectors by `quantiles`. Fits at different probabilities can cross.
/// Analytic uncertainty and paired-resample uncertainty occupy separate fields.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuantileInferenceFit {
    /// Coefficient names, constant first when included.
    pub names: Vec<String>,
    /// Input probabilities in increasing order, one per coefficient vector.
    pub quantiles: Vec<f64>,
    /// Coefficients per probability, in design order.
    pub coefficients: Vec<Vec<f64>>,
    /// Predicted responses per probability in training order.
    pub fitted: Vec<Vec<f64>>,
    /// Observed minus fitted responses per probability.
    pub residuals: Vec<Vec<f64>>,
    /// Summed check losses in response units.
    pub objectives: Vec<f64>,
    /// Solver iterations per probability, zero for exact order statistics.
    pub iterations: Vec<usize>,
    /// Absolute objective gap bounds from the primal-dual certificate, in response units.
    pub objective_gaps: Vec<f64>,
    /// Normalized constraint violations of the certifying primal-dual solutions.
    pub feasibility: Vec<f64>,
    /// Probability (Hall–Sheather) or response (Powell) bandwidths, empty for pairs.
    pub bandwidths: Vec<f64>,
    /// Analytic covariance in coefficient order per quantile, empty for pairs.
    pub covariance: Vec<Vec<Vec<f64>>>,
    /// Analytic standard errors in coefficient order per quantile, empty for pairs.
    pub std_errors: Vec<Vec<f64>>,
    /// One shared pairs run, flattened by probability then coefficient. Inspect the
    /// failed count before using optional limits. Absent for analytic inference.
    pub bootstrap: Option<BootstrapFit>,
}

// The smooth absolute value has derivative r/max(|r|,epsilon).
// The linear part of twice the check loss shifts each working response.
fn reweight(
    x: &[f64],
    y: &[f64],
    model: &QuantileSpec,
    solver: &QuantileSolver,
    fit: &mut QuantileFit,
) -> Result<Vec<usize>> {
    let QuantileSolver::Irls {
        max_iterations,
        tolerance,
    } = *solver
    else {
        return Ok(fit.iterations.iter().map(|&i| i as usize).collect());
    };
    let width = model.names.len();
    let rows = regression::design(x, y.len(), width, model.intercept)?;
    let initial = LeastSquares::fit(x, width, y, model.intercept, None)?;
    let magnitude = crate::max_abs(initial.residuals());
    // A constant resample can have zero loss from the start. There is
    // no need to divide by a residual to certify this minimizer.
    if magnitude <= 0. && fit.objectives.iter().all(|&v| v <= 0.) {
        return Ok(vec![0; model.quantiles.len()]);
    }
    if magnitude <= regression::linear::residual_tolerance(y, model.intercept) {
        return Err(Error::Validation(
            "IRLS requires resolved nonzero residual spread".into(),
        ));
    }
    let mut iterations = Vec::new();
    let mut weights = vec![0.; y.len()];
    let mut target = vec![0.; y.len()];
    for (j, &tau) in model.quantiles.iter().enumerate() {
        let mut residuals = initial.residuals().to_vec();
        let mut epsilon = 0.1 * magnitude;
        let goal = tolerance * magnitude;
        let floor = goal * 0.1;
        for it in 1..=max_iterations {
            for (i, r) in residuals.iter().enumerate() {
                let d = r.abs().max(epsilon);
                weights[i] = magnitude / d;
                target[i] = (2. * tau - 1.).mul_add(d, y[i]);
            }
            let fit_step = LeastSquares::fit(x, width, &target, model.intercept, Some(&weights))?;
            let fitted = regression::fitted(&rows, fit_step.coefficients())?;
            let mut delta = 0_f64;
            for ((r, y), f) in residuals.iter_mut().zip(y).zip(&fitted) {
                let next = y - f;
                delta = delta.max((*r - next).abs());
                *r = next;
            }
            if epsilon <= floor && delta <= goal {
                let loss = check_loss(&residuals, tau)?;
                let gap = (loss - fit.objectives[j]).abs();
                if gap <= tolerance * fit.objectives[j].max(magnitude) {
                    fit.coefficients[j] = fit_step.coefficients().to_vec();
                    fit.residuals[j] = residuals;
                    fit.fitted[j] = fitted;
                    fit.objectives[j] = loss;
                    fit.duality_gaps[j] = crate::ensure_finite_computation(
                        fit.duality_gaps[j] + gap,
                        "quantile objective gap overflowed",
                    )?;
                    iterations.push(it);
                    break;
                }
            }
            epsilon = (0.5 * epsilon).max(floor);
        }
        if iterations.len() <= j {
            return Err(Error::Computation(format!(
                "quantile IRLS failed convergence or objective certification at {tau}"
            )));
        }
    }
    Ok(iterations)
}

fn density(residuals: &[f64], tau: f64, inference: &QuantileInference) -> Result<(f64, Vec<f64>)> {
    match *inference {
        QuantileInference::HallSheather => {
            let z = standard_normal_inv_cdf(tau)?;
            let h = cbrt(
                1.5 * powi(normal_critical(0.95)? * norm_pdf(z)?, 2)
                    / ((1. + 2. * z * z) * residuals.len() as f64),
            );
            if !(tau > h && tau + h < 1.) {
                return Err(Error::Validation(
                    "Hall–Sheather band exceeds probability support".into(),
                ));
            }
            let at = |p| {
                quantile_copy(residuals, p)?
                    .ok_or_else(|| Error::Validation("empty quantile sample".into()))
            };
            let spacing = at(tau + h)? - at(tau - h)?;
            if !(spacing.is_finite() && spacing > 0.) {
                return Err(Error::Validation(
                    "unresolved Hall–Sheather residual spacing".into(),
                ));
            }
            Ok((h, vec![2. * h / spacing; residuals.len()]))
        }
        QuantileInference::Powell { bandwidth } if bandwidth.is_finite() && bandwidth > 0. => {
            let densities = residuals
                .iter()
                .map(|v| Ok(norm_pdf(v / bandwidth)? / bandwidth))
                .collect::<Result<Vec<_>>>()?;
            Ok((bandwidth, densities))
        }
        _ => Err(Error::Validation(
            "analytic inference requires a valid method and positive bandwidth".into(),
        )),
    }
}

/// Estimate conditional quantiles with pointwise analytic or paired uncertainty.
///
/// # Arguments
///
/// * `spec` - Use [`crate::QuantileInferenceSpec`] with finite predictors flattened by
///   observation, matching responses and strictly increasing probabilities in (0, 1). Supply
///   more rows than fitted terms. Choose one solver and inference rule for the entire grid.
///   Hall–Sheather requires interior probability bands. Powell needs a positive bandwidth in
///   response units. Paired bootstrap inference shares each resample across the grid.
///   Estimates may cross.
///
/// # Returns
///
/// A [`crate::QuantileInferenceFit`] with fitted values and loss diagnostics for each
/// probability. Analytic methods return coefficient covariance and standard errors.
/// Pairs returns `bootstrap` instead, with optional uncertainty estimates when enough
/// draws succeed.
///
/// # Errors
///
/// Rejects invalid inputs, rank deficiency, oversized work, failed certification,
/// unsupported probability bands and singular covariance derivatives.
///
/// # References
///
/// * Hall and Sheather (1988), [On the Distribution of a Studentized
///   Quantile](https://doi.org/10.1111/j.2517-6161.1988.tb01735.x). The bandwidth uses the 95%
///   reference level for independent errors.
/// * Koenker and Bassett (1978), [Regression Quantiles](https://doi.org/10.2307/1913643). All
///   methods estimate the same check-loss target.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{
///     QuantileInference, QuantileInferenceSpec, QuantileSolver, quantile_inference,
/// };
///
/// let fit = quantile_inference(&QuantileInferenceSpec {
///     x: vec![], y: vec![1., 2., 3., 5., 8.], names: vec![], intercept: true,
///     quantiles: vec![0.5], solver: QuantileSolver::InteriorPoint,
///     inference: QuantileInference::Powell { bandwidth: 1. },
/// })?;
/// assert_eq!(fit.coefficients, [vec![3.]]);
/// assert_eq!(fit.covariance.len(), 1);
/// assert!(fit.bootstrap.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn quantile_inference(spec: &QuantileInferenceSpec) -> Result<QuantileInferenceFit> {
    let steps = match spec.solver {
        QuantileSolver::InteriorPoint => 1,
        QuantileSolver::Irls {
            tolerance,
            max_iterations,
        } => {
            controls(tolerance, max_iterations)?;
            max_iterations
        }
    };
    let pairs = if let QuantileInference::Pairs { settings } = &spec.inference {
        Some(settings)
    } else {
        None
    };
    let m = spec.quantiles.len();
    let steps = steps
        .saturating_mul(m)
        .saturating_mul(pairs.map_or(1, |p| p.replications.saturating_add(1)));
    let rows = design(&spec.x, &spec.y, &spec.names, spec.intercept, steps)?;
    let k = spec.names.len() + usize::from(spec.intercept);
    check_workspace(k.saturating_mul(k).saturating_mul(m))?;
    let model = QuantileSpec {
        names: spec.names.clone(),
        intercept: spec.intercept,
        quantiles: spec.quantiles.clone(),
        bootstrap: pairs
            .filter(|_| matches!(spec.solver, QuantileSolver::InteriorPoint))
            .cloned(),
    };
    let mut fit = quantile(&spec.x, &spec.y, &model)?;
    let iterations = reweight(&spec.x, &spec.y, &model, &spec.solver, &mut fit)?;
    let mut bandwidths = Vec::new();
    let mut covariance = Vec::new();
    let mut std_errors = Vec::new();
    if let Some(settings) = pairs {
        if matches!(spec.solver, QuantileSolver::Irls { .. }) {
            fit.uncertainty = Some(bootstrap::<()>(
                &spec.x,
                &spec.y,
                spec.names.len(),
                settings,
                k * m,
                workspace_per_row(k, m),
                |x, y, _| {
                    let mut draw = quantile(x, y, &model)?;
                    reweight(x, y, &model, &spec.solver, &mut draw)?;
                    Ok(draw.coefficients.into_iter().flatten().collect())
                },
            )?);
        }
    } else {
        for (r, &tau) in fit.residuals.iter().zip(&fit.quantiles) {
            let (h, d) = density(r, tau, &spec.inference)?;
            let result = sandwich(&rows, &d, &vec![(tau * (1. - tau)).sqrt(); r.len()])?;
            bandwidths.push(h);
            covariance.push(result.covariance);
            std_errors.push(result.errors);
        }
    }
    Ok(QuantileInferenceFit {
        names: fit.names,
        quantiles: fit.quantiles,
        coefficients: fit.coefficients,
        fitted: fit.fitted,
        residuals: fit.residuals,
        objectives: fit.objectives,
        iterations,
        objective_gaps: fit.duality_gaps,
        feasibility: fit.feasibility,
        bandwidths,
        covariance,
        std_errors,
        bootstrap: fit.uncertainty,
    })
}
