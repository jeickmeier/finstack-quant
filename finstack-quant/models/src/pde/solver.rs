//! Top-level 1D PDE solver with builder pattern.
//!
//! Combines a [`Grid1D`], a [`ThetaStepper`], and an optional [`EarlyExercise`]
//! to solve a backward PDE from terminal condition to `t = 0`. Returns a
//! [`PdeSolution`] with the solution values and interpolation.

use super::exercise::{EarlyExercise, PenaltyScratch};
use super::grid::Grid1D;
use super::operator::{ThomasFactor, TridiagOperator};
use super::problem::PdeProblem1D;
use super::stepper::{ThetaStepper, backward_time_levels, validate_step_inputs};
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
    /// * `exercise_times` - Nonempty set of distinct year fractions in
    ///   `[0, maturity)` matching receiving time levels exactly. The problem's
    ///   terminal condition supplies any exercise entitlement at maturity.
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
    /// - [`Error::Validation`] for an invalid or oversized time grid (see
    ///   [`ThetaStepper::time_levels`]), a `Degenerate` boundary on a 1D edge
    ///   or an invalid or unaligned Bermudan exercise time.
    /// - [`Error::Internal`] on time-grid allocation failure or a degenerate pivot.
    pub fn solve<P: PdeProblem1D + ?Sized>(
        &self,
        problem: &P,
        maturity: f64,
    ) -> Result<PdeSolution> {
        let american = self.exercise.as_ref().filter(|e| e.is_american());
        let levels = backward_time_levels(maturity, self.stepper.n_steps(), american.is_some())?;
        let mut u: Vec<f64> = self.grid.points()[1..self.grid.n() - 1]
            .iter()
            .map(|&x| problem.terminal_condition(x))
            .collect();

        validate_step_inputs(problem, &self.grid, &u, &levels)?;

        match american {
            Some(exercise) => self.march_american(problem, exercise, &levels, &mut u)?,
            None => self.march_theta(problem, &levels, &mut u)?,
        }

        let mut values = Vec::with_capacity(self.grid.n());
        let bc_lower = problem.lower_boundary(0.0);
        let bc_upper = problem.upper_boundary(0.0);

        let last = u.len() - 1;
        values.push(self.grid.lower_edge().value(bc_lower, |k| u[k]));
        values.extend_from_slice(&u);
        values.push(self.grid.upper_edge().value(bc_upper, |k| u[last - k]));

        if values.iter().any(|value| !value.is_finite()) {
            return Err(Error::Validation("non-finite PDE solution".into()));
        }
        Ok(PdeSolution {
            grid: self.grid.clone(),
            values,
        })
    }

    /// March with the configured theta stepper, projecting onto the payoff on
    /// each Bermudan exercise date.
    fn march_theta<P: PdeProblem1D + ?Sized>(
        &self,
        problem: &P,
        levels: &[f64],
        u: &mut [f64],
    ) -> Result<()> {
        let exercise_steps = self
            .exercise
            .as_ref()
            .map(|exercise| exercise.bermudan_steps(levels))
            .transpose()?;
        let n = u.len();
        let mut rhs = vec![0.0; n];
        let mut scratch = vec![0.0; n];
        let homogeneous = problem.is_time_homogeneous();
        let mut factors: Vec<ThomasFactor> = Vec::with_capacity(MAX_FACTOR1D_SLOTS);
        let mut next_evict = 0_usize;
        // Holds the operator at the earlier end of the previous interval,
        // which is the later end of the current one.
        let mut op = TridiagOperator::assemble(problem, &self.grid, levels[0]);

        for (i, pair) in levels.windows(2).enumerate() {
            let (t_from, t_to) = (pair[0], pair[1]);
            let dt = t_from - t_to;
            let theta = self.stepper.theta_at(i);
            if !dt.is_finite() || dt <= 0.0 || !theta.is_finite() {
                return Err(Error::Validation(format!(
                    "invalid time step: dt = {dt:e} must be strictly positive (t_from={t_from:e}, t_to={t_to:e})"
                )));
            }
            let alpha = theta * dt;

            op.apply_explicit_into((1.0 - theta) * dt, u, &mut rhs);
            if homogeneous {
                op.set_boundary_rhs(problem.lower_boundary(t_to), problem.upper_boundary(t_to));
                op.add_implicit_corrections(alpha, &mut rhs);
                let cached = factors
                    .iter()
                    .position(|f| f.alpha_bits() == alpha.to_bits());
                let slot = match cached {
                    Some(slot) => slot,
                    None => {
                        let factor = ThomasFactor::factor(&op, alpha)?;
                        if factors.len() < MAX_FACTOR1D_SLOTS {
                            factors.push(factor);
                            factors.len() - 1
                        } else {
                            let slot = next_evict;
                            next_evict = (next_evict + 1) % MAX_FACTOR1D_SLOTS;
                            factors[slot] = factor;
                            slot
                        }
                    }
                };
                factors[slot].solve_into(&rhs, u);
            } else {
                op.assemble_into(problem, &self.grid, t_to);
                op.add_implicit_corrections(alpha, &mut rhs);
                op.solve_thomas_into(alpha, &rhs, u, &mut scratch)?;
            }

            if let (Some(exercise), Some(steps)) = (&self.exercise, &exercise_steps)
                && steps[i]
            {
                exercise.project(u)?;
            }
        }
        Ok(())
    }

    /// March an American solve: variable-step BDF2 with the exercise penalty
    /// inside every implicit solve, started by one implicit Euler step.
    fn march_american<P: PdeProblem1D + ?Sized>(
        &self,
        problem: &P,
        exercise: &EarlyExercise,
        levels: &[f64],
        u: &mut [f64],
    ) -> Result<()> {
        let n = u.len();
        exercise.validate(n)?;
        if let Some(index) = u.iter().position(|value| !value.is_finite()) {
            return Err(Error::Validation(format!(
                "non-finite exercise continuation at interior node {index}"
            )));
        }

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
        }
        Ok(())
    }
}

/// Solution of a 1D PDE at `t = 0`.
///
/// Contains the full solution vector (including boundaries) and the spatial
/// grid, with the value and its derivatives at any point of the domain.
#[derive(Debug, Clone)]
pub struct PdeSolution {
    /// Spatial grid used for the solve.
    pub grid: Grid1D,
    /// Solution values at `t = 0` at every grid node (including boundaries).
    pub values: Vec<f64>,
}

impl PdeSolution {
    /// Interpolate the solution at an arbitrary point `x`.
    ///
    /// Uses linear interpolation between grid nodes.
    pub fn interpolate(&self, x: f64) -> f64 {
        self.grid.interpolate(&self.values, x)
    }

    /// First and second derivative of the solution at `x`; see
    /// [`Grid1D::derivatives`].
    ///
    /// # Arguments
    ///
    /// * `x` - Query coordinate inside the solved domain, in the problem's
    ///   coordinate (log-spot for [`super::BlackScholesPde`]).
    ///
    /// # Errors
    ///
    /// Returns a validation error if `x` is outside the domain or a derivative
    /// is not finite.
    pub fn derivatives(&self, x: f64) -> Result<(f64, f64)> {
        self.grid.derivatives(&self.values, x)
    }
}
