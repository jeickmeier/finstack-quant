//! Time-stepping schemes for backward PDE evolution.
//!
//! Provides theta-scheme time stepping from Crank-Nicolson through backward Euler
//! and Rannacher smoothing (implicit start + CN continuation) to eliminate
//! spurious oscillations near payoff discontinuities.

use super::grid::Grid1D;
use super::operator::{
    TridiagOperator, apply_lower_boundary_row, apply_upper_boundary_row, check_pivot, node_stencil,
};
use super::problem::PdeProblem1D;
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::{Error, Result};
use std::cell::RefCell;

/// Maximum number of `f64` elements retained in the thread-local scratch buffer
/// for standalone [`ThetaStepper::step`] calls (128 KiB).
const STEP_TLS_SCRATCH_CAP: usize = 16_384;

/// Borrow a thread-local scratch buffer of `len` `f64`s, falling back to a local
/// allocation if `len` exceeds [`STEP_TLS_SCRATCH_CAP`] or on re-entrancy.
fn with_step_scratch<R>(len: usize, f: impl FnOnce(&mut [f64]) -> R) -> R {
    thread_local! {
        static SCRATCH: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
    }
    if len <= STEP_TLS_SCRATCH_CAP {
        return SCRATCH.with(|cell| {
            if let Ok(mut buf) = cell.try_borrow_mut() {
                if buf.len() < len {
                    buf.resize(len, 0.0);
                }
                f(&mut buf[..len])
            } else {
                let mut fallback = vec![0.0; len];
                f(&mut fallback)
            }
        });
    }
    let mut fallback = vec![0.0; len];
    f(&mut fallback)
}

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
    /// degenerate pivot. A nonpositive or nonfinite step width, unsupported
    /// or nonfinite boundary, or mismatched or nonfinite interior state is invalid.
    /// A nonfinite solution fails without overwriting the input state.
    pub fn step<P: PdeProblem1D + ?Sized>(
        &self,
        problem: &P,
        grid: &Grid1D,
        u: &mut [f64],
        t_from: f64,
        t_to: f64,
        step_index: usize,
    ) -> Result<()> {
        let theta = self.theta_at(step_index);
        theta_step(problem, grid, u, (t_from, t_to), theta)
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
    /// * `maturity` - Finite positive time to maturity in years, split into
    ///   `n_steps` equal intervals.
    ///
    /// # Errors
    ///
    /// Rejects invalid maturity, zero steps, indistinguishable levels or a
    /// grid exceeding 512,000,000 bytes. Allocation failure returns an error.
    pub fn time_levels(&self, maturity: f64) -> Result<Vec<f64>> {
        backward_time_levels(maturity, self.n_steps, false)
    }
}

/// Uniform backward levels, or square-root spacing in time to expiry
/// to resolve the fast-moving American exercise boundary.
pub(super) fn backward_time_levels(maturity: f64, n: usize, graded: bool) -> Result<Vec<f64>> {
    const MAX_LEVELS: usize = MAX_WORKSPACE_BYTES / size_of::<f64>();
    if !maturity.is_finite() || maturity <= 0.0 {
        return Err(Error::Validation(format!(
            "PDE solve requires a strictly positive maturity, got {maturity:e}"
        )));
    }
    if n == 0 {
        return Err(Error::Validation(
            "PDE solve requires at least one time step, got n_steps = 0".into(),
        ));
    }
    // Bound the count before adding the terminal level or converting to f64.
    if n >= MAX_LEVELS {
        return Err(Error::Validation(format!(
            "PDE time levels exceed the {MAX_WORKSPACE_BYTES} byte workspace"
        )));
    }
    if maturity.to_bits() < n as u64 {
        return Err(Error::Validation("too few distinct PDE time levels".into()));
    }
    let mut levels = Vec::new();
    levels
        .try_reserve_exact(n + 1)
        .map_err(|e| Error::Internal(format!("cannot reserve PDE time levels: {e}")))?;
    levels.push(maturity);
    let dt = maturity / n as f64;
    for i in 1..n {
        let t = if graded {
            let s = i as f64 / n as f64;
            maturity * (1.0 - s * s)
        } else {
            maturity - i as f64 * dt
        };
        if !(t > 0.0 && t < levels[i - 1]) {
            return Err(Error::Validation(format!(
                "invalid PDE time level at step {i}"
            )));
        }
        levels.push(t);
    }
    levels.push(0.0);
    Ok(levels)
}

