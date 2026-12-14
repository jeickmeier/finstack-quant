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
use super::operator2d::{
    Factor2D, GridRatios2D, Operators2D, SolvedRows, add_cross_correction, apply_cross_derivative,
};
use super::problem2d::PdeProblem2D;
use finstack_quant_core::{Error, Result};

/// Maximum number of pre-factored `alpha.to_bits()` slots retained by
/// [`HomogeneousCache2D`] during a single [`super::Solver2D::solve`].
const MAX_FACTOR2D_SLOTS: usize = 6;

/// Reusable per-step scratch buffers for the Modified Craig-Sneyd ADI stepper.
///
/// Holds stateless scratch allocations only (never cross-call semantic caches),
/// so reusing an `AdiWorkBuffers` across different problems or grids is always
/// safe.
#[derive(Clone, Default)]
pub struct AdiWorkBuffers {
    /// Predictor `Y_0` (interior), also updated in place for `Ytld_0`.
    y0: Vec<f64>,
    /// First / second x-sweep result `Y_1` / `Ytld_1` (interior).
    y1: Vec<f64>,
    /// First y-sweep result `Y_2` (interior).
    y2: Vec<f64>,
    /// `F_1(t_n, u^n) = A_x * u^n` (interior).
    ax_u: Vec<f64>,
    /// `F_2(t_n, u^n) = A_y * u^n` (interior).
    ay_u: Vec<f64>,
    /// `F_0(t_n, u^n)`: cross-derivative term at `u^n` (interior).
    cross: Vec<f64>,
    /// Stateless operator scratch used when no solve-scoped cache is supplied.
    scratch_ops_from: Operators2D,
    /// Stateless operator scratch used when no solve-scoped cache is supplied.
    scratch_ops_to: Operators2D,
    /// Stateless factorization scratch used when no solve-scoped cache is supplied.
    scratch_factor: Factor2D,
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
        Self {
            y0: vec![0.0; interior],
            y1: vec![0.0; interior],
            y2: vec![0.0; interior],
            ax_u: vec![0.0; interior],
            ay_u: vec![0.0; interior],
            cross: vec![0.0; interior],
            scratch_ops_from: Operators2D::default(),
            scratch_ops_to: Operators2D::default(),
            scratch_factor: Factor2D::default(),
        }
    }

    fn ensure_len(&mut self, interior: usize) {
        if self.y0.len() != interior {
            self.y0.resize(interior, 0.0);
            self.y1.resize(interior, 0.0);
            self.y2.resize(interior, 0.0);
            self.ax_u.resize(interior, 0.0);
            self.ay_u.resize(interior, 0.0);
            self.cross.resize(interior, 0.0);
        }
    }
}

/// Solve-scoped cache for time-homogeneous 2D problems: holds the single
/// assembled [`Operators2D`] and up to 6 pre-factored [`Factor2D`] entries
/// keyed by `alpha.to_bits()`.
pub(super) struct HomogeneousCache2D {
    ops: Operators2D,
    factors: Vec<Factor2D>,
    next_evict: usize,
}

impl HomogeneousCache2D {
    pub(super) fn new<P: PdeProblem2D + ?Sized>(
        problem: &P,
        grid: &Grid2D,
        ratios: &GridRatios2D,
        t0: f64,
    ) -> Self {
        Self {
            ops: Operators2D::assemble(problem, grid, ratios, t0),
            factors: Vec::with_capacity(MAX_FACTOR2D_SLOTS),
            next_evict: 0,
        }
    }

    #[cfg(test)]
    pub(super) fn factor_count(&self) -> usize {
        self.factors.len()
    }

    fn ops_and_factor(&mut self, alpha: f64) -> Result<(&Operators2D, &Factor2D)> {
        let bits = alpha.to_bits();
        if let Some(pos) = self.factors.iter().position(|f| f.alpha_bits() == bits) {
            return Ok((&self.ops, &self.factors[pos]));
        }
        let idx = if self.factors.len() < MAX_FACTOR2D_SLOTS {
            let factor = Factor2D::factor(&self.ops, alpha)?;
            self.factors.push(factor);
            self.factors.len() - 1
        } else {
            let slot = self.next_evict;
            self.next_evict = (self.next_evict + 1) % MAX_FACTOR2D_SLOTS;
            self.factors[slot].factor_into(&self.ops, alpha)?;
            slot
        };
        Ok((&self.ops, &self.factors[idx]))
    }
}

