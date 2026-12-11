//! Top-level 1D PDE solver with builder pattern.
//!
//! Combines a [`Grid1D`], a [`ThetaStepper`], and an optional [`EarlyExercise`]
//! to solve a backward PDE from terminal condition to `t = 0`. Returns a
//! [`PdeSolution`] with the solution values, interpolation, and finite-difference
//! Greeks (delta, gamma) read directly from the grid.

use super::boundary::BoundaryCondition;
use super::exercise::{EarlyExercise, ExerciseType, PenaltyScratch};
use super::grid::{Grid1D, find_nearest};
use super::operator::{ThomasFactor, TridiagOperator};
use super::problem::PdeProblem1D;
use super::stepper::{ThetaStepper, sqrt_graded_time_levels};
use finstack_quant_core::{Error, Result};

/// Maximum number of pre-factored `alpha.to_bits()` entries cached during a
/// single time-homogeneous 1D solve in [`Solver1D::march_theta`].
const MAX_FACTOR1D_SLOTS: usize = 6;

/// Builder for constructing a [`Solver1D`] with a fluent API.
///
/// # Examples
///
/// ```
/// use finstack_quant_models::pde::{Grid1D, Solver1D};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let solver = Solver1D::builder()
///     .grid(Grid1D::sinh_concentrated(-5.0, 5.0, 200, 0.0, 0.1)?)
///     .crank_nicolson(100)
///     .build()?;
/// # Ok(())
/// # }
/// ```
pub struct Solver1DBuilder {
    /// Spatial grid.
    grid: Option<Grid1D>,
    /// Time stepper.
    stepper: Option<ThetaStepper>,
    /// Optional early exercise constraint.
    exercise: Option<EarlyExercise>,
}

impl Solver1DBuilder {
    /// Set the spatial grid.
    pub fn grid(mut self, grid: Grid1D) -> Self {
        self.grid = Some(grid);
        self
    }

    /// Use Crank-Nicolson time stepping with `n_steps` steps.
    pub fn crank_nicolson(mut self, n_steps: usize) -> Self {
        self.stepper = Some(ThetaStepper::crank_nicolson(n_steps));
        self
    }

    /// Use fully implicit time stepping with `n_steps` steps.
    pub fn implicit(mut self, n_steps: usize) -> Self {
        self.stepper = Some(ThetaStepper::implicit(n_steps));
        self
    }

    /// Use Rannacher smoothing: `implicit_steps` implicit steps at start, then CN.
    pub fn rannacher(mut self, implicit_steps: usize, n_steps: usize) -> Self {
        self.stepper = Some(ThetaStepper::rannacher(implicit_steps, n_steps));
        self
    }

    /// Add American early exercise constraint with the given payoff values
    /// at interior grid nodes.
    ///
    /// An American solve marches variable-step BDF2 with the exercise penalty
    /// inside every implicit solve, on time levels equally spaced in the
    /// square root of time to maturity; it is second order in time. It takes
    /// only the step count from the configured stepper, not its theta.
    ///
    /// # Arguments
    ///
    /// * `payoff_values` - Exercise value at each interior grid node, in the
    ///   solution's units; length must equal the grid's interior node count.
    pub fn american(mut self, payoff_values: Vec<f64>) -> Self {
        self.exercise = Some(EarlyExercise::american(payoff_values));
        self
    }

    /// Add a Bermudan constraint; `solve` rejects dates outside its time grid.
    ///
    /// # Arguments
    ///
    /// * `payoff_values` - Intrinsic values at each interior spatial grid node.
    /// * `exercise_times` - Finite year fractions in `[0, maturity]` that must
    ///   coincide with the configured solver's time levels.
    pub fn bermudan(mut self, payoff_values: Vec<f64>, exercise_times: Vec<f64>) -> Self {
        self.exercise = Some(EarlyExercise::bermudan(payoff_values, exercise_times));
        self
    }

    /// Build the solver. Returns an error if grid or stepper is missing.
    pub fn build(self) -> Result<Solver1D> {
        let grid = self
            .grid
            .ok_or_else(|| Error::Validation("PDE solver requires a spatial grid".into()))?;
        let stepper = self
            .stepper
            .ok_or_else(|| Error::Validation("PDE solver requires a time stepper".into()))?;
        if let Some(exercise) = &self.exercise {
            exercise.validate(grid.n_interior())?;
        }
        Ok(Solver1D {
            grid,
            stepper,
            exercise: self.exercise,
        })
    }
}

/// One-dimensional PDE solver using finite differences.
///
/// Solves the backward PDE from `t = T` (terminal condition) to `t = 0`
/// using the configured grid, time stepper, and optional exercise constraint.
pub struct Solver1D {
    /// Spatial grid.
    grid: Grid1D,
    /// Time-stepping scheme.
    stepper: ThetaStepper,
    /// Optional American/Bermudan exercise.
    exercise: Option<EarlyExercise>,
}

impl Solver1D {
    /// Create a solver builder.
    #[must_use]
    pub fn builder() -> Solver1DBuilder {
        Solver1DBuilder {
            grid: None,
            stepper: None,
            exercise: None,
        }
    }