/// Fused streaming assembly + exact-division Thomas solve for a fully implicit
/// (`theta == 1.0`, `beta == 0.0`) standalone step on `n >= 2` interior nodes.
///
/// Leaves `u` untouched if any pivot is degenerate and produces results
/// bit-identical to assembling [`TridiagOperator`] and calling `solve_thomas`.
pub(super) fn fused_implicit_step<P: PdeProblem1D + ?Sized>(
    problem: &P,
    grid: &Grid1D,
    u: &mut [f64],
    t_to: f64,
    alpha: f64,
) -> Result<()> {
    let n = grid.n_interior();
    debug_assert!(n >= 2);
    debug_assert_eq!(u.len(), n);
    let pts = grid.points();

    with_step_scratch(3 * n, |buf| {
        let (d, rest) = buf.split_at_mut(n);
        let (c_upper, y_fwd) = rest.split_at_mut(n);

        // Row k = 0 (grid index 1)
        let (mut d_prev, mut c_prev, mut y_prev) = {
            let x = pts[1];
            let h_m = pts[1] - pts[0];
            let h_p = pts[2] - pts[1];
            let (mut lo, mi, mut up) = node_stencil(
                problem.diffusion(x, t_to),
                problem.convection(x, t_to),
                h_m,
                h_p,
            );
            let mut main0 = mi + problem.reaction(x, t_to);
            let src0 = problem.source(x, t_to);
            let (_scale, bc_lower_rhs) = apply_lower_boundary_row(
                problem.lower_boundary(t_to),
                &mut lo,
                &mut main0,
                &mut up,
                n,
                grid,
            );

            let mut rhs0 = u[0] + 0.0;
            if src0 != 0.0 {
                rhs0 += alpha * src0;
            }
            rhs0 += alpha * bc_lower_rhs;

            let d0 = 1.0 - alpha * main0;
            check_pivot(d0, 1.0, alpha * main0, 0, n)?;
            let c0 = -alpha * up;
            d[0] = d0;
            c_upper[0] = c0;
            y_fwd[0] = rhs0;
            (d0, c0, rhs0)
        };

        // Interior rows k = 1..n - 1 (grid index k + 1)
        for k in 1..n - 1 {
            let i = k + 1;
            let x = pts[i];
            let h_m = pts[i] - pts[i - 1];
            let h_p = pts[i + 1] - pts[i];
            let (lo, mi, up) = node_stencil(
                problem.diffusion(x, t_to),
                problem.convection(x, t_to),
                h_m,
                h_p,
            );
            let main_k = mi + problem.reaction(x, t_to);
            let src_k = problem.source(x, t_to);

            let mut rhs_k = u[k] + 0.0;
            if src_k != 0.0 {
                rhs_k += alpha * src_k;
            }

            let a_k = -alpha * lo;
            let w = a_k / d_prev;
            let diag = 1.0 - alpha * main_k;
            let off = w * c_prev;
            let d_k = diag - off;
            check_pivot(d_k, diag, off, k, n)?;
            let y_k = rhs_k - w * y_prev;
            let c_k = -alpha * up;

            d[k] = d_k;
            c_upper[k] = c_k;
            y_fwd[k] = y_k;
            d_prev = d_k;
            c_prev = c_k;
            y_prev = y_k;
        }

        // Last row k = n - 1 (grid index n)
        {
            let x = pts[n];
            let h_m = pts[n] - pts[n - 1];
            let h_p = pts[n + 1] - pts[n];
            let (mut lo, mi, mut up) = node_stencil(
                problem.diffusion(x, t_to),
                problem.convection(x, t_to),
                h_m,
                h_p,
            );
            let mut main_last = mi + problem.reaction(x, t_to);
            let src_last = problem.source(x, t_to);
            let (_scale, bc_upper_rhs) = apply_upper_boundary_row(
                problem.upper_boundary(t_to),
                &mut lo,
                &mut main_last,
                &mut up,
                n,
                grid,
            );

            let mut rhs_last = u[n - 1] + 0.0;
            if src_last != 0.0 {
                rhs_last += alpha * src_last;
            }
            rhs_last += alpha * bc_upper_rhs;

            let a_last = -alpha * lo;
            let w = a_last / d_prev;
            let diag = 1.0 - alpha * main_last;
            let off = w * c_prev;
            let d_last = diag - off;
            check_pivot(d_last, diag, off, n - 1, n)?;
            let y_last = rhs_last - w * y_prev;
            d[n - 1] = d_last;
            y_fwd[n - 1] = y_last;
        }

        // Reuse the forward scratch so a nonfinite source or overflow
        // cannot publish a partially solved state.
        y_fwd[n - 1] /= d[n - 1];
        for k in (0..n - 1).rev() {
            y_fwd[k] = (y_fwd[k] - c_upper[k] * y_fwd[k + 1]) / d[k];
        }
        commit_step(u, y_fwd)
    })
}