/// Solve-scoped scratch for time-inhomogeneous 2D problems carrying `ops_to`
/// forward as the next step's `ops_from`.
pub(super) struct InhomogeneousCache2D {
    prev_time_bits: Option<u64>,
    ops_from: Operators2D,
    ops_to: Operators2D,
    factor: Factor2D,
}

impl InhomogeneousCache2D {
    pub(super) fn new() -> Self {
        Self {
            prev_time_bits: None,
            ops_from: Operators2D::default(),
            ops_to: Operators2D::default(),
            factor: Factor2D::default(),
        }
    }
}

/// Solve-scoped operator/factorization cache strictly confined to one
/// [`super::Solver2D::solve`] call.
pub(super) enum StepCache2D {
    /// Cached homogeneous operator + bounded 6-slot `Factor2D` table.
    Homogeneous(Box<HomogeneousCache2D>),
    /// Reusable inhomogeneous operator carry (`ops_to -> next ops_from`).
    Inhomogeneous(Box<InhomogeneousCache2D>),
}

impl StepCache2D {
    pub(super) fn for_solve<P: PdeProblem2D + ?Sized>(
        problem: &P,
        grid: &Grid2D,
        ratios: &GridRatios2D,
        t0: f64,
    ) -> Self {
        if problem.is_time_homogeneous() {
            Self::Homogeneous(Box::new(HomogeneousCache2D::new(problem, grid, ratios, t0)))
        } else {
            Self::Inhomogeneous(Box::new(InhomogeneousCache2D::new()))
        }
    }
}

/// Per-step scratch and optional solve-scoped cache bundled for [`McsStepper`].
pub(super) struct StepContext2D<'a> {
    pub(super) buffers: &'a mut AdiWorkBuffers,
    pub(super) ratios: &'a GridRatios2D,
    pub(super) cache: Option<&'a mut StepCache2D>,
}