    /// Solve the PDE problem and return the solution at `t = 0`.
    ///
    /// # Arguments
    ///
    /// * `problem` - PDE coefficients, terminal payoff and boundary conditions
    ///   evaluated on this solver's spatial and time grids.
    /// * `maturity` - Strictly positive finite time to maturity in years.
    ///
    /// # Errors
    ///
    /// - [`Error::Validation`] if `maturity <= 0`, the stepper has zero time
    ///   steps, a `Degenerate` boundary is supplied on a 1D edge, a Bermudan
    ///   exercise time is invalid or unaligned, or a step width is non-positive.
    /// - [`Error::Internal`] if a tridiagonal solve encounters a degenerate pivot.
    pub fn solve<P: PdeProblem1D + ?Sized>(
        &self,
        problem: &P,
        maturity: f64,
    ) -> Result<PdeSolution> {
        if !maturity.is_finite() || maturity <= 0.0 {
            return Err(Error::Validation(format!(
                "PDE solve requires a strictly positive maturity, got {maturity:e}"
            )));
        }
        let n_steps = self.stepper.n_steps();
        if n_steps == 0 {
            return Err(Error::Validation(
                "PDE solve requires at least one time step, got n_steps = 0".into(),
            ));
        }

        // American exercise grades the steps toward expiry, where the exercise
        // boundary moves fastest; every other solve keeps equal steps, which
        // Bermudan dates must align with.
        let levels = if self
            .exercise
            .as_ref()
            .is_some_and(EarlyExercise::is_american)
        {
            sqrt_graded_time_levels(maturity, n_steps)
        } else {
            self.stepper.time_levels(maturity)
        };
        for &t in &levels {
            for (edge, bc) in [
                ("lower", problem.lower_boundary(t)),
                ("upper", problem.upper_boundary(t)),
            ] {
                if matches!(bc, BoundaryCondition::Degenerate) {
                    return Err(Error::Validation(format!(
                        "degenerate boundary condition rejected on the {edge} edge: \
                         the 1D solver does not solve edge nodes"
                    )));
                }
            }
        }

        let mut u: Vec<f64> = self.grid.points()[1..self.grid.n() - 1]
            .iter()
            .map(|&x| problem.terminal_condition(x))
            .collect();

        if let Some(EarlyExercise {
            exercise_type: ExerciseType::Bermudan { exercise_times },
            ..
        }) = &self.exercise
        {
            for &time in exercise_times {
                if !time.is_finite()
                    || time < 0.0
                    || time > maturity
                    || !levels.iter().any(|&level| (level - time).abs() < 1e-10)
                {
                    return Err(Error::Validation(format!(
                        "Bermudan exercise time {time} must be finite, within maturity, \
                         and aligned with the PDE time grid"
                    )));
                }
            }
        }

        let exercise_boundary = match self.exercise.as_ref().filter(|e| e.is_american()) {
            Some(exercise) => self.march_american(problem, exercise, &levels, &mut u)?,
            None => self.march_theta(problem, &levels, &mut u)?,
        };

        let mut values = Vec::with_capacity(self.grid.n());
        let bc_lower = problem.lower_boundary(0.0);
        let bc_upper = problem.upper_boundary(0.0);

        let last = u.len() - 1;
        values.push(boundary_value(bc_lower, &self.grid, true, |k| u[k]));
        values.extend_from_slice(&u);
        values.push(boundary_value(bc_upper, &self.grid, false, |k| u[last - k]));

        let exercise_boundary_out = if exercise_boundary.is_empty() {
            None
        } else {
            Some(exercise_boundary)
        };

        Ok(PdeSolution {
            grid: self.grid.clone(),
            values,
            exercise_boundary: exercise_boundary_out,
            n_time_steps: n_steps,
        })
    }

    /// March with the configured theta stepper, projecting onto the payoff on
    /// each Bermudan exercise date. Returns the recorded exercise boundary.
    fn march_theta<P: PdeProblem1D + ?Sized>(
        &self,
        problem: &P,
        levels: &[f64],
        u: &mut [f64],
    ) -> Result<Vec<(f64, f64)>> {
        let mut exercise_boundary = Vec::new();
        let n = u.len();
        let mut rhs = vec![0.0; n];
        let grid_pts = self.grid.points();

        if problem.is_time_homogeneous() {
            let mut cached_op = TridiagOperator::assemble(problem, &self.grid, levels[0]);
            let mut factor_cache: Vec<ThomasFactor> = Vec::with_capacity(MAX_FACTOR1D_SLOTS);
            let mut next_evict = 0_usize;

            for (i, pair) in levels.windows(2).enumerate() {
                let (t_from, t_to) = (pair[0], pair[1]);
                let dt = t_from - t_to;
                let theta = self.stepper.theta_at(i);
                if !dt.is_finite() || dt <= 0.0 || !theta.is_finite() {
                    return Err(Error::Validation(format!(
                        "invalid time step: dt = {dt:e} must be strictly positive (t_from={t_from:e}, t_to={t_to:e})"
                    )));
                }

                let beta = (1.0 - theta) * dt;
                let alpha = theta * dt;
                if beta != 0.0 {
                    cached_op.set_boundary_rhs(
                        problem.lower_boundary(t_from),
                        problem.upper_boundary(t_from),
                    );
                    cached_op.apply_explicit_into(beta, u, &mut rhs);
                } else {
                    for (dst, &src) in rhs.iter_mut().zip(u.iter()) {
                        *dst = src + 0.0;
                    }
                }

                cached_op
                    .set_boundary_rhs(problem.lower_boundary(t_to), problem.upper_boundary(t_to));
                cached_op.add_implicit_corrections(alpha, &mut rhs);

                let alpha_bits = alpha.to_bits();
                if let Some(pos) = factor_cache
                    .iter()
                    .position(|f| f.alpha_bits() == alpha_bits)
                {
                    factor_cache[pos].solve_into(&rhs, u);
                } else {
                    let factor = ThomasFactor::factor(&cached_op, alpha)?;
                    factor.solve_into(&rhs, u);
                    if factor_cache.len() < MAX_FACTOR1D_SLOTS {
                        factor_cache.push(factor);
                    } else {
                        factor_cache[next_evict] = factor;
                        next_evict = (next_evict + 1) % MAX_FACTOR1D_SLOTS;
                    }
                }

                if let Some(exercise) = &self.exercise
                    && exercise.is_exercise_time(t_to)
                {
                    exercise.project(u)?;
                    exercise.record_boundaries(u, grid_pts, t_to, &mut exercise_boundary);
                }
            }
        } else {
            let mut op_from = TridiagOperator::empty();
            let mut op_to = TridiagOperator::empty();
            let mut op_from_time_bits: Option<u64> = None;
            let mut thomas_scratch = vec![0.0; n];

            for (i, pair) in levels.windows(2).enumerate() {
                let (t_from, t_to) = (pair[0], pair[1]);
                let dt = t_from - t_to;
                let theta = self.stepper.theta_at(i);
                if !dt.is_finite() || dt <= 0.0 || !theta.is_finite() {
                    return Err(Error::Validation(format!(
                        "invalid time step: dt = {dt:e} must be strictly positive (t_from={t_from:e}, t_to={t_to:e})"
                    )));
                }

                let beta = (1.0 - theta) * dt;
                let alpha = theta * dt;
                if beta == 0.0 {
                    for (dst, &src) in rhs.iter_mut().zip(u.iter()) {
                        *dst = src + 0.0;
                    }
                } else {
                    if op_from_time_bits != Some(t_from.to_bits()) {
                        op_from.assemble_into(problem, &self.grid, t_from);
                    }
                    op_from.apply_explicit_into(beta, u, &mut rhs);
                }

                op_to.assemble_into(problem, &self.grid, t_to);
                op_to.add_implicit_corrections(alpha, &mut rhs);
                op_to.solve_thomas_into(alpha, &rhs, u, &mut thomas_scratch)?;
                std::mem::swap(&mut op_from, &mut op_to);
                op_from_time_bits = Some(t_to.to_bits());

                if let Some(exercise) = &self.exercise
                    && exercise.is_exercise_time(t_to)
                {
                    exercise.project(u)?;
                    exercise.record_boundaries(u, grid_pts, t_to, &mut exercise_boundary);
                }
            }
        }
        Ok(exercise_boundary)
    }