fn commit_step(state: &mut [f64], solved: &[f64]) -> Result<()> {
    if solved.iter().any(|x| !x.is_finite()) {
        return Err(Error::Validation("non-finite PDE step result".into()));
    }
    state.copy_from_slice(solved);
    Ok(())
}

/// Shared admission for the standalone step and the full solver. Check both
/// ends of each transition before any numerical kernel can mutate the state.
pub(super) fn validate_step_inputs<P: PdeProblem1D + ?Sized>(
    problem: &P,
    grid: &Grid1D,
    u: &[f64],
    levels: &[f64],
) -> Result<()> {
    use super::boundary::BoundaryCondition;
    if u.len() != grid.n_interior() {
        return Err(Error::Validation(format!(
            "PDE state has {} values for {} interior nodes",
            u.len(),
            grid.n_interior()
        )));
    }
    if u.iter().any(|value| !value.is_finite()) {
        return Err(Error::Validation(
            "PDE interior values must be finite".into(),
        ));
    }
    for &t in levels {
        for (edge, bc) in [
            ("lower", problem.lower_boundary(t)),
            ("upper", problem.upper_boundary(t)),
        ] {
            match bc {
                BoundaryCondition::Degenerate => {
                    return Err(Error::Validation(format!(
                        "degenerate boundary condition rejected on the {edge} edge: the 1D solver does not solve edge nodes"
                    )));
                }
                BoundaryCondition::Dirichlet(g) | BoundaryCondition::Neumann(g)
                    if !g.is_finite() =>
                {
                    return Err(Error::Validation(format!(
                        "non-finite {edge} boundary at time {t}"
                    )));
                }
                _ => {}
            }
        }
    }
    Ok(())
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
/// Returns [`Error::Validation`] if `dt = t_from - t_to` is not
/// strictly positive (a non-positive maturity or a degenerate time grid).
fn theta_step<P: PdeProblem1D + ?Sized>(
    problem: &P,
    grid: &Grid1D,
    u: &mut [f64],
    (t_from, t_to): (f64, f64),
    theta: f64,
) -> Result<()> {
    let dt = t_from - t_to;
    if !dt.is_finite() || dt <= 0.0 || !theta.is_finite() {
        return Err(Error::Validation(format!(
            "invalid time step: dt = {dt:e} must be strictly positive (t_from={t_from:e}, t_to={t_to:e})"
        )));
    }

    validate_step_inputs(problem, grid, u, &[t_from, t_to])?;
    let beta = (1.0 - theta) * dt;
    let alpha = theta * dt;
    let n = grid.n_interior();

    if beta == 0.0 && n >= 2 {
        return fused_implicit_step(problem, grid, u, t_to, alpha);
    }

    let is_homogeneous = problem.is_time_homogeneous();
    let mut op = TridiagOperator::assemble(problem, grid, t_from);

    with_step_scratch(3 * n, |buf| {
        let (rhs, rest) = buf.split_at_mut(n);
        let (out, scratch) = rest.split_at_mut(n);

        op.apply_explicit_into(beta, u, rhs);

        if is_homogeneous {
            op.set_boundary_rhs(problem.lower_boundary(t_to), problem.upper_boundary(t_to));
        } else {
            op.assemble_into(problem, grid, t_to);
        }

        op.add_implicit_corrections(alpha, rhs);
        op.solve_thomas_into(alpha, rhs, out, scratch)?;
        commit_step(u, out)
    })
}

#[cfg(test)]
mod tests {
    use super::super::boundary::BoundaryCondition;
    use super::*;

    #[test]
    fn time_levels_reject_excessive_storage_and_unresolved_steps() {
        use crate::pde::McsStepper;

        // The final zero needs one more f64 than the number of steps.
        for n in [0, 64_000_000, usize::MAX] {
            assert!(ThetaStepper::implicit(n).time_levels(1.0).is_err());
            assert!(McsStepper::new(n).time_levels(1.0).is_err());
        }
        for maturity in [0.0, -1.0, f64::INFINITY, f64::NAN, f64::from_bits(1)] {
            assert!(ThetaStepper::implicit(2).time_levels(maturity).is_err());
            assert!(McsStepper::new(2).time_levels(maturity).is_err());
        }
    }

    #[test]
    fn time_levels_preserve_exact_exercise_knots_and_endpoints() {
        let uniform = ThetaStepper::implicit(4).time_levels(1.0).expect("uniform");
        assert_eq!(uniform, [1.0, 0.75, 0.5, 0.25, 0.0]);
        let graded = backward_time_levels(1.0, 4, true).expect("graded");
        assert_eq!(graded, [1.0, 0.9375, 0.75, 0.4375, 0.0]);
    }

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
    fn standalone_steps_reject_wrong_shape_and_unsupported_edges_before_mutation() {
        struct InvalidEdge;
        impl PdeProblem1D for InvalidEdge {
            fn diffusion(&self, _: f64, _: f64) -> f64 {
                1.0
            }
            fn convection(&self, _: f64, _: f64) -> f64 {
                0.0
            }
            fn reaction(&self, _: f64, _: f64) -> f64 {
                0.0
            }
            fn terminal_condition(&self, _: f64) -> f64 {
                0.0
            }
            fn lower_boundary(&self, t: f64) -> BoundaryCondition {
                if t == 0.0 {
                    BoundaryCondition::Degenerate
                } else {
                    BoundaryCondition::Dirichlet(0.0)
                }
            }
            fn upper_boundary(&self, _: f64) -> BoundaryCondition {
                BoundaryCondition::Dirichlet(0.0)
            }
        }
        let grid = Grid1D::uniform(0.0, 1.0, 4).unwrap();
        for stepper in [ThetaStepper::implicit(1), ThetaStepper::crank_nicolson(1)] {
            for length in [1, 3] {
                let mut state = vec![1.0; length];
                assert!(
                    stepper
                        .step(&HeatSinProblem, &grid, &mut state, 1.0, 0.0, 0)
                        .is_err()
                );
                assert_eq!(state, vec![1.0; length]);
            }
            let mut invalid = [f64::INFINITY, 2.0];
            assert!(
                stepper
                    .step(&HeatSinProblem, &grid, &mut invalid, 1.0, 0.0, 0)
                    .is_err()
            );
            assert_eq!(invalid, [f64::INFINITY, 2.0]);
            let mut state = [1.0, 2.0];
            assert!(
                stepper
                    .step(&InvalidEdge, &grid, &mut state, 1.0, 0.0, 0)
                    .is_err()
            );
            assert_eq!(state, [1.0, 2.0]);
        }
    }

    #[test]
    fn nonfinite_source_cannot_publish_or_overwrite_the_step_state() {
        struct BadSource;
        impl PdeProblem1D for BadSource {
            fn diffusion(&self, _: f64, _: f64) -> f64 {
                1.0
            }
            fn convection(&self, _: f64, _: f64) -> f64 {
                0.0
            }
            fn reaction(&self, _: f64, _: f64) -> f64 {
                0.0
            }
            fn source(&self, _: f64, _: f64) -> f64 {
                f64::NAN
            }
            fn terminal_condition(&self, _: f64) -> f64 {
                1.0
            }
            fn lower_boundary(&self, _: f64) -> BoundaryCondition {
                BoundaryCondition::Dirichlet(0.0)
            }
            fn upper_boundary(&self, _: f64) -> BoundaryCondition {
                BoundaryCondition::Dirichlet(0.0)
            }
        }
        let grid = Grid1D::uniform(0.0, 1.0, 4).expect("grid");
        for stepper in [ThetaStepper::implicit(1), ThetaStepper::crank_nicolson(1)] {
            let mut state = [1.0, 2.0];
            assert!(
                stepper
                    .step(&BadSource, &grid, &mut state, 1.0, 0.0, 0)
                    .is_err()
            );
            assert_eq!(state, [1.0, 2.0]);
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

        let levels = stepper.time_levels(t_mat).expect("valid time levels");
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

        let levels = stepper.time_levels(t_mat).expect("valid time levels");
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

    #[test]
    fn fused_implicit_step_matches_unfused_bit_for_bit_and_preserves_u_on_pivot_error() {
        struct General1D {
            lower: BoundaryCondition,
            upper: BoundaryCondition,
            diff: f64,
            react: f64,
        }
        impl PdeProblem1D for General1D {
            fn diffusion(&self, _x: f64, _t: f64) -> f64 {
                self.diff
            }
            fn convection(&self, x: f64, _t: f64) -> f64 {
                0.05 - 0.02 * x
            }
            fn reaction(&self, _x: f64, _t: f64) -> f64 {
                self.react
            }
            fn source(&self, x: f64, t: f64) -> f64 {
                0.25 * (x + t)
            }
            fn terminal_condition(&self, x: f64) -> f64 {
                x.sin() + 1.5
            }
            fn lower_boundary(&self, _t: f64) -> BoundaryCondition {
                self.lower
            }
            fn upper_boundary(&self, _t: f64) -> BoundaryCondition {
                self.upper
            }
        }

        let bcs = [
            BoundaryCondition::Dirichlet(0.75),
            BoundaryCondition::Neumann(-0.2),
            BoundaryCondition::Linear,
            BoundaryCondition::LinearInExp,
        ];
        for n in [1_usize, 2, 17, 200] {
            let grid = Grid1D::sinh_concentrated(-1.0, 1.5, n + 2, 0.2, 0.25).expect("grid");
            let u0: Vec<f64> = grid.points()[1..=n]
                .iter()
                .map(|&x| x.sin() + 1.5)
                .collect();
            let dt = 0.02;
            for lower in bcs {
                for upper in bcs {
                    let prob = General1D {
                        lower,
                        upper,
                        diff: 0.04,
                        react: -0.03,
                    };
                    let mut u_step = u0.clone();
                    ThetaStepper::implicit(1)
                        .step(&prob, &grid, &mut u_step, dt, 0.0, 0)
                        .expect("implicit step");

                    let op = TridiagOperator::assemble(&prob, &grid, 0.0);
                    let mut rhs = op.apply_explicit(0.0, &u0);
                    op.add_implicit_corrections(dt, &mut rhs);
                    let u_ref = op.solve_thomas(dt, &rhs).expect("reference solve");

                    assert!(
                        u_step
                            .iter()
                            .map(|v| v.to_bits())
                            .eq(u_ref.iter().map(|v| v.to_bits())),
                        "mismatch at n={n}, ({lower:?}, {upper:?})"
                    );
                }
            }
        }

        // Degenerate pivot: diff = 0, conv = 0, react = 1.0, alpha = 1.0 => d[0] = 1 - 1*1 = 0.
        let deg_grid = Grid1D::uniform(0.0, 1.0, 6).expect("grid");
        struct ZeroConvDegenerate;
        impl PdeProblem1D for ZeroConvDegenerate {
            fn diffusion(&self, _x: f64, _t: f64) -> f64 {
                0.0
            }
            fn convection(&self, _x: f64, _t: f64) -> f64 {
                0.0
            }
            fn reaction(&self, _x: f64, _t: f64) -> f64 {
                1.0
            }
            fn terminal_condition(&self, _x: f64) -> f64 {
                1.0
            }
            fn lower_boundary(&self, _t: f64) -> BoundaryCondition {
                BoundaryCondition::Dirichlet(0.0)
            }
            fn upper_boundary(&self, _t: f64) -> BoundaryCondition {
                BoundaryCondition::Dirichlet(0.0)
            }
        }
        let orig = vec![1.0, 2.0, 3.0, 4.0];
        let mut u = orig.clone();
        let err =
            ThetaStepper::implicit(1).step(&ZeroConvDegenerate, &deg_grid, &mut u, 1.0, 0.0, 0);
        assert!(matches!(err, Err(Error::Internal(ref m)) if m.contains("degenerate pivot")));
        assert_eq!(
            u, orig,
            "u must remain untouched when fused_implicit_step fails"
        );
    }
}
