//! Point estimation, local curvature and optional posterior studies.
//!
//! The point estimate fixes one Gaussian smoothing problem. Curvature refers
//! to the selected objective in natural coordinates. Only a posterior mode
//! with positive curvature supports the Laplace evidence calculation.

use super::{
    density::{LOG_TAU, Problem, invalid},
    derivatives::diagnose,
    measurements::{Mat, history},
    sampling::sample,
    types::*,
};
use crate::{check_finite, linear_states, optimize::minimize, structural::dynamics::flat};
use finstack_quant_core::{Result, math::elementary::log};
use nalgebra::SymmetricEigen;

fn curvature(problem: &Problem<'_>, x: &[f64], objective: f64) -> Result<Mat> {
    let n = x.len();
    let mut out = Mat::zeros(n, n);
    let steps = problem
        .axes
        .iter()
        .zip(x)
        .map(|(axis, &v)| axis.delta(v, 1e-4))
        .collect::<Result<Vec<_>>>()?;
    for (i, &h) in steps.iter().enumerate() {
        let shifted = |di: f64, j: usize, dj: f64| -> Result<f64> {
            let mut theta = x.to_vec();
            theta[i] += di;
            theta[j] += dj;
            problem.objective(&theta)
        };
        out[(i, i)] = (2. * objective - shifted(h, i, 0.)? - shifted(-h, i, 0.)?) / (h * h);
        for (j, &g) in steps[..i].iter().enumerate() {
            let v =
                (shifted(h, j, -g)? + shifted(-h, j, g)? - shifted(h, j, g)? - shifted(-h, j, -g)?)
                    / (4. * g * h);
            out[(i, j)] = v;
            out[(j, i)] = v;
        }
    }
    check_finite(out.iter())?;
    if problem.spec.method == EstimationMethod::MaximumLikelihood {
        // A zero score is also possible at a minimum or saddle. Test the
        // negative Hessian in units of the differencing steps so that its
        // eigenvalues are comparable to roundoff in the log likelihood.
        let scaled = Mat::from_fn(n, n, |i, j| steps[i] * out[(i, j)] * steps[j]);
        check_finite(scaled.iter())?;
        let noise = 64. * f64::EPSILON * n as f64 * objective.abs().max(scaled.amax()).max(1.);
        let roots = SymmetricEigen::try_new(scaled, f64::EPSILON, 1000 * n)
            .ok_or_else(|| invalid("unresolved likelihood curvature"))?;
        if roots
            .eigenvalues
            .iter()
            .any(|&v| !v.is_finite() || v < -noise)
        {
            return Err(invalid(
                "likelihood curvature rules out a local maximum at the proposed estimate",
            ));
        }
    }
    Ok(out)
}

