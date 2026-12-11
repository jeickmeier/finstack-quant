//! Modified Craig-Sneyd (MCS) ADI time-stepping for 2D PDEs.
//!
//! Implements the Modified Craig-Sneyd (MCS) scheme of In 't Hout & Welfert
//! (2009) for solving 2D convection-diffusion-reaction PDEs with a mixed
//! (cross-derivative) term. Each time step splits into fractional steps along
//! each spatial direction; the cross-derivative term is treated explicitly.
//!
//! # Algorithm
//!
//! Write the spatial operator as `F = F_0 + F_1 + F_2`, where `F_0` is the
//! mixed (cross-derivative) term `A_xy`, `F_1` is the x-direction term `A_x`,
//! and `F_2` is the y-direction term `A_y`. With a fixed parameter `theta`,
//! one MCS step from `u^n` (at `t_n`) to `u^{n+1}` (at `t_{n+1}`) is
//! (In 't Hout & Welfert 2009; In 't Hout & Mishra 2010, eq. 1.4):
//!
//! ```text
//! Y_0   = u^n + dt * F(t_n, u^n)                                  [predictor]
//! Y_j   = Y_{j-1} + theta*dt * (F_j(t_{n+1},Y_j) - F_j(t_n,u^n))   j = 1,2
//! Yhat0 = Y_0 + theta*dt * (F_0(t_{n+1},Y_2) - F_0(t_n,u^n))       [mixed corr.]
//! Ytld0 = Yhat0 + (1/2 - theta)*dt * (F(t_{n+1},Y_2) - F(t_n,u^n)) [MCS corr.]
//! Ytld_j = Ytld_{j-1} + theta*dt * (F_j(t_{n+1},Ytld_j) - F_j(t_n,u^n))  j = 1,2
//! u^{n+1} = Ytld_2
//! ```
//!
//! The `Y_j` lines (first predictor plus two implicit unidirectional
//! correctors) alone are the first-order Douglas scheme. The `Yhat0`
//! mixed-term corrector plus the second pair of implicit sweeps `Ytld_j`
//! upgrade Douglas to the second-order MCS scheme. With `theta = 1/2` the
//! `Ytld0` line vanishes and MCS reduces to the plain Craig-Sneyd (CS) scheme.
//!
//! # Stability and the choice of `theta`
//!
//! The corrector-less Douglas scheme is unconditionally stable only for
//! `theta >= 1/2`; at smaller `theta` it is inadmissible even for pure
//! diffusion. The MCS corrector lowers the admissible bound: the MCS scheme is
//! unconditionally stable (von Neumann) for `theta >= 1/3` in the pure
//! 2D-diffusion case, and for `theta >= 2/5` in the general
//! convection-diffusion case (In 't Hout & Mishra 2010). This stepper uses
//! `theta = 1/3`: it is second-order accurate and is the standard literature
//! choice for the Heston PDE (In 't Hout & Foulon 2010). The `2/5` bound is a
//! worst-case convection-diffusion result; for the Heston PDE `1/3` remains
//! stable in practice because the implicit start damps the non-smooth payoff,
//! the Péclet numbers are modest (the convection terms `r - q - v/2` and
//! `kappa(theta - v)` are mild), and the mixed term is diffusion-like.
//!
//! The implicit sweeps are tridiagonal solves reusing the 1D Thomas algorithm.
//!
//! # References
//!
//! - In 't Hout, K. J. & Welfert, B. D. (2009). "Unconditional stability of
//!   second-order ADI schemes applied to multi-dimensional diffusion equations
//!   with mixed derivative terms." *Applied Numerical Mathematics*, 59(3-4). `docs/REFERENCES.md#in-t-hout-welfert-2009`
//! - In 't Hout, K. J. & Mishra, C. (2010). "Stability of the Modified
//!   Craig-Sneyd scheme for two-dimensional convection-diffusion equations
//!   with mixed derivative term." (arXiv:1011.6528) — gives the MCS scheme in
//!   the form (eq. 1.4) reproduced above. `docs/REFERENCES.md#in-t-hout-welfert-2009`
//! - Craig, I. J. D. & Sneyd, A. D. (1988). "An alternating-direction implicit
//!   scheme for parabolic equations with mixed derivatives."

use super::grid2d::Grid2D;
use super::operator2d::{Operators2D, SolvedRows, apply_cross_derivative};
use super::problem2d::PdeProblem2D;
use super::solver::boundary_value;
use finstack_quant_core::{Error, Result};

