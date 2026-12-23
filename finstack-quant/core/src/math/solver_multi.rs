//! Multi-dimensional optimization for model calibration.
//!
//! Provides robust algorithms for calibrating financial models with multiple
//! parameters, such as SABR volatility surfaces, Heston stochastic volatility,
//! and multi-curve bootstrapping problems.
//!
//! # Algorithms
//!
//! - **Levenberg-Marquardt**: Damped least-squares for sum-of-squares objectives
//!
//! # Use Cases
//!
//! - **SABR calibration**: Fit α, β, ρ, ν to market smiles
//! - **Heston calibration**: Fit stochastic volatility parameters to vanilla options
//! - **Multi-curve bootstrapping**: Simultaneous curve fitting with constraints
//! - **Smile interpolation**: Parametric volatility surface construction
//!
//! # Examples
//!
//! ```
//! use finstack_quant_core::math::solver_multi::LevenbergMarquardtSolver;
//!
//! # fn main() -> finstack_quant_core::Result<()> {
//! let solver = LevenbergMarquardtSolver::new(1e-8, 1e-12, 100)?;
//!
//! // Solve the residual system x + y = 5, x - y = 1.
//! let residuals = |params: &[f64], resid: &mut [f64]| {
//!     resid[0] = params[0] + params[1] - 5.0;
//!     resid[1] = params[0] - params[1] - 1.0;
//!     Ok(())
//! };
//!
//! let solution = solver.solve_least_squares(residuals, &[0.0, 0.0], 2)?;
//! assert!((solution.params[0] - 3.0).abs() < 1e-6);
//! assert!((solution.params[1] - 2.0).abs() < 1e-6);
//! # Ok(())
//! # }
//! ```
//!
//! # References
//!
//! - **Levenberg-Marquardt**:
//!   - Levenberg, K. (1944). "A Method for the Solution of Certain Non-Linear Problems
//!     in Least Squares." *Quarterly of Applied Mathematics*, 2(2), 164-168.
//!   - Marquardt, D. W. (1963). "An Algorithm for Least-Squares Estimation of Nonlinear
//!     Parameters." *Journal of the Society for Industrial and Applied Mathematics*, 11(2), 431-441.
//!   - Moré, J. J. (1978). "The Levenberg-Marquardt Algorithm: Implementation and Theory."
//!     *Numerical Analysis*, Lecture Notes in Mathematics, vol 630.
//!
//! - **Calibration Applications**:
//! - Hagan, P. S., et al. (2002). "Managing Smile Risk." *Wilmott Magazine*, September 2002.
//!   (SABR calibration techniques) `docs/REFERENCES.md#hagan-2002-sabr`
use crate::Result;

/// Failure mode for planning or evaluating a finite-difference derivative stencil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FiniteDiffError {
    /// An input coordinate, step scale, bound, or sampled residual is non-finite or out of domain.
    NonFiniteInput,
    /// The finite-difference perturbation collapsed in binary64 arithmetic or hit a fixed parameter (`lower == upper`).
    CollapsedStep,
    /// The divided difference overflowed or produced a non-finite derivative.
    NonFiniteResult,
    /// The function could not be evaluated at a perturbed coordinate.
    ProbeFailed,
}

impl std::fmt::Display for FiniteDiffError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NonFiniteInput => {
                write!(
                    f,
                    "finite-difference stencil received non-finite or out-of-bounds input"
                )
            }
            Self::CollapsedStep => {
                write!(
                    f,
                    "finite-difference step collapsed or parameter is fixed at both bounds"
                )
            }
            Self::NonFiniteResult => {
                write!(f, "finite-difference derivative produced non-finite value")
            }
            Self::ProbeFailed => {
                write!(f, "finite-difference probe could not be evaluated")
            }
        }
    }
}

impl std::error::Error for FiniteDiffError {}

/// Pre-qualified represented-step finite-difference evaluation stencil around `x0`.
#[derive(Debug, Clone, Copy, PartialEq)]
enum FiniteDiffStencil {
    /// Interior 3-point stencil `(x_minus, x0, x_plus)` with actual represented spans.
    Central {
        /// Downward probe coordinate `x_minus < x0`.
        x_minus: f64,
        /// Upward probe coordinate `x_plus > x0`.
        x_plus: f64,
        /// Exact represented downward displacement `x0 - x_minus > 0`.
        span_minus: f64,
        /// Exact represented upward displacement `x_plus - x0 > 0`.
        span_plus: f64,
    },
    /// Pre-qualified one-sided forward stencil used when `x0` sits on a declared lower bound.
    Forward {
        /// Upward probe coordinate `x_plus > x0`.
        x_plus: f64,
        /// Exact represented displacement `x_plus - x0 > 0`.
        span: f64,
    },
    /// Pre-qualified one-sided backward stencil used when `x0` sits on a declared upper bound.
    Backward {
        /// Downward probe coordinate `x_minus < x0`.
        x_minus: f64,
        /// Exact represented displacement `x0 - x_minus > 0`.
        span: f64,
    },
}