    /// March an American solve: variable-step BDF2 with the exercise penalty
    /// inside every implicit solve, started by one implicit Euler step.
    fn march_american<P: PdeProblem1D + ?Sized>(
        &self,
        problem: &P,
        exercise: &EarlyExercise,
        levels: &[f64],
        u: &mut [f64],
    ) -> Result<Vec<(f64, f64)>> {
        let n = u.len();
        exercise.validate(n)?;
        if let Some(index) = u.iter().position(|value| !value.is_finite()) {
            return Err(Error::Validation(format!(
                "non-finite exercise continuation at interior node {index}"
            )));
        }

        let mut exercise_boundary = Vec::new();
        let homogeneous = problem.is_time_homogeneous();
        let mut op = if homogeneous {
            TridiagOperator::assemble(problem, &self.grid, levels[0])
        } else {
            TridiagOperator::empty()
        };
        let mut rhs = vec![0.0; n];
        let mut older = vec![0.0; n];
        let mut scratch = PenaltyScratch::new(n);
        let mut previous_step: Option<f64> = None;
        let grid_pts = self.grid.points();

        for pair in levels.windows(2) {
            let (t_from, t_to) = (pair[0], pair[1]);
            let step = t_from - t_to;
            if !step.is_finite() || step <= 0.0 {
                return Err(Error::Validation(format!(
                    "invalid time step: dt = {step:e} must be strictly positive (t_from={t_from:e}, t_to={t_to:e})"
                )));
            }

            let alpha = match previous_step {
                None => {
                    rhs.copy_from_slice(u);
                    step
                }
                Some(prev_step) => {
                    let w = step / prev_step;
                    let inv_one_plus_w = 1.0 / (1.0 + w);
                    let c0 = (1.0 + 2.0 * w) * inv_one_plus_w;
                    let older_weight = w * w * inv_one_plus_w;
                    let inv_c0 = 1.0 / c0;
                    let w_now = (1.0 + w) * inv_c0;
                    let w_older = older_weight * inv_c0;
                    for ((dst, &now), &before) in rhs.iter_mut().zip(u.iter()).zip(older.iter()) {
                        *dst = w_now * now - w_older * before;
                    }
                    step * inv_c0
                }
            };

            if homogeneous {
                op.set_boundary_rhs(problem.lower_boundary(t_to), problem.upper_boundary(t_to));
            } else {
                op.assemble_into(problem, &self.grid, t_to);
            }

            op.add_implicit_corrections(alpha, &mut rhs);
            older.copy_from_slice(u);
            exercise.penalized_solve_with_scratch(&op, alpha, &rhs, u, &mut scratch)?;
            previous_step = Some(step);
            exercise.record_boundaries(u, grid_pts, t_to, &mut exercise_boundary);
        }
        Ok(exercise_boundary)
    }
}

/// Reconstruct a boundary-node value from a boundary condition and the
/// interior solution along one grid line.
///
/// For Dirichlet, returns the fixed value. For Neumann, extrapolates one-sided
/// using the derivative value. For Linear / LinearInExp, continues the
/// interior slope over the boundary-cell width. `interior(k)` returns the
/// `k`-th interior value counted inward from the boundary (`0` is adjacent to
/// it); it is only called with `k = 1` when the line has at least two
/// interior nodes. Shared by the 1D solver and the 2D `fill_boundaries` so the
/// reconstruction cannot drift from the operator's boundary elimination.
pub(super) fn boundary_value(
    bc: BoundaryCondition,
    grid: &Grid1D,
    is_lower: bool,
    interior: impl Fn(usize) -> f64,
) -> f64 {
    match bc {
        BoundaryCondition::Dirichlet(g) => g,
        BoundaryCondition::Neumann(g) => {
            if is_lower {
                let h = grid.h_left(1);
                interior(0) - h * g
            } else {
                let h = grid.h_right(grid.n() - 2);
                interior(0) + h * g
            }
        }
        BoundaryCondition::Linear | BoundaryCondition::LinearInExp => {
            let u1 = interior(0);
            if grid.n_interior() < 2 {
                return u1;
            }
            let u2 = interior(1);
            let ratio = if is_lower {
                bc.extrapolation_ratio(grid.h_left(1), grid.h_right(1), true)
            } else {
                let last = grid.n() - 2;
                bc.extrapolation_ratio(grid.h_right(last), grid.h_left(last), false)
            };
            u1 + ratio * (u1 - u2)
        }
        // A degenerate edge is solved with the interior and has no value to
        // reconstruct; the solvers never ask for one.
        BoundaryCondition::Degenerate => f64::NAN,
    }
}

/// Solution of a 1D PDE at `t = 0`.
///
/// Contains the full solution vector (including boundaries), the spatial grid,
/// and methods for interpolation and finite-difference Greeks.
#[derive(Debug, Clone)]
pub struct PdeSolution {
    /// Spatial grid used for the solve.
    pub grid: Grid1D,
    /// Solution values at `t = 0` at every grid node (including boundaries).
    pub values: Vec<f64>,
    /// Exercise/continuation transitions `(time, grid_coordinate)` in backward
    /// time order, with multiple entries per time when there are multiple
    /// exercise regions. Coordinates are in the grid's units (for a log-spot
    /// grid, exponentiate to obtain spot). Each coordinate is the higher node
    /// of the adjacent pair crossing the boundary. `None` means no interior
    /// transition was present, including fully exercised/continuing grids.
    pub exercise_boundary: Option<Vec<(f64, f64)>>,
    /// Number of time steps used.
    pub n_time_steps: usize,
}

impl PdeSolution {
    /// Interpolate the solution at an arbitrary point `x`.
    ///
    /// Uses linear interpolation between grid nodes.
    pub fn interpolate(&self, x: f64) -> f64 {
        self.grid.interpolate(&self.values, x)
    }

    /// Compute delta (first derivative) at point `x` via finite differences.
    ///
    /// The stencil is centred on the grid node *nearest* `x` rather than on
    /// the left node of the containing interval: a left-anchored forward
    /// difference evaluates the slope at the cell midpoint, which on a
    /// strike-concentrated grid can sit up to a full grid cell away from `x`
    /// and misstates a fast-varying delta. At an interior nearest node the
    /// second-order non-uniform central stencil is used; at the first/last
    /// node a one-sided difference is used.
    pub fn delta(&self, x: f64) -> f64 {
        delta_1d(self.grid.points(), x, |i| self.values[i])
    }

    /// Compute gamma (second derivative) at point `x` via finite differences.
    ///
    /// Uses the three-point non-uniform second-derivative stencil centred on
    /// the grid node *nearest* `x`. Centring on the nearest node (rather than
    /// on the left node of the containing interval) keeps the stencil within
    /// half a grid cell of `x`; a left-anchored stencil can sit a full cell
    /// away and misstate a peaked gamma on a strike-concentrated grid.
    pub fn gamma(&self, x: f64) -> f64 {
        gamma_1d(self.grid.points(), x, |i| self.values[i])
    }
}