/// Reusable per-step scratch buffers for the Modified Craig-Sneyd ADI stepper.
///
/// Sized to the largest grid the caller intends to step. Reusing this across
/// timesteps (and across grids of identical shape) lets `Solver2D` skip
/// per-step allocations in [`McsStepper::step`].
#[derive(Clone, Default)]
pub struct AdiWorkBuffers {
    x_line: Vec<f64>,
    y_line: Vec<f64>,
    line_out: Vec<f64>,
    rhs_buf: Vec<f64>,
    /// Modified-diagonal scratch for the per-line Thomas solves.
    thomas_scratch: Vec<f64>,
    /// Predictor `Y_0` (interior).
    y0: Vec<f64>,
    /// First x-sweep result `Y_1` (interior).
    y1: Vec<f64>,
    /// First y-sweep result `Y_2` (interior).
    y2: Vec<f64>,
    /// MCS corrector iterate `Ytld` (interior): `Ytld_0`, then `Ytld_1`.
    ytld: Vec<f64>,
    /// `F_1(t_n, u^n) = A_x * u^n` (interior).
    ax_u: Vec<f64>,
    /// `F_2(t_n, u^n) = A_y * u^n` (interior).
    ay_u: Vec<f64>,
    /// `F_1(t_{n+1}, Y_2) = A_x * Y_2` (interior), for the MCS corrector.
    ax_y2: Vec<f64>,
    /// `F_2(t_{n+1}, Y_2) = A_y * Y_2` (interior), for the MCS corrector.
    ay_y2: Vec<f64>,
    /// `F_0(t_n, u^n)`: cross-derivative term at `u^n` (interior).
    cross: Vec<f64>,
    /// `F_0(t_{n+1}, Y_2)`: cross-derivative term at `Y_2` (interior).
    cross_y2: Vec<f64>,
    /// Cached 2D operators when `problem.is_time_homogeneous()` is `true`.
    cached_ops: Option<Operators2D>,
}

impl AdiWorkBuffers {
    /// Pre-allocate buffers for stepping `problem` on `grid`.
    ///
    /// # Arguments
    ///
    /// * `problem` - PDE whose lower y-edge condition decides whether that
    ///   edge is solved with the interior.
    /// * `grid` - Tensor-product grid the buffers are sized to.
    pub fn for_problem<P: PdeProblem2D + ?Sized>(problem: &P, grid: &Grid2D) -> Self {
        let nx_int = grid.nx_interior();
        let ny_int = SolvedRows::of(problem, grid).count;
        let interior = nx_int * ny_int;
        let line_max = nx_int.max(ny_int);
        Self {
            x_line: vec![0.0; nx_int],
            y_line: vec![0.0; ny_int],
            line_out: vec![0.0; line_max],
            rhs_buf: vec![0.0; line_max],
            thomas_scratch: vec![0.0; line_max],
            y0: vec![0.0; interior],
            y1: vec![0.0; interior],
            y2: vec![0.0; interior],
            ytld: vec![0.0; interior],
            ax_u: vec![0.0; interior],
            ay_u: vec![0.0; interior],
            ax_y2: vec![0.0; interior],
            ay_y2: vec![0.0; interior],
            cross: vec![0.0; interior],
            cross_y2: vec![0.0; interior],
            cached_ops: None,
        }
    }
}

/// Default MCS `theta`: second-order accurate and unconditionally stable for
/// `theta >= 1/3` (pure diffusion) / `theta >= 2/5` (general
/// convection-diffusion), per In 't Hout & Mishra (2010). `1/3` is the
/// standard choice for the Heston PDE.
const MCS_THETA: f64 = 1.0 / 3.0;

// NOTE: the former `check_peclet` global rejection (with its
// `MCS_PECLET_MAX = 4` ceiling) was removed when the unidirectional
// operators gained a per-node monotone upwind switch
// (`operator::node_stencil`): convection-dominated cells now assemble a
// first-order upwind convection stencil instead of a sign-flipped central
// one, so the `theta = 1/3` MCS scheme stays within its stable envelope for
// any convection strength and no solve needs to be rejected.

/// Modified Craig-Sneyd (MCS) ADI time stepper for 2D problems.
///
/// Uses `theta = 1/3` (MCS theta). Optional start-up damping replaces initial
/// intervals with pairs of factorized implicit-Euler halfsteps; the mixed
/// derivative remains explicit in these first-order split steps.
///
/// The type name is retained for API stability; the implemented scheme is the
/// Modified Craig-Sneyd scheme (plain Craig-Sneyd is the `theta = 1/2` special
/// case — see the module documentation).
pub struct McsStepper {
    /// MCS `theta` parameter for the implicit weight.
    theta: f64,
    /// Number of initial intervals using two implicit-Euler split halfsteps.
    implicit_start_steps: usize,
    /// Total number of time steps.
    n_steps: usize,
    /// Whether to apply the MCS corrector stages (`Yhat0` / `Ytld_j`).
    ///
    /// Always `true` in production: the full Modified Craig-Sneyd scheme.
    /// A test-only constructor sets this `false` to obtain the bare Douglas
    /// scheme, used to demonstrate that the corrector is what makes
    /// `theta = 1/3` an admissible, second-order-accurate scheme (bare Douglas
    /// is only unconditionally stable for `theta >= 1/2`).
    apply_mcs_corrector: bool,
}

impl McsStepper {
    /// Modified Craig-Sneyd ADI stepper with the standard `theta = 1/3`.
    ///
    /// # Arguments
    ///
    /// * `n_steps` - Number of uniform time steps used to march from the
    ///   terminal condition back to `t = 0`; must be at least 1 for
    ///   [`Solver2D::solve`](super::Solver2D::solve) to succeed.
    pub fn new(n_steps: usize) -> Self {
        Self {
            theta: MCS_THETA,
            implicit_start_steps: 0,
            n_steps,
            apply_mcs_corrector: true,
        }
    }