/// Plan a finite-difference stencil at `x0` with relative step scale `step_scale` and optional bounds.
///
/// One-sided stencils are returned **only** when `x0` sits on a declared `lower` or `upper`
/// domain boundary before any function evaluation; interior points always require non-collapsed
/// downward and upward perturbations.
///
/// # Arguments
///
/// * `x0` - Base parameter coordinate where the derivative is evaluated.
/// * `step_scale` - Positive dimensionless relative step size `h_0` forming `h = h_0 * (1 + |x0|)`.
/// * `lower` - Optional inclusive lower parameter bound.
/// * `upper` - Optional inclusive upper parameter bound.
///
/// # Errors
///
/// - Returns [`FiniteDiffError::NonFiniteInput`] if `x0`, `step_scale`, or bounds are non-finite,
///   `step_scale <= 0.0`, bounds are inverted (`lower > upper`), or `x0` lies outside `[lower, upper]`.
/// - Returns [`FiniteDiffError::CollapsedStep`] if `lower == upper` or the binary64 perturbation
///   collapses or overflows.
fn plan_finite_diff_stencil(
    x0: f64,
    step_scale: f64,
    lower: Option<f64>,
    upper: Option<f64>,
) -> std::result::Result<FiniteDiffStencil, FiniteDiffError> {
    if !x0.is_finite() || !step_scale.is_finite() || step_scale <= 0.0 {
        return Err(FiniteDiffError::NonFiniteInput);
    }
    if lower.is_some_and(|l| !l.is_finite()) || upper.is_some_and(|u| !u.is_finite()) {
        return Err(FiniteDiffError::NonFiniteInput);
    }
    if let (Some(l), Some(u)) = (lower, upper)
        && l > u
    {
        return Err(FiniteDiffError::NonFiniteInput);
    }
    if lower.is_some_and(|l| x0 < l) || upper.is_some_and(|u| x0 > u) {
        return Err(FiniteDiffError::NonFiniteInput);
    }

    let h = step_scale * (1.0 + x0.abs());
    if !h.is_finite() || h <= 0.0 {
        return Err(FiniteDiffError::CollapsedStep);
    }

    let at_lower = lower.is_some_and(|l| x0 <= l);
    let at_upper = upper.is_some_and(|u| x0 >= u);
    if at_lower && at_upper {
        return Err(FiniteDiffError::CollapsedStep);
    }

    let cand_plus = upper.map_or(x0 + h, |u| (x0 + h).min(u));
    let span_plus = cand_plus - x0;
    let plus_valid = cand_plus.is_finite() && span_plus.is_finite() && span_plus > 0.0;

    let cand_minus = lower.map_or(x0 - h, |l| (x0 - h).max(l));
    let span_minus = x0 - cand_minus;
    let minus_valid = cand_minus.is_finite() && span_minus.is_finite() && span_minus > 0.0;

    if at_lower {
        return if plus_valid {
            Ok(FiniteDiffStencil::Forward {
                x_plus: cand_plus,
                span: span_plus,
            })
        } else {
            Err(FiniteDiffError::CollapsedStep)
        };
    }

    if at_upper {
        return if minus_valid {
            Ok(FiniteDiffStencil::Backward {
                x_minus: cand_minus,
                span: span_minus,
            })
        } else {
            Err(FiniteDiffError::CollapsedStep)
        };
    }

    if plus_valid && minus_valid {
        Ok(FiniteDiffStencil::Central {
            x_minus: cand_minus,
            x_plus: cand_plus,
            span_minus,
            span_plus,
        })
    } else {
        Err(FiniteDiffError::CollapsedStep)
    }
}

/// Evaluate Fornberg's 3-point unequal-grid first derivative from represented step spans.
///
/// Uses the exact central formula when `span_minus == span_plus` and Fornberg's weighted
/// 2nd-order Lagrange formula `[span_minus * (r_plus - r_0) / span_plus + span_plus * (r_0 - r_minus) / span_minus] / (span_plus + span_minus)`
/// when binary64 representation or bound clamping yields unequal spans.
///
/// # Arguments
///
/// * `r_minus` - Value evaluated at `x0 - span_minus`.
/// * `r_0` - Value evaluated at the base coordinate `x0`.
/// * `r_plus` - Value evaluated at `x0 + span_plus`.
/// * `span_minus` - Actual positive represented displacement `x0 - x_minus`.
/// * `span_plus` - Actual positive represented displacement `x_plus - x0`.
///
/// # Errors
///
/// - Returns [`FiniteDiffError::NonFiniteInput`] if any input is non-finite.
/// - Returns [`FiniteDiffError::CollapsedStep`] if `span_minus <= 0.0`, `span_plus <= 0.0`,
///   or `span_plus + span_minus` is non-finite or non-positive.
/// - Returns [`FiniteDiffError::NonFiniteResult`] if the resulting derivative is non-finite.
fn fornberg_three_point_derivative(
    r_minus: f64,
    r_0: f64,
    r_plus: f64,
    span_minus: f64,
    span_plus: f64,
) -> std::result::Result<f64, FiniteDiffError> {
    if !r_minus.is_finite()
        || !r_0.is_finite()
        || !r_plus.is_finite()
        || !span_minus.is_finite()
        || !span_plus.is_finite()
    {
        return Err(FiniteDiffError::NonFiniteInput);
    }
    if span_minus <= 0.0 || span_plus <= 0.0 {
        return Err(FiniteDiffError::CollapsedStep);
    }
    let total_span = span_plus + span_minus;
    if !total_span.is_finite() || total_span <= 0.0 {
        return Err(FiniteDiffError::CollapsedStep);
    }
    let deriv = if span_minus.to_bits() == span_plus.to_bits() {
        (r_plus - r_minus) / total_span
    } else {
        let slope_plus = (r_plus - r_0) / span_plus;
        let slope_minus = (r_0 - r_minus) / span_minus;
        let w_plus = span_minus / total_span;
        let w_minus = span_plus / total_span;
        w_plus * slope_plus + w_minus * slope_minus
    };
    if !deriv.is_finite() {
        return Err(FiniteDiffError::NonFiniteResult);
    }
    Ok(deriv)
}