/// Estimate and diagnose a structural model under a stationary Gaussian policy.
///
/// The natural-coordinate density defines the mode. Sampling targets its
/// unconstrained change of variables including the log Jacobian. Implicit
/// differentiation of the policy and Lyapunov equations feeds a forward
/// derivative of each observed Kalman update. Identification uses derivatives
/// of means and autocovariances, independently of the realized sample score.
///
/// # Arguments
///
/// * `spec` - An [`crate::EstimationSpec`] declaring a stationary structural
///   model, named measurement equations and one data row per model period.
///   Columns follow `observables` in measurement units. Use `None` for missing
///   cells, retaining at least one reading per column. Supply a positive scale
///   for every innovation or leave `shock_scales` empty for unit scales.
///   The default evaluates declared parameter values. For optimization or
///   simulation, select one to 32 distinct free parameters. Posterior modes,
///   MCMC and tempering require a proper prior for each selected parameter.
///
/// # Returns
///
/// A point fit with likelihood, score, identification diagnostics and smoothed
/// histories at the selected coefficients. MCMC and tempered populations are
/// included only when requested. See [`crate::ModelPosterior`] for conditions
/// under which individual evidence estimates are withheld.
///
/// # Errors
///
/// Rejects unknown labels, invalid prior support or scales, nonstationary or
/// nonunique policies, singular innovations, deficient identification rank,
/// infeasible derivatives, failed optimization, likelihood curvature inconsistent
/// with a maximum and excessive resource requests. Tempering also fails
/// if fewer than two prior particles are feasible or the stage budget
/// cannot reach unit likelihood power.
///
/// # Examples
///
/// Evaluate a stationary process with a gap in the middle of the sample.
/// The gap occupies a row in the smoothed history and masks the innovation.
///
/// ```
/// use finstack_quant_econ::{
///     estimate_model, EstimationSpec, ModelEquation, ModelObservation, ModelOp::*,
///     ModelSpec, ModelVariable, ObservationTerm,
/// };
///
/// let model = ModelSpec::builder()
///     .variable(ModelVariable { name: "x".into(), ..Default::default() })
///     .shock("e")
///     .equation(ModelEquation {
///         label: "transition".into(),
///         residual: vec![Current("x".into()), Lag("x".into()), Constant(0.5),
///                        Mul, Sub, Shock("e".into()), Sub],
///         ..Default::default()
///     })
///     .build()?;
/// let fit = estimate_model(&EstimationSpec {
///     model,
///     observables: vec![ModelObservation {
///         name: "reading".into(),
///         terms: vec![ObservationTerm { variable: "x".into(), shift: 0, weight: 1.0 }],
///         error_sd: 0.1,
///         ..Default::default()
///     }],
///     data: vec![vec![Some(0.2)], vec![None], vec![Some(-0.1)], vec![Some(0.4)]],
///     ..Default::default()
/// })?;
/// assert_eq!(fit.smoothed_levels.len(), 4);
/// assert_eq!(fit.innovations[1], None);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// - Kalman (1960), [A New Approach to Linear Filtering and Prediction
///   Problems](https://doi.org/10.1115/1.3662552). The stationary linearized
///   system updates on the observed subset at each date.
/// - Rauch, Tung and Striebel (1965), [Maximum likelihood estimates of linear
///   dynamic systems](https://doi.org/10.2514/3.3166). Smoothed histories
///   condition on the full measurement sample.
/// - Herbst and Schorfheide (2014), [Sequential Monte Carlo Sampling for DSGE
///   Models](https://doi.org/10.1002/jae.2397). The optional continuous-prior
///   tempering routine selects powers by effective sample size.
pub fn estimate_model(spec: &EstimationSpec) -> Result<EstimationFit> {
    let problem = Problem::new(spec)?;
    let start = problem.start();
    let (values, iterations) = if spec.method == EstimationMethod::Evaluate {
        (start, 0)
    } else {
        problem.objective(&start)?;
        let optimum = minimize(&problem.encode(&start), |z| {
            -problem
                .objective(&problem.decode(z))
                .unwrap_or(f64::NEG_INFINITY)
        })?;
        (problem.decode(&optimum.point), optimum.iterations)
    };
    let (linear, system, map) = problem.realize(&values)?;
    let filter = linear_states(&system)?;
    let log_likelihood = filter.states.log_likelihood;
    let log_prior = problem.prior(&values);
    let log_jacobian = problem.jacobian(&values);
    check_finite(&[log_likelihood, log_prior, log_jacobian])?;
    let diagnostics = diagnose(&problem, &values, &system, &filter, &linear)?;
    let policy = linear.fit;
    let posterior_mode = spec.method == EstimationMethod::PosteriorMode;
    let objective = log_likelihood + if posterior_mode { log_prior } else { 0. };
    let hessian = curvature(&problem, &values, objective)?;
    let laplace = if posterior_mode {
        let decomposition = hessian
            .clone()
            .cholesky()
            .ok_or_else(|| invalid("posterior mode lacks positive curvature"))?;
        let log_det_half = decomposition
            .l()
            .diagonal()
            .iter()
            .map(|&x| log(x))
            .sum::<f64>();
        let value = objective + 0.5 * values.len() as f64 * LOG_TAU - log_det_half;
        check_finite(&[value])?;
        Some(value)
    } else {
        None
    };
    let h = history(
        &linear.a,
        &map,
        &policy.levels,
        policy.shocks.len(),
        &filter,
    )?;
    let posterior = spec
        .sampler
        .as_ref()
        .map(|sampler| sample(&problem, &values, sampler, laplace))
        .transpose()?;
    let tempered = spec
        .tempering
        .as_ref()
        .map(|controls| super::tempering::run(&problem, controls, posterior.as_ref(), laplace))
        .transpose()?;
    Ok(EstimationFit {
        variables: policy.variables,
        shocks: policy.shocks,
        observables: spec.observables.iter().map(|v| v.name.clone()).collect(),
        parameters: spec.parameters.iter().map(|v| v.name.clone()).collect(),
        values,
        iterations,
        log_likelihood,
        log_prior,
        log_jacobian,
        laplace,
        score: diagnostics.score,
        curvature: flat(&hessian),
        identification_rank: diagnostics.singular_values.len(),
        singular_values: diagnostics.singular_values,
        sensitivity: diagnostics.sensitivity,
        innovations: diagnostics.innovations,
        innovation_ss: diagnostics.innovation_ss,
        centers: problem.sample.centers,
        filter,
        smoothed_levels: h.levels,
        smoothed_shocks: h.shocks,
        initial_effect: h.initial,
        contributions: h.contributions,
        posterior,
        tempered,
    })
}