    /// Modified Craig-Sneyd with implicit-Euler split start-up damping.
    ///
    /// Each initial interval is replaced by two halfsteps satisfying
    /// `(I - h A_x)(I - h A_y) u_new = u_old + h A_xy u_old`, including
    /// the implicit source and boundary contributions. The directional
    /// solves damp stiff payoff modes. This is first-order directional
    /// splitting, with an explicit mixed derivative, rather than a fully
    /// coupled backward-Euler solve. Subsequent intervals use standard MCS.
    ///
    /// # Arguments
    ///
    /// * `implicit_start` - Number of initial intervals replaced by two
    ///   implicit-Euler split halfsteps; `0` disables damping.
    /// * `n_steps` - Total number of uniform time steps (including the
    ///   `implicit_start` smoothing steps) used to march from the terminal
    ///   condition back to `t = 0`; must be at least 1.
    pub fn with_damping(implicit_start: usize, n_steps: usize) -> Self {
        Self {
            theta: MCS_THETA,
            implicit_start_steps: implicit_start,
            n_steps,
            apply_mcs_corrector: true,
        }
    }

    /// Test-only: bare Douglas scheme (predictor + two implicit unidirectional
    /// correctors, no MCS corrector) with a caller-chosen `theta`.
    ///
    /// The corrector-less Douglas scheme is unconditionally stable only for
    /// `theta >= 1/2`; at `theta = 1/3` it is an inadmissible (unstable) scheme
    /// even for pure diffusion. Tests use both values: `theta = 1/3` to show
    /// that `theta = 1/3` is inadmissible *without* the MCS corrector, and
    /// `theta = 1/2` (a legitimate scheme) as an accuracy baseline for MCS.
    #[cfg(test)]
    pub(super) fn douglas_for_test(theta: f64, n_steps: usize) -> Self {
        Self {
            theta,
            implicit_start_steps: 0,
            n_steps,
            apply_mcs_corrector: false,
        }
    }

    /// Total number of time steps.
    pub fn n_steps(&self) -> usize {
        self.n_steps
    }

    /// Generate time levels from maturity backward to 0.
    ///
    /// # Arguments
    ///
    /// * `maturity` - Terminal time in years, divided into this stepper's equal time intervals.
    pub fn time_levels(&self, maturity: f64) -> Vec<f64> {
        super::stepper::backward_time_levels(maturity, self.n_steps)
    }

    /// Execute one Modified Craig-Sneyd ADI step from `t_from` to `t_to`
    /// (backward), reusing caller-owned scratch buffers.
    ///
    /// `u_full` is the full (boundary-inclusive) solution of length `nx * ny`.
    /// `u_int` is the solved part of it, row-major over the interior x-nodes
    /// and the solved y-levels. Both are updated in place.
    ///
    /// Returns [`Error::Validation`] for a non-positive `dt` or
    /// [`Error::Internal`] for a degenerate tridiagonal solve.
    ///
    /// # Arguments
    ///
    /// * `problem` - PDE problem supplying coefficients, payoff data, and boundary conditions.
    /// * `grid` - Numerical grid defining the state-space discretization.
    /// * `(u_full, u_int)` - Full PDE solution buffer including boundary
    ///   nodes, and interior PDE solution buffer excluding boundary nodes.
    /// * `(t_from, t_to)` - Start and end time of the backward PDE step in
    ///   model-year units.
    /// * `step_index` - Zero-based index of the current numerical time step.
    /// * `buffers` - Reusable work buffers sized for the supplied numerical grid.
    pub(crate) fn step<P: PdeProblem2D + ?Sized>(
        &self,
        problem: &P,
        grid: &Grid2D,
        (u_full, u_int): (&mut [f64], &mut [f64]),
        (t_from, t_to): (f64, f64),
        step_index: usize,
        buffers: &mut AdiWorkBuffers,
    ) -> Result<()> {
        let dt = t_from - t_to;
        // A non-positive or non-finite dt would otherwise propagate as silent
        // NaN / inf in release builds (the previous `debug_assert` was
        // compiled out). The `is_finite` check also rejects a NaN dt.
        if !dt.is_finite() || dt <= 0.0 {
            return Err(Error::Validation(format!(
                "invalid time step: dt = {dt:e} must be strictly positive (t_from={t_from:e}, t_to={t_to:e})"
            )));
        }

        if step_index < self.implicit_start_steps {
            let midpoint = t_to + 0.5 * dt;
            self.step_interval(
                problem,
                grid,
                (u_full, u_int),
                (t_from, midpoint),
                true,
                buffers,
            )?;
            self.step_interval(
                problem,
                grid,
                (u_full, u_int),
                (midpoint, t_to),
                true,
                buffers,
            )
        } else {
            self.step_interval(
                problem,
                grid,
                (u_full, u_int),
                (t_from, t_to),
                false,
                buffers,
            )
        }
    }