/// Default MCS `theta`: second-order accurate and unconditionally stable for
/// `theta >= 1/3` (pure diffusion) / `theta >= 2/5` (general
/// convection-diffusion), per In 't Hout & Mishra (2010). `1/3` is the
/// standard choice for the Heston PDE.
const MCS_THETA: f64 = 1.0 / 3.0;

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
    /// * `maturity` - Finite positive terminal time in years, divided into
    ///   this stepper's equal time intervals.
    ///
    /// # Errors
    ///
    /// Rejects invalid maturity, zero steps, indistinguishable levels or a
    /// grid exceeding 512,000,000 bytes. Allocation failure returns an error.
    pub fn time_levels(&self, maturity: f64) -> Result<Vec<f64>> {
        super::stepper::backward_time_levels(maturity, self.n_steps, false)
    }

    /// Execute one Modified Craig-Sneyd ADI step from `t_from` to `t_to`
    /// (backward), reusing caller-owned stateless scratch buffers.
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
    #[cfg(test)]
    pub(crate) fn step<P: PdeProblem2D + ?Sized>(
        &self,
        problem: &P,
        grid: &Grid2D,
        (u_full, u_int): (&mut [f64], &mut [f64]),
        (t_from, t_to): (f64, f64),
        step_index: usize,
        buffers: &mut AdiWorkBuffers,
    ) -> Result<()> {
        let ratios = GridRatios2D::new(grid);
        let mut ctx = StepContext2D {
            buffers,
            ratios: &ratios,
            cache: None,
        };
        self.step_with_context(
            problem,
            grid,
            (u_full, u_int),
            (t_from, t_to),
            step_index,
            &mut ctx,
        )
    }

    /// Execute one step using caller-supplied precomputed ratios and optional
    /// solve-scoped operator/factor cache.
    pub(super) fn step_with_context<P: PdeProblem2D + ?Sized>(
        &self,
        problem: &P,
        grid: &Grid2D,
        (u_full, u_int): (&mut [f64], &mut [f64]),
        (t_from, t_to): (f64, f64),
        step_index: usize,
        ctx: &mut StepContext2D<'_>,
    ) -> Result<()> {
        let dt = t_from - t_to;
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
                ctx,
            )?;
            self.step_interval(problem, grid, (u_full, u_int), (midpoint, t_to), true, ctx)
        } else {
            self.step_interval(problem, grid, (u_full, u_int), (t_from, t_to), false, ctx)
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
        ctx: &mut StepContext2D<'_>,
    ) -> Result<()> {
        let dt = t_from - t_to;
        if !dt.is_finite() || dt <= 0.0 {
            return Err(Error::Validation(format!(
                "invalid time step: dt = {dt:e} must be strictly positive (t_from={t_from:e}, t_to={t_to:e})"
            )));
        }

        let theta = if damping { 1.0 } else { self.theta };
        let alpha = theta * dt;
        let nx_int = grid.nx_interior();
        let rows = SolvedRows::of(problem, grid);
        let ny_int = rows.count;
        let interior = nx_int * ny_int;

        ctx.buffers.ensure_len(interior);
        let ratios = ctx.ratios;

        let AdiWorkBuffers {
            y0,
            y1,
            y2,
            ax_u,
            ay_u,
            cross,
            scratch_ops_from,
            scratch_ops_to,
            scratch_factor,
        } = ctx.buffers;

        // Resolve `(ops_impl, factor)` and evaluate the explicit `t_from` terms.
        let mut swapped_inhom = false;
        let (ops_impl, factor): (&Operators2D, &Factor2D) = match ctx.cache.as_deref_mut() {
            Some(StepCache2D::Homogeneous(hom)) => {
                apply_cross_derivative(cross, &hom.ops.cross_deriv, u_full, grid, rows);
                if !damping {
                    hom.ops.set_boundary_rhs(problem, grid, t_from);
                    hom.ops.apply_x(u_int, ax_u);
                    hom.ops.apply_y(u_int, ay_u);
                }
                hom.ops.set_boundary_rhs(problem, grid, t_to);
                hom.ops_and_factor(alpha)?
            }
            Some(StepCache2D::Inhomogeneous(inhom)) => {
                if inhom.prev_time_bits != Some(t_from.to_bits()) {
                    inhom.ops_from.assemble_into(problem, grid, ratios, t_from);
                }
                apply_cross_derivative(cross, &inhom.ops_from.cross_deriv, u_full, grid, rows);
                if !damping {
                    inhom.ops_from.apply_x(u_int, ax_u);
                    inhom.ops_from.apply_y(u_int, ay_u);
                }
                inhom.ops_to.assemble_into(problem, grid, ratios, t_to);
                inhom.factor.factor_into(&inhom.ops_to, alpha)?;
                swapped_inhom = true;
                (&inhom.ops_to, &inhom.factor)
            }
            None => {
                if problem.is_time_homogeneous() {
                    scratch_ops_to.assemble_into(problem, grid, ratios, t_from);
                    apply_cross_derivative(cross, &scratch_ops_to.cross_deriv, u_full, grid, rows);
                    if !damping {
                        scratch_ops_to.apply_x(u_int, ax_u);
                        scratch_ops_to.apply_y(u_int, ay_u);
                    }
                    scratch_ops_to.set_boundary_rhs(problem, grid, t_to);
                    scratch_factor.factor_into(scratch_ops_to, alpha)?;
                    (&*scratch_ops_to, &*scratch_factor)
                } else {
                    scratch_ops_from.assemble_into(problem, grid, ratios, t_from);
                    apply_cross_derivative(
                        cross,
                        &scratch_ops_from.cross_deriv,
                        u_full,
                        grid,
                        rows,
                    );
                    if !damping {
                        scratch_ops_from.apply_x(u_int, ax_u);
                        scratch_ops_from.apply_y(u_int, ay_u);
                    }
                    scratch_ops_to.assemble_into(problem, grid, ratios, t_to);
                    scratch_factor.factor_into(scratch_ops_to, alpha)?;
                    (&*scratch_ops_to, &*scratch_factor)
                }
            }
        };

        if damping {
            // Factorized implicit Euler halfstep: only the mixed term is explicit.
            for idx in 0..interior {
                y0[idx] = u_int[idx] + dt * cross[idx];
            }
            factor.solve_x(ops_impl, alpha, y0, None, y1);
            factor.solve_y(ops_impl, alpha, y1, None, u_int);
            fill_boundaries_with_ratios(problem, grid, ratios, u_full, u_int, t_to);
        } else {
            // Predictor: Y_0 = u^n + dt * (A_x u^n + A_y u^n + A_xy u^n)
            for idx in 0..interior {
                y0[idx] = u_int[idx] + dt * (ax_u[idx] + ay_u[idx] + cross[idx]);
            }

            // First pair of directional implicit sweeps (Douglas / CS predictor)
            factor.solve_x(ops_impl, alpha, y0, Some(ax_u), y1);

            if !self.apply_mcs_corrector {
                factor.solve_y(ops_impl, alpha, y1, Some(ay_u), u_int);
                fill_boundaries_with_ratios(problem, grid, ratios, u_full, u_int, t_to);
            } else {
                factor.solve_y(ops_impl, alpha, y1, Some(ay_u), y2);
                fill_boundaries_with_ratios(problem, grid, ratios, u_full, y2, t_to);

                // Fused MCS corrector directly into y0:
                // Ytld_0 = Y_0 + 0.5*dt*(F_0(Y_2) - F_0(u^n))
                //        + (0.5 - theta)*dt*((F_1(Y_2) - F_1(u^n)) + (F_2(Y_2) - F_2(u^n)))
                add_cross_correction(
                    y0,
                    cross,
                    &ops_impl.cross_deriv,
                    u_full,
                    grid,
                    rows,
                    0.5 * dt,
                );
                let half_minus_theta = 0.5 - theta;
                if half_minus_theta != 0.0 {
                    let weight = half_minus_theta * dt;
                    ops_impl.add_x_correction(y2, ax_u, y0, weight);
                    ops_impl.add_y_correction(y2, ay_u, y0, weight);
                }

                // Second pair of directional implicit sweeps writing final result directly into u_int
                factor.solve_x(ops_impl, alpha, y0, Some(ax_u), y1);
                factor.solve_y(ops_impl, alpha, y1, Some(ay_u), u_int);
                fill_boundaries_with_ratios(problem, grid, ratios, u_full, u_int, t_to);
            }
        }

        if swapped_inhom && let Some(StepCache2D::Inhomogeneous(inhom)) = ctx.cache.as_deref_mut() {
            std::mem::swap(&mut inhom.ops_from, &mut inhom.ops_to);
            inhom.prev_time_bits = Some(t_to.to_bits());
        }

        Ok(())
    }
}

