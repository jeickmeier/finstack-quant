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
//! The selected one-third weight has a von Neumann stability result for
//! constant-coefficient pure diffusion. The more general symbol analysis
//! gives a necessary two-fifths bound in its own class. Neither supplies
//! a stability certificate on the nonuniform truncated Heston domain.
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
    EdgeHalo2D, Factor2D, HaloView, Operators2D, SolvedRows, add_change,
    apply_cross_derivative_halo,
};
use super::problem2d::PdeProblem2D;
use finstack_quant_core::{Error, Result};

fn edge_forms_changed<P: PdeProblem2D + ?Sized>(p: &P, g: &Grid2D, t: f64, u: f64) -> bool {
    let changed =
        |a: super::BoundaryCondition, b| std::mem::discriminant(&a) != std::mem::discriminant(&b);
    g.y().points().iter().any(|&y| {
        changed(p.boundary_x_lower(y, t), p.boundary_x_lower(y, u))
            || changed(p.boundary_x_upper(y, t), p.boundary_x_upper(y, u))
    }) || g.x().points()[1..g.nx() - 1].iter().any(|&x| {
        changed(p.boundary_y_lower(x, t), p.boundary_y_lower(x, u))
            || changed(p.boundary_y_upper(x, t), p.boundary_y_upper(x, u))
    })
}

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
    /// Unpublished parent state, shared by both startup substeps.
    candidate: Vec<f64>,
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
    /// Four 1D boundary edges avoiding full-grid copies during cross-derivative evaluation.
    halo: EdgeHalo2D,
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
        let mut halo = EdgeHalo2D::default();
        halo.resize(grid.nx(), grid.ny());
        Self {
            candidate: vec![0.0; interior],
            y0: vec![0.0; interior],
            y1: vec![0.0; interior],
            y2: vec![0.0; interior],
            ax_u: vec![0.0; interior],
            ay_u: vec![0.0; interior],
            cross: vec![0.0; interior],
            halo,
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
        t0: f64,
    ) -> Result<Self> {
        Ok(Self {
            ops: Operators2D::assemble(problem, grid, t0)?,
            factors: Vec::with_capacity(MAX_FACTOR2D_SLOTS),
            next_evict: 0,
        })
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
        t0: f64,
    ) -> Result<Self> {
        Ok(if problem.is_time_homogeneous() {
            Self::Homogeneous(Box::new(HomogeneousCache2D::new(problem, grid, t0)?))
        } else {
            Self::Inhomogeneous(Box::new(InhomogeneousCache2D::new()))
        })
    }
}

/// Per-step scratch and solve-scoped cache bundled for [`McsStepper`].
pub(super) struct StepContext2D<'a> {
    pub(super) buffers: &'a mut AdiWorkBuffers,
    pub(super) cache: &'a mut StepCache2D,
}