    /// March one MCS interval or one factorized implicit-Euler damping halfstep.
    fn step_interval<P: PdeProblem2D + ?Sized>(
        &self,
        problem: &P,
        grid: &Grid2D,
        (u_full, u_int): (&mut [f64], &mut [f64]),
        (t_from, t_to): (f64, f64),
        damping: bool,
        buffers: &mut AdiWorkBuffers,
    ) -> Result<()> {
        let dt = t_from - t_to;
        if !dt.is_finite() || dt <= 0.0 {
            return Err(Error::Validation(format!(
                "invalid time step: dt = {dt:e} must be strictly positive (t_from={t_from:e}, t_to={t_to:e})"
            )));
        }

        // Convection-dominated cells are handled inside the unidirectional
        // operator assembly (`operator::node_stencil`): wherever the cell
        // Péclet exceeds 1 the convection term switches to the monotone
        // first-order upwind stencil, so no global Péclet rejection is
        // needed — strongly mean-reverting problems (large Heston `κ`) solve
        // with locally reduced order instead of erroring out.
        let theta = if damping { 1.0 } else { self.theta };

        let nx_int = grid.nx_interior();
        let rows = SolvedRows::of(problem, grid);
        let ny_int = rows.count;

        let interior = nx_int * ny_int;

        let AdiWorkBuffers {
            x_line,
            y_line,
            line_out,
            rhs_buf,
            thomas_scratch,
            y0,
            y1,
            y2,
            ytld,
            ax_u,
            ay_u,
            ax_y2,
            ay_y2,
            cross,
            cross_y2,
            cached_ops,
        } = buffers;

        let ops_from_owned;
        let ops_to_owned;
        let ops_impl = if problem.is_time_homogeneous() {
            let cached =
                cached_ops.get_or_insert_with(|| Operators2D::assemble(problem, grid, t_from));
            cached.set_boundary_rhs(problem, grid, t_from);
            // F_0(t_n, u^n): the mixed (cross-derivative) term applied to u^n.
            apply_cross_derivative(cross, &cached.cross_deriv, u_full, grid, rows);
            // F_1(t_n, u^n) = A_x * u^n  (for each y-line).
            apply_x_operator(cached, u_int, nx_int, ny_int, x_line, line_out, ax_u);
            // F_2(t_n, u^n) = A_y * u^n  (for each x-line).
            apply_y_operator(cached, u_int, nx_int, ny_int, y_line, line_out, ay_u);
            cached.set_boundary_rhs(problem, grid, t_to);
            &*cached
        } else {
            ops_from_owned = Operators2D::assemble(problem, grid, t_from);
            ops_to_owned = Operators2D::assemble(problem, grid, t_to);
            // F_0(t_n, u^n): the mixed (cross-derivative) term applied to u^n.
            apply_cross_derivative(cross, &ops_from_owned.cross_deriv, u_full, grid, rows);
            // F_1(t_n, u^n) = A_x * u^n  (for each y-line).
            apply_x_operator(
                &ops_from_owned,
                u_int,
                nx_int,
                ny_int,
                x_line,
                line_out,
                ax_u,
            );
            // F_2(t_n, u^n) = A_y * u^n  (for each x-line).
            apply_y_operator(
                &ops_from_owned,
                u_int,
                nx_int,
                ny_int,
                y_line,
                line_out,
                ay_u,
            );
            &ops_to_owned
        };

        // --- Predictor: Y_0 = u^n + dt * F(t_n, u^n) ---
        // The reaction term c*u is split into the directional operators
        // (c/2 in A_x, c/2 in A_y), so ax_u + ay_u already carries the full
        // reaction contribution; cross carries the mixed term.
        if damping {
            // Factorized implicit Euler: only the mixed term is explicit.
            // Zero directional predictors mean the two sweeps below solve
            // (I-h A_x) then (I-h A_y), without Douglas/MCS corrections.
            ax_u.fill(0.0);
            ay_u.fill(0.0);
        }
        for idx in 0..interior {
            y0[idx] = u_int[idx] + dt * (ax_u[idx] + ay_u[idx] + cross[idx]);
        }

        let alpha = theta * dt;

        // --- CS corrector 1: implicit x-sweep ---
        // Y_1 = Y_0 + theta*dt * (F_1(t_{n+1}, Y_1) - F_1(t_n, u^n))
        // <=> (I - theta*dt*A_x) Y_1 = Y_0 - theta*dt*ax_u  (+ implicit corr.)
        implicit_x_sweep(
            ops_impl,
            alpha,
            (y0, ax_u),
            (nx_int, ny_int),
            &mut LineScratch {
                rhs: rhs_buf,
                thomas: thomas_scratch,
                out: line_out,
            },
            y1,
        )?;

        // --- CS corrector 2: implicit y-sweep ---
        // Y_2 = Y_1 + theta*dt * (F_2(t_{n+1}, Y_2) - F_2(t_n, u^n))
        implicit_y_sweep(
            ops_impl,
            alpha,
            (y1, ay_u),
            (nx_int, ny_int),
            &mut LineScratch {
                rhs: rhs_buf,
                thomas: thomas_scratch,
                out: line_out,
            },
            y2,
        )?;

        if damping || !self.apply_mcs_corrector {
            // Damping and the test-only bare Douglas scheme end after the
            // first pair of directional solves.
            u_int.copy_from_slice(y2);
            fill_boundaries(problem, grid, u_full, u_int, t_to);
            return Ok(());
        }

        // Reconstruct the boundary-inclusive Y_2 in u_full so that the mixed
        // (cross-derivative) corrector can use the four-point stencil.
        fill_boundaries(problem, grid, u_full, y2, t_to);

        // --- MCS mixed-term corrector ---
        // F_0(t_{n+1}, Y_2): mixed term applied to Y_2.
        apply_cross_derivative(cross_y2, &ops_impl.cross_deriv, u_full, grid, rows);
        // F_1(t_{n+1}, Y_2) = A_x * Y_2 and F_2(t_{n+1}, Y_2) = A_y * Y_2,
        // needed for the full-operator difference in the Ytld_0 line.
        apply_x_operator(ops_impl, y2, nx_int, ny_int, x_line, line_out, ax_y2);
        apply_y_operator(ops_impl, y2, nx_int, ny_int, y_line, line_out, ay_y2);

        // Yhat_0 = Y_0 + theta*dt * (F_0(t_{n+1},Y_2) - F_0(t_n,u^n))
        // Ytld_0 = Yhat_0 + (1/2 - theta)*dt * (F(t_{n+1},Y_2) - F(t_n,u^n))
        // with F = F_0 + F_1 + F_2. Both corrections are folded into `ytld`.
        let half_minus_theta = 0.5 - theta;
        for idx in 0..interior {
            let f_old = cross[idx] + ax_u[idx] + ay_u[idx];
            let f_new = cross_y2[idx] + ax_y2[idx] + ay_y2[idx];
            ytld[idx] = y0[idx]
                + theta * dt * (cross_y2[idx] - cross[idx])
                + half_minus_theta * dt * (f_new - f_old);
        }

        // --- MCS corrector 1: second implicit x-sweep ---
        // Ytld_1 = Ytld_0 + theta*dt * (F_1(t_{n+1},Ytld_1) - F_1(t_n,u^n))
        implicit_x_sweep(
            ops_impl,
            alpha,
            (ytld, ax_u),
            (nx_int, ny_int),
            &mut LineScratch {
                rhs: rhs_buf,
                thomas: thomas_scratch,
                out: line_out,
            },
            y1,
        )?;

        // --- MCS corrector 2: second implicit y-sweep ---
        // Ytld_2 = Ytld_1 + theta*dt * (F_2(t_{n+1},Ytld_2) - F_2(t_n,u^n))
        implicit_y_sweep(
            ops_impl,
            alpha,
            (y1, ay_u),
            (nx_int, ny_int),
            &mut LineScratch {
                rhs: rhs_buf,
                thomas: thomas_scratch,
                out: line_out,
            },
            ytld,
        )?;

        // u^{n+1} = Ytld_2.
        u_int.copy_from_slice(ytld);
        fill_boundaries(problem, grid, u_full, u_int, t_to);
        Ok(())
    }
}