/// Fill the full grid from the solved values and the boundary conditions,
/// reusing precomputed axis extrapolation ratios.
pub(super) fn fill_boundaries_with_ratios<P: PdeProblem2D + ?Sized>(
    problem: &P,
    grid: &Grid2D,
    ratios: &GridRatios2D,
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
        let src = &u_int[ii * rows.count..(ii + 1) * rows.count];
        let dst_start = (ii + 1) * ny + rows.first;
        u_full[dst_start..dst_start + rows.count].copy_from_slice(src);
    }

    // y-boundaries (bottom and top edges): interior x-values only.
    for (i, &x) in x_pts.iter().enumerate().take(nx - 1).skip(1) {
        let row = i * ny;
        if rows.first == 1 {
            u_full[row] = ratios
                .y
                .boundary_value(problem.boundary_y_lower(x, t), true, |k| {
                    u_full[row + 1 + k]
                });
        }
        u_full[row + ny - 1] =
            ratios
                .y
                .boundary_value(problem.boundary_y_upper(x, t), false, |k| {
                    u_full[row + ny - 2 - k]
                });
    }

    // x-boundaries last, including corners reconstructed from fresh y-edges.
    let last_row = (nx - 1) * ny;
    for j in 0..ny {
        let y = y_pts[j];
        u_full[j] = ratios
            .x
            .boundary_value(problem.boundary_x_lower(y, t), true, |k| {
                u_full[(1 + k) * ny + j]
            });
        u_full[last_row + j] =
            ratios
                .x
                .boundary_value(problem.boundary_x_upper(y, t), false, |k| {
                    u_full[(nx - 2 - k) * ny + j]
                });
    }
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
#[cfg(test)]
pub fn fill_boundaries<P: PdeProblem2D + ?Sized>(
    problem: &P,
    grid: &Grid2D,
    u_full: &mut [f64],
    u_int: &[f64],
    t: f64,
) {
    let ratios = GridRatios2D::new(grid);
    fill_boundaries_with_ratios(problem, grid, &ratios, u_full, u_int, t);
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
        let levels = stepper.time_levels(t_mat).expect("valid time levels");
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

    #[test]
    fn homogeneous_factor_cache_stays_bounded_under_many_varying_dts() {
        let pi = std::f64::consts::PI;
        let grid = Grid2D::new(
            Grid1D::uniform(0.0, pi, 9).expect("x"),
            Grid1D::uniform(0.0, pi, 7).expect("y"),
        );
        let nx = grid.nx();
        let ny = grid.ny();
        let nx_int = grid.nx_interior();
        let ny_int = ny - 2;
        let mut u_full = vec![0.0; nx * ny];
        for i in 0..nx {
            for j in 0..ny {
                u_full[i * ny + j] =
                    Heat2D.terminal_condition(grid.x().points()[i], grid.y().points()[j]);
            }
        }
        let mut u_int = vec![0.0; nx_int * ny_int];
        for ii in 0..nx_int {
            for jj in 0..ny_int {
                u_int[ii * ny_int + jj] = u_full[(ii + 1) * ny + (jj + 1)];
            }
        }

        let ratios = GridRatios2D::new(&grid);
        let mut buffers = AdiWorkBuffers::default();
        let mut cache = StepCache2D::for_solve(&Heat2D, &grid, &ratios, 1.0);
        let stepper = McsStepper::new(12);
        let mut t = 1.0;
        for step in 0..10 {
            let dt = 0.005 * (step as f64 + 1.0);
            let mut ctx = StepContext2D {
                buffers: &mut buffers,
                ratios: &ratios,
                cache: Some(&mut cache),
            };
            stepper
                .step_with_context(
                    &Heat2D,
                    &grid,
                    (&mut u_full, &mut u_int),
                    (t, t - dt),
                    step,
                    &mut ctx,
                )
                .expect("varying dt step succeeds");
            t -= dt;
        }
        match cache {
            StepCache2D::Homogeneous(hom) => {
                assert_eq!(hom.factor_count(), MAX_FACTOR2D_SLOTS);
            }
            StepCache2D::Inhomogeneous(_) => panic!("expected homogeneous cache"),
        }
        assert!(u_int.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn factor2d_handles_all_small_and_tail_grid_sizes_and_default_buffers() {
        let pi = std::f64::consts::PI;
        for nx_int in [1_usize, 2, 3, 4, 5, 7] {
            for ny_int in [1_usize, 2, 3, 5] {
                let grid = Grid2D::new(
                    Grid1D::uniform(0.0, pi, nx_int + 2).expect("x"),
                    Grid1D::uniform(0.0, pi, ny_int + 2).expect("y"),
                );
                let sol = super::super::Solver2D::new(grid.clone(), McsStepper::with_damping(1, 4))
                    .solve(&Heat2D, 0.1)
                    .expect("small grid solve succeeds");
                assert!(
                    sol.values.iter().all(|v| v.is_finite()),
                    "non-finite value for ({nx_int}, {ny_int})"
                );

                // Verify AdiWorkBuffers::default() resizes lazily on direct step calls.
                let nx = grid.nx();
                let ny = grid.ny();
                let mut u_full = vec![0.5; nx * ny];
                let mut u_int = vec![0.5; nx_int * ny_int];
                let mut default_bufs = AdiWorkBuffers::default();
                McsStepper::new(4)
                    .step(
                        &Heat2D,
                        &grid,
                        (&mut u_full, &mut u_int),
                        (0.1, 0.05),
                        0,
                        &mut default_bufs,
                    )
                    .expect("default buffers work");
                assert!(u_int.iter().all(|v| v.is_finite()));
            }
        }
    }
}
