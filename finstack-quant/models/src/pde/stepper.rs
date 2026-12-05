//! Time-stepping schemes for backward PDE evolution.
//!
//! Provides theta-scheme time stepping from Crank-Nicolson through backward Euler
//! and Rannacher smoothing (implicit start + CN continuation) to eliminate
//! spurious oscillations near payoff discontinuities.

use super::grid::Grid1D;
use super::operator::TridiagOperator;
use super::problem::PdeProblem1D;
use finstack_quant_core::{Error, Result};

/// Theta-scheme time stepper for advancing a 1D PDE solution backward from
/// maturity, with optional Rannacher start-up.
///
/// Every step solves the theta scheme; the stepper only decides which theta
/// applies to which step:
///
/// - the first `implicit_steps` steps (those nearest the terminal condition)
///   are fully implicit (`theta = 1.0`);
/// - every later step uses the configured `theta`.
///
/// | Constructor | `implicit_steps` | `theta` | Scheme |
/// |-------------|------------------|---------|--------|
/// | [`ThetaStepper::crank_nicolson`] | 0 | 0.5 | Crank-Nicolson — second-order in time, the production workhorse |
/// | [`ThetaStepper::implicit`] | 0 | 1.0 | Backward Euler — first-order in time |
/// | [`ThetaStepper::rannacher`] | caller's | 0.5 | Implicit start, then Crank-Nicolson |
/// | [`ThetaStepper::custom`] | 0 | caller's | Finite theta in `[0.5, 1]` |
///
/// Rannacher start-up eliminates the spurious oscillations that
/// Crank-Nicolson produces near payoff discontinuities (e.g., at the strike of
/// a digital option or at barrier knock-out levels). Typically 2–4 implicit
/// steps suffice.
#[derive(Debug, Clone, Copy)]
pub struct ThetaStepper {
    /// Number of initial fully-implicit steps (0 for a plain theta scheme).
    implicit_steps: usize,
    /// Theta for the remaining steps (0.5 = CN, 1 = implicit).
    theta: f64,
    /// Total number of time steps.
    n_steps: usize,
}

impl ThetaStepper {
    /// Create a Crank-Nicolson stepper (theta = 0.5).
    ///
    /// # Arguments
    ///
    /// * `n_steps` - Number of uniform time steps between maturity and `t = 0`.
    pub fn crank_nicolson(n_steps: usize) -> Self {
        Self::rannacher(0, n_steps)
    }

    /// Create a fully implicit stepper (theta = 1.0).
    ///
    /// # Arguments
    ///
    /// * `n_steps` - Number of uniform time steps between maturity and `t = 0`.
    pub fn implicit(n_steps: usize) -> Self {
        Self {
            implicit_steps: 0,
            theta: 1.0,
            n_steps,
        }
    }

    /// Create a stepper with a checked implicit time weight.
    ///
    /// # Arguments
    ///
    /// * `theta` - Finite implicit weight in `[0.5, 1]`, from Crank-Nicolson
    ///   to backward Euler.
    /// * `n_steps` - Number of uniform time intervals between maturity and zero.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the weight is outside its supported range.
    pub fn custom(theta: f64, n_steps: usize) -> Result<Self> {
        if !(0.5..=1.0).contains(&theta) {
            return Err(Error::Validation(format!(
                "PDE theta must be finite and in [0.5, 1], got {theta}"
            )));
        }
        Ok(Self {
            implicit_steps: 0,
            theta,
            n_steps,
        })
    }

    /// Create a Rannacher stepper: `implicit_steps` fully implicit steps at
    /// the start (near the terminal condition), then Crank-Nicolson for the
    /// remainder.
    ///
    /// # Arguments
    ///
    /// * `implicit_steps` - Number of initial fully implicit steps, counted by
    ///   the `step_index` passed to [`Self::step`] (typically 2–4).
    /// * `n_steps` - Total number of uniform time steps between maturity and
    ///   `t = 0`, including the implicit ones.
    pub fn rannacher(implicit_steps: usize, n_steps: usize) -> Self {
        Self {
            implicit_steps,
            theta: 0.5,
            n_steps,
        }
    }

    /// Advance the solution one step backward in time from `t_from` to `t_to`.
    ///
    /// # Arguments
    ///
    /// * `problem` - PDE coefficients and boundary conditions.
    /// * `grid` - Spatial grid in the problem's state coordinate whose interior
    ///   nodes carry `u`; its spacing sets the finite-difference stencils.
    /// * `u` - Solution vector (interior points only, length
    ///   `grid.n_interior()`), updated in place.
    /// * `t_from` - Current time in years (closer to maturity).
    /// * `t_to` - Target time in years (closer to `t = 0`); must be strictly
    ///   below `t_from`.
    /// * `step_index` - Zero-based step counter; steps with an index below the
    ///   Rannacher `implicit_steps` are taken fully implicitly. A caller that
    ///   re-introduces a discontinuity mid-solve restarts the damping by
    ///   resetting this counter to zero.
    ///
    /// # Errors
    ///
    /// Returns an internal error if the tridiagonal solve encounters a
    /// degenerate pivot. A nonpositive or nonfinite step width is invalid.
    pub fn step(
        &self,
        problem: &dyn PdeProblem1D,
        grid: &Grid1D,
        u: &mut [f64],
        t_from: f64,
        t_to: f64,
        step_index: usize,
    ) -> Result<()> {
        let theta = self.theta_at(step_index);
        theta_step(problem, grid, u, (t_from, t_to), theta, None)
    }