/// Apply the x-direction operator `A_x` (plus source/boundary corrections) to
/// an interior solution `u_int`, writing `A_x * u_int` into `out`.
///
/// `u_int` and `out` are row-major interior vectors of length `nx_int*ny_int`;
/// `x_line` (length `nx_int`) and `line_out` (length `>= nx_int`) are scratch.
fn apply_x_operator(
    ops: &Operators2D,
    u_int: &[f64],
    nx_int: usize,
    ny_int: usize,
    x_line: &mut [f64],
    line_out: &mut [f64],
    out: &mut [f64],
) {
    for jj in 0..ny_int {
        for ii in 0..nx_int {
            x_line[ii] = u_int[ii * ny_int + jj];
        }
        ops.op_x[jj].apply(x_line, &mut line_out[..nx_int]);
        for ii in 0..nx_int {
            out[ii * ny_int + jj] = line_out[ii];
        }
    }
}

/// Apply the y-direction operator `A_y` (plus source/boundary corrections) to
/// an interior solution `u_int`, writing `A_y * u_int` into `out`.
fn apply_y_operator(
    ops: &Operators2D,
    u_int: &[f64],
    nx_int: usize,
    ny_int: usize,
    y_line: &mut [f64],
    line_out: &mut [f64],
    out: &mut [f64],
) {
    for ii in 0..nx_int {
        for jj in 0..ny_int {
            y_line[jj] = u_int[ii * ny_int + jj];
        }
        ops.op_y[ii].apply(y_line, &mut line_out[..ny_int]);
        for jj in 0..ny_int {
            out[ii * ny_int + jj] = line_out[jj];
        }
    }
}

/// Per-line scratch of one implicit sweep, each at least as long as the
/// swept line.
struct LineScratch<'a> {
    /// Right-hand side of the line's tridiagonal system.
    rhs: &'a mut [f64],
    /// Modified-diagonal scratch of the Thomas solve.
    thomas: &'a mut [f64],
    /// Solved line before it is scattered into the interior vector.
    out: &'a mut [f64],
}

