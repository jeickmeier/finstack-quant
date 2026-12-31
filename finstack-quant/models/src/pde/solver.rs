//! Top-level 1D PDE solver with builder pattern.
//!
//! Combines a [`Grid1D`], a [`ThetaStepper`], and an optional [`EarlyExercise`]
//! to solve a backward PDE from terminal condition to `t = 0`. Returns a
//! [`PdeSolution`] with the solution values and interpolation.

use super::exercise::EarlyExercise;
use super::grid::Grid1D;
use super::operator::{ThomasFactor, TridiagOperator};
use super::problem::PdeProblem1D;
use super::stepper::{ThetaStepper, backward_time_levels, validate_step_inputs};
use finstack_quant_core::{Error, Result};

/// Maximum number of pre-factored `alpha.to_bits()` entries cached during a
/// single time-homogeneous 1D solve in [`Solver1D::march_theta`].
const MAX_FACTOR1D_SLOTS: usize = 6;

/// Construct one nested stopping grid while preserving every supplied date.
fn refine_levels(times: &[f64], uniform: bool) -> Result<Vec<f64>> {
    let n = times.len() - 1;
    if n >= finstack_quant_core::math::MAX_WORKSPACE_BYTES / (2 * size_of::<f64>()) {
        return Err(Error::Validation(
            "American PDE refinement exceeds workspace".into(),
        ));
    }
    if uniform {
        return backward_time_levels(times[0], 2 * n);
    }
    let mut refined = Vec::new();
    refined
        .try_reserve_exact(2 * n + 1)
        .map_err(|e| Error::Internal(format!("American time allocation: {e}")))?;
    for pair in times.windows(2) {
        let mid = pair[0].midpoint(pair[1]);
        if !(pair[0] > mid && mid > pair[1]) {
            return Err(Error::Validation("American PDE midpoint collapsed".into()));
        }
        refined.extend([pair[0], mid]);
    }
    refined.push(0.);
    Ok(refined)
}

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
    ///
    /// # Arguments
    ///
    /// * `grid` - Spatial axis including both boundaries, moved into the solver.
    pub fn grid(mut self, grid: Grid1D) -> Self {
        self.grid = Some(grid);
        self
    }

    /// Use Crank-Nicolson time stepping with `n_steps` steps.
    ///
    /// # Arguments
    ///
    /// * `n_steps` - Positive number of backward intervals.
    pub fn crank_nicolson(mut self, n_steps: usize) -> Self {
        self.stepper = Some(ThetaStepper::crank_nicolson(n_steps));
        self
    }

    /// Use fully implicit time stepping with `n_steps` steps.
    ///
    /// # Arguments
    ///
    /// * `n_steps` - Positive number of backward intervals.
    pub fn implicit(mut self, n_steps: usize) -> Self {
        self.stepper = Some(ThetaStepper::implicit(n_steps));
        self
    }

    /// Use Damped Crank-Nicolson smoothing: `implicit_steps` implicit steps at start, then CN.
    ///
    /// # Arguments
    ///
    /// * `implicit_steps` - Full backward-Euler intervals from maturity, at most the interval count.
    /// * `n_steps` - Positive count of backward intervals including startup.
    pub fn damped_crank_nicolson(mut self, implicit_steps: usize, n_steps: usize) -> Self {
        self.stepper = Some(ThetaStepper::damped_crank_nicolson(implicit_steps, n_steps));
        self
    }

    /// Add American early exercise constraint with the given payoff values
    /// at interior grid nodes.
    ///
    /// Apply strict payoff projection after each step on three nested
    /// schedules with N, 2N and 4N intervals. Each uses the configured
    /// full-interval startup. Richardson extrapolation targets the first
    /// and three-halves powers of the stopping interval. Apply the
    /// obstacle once more to the extrapolated valuation field.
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
    fn check_count(&self) -> Result<()> {
        self.stepper.validate_count()?;
        // Three layers retain N+1, 2N+1 and 4N+1 times simultaneously.
        if self
            .exercise
            .as_ref()
            .is_some_and(EarlyExercise::is_american)
            && self.stepper.n_steps()
                > (finstack_quant_core::math::MAX_WORKSPACE_BYTES / size_of::<f64>() - 3) / 7
        {
            return Err(Error::Validation(
                "American PDE time grids exceed workspace".into(),
            ));
        }
        Ok(())
    }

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
        self.check_count()?;
        let levels = self.stepper.time_levels(maturity)?;
        self.solve_levels(problem, &levels, true)
    }

    /// Solve on an exact prepared grid, including any owner-selected event knots.
    ///
    /// # Arguments
    ///
    /// * `problem` - Spatial generator, edge laws and terminal payoff.
    /// * `grid` - Positive model-year grid from zero to maturity. The
    ///   base interval count must match the configured stepper. American
    ///   layers bisect each interval twice, preserving the supplied knots.
    ///   Bermudan exercise uses the supplied grid without refinement.
    pub fn solve_on_grid<P: PdeProblem1D + ?Sized>(
        &self,
        problem: &P,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> Result<PdeSolution> {
        self.check_count()?;
        if grid.get_num_steps() == 0
            || grid.get_num_steps() != self.stepper.n_steps()
            || grid.get_times().len()
                > finstack_quant_core::math::MAX_WORKSPACE_BYTES / size_of::<f64>()
        {
            return Err(Error::Validation(
                "PDE time grid requires the configured positive interval count within workspace"
                    .into(),
            ));
        }
        let levels: Vec<_> = grid.get_times().iter().rev().copied().collect();
        self.solve_levels(problem, &levels, false)
    }

    fn solve_levels<P: PdeProblem1D + ?Sized>(
        &self,
        problem: &P,
        levels: &[f64],
        uniform: bool,
    ) -> Result<PdeSolution> {
        let american = self.exercise.as_ref().filter(|e| e.is_american());
        let mut u: Vec<f64> = self.grid.points()[1..self.grid.n() - 1]
            .iter()
            .map(|&x| problem.terminal_condition(x))
            .collect();

        let mut brackets = Vec::new();

        if let Some(exercise) = american {
            let middle = refine_levels(levels, uniform)?;
            let fine = refine_levels(&middle, uniform)?;
            let mut coarse = u.clone();
            let mut medium = u.clone();
            self.march_theta(problem, levels, &mut coarse, None)?;
            self.march_theta(problem, &middle, &mut medium, None)?;
            self.march_theta(problem, &fine, &mut u, Some(&mut brackets))?;
            // First eliminate the linear bias on consecutive grids.
            // A remaining h^(3/2) term shrinks by 2√2 on halving.
            for ((v4, v2), v1) in u.iter_mut().zip(medium).zip(coarse) {
                let a = v2 + (v2 - v1);
                let b = *v4 + (*v4 - v2);
                *v4 = b + (b - a) / (2. * std::f64::consts::SQRT_2 - 1.);
            }
            exercise.project(&mut u)?;
        } else {
            self.march_theta(problem, levels, &mut u, Some(&mut brackets))?;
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
            brackets,
        })
    }

    /// March with the configured theta stepper, projecting onto the payoff on
    /// each eligible receiving knot.
    fn march_theta<P: PdeProblem1D + ?Sized>(
        &self,
        problem: &P,
        levels: &[f64],
        u: &mut [f64],
        mut brackets: Option<&mut Vec<ExerciseBracket>>,
    ) -> Result<()> {
        validate_step_inputs(problem, &self.grid, u, levels)?;
        let exercise_steps = self
            .exercise
            .as_ref()
            .map(|exercise| exercise.exercise_steps(levels))
            .transpose()?;
        let n = u.len();
        let mut rhs = vec![0.0; n];

        let homogeneous = problem.is_time_homogeneous();
        let mut factors: Vec<ThomasFactor> = Vec::with_capacity(MAX_FACTOR1D_SLOTS);
        let mut next_evict = 0_usize;
        // Holds the operator at the earlier end of the previous interval,
        // which is the later end of the current one.
        let mut op = TridiagOperator::empty();
        let mut assembled = None;

        for (i, pair) in levels.windows(2).enumerate() {
            let (t_from, t_to) = (pair[0], pair[1]);
            let dt = t_from - t_to;
            let theta = self.stepper.theta_at(i);
            if !dt.is_finite() || dt <= 0.0 || !theta.is_finite() {
                return Err(Error::Validation(format!(
                    "invalid time step: dt = {dt:e} must be strictly positive (t_from={t_from:e}, t_to={t_to:e})"
                )));
            }
            if theta >= 1. {
                rhs.copy_from_slice(u);
            } else {
                if assembled.is_none() {
                    op.assemble_into(problem, &self.grid, t_from)?;
                }
                let beta = op.stage_weight(dt, 1. - theta);
                op.apply_explicit_into(beta, u, &mut rhs);
                if !((1. - theta) * dt).is_normal() {
                    assembled = None;
                }
            }
            let lower = problem.lower_boundary(t_to);
            let upper = problem.upper_boundary(t_to);
            let form = (
                std::mem::discriminant(&lower),
                std::mem::discriminant(&upper),
            );
            if !homogeneous || assembled != Some(form) {
                op.assemble_into(problem, &self.grid, t_to)?;
                factors.clear();
                assembled = Some(form);
            } else {
                op.set_boundary_rhs(lower, upper);
            }
            let alpha = op.stage_weight(dt, theta);
            if !(theta * dt).is_normal() {
                assembled = None;
            }
            op.add_implicit_corrections(alpha, &mut rhs);
            if homogeneous && assembled.is_some() {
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
                factors[slot].solve_into(&rhs, u)?;
            } else {
                op.solve_thomas_into(alpha, &rhs, u)?;
            }

            if let (Some(exercise), Some(steps)) = (&self.exercise, &exercise_steps)
                && steps[i]
            {
                if let Some(brackets) = brackets.as_deref_mut() {
                    let axis = &self.grid.points()[1..self.grid.n() - 1];
                    for (i, pair) in u.windows(2).enumerate() {
                        let left = exercise.prefers(i, pair[0]);
                        if left != exercise.prefers(i + 1, pair[1]) {
                            if brackets.len()
                                >= finstack_quant_core::math::MAX_WORKSPACE_BYTES
                                    / size_of::<ExerciseBracket>()
                            {
                                return Err(Error::Validation(
                                    "exercise brackets exceed workspace".into(),
                                ));
                            }
                            brackets.try_reserve(1).map_err(|e| {
                                Error::Internal(format!("exercise brackets allocation: {e}"))
                            })?;
                            brackets.push(ExerciseBracket {
                                time: t_to,
                                lower: axis[i],
                                upper: axis[i + 1],
                                exercise_lower: left,
                            });
                        }
                    }
                }
                exercise.project(u)?;
            }
        }
        Ok(())
    }
}