/// First-derivative finite-difference stencil centred on the node nearest `x`.
pub(super) fn delta_1d(pts: &[f64], x: f64, value_at: impl Fn(usize) -> f64) -> f64 {
    let n = pts.len();
    if n < 2 {
        return 0.0;
    }

    let i = find_nearest(pts, x);
    if i == 0 {
        let h = pts[1] - pts[0];
        if h.abs() < 1e-30 {
            return 0.0;
        }
        (value_at(1) - value_at(0)) / h
    } else if i >= n - 1 {
        let h = pts[n - 1] - pts[n - 2];
        if h.abs() < 1e-30 {
            return 0.0;
        }
        (value_at(n - 1) - value_at(n - 2)) / h
    } else {
        let h_m = pts[i] - pts[i - 1];
        let h_p = pts[i + 1] - pts[i];
        let h_sum = h_m + h_p;
        if h_m.abs() < 1e-30 || h_p.abs() < 1e-30 {
            return 0.0;
        }
        -h_p / (h_m * h_sum) * value_at(i - 1)
            + (h_p - h_m) / (h_m * h_p) * value_at(i)
            + h_m / (h_p * h_sum) * value_at(i + 1)
    }
}

/// Second-derivative finite-difference stencil centred on the interior node nearest `x`.
pub(super) fn gamma_1d(pts: &[f64], x: f64, value_at: impl Fn(usize) -> f64) -> f64 {
    let n = pts.len();
    if n < 3 {
        return 0.0;
    }

    let i = find_nearest(pts, x).clamp(1, n - 2);
    let h_m = pts[i] - pts[i - 1];
    let h_p = pts[i + 1] - pts[i];
    let h_sum = h_m + h_p;
    if h_sum.abs() < 1e-30 {
        return 0.0;
    }

    2.0 * (value_at(i + 1) / h_p - value_at(i) * (1.0 / h_m + 1.0 / h_p) + value_at(i - 1) / h_m)
        / h_sum
}

#[cfg(test)]
mod tests {
    use super::super::boundary::BoundaryCondition;
    use super::super::problem::PdeProblem1D;
    use super::*;

    /// Exact bit patterns of European Black-Scholes solves, captured before
    /// the `TimeStepper` trait was replaced by the concrete `ThetaStepper`.
    /// macOS and the Linux libm on GitHub Actions each have one pattern.
    /// Early exercise left the pin when American solves moved to BDF2 with an
    /// implicit penalty; `american_put_converges_at_second_order` checks them
    /// against a converged reference instead.
    #[rustfmt::skip]
    const STEPPER_PIN: &[u64] = &[
        0x3ff6366c68d18b32, 0x40214f8aac72c01d, 0x403b59e51713de88, 0x404c81aa0e56efa0,
        0x3ff6368a75152363, 0x40214f6d22c78c23, 0x403b59e36da8294e, 0x404c81a4a17ba778,
        0x3ff6364e6aeb48be, 0x40214fa833a2fb3e, 0x403b59e6c14e546a, 0x404c81af7aea61f0,
        0x3ff63c7044a0ef64, 0x402149d7a22afdd8, 0x403b599778831b07, 0x404c809eec0d86f8,
        0x4032dfb90db5bc62, 0x401aed9809ee3a5c, 0x3ff2a510a996730b, 0xc0442c8c73d28360,
        0x4032dfbc0823a8f8, 0x401aed60e80f2e7f, 0x3ff2a5038ed17b84, 0xc0442c922a2b58e0,
        0x4032dfb6142da772, 0x401aedcf26d76b42, 0x3ff2a51dd148423a, 0xc0442c86bdc1835c,
        0x4032e04f34f7e9a7, 0x401ae2f32d9ff928, 0x3ff2a2cb7e7d85fb, 0xc0442da5a7216e60,
    ];

    /// Linux libm (GitHub Actions) twin of `STEPPER_PIN`.
    #[rustfmt::skip]
    const LINUX_STEPPER_PIN: &[u64] = &[
        0x3ff6366c68d18b48, 0x40214f8aac72c029, 0x403b59e51713de90, 0x404c81aa0e56efc8,
        0x3ff6368a75152376, 0x40214f6d22c78c2d, 0x403b59e36da82955, 0x404c81a4a17ba7a0,
        0x3ff6364e6aeb48d6, 0x40214fa833a2fb48, 0x403b59e6c14e5470, 0x404c81af7aea6200,
        0x3ff63c7044a0ef75, 0x402149d7a22afdd6, 0x403b599778831b14, 0x404c809eec0d8718,
        0x4032dfb90db5bc8c, 0x401aed9809ee3a7e, 0x3ff2a510a9967317, 0xc0442c8c73d28374,
        0x4032dfbc0823a91f, 0x401aed60e80f2ea6, 0x3ff2a5038ed17b91, 0xc0442c922a2b58f8,
        0x4032dfb6142da79b, 0x401aedcf26d76b66, 0x3ff2a51dd1484248, 0xc0442c86bdc1837c,
        0x4032e04f34f7e9de, 0x401ae2f32d9ff954, 0x3ff2a2cb7e7d8604, 0xc0442da5a7216e88,
    ];

    fn stepper_pin_values() -> Vec<u64> {
        use super::super::bridge::BlackScholesPde;

        let maturity = 1.0;
        let n_time = 100;
        let grid = Grid1D::sinh_concentrated(50.0_f64.ln(), 200.0_f64.ln(), 101, 0.0, 0.15)
            .expect("valid grid");
        let mut out = Vec::new();
        for is_call in [true, false] {
            let pde = BlackScholesPde {
                sigma: 0.2,
                rate: 0.05,
                dividend: 0.03,
                strike: 100.0,
                is_call,
            };
            for scheme in 0..4 {
                let builder = Solver1D::builder().grid(grid.clone());
                let builder = match scheme {
                    0 => builder.rannacher(2, n_time),
                    1 => builder.rannacher(4, n_time),
                    2 => builder.crank_nicolson(n_time),
                    _ => builder.implicit(n_time),
                };
                let solution = builder
                    .build()
                    .expect("solver")
                    .solve(&pde, maturity)
                    .expect("solve");
                for spot in [80.0_f64, 100.0, 125.0] {
                    out.push(solution.interpolate(spot.ln()).to_bits());
                }
                out.push(solution.delta(100.0_f64.ln()).to_bits());
            }
        }
        out
    }

    #[test]
    fn stepper_bit_pin() {
        let values = stepper_pin_values();
        assert!(
            values.as_slice() == STEPPER_PIN || values.as_slice() == LINUX_STEPPER_PIN,
            "PDE stepper moved off the macOS and Linux libm pins:\n{values:#x?}"
        );
    }

    struct LinearBoundaryDiffusion;