/// One implicit x-sweep `(I - alpha*A_x) out = rhs - alpha*ax_u (+ corr.)`.
///
/// `rhs` is the previous iterate (`Y_0` or `Ytld_0`), `ax_u` is `A_x` applied
/// to the explicit-side solution `u^n`. Both are row-major interior vectors of
/// the `(nx_int, ny_int)` interior; `line` (each buffer of length `>= nx_int`)
/// is scratch. Result into `out`.
///
/// Returns [`Error::Internal`] if any per-line tridiagonal solve
/// hits a degenerate pivot.
fn implicit_x_sweep(
    ops: &Operators2D,
    alpha: f64,
    (rhs, ax_u): (&[f64], &[f64]),
    (nx_int, ny_int): (usize, usize),
    line: &mut LineScratch<'_>,
    out: &mut [f64],
) -> Result<()> {
    let LineScratch {
        rhs: rhs_buf,
        thomas: scratch,
        out: line_out,
    } = line;
    for jj in 0..ny_int {
        for ii in 0..nx_int {
            rhs_buf[ii] = rhs[ii * ny_int + jj] - alpha * ax_u[ii * ny_int + jj];
        }
        ops.op_x[jj].add_implicit_corrections(alpha, &mut rhs_buf[..nx_int]);
        ops.op_x[jj].solve_thomas_into(
            alpha,
            &rhs_buf[..nx_int],
            &mut line_out[..nx_int],
            &mut scratch[..nx_int],
        )?;
        for ii in 0..nx_int {
            out[ii * ny_int + jj] = line_out[ii];
        }
    }
    Ok(())
}

/// One implicit y-sweep `(I - alpha*A_y) out = rhs - alpha*ay_u (+ corr.)`.
///
/// Mirror of [`implicit_x_sweep`] along the y-direction.
fn implicit_y_sweep(
    ops: &Operators2D,
    alpha: f64,
    (rhs, ay_u): (&[f64], &[f64]),
    (nx_int, ny_int): (usize, usize),
    line: &mut LineScratch<'_>,
    out: &mut [f64],
) -> Result<()> {
    let LineScratch {
        rhs: rhs_buf,
        thomas: scratch,
        out: line_out,
    } = line;
    for ii in 0..nx_int {
        for jj in 0..ny_int {
            rhs_buf[jj] = rhs[ii * ny_int + jj] - alpha * ay_u[ii * ny_int + jj];
        }
        ops.op_y[ii].add_implicit_corrections(alpha, &mut rhs_buf[..ny_int]);
        ops.op_y[ii].solve_thomas_into(
            alpha,
            &rhs_buf[..ny_int],
            &mut line_out[..ny_int],
            &mut scratch[..ny_int],
        )?;
        for jj in 0..ny_int {
            out[ii * ny_int + jj] = line_out[jj];
        }
    }
    Ok(())
}

/// Fill the full grid from the solved values and the boundary conditions.
///
/// `u_full` has length `nx * ny`; `u_int` is row-major over the interior
/// x-nodes and the solved y-levels, which include the lower y-edge when it
/// is [`BoundaryCondition::Degenerate`](super::BoundaryCondition::Degenerate).
///
/// # Arguments
///
/// * `problem` - PDE problem supplying time-dependent lower and upper boundary
///   conditions for both grid axes.
/// * `grid` - Full and interior grid dimensions plus coordinate points used to
///   place the supplied solution.
/// * `u_full` - Mutable row-major full-grid buffer of length `nx * ny`; its
///   interior and boundary entries are overwritten.
/// * `u_int` - Row-major solved values copied into `u_full` before boundary
///   conditions apply.
/// * `t` - PDE time at which the boundary conditions are evaluated.
pub fn fill_boundaries<P: PdeProblem2D + ?Sized>(
    problem: &P,
    grid: &Grid2D,
    u_full: &mut [f64],
    u_int: &[f64],
    t: f64,
) {
    let nx = grid.nx();
    let ny = grid.ny();
    let nx_int = grid.nx_interior();
    let rows = SolvedRows::of(problem, grid);
    let x_pts = grid.x().points();
    let y_pts = grid.y().points();

    for ii in 0..nx_int {
        for jj in 0..rows.count {
            u_full[(ii + 1) * ny + (jj + rows.first)] = u_int[ii * rows.count + jj];
        }
    }

    // y-boundaries (bottom and top edges): interior x-values only
    // These must be current before x-edge extrapolation reads them to fill
    // the corners used by the mixed-derivative stencil.
    for i in 1..nx - 1 {
        let x = x_pts[i];
        if rows.first == 1 {
            u_full[i * ny] = boundary_value(problem.boundary_y_lower(x, t), grid.y(), true, |k| {
                u_full[i * ny + 1 + k]
            });
        }
        u_full[i * ny + ny - 1] =
            boundary_value(problem.boundary_y_upper(x, t), grid.y(), false, |k| {
                u_full[i * ny + ny - 2 - k]
            });
    }

    // x-boundaries last, including corners reconstructed from fresh y-edges.
    for j in 0..ny {
        let y = y_pts[j];
        u_full[j] = boundary_value(problem.boundary_x_lower(y, t), grid.x(), true, |k| {
            u_full[(1 + k) * ny + j]
        });
        u_full[(nx - 1) * ny + j] =
            boundary_value(problem.boundary_x_upper(y, t), grid.x(), false, |k| {
                u_full[(nx - 2 - k) * ny + j]
            });
    }
}

#[cfg(test)]
mod tests {
    use super::super::boundary::BoundaryCondition;
    use super::super::grid::Grid1D;
    use super::super::grid2d::Grid2D;
    use super::super::problem2d::PdeProblem2D;
    use super::*;