    /// Theta used for step `step_index`: fully implicit during the Rannacher
    /// start-up, the configured theta afterwards.
    pub(crate) fn theta_at(&self, step_index: usize) -> f64 {
        if step_index < self.implicit_steps {
            1.0
        } else {
            self.theta
        }
    }

    /// Total number of time steps.
    pub fn n_steps(&self) -> usize {
        self.n_steps
    }

    /// Generate time levels from maturity (T) backward to 0.
    ///
    /// Returns a vector of length `n_steps + 1` with `levels[0] = T`
    /// and `levels[n_steps] = 0`. Steps proceed backward: the solver
    /// evolves from `levels[i]` to `levels[i+1]` for `i = 0..n_steps-1`.
    ///
    /// # Arguments
    ///
    /// * `maturity` - Time to maturity in years, split into `n_steps` equal
    ///   intervals.
    pub fn time_levels(&self, maturity: f64) -> Vec<f64> {
        backward_time_levels(maturity, self.n_steps)
    }
}

/// Backward time levels equally spaced in the square root of time to
/// maturity, with an exact final zero.
///
/// An American exercise boundary moves like the square root of time to
/// maturity near expiry, so equal steps under-resolve the first part of the
/// solve and leave the scheme first order in time. Levels at
/// `maturity * (1 - (i/n)^2)` put the smallest steps there (Forsyth and
/// Vetzal's timestep refinement) at the same step count.
pub(super) fn sqrt_graded_time_levels(maturity: f64, n: usize) -> Vec<f64> {
    if n == 0 {
        return vec![maturity];
    }
    let mut levels: Vec<f64> = (0..n)
        .map(|i| {
            let s = i as f64 / n as f64;
            (maturity * (1.0 - s * s)).max(0.0)
        })
        .collect();
    levels.push(0.0);
    levels
}

/// Equally spaced backward time levels with an exact final zero.
pub(super) fn backward_time_levels(maturity: f64, n: usize) -> Vec<f64> {
    if n == 0 {
        return vec![maturity];
    }
    let dt = maturity / n as f64;
    let mut levels: Vec<f64> = (0..n)
        .map(|i| (maturity - i as f64 * dt).max(0.0))
        .collect();
    levels.push(0.0);
    levels
}