/// Evaluate a signed one-sided finite-difference quotient `(r_bumped - r_base) / signed_step`.
///
/// # Arguments
///
/// * `r_base` - Function value at the unbumped coordinate `x0`.
/// * `r_bumped` - Function value at the bumped coordinate `x0 + signed_step`.
/// * `signed_step` - Non-zero represented signed displacement (`+span` for forward, `-span` for backward).
///
/// # Errors
///
/// - Returns [`FiniteDiffError::NonFiniteInput`] if any input is non-finite.
/// - Returns [`FiniteDiffError::CollapsedStep`] if `signed_step == 0.0`.
/// - Returns [`FiniteDiffError::NonFiniteResult`] if the resulting derivative is non-finite.
fn one_sided_derivative(
    r_base: f64,
    r_bumped: f64,
    signed_step: f64,
) -> std::result::Result<f64, FiniteDiffError> {
    if !r_base.is_finite() || !r_bumped.is_finite() || !signed_step.is_finite() {
        return Err(FiniteDiffError::NonFiniteInput);
    }
    if signed_step == 0.0 {
        return Err(FiniteDiffError::CollapsedStep);
    }
    let deriv = (r_bumped - r_base) / signed_step;
    if !deriv.is_finite() {
        return Err(FiniteDiffError::NonFiniteResult);
    }
    Ok(deriv)
}

/// Differentiate a vector-valued function in one coordinate.
///
/// The stencil is central in the interior and one-sided only when `x0` sits on a
/// declared bound. A central stencil evaluates the upward and then the downward
/// coordinate, and evaluates both even when the first one fails.
///
/// # Arguments
///
/// * `x0` - Coordinate where the derivative is evaluated.
/// * `step_scale` - Positive dimensionless relative step `h_0`, forming `h = h_0 * (1 + |x0|)`.
/// * `lower` - Optional inclusive lower bound of the coordinate.
/// * `upper` - Optional inclusive upper bound of the coordinate.
/// * `base` - Function values at `x0`. Its length sets the length of the column.
/// * `probe` - Writes the function values at the given coordinate into a zeroed
///   slice of the same length as `base`.
///
/// # Returns
///
/// One entry per element of `base`: its derivative, or the reason that this
/// element alone has none.
///
/// # Errors
///
/// - Returns [`FiniteDiffError::NonFiniteInput`] for a non-finite coordinate, step or
///   bound, a non-positive step, inverted bounds, or `x0` outside its bounds.
/// - Returns [`FiniteDiffError::CollapsedStep`] when the bounds fix the coordinate or
///   the perturbation vanishes in binary64.
/// - Returns [`FiniteDiffError::ProbeFailed`] when `probe` fails at a perturbed coordinate.
pub fn finite_diff_column(
    x0: f64,
    step_scale: f64,
    lower: Option<f64>,
    upper: Option<f64>,
    base: &[f64],
    mut probe: impl FnMut(f64, &mut [f64]) -> Result<()>,
) -> std::result::Result<Vec<std::result::Result<f64, FiniteDiffError>>, FiniteDiffError> {
    let mut evaluate = |x: f64| {
        let mut values = vec![0.0; base.len()];
        probe(x, &mut values)
            .map(|()| values)
            .map_err(|_| FiniteDiffError::ProbeFailed)
    };
    let one_sided = |bumped: Vec<f64>, signed_step: f64| {
        base.iter()
            .zip(bumped)
            .map(|(&r_0, r)| one_sided_derivative(r_0, r, signed_step))
            .collect()
    };
    match plan_finite_diff_stencil(x0, step_scale, lower, upper)? {
        FiniteDiffStencil::Central {
            x_minus,
            x_plus,
            span_minus,
            span_plus,
        } => {
            let (up, down) = (evaluate(x_plus), evaluate(x_minus));
            Ok(base
                .iter()
                .zip(up?.into_iter().zip(down?))
                .map(|(&r_0, (r_plus, r_minus))| {
                    fornberg_three_point_derivative(r_minus, r_0, r_plus, span_minus, span_plus)
                })
                .collect())
        }
        FiniteDiffStencil::Forward { x_plus, span } => Ok(one_sided(evaluate(x_plus)?, span)),
        FiniteDiffStencil::Backward { x_minus, span } => Ok(one_sided(evaluate(x_minus)?, -span)),
    }
}

fn try_vec_filled(len: usize, value: f64) -> Result<Vec<f64>> {
    let mut vec = Vec::new();
    vec.try_reserve_exact(len).map_err(|err| {
        crate::Error::Validation(format!(
            "LM workspace allocation for {len} floats failed: {err}"
        ))
    })?;
    vec.resize(len, value);
    Ok(vec)
}

/// Pre-allocated scratch buffers for finite-difference Jacobian computation.
struct JacobianScratch {
    params_plus: Vec<f64>,
    params_minus: Vec<f64>,
    r_plus: Vec<f64>,
    r_minus: Vec<f64>,
}

impl JacobianScratch {
    fn try_new(n_params: usize, n_residuals: usize) -> Result<Self> {
        Ok(Self {
            params_plus: try_vec_filled(n_params, 0.0)?,
            params_minus: try_vec_filled(n_params, 0.0)?,
            r_plus: try_vec_filled(n_residuals, 0.0)?,
            r_minus: try_vec_filled(n_residuals, 0.0)?,
        })
    }
}

/// Pre-allocated workspace for the augmented column-pivoted QR step of LM.
struct QrStepWorkspace {
    aug: nalgebra::DMatrix<f64>,
    rhs: nalgebra::DVector<f64>,
    y: nalgebra::DVector<f64>,
    col_norms: Vec<f64>,
    step: Vec<f64>,
    c_max: f64,
    rhs_scale: f64,
}

