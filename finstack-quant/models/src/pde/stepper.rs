//! Time-stepping schemes for backward PDE evolution.
//!
//! Provides theta-scheme time stepping (explicit, implicit, Crank-Nicolson)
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
/// | [`ThetaStepper::implicit`] | 0 | 1.0 | Backward Euler — first-order, unconditionally stable |
/// | [`ThetaStepper::rannacher`] | caller's | 0.5 | Implicit start, then Crank-Nicolson |
/// | [`ThetaStepper::explicit`] | 0 | 0.0 | Forward Euler — conditionally stable, for debugging only |
/// | [`ThetaStepper::custom`] | 0 | caller's | Any theta in `[0, 1]` |
///
/// Rannacher start-up eliminates the spurious oscillations that
/// Crank-Nicolson produces near payoff discontinuities (e.g., at the strike of
/// a digital option or at barrier knock-out levels). Typically 2–4 implicit
/// steps suffice.
#[derive(Debug, Clone, Copy)]
pub struct ThetaStepper {
    /// Number of initial fully-implicit steps (0 for a plain theta scheme).
    implicit_steps: usize,
    /// Theta for the remaining steps (0 = explicit, 0.5 = CN, 1 = implicit).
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
        Self::custom(0.5, n_steps)
    }

    /// Create a fully implicit stepper (theta = 1.0).
    ///
    /// # Arguments
    ///
    /// * `n_steps` - Number of uniform time steps between maturity and `t = 0`.
    pub fn implicit(n_steps: usize) -> Self {
        Self::custom(1.0, n_steps)
    }

    /// Create a fully explicit stepper (theta = 0.0). Use for debugging only:
    /// each step is rejected with [`Error::Internal`] unless it
    /// satisfies the CFL stability bound.
    ///
    /// # Arguments
    ///
    /// * `n_steps` - Number of uniform time steps between maturity and `t = 0`.
    pub fn explicit(n_steps: usize) -> Self {
        Self::custom(0.0, n_steps)
    }

    /// Create a stepper with custom theta.
    ///
    /// # Arguments
    ///
    /// * `theta` - Implicitness weight in `[0, 1]`: 0 is explicit, 0.5 is
    ///   Crank-Nicolson, 1 is fully implicit. Values below 0.5 are only
    ///   conditionally stable and are CFL-checked on every step.
    /// * `n_steps` - Number of uniform time steps between maturity and `t = 0`.
    pub fn custom(theta: f64, n_steps: usize) -> Self {
        let theta = if theta.is_finite() {
            theta.clamp(0.0, 1.0)
        } else {
            theta
        };
        Self {
            implicit_steps: 0,
            theta,
            n_steps,
        }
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
    /// Returns [`Error::Internal`] if an explicit / under-damped (`theta < 0.5`)
    /// step would exceed its CFL stability limit or if the tridiagonal solve is
    /// degenerate, and [`Error::Validation`] if `t_from - t_to` is not strictly
    /// positive. Implicit and Crank-Nicolson (`theta >= 0.5`) steps are
    /// unconditionally stable and never fail the CFL check.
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

/// Largest time step permitted by the CFL / von-Neumann stability condition
/// for an explicit / under-damped theta scheme on the given grid, with the
/// diffusion coefficient maximised over the step interval `[t_to, t_from]`.
///
/// For `theta < 0.5` the theta scheme is only conditionally stable. The
/// von-Neumann bound for the pure-diffusion part `a * u_xx` on a (possibly
/// non-uniform) grid is
/// ```text
/// dt <= dx_min^2 / (2 * max|a|)
/// ```
/// where `dx_min` is the *smallest* spacing between adjacent grid points
/// (a strike-/barrier-concentrated grid has a far smaller minimum spacing
/// than its average) and `max|a|` is the largest absolute diffusion
/// coefficient over the interior nodes.
///
/// # Time dependence
///
/// For a time-dependent diffusion the coefficient at `t_to`
/// or partway through the step can exceed its value at `t_from`; evaluating
/// the bound only at `t_from` would understate `max|a|` and let an unstable
/// step through. The diffusion is therefore sampled at `t_from`, `t_to`, and
/// the step midpoint, and the *largest* of the three is used — the most
/// restrictive (smallest) CFL bound over the interval.
///
/// Returns `f64::INFINITY` when the diffusion vanishes everywhere (a
/// degenerate, convection/reaction-only problem has no diffusive CFL limit).
fn cfl_max_dt(
    problem: &dyn PdeProblem1D,
    grid: &Grid1D,
    t_from: f64,
    t_to: f64,
) -> (f64, f64, f64) {
    let pts = grid.points();

    // Smallest spacing between any two adjacent grid points.
    let mut dx_min = f64::INFINITY;
    for i in 1..pts.len() {
        let h = pts[i] - pts[i - 1];
        if h < dx_min {
            dx_min = h;
        }
    }

    // Largest absolute diffusion coefficient over the interior nodes, sampled
    // across the step interval so a time-dependent vol surface that peaks at
    // (or within) t_to is not missed. Boundary rows carry no interior stencil.
    let t_mid = 0.5 * (t_from + t_to);
    let mut max_diffusion = 0.0_f64;
    for &x in &pts[1..pts.len().saturating_sub(1)] {
        for &t in &[t_from, t_to, t_mid] {
            let a = problem.diffusion(x, t).abs();
            if a > max_diffusion {
                max_diffusion = a;
            }
        }
    }

    let bound = if max_diffusion > 0.0 {
        dx_min * dx_min / (2.0 * max_diffusion)
    } else {
        f64::INFINITY
    };

    (bound, dx_min, max_diffusion)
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
/// # Stability
///
/// When `theta < 0.5` (fully explicit or under-damped) the scheme is only
/// conditionally stable: `dt` must satisfy the CFL / von-Neumann condition
/// `dt <= dx_min^2 / (2*max|a|)`. If it does not, this function returns
/// [`Error::Internal`] rather than producing silent NaN /
/// oscillation. For `theta >= 0.5` (Crank-Nicolson and fully implicit) the
/// scheme is unconditionally stable and no check is performed.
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

    // Explicit / under-damped schemes (theta < 0.5) are only conditionally
    // stable — enforce the CFL bound. Crank-Nicolson and fully implicit
    // (theta >= 0.5) are unconditionally stable and are not gated.
    if theta < 0.5 {
        let (cfl_limit, dx_min, max_diffusion) = cfl_max_dt(problem, grid, t_from, t_to);
        if dt > cfl_limit {
            return Err(Error::Internal(format!(
                "CFL stability violated: explicit/under-damped theta scheme (theta={theta}) \
                 requires dt <= dx_min^2 / (2*max|a|) = {cfl_limit:e}, but dt = {dt:e} \
                 (limiting grid spacing dx_min = {dx_min:e}, max diffusion |a| = {max_diffusion:e}); \
                 use more time steps, a coarser/uniform grid, or an implicit/Crank-Nicolson scheme (theta >= 0.5)"
            )));
        }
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

    /// An explicit (`theta = 0`) step on a strike-concentrated grid with a
    /// deliberately coarse time grid violates the CFL condition
    /// `dt <= dx_min^2 / (2*max|a|)`. The stepper must reject it with
    /// [`Error::Internal`] instead of silently returning NaN /
    /// oscillating garbage.
    ///
    /// On the parent commit `theta_step` performed the update unconditionally:
    /// the explicit operator `(I + dt*A)` has a spectral radius far above 1
    /// for this `dt`, so a single step already blows the interior solution up
    /// (the values explode and the multi-step march diverges to ±inf / NaN).
    #[test]
    fn explicit_step_rejects_cfl_violation() {
        let problem = HeatSinProblem; // diffusion a = 1 everywhere
        let t_mat = 0.5;

        // Strike-concentrated (sinh) grid: the minimum spacing near the
        // concentration point is far below the average — exactly the case
        // that silently breaks an explicit scheme sized off the average dx.
        let grid = Grid1D::sinh_concentrated(
            0.0,
            std::f64::consts::PI,
            201,
            std::f64::consts::FRAC_PI_2,
            0.04,
        )
        .expect("valid grid");

        // Deliberately coarse time grid: only 10 steps over [0, T].
        let n_time = 10;
        let stepper = ThetaStepper::explicit(n_time);
        let levels = stepper.time_levels(t_mat);
        let dt = levels[0] - levels[1];

        // Sanity: this dt really does violate CFL on this grid.
        let (cfl_limit, dx_min, max_a) = cfl_max_dt(&problem, &grid, levels[0], levels[1]);
        assert!(
            dt > cfl_limit,
            "test misconfigured: dt={dt:e} should exceed CFL bound {cfl_limit:e} \
             (dx_min={dx_min:e}, max|a|={max_a:e})"
        );

        let mut u: Vec<f64> = grid.points()[1..grid.n() - 1]
            .iter()
            .map(|&x| problem.terminal_condition(x))
            .collect();

        // The very first step must already be rejected.
        let result = stepper.step(&problem, &grid, &mut u, levels[0], levels[1], 0);
        match result {
            Err(Error::Internal(msg)) => {
                assert!(msg.contains("CFL stability violated"), "got: {msg}");
                assert!(msg.contains("theta=0"), "got: {msg}");
                assert!(msg.contains("max diffusion |a| = 1e0"), "got: {msg}");
            }
            other => panic!("expected CFL Internal error, got {other:?}"),
        }
    }

    /// A `custom` theta in the under-damped range (`0 < theta < 0.5`) is also
    /// only conditionally stable and must be gated by the CFL check.
    #[test]
    fn under_damped_custom_theta_rejects_cfl_violation() {
        let problem = HeatSinProblem;
        let grid = Grid1D::uniform(0.0, std::f64::consts::PI, 401).expect("valid grid");

        // theta = 0.25 < 0.5 → under-damped, conditionally stable.
        let stepper = ThetaStepper::custom(0.25, 4);
        let levels = stepper.time_levels(0.5);
        let result = stepper.step(
            &problem,
            &grid,
            &mut vec![0.0; grid.n_interior()],
            levels[0],
            levels[1],
            0,
        );
        assert!(
            matches!(result, Err(Error::Internal(ref msg)) if msg.contains("CFL stability violated")),
            "under-damped theta=0.25 with a coarse time grid must be rejected"
        );
    }

    /// An explicit step that *does* satisfy the CFL condition (enough time
    /// steps for the grid) must succeed and stay close to the exact solution
    /// — the guard must not reject a genuinely stable explicit configuration.
    #[test]
    fn explicit_step_within_cfl_succeeds_and_converges() {
        let problem = HeatSinProblem;
        let t_mat = 0.1;

        // Coarse uniform grid → large dx → mild CFL constraint.
        let n_space = 21;
        let grid = Grid1D::uniform(0.0, std::f64::consts::PI, n_space).expect("valid grid");

        // Choose a time-step count comfortably inside the CFL limit.
        // HeatSinProblem has a constant (time-independent) diffusion, so the
        // CFL bound is the same for any (t_from, t_to) pair.
        let (cfl_limit, _, _) = cfl_max_dt(&problem, &grid, t_mat, 0.0);
        let n_time = ((t_mat / cfl_limit).ceil() as usize + 5).max(10);
        let stepper = ThetaStepper::explicit(n_time);
        let levels = stepper.time_levels(t_mat);
        assert!(
            levels[0] - levels[1] <= cfl_limit,
            "test misconfigured: explicit dt must satisfy CFL"
        );

        let mut u: Vec<f64> = grid.points()[1..grid.n() - 1]
            .iter()
            .map(|&x| problem.terminal_condition(x))
            .collect();

        for i in 0..n_time {
            stepper
                .step(&problem, &grid, &mut u, levels[i], levels[i + 1], i)
                .expect("CFL-satisfying explicit step must succeed");
        }

        // Result is finite and tracks the exact solution exp(-(T-t))*sin(x).
        let exact_factor = (-t_mat).exp();
        let mid = grid.n_interior() / 2;
        let x_mid = grid.points()[mid + 1];
        let exact = exact_factor * x_mid.sin();
        assert!(u[mid].is_finite(), "stable explicit step must stay finite");
        assert!(
            (u[mid] - exact).abs() < 0.01,
            "explicit error too large: got {} vs exact {exact}",
            u[mid]
        );
    }

    /// Crank-Nicolson and fully implicit schemes (`theta >= 0.5`) are
    /// unconditionally stable: the CFL guard must NOT gate them, even on a
    /// tightly strike-concentrated grid with very few time steps — a setup
    /// that would violate CFL for an explicit scheme.
    #[test]
    fn implicit_and_cn_are_not_cfl_gated() {
        let problem = HeatSinProblem;
        let grid = Grid1D::sinh_concentrated(
            0.0,
            std::f64::consts::PI,
            201,
            std::f64::consts::FRAC_PI_2,
            0.04,
        )
        .expect("valid grid");

        // Confirm this grid + step count would break an explicit scheme.
        let n_time = 4;
        let dt = 0.5 / n_time as f64;
        let (cfl_limit, _, _) = cfl_max_dt(&problem, &grid, 0.5, 0.0);
        assert!(
            dt > cfl_limit,
            "test misconfigured: dt should exceed the explicit CFL bound"
        );

        let levels_template = ThetaStepper::implicit(n_time).time_levels(0.5);

        // Fully implicit (theta = 1.0): never gated.
        for stepper in [
            ThetaStepper::implicit(n_time),
            ThetaStepper::crank_nicolson(n_time),
            // custom theta exactly at the 0.5 boundary is unconditionally stable.
            ThetaStepper::custom(0.5, n_time),
        ] {
            let mut u = vec![1.0; grid.n_interior()];
            let res = stepper.step(
                &problem,
                &grid,
                &mut u,
                levels_template[0],
                levels_template[1],
                0,
            );
            assert!(
                res.is_ok(),
                "theta >= 0.5 is unconditionally stable and must not be CFL-gated"
            );
        }
    }

    /// Heat equation with a *time-dependent* diffusion that peaks **inside**
    /// the step interval `[0, 0.5]`: a tent function `a(t)` with `a(0.5) =
    /// a(0.0) = 0.05` at the endpoints and `a(0.25) = 1.0` at the midpoint.
    /// This mimics a local-volatility surface whose vol spikes part-way through a
    /// time step — a peak that endpoint-only sampling cannot see.
    struct TentDiffusion;

    impl TentDiffusion {
        /// Tent peaking at `t = 0.25`: 0.05 at t∈{0,0.5}, 1.0 at t=0.25.
        fn a(t: f64) -> f64 {
            let peak = 1.0_f64;
            let base = 0.05_f64;
            // Distance from the peak time, normalised to [0, 1] over a half-width.
            let d = (t - 0.25).abs() / 0.25;
            base + (peak - base) * (1.0 - d).max(0.0)
        }
    }

    impl PdeProblem1D for TentDiffusion {
        fn diffusion(&self, _x: f64, t: f64) -> f64 {
            Self::a(t)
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
        // Deliberately time-INhomogeneous.
        fn is_time_homogeneous(&self) -> bool {
            false
        }
    }

    /// [P6-2] The CFL bound for a time-dependent diffusion must be evaluated
    /// as the **max of the diffusion over the whole step interval**, not only
    /// at `t_from`.
    ///
    /// Failure mode being guarded: `theta_step` used to call
    /// `cfl_max_dt(.., t_from)` only. For [`TentDiffusion`] the diffusion at
    /// `t_from = 0.5` is `a = 0.05` (a loose CFL bound), but it spikes to
    /// `a = 1.0` at the step midpoint `t = 0.25` — a 20× tighter bound. A
    /// `t_from`-only check (and even a two-endpoint check, since both
    /// endpoints are `0.05`) under-samples the diffusion and lets an
    /// over-large explicit step through.
    ///
    /// The fixed code samples `t_from`, `t_to`, **and the midpoint** and uses
    /// the largest diffusion. Two assertions:
    ///   1. `cfl_max_dt` over the interval returns the midpoint-peak diffusion
    ///      `a = 1.0`, collapsing the bound from ≈ 0.99 to ≈ 0.049.
    ///   2. The explicit stepper rejects the over-large step with
    ///      [`Error::Internal`] citing that tighter bound.
    #[test]
    fn cfl_bound_uses_max_diffusion_over_step_interval_not_just_t_from() {
        let problem = TentDiffusion;
        // n = 11 over [0, pi]: dx = pi/10, dx^2 ≈ 0.0987.
        let grid = Grid1D::uniform(0.0, std::f64::consts::PI, 11).expect("valid grid");

        // A single explicit step over the whole interval [0, 0.5]: dt = 0.5.
        let t_from = 0.5_f64;
        let t_to = 0.0_f64;
        let dt = t_from - t_to;

        // Endpoint-only sampling sees a = 0.05 at BOTH ends → loose bound that
        // dt = 0.5 satisfies. (This is what the old t_from-only check did, and
        // even a naive two-endpoint check would miss the interior spike.)
        let (bound_endpoints, _, a_endpoint) = cfl_max_dt(&problem, &grid, t_from, t_from);
        assert!(
            (a_endpoint - 0.05).abs() < 1e-12,
            "at the endpoints the diffusion is 0.05, got {a_endpoint}"
        );
        assert!(
            dt < bound_endpoints,
            "precondition: endpoint diffusion gives a LOOSE CFL bound {bound_endpoints:e} \
             that dt={dt:e} satisfies — endpoint-only sampling passed the step"
        );

        // Interval sampling catches the midpoint spike a = 1.0 → tight bound.
        let (bound_interval, _, a_interval) = cfl_max_dt(&problem, &grid, t_from, t_to);
        assert!(
            (a_interval - 1.0).abs() < 1e-12,
            "interval-max diffusion should be the midpoint spike a=1.0, got {a_interval}"
        );
        assert!(
            dt > bound_interval,
            "the interval-max CFL bound {bound_interval:e} must be violated by dt={dt:e}"
        );

        // The explicit stepper must now reject the step. Under the old
        // t_from-only bound it was silently accepted despite the interior
        // diffusion spike exceeding the explicit stability limit.
        let stepper = ThetaStepper::explicit(1);
        let mut u: Vec<f64> = grid.points()[1..grid.n() - 1]
            .iter()
            .map(|&x| problem.terminal_condition(x))
            .collect();
        let result = stepper.step(&problem, &grid, &mut u, t_from, t_to, 0);
        match result {
            Err(Error::Internal(msg)) => {
                assert!(msg.contains("CFL stability violated"), "got: {msg}");
                assert!(
                    msg.contains("max diffusion |a| = 1e0"),
                    "the violation must cite the interval-max diffusion 1.0, got: {msg}"
                );
            }
            other => {
                panic!("expected CFL Internal error from the interval-max CFL bound, got {other:?}")
            }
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