    impl PdeProblem1D for LinearBoundaryDiffusion {
        fn diffusion(&self, _x: f64, _t: f64) -> f64 {
            1.0
        }
        fn convection(&self, _x: f64, _t: f64) -> f64 {
            0.0
        }
        fn reaction(&self, _x: f64, _t: f64) -> f64 {
            0.0
        }
        fn terminal_condition(&self, x: f64) -> f64 {
            2.0 + 3.0 * x
        }
        fn lower_boundary(&self, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Linear
        }
        fn upper_boundary(&self, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Linear
        }
    }

    #[test]
    fn linear_boundaries_preserve_affine_profile_on_nonuniform_grid() {
        let grid = Grid1D::from_points(vec![0.0, 0.1, 0.4, 0.65, 1.0]).expect("valid grid");
        let solver = Solver1D::builder()
            .grid(grid.clone())
            .implicit(100)
            .build()
            .expect("solver");
        let solution = solver.solve(&LinearBoundaryDiffusion, 0.1).expect("solve");
        for (&x, &actual) in grid.points().iter().zip(&solution.values) {
            let expected = 2.0 + 3.0 * x;
            assert!(
                (actual - expected).abs() < 1e-10,
                "x={x}, actual={actual}, expected={expected}"
            );
        }
    }

    #[test]
    fn linear_boundaries_preserve_constant_with_one_interior_node() {
        let grid = Grid1D::from_points(vec![0.0, 0.3, 1.0]).expect("valid grid");
        let solver = Solver1D::builder()
            .grid(grid)
            .implicit(10)
            .build()
            .expect("solver");
        let solution = solver.solve(&LinearBoundaryDiffusion, 0.1).expect("solve");
        for actual in solution.values {
            assert!((actual - 2.9).abs() < 1e-10);
        }
    }

    /// Heat equation: u_t = u_xx on [0, pi]
    /// Terminal: u(x, T) = sin(x)
    /// Exact: u(x, t) = exp(-(T-t)) * sin(x)
    struct HeatSin;

    impl PdeProblem1D for HeatSin {
        fn diffusion(&self, _x: f64, _t: f64) -> f64 {
            1.0
        }
        fn convection(&self, _x: f64, _t: f64) -> f64 {
            0.0
        }
        fn reaction(&self, _x: f64, _t: f64) -> f64 {
            0.0
        }
        fn terminal_condition(&self, x: f64) -> f64 {
            x.sin()
        }
        fn lower_boundary(&self, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Dirichlet(0.0)
        }
        fn upper_boundary(&self, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Dirichlet(0.0)
        }
        fn is_time_homogeneous(&self) -> bool {
            true
        }
    }

    /// The 1D solver does not solve edge nodes, so a degenerate edge must be
    /// rejected instead of being treated as some other condition.
    #[test]
    fn solver_rejects_degenerate_boundary() {
        struct DegenerateEdge;
        impl PdeProblem1D for DegenerateEdge {
            fn diffusion(&self, x: f64, _t: f64) -> f64 {
                x
            }
            fn convection(&self, _x: f64, _t: f64) -> f64 {
                1.0
            }
            fn reaction(&self, _x: f64, _t: f64) -> f64 {
                0.0
            }
            fn terminal_condition(&self, x: f64) -> f64 {
                x
            }
            fn lower_boundary(&self, _t: f64) -> BoundaryCondition {
                BoundaryCondition::Degenerate
            }
            fn upper_boundary(&self, _t: f64) -> BoundaryCondition {
                BoundaryCondition::Linear
            }
        }
        let solver = Solver1D::builder()
            .grid(Grid1D::uniform(0.0, 1.0, 11).expect("grid"))
            .crank_nicolson(10)
            .build()
            .expect("solver");
        assert!(matches!(
            solver.solve(&DegenerateEdge, 1.0),
            Err(Error::Validation(ref msg)) if msg.contains("lower edge")
        ));
    }

    #[test]
    fn solver_heat_equation_cn() {
        let grid = Grid1D::uniform(0.0, std::f64::consts::PI, 101).expect("valid grid");
        let solver = Solver1D::builder()
            .grid(grid)
            .crank_nicolson(200)
            .build()
            .expect("valid solver");

        let solution = solver
            .solve(&HeatSin, 0.5)
            .expect("CN solve is unconditionally stable");

        let x = std::f64::consts::FRAC_PI_2;
        let exact = (-0.5_f64).exp() * x.sin();
        let computed = solution.interpolate(x);
        let error = (computed - exact).abs();
        assert!(error < 1e-4, "CN solver error: {error:.6e}");
    }

    #[test]
    fn solver_builder_rejects_incomplete() {
        assert!(Solver1D::builder().build().is_err());
        assert!(
            Solver1D::builder()
                .grid(Grid1D::uniform(0.0, 1.0, 5).expect("valid"))
                .build()
                .is_err()
        );
    }

    #[test]
    fn solver_builder_rejects_invalid_exercise_payoff_shape_and_values() {
        for payoff in [vec![], vec![1.0], vec![1.0; 4]] {
            let result = Solver1D::builder()
                .grid(Grid1D::uniform(0.0, 1.0, 5).expect("grid"))
                .implicit(10)
                .american(payoff)
                .build();
            assert!(matches!(
                result,
                Err(Error::Validation(ref msg)) if msg.contains("payoff length")
            ));
        }
        let result = Solver1D::builder()
            .grid(Grid1D::uniform(0.0, 1.0, 5).expect("grid"))
            .implicit(10)
            .bermudan(vec![0.0, f64::NAN, 1.0], vec![0.5])
            .build();
        assert!(matches!(
            result,
            Err(Error::Validation(ref msg)) if msg.contains("non-finite exercise payoff")
        ));
    }

    #[test]
    fn american_call_exercise_boundary_is_above_strike() {
        use super::super::bridge::BlackScholesPde;

        let grid = Grid1D::uniform(10.0_f64.ln(), 500.0_f64.ln(), 401).expect("grid");
        let payoff = grid.points()[1..grid.n() - 1]
            .iter()
            .map(|&x| (x.exp() - 100.0).max(0.0))
            .collect();
        let problem = BlackScholesPde {
            sigma: 0.2,
            rate: 0.05,
            dividend: 0.1,
            strike: 100.0,
            is_call: true,
        };
        let solution = Solver1D::builder()
            .grid(grid)
            .rannacher(4, 200)
            .american(payoff)
            .build()
            .expect("solver")
            .solve(&problem, 1.0)
            .expect("American call");
        let boundaries = solution.exercise_boundary.expect("exercise region");
        let at_zero: Vec<_> = boundaries.iter().filter(|(t, _)| t.abs() < 1e-12).collect();
        assert_eq!(at_zero.len(), 1, "one upper exercise region at t=0");
        let exercise_spot = at_zero[0].1.exp();
        assert!(
            (110.0..140.0).contains(&exercise_spot),
            "call exercise boundary S={exercise_spot}"
        );
    }