/// Modified Craig-Sneyd (MCS) ADI time stepper for 2D problems.
///
/// Uses `theta = 1/3` (MCS theta). Optional start-up damping replaces initial
/// intervals with pairs of factorized implicit-Euler halfsteps; the mixed
/// derivative remains explicit in these first-order split steps.
///
pub struct McsStepper {
    /// Number of initial intervals using two implicit-Euler split halfsteps.
    implicit_start_steps: usize,
    /// Total number of time steps.
    n_steps: usize,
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
            implicit_start_steps: 0,
            n_steps,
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
            implicit_start_steps: implicit_start,
            n_steps,
        }
    }

    /// Number of executed subintervals including both halves of each startup parent.
    pub fn n_steps(&self) -> Result<usize> {
        if self.n_steps == 0 {
            return Err(Error::Validation(
                "MCS requires at least one interval, got n_steps = 0".into(),
            ));
        }
        if self.implicit_start_steps > self.n_steps {
            return Err(Error::Validation(
                "MCS requires a positive parent count at least as large as startup".into(),
            ));
        }
        self.n_steps
            .checked_add(self.implicit_start_steps)
            .filter(|&n| n < finstack_quant_core::math::MAX_WORKSPACE_BYTES / size_of::<f64>())
            .ok_or_else(|| Error::Validation("MCS subinterval count exceeds workspace".into()))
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
        self.n_steps()?;
        let levels = super::stepper::backward_time_levels(maturity, self.n_steps)?;
        for times in levels.windows(2).take(self.implicit_start_steps) {
            let mid = times[1] + 0.5 * (times[0] - times[1]);
            if !(times[1] < mid && mid < times[0]) {
                return Err(Error::Validation("MCS startup midpoint collapsed".into()));
            }
        }
        Ok(levels)
    }

    /// Execute one step using a solve-scoped operator/factor cache.
    pub(super) fn step_with_context<P: PdeProblem2D + ?Sized>(
        &self,
        problem: &P,
        grid: &Grid2D,
        u_int: &mut [f64],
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

        let mut candidate = std::mem::take(&mut ctx.buffers.candidate);
        candidate.clear();
        candidate
            .try_reserve_exact(u_int.len())
            .map_err(|e| Error::Internal(format!("ADI stage allocation: {e}")))?;
        candidate.extend_from_slice(u_int);
        if step_index < self.implicit_start_steps {
            let midpoint = t_to + 0.5 * dt;
            if !(t_to < midpoint && midpoint < t_from) {
                return Err(Error::Validation("MCS startup midpoint collapsed".into()));
            }
            self.step_interval(problem, grid, &mut candidate, (t_from, midpoint), true, ctx)?;
            self.step_interval(problem, grid, &mut candidate, (midpoint, t_to), true, ctx)?;
        } else {
            self.step_interval(problem, grid, &mut candidate, (t_from, t_to), false, ctx)?;
        }
        u_int.copy_from_slice(&candidate);
        ctx.buffers.candidate = candidate;
        Ok(())
    }

    /// March one MCS interval or one factorized implicit-Euler damping halfstep.
    fn step_interval<P: PdeProblem2D + ?Sized>(
        &self,
        problem: &P,
        grid: &Grid2D,
        u_int: &mut [f64],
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

        super::solver2d::validate_edges(problem, grid, t_to)?;
        // A single binary64 tick is 2^-1074. Moving 55 powers of two
        // into the time width keeps even dt/6 normal. Sample callbacks
        // at the original times and keep the scaled rows out of caches.
        const TIME_SCALE: f64 = (1_u64 << 55) as f64;
        let rescale = !damping && dt < 6. * f64::MIN_POSITIVE;
        let mut temporary;
        let (dt, cache) = if rescale {
            temporary = StepCache2D::Inhomogeneous(Box::new(InhomogeneousCache2D::new()));
            (dt * TIME_SCALE, &mut temporary)
        } else {
            (dt, &mut *ctx.cache)
        };
        let alpha = if damping { dt } else { dt / 3. };
        let nx_int = grid.nx_interior();
        let rows = SolvedRows::of(problem, grid);
        let ny_int = rows.count;
        let interior = nx_int * ny_int;

        ctx.buffers.ensure_len(interior);

        let AdiWorkBuffers {
            y0,
            y1,
            y2,
            ax_u,
            ay_u,
            cross,
            halo,
            ..
        } = ctx.buffers;
        halo.resize(grid.nx(), grid.ny());
        fill_edge_halo(problem, grid, halo, u_int, t_from);

        // Resolve `(ops_impl, factor)` and evaluate the explicit `t_from` terms.
        let view = HaloView {
            u_int,
            halo,
            grid,
            rows,
        };
        let (ops_impl, factor): (&Operators2D, &Factor2D) = match cache {
            StepCache2D::Homogeneous(hom) => {
                apply_cross_derivative_halo(cross, &hom.ops.cross_deriv, &view);
                if !damping {
                    hom.ops.set_boundary_rhs(problem, grid, t_from);
                    hom.ops.apply_x(u_int, ax_u);
                    hom.ops.apply_y(u_int, ay_u);
                }
                if edge_forms_changed(problem, grid, t_from, t_to) {
                    hom.ops.assemble_into(problem, grid, t_to)?;
                    hom.factors.clear();
                } else {
                    hom.ops.set_boundary_rhs(problem, grid, t_to);
                }
                hom.ops_and_factor(alpha)?
            }
            StepCache2D::Inhomogeneous(inhom) => {
                if inhom.prev_time_bits != Some(t_from.to_bits()) {
                    inhom.ops_from.assemble_into(problem, grid, t_from)?;
                    if rescale {
                        inhom.ops_from.rescale_time(1. / TIME_SCALE);
                    }
                }
                apply_cross_derivative_halo(cross, &inhom.ops_from.cross_deriv, &view);
                if !damping {
                    inhom.ops_from.apply_x(u_int, ax_u);
                    inhom.ops_from.apply_y(u_int, ay_u);
                }
                inhom.ops_to.assemble_into(problem, grid, t_to)?;
                if rescale {
                    inhom.ops_to.rescale_time(1. / TIME_SCALE);
                }
                inhom.factor.factor_into(&inhom.ops_to, alpha)?;
                (&inhom.ops_to, &inhom.factor)
            }
        };

        if damping {
            // Factorized implicit Euler halfstep: only the mixed term is explicit.
            for idx in 0..interior {
                y0[idx] = u_int[idx] + dt * cross[idx];
            }
            factor.solve_x(ops_impl, alpha, y0, None, y1)?;
            factor.solve_y(ops_impl, alpha, y1, None, u_int)?;
        } else {
            // Predictor: Y_0 = u^n + dt * (A_x u^n + A_y u^n + A_xy u^n)
            for idx in 0..interior {
                y0[idx] = u_int[idx] + dt * (ax_u[idx] + ay_u[idx] + cross[idx]);
            }

            // First pair of directional implicit sweeps (Douglas / CS predictor)
            factor.solve_x(ops_impl, alpha, y0, Some(ax_u), y1)?;

            factor.solve_y(ops_impl, alpha, y1, Some(ay_u), y2)?;
            fill_edge_halo(problem, grid, halo, y2, t_to);

            // MCS corrector, with y1 as scratch until the next x-sweep:
            // Ytld_0 = Y_0 + 0.5*dt*(F_0(Y_2) - F_0(u^n))
            //        + (0.5 - theta)*dt*((F_1(Y_2) - F_1(u^n)) + (F_2(Y_2) - F_2(u^n)))
            let y2_view = HaloView {
                u_int: y2,
                halo,
                grid,
                rows,
            };
            apply_cross_derivative_halo(y1, &ops_impl.cross_deriv, &y2_view);
            add_change(y0, 0.5 * dt, y1, cross);
            let weight = dt / 6.;
            ops_impl.apply_x(y2, y1);
            add_change(y0, weight, y1, ax_u);
            ops_impl.apply_y(y2, y1);
            add_change(y0, weight, y1, ay_u);

            // Second pair of directional implicit sweeps writing final result directly into u_int
            factor.solve_x(ops_impl, alpha, y0, Some(ax_u), y1)?;
            factor.solve_y(ops_impl, alpha, y1, Some(ay_u), u_int)?;
        }

        fill_edge_halo(problem, grid, halo, u_int, t_to);
        if u_int
            .iter()
            .chain(&halo.x_lo)
            .chain(&halo.x_hi)
            .chain(&halo.y_lo)
            .chain(&halo.y_hi)
            .any(|v| !v.is_finite())
        {
            return Err(Error::Validation(format!("non-finite ADI field at {t_to}")));
        }
        if let StepCache2D::Inhomogeneous(inhom) = cache {
            std::mem::swap(&mut inhom.ops_from, &mut inhom.ops_to);
            inhom.prev_time_bits = Some(t_to.to_bits());
        }

        Ok(())
    }
}