impl QrStepWorkspace {
    fn try_new(n_residuals: usize, n_params: usize) -> Result<Self> {
        let aug_rows = n_residuals.checked_add(n_params).ok_or_else(|| {
            invalid_lm("Levenberg-Marquardt augmented QR row count overflows usize")
        })?;
        let aug_len = aug_rows.checked_mul(n_params).ok_or_else(|| {
            invalid_lm("Levenberg-Marquardt augmented QR dimensions overflow usize")
        })?;
        let aug_data = try_vec_filled(aug_len, 0.0)?;
        let rhs_data = try_vec_filled(aug_rows, 0.0)?;
        let y_data = try_vec_filled(n_params, 0.0)?;
        Ok(Self {
            aug: nalgebra::DMatrix::from_vec(aug_rows, n_params, aug_data),
            rhs: nalgebra::DVector::from_vec(rhs_data),
            y: nalgebra::DVector::from_vec(y_data),
            col_norms: try_vec_filled(n_params, 0.0)?,
            step: try_vec_filled(n_params, 0.0)?,
            c_max: 0.0,
            rhs_scale: 0.0,
        })
    }
}

/// Overflow- and underflow-safe Euclidean 2-norm `||v||_2`.
#[inline]
fn scaled_norm(values: &[f64]) -> f64 {
    crate::math::summation::scaled_norm(values).unwrap_or(f64::NAN)
}

/// Overflow- and underflow-safe Euclidean 2-norm of column `col` of an `m x n` row-major matrix.
#[inline]
fn scaled_column_norm(matrix: &[f64], m: usize, n: usize, col: usize) -> f64 {
    crate::math::summation::ScaledSumOfSquares::try_from_iter(
        (0..m).map(|row| matrix[row * n + col]),
    )
    .and_then(|ssq| ssq.norm())
    .unwrap_or(f64::NAN)
}

/// Termination reason for the Levenberg-Marquardt solver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LmTerminationReason {
    /// Residual norm fell strictly below the configured residual tolerance.
    ConvergedResidualNorm,
    /// Parameter update step norm fell strictly below the configured step tolerance.
    StepTooSmall,
    /// Solver exhausted the configured damped-step attempt budget.
    MaxIterations,
    /// Damping parameter reached `LAMBDA_MAX` without reducing the residual norm.
    DampingLimit,
}

/// Solver statistics for diagnostics and monitoring.
#[derive(Clone, Debug)]
pub struct LmStats {
    /// Total attempted damped LM steps (`0` if the initial residual already meets tolerance).
    pub iterations: usize,
    /// Number of accepted damped steps that strictly decreased the residual norm.
    pub accepted_steps: usize,
    /// Total residual evaluations performed (including initial, Jacobian probe, and trial calls).
    pub residual_evals: usize,
    /// Total Jacobian evaluations or finite-difference assemblies performed.
    pub jacobian_evals: usize,
    /// Reason why the solver terminated.
    pub termination_reason: LmTerminationReason,
    /// Euclidean residual 2-norm corresponding to the returned accepted parameters.
    pub final_residual_norm: f64,
    /// Effective step 2-norm of the last attempted step, or `None` when no step was attempted.
    pub last_step_norm: Option<f64>,
    /// Damping parameter `lambda` used in the last attempted step, or `None` when no step was attempted.
    pub last_lambda: Option<f64>,
}

/// Solution vector plus solver statistics.
#[derive(Clone, Debug)]
pub struct LmSolution {
    /// Solved parameter vector.
    pub params: Vec<f64>,
    /// Detailed solver diagnostics.
    pub stats: LmStats,
}

/// Minimum bound for damping parameter λ (`1e-15` per CORE-NUMERICS-06).
const LAMBDA_MIN: f64 = 1e-15;

/// Maximum bound for damping parameter λ.
///
/// Lambda values above this threshold are clamped to prevent the solver from
/// becoming effectively stuck in pure gradient descent mode.
const LAMBDA_MAX: f64 = 1e15;

/// Relative floor applied to the `JᵀJ` diagonal in Marquardt damping.
///
/// The damping term is `λ · max(JᵀJ_ii, floor)` with
/// `floor = MARQUARDT_DIAG_FLOOR_REL × max_i(JᵀJ_ii)`, so a parameter with
/// (numerically) zero curvature still receives a small positive damping and
/// cannot make the damped normal-equations matrix singular or produce an
/// unbounded step.
const MARQUARDT_DIAG_FLOOR_REL: f64 = 1e-12;

/// Levenberg-Marquardt solver for non-linear least squares.
///
/// Minimizes the sum of squared residuals `||r(p)||_2^2` using an adaptive
/// trust-region damping parameter `λ` interpolated between Gauss-Newton and
/// diagonally scaled gradient descent. Particularly effective for curve
/// calibration, volatility surface fitting, and parameter estimation.
///
/// # Algorithm
///
/// At each iteration, solves the damped linear least-squares subproblem via
/// Householder QR factorization with column pivoting on the augmented matrix:
/// ```text
/// min_δ || [ J(p); sqrt(λ) · D ] δ - [ -r(p); 0 ] ||_2
///
/// where:
///   J(p) = Jacobian matrix (n_residuals x n_params)
///   r(p) = residual vector (n_residuals)
///   D    = positive diagonal scaling matrix from column norms of J(p)
///   λ    = adaptive damping parameter
///   δ    = candidate parameter update
/// ```
///
/// Both adaptive finite-difference perturbations and diagonal scaling are
/// coordinate-dependent (with a small relative column floor
/// `MARQUARDT_DIAG_FLOOR_REL`), so numerical behavior can vary if parameters
/// are rescaled by many orders of magnitude without normalization.
///
/// - **λ → 0**: Approaches Gauss-Newton steps
/// - **λ → ∞**: Approaches short diagonally scaled steepest-descent steps
///
/// # Damping Parameter Bounds
///
/// The damping parameter λ is bounded between `LAMBDA_MIN` and `LAMBDA_MAX` to
/// ensure numerical stability.
///
/// # Convergence and Termination
///
/// Callers must inspect `LmSolution::stats.termination_reason` rather than
/// assuming `Ok(...)` guarantees a small residual. Depending on the starting
/// point and problem conditioning, `solve_least_squares` and
/// `solve_least_squares_with_jacobian` return diagnostics for
/// `ConvergedResidualNorm`, `StepTooSmall`, `MaxIterations`, or
/// `DampingLimit`.
///
/// # Use Cases
///
/// - SABR volatility surface calibration
/// - Swaption volatility cube fitting
/// - Yield curve bootstrapping
/// - Credit curve calibration
///
/// # References
///
/// - Levenberg, K. (1944). "A Method for the Solution of Certain Non-Linear Problems
///   in Least Squares." *Quarterly of Applied Mathematics*, 2(2), 164-168.
/// - Marquardt, D. W. (1963). "An Algorithm for Least-Squares Estimation of Nonlinear
///   Parameters." *SIAM Journal*, 11(2), 431-441.
#[derive(Clone, Debug, PartialEq)]
pub struct LevenbergMarquardtSolver {
    residual_tolerance: f64,
    step_tolerance: f64,
    max_iterations: usize,
}