    /// W-08: American put with Rannacher + penalty — pricing must agree closely
    /// with the fully-implicit solver.
    ///
    /// Background: `ThetaStepper::rannacher` uses implicit steps at the start then
    /// Crank-Nicolson, and the American penalty sits inside every implicit
    /// solve, so the constraint holds at each new time level.  On a
    /// well-resolved grid both schemes produce the same price; any residual
    /// differences are below the discretisation error.  This test asserts that:
    ///   1. Both Rannacher and Implicit produce a finite, positive price.
    ///   2. The prices agree to within 0.5% (spatial discretisation dominates).
    ///   3. The Rannacher price is within 1% of the analytical American put
    ///      lower bound (intrinsic value = max(K-S, 0)).
    ///
    /// These conditions would be violated if CN oscillations materially
    /// corrupted the price.
    #[test]
    fn w08_rannacher_american_put_price_matches_implicit_within_discretisation_error() {
        use super::super::bridge::BlackScholesPde;

        let sigma = 0.20_f64;
        let rate = 0.05_f64;
        let strike = 100.0_f64;
        let spot = 100.0_f64; // ATM
        let maturity = 1.0_f64;
        let x_min = (50.0_f64).ln();
        let x_max = (200.0_f64).ln();
        // Fine enough grid that discretisation error < 1%
        let n_space = 101_usize;
        let n_time = 100_usize;
        let grid = Grid1D::sinh_concentrated(x_min, x_max, n_space, 0.0, 0.15).expect("valid grid");

        let pde = BlackScholesPde {
            sigma,
            rate,
            dividend: 0.0,
            strike,
            is_call: false,
        };

        let payoff: Vec<f64> = grid.points()[1..n_space - 1]
            .iter()
            .map(|&x| (strike - x.exp()).max(0.0))
            .collect();

        let rannacher_solver = Solver1D::builder()
            .grid(grid.clone())
            .rannacher(2, n_time)
            .american(payoff.clone())
            .build()
            .expect("valid rannacher solver");
        let rannacher_sol = rannacher_solver
            .solve(&pde, maturity)
            .expect("rannacher solve");
        let rannacher_price = rannacher_sol.interpolate(spot.ln());

        let implicit_solver = Solver1D::builder()
            .grid(grid)
            .implicit(n_time)
            .american(payoff)
            .build()
            .expect("valid implicit solver");
        let implicit_sol = implicit_solver
            .solve(&pde, maturity)
            .expect("implicit solve");
        let implicit_price = implicit_sol.interpolate(spot.ln());

        assert!(
            rannacher_price.is_finite() && rannacher_price > 0.0,
            "Rannacher price must be finite and positive, got {rannacher_price}"
        );
        assert!(
            implicit_price.is_finite() && implicit_price > 0.0,
            "Implicit price must be finite and positive, got {implicit_price}"
        );

        let intrinsic = (strike - spot).max(0.0);
        assert!(
            rannacher_price >= intrinsic - 1e-6,
            "Rannacher price {rannacher_price:.4} must be >= intrinsic {intrinsic:.4}"
        );

        let rel_diff = (rannacher_price - implicit_price).abs() / implicit_price;
        assert!(
            rel_diff < 0.005,
            "Rannacher ({rannacher_price:.4}) and Implicit ({implicit_price:.4}) prices diverge \
             by {:.2}% — exceeds 0.5% discretisation budget. \
             This may indicate CN oscillation from post-exercise kink.",
            rel_diff * 100.0
        );
    }

    /// Build a [`PdeSolution`] from a grid and an explicit value vector
    /// (one value per grid node), bypassing the time march. Lets the Greek
    /// stencil tests pin `delta` / `gamma` against an analytically known
    /// function.
    fn solution_from_values(grid: Grid1D, values: Vec<f64>) -> PdeSolution {
        assert_eq!(values.len(), grid.n());
        PdeSolution {
            grid,
            values,
            exercise_boundary: None,
            n_time_steps: 0,
        }
    }

    /// [P6-4] `gamma` must centre its three-point stencil on the grid node
    /// **nearest** `x`, not on the left node of the containing interval.
    ///
    /// Failure mode being guarded: `find_interval` returns the left node of
    /// `[x_{k-1}, x_k]`, so for a query `x` in the *upper* half of an interval
    /// the old code centred the second-derivative stencil on `x_{k-1}` — up to
    /// a full grid cell below `x`. On a coarse / strike-concentrated grid this
    /// reports the curvature at the wrong node.
    ///
    /// With `u(x) = exp(x)` the exact gamma is `exp(x)`. Two checks:
    ///   1. On a coarse non-uniform grid, a query in the upper half of an
    ///      interval must be centred on the right (nearest) node — the stencil
    ///      tracks `exp(x_nearest)` and is strictly closer to it than to
    ///      `exp(x_left)`. This is the direct off-centre-bug assertion.
    ///   2. On a refined grid, the nearest-node stencil converges to the true
    ///      `exp(x)`; the left-node stencil retains an O(cell) bias.
    #[test]
    fn gamma_stencil_is_centred_on_nearest_node_not_left_node() {
        // (1) Coarse, non-uniform grid: large cells so the gap between
        // adjacent-node curvature values is unmistakable.
        let grid =
            Grid1D::from_points(vec![0.0, 0.9, 2.0, 3.2, 4.5]).expect("valid non-uniform grid");
        let values: Vec<f64> = grid.points().iter().map(|&x| x.exp()).collect();
        let solution = solution_from_values(grid.clone(), values);

        // Query in the upper part of the interval [x_2=2.0, x_3=3.2]:
        // nearest node is x_3 = 3.2, the left node of the interval is x_2.
        let x = 3.1_f64;
        let nearest = grid.points()[3]; // 3.2
        let left = grid.points()[2]; //  2.0

        let computed = solution.gamma(x);

        // Centred on the nearest node, the 3-point stencil approximates the
        // curvature at x_3; centred on the left node it would approximate the
        // curvature at x_2 ≈ exp(x_2). The stencil value must be strictly
        // closer to exp(x_3) than to exp(x_2).
        let err_nearest = (computed - nearest.exp()).abs();
        let err_left = (computed - left.exp()).abs();
        assert!(
            err_nearest < err_left,
            "gamma({x}) = {computed:.4} should track exp(x_nearest)=exp({nearest})={:.4} \
             not exp(x_left)=exp({left})={:.4} (err_nearest={err_nearest:.4}, err_left={err_left:.4})",
            nearest.exp(),
            left.exp(),
        );

        // (2) On a refined grid the nearest-node stencil converges to exp(x);
        // a stencil centred on the left node would keep an O(cell) bias.
        let fine = Grid1D::uniform(0.0, 5.0, 501).expect("valid fine grid");
        let fine_values: Vec<f64> = fine.points().iter().map(|&x| x.exp()).collect();
        let fine_solution = solution_from_values(fine.clone(), fine_values);
        // Query just below an interior node so the old left-node centring
        // would have used the cell to the left.
        let xf = 3.1_f64;
        let nearest_idx = find_nearest(fine.points(), xf);
        let g_fine = fine_solution.gamma(xf);
        let rel = (g_fine - xf.exp()).abs() / xf.exp();
        assert!(
            rel < 5e-3,
            "on a refined grid gamma({xf}) = {g_fine:.6} should converge to exp({xf}) = {:.6} \
             (rel err {rel:.3e}); query nearest node x_{nearest_idx} = {:.6}",
            xf.exp(),
            fine.points()[nearest_idx],
        );
    }