    /// 2D heat equation: u_t = u_xx + u_yy on [0,pi] x [0,pi]
    /// Terminal: u(x,y,T) = sin(x) * sin(y)
    /// Exact: u(x,y,t) = exp(-2*(T-t)) * sin(x) * sin(y)
    struct Heat2D;

    impl PdeProblem2D for Heat2D {
        fn diffusion_xx(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            1.0
        }
        fn diffusion_yy(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            1.0
        }
        fn mixed_diffusion(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            0.0
        }
        fn convection_x(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            0.0
        }
        fn convection_y(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            0.0
        }
        fn reaction(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            0.0
        }
        fn terminal_condition(&self, x: f64, y: f64) -> f64 {
            x.sin() * y.sin()
        }
        fn boundary_x_lower(&self, _y: f64, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Dirichlet(0.0)
        }
        fn boundary_x_upper(&self, _y: f64, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Dirichlet(0.0)
        }
        fn boundary_y_lower(&self, _x: f64, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Dirichlet(0.0)
        }
        fn boundary_y_upper(&self, _x: f64, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Dirichlet(0.0)
        }
        fn is_time_homogeneous(&self) -> bool {
            true
        }
    }

    #[test]
    fn heat_2d_adi_converges() {
        let t_mat = 0.25;
        let problem = Heat2D;
        let pi = std::f64::consts::PI;

        let n_space = 41;
        let n_time = 200;

        let gx = Grid1D::uniform(0.0, pi, n_space).expect("valid grid");
        let gy = Grid1D::uniform(0.0, pi, n_space).expect("valid grid");
        let grid = Grid2D::new(gx, gy);

        let nx = grid.nx();
        let ny = grid.ny();
        let nx_int = grid.nx_interior();
        let ny_int = grid.y().n_interior();

        let mut u_full = vec![0.0; nx * ny];
        for i in 0..nx {
            for j in 0..ny {
                u_full[i * ny + j] =
                    problem.terminal_condition(grid.x().points()[i], grid.y().points()[j]);
            }
        }

        let mut u_int = vec![0.0; nx_int * ny_int];
        for ii in 0..nx_int {
            for jj in 0..ny_int {
                u_int[ii * ny_int + jj] = u_full[(ii + 1) * ny + (jj + 1)];
            }
        }

        let stepper = McsStepper::new(n_time);
        let levels = stepper.time_levels(t_mat);
        let mut buffers = AdiWorkBuffers::for_problem(&problem, &grid);

        for step in 0..n_time {
            stepper
                .step(
                    &problem,
                    &grid,
                    (&mut u_full, &mut u_int),
                    (levels[step], levels[step + 1]),
                    step,
                    &mut buffers,
                )
                .expect("pure-diffusion 2D heat step is stable");
        }

        let exact = (-2.0 * t_mat).exp() * (pi / 2.0).sin() * (pi / 2.0).sin();
        let computed = grid.interpolate(&u_full, pi / 2.0, pi / 2.0);
        let error = (computed - exact).abs();
        assert!(
            error < 0.01,
            "2D heat CS error = {error:.6e}, exact = {exact:.6}, computed = {computed:.6}"
        );
    }

    #[test]
    fn implicit_start_damps_stiff_modes_as_split_euler_halfsteps() {
        // One interior node per axis gives an exact semidiscrete eigenmode
        // with lambda_x=lambda_y=-2/(pi/2)^2. A pair of split Euler
        // halfsteps damps by (1-h*lambda)^(-4). MCS(theta=1), previously
        // labelled fully implicit, leaves most of this stiff mode intact.
        let grid = Grid2D::new(
            Grid1D::uniform(0.0, std::f64::consts::PI, 3).expect("x grid"),
            Grid1D::uniform(0.0, std::f64::consts::PI, 3).expect("y grid"),
        );
        let maturity = 100.0;
        let eigenvalue = -2.0 / std::f64::consts::FRAC_PI_2.powi(2);
        let expected = (1.0 - 0.5 * maturity * eigenvalue).powi(-4);
        let solution = super::super::Solver2D::new(grid, McsStepper::with_damping(1, 1))
            .solve(&Heat2D, maturity)
            .expect("implicit damping");
        let actual = solution.values[4];
        assert!(
            (actual - expected).abs() < 1e-13,
            "actual={actual}, expected={expected}"
        );
        assert!(actual < 1e-6, "stiff mode was not damped");
    }

    /// A convection-dominated 2D problem: small diffusion, large convection.
    /// The convection magnitude `conv` is a tunable knob so a test can dial
    /// the cell Péclet number across [`MCS_PECLET_MAX`].
    struct ConvectionDominated2D {
        /// Diffusion coefficient on both axes.
        diff: f64,
        /// Convection coefficient on both axes.
        conv: f64,
    }

