//! Time-stepping schemes for backward PDE evolution.
//!
//! Provides theta-scheme time stepping from Crank-Nicolson through backward Euler
//! and Damped Crank-Nicolson smoothing (implicit start + CN continuation) to eliminate
//! spurious oscillations near payoff discontinuities.

use super::grid::Grid1D;
use super::operator::TridiagOperator;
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
/// maturity, with optional Damped Crank-Nicolson start-up.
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
/// | [`ThetaStepper::damped_crank_nicolson`] | caller's | 0.5 | Implicit start, then Crank-Nicolson |
/// | [`ThetaStepper::custom`] | 0 | caller's | Finite theta in `[0.5, 1]` |
///
/// Damped Crank-Nicolson start-up eliminates the spurious oscillations that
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
        Self::damped_crank_nicolson(0, n_steps)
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

    /// Create a Damped Crank-Nicolson stepper: `implicit_steps` fully implicit steps at
    /// the start (near the terminal condition), then Crank-Nicolson for the
    /// remainder.
    ///
    /// # Arguments
    ///
    /// * `implicit_steps` - Number of initial fully implicit steps, counted by
    ///   the `step_index` passed to [`Self::step`] (typically 2–4).
    /// * `n_steps` - Total number of uniform time steps between maturity and
    ///   `t = 0`, including the implicit ones.
    pub fn damped_crank_nicolson(implicit_steps: usize, n_steps: usize) -> Self {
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
    ///   Damped Crank-Nicolson `implicit_steps` are taken fully implicitly. A caller that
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
        self.validate_count()?;
        let theta = self.theta_at(step_index);
        theta_step(problem, grid, u, (t_from, t_to), theta)
    }

    /// Theta used for step `step_index`: fully implicit during the Damped Crank-Nicolson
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
        self.validate_count()?;
        backward_time_levels(maturity, self.n_steps)
    }

    pub(super) fn validate_count(&self) -> Result<()> {
        if self.n_steps == 0 {
            return Err(Error::Validation(
                "PDE solve requires at least one time step, got n_steps = 0".into(),
            ));
        }
        if self.implicit_steps > self.n_steps {
            return Err(Error::Validation(
                "PDE needs at least one time step and damping within the step count".into(),
            ));
        }
        Ok(())
    }
}

/// Uniform backward levels including exact endpoints.
pub(super) fn backward_time_levels(maturity: f64, n: usize) -> Result<Vec<f64>> {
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
    let grid = finstack_quant_core::math::time_grid::TimeGrid::uniform(maturity, n)?;
    Ok(grid.get_times().iter().rev().copied().collect())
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
            bc.validate(grid.n_interior())?;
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
    if t_to < 0. || !dt.is_finite() || dt <= 0.0 || !theta.is_finite() {
        return Err(Error::Validation(format!(
            "invalid time step: dt = {dt:e} must be strictly positive (t_from={t_from:e}, t_to={t_to:e})"
        )));
    }

    let times = [t_from, t_to];
    validate_step_inputs(
        problem,
        grid,
        u,
        if theta >= 1. { &times[1..] } else { &times },
    )?;
    let n = grid.n_interior();

    // A fully implicit step never reads the operator at `t_from`.
    let explicit = theta < 1.0;
    let mut op = TridiagOperator::assemble(problem, grid, if explicit { t_from } else { t_to })?;

    with_step_scratch(2 * n, |buf| {
        let (rhs, out) = buf.split_at_mut(n);

        let beta = op.stage_weight(dt, 1. - theta);
        op.apply_explicit_into(beta, u, rhs);

        if explicit {
            op.assemble_into(problem, grid, t_to)?;
        }

        let alpha = op.stage_weight(dt, theta);
        op.add_implicit_corrections(alpha, rhs);
        op.solve_thomas_into(alpha, rhs, out)?;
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
        let doubled = backward_time_levels(1.0, 8).expect("refined uniform");
        assert_eq!(
            doubled,
            [1., 0.875, 0.75, 0.625, 0.5, 0.375, 0.25, 0.125, 0.]
        );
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

        // First sine mode at pi/2 after 0.5 time units, exp(-0.5).
        let error = (u[49] - 0.6065306597126334).abs();
        assert!(
            error < 0.005,
            "Implicit Euler midpoint error too large: {error:.6}"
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

        // Same analytical midpoint, on the 51-point grid.
        let error = (u[24] - 0.6065306597126334).abs();
        // CN should be much more accurate than implicit Euler with same grid
        assert!(error < 1e-4, "CN midpoint error too large: {error:.6e}");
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
    fn subnormal_width_retains_both_theta_contributions() {
        // MODELS-NUMERICAL-014 scalar reaction. At equal rates drift is
        // zero. Both half-interval contributions are 2^-52, although the
        // subnormal width cannot be halved as an independent f64.
        let model = super::super::BlackScholesPde::new(
            0.,
            -8.988_465_674_311_58e307,
            -8.988_465_674_311_58e307,
            1.,
            true,
        )
        .expect("pure reaction");
        let grid = Grid1D::uniform(-1., 2., 4).expect("unit spacing");
        let mut state = [1., 1.];
        ThetaStepper::crank_nicolson(1)
            .step(&model, &grid, &mut state, f64::from_bits(1), 0., 0)
            .expect("resolved adjustment");
        assert_eq!(state, [1.000_000_000_000_000_4; 2]);
    }

    #[test]
    fn degenerate_pivot_leaves_the_step_state_untouched() {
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
        assert_eq!(u, orig, "a failed step must not change its state");
    }
}