    /// [P6-4] `delta` must centre its stencil on the grid node nearest `x`.
    ///
    /// The old code took a left-anchored forward difference
    /// `(u[idx+1]-u[idx])/h`, which estimates the slope at the *midpoint* of
    /// the cell `[x_idx, x_{idx+1}]` — up to a full cell from `x`. The fixed
    /// code uses the second-order non-uniform central stencil centred on the
    /// node nearest `x`.
    ///
    /// Two checks with `u(x) = exp(x)` (exact delta `exp(x)`):
    ///   1. Coarse non-uniform grid: a query in the upper half of an interval
    ///      yields a centred-stencil delta — it equals neither the old
    ///      left-cell chord nor the right-cell chord, confirming the reader is
    ///      no longer just returning a one-sided cell chord.
    ///   2. Refined grid: the nearest-node stencil converges to `exp(x)`.
    #[test]
    fn delta_stencil_is_centred_on_nearest_node() {
        // (1) Coarse non-uniform grid.
        let grid =
            Grid1D::from_points(vec![0.0, 0.9, 2.0, 3.2, 4.5]).expect("valid non-uniform grid");
        let values: Vec<f64> = grid.points().iter().map(|&x| x.exp()).collect();
        let solution = solution_from_values(grid.clone(), values);

        // Query just below interior node x_3 = 3.2 (nearest node is x_3).
        let x = 3.15_f64;
        let computed = solution.delta(x);

        // Old behaviour: left-anchored forward difference over the containing
        // cell [x_2, x_3].
        let left_chord = (grid.points()[3].exp() - grid.points()[2].exp())
            / (grid.points()[3] - grid.points()[2]);
        // The other one-sided cell chord, [x_3, x_4].
        let right_chord = (grid.points()[4].exp() - grid.points()[3].exp())
            / (grid.points()[4] - grid.points()[3]);

        // The centred stencil at x_3 is a genuine two-sided combination — it
        // must differ from both one-sided cell chords (in particular it is no
        // longer the old left-anchored chord).
        assert!(
            (computed - left_chord).abs() > 1e-6,
            "delta({x}) = {computed:.6} must not be the old left-anchored chord {left_chord:.6}"
        );
        assert!(
            (computed - right_chord).abs() > 1e-6,
            "delta({x}) = {computed:.6} must not be the right-cell chord {right_chord:.6}"
        );
        // A two-sided central stencil lies between the two one-sided chords.
        let (lo, hi) = (left_chord.min(right_chord), left_chord.max(right_chord));
        assert!(
            computed > lo && computed < hi,
            "centred delta({x}) = {computed:.6} should lie between the bracketing cell \
             chords [{lo:.6}, {hi:.6}]"
        );

        // (2) Refined grid: the centred stencil converges to the analytic
        // derivative exp(x).
        let fine = Grid1D::uniform(0.0, 5.0, 501).expect("valid fine grid");
        let fine_values: Vec<f64> = fine.points().iter().map(|&x| x.exp()).collect();
        let fine_solution = solution_from_values(fine, fine_values);
        let xf = 3.15_f64;
        let d_fine = fine_solution.delta(xf);
        let rel = (d_fine - xf.exp()).abs() / xf.exp();
        assert!(
            rel < 5e-3,
            "on a refined grid delta({xf}) = {d_fine:.6} should converge to exp({xf}) = {:.6} \
             (rel err {rel:.3e})",
            xf.exp(),
        );
    }

    /// [P6-6] `Solver1D::solve` must reject a non-positive maturity and a
    /// zero-step stepper instead of returning a degenerate "solution".
    ///
    /// With `n_steps = 0` the backward time march never runs, so the old code
    /// would return the *terminal payoff* — undiscounted, undiffused — as the
    /// price. With `maturity <= 0` the time grid is degenerate / NaN.
    #[test]
    fn solver_rejects_invalid_maturity_and_zero_steps() {
        let grid = Grid1D::uniform(0.0, std::f64::consts::PI, 21).expect("valid grid");

        let solver = Solver1D::builder()
            .grid(grid.clone())
            .crank_nicolson(50)
            .build()
            .expect("valid solver");
        assert!(
            matches!(
                solver.solve(&HeatSin, 0.0),
                Err(Error::Validation(ref msg)) if msg.contains("strictly positive maturity")
            ),
            "maturity = 0 must be rejected"
        );
        assert!(
            matches!(
                solver.solve(&HeatSin, -0.5),
                Err(Error::Validation(ref msg)) if msg.contains("strictly positive maturity")
            ),
            "negative maturity must be rejected"
        );

        let zero_step_solver = Solver1D::builder()
            .grid(grid)
            .crank_nicolson(0)
            .build()
            .expect("valid solver");
        assert!(
            matches!(
                zero_step_solver.solve(&HeatSin, 1.0),
                Err(Error::Validation(ref msg)) if msg.contains("n_steps = 0")
            ),
            "a zero-step stepper must be rejected"
        );
    }

    /// [P6-8] Dead-branch removal: `find_interval`/`find_nearest` clamp the
    /// returned index, so for a query *above* the grid the Greek readers must
    /// fall through to the boundary (one-sided) branch and return a finite,
    /// correct one-sided difference — never the unreachable `0.0` fallback
    /// that the old dead `else` arm produced.
    #[test]
    fn delta_above_domain_uses_boundary_difference_not_dead_fallback() {
        let grid = Grid1D::uniform(0.0, 4.0, 5).expect("valid grid");
        // u(x) = 3x  → delta = 3 everywhere, including the one-sided edges.
        let values: Vec<f64> = grid.points().iter().map(|&x| 3.0 * x).collect();
        let solution = solution_from_values(grid, values);

        // Query far above the domain: nearest node is the last node.
        let d = solution.delta(100.0);
        assert!(d.is_finite(), "delta above domain must be finite");
        assert!(
            (d - 3.0).abs() < 1e-9,
            "delta above domain must equal the boundary one-sided slope 3.0, got {d}"
        );

        // Query far below the domain: nearest node is node 0.
        let d_lo = solution.delta(-100.0);
        assert!(
            (d_lo - 3.0).abs() < 1e-9,
            "delta below domain must equal the boundary one-sided slope 3.0, got {d_lo}"
        );
    }