/// Execute a single theta-scheme time step from `t_from` to `t_to` (backward).
///
/// The scheme:
/// ```text
/// (I - theta * dt * A_to) * u_to = (I + (1-theta) * dt * A_from) * u_from
///                                  + dt * [theta * (source_to + bc_to)
///                                         + (1-theta) * (source_from + bc_from)]
/// ```
///
/// For time-homogeneous problems, `A_from == A_to` and only one assembly is needed.
///
/// Returns [`Error::Validation`] if `dt = t_from - t_to` is not
/// strictly positive (a non-positive maturity or a degenerate time grid).
pub(super) fn theta_step(
    problem: &dyn PdeProblem1D,
    grid: &Grid1D,
    u: &mut [f64],
    (t_from, t_to): (f64, f64),
    theta: f64,
    cached_op: Option<&mut TridiagOperator>,
) -> Result<()> {
    let dt = t_from - t_to;
    // A non-positive or non-finite dt would otherwise propagate as silent
    // NaN / inf in release builds (the previous `debug_assert` was compiled
    // out). The `is_finite` check also rejects a NaN dt.
    if !dt.is_finite() || dt <= 0.0 || !theta.is_finite() {
        return Err(Error::Validation(format!(
            "invalid time step: dt = {dt:e} must be strictly positive (t_from={t_from:e}, t_to={t_to:e})"
        )));
    }

    let is_homogeneous = problem.is_time_homogeneous();

    let mut op_from_owned;
    let op_from = if let Some(op) = cached_op {
        op.set_boundary_rhs(
            problem.lower_boundary(t_from),
            problem.upper_boundary(t_from),
        );
        op
    } else {
        op_from_owned = TridiagOperator::assemble(problem, grid, t_from);
        &mut op_from_owned
    };

    // Explicit part: y = (I + (1-theta)*dt * A_from) * u + (1-theta)*dt*(source + bc)
    let beta = (1.0 - theta) * dt;
    let mut rhs = op_from.apply_explicit(beta, u);

    let op_to_owned;
    let op_to = if is_homogeneous {
        op_from.set_boundary_rhs(problem.lower_boundary(t_to), problem.upper_boundary(t_to));
        &*op_from
    } else {
        op_to_owned = TridiagOperator::assemble(problem, grid, t_to);
        &op_to_owned
    };

    // Implicit-side source and boundary corrections: theta * dt * (source_to + bc_to)
    let alpha = theta * dt;
    op_to.add_implicit_corrections(alpha, &mut rhs);

    // Solve (I - theta*dt * A_to) * u_new = rhs. A degenerate pivot (eroded
    // diagonal dominance) surfaces as Error::Internal rather than
    // a silent inf / NaN.
    let u_new = op_to.solve_thomas(alpha, &rhs)?;
    u.copy_from_slice(&u_new);

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::boundary::BoundaryCondition;
    use super::*;

    /// Heat equation: u_t = u_xx on [0, pi] with u(0,t) = u(pi,t) = 0
    /// Terminal: u(x, T) = sin(x)
    /// Exact: u(x, t) = exp(-(T-t)) * sin(x)
    struct HeatSinProblem;

    impl PdeProblem1D for HeatSinProblem {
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

    #[test]
    fn heat_equation_implicit_converges() {
        let t_mat = 0.5;
        let problem = HeatSinProblem;
        let n_space = 101;
        let n_time = 200;
        let grid = Grid1D::uniform(0.0, std::f64::consts::PI, n_space).expect("valid grid");
        let stepper = ThetaStepper::implicit(n_time);

        let mut u: Vec<f64> = grid.points()[1..grid.n() - 1]
            .iter()
            .map(|&x| problem.terminal_condition(x))
            .collect();

        let levels = stepper.time_levels(t_mat);
        for i in 0..n_time {
            stepper
                .step(&problem, &grid, &mut u, levels[i], levels[i + 1], i)
                .expect("implicit step is unconditionally stable");
        }

        let exact_factor = (-t_mat).exp();
        let mid = grid.n_interior() / 2;
        let x_mid = grid.points()[mid + 1];
        let exact = exact_factor * x_mid.sin();
        let error = (u[mid] - exact).abs();
        assert!(
            error < 0.005,
            "Implicit Euler error too large: {error:.6} at x={x_mid:.4}"
        );
    }

    #[test]
    fn heat_equation_cn_converges_faster() {
        let t_mat = 0.5;
        let problem = HeatSinProblem;
        let n_space = 51;
        let n_time = 100;
        let grid = Grid1D::uniform(0.0, std::f64::consts::PI, n_space).expect("valid grid");
        let stepper = ThetaStepper::crank_nicolson(n_time);

        let mut u: Vec<f64> = grid.points()[1..grid.n() - 1]
            .iter()
            .map(|&x| problem.terminal_condition(x))
            .collect();

        let levels = stepper.time_levels(t_mat);
        for i in 0..n_time {
            stepper
                .step(&problem, &grid, &mut u, levels[i], levels[i + 1], i)
                .expect("Crank-Nicolson step is unconditionally stable");
        }

        let exact_factor = (-t_mat).exp();
        let mid = grid.n_interior() / 2;
        let x_mid = grid.points()[mid + 1];
        let exact = exact_factor * x_mid.sin();
        let error = (u[mid] - exact).abs();
        // CN should be much more accurate than implicit Euler with same grid
        assert!(
            error < 1e-4,
            "CN error too large: {error:.6e} at x={x_mid:.4}"
        );
    }

    #[test]
    fn custom_theta_validates_the_admitted_time_schemes_before_stepping() {
        for theta in [
            0.0,
            0.25,
            0.5_f64.next_down(),
            1.0_f64.next_up(),
            f64::NAN,
            f64::INFINITY,
        ] {
            assert!(ThetaStepper::custom(theta, 1).is_err(), "theta={theta}");
        }
        for theta in [0.5, 0.75, 1.0] {
            assert_eq!(
                ThetaStepper::custom(theta, 1)
                    .expect("admitted weight")
                    .theta,
                theta
            );
        }
    }

    /// [P6-6] A non-positive time step must be rejected with
    /// [`Error::Validation`] rather than producing silent NaN.
    ///
    /// In release builds the old `debug_assert!(dt > 0.0)` was compiled out,
    /// so a non-positive maturity (here `t_from == t_to`, giving `dt = 0`)
    /// would have flowed through as a degenerate / NaN-producing step.
    #[test]
    fn theta_step_rejects_non_positive_dt() {
        let problem = HeatSinProblem;
        let grid = Grid1D::uniform(0.0, std::f64::consts::PI, 11).expect("valid grid");
        let mut u = vec![1.0; grid.n_interior()];

        let zero = ThetaStepper::implicit(1).step(&problem, &grid, &mut u, 0.3, 0.3, 0);
        assert!(
            matches!(zero, Err(Error::Validation(ref msg)) if msg.contains("invalid time step")),
            "dt = 0 must be rejected as Validation, got {zero:?}"
        );

        let neg = ThetaStepper::implicit(1).step(&problem, &grid, &mut u, 0.1, 0.4, 0);
        assert!(
            matches!(neg, Err(Error::Validation(ref msg)) if msg.contains("invalid time step")),
            "dt < 0 must be rejected as Validation, got {neg:?}"
        );
    }
}