    impl PdeProblem2D for ConvectionDominated2D {
        fn diffusion_xx(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            self.diff
        }
        fn diffusion_yy(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            self.diff
        }
        fn mixed_diffusion(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            0.0
        }
        fn convection_x(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            self.conv
        }
        fn convection_y(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            self.conv
        }
        fn reaction(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            0.0
        }
        fn terminal_condition(&self, x: f64, y: f64) -> f64 {
            x.sin() * y.sin()
        }
        fn boundary_x_lower(&self, _y: f64, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Dirichlet(0.0)
        }
        fn boundary_x_upper(&self, _y: f64, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Dirichlet(0.0)
        }
        fn boundary_y_lower(&self, _x: f64, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Dirichlet(0.0)
        }
        fn boundary_y_upper(&self, _x: f64, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Dirichlet(0.0)
        }
        fn is_time_homogeneous(&self) -> bool {
            true
        }
    }

    /// [P6-1, revised] A strongly convection-dominated grid must now SOLVE
    /// via the per-node upwind switch in the operator assembly — not be
    /// rejected. On a 41x41 grid over `[0, pi]^2` with diffusion `a = 0.01`
    /// and convection `b = 5.0`, the cell Péclet is ≈ 19.6; the central
    /// stencil would flip an off-diagonal sign there, but the monotone
    /// upwind stencil keeps the step stable, finite, and free of new
    /// extrema.
    #[test]
    fn mcs_step_handles_convection_dominated_grid_via_upwinding() {
        let pi = std::f64::consts::PI;
        let problem = ConvectionDominated2D {
            diff: 0.01,
            conv: 5.0,
        };
        let gx = Grid1D::uniform(0.0, pi, 41).expect("valid grid");
        let gy = Grid1D::uniform(0.0, pi, 41).expect("valid grid");
        let grid = Grid2D::new(gx, gy);

        let nx = grid.nx();
        let ny = grid.ny();
        let nx_int = grid.nx_interior();
        let ny_int = grid.y().n_interior();
        let mut u_full = vec![0.0; nx * ny];
        for i in 0..nx {
            for j in 0..ny {
                u_full[i * ny + j] =
                    problem.terminal_condition(grid.x().points()[i], grid.y().points()[j]);
            }
        }
        let mut u_int = vec![0.0; nx_int * ny_int];
        for ii in 0..nx_int {
            for jj in 0..ny_int {
                u_int[ii * ny_int + jj] = u_full[(ii + 1) * ny + (jj + 1)];
            }
        }
        // Extremum bounds must include the boundary values (zero Dirichlet):
        // interior values legitimately decay toward the boundaries, so the
        // valid range is [min(boundary, interior), max(boundary, interior)].
        let initial_max = u_int
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max)
            .max(0.0);
        let initial_min = u_int.iter().copied().fold(f64::INFINITY, f64::min).min(0.0);

        let stepper = McsStepper::new(100);
        let mut buffers = AdiWorkBuffers::for_problem(&problem, &grid);
        // March several steps: instability would amplify step over step.
        let mut t_from = 0.25;
        for step in 0..10 {
            let t_to = t_from - 0.005;
            stepper
                .step(
                    &problem,
                    &grid,
                    (&mut u_full, &mut u_int),
                    (t_from, t_to),
                    step,
                    &mut buffers,
                )
                .expect("convection-dominated step must solve via upwinding");
            t_from = t_to;
        }

        // Finite everywhere, and no new extrema beyond a small tolerance —
        // the signature of a monotone (upwinded) convection discretization.
        let tol = 1e-9 * initial_max.abs().max(1.0);
        for &v in &u_int {
            assert!(v.is_finite(), "upwinded solution must stay finite");
            assert!(
                v <= initial_max + tol && v >= initial_min - tol,
                "monotone scheme must not create new extrema: {v} outside \
                 [{initial_min}, {initial_max}]"
            );
        }
    }

    /// [P6-6] The 2D MCS stepper must reject a non-positive time step with
    /// [`Error::Validation`] rather than producing silent NaN
    /// (the old `debug_assert!(dt > 0.0)` was compiled out in release).
    #[test]
    fn mcs_step_rejects_non_positive_dt() {
        let pi = std::f64::consts::PI;
        let gx = Grid1D::uniform(0.0, pi, 11).expect("valid grid");
        let gy = Grid1D::uniform(0.0, pi, 11).expect("valid grid");
        let grid = Grid2D::new(gx, gy);
        let nx = grid.nx();
        let ny = grid.ny();
        let nx_int = grid.nx_interior();
        let ny_int = grid.y().n_interior();
        let mut u_full = vec![1.0; nx * ny];
        let mut u_int = vec![1.0; nx_int * ny_int];

        let stepper = McsStepper::new(10);
        let mut buffers = AdiWorkBuffers::for_problem(&Heat2D, &grid);
        let zero = stepper.step(
            &Heat2D,
            &grid,
            (&mut u_full, &mut u_int),
            (0.3, 0.3),
            0,
            &mut buffers,
        );
        assert!(
            matches!(zero, Err(Error::Validation(ref msg)) if msg.contains("invalid time step")),
            "dt = 0 must be rejected as Validation, got {zero:?}"
        );
        let neg = stepper.step(
            &Heat2D,
            &grid,
            (&mut u_full, &mut u_int),
            (0.1, 0.4),
            0,
            &mut buffers,
        );
        assert!(
            matches!(neg, Err(Error::Validation(ref msg)) if msg.contains("invalid time step")),
            "dt < 0 must be rejected as Validation, got {neg:?}"
        );
    }
}