    /// Pure diffusion with a linear profile and matching Neumann fluxes is
    /// stationary: u(x, t) = 2 + 3x for all t when du/dx = 3 is imposed at
    /// both edges. On a NON-uniform grid this is only preserved if the
    /// operator's Neumann elimination and the boundary reconstruction impose
    /// the same one-sided derivative at the same location — the previous
    /// central "ghost node" elimination used `2·h_left` where the true node
    /// span differs on non-uniform spacing, distorting the profile near the
    /// boundary.
    struct LinearNeumannDiffusion;

    impl PdeProblem1D for LinearNeumannDiffusion {
        fn diffusion(&self, _x: f64, _t: f64) -> f64 {
            1.0
        }
        fn convection(&self, _x: f64, _t: f64) -> f64 {
            0.0
        }
        fn reaction(&self, _x: f64, _t: f64) -> f64 {
            0.0
        }
        fn terminal_condition(&self, x: f64) -> f64 {
            3.0f64.mul_add(x, 2.0)
        }
        fn lower_boundary(&self, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Neumann(3.0)
        }
        fn upper_boundary(&self, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Neumann(3.0)
        }
    }

    #[test]
    fn neumann_preserves_linear_profile_on_nonuniform_grid() {
        // Sinh concentration makes the spacing genuinely non-uniform near 0.4.
        let grid = Grid1D::sinh_concentrated(0.0, 1.0, 41, 0.4, 0.1).expect("valid grid");
        let solver = Solver1D::builder()
            .grid(grid.clone())
            .crank_nicolson(50)
            .build()
            .expect("valid solver");

        let solution = solver
            .solve(&LinearNeumannDiffusion, 0.5)
            .expect("stationary Neumann problem must solve");

        for (&x, &v) in grid.points().iter().zip(solution.values.iter()) {
            let expected = 3.0f64.mul_add(x, 2.0);
            assert!(
                (v - expected).abs() < 1e-8,
                "linear profile not preserved at x={x}: got {v}, want {expected}"
            );
        }
    }

    struct TimeVaryingDirichlet1D {
        homogeneous_flag: bool,
    }

    impl PdeProblem1D for TimeVaryingDirichlet1D {
        fn diffusion(&self, _x: f64, _t: f64) -> f64 {
            0.02
        }
        fn convection(&self, _x: f64, _t: f64) -> f64 {
            0.03
        }
        fn reaction(&self, _x: f64, _t: f64) -> f64 {
            -0.05
        }
        fn terminal_condition(&self, x: f64) -> f64 {
            (100.0 - x.exp()).max(0.0)
        }
        fn lower_boundary(&self, t: f64) -> BoundaryCondition {
            BoundaryCondition::Dirichlet(100.0 * (-0.05 * (1.0 - t)).exp())
        }
        fn upper_boundary(&self, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Dirichlet(0.0)
        }
        fn is_time_homogeneous(&self) -> bool {
            self.homogeneous_flag
        }
    }

    #[test]
    fn time_homogeneous_cache_refreshes_time_varying_boundaries_1d() {
        let grid = Grid1D::uniform(3.5, 5.5, 41).expect("valid grid");
        let solver = Solver1D::builder()
            .grid(grid)
            .crank_nicolson(40)
            .build()
            .expect("valid solver");

        let cached = solver
            .solve(
                &TimeVaryingDirichlet1D {
                    homogeneous_flag: true,
                },
                1.0,
            )
            .expect("cached solve");
        let uncached = solver
            .solve(
                &TimeVaryingDirichlet1D {
                    homogeneous_flag: false,
                },
                1.0,
            )
            .expect("uncached solve");

        for (a, b) in cached.values.iter().zip(uncached.values.iter()) {
            assert!((a - b).abs() < 1e-14, "cached {a} != uncached {b}");
        }
    }

    /// One-year ATM American put (S = K = 100, r = 4%, q = 2%, sigma = 20%) on
    /// the equity pricer's strike-concentrated grid.
    fn atm_american_put(space: usize, steps: usize) -> f64 {
        use super::super::bridge::BlackScholesPde;
        let (strike, sigma, rate, dividend, maturity) = (100.0_f64, 0.2_f64, 0.04, 0.02, 1.0_f64);
        let spread = 5.0 * sigma * maturity.sqrt() + ((rate - dividend) * maturity).abs();
        let ln_k = strike.ln();
        let grid = Grid1D::sinh_concentrated(ln_k - spread, ln_k + spread, space, ln_k, 0.1)
            .expect("valid grid");
        let payoff: Vec<f64> = grid.points()[1..grid.n() - 1]
            .iter()
            .map(|&x| (strike - x.exp()).max(0.0))
            .collect();
        let pde = BlackScholesPde {
            sigma,
            rate,
            dividend,
            strike,
            is_call: false,
        };
        Solver1D::builder()
            .grid(grid)
            .rannacher(4, steps)
            .american(payoff)
            .build()
            .expect("valid American solver")
            .solve(&pde, maturity)
            .expect("American solve")
            .interpolate(ln_k)
    }

    /// QuantLib 1.43 `QdFpAmericanEngine`, high-precision scheme, for
    /// [`atm_american_put`]'s contract.
    const ATM_AMERICAN_PUT_REFERENCE: f64 = 7.018037180517479;

    /// The American march is second order: refining space and time together
    /// cuts the error by about four. Projecting onto the payoff after each
    /// Crank-Nicolson step instead was first order (error 4.7e-3 at 200 by
    /// 100, halving per refinement).
    #[test]
    fn american_put_converges_at_second_order() {
        let errors: Vec<f64> = [(100, 50), (200, 100), (400, 200)]
            .iter()
            .map(|&(space, steps)| {
                (atm_american_put(space, steps) - ATM_AMERICAN_PUT_REFERENCE).abs()
            })
            .collect();
        assert!(
            errors[1] < 5e-4,
            "production-grid error {} too large",
            errors[1]
        );
        for pair in errors.windows(2) {
            let ratio = pair[0] / pair[1];
            assert!(
                ratio > 3.2,
                "error ratio {ratio} per refinement is below second order ({errors:?})"
            );
        }
    }

    /// A fine grid under coarse steps must still let nodes leave the exercise
    /// region as the boundary moves. A fixed 1e10 penalty hid the residual's
    /// sign there and priced this put at 4.0 against 7.018.
    #[test]
    fn american_put_is_robust_to_fine_space_and_coarse_time() {
        let error = (atm_american_put(3200, 100) - ATM_AMERICAN_PUT_REFERENCE).abs();
        assert!(error < 5e-4, "fine-space coarse-time error {error}");
    }
}