/// Initial damping parameter (lambda).
const LM_LAMBDA_INIT: f64 = 1e-3;
/// Factor for adjusting lambda (increase on failure, decrease on success).
const LM_LAMBDA_FACTOR: f64 = 10.0;

#[inline]
fn invalid_lm(reason: impl Into<String>) -> crate::Error {
    crate::Error::Validation(reason.into())
}

fn initial_params(initial: &[f64], n_residuals: usize) -> Result<Vec<f64>> {
    if initial.is_empty() || n_residuals == 0 {
        return Err(invalid_lm(
            "Levenberg-Marquardt requires non-empty parameters and positive residual count",
        ));
    }
    let mut params = Vec::new();
    params
        .try_reserve_exact(initial.len())
        .map_err(|err| invalid_lm(format!("LM initial vector allocation failed: {err}")))?;
    params.extend_from_slice(initial);
    Ok(params)
}

impl LevenbergMarquardtSolver {
    /// Create a validated Levenberg-Marquardt solver with explicit stopping tolerances and step budget.
    ///
    /// # Arguments
    ///
    /// * `residual_tolerance` - Strictly positive finite residual 2-norm convergence target `||r||_2 < residual_tolerance`.
    /// * `step_tolerance` - Strictly positive finite effective step 2-norm threshold (`||p_trial - p||_2 < step_tolerance`).
    /// * `max_iterations` - Maximum number of damped step attempts (`>= 1`).
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Validation`] if either tolerance is non-finite or `<= 0.0`,
    /// or if `max_iterations == 0`.
    pub fn new(
        residual_tolerance: f64,
        step_tolerance: f64,
        max_iterations: usize,
    ) -> Result<Self> {
        if !residual_tolerance.is_finite() || residual_tolerance <= 0.0 {
            return Err(invalid_lm(format!(
                "LM residual_tolerance must be finite and positive, got {residual_tolerance}"
            )));
        }
        if !step_tolerance.is_finite() || step_tolerance <= 0.0 {
            return Err(invalid_lm(format!(
                "LM step_tolerance must be finite and positive, got {step_tolerance}"
            )));
        }
        if max_iterations == 0 {
            return Err(invalid_lm("LM max_iterations must be at least 1"));
        }
        Ok(Self {
            residual_tolerance,
            step_tolerance,
            max_iterations,
        })
    }

    /// Compute Jacobian for a system of residuals into a pre-allocated buffer.
    ///
    /// Writes a flat row-major Jacobian into `out`: `J[i * n_params + j]`.
    fn compute_jacobian_system_into<Res>(
        residuals: &mut Res,
        params: &[f64],
        base_resid: &[f64],
        n_residuals: usize,
        residual_eval_counter: &mut usize,
        scratch: &mut JacobianScratch,
        out: &mut [f64],
    ) -> Result<()>
    where
        Res: FnMut(&[f64], &mut [f64]) -> Result<()>,
    {
        let n_params = params.len();
        // ε^(1/3): optimal base step for central differences, balancing O(h²)
        // truncation against O(ε/h) rounding (Press et al. 2007, §5.7); the
        // per-component step is `h_j = fd_step × max(1, |x_j|)`.
        let fd_step = f64::EPSILON.cbrt();

        scratch.params_plus.copy_from_slice(params);
        scratch.params_minus.copy_from_slice(params);

        for (j, &p_j) in params.iter().enumerate() {
            let h = (p_j.abs() * fd_step).max(fd_step);
            let p_plus = p_j + h;
            let p_minus = p_j - h;
            if !p_plus.is_finite() || !p_minus.is_finite() || !(p_plus > p_j && p_j > p_minus) {
                return Err(invalid_lm(format!(
                    "LM finite-difference parameter probe overflowed or collapsed at coordinate {j}"
                )));
            }

            let step_plus = p_plus - p_j;
            let step_minus = p_j - p_minus;
            let total_span = step_plus + step_minus;
            if !step_plus.is_finite()
                || !step_minus.is_finite()
                || !total_span.is_finite()
                || step_plus <= 0.0
                || step_minus <= 0.0
                || total_span <= 0.0
            {
                return Err(invalid_lm(format!(
                    "LM finite-difference step span is invalid at coordinate {j}"
                )));
            }

            scratch.params_plus[j] = p_plus;
            scratch.r_plus.fill(f64::NAN);
            residuals(&scratch.params_plus, &mut scratch.r_plus)?;
            *residual_eval_counter = residual_eval_counter
                .checked_add(1)
                .ok_or_else(|| invalid_lm("LM residual evaluation counter overflowed usize"))?;
            if let Some((i, &val)) = scratch
                .r_plus
                .iter()
                .enumerate()
                .find(|(_, v)| !v.is_finite())
            {
                return Err(invalid_lm(format!(
                    "LM forward finite-difference residual component {i} for parameter {j} is non-finite or unwritten: {val}"
                )));
            }

            scratch.params_minus[j] = p_minus;
            scratch.r_minus.fill(f64::NAN);
            residuals(&scratch.params_minus, &mut scratch.r_minus)?;
            *residual_eval_counter = residual_eval_counter
                .checked_add(1)
                .ok_or_else(|| invalid_lm("LM residual evaluation counter overflowed usize"))?;
            if let Some((i, &val)) = scratch
                .r_minus
                .iter()
                .enumerate()
                .find(|(_, v)| !v.is_finite())
            {
                return Err(invalid_lm(format!(
                    "LM backward finite-difference residual component {i} for parameter {j} is non-finite or unwritten: {val}"
                )));
            }

            for i in 0..n_residuals {
                let deriv = fornberg_three_point_derivative(
                    scratch.r_minus[i],
                    base_resid[i],
                    scratch.r_plus[i],
                    step_minus,
                    step_plus,
                )
                .map_err(|_| {
                    invalid_lm(format!(
                        "LM finite-difference Jacobian entry ({i}, {j}) is non-finite"
                    ))
                })?;
                out[i * n_params + j] = deriv;
            }
            scratch.params_plus[j] = p_j;
            scratch.params_minus[j] = p_j;
        }
        Ok(())
    }

    /// Precompute Jacobian column norms, residual infinity norm, and the normalized
    /// upper `m x n` block of `ws.aug` once per accepted Jacobian evaluation so
    /// rejected `lambda` retries only overwrite the `n` diagonal damping entries.
    fn prepare_qr_jacobian(
        jacobian: &[f64],
        m: usize,
        n: usize,
        residuals: &[f64],
        ws: &mut QrStepWorkspace,
    ) -> Result<()> {
        if m == 0 || n == 0 {
            ws.c_max = 0.0;
            ws.rhs_scale = 0.0;
            return Ok(());
        }

        let mut c_max = 0.0_f64;
        for (col, slot) in ws.col_norms.iter_mut().enumerate().take(n) {
            let norm = scaled_column_norm(jacobian, m, n, col);
            if !norm.is_finite() {
                return Err(invalid_lm("LM Jacobian column norm is non-finite"));
            }
            *slot = norm;
            c_max = c_max.max(norm);
        }
        ws.c_max = c_max;
        if c_max == 0.0 {
            ws.rhs_scale = 0.0;
            return Ok(());
        }

        let mut rhs_scale = 0.0_f64;
        for &r in residuals {
            if !r.is_finite() {
                return Err(invalid_lm("LM residual vector contains NaN or infinity"));
            }
            rhs_scale = rhs_scale.max(r.abs());
        }
        ws.rhs_scale = rhs_scale;
        if rhs_scale == 0.0 {
            return Ok(());
        }

        ws.aug.fill(0.0);
        for row in 0..m {
            let row_off = row * n;
            for col in 0..n {
                ws.aug[(row, col)] = jacobian[row_off + col] / c_max;
            }
        }
        Ok(())
    }

    /// Solve the damped least-squares step `min_δ ||[J; √λ·D] δ - [-r; 0]||_2`
    /// using column-pivoted Householder QR (`nalgebra::ColPivQR`).
    ///
    /// Solves directly at condition number `κ(J)` without forming `JᵀJ` (which
    /// squares the condition number to `κ(J)²`). Uses the normalized upper
    /// `m x n` Jacobian block and scaling metadata populated by
    /// `prepare_qr_jacobian`.
    fn solve_qr_step_into(
        m: usize,
        n: usize,
        residuals: &[f64],
        lambda: f64,
        ws: &mut QrStepWorkspace,
    ) -> Result<()> {
        let c_max = ws.c_max;
        let rhs_scale = ws.rhs_scale;
        if m == 0 || n == 0 || c_max == 0.0 || rhs_scale == 0.0 {
            ws.step.fill(0.0);
            return Ok(());
        }

        // Preserve Marquardt's diagonal metric `d_j = max(||J_{:,j}||_2, floor)`
        // without squaring column norms (`floor = C` when `m < n`, else `1e-6 * C`).
        let floor_rel = if m < n {
            1.0
        } else {
            MARQUARDT_DIAG_FLOOR_REL.sqrt()
        };
        let sqrt_lambda = lambda.sqrt();
        if !sqrt_lambda.is_finite() || sqrt_lambda <= 0.0 {
            return Err(invalid_lm(
                "LM damping parameter is non-finite or non-positive",
            ));
        }

        for col in 0..n {
            let d_hat = (ws.col_norms[col] / c_max).max(floor_rel);
            let reg = sqrt_lambda * d_hat;
            if !reg.is_finite() || reg <= 0.0 {
                return Err(crate::Error::Validation(
                    "LM damping regularization underflowed or overflowed".to_string(),
                ));
            }
            ws.aug[(m + col, col)] = reg;
        }

        for (row, &resid) in residuals.iter().enumerate().take(m) {
            ws.rhs[row] = -resid / rhs_scale;
        }
        for row in m..(m + n) {
            ws.rhs[row] = 0.0;
        }

        let qr = ws.aug.clone().col_piv_qr();
        qr.q_tr_mul(&mut ws.rhs);
        let r_mat = qr.r();

        for k in (0..n).rev() {
            let diag = r_mat[(k, k)];
            if !diag.is_finite() || diag == 0.0 {
                return Err(crate::Error::Validation(
                    "LM QR triangular factor has a zero or non-finite pivot".to_string(),
                ));
            }
            let mut sum = ws.rhs[k];
            for col in (k + 1)..n {
                sum -= r_mat[(k, col)] * ws.y[col];
            }
            let val = sum / diag;
            if !val.is_finite() {
                return Err(crate::Error::Validation(
                    "LM QR back-substitution overflowed finite f64 range".to_string(),
                ));
            }
            ws.y[k] = val;
        }

        qr.p().inv_permute_rows(&mut ws.y);

        let ratio = rhs_scale / c_max;
        for j in 0..n {
            let step_j = if ratio.is_finite() && ratio != 0.0 {
                ws.y[j] * ratio
            } else {
                (ws.y[j] * rhs_scale) / c_max
            };
            if !step_j.is_finite() {
                return Err(crate::Error::Validation(
                    "LM parameter step overflowed finite f64 range".to_string(),
                ));
            }
            ws.step[j] = step_j;
        }

        Ok(())
    }

    fn solve_lm_core_with_stats<Res, Jac>(
        &self,
        mut params: Vec<f64>,
        mut residuals_func: Res,
        mut jacobian_func: Jac,
        n_residuals: usize,
        numerical_jacobian: bool,
    ) -> Result<LmSolution>
    where
        Res: FnMut(&[f64], &mut [f64]) -> Result<()>,
        Jac: FnMut(&mut Res, &[f64], &[f64], &mut usize, &mut [f64]) -> Result<()>,
    {
        if let Some((idx, &val)) = params.iter().enumerate().find(|(_, v)| !v.is_finite()) {
            return Err(invalid_lm(format!(
                "Levenberg-Marquardt initial parameter {idx} must be finite, got {val}"
            )));
        }

        let n_params = params.len();
        let jac_len = n_residuals
            .checked_mul(n_params)
            .ok_or_else(|| invalid_lm("Levenberg-Marquardt Jacobian dimensions overflow usize"))?;
        let worst_case_resids = if numerical_jacobian {
            2usize
                .checked_mul(n_params)
                .and_then(|probes| probes.checked_add(1))
                .and_then(|per_attempt| self.max_iterations.checked_mul(per_attempt))
                .and_then(|total| total.checked_add(1))
        } else {
            self.max_iterations.checked_add(1)
        };
        if worst_case_resids.is_none() {
            return Err(invalid_lm(
                "Levenberg-Marquardt work-count bound overflows usize",
            ));
        }

        let mut qr_ws = QrStepWorkspace::try_new(n_residuals, n_params)?;
        let mut resid_vec = try_vec_filled(n_residuals, f64::NAN)?;
        let mut new_resid = try_vec_filled(n_residuals, f64::NAN)?;
        let mut new_params = try_vec_filled(n_params, 0.0)?;
        let mut step_diff = try_vec_filled(n_params, 0.0)?;
        let mut jacobian = try_vec_filled(jac_len, f64::NAN)?;

        let mut lambda = LM_LAMBDA_INIT;

        residuals_func(&params, &mut resid_vec)?;
        if let Some((idx, &val)) = resid_vec.iter().enumerate().find(|(_, v)| !v.is_finite()) {
            return Err(invalid_lm(format!(
                "LM initial residual component {idx} is non-finite or unwritten: {val}"
            )));
        }
        let mut resid_norm = scaled_norm(&resid_vec);
        if !resid_norm.is_finite() {
            return Err(invalid_lm("LM initial residual norm overflowed finite f64"));
        }
        let mut residual_evals = 1usize;
        let mut jacobian_evals = 0usize;
        let mut iterations = 0usize;
        let mut accepted_steps = 0usize;
        let mut last_step_norm = None;
        let mut last_lambda = None;

        tracing::debug!(
            n_params,
            n_residuals,
            initial_resid_norm = resid_norm,
            max_iter = self.max_iterations,
            "lm: start"
        );

        let mut jacobian_valid = false;
        let reason = loop {
            // An accepted step can satisfy the tolerance on the final attempt.
            if resid_norm < self.residual_tolerance {
                break LmTerminationReason::ConvergedResidualNorm;
            }
            if iterations == self.max_iterations {
                break LmTerminationReason::MaxIterations;
            }

            if !jacobian_valid {
                jacobian_evals += 1;
                jacobian.fill(f64::NAN);
                jacobian_func(
                    &mut residuals_func,
                    &params,
                    &resid_vec,
                    &mut residual_evals,
                    &mut jacobian,
                )?;
                if let Some((idx, &val)) = jacobian.iter().enumerate().find(|(_, v)| !v.is_finite())
                {
                    let row = idx / n_params;
                    let col = idx % n_params;
                    return Err(invalid_lm(format!(
                        "LM Jacobian entry ({row}, {col}) is non-finite or unwritten: {val}"
                    )));
                }
                Self::prepare_qr_jacobian(
                    &jacobian,
                    n_residuals,
                    n_params,
                    &resid_vec,
                    &mut qr_ws,
                )?;
                jacobian_valid = true;
            }

            Self::solve_qr_step_into(n_residuals, n_params, &resid_vec, lambda, &mut qr_ws)?;

            new_params.copy_from_slice(&params);
            for (i, &s) in qr_ws.step.iter().enumerate() {
                let candidate = new_params[i] + s;
                if !candidate.is_finite() {
                    return Err(invalid_lm(format!(
                        "LM candidate parameter {i} overflowed finite f64 range"
                    )));
                }
                new_params[i] = candidate;
                step_diff[i] = candidate - params[i];
            }

            let effective_step_norm = scaled_norm(&step_diff);
            if !effective_step_norm.is_finite() {
                return Err(invalid_lm("LM step norm overflowed finite f64 range"));
            }
            iterations += 1;
            last_step_norm = Some(effective_step_norm);
            last_lambda = Some(lambda);

            if effective_step_norm < self.step_tolerance {
                break LmTerminationReason::StepTooSmall;
            }

            new_resid.fill(f64::NAN);
            residuals_func(&new_params, &mut new_resid)?;
            residual_evals += 1;
            if let Some((idx, &val)) = new_resid.iter().enumerate().find(|(_, v)| !v.is_finite()) {
                return Err(invalid_lm(format!(
                    "LM trial residual component {idx} is non-finite or unwritten: {val}"
                )));
            }
            let new_norm = scaled_norm(&new_resid);
            if !new_norm.is_finite() {
                return Err(invalid_lm("LM trial residual norm overflowed finite f64"));
            }

            if new_norm < resid_norm {
                params.copy_from_slice(&new_params);
                resid_vec.copy_from_slice(&new_resid);
                resid_norm = new_norm;
                accepted_steps += 1;
                jacobian_valid = false;
                lambda = (lambda / LM_LAMBDA_FACTOR).max(LAMBDA_MIN);
            } else if lambda >= LAMBDA_MAX {
                break LmTerminationReason::DampingLimit;
            } else {
                lambda = (lambda * LM_LAMBDA_FACTOR).min(LAMBDA_MAX);
            }
        };

        match reason {
            LmTerminationReason::ConvergedResidualNorm if iterations == 0 => {
                tracing::debug!(iterations, resid_norm, ?reason, "lm: converged initially");
            }
            LmTerminationReason::ConvergedResidualNorm => {
                tracing::debug!(
                    iterations,
                    accepted_steps,
                    resid_norm,
                    ?reason,
                    "lm: converged"
                );
            }
            LmTerminationReason::MaxIterations => tracing::debug!(
                algorithm = "levenberg_marquardt",
                iterations,
                accepted_steps,
                max_iterations = self.max_iterations,
                final_residual_norm = resid_norm,
                ?last_step_norm,
                ?last_lambda,
                n_params,
                n_residuals,
                category = "max_iterations_exceeded",
                "lm: reached attempt budget without residual convergence"
            ),
            LmTerminationReason::StepTooSmall | LmTerminationReason::DampingLimit => {}
        }
        Ok(LmSolution {
            params,
            stats: LmStats {
                iterations,
                accepted_steps,
                residual_evals,
                jacobian_evals,
                termination_reason: reason,
                final_residual_norm: resid_norm,
                last_step_norm,
                last_lambda,
            },
        })
    }

    /// Minimize `||r(x)||_2` via damped least squares using checked 3-point finite-difference Jacobians.
    ///
    /// Returns [`LmSolution`] carrying [`LmTerminationReason`] separately from consumer acceptance;
    /// callers should inspect `solution.stats.termination_reason` and any domain/repricing error
    /// gates before accepting parameters.
    ///
    /// # Arguments
    ///
    /// * `residuals` - Fallible callback populating `n_residuals` finite slots for a parameter slice.
    /// * `initial` - Non-empty finite initial parameter slice.
    /// * `n_residuals` - Positive number of residual terms written by `residuals`.
    ///
    /// # Errors
    ///
    /// Propagates the first callback error unchanged, or returns [`crate::Error::Validation`] if
    /// dimensions/counts overflow, buffers fail to reserve, any callback leaves slots non-finite/unwritten,
    /// finite-difference probes collapse/overflow, or QR/candidate arithmetic fails.
    pub fn solve_least_squares<Res>(
        &self,
        residuals: Res,
        initial: &[f64],
        n_residuals: usize,
    ) -> Result<LmSolution>
    where
        Res: FnMut(&[f64], &mut [f64]) -> Result<()>,
    {
        let params = initial_params(initial, n_residuals)?;
        let mut jac_scratch = JacobianScratch::try_new(params.len(), n_residuals)?;
        let jacobian_func = |res_fn: &mut Res,
                             p: &[f64],
                             base_r: &[f64],
                             eval_counter: &mut usize,
                             out: &mut [f64]| {
            Self::compute_jacobian_system_into(
                res_fn,
                p,
                base_r,
                n_residuals,
                eval_counter,
                &mut jac_scratch,
                out,
            )
        };

        self.solve_lm_core_with_stats(params, residuals, jacobian_func, n_residuals, true)
    }

    /// Minimize `||r(x)||_2` via damped least squares with a caller-supplied flat row-major Jacobian.
    ///
    /// Returns [`LmSolution`] carrying [`LmTerminationReason`] separately from consumer acceptance;
    /// callers should inspect `solution.stats.termination_reason` and any domain/repricing error
    /// gates before accepting parameters.
    ///
    /// # Arguments
    ///
    /// * `residuals` - Fallible callback populating `n_residuals` finite slots for a parameter slice.
    /// * `jacobian` - Fallible callback populating `n_residuals * initial.len()` flat row-major slots
    ///   `J[i * n_params + j] = dr_i / dp_j`.
    /// * `initial` - Non-empty finite initial parameter slice.
    /// * `n_residuals` - Positive number of residual terms written by `residuals`.
    ///
    /// # Errors
    ///
    /// Propagates the first residual or Jacobian callback error unchanged, or returns
    /// [`crate::Error::Validation`] if dimensions/counts overflow, buffers fail to reserve,
    /// any callback leaves slots non-finite/unwritten, or QR/candidate arithmetic fails.
    pub fn solve_least_squares_with_jacobian<Res, Jac>(
        &self,
        residuals: Res,
        mut jacobian: Jac,
        initial: &[f64],
        n_residuals: usize,
    ) -> Result<LmSolution>
    where
        Res: FnMut(&[f64], &mut [f64]) -> Result<()>,
        Jac: FnMut(&[f64], &mut [f64]) -> Result<()>,
    {
        let params = initial_params(initial, n_residuals)?;
        let jacobian_func = |_res_fn: &mut Res,
                             p: &[f64],
                             _base_r: &[f64],
                             _eval_counter: &mut usize,
                             out: &mut [f64]| { jacobian(p, out) };

        self.solve_lm_core_with_stats(params, residuals, jacobian_func, n_residuals, false)
    }
}

#[cfg(test)]
#[path = "tests/solver_multi.rs"]
mod tests;