/// Adjacent interior nodes straddling a strict exercise preference change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExerciseBracket {
    /// Receiving model time in years.
    pub time: f64,
    /// Lower coordinate in the solver axis units.
    pub lower: f64,
    /// Upper coordinate in the solver axis units.
    pub upper: f64,
    /// True when only the lower node strictly prefers immediate exercise.
    pub exercise_lower: bool,
}

/// Solution of a 1D PDE at `t = 0`.
///
/// Contains the full solution vector (including boundaries) and the spatial
/// grid, with the value and its derivatives at any point of the domain.
#[derive(Debug, Clone)]
pub struct PdeSolution {
    /// Spatial grid used for the solve.
    grid: Grid1D,
    /// Solution values at `t = 0` at every grid node (including boundaries).
    values: Vec<f64>,
    brackets: Vec<ExerciseBracket>,
}

impl PdeSolution {
    pub(crate) fn into_values(self) -> Vec<f64> {
        self.values
    }

    /// Exercise preference changes in backward time and increasing
    /// coordinate order. American solves report the finest projection schedule,
    /// before extrapolation.
    pub fn get_exercise_brackets(&self) -> &[ExerciseBracket] {
        &self.brackets
    }

    /// Borrow the spatial grid matched to this solution.
    pub fn get_grid(&self) -> &Grid1D {
        &self.grid
    }
    /// Borrow the complete field in grid order including edges.
    pub fn get_values(&self) -> &[f64] {
        &self.values
    }

    /// Interpolate the solution at an arbitrary point `x`.
    ///
    /// Uses linear interpolation between grid nodes.
    ///
    /// # Arguments
    ///
    /// * `x` - Query coordinate inside the closed x axis.
    pub fn interpolate(&self, x: f64) -> Result<f64> {
        self.grid.interpolate_checked(&self.values, x)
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
        self.grid.derivatives_checked(&self.values, x)
    }
}