/// Populate the 1D boundary edge halo directly from `u_int` without copying
/// the full 2D grid. Corners are reconstructed from the freshly updated y-edges.
pub(super) fn fill_edge_halo<P: PdeProblem2D + ?Sized>(
    problem: &P,
    grid: &Grid2D,
    halo: &mut EdgeHalo2D,
    u_int: &[f64],
    t: f64,
) {
    let nx = grid.nx();
    let ny = grid.ny();
    let rows = SolvedRows::of(problem, grid);
    let x_pts = grid.x().points();
    let y_pts = grid.y().points();
    halo.resize(nx, ny);

    for (i, &x) in x_pts.iter().enumerate().take(nx - 1).skip(1) {
        let row_int = &u_int[(i - 1) * rows.count..i * rows.count];
        if rows.first == 1 {
            halo.y_lo[i] = grid
                .y()
                .lower_edge()
                .value(problem.boundary_y_lower(x, t), |k| row_int[k]);
        } else {
            halo.y_lo[i] = row_int[0];
        }
        halo.y_hi[i] = grid
            .y()
            .upper_edge()
            .value(problem.boundary_y_upper(x, t), |k| {
                row_int[rows.count - 1 - k]
            });
    }

    for j in 0..ny {
        let y = y_pts[j];
        let val_at = |i: usize| -> f64 {
            if j == 0 && rows.first == 1 {
                halo.y_lo[i]
            } else if j == ny - 1 {
                halo.y_hi[i]
            } else {
                u_int[(i - 1) * rows.count + (j - rows.first)]
            }
        };
        halo.x_lo[j] = grid
            .x()
            .lower_edge()
            .value(problem.boundary_x_lower(y, t), |k| val_at(1 + k));
        halo.x_hi[j] = grid
            .x()
            .upper_edge()
            .value(problem.boundary_x_upper(y, t), |k| val_at(nx - 2 - k));
    }
}

/// Full-grid values (row-major, `nx * ny`) at time `t`: the solved values
/// surrounded by the edges [`fill_edge_halo`] reconstructs.
pub(super) fn with_boundaries<P: PdeProblem2D + ?Sized>(
    problem: &P,
    grid: &Grid2D,
    u_int: &[f64],
    t: f64,
) -> Vec<f64> {
    let rows = SolvedRows::of(problem, grid);
    let mut halo = EdgeHalo2D::default();
    fill_edge_halo(problem, grid, &mut halo, u_int, t);

    let mut values = Vec::with_capacity(grid.total());
    values.extend_from_slice(&halo.x_lo);
    for (ii, solved) in u_int.chunks_exact(rows.count).enumerate() {
        if rows.first == 1 {
            values.push(halo.y_lo[ii + 1]);
        }
        values.extend_from_slice(solved);
        values.push(halo.y_hi[ii + 1]);
    }
    values.extend_from_slice(&halo.x_hi);
    values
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
        let grid = Grid2D::new(gx, gy).expect("valid tensor");

        let solution = super::super::Solver2D::new(grid, McsStepper::new(n_time))
            .solve(&problem, t_mat)
            .expect("pure-diffusion heat equation");
        // First sine mode at the centre after 0.25 years, exp(-0.5).
        let exact = 0.6065306597126334;
        let centre = std::f64::consts::FRAC_PI_2;
        let computed = solution.interpolate(centre, centre).expect("within domain");
        let error = (computed - exact).abs();
        assert!(
            error < 0.01,
            "2D heat CS error = {error:.6e}, exact = {exact:.6}, computed = {computed:.6}"
        );
    }

    #[test]
    fn split_work_count_and_midpoints_are_validated() {
        assert_eq!(
            McsStepper::with_damping(2, 100)
                .n_steps()
                .expect("two split intervals"),
            102
        );
        assert!(McsStepper::with_damping(3, 2).time_levels(1.).is_err());
        assert!(
            McsStepper::with_damping(1, 1)
                .time_levels(f64::from_bits(1))
                .is_err()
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
        )
        .expect("valid tensor");
        let maturity = 100.0;
        // Offline 50-digit evaluation of the four scalar resolvents.
        let expected = 3.362142614013233e-7;
        let solution = super::super::Solver2D::new(grid, McsStepper::with_damping(1, 1))
            .solve(&Heat2D, maturity)
            .expect("implicit damping");
        let actual = solution.get_values()[4];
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
        let grid = Grid2D::new(gx, gy).expect("valid tensor");

        let solution = super::super::Solver2D::new(grid, McsStepper::new(10))
            .solve(&problem, 0.05)
            .expect("convection-dominated grid");
        // Independent NumPy matrix exponential of the two separable 39-node
        // upwind generators with zero boundaries. Allow temporal splitting
        // error at ten steps of 0.005, keeping the spatial grid fixed.
        let centre = std::f64::consts::FRAC_PI_2;
        assert!(
            (solution.interpolate(centre, centre).expect("within domain") - 0.9197482332769731)
                .abs()
                < 1e-4
        );

        // The maximum principle also holds at every grid point.
        let initial_max = 1.0;
        let initial_min = 0.0;
        let tol = 1e-9;
        for &v in solution.get_values() {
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
        let grid = Grid2D::new(gx, gy).expect("valid tensor");
        let nx_int = grid.nx_interior();
        let ny_int = grid.y().n_interior();
        let mut u_int = vec![1.0; nx_int * ny_int];

        let stepper = McsStepper::new(10);
        let mut buffers = AdiWorkBuffers::for_problem(&Heat2D, &grid);
        let mut cache = StepCache2D::for_solve(&Heat2D, &grid, 0.3).expect("valid heat operator");
        let mut context = StepContext2D {
            buffers: &mut buffers,
            cache: &mut cache,
        };
        let zero =
            stepper.step_with_context(&Heat2D, &grid, &mut u_int, (0.3, 0.3), 0, &mut context);
        assert!(
            matches!(zero, Err(Error::Validation(ref msg)) if msg.contains("invalid time step")),
            "dt = 0 must be rejected as Validation, got {zero:?}"
        );
        let neg =
            stepper.step_with_context(&Heat2D, &grid, &mut u_int, (0.1, 0.4), 0, &mut context);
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
        )
        .expect("valid tensor");
        let mut cache = HomogeneousCache2D::new(&Heat2D, &grid, 1.0).expect("valid heat operator");
        // Ten distinct factorizations force eviction from the six-slot cache.
        for alpha in [
            0.001, 0.002, 0.003, 0.004, 0.005, 0.006, 0.007, 0.008, 0.009, 0.010,
        ] {
            cache.ops_and_factor(alpha).expect("factor heat operator");
        }
        assert_eq!(cache.factor_count(), 6);
    }

    #[test]
    fn factor2d_handles_all_small_and_tail_grid_sizes_and_default_buffers() {
        let pi = std::f64::consts::PI;
        for nx_int in [1_usize, 2, 3, 4, 5, 7] {
            for ny_int in [1_usize, 2, 3, 5] {
                let grid = Grid2D::new(
                    Grid1D::uniform(0.0, pi, nx_int + 2).expect("x"),
                    Grid1D::uniform(0.0, pi, ny_int + 2).expect("y"),
                )
                .expect("valid tensor");
                let sol = super::super::Solver2D::new(grid.clone(), McsStepper::with_damping(1, 4))
                    .solve(&Heat2D, 0.1)
                    .expect("small grid solve succeeds");
                assert!(
                    sol.get_values().iter().all(|v| v.is_finite()),
                    "non-finite value for ({nx_int}, {ny_int})"
                );

                // Verify AdiWorkBuffers::default() resizes lazily on direct step calls.
                let mut u_int = vec![0.5; nx_int * ny_int];
                let mut default_bufs = AdiWorkBuffers::default();
                let mut cache =
                    StepCache2D::for_solve(&Heat2D, &grid, 0.1).expect("valid heat operator");
                let mut context = StepContext2D {
                    buffers: &mut default_bufs,
                    cache: &mut cache,
                };
                McsStepper::new(4)
                    .step_with_context(&Heat2D, &grid, &mut u_int, (0.1, 0.05), 0, &mut context)
                    .expect("default buffers work");
                assert!(u_int.iter().all(|v| v.is_finite()));
            }
        }
    }
}
