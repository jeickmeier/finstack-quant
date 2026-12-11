//! Two-dimensional ADI operator infrastructure.
//!
//! Provides directional tridiagonal operators for ADI splitting and an
//! explicit cross-derivative operator using the standard four-point stencil
//! on the tensor-product grid.
//!
//! Each ADI sweep applies a 1D tridiagonal solve along one dimension while
//! holding the other dimension fixed. The cross-derivative term is always
//! treated explicitly.

use super::boundary::BoundaryCondition;
use super::grid::Grid1D;
use super::grid2d::Grid2D;
use super::operator::{boundary_scalar, central_stencil, check_pivot, node_stencil};
use super::problem2d::PdeProblem2D;
use finstack_quant_core::Result;

/// The y-levels the ADI systems solve for.
///
/// These are the interior levels, preceded by the lower edge when that edge
/// carries [`BoundaryCondition::Degenerate`]. Solved vectors are row-major
/// with `count` entries per interior x-node; entry `jj` is grid level
/// `first + jj`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SolvedRows {
    /// Grid y-index of the first solved level: 0 with a degenerate lower
    /// edge, 1 otherwise.
    pub(super) first: usize,
    /// Number of solved levels.
    pub(super) count: usize,
}

impl SolvedRows {
    /// Solved y-levels of `problem` on `grid`.
    ///
    /// The kind of the lower y-edge condition may not depend on x or time,
    /// so it is read once ([`super::Solver2D::solve`] checks every x).
    pub(super) fn of<P: PdeProblem2D + ?Sized>(problem: &P, grid: &Grid2D) -> Self {
        let x = grid.x().points()[1];
        let first = usize::from(!matches!(
            problem.boundary_y_lower(x, 0.0),
            BoundaryCondition::Degenerate
        ));
        Self {
            first,
            count: grid.ny() - 1 - first,
        }
    }

    /// The interior levels only.
    #[cfg(test)]
    pub(super) fn interior(grid: &Grid2D) -> Self {
        Self {
            first: 1,
            count: grid.y().n_interior(),
        }
    }
}

/// Precomputed boundary cell widths and linear/exponential extrapolation ratios
/// for one 1D axis of a tensor-product grid.
#[derive(Debug, Clone, Copy)]
pub(super) struct AxisRatios {
    /// Lower boundary cell width `pts[1] - pts[0]`.
    pub(super) h_lower: f64,
    /// Upper boundary cell width `pts[n - 1] - pts[n - 2]`.
    pub(super) h_upper: f64,
    /// `BoundaryCondition::Linear` extrapolation ratio at the lower edge.
    pub(super) lin_lower: f64,
    /// `BoundaryCondition::LinearInExp` extrapolation ratio at the lower edge.
    pub(super) exp_lower: f64,
    /// `BoundaryCondition::Linear` extrapolation ratio at the upper edge.
    pub(super) lin_upper: f64,
    /// `BoundaryCondition::LinearInExp` extrapolation ratio at the upper edge.
    pub(super) exp_upper: f64,
    /// Whether the axis has at least two interior points for slope extrapolation.
    pub(super) has_two_interior: bool,
}

impl AxisRatios {
    /// Precompute boundary widths and extrapolation ratios for `grid`.
    pub(super) fn new(grid: &Grid1D) -> Self {
        let h_lower = grid.h_left(1);
        let last_interior = grid.n() - 2;
        let h_upper = grid.h_right(last_interior);
        let has_two_interior = grid.n_interior() >= 2;
        let (lin_lower, exp_lower, lin_upper, exp_upper) = if has_two_interior {
            let h_int_lower = grid.h_right(1);
            let h_int_upper = grid.h_left(last_interior);
            (
                BoundaryCondition::Linear.extrapolation_ratio(h_lower, h_int_lower, true),
                BoundaryCondition::LinearInExp.extrapolation_ratio(h_lower, h_int_lower, true),
                BoundaryCondition::Linear.extrapolation_ratio(h_upper, h_int_upper, false),
                BoundaryCondition::LinearInExp.extrapolation_ratio(h_upper, h_int_upper, false),
            )
        } else {
            (0.0, 0.0, 0.0, 0.0)
        };
        Self {
            h_lower,
            h_upper,
            lin_lower,
            exp_lower,
            lin_upper,
            exp_upper,
            has_two_interior,
        }
    }

    /// Reconstruct a boundary-node value using cached ratios instead of
    /// recomputing `exp_m1` or cell-width divisions on every boundary node.
    #[inline]
    pub(super) fn boundary_value(
        &self,
        bc: BoundaryCondition,
        is_lower: bool,
        interior: impl Fn(usize) -> f64,
    ) -> f64 {
        match bc {
            BoundaryCondition::Dirichlet(g) => g,
            BoundaryCondition::Neumann(g) => {
                if is_lower {
                    interior(0) - self.h_lower * g
                } else {
                    interior(0) + self.h_upper * g
                }
            }
            BoundaryCondition::Linear => {
                let u1 = interior(0);
                if !self.has_two_interior {
                    return u1;
                }
                let ratio = if is_lower {
                    self.lin_lower
                } else {
                    self.lin_upper
                };
                u1 + ratio * (u1 - interior(1))
            }
            BoundaryCondition::LinearInExp => {
                let u1 = interior(0);
                if !self.has_two_interior {
                    return u1;
                }
                let ratio = if is_lower {
                    self.exp_lower
                } else {
                    self.exp_upper
                };
                u1 + ratio * (u1 - interior(1))
            }
            BoundaryCondition::Degenerate => f64::NAN,
        }
    }
}

/// Precomputed boundary ratios for both axes of a [`Grid2D`].
#[derive(Debug, Clone, Copy)]
pub(super) struct GridRatios2D {
    /// Ratios along the x-axis.
    pub(super) x: AxisRatios,
    /// Ratios along the y-axis.
    pub(super) y: AxisRatios,
}

impl GridRatios2D {
    /// Precompute axis ratios for `grid`.
    pub(super) fn new(grid: &Grid2D) -> Self {
        Self {
            x: AxisRatios::new(grid.x()),
            y: AxisRatios::new(grid.y()),
        }
    }
}

#[inline]
fn apply_lower_bc_cached(
    bc: BoundaryCondition,
    lower0: &mut f64,
    main0: &mut f64,
    upper0: &mut f64,
    n: usize,
    ratios: &AxisRatios,
) -> (f64, f64) {
    let scale = match bc {
        BoundaryCondition::Dirichlet(_) => {
            let scale = *lower0;
            *lower0 = 0.0;
            scale
        }
        BoundaryCondition::Neumann(_) => {
            let scale = -*lower0 * ratios.h_lower;
            *main0 += *lower0;
            *lower0 = 0.0;
            scale
        }
        BoundaryCondition::Linear => {
            if n > 1 {
                let ratio = ratios.lin_lower;
                *main0 += (1.0 + ratio) * *lower0;
                *upper0 -= ratio * *lower0;
            } else {
                *main0 += *lower0;
            }
            *lower0 = 0.0;
            0.0
        }
        BoundaryCondition::LinearInExp => {
            if n > 1 {
                let ratio = ratios.exp_lower;
                *main0 += (1.0 + ratio) * *lower0;
                *upper0 -= ratio * *lower0;
            } else {
                *main0 += *lower0;
            }
            *lower0 = 0.0;
            0.0
        }
        BoundaryCondition::Degenerate => 0.0,
    };
    (scale, scale * boundary_scalar(bc))
}

#[inline]
fn apply_upper_bc_cached(
    bc: BoundaryCondition,
    lower_last: &mut f64,
    main_last: &mut f64,
    upper_last: &mut f64,
    n: usize,
    ratios: &AxisRatios,
) -> (f64, f64) {
    let scale = match bc {
        BoundaryCondition::Dirichlet(_) => {
            let scale = *upper_last;
            *upper_last = 0.0;
            scale
        }
        BoundaryCondition::Neumann(_) => {
            let scale = *upper_last * ratios.h_upper;
            *main_last += *upper_last;
            *upper_last = 0.0;
            scale
        }
        BoundaryCondition::Linear => {
            if n > 1 {
                let ratio = ratios.lin_upper;
                *main_last += (1.0 + ratio) * *upper_last;
                *lower_last -= ratio * *upper_last;
            } else {
                *main_last += *upper_last;
            }
            *upper_last = 0.0;
            0.0
        }
        BoundaryCondition::LinearInExp => {
            if n > 1 {
                let ratio = ratios.exp_upper;
                *main_last += (1.0 + ratio) * *upper_last;
                *lower_last -= ratio * *upper_last;
            } else {
                *main_last += *upper_last;
            }
            *upper_last = 0.0;
            0.0
        }
        BoundaryCondition::Degenerate => 0.0,
    };
    (scale, scale * boundary_scalar(bc))
}

/// Weights of the second-order one-sided first derivative at the first of
/// three nodes whose spacings are `h1` then `h2`.
pub(super) fn forward_difference_weights(h1: f64, h2: f64) -> [f64; 3] {
    let h_sum = h1 + h2;
    [
        -(h1 + h_sum) / (h1 * h_sum),
        h_sum / (h1 * h2),
        -h1 / (h2 * h_sum),
    ]
}

/// Flat-packed 2D ADI directional operators and cross-derivative coefficients.
///
/// Every grid-sized band uses row-major `[ii * ny_int + jj]` layout so both
/// x-direction lockstep loops (inner `jj`) and y-direction line loops (inner
/// `jj`) stream contiguously through cache with zero gather/scatter.
#[derive(Debug, Clone, Default)]
pub(super) struct Operators2D {
    x_lower: Vec<f64>,
    x_main: Vec<f64>,
    x_upper: Vec<f64>,
    y_lower: Vec<f64>,
    y_main: Vec<f64>,
    y_upper: Vec<f64>,
    /// `0.5 * source(x, y, t)` shared by x and y; empty when all source terms are zero.
    half_source: Vec<f64>,
    /// Cross-derivative coefficients `a_xy / (4 * hx * hy)` at solved points.
    pub(super) cross_deriv: Vec<f64>,
    x_bc_lower_scale: Vec<f64>,
    x_bc_upper_scale: Vec<f64>,
    x_bc_lower_rhs: Vec<f64>,
    x_bc_upper_rhs: Vec<f64>,
    y_bc_lower_scale: Vec<f64>,
    y_bc_upper_scale: Vec<f64>,
    y_bc_lower_rhs: Vec<f64>,
    y_bc_upper_rhs: Vec<f64>,
    /// Third weight of the one-sided lower y-edge difference (`jj = 0` to `jj = 2`),
    /// length `nx_int` when `rows.first == 0`, else empty.
    y_lower_edge_upper2: Vec<f64>,
    nx_int: usize,
    ny_int: usize,
    rows: SolvedRows,
}

impl Default for SolvedRows {
    fn default() -> Self {
        Self { first: 1, count: 0 }
    }
}

impl Operators2D {
    /// Assemble all directional operators and the cross-derivative at time `t`.
    pub(super) fn assemble<P: PdeProblem2D + ?Sized>(
        problem: &P,
        grid: &Grid2D,
        ratios: &GridRatios2D,
        t: f64,
    ) -> Self {
        let mut ops = Self::default();
        ops.assemble_into(problem, grid, ratios, t);
        ops
    }

    /// Single-pass in-place assembly reusing existing flat allocations.
    pub(super) fn assemble_into<P: PdeProblem2D + ?Sized>(
        &mut self,
        problem: &P,
        grid: &Grid2D,
        ratios: &GridRatios2D,
        t: f64,
    ) {
        let nx_int = grid.nx_interior();
        let rows = SolvedRows::of(problem, grid);
        let ny_int = rows.count;
        let interior = nx_int * ny_int;

        self.nx_int = nx_int;
        self.ny_int = ny_int;
        self.rows = rows;

        self.x_lower.resize(interior, 0.0);
        self.x_main.resize(interior, 0.0);
        self.x_upper.resize(interior, 0.0);
        self.y_lower.resize(interior, 0.0);
        self.y_main.resize(interior, 0.0);
        self.y_upper.resize(interior, 0.0);
        self.cross_deriv.resize(interior, 0.0);
        self.half_source.clear();

        self.x_bc_lower_scale.resize(ny_int, 0.0);
        self.x_bc_upper_scale.resize(ny_int, 0.0);
        self.x_bc_lower_rhs.resize(ny_int, 0.0);
        self.x_bc_upper_rhs.resize(ny_int, 0.0);

        self.y_bc_lower_scale.resize(nx_int, 0.0);
        self.y_bc_upper_scale.resize(nx_int, 0.0);
        self.y_bc_lower_rhs.resize(nx_int, 0.0);
        self.y_bc_upper_rhs.resize(nx_int, 0.0);

        if rows.first == 0 {
            self.y_lower_edge_upper2.resize(nx_int, 0.0);
        } else {
            self.y_lower_edge_upper2.clear();
        }

        if interior == 0 {
            return;
        }

        let x_pts = grid.x().points();
        let y_pts = grid.y().points();
        let deg_weights = if rows.first == 0 {
            forward_difference_weights(y_pts[1] - y_pts[0], y_pts[2] - y_pts[1])
        } else {
            [0.0; 3]
        };

        for ii in 0..nx_int {
            let i = ii + 1;
            let x = x_pts[i];
            let hx_m = x_pts[i] - x_pts[i - 1];
            let hx_p = x_pts[i + 1] - x_pts[i];
            let hx_avg = 0.5 * (hx_m + hx_p);
            let row_base = ii * ny_int;

            for jj in 0..ny_int {
                let j = jj + rows.first;
                let y = y_pts[j];
                let idx = row_base + jj;

                let reaction = problem.reaction(x, y, t);
                let c_half = 0.5 * reaction;
                let src = problem.source(x, y, t);
                if src != 0.0 {
                    if self.half_source.is_empty() {
                        self.half_source.resize(interior, 0.0);
                    }
                    self.half_source[idx] = 0.5 * src;
                }

                let ax = problem.diffusion_xx(x, y, t);
                let bx = problem.convection_x(x, y, t);
                let (xlo, xmi, xup) = if j == 0 {
                    central_stencil(ax, bx, hx_m, hx_p)
                } else {
                    node_stencil(ax, bx, hx_m, hx_p)
                };
                self.x_lower[idx] = xlo;
                self.x_main[idx] = xmi + c_half;
                self.x_upper[idx] = xup;

                if j == 0 {
                    let by = problem.convection_y(x, y, t);
                    self.y_lower[idx] = 0.0;
                    self.y_main[idx] = by * deg_weights[0] + c_half;
                    self.y_upper[idx] = by * deg_weights[1];
                    self.y_lower_edge_upper2[ii] = by * deg_weights[2];
                    self.cross_deriv[idx] = 0.0;
                } else {
                    let hy_m = y_pts[j] - y_pts[j - 1];
                    let hy_p = y_pts[j + 1] - y_pts[j];
                    let hy_avg = 0.5 * (hy_m + hy_p);
                    let ay = problem.diffusion_yy(x, y, t);
                    let by = problem.convection_y(x, y, t);
                    let (ylo, ymi, yup) = node_stencil(ay, by, hy_m, hy_p);
                    self.y_lower[idx] = ylo;
                    self.y_main[idx] = ymi + c_half;
                    self.y_upper[idx] = yup;
                    let a_xy = problem.mixed_diffusion(x, y, t);
                    self.cross_deriv[idx] = a_xy / (4.0 * hx_avg * hy_avg);
                }
            }

            // Apply lower and upper y-boundaries for x-line `ii`.
            let bc_ylo = problem.boundary_y_lower(x, t);
            let bc_yhi = problem.boundary_y_upper(x, t);
            let (ylo_scale, ylo_rhs) = apply_lower_bc_cached(
                bc_ylo,
                &mut self.y_lower[row_base],
                &mut self.y_main[row_base],
                &mut self.y_upper[row_base],
                ny_int,
                &ratios.y,
            );
            let last_y = row_base + ny_int - 1;
            let (yhi_scale, yhi_rhs) = apply_upper_bc_cached(
                bc_yhi,
                &mut self.y_lower[last_y],
                &mut self.y_main[last_y],
                &mut self.y_upper[last_y],
                ny_int,
                &ratios.y,
            );
            self.y_bc_lower_scale[ii] = ylo_scale;
            self.y_bc_lower_rhs[ii] = ylo_rhs;
            self.y_bc_upper_scale[ii] = yhi_scale;
            self.y_bc_upper_rhs[ii] = yhi_rhs;
        }

        // Apply lower and upper x-boundaries for each y-level `jj`.
        let last_x_base = (nx_int - 1) * ny_int;
        for jj in 0..ny_int {
            let y = y_pts[jj + rows.first];
            let bc_xlo = problem.boundary_x_lower(y, t);
            let bc_xhi = problem.boundary_x_upper(y, t);
            let (xlo_scale, xlo_rhs) = apply_lower_bc_cached(
                bc_xlo,
                &mut self.x_lower[jj],
                &mut self.x_main[jj],
                &mut self.x_upper[jj],
                nx_int,
                &ratios.x,
            );
            let last_x = last_x_base + jj;
            let (xhi_scale, xhi_rhs) = apply_upper_bc_cached(
                bc_xhi,
                &mut self.x_lower[last_x],
                &mut self.x_main[last_x],
                &mut self.x_upper[last_x],
                nx_int,
                &ratios.x,
            );
            self.x_bc_lower_scale[jj] = xlo_scale;
            self.x_bc_lower_rhs[jj] = xlo_rhs;
            self.x_bc_upper_scale[jj] = xhi_scale;
            self.x_bc_upper_rhs[jj] = xhi_rhs;
        }
    }

    /// Refresh the boundary RHS corrections for time-varying boundary values
    /// along all x- and y-lines at time `t`.
    pub(super) fn set_boundary_rhs<P: PdeProblem2D + ?Sized>(
        &mut self,
        problem: &P,
        grid: &Grid2D,
        t: f64,
    ) {
        let x_pts = grid.x().points();
        let y_pts = grid.y().points();
        for jj in 0..self.ny_int {
            let y = y_pts[jj + self.rows.first];
            self.x_bc_lower_rhs[jj] =
                self.x_bc_lower_scale[jj] * boundary_scalar(problem.boundary_x_lower(y, t));
            self.x_bc_upper_rhs[jj] =
                self.x_bc_upper_scale[jj] * boundary_scalar(problem.boundary_x_upper(y, t));
        }
        for ii in 0..self.nx_int {
            let x = x_pts[ii + 1];
            self.y_bc_lower_rhs[ii] =
                self.y_bc_lower_scale[ii] * boundary_scalar(problem.boundary_y_lower(x, t));
            self.y_bc_upper_rhs[ii] =
                self.y_bc_upper_scale[ii] * boundary_scalar(problem.boundary_y_upper(x, t));
        }
    }

    /// Apply `A_x` (plus source and boundary corrections) to `u_int` into `out`
    /// using contiguous `jj`-inner loops.
    pub(super) fn apply_x(&self, u_int: &[f64], out: &mut [f64]) {
        let nx = self.nx_int;
        let ny = self.ny_int;
        let has_src = !self.half_source.is_empty();
        if nx == 0 || ny == 0 {
            return;
        }

        if nx == 1 {
            for jj in 0..ny {
                let mut v =
                    self.x_main[jj] * u_int[jj] + self.x_bc_lower_rhs[jj] + self.x_bc_upper_rhs[jj];
                if has_src {
                    v += self.half_source[jj];
                }
                out[jj] = v;
            }
            return;
        }

        // Row ii = 0
        {
            let m0 = &self.x_main[..ny];
            let up0 = &self.x_upper[..ny];
            let u0 = &u_int[..ny];
            let u1 = &u_int[ny..2 * ny];
            let bc = &self.x_bc_lower_rhs[..ny];
            let dst = &mut out[..ny];
            if has_src {
                let s0 = &self.half_source[..ny];
                for jj in 0..ny {
                    dst[jj] = m0[jj] * u0[jj] + up0[jj] * u1[jj] + s0[jj] + bc[jj];
                }
            } else {
                for jj in 0..ny {
                    dst[jj] = m0[jj] * u0[jj] + up0[jj] * u1[jj] + bc[jj];
                }
            }
        }

        // Interior rows ii = 1..nx - 1
        for ii in 1..nx - 1 {
            let base = ii * ny;
            let lo = &self.x_lower[base..base + ny];
            let mi = &self.x_main[base..base + ny];
            let up = &self.x_upper[base..base + ny];
            let um = &u_int[base - ny..base];
            let uc = &u_int[base..base + ny];
            let up_u = &u_int[base + ny..base + 2 * ny];
            let dst = &mut out[base..base + ny];
            if has_src {
                let src = &self.half_source[base..base + ny];
                for jj in 0..ny {
                    dst[jj] = lo[jj] * um[jj] + mi[jj] * uc[jj] + up[jj] * up_u[jj] + src[jj];
                }
            } else {
                for jj in 0..ny {
                    dst[jj] = lo[jj] * um[jj] + mi[jj] * uc[jj] + up[jj] * up_u[jj];
                }
            }
        }

        // Last row ii = nx - 1
        {
            let base = (nx - 1) * ny;
            let lo = &self.x_lower[base..base + ny];
            let mi = &self.x_main[base..base + ny];
            let um = &u_int[base - ny..base];
            let uc = &u_int[base..base + ny];
            let bc = &self.x_bc_upper_rhs[..ny];
            let dst = &mut out[base..base + ny];
            if has_src {
                let src = &self.half_source[base..base + ny];
                for jj in 0..ny {
                    dst[jj] = lo[jj] * um[jj] + mi[jj] * uc[jj] + src[jj] + bc[jj];
                }
            } else {
                for jj in 0..ny {
                    dst[jj] = lo[jj] * um[jj] + mi[jj] * uc[jj] + bc[jj];
                }
            }
        }
    }

    /// Fused MCS x-corrector: `y0[idx] += weight * ((A_x * u_int)[idx] - ax_u[idx])`.
    pub(super) fn add_x_correction(
        &self,
        u_int: &[f64],
        ax_u: &[f64],
        y0: &mut [f64],
        weight: f64,
    ) {
        let nx = self.nx_int;
        let ny = self.ny_int;
        let has_src = !self.half_source.is_empty();
        if nx == 0 || ny == 0 {
            return;
        }

        if nx == 1 {
            for jj in 0..ny {
                let mut v =
                    self.x_main[jj] * u_int[jj] + self.x_bc_lower_rhs[jj] + self.x_bc_upper_rhs[jj];
                if has_src {
                    v += self.half_source[jj];
                }
                y0[jj] += weight * (v - ax_u[jj]);
            }
            return;
        }

        // Row ii = 0
        {
            let m0 = &self.x_main[..ny];
            let up0 = &self.x_upper[..ny];
            let u0 = &u_int[..ny];
            let u1 = &u_int[ny..2 * ny];
            let bc = &self.x_bc_lower_rhs[..ny];
            let old = &ax_u[..ny];
            let dst = &mut y0[..ny];
            if has_src {
                let s0 = &self.half_source[..ny];
                for jj in 0..ny {
                    let v = m0[jj] * u0[jj] + up0[jj] * u1[jj] + s0[jj] + bc[jj];
                    dst[jj] += weight * (v - old[jj]);
                }
            } else {
                for jj in 0..ny {
                    let v = m0[jj] * u0[jj] + up0[jj] * u1[jj] + bc[jj];
                    dst[jj] += weight * (v - old[jj]);
                }
            }
        }

        // Interior rows ii = 1..nx - 1
        for ii in 1..nx - 1 {
            let base = ii * ny;
            let lo = &self.x_lower[base..base + ny];
            let mi = &self.x_main[base..base + ny];
            let up = &self.x_upper[base..base + ny];
            let um = &u_int[base - ny..base];
            let uc = &u_int[base..base + ny];
            let up_u = &u_int[base + ny..base + 2 * ny];
            let old = &ax_u[base..base + ny];
            let dst = &mut y0[base..base + ny];
            if has_src {
                let src = &self.half_source[base..base + ny];
                for jj in 0..ny {
                    let v = lo[jj] * um[jj] + mi[jj] * uc[jj] + up[jj] * up_u[jj] + src[jj];
                    dst[jj] += weight * (v - old[jj]);
                }
            } else {
                for jj in 0..ny {
                    let v = lo[jj] * um[jj] + mi[jj] * uc[jj] + up[jj] * up_u[jj];
                    dst[jj] += weight * (v - old[jj]);
                }
            }
        }

        // Last row ii = nx - 1
        {
            let base = (nx - 1) * ny;
            let lo = &self.x_lower[base..base + ny];
            let mi = &self.x_main[base..base + ny];
            let um = &u_int[base - ny..base];
            let uc = &u_int[base..base + ny];
            let bc = &self.x_bc_upper_rhs[..ny];
            let old = &ax_u[base..base + ny];
            let dst = &mut y0[base..base + ny];
            if has_src {
                let src = &self.half_source[base..base + ny];
                for jj in 0..ny {
                    let v = lo[jj] * um[jj] + mi[jj] * uc[jj] + src[jj] + bc[jj];
                    dst[jj] += weight * (v - old[jj]);
                }
            } else {
                for jj in 0..ny {
                    let v = lo[jj] * um[jj] + mi[jj] * uc[jj] + bc[jj];
                    dst[jj] += weight * (v - old[jj]);
                }
            }
        }
    }

    /// Apply `A_y` (plus source and boundary corrections) to `u_int` into `out`
    /// directly on contiguous y-slices.
    pub(super) fn apply_y(&self, u_int: &[f64], out: &mut [f64]) {
        let nx = self.nx_int;
        let ny = self.ny_int;
        let has_src = !self.half_source.is_empty();
        let has_deg = !self.y_lower_edge_upper2.is_empty();
        if nx == 0 || ny == 0 {
            return;
        }

        if ny == 1 {
            for ii in 0..nx {
                let mut v =
                    self.y_main[ii] * u_int[ii] + self.y_bc_lower_rhs[ii] + self.y_bc_upper_rhs[ii];
                if has_src {
                    v += self.half_source[ii];
                }
                out[ii] = v;
            }
            return;
        }

        let last = ny - 1;
        for ii in 0..nx {
            let base = ii * ny;
            let lo = &self.y_lower[base..base + ny];
            let mi = &self.y_main[base..base + ny];
            let up = &self.y_upper[base..base + ny];
            let u = &u_int[base..base + ny];
            let dst = &mut out[base..base + ny];

            let mut v0 = mi[0] * u[0] + up[0] * u[1] + self.y_bc_lower_rhs[ii];
            if has_deg {
                v0 += self.y_lower_edge_upper2[ii] * u[2];
            }
            if has_src {
                let src = &self.half_source[base..base + ny];
                dst[0] = v0 + src[0];
                for jj in 1..last {
                    dst[jj] = lo[jj] * u[jj - 1] + mi[jj] * u[jj] + up[jj] * u[jj + 1] + src[jj];
                }
                dst[last] = lo[last] * u[last - 1]
                    + mi[last] * u[last]
                    + src[last]
                    + self.y_bc_upper_rhs[ii];
            } else {
                dst[0] = v0;
                for jj in 1..last {
                    dst[jj] = lo[jj] * u[jj - 1] + mi[jj] * u[jj] + up[jj] * u[jj + 1];
                }
                dst[last] = lo[last] * u[last - 1] + mi[last] * u[last] + self.y_bc_upper_rhs[ii];
            }
        }
    }

    /// Fused MCS y-corrector: `y0[idx] += weight * ((A_y * u_int)[idx] - ay_u[idx])`.
    pub(super) fn add_y_correction(
        &self,
        u_int: &[f64],
        ay_u: &[f64],
        y0: &mut [f64],
        weight: f64,
    ) {
        let nx = self.nx_int;
        let ny = self.ny_int;
        let has_src = !self.half_source.is_empty();
        let has_deg = !self.y_lower_edge_upper2.is_empty();
        if nx == 0 || ny == 0 {
            return;
        }

        if ny == 1 {
            for ii in 0..nx {
                let mut v =
                    self.y_main[ii] * u_int[ii] + self.y_bc_lower_rhs[ii] + self.y_bc_upper_rhs[ii];
                if has_src {
                    v += self.half_source[ii];
                }
                y0[ii] += weight * (v - ay_u[ii]);
            }
            return;
        }

        let last = ny - 1;
        for ii in 0..nx {
            let base = ii * ny;
            let lo = &self.y_lower[base..base + ny];
            let mi = &self.y_main[base..base + ny];
            let up = &self.y_upper[base..base + ny];
            let u = &u_int[base..base + ny];
            let old = &ay_u[base..base + ny];
            let dst = &mut y0[base..base + ny];

            let mut v0 = mi[0] * u[0] + up[0] * u[1] + self.y_bc_lower_rhs[ii];
            if has_deg {
                v0 += self.y_lower_edge_upper2[ii] * u[2];
            }
            if has_src {
                let src = &self.half_source[base..base + ny];
                dst[0] += weight * (v0 + src[0] - old[0]);
                for jj in 1..last {
                    let v = lo[jj] * u[jj - 1] + mi[jj] * u[jj] + up[jj] * u[jj + 1] + src[jj];
                    dst[jj] += weight * (v - old[jj]);
                }
                let vl = lo[last] * u[last - 1]
                    + mi[last] * u[last]
                    + src[last]
                    + self.y_bc_upper_rhs[ii];
                dst[last] += weight * (vl - old[last]);
            } else {
                dst[0] += weight * (v0 - old[0]);
                for jj in 1..last {
                    let v = lo[jj] * u[jj - 1] + mi[jj] * u[jj] + up[jj] * u[jj + 1];
                    dst[jj] += weight * (v - old[jj]);
                }
                let vl = lo[last] * u[last - 1] + mi[last] * u[last] + self.y_bc_upper_rhs[ii];
                dst[last] += weight * (vl - old[last]);
            }
        }
    }
}

/// Pre-factored directional tridiagonal LU factors for one `alpha = theta * dt`.
///
/// X-factors stay in `[ii * ny_int + jj]` layout for lockstep contiguous
/// vectorization across all `ny_int` x-lines. Y-factors pack groups of 4
/// consecutive x-rows in `[block * 4 * ny_int + jj * 4 + lane]` interleaved
/// layout (plus a scalar row-major tail for `nx_int % 4`) for 4-wide SIMD
/// tridiagonal sweeps.
#[derive(Debug, Clone, Default)]
pub(super) struct Factor2D {
    alpha_bits: u64,
    x_w: Vec<f64>,
    x_inv_d: Vec<f64>,
    x_u_fac: Vec<f64>,
    y_w: Vec<f64>,
    y_inv_d: Vec<f64>,
    y_u_fac: Vec<f64>,
    y_edge_factor: Vec<f64>,
}

impl Factor2D {
    /// Bit pattern of the `alpha` this factorization was built for.
    #[inline]
    pub(super) fn alpha_bits(&self) -> u64 {
        self.alpha_bits
    }

    /// Factor both directional operators of `ops` for implicit weight `alpha`.
    pub(super) fn factor(ops: &Operators2D, alpha: f64) -> Result<Self> {
        let mut factor = Self::default();
        factor.factor_into(ops, alpha)?;
        Ok(factor)
    }

    /// Factor both directional operators in place, reusing existing allocations.
    pub(super) fn factor_into(&mut self, ops: &Operators2D, alpha: f64) -> Result<()> {
        let nx = ops.nx_int;
        let ny = ops.ny_int;
        let interior = nx * ny;

        self.alpha_bits = alpha.to_bits();
        self.x_w.resize(interior, 0.0);
        self.x_inv_d.resize(interior, 0.0);
        self.x_u_fac.resize(interior, 0.0);
        self.y_w.resize(interior, 0.0);
        self.y_inv_d.resize(interior, 0.0);
        self.y_u_fac.resize(interior, 0.0);

        let has_deg = !ops.y_lower_edge_upper2.is_empty();
        if has_deg {
            self.y_edge_factor.resize(nx, 0.0);
        } else {
            self.y_edge_factor.clear();
        }

        if interior == 0 {
            return Ok(());
        }

        // --- X-direction factorization (row-major [ii * ny + jj]) ---
        for jj in 0..ny {
            let d0 = 1.0 - alpha * ops.x_main[jj];
            check_pivot(d0, 1.0, alpha * ops.x_main[jj], 0, nx)?;
            let inv_d0 = 1.0 / d0;
            if !inv_d0.is_finite() {
                check_pivot(0.0, 1.0, alpha * ops.x_main[jj], 0, nx)?;
            }
            self.x_w[jj] = 0.0;
            self.x_inv_d[jj] = inv_d0;
            self.x_u_fac[jj] = if nx > 1 {
                (-alpha * ops.x_upper[jj]) * inv_d0
            } else {
                0.0
            };
        }

        for ii in 1..nx {
            let base = ii * ny;
            let prev = base - ny;
            for jj in 0..ny {
                let a_i = -alpha * ops.x_lower[base + jj];
                let c_prev = -alpha * ops.x_upper[prev + jj];
                let w = a_i * self.x_inv_d[prev + jj];
                let diag = 1.0 - alpha * ops.x_main[base + jj];
                let off = w * c_prev;
                let d_i = diag - off;
                check_pivot(d_i, diag, off, ii, nx)?;
                let inv_d = 1.0 / d_i;
                if !inv_d.is_finite() {
                    check_pivot(0.0, diag, off, ii, nx)?;
                }
                self.x_w[base + jj] = w;
                self.x_inv_d[base + jj] = inv_d;
                self.x_u_fac[base + jj] = if ii + 1 < nx {
                    (-alpha * ops.x_upper[base + jj]) * inv_d
                } else {
                    0.0
                };
            }
        }

        // --- Y-direction factorization (4-wide interleaved blocks + scalar tail) ---
        let n_blocks = nx / 4;
        let blk_end = n_blocks * 4;
        for ii in 0..nx {
            let base = ii * ny;
            let mut d0 = 1.0 - alpha * ops.y_main[base];
            let mut upper0 = -alpha * ops.y_upper[base];
            if has_deg {
                let u2 = ops.y_lower_edge_upper2[ii];
                if u2 != 0.0 {
                    check_pivot(ops.y_upper[base + 1], u2, 0.0, 1, ny)?;
                    let ef = u2 / ops.y_upper[base + 1];
                    self.y_edge_factor[ii] = ef;
                    d0 += ef * alpha * ops.y_lower[base + 1];
                    upper0 -= ef * (1.0 - alpha * ops.y_main[base + 1]);
                } else {
                    self.y_edge_factor[ii] = 0.0;
                }
            }
            check_pivot(d0, 1.0, alpha * ops.y_main[base], 0, ny)?;
            let mut inv_d_prev = 1.0 / d0;
            if !inv_d_prev.is_finite() {
                check_pivot(0.0, 1.0, alpha * ops.y_main[base], 0, ny)?;
            }

            let store = |arr_w: &mut [f64],
                         arr_inv: &mut [f64],
                         arr_uf: &mut [f64],
                         jj: usize,
                         w_v: f64,
                         inv_v: f64,
                         uf_v: f64| {
                let dst = if ii < blk_end {
                    let b = ii / 4;
                    let lane = ii % 4;
                    b * 4 * ny + jj * 4 + lane
                } else {
                    base + jj
                };
                arr_w[dst] = w_v;
                arr_inv[dst] = inv_v;
                arr_uf[dst] = uf_v;
            };

            let u_fac0 = if ny > 1 { upper0 * inv_d_prev } else { 0.0 };
            store(
                &mut self.y_w,
                &mut self.y_inv_d,
                &mut self.y_u_fac,
                0,
                0.0,
                inv_d_prev,
                u_fac0,
            );

            let mut c_prev = upper0;
            for jj in 1..ny {
                let a_j = -alpha * ops.y_lower[base + jj];
                let w = a_j * inv_d_prev;
                let diag = 1.0 - alpha * ops.y_main[base + jj];
                let off = w * c_prev;
                let d_j = diag - off;
                check_pivot(d_j, diag, off, jj, ny)?;
                let inv_d = 1.0 / d_j;
                if !inv_d.is_finite() {
                    check_pivot(0.0, diag, off, jj, ny)?;
                }
                let c_j = -alpha * ops.y_upper[base + jj];
                let u_fac = if jj + 1 < ny { c_j * inv_d } else { 0.0 };
                store(
                    &mut self.y_w,
                    &mut self.y_inv_d,
                    &mut self.y_u_fac,
                    jj,
                    w,
                    inv_d,
                    u_fac,
                );
                inv_d_prev = inv_d;
                c_prev = c_j;
            }
        }

        Ok(())
    }

    /// Solve `(I - alpha * A_x) out = rhs [- alpha * explicit_ax] + alpha * (src + bc_x)`
    /// using lockstep contiguous `jj`-inner sweeps.
    pub(super) fn solve_x(
        &self,
        ops: &Operators2D,
        alpha: f64,
        rhs: &[f64],
        explicit_ax: Option<&[f64]>,
        out: &mut [f64],
    ) {
        let nx = ops.nx_int;
        let ny = ops.ny_int;
        let has_src = !ops.half_source.is_empty();
        if nx == 0 || ny == 0 {
            return;
        }

        // Row ii = 0
        {
            let rhs0 = &rhs[..ny];
            let bc_lo = &ops.x_bc_lower_rhs[..ny];
            let out0 = &mut out[..ny];
            match (explicit_ax, has_src) {
                (Some(ax), false) => {
                    let ax0 = &ax[..ny];
                    for jj in 0..ny {
                        out0[jj] = rhs0[jj] - alpha * ax0[jj] + alpha * bc_lo[jj];
                    }
                }
                (None, false) => {
                    for jj in 0..ny {
                        out0[jj] = rhs0[jj] + alpha * bc_lo[jj];
                    }
                }
                (Some(ax), true) => {
                    let ax0 = &ax[..ny];
                    let s0 = &ops.half_source[..ny];
                    for jj in 0..ny {
                        out0[jj] = rhs0[jj] - alpha * ax0[jj] + alpha * s0[jj] + alpha * bc_lo[jj];
                    }
                }
                (None, true) => {
                    let s0 = &ops.half_source[..ny];
                    for jj in 0..ny {
                        out0[jj] = rhs0[jj] + alpha * s0[jj] + alpha * bc_lo[jj];
                    }
                }
            }
            if nx == 1 {
                let bc_hi = &ops.x_bc_upper_rhs[..ny];
                let inv0 = &self.x_inv_d[..ny];
                for jj in 0..ny {
                    out0[jj] = (out0[jj] + alpha * bc_hi[jj]) * inv0[jj];
                }
                return;
            }
        }

        // Forward sweep rows ii = 1..nx
        let last = nx - 1;
        for ii in 1..nx {
            let base = ii * ny;
            let (prev_all, cur_all) = out.split_at_mut(base);
            let prev_row = &prev_all[base - ny..base];
            let cur_row = &mut cur_all[..ny];
            let rhs_row = &rhs[base..base + ny];
            let w_row = &self.x_w[base..base + ny];
            match (explicit_ax, has_src) {
                (Some(ax), false) => {
                    let ax_row = &ax[base..base + ny];
                    for jj in 0..ny {
                        cur_row[jj] = (rhs_row[jj] - alpha * ax_row[jj]) - w_row[jj] * prev_row[jj];
                    }
                }
                (None, false) => {
                    for jj in 0..ny {
                        cur_row[jj] = rhs_row[jj] - w_row[jj] * prev_row[jj];
                    }
                }
                (Some(ax), true) => {
                    let ax_row = &ax[base..base + ny];
                    let src_row = &ops.half_source[base..base + ny];
                    for jj in 0..ny {
                        cur_row[jj] = (rhs_row[jj] - alpha * ax_row[jj] + alpha * src_row[jj])
                            - w_row[jj] * prev_row[jj];
                    }
                }
                (None, true) => {
                    let src_row = &ops.half_source[base..base + ny];
                    for jj in 0..ny {
                        cur_row[jj] =
                            (rhs_row[jj] + alpha * src_row[jj]) - w_row[jj] * prev_row[jj];
                    }
                }
            }
            if ii == last {
                let bc_hi = &ops.x_bc_upper_rhs[..ny];
                for jj in 0..ny {
                    cur_row[jj] += alpha * bc_hi[jj];
                }
            }
        }

        // Backward sweep
        {
            let base = last * ny;
            let inv_last = &self.x_inv_d[base..base + ny];
            let out_last = &mut out[base..base + ny];
            for jj in 0..ny {
                out_last[jj] *= inv_last[jj];
            }
        }
        for ii in (0..last).rev() {
            let base = ii * ny;
            let (cur_all, next_all) = out.split_at_mut(base + ny);
            let cur_row = &mut cur_all[base..base + ny];
            let next_row = &next_all[..ny];
            let inv_row = &self.x_inv_d[base..base + ny];
            let uf_row = &self.x_u_fac[base..base + ny];
            for jj in 0..ny {
                cur_row[jj] = cur_row[jj] * inv_row[jj] - uf_row[jj] * next_row[jj];
            }
        }
    }

    /// Solve `(I - alpha * A_y) out = rhs [- alpha * explicit_ay] + alpha * (src + bc_y)`
    /// using 4-wide batched SIMD blocks and a scalar tail for `nx_int % 4`.
    pub(super) fn solve_y(
        &self,
        ops: &Operators2D,
        alpha: f64,
        rhs: &[f64],
        explicit_ay: Option<&[f64]>,
        out: &mut [f64],
    ) {
        let nx = ops.nx_int;
        let ny = ops.ny_int;
        let has_src = !ops.half_source.is_empty();
        if nx == 0 || ny == 0 {
            return;
        }

        if ny == 1 {
            for ii in 0..nx {
                let mut val = rhs[ii];
                if let Some(ay) = explicit_ay {
                    val -= alpha * ay[ii];
                }
                if has_src {
                    val += alpha * ops.half_source[ii];
                }
                val += alpha * ops.y_bc_lower_rhs[ii] + alpha * ops.y_bc_upper_rhs[ii];
                out[ii] = val * self.y_inv_d[ii];
            }
            return;
        }

        let has_edge = !self.y_edge_factor.is_empty();
        let n_blocks = nx / 4;
        let blk_stride = 4 * ny;
        let last = ny - 1;

        // 4-wide SIMD batched blocks
        for b in 0..n_blocks {
            let i0 = b * 4;
            let off = b * blk_stride;
            let bw = &self.y_w[off..off + blk_stride];
            let binv = &self.y_inv_d[off..off + blk_stride];
            let buf = &self.y_u_fac[off..off + blk_stride];

            let (r0, rest) = rhs[off..off + blk_stride].split_at(ny);
            let (r1, rest) = rest.split_at(ny);
            let (r2, r3) = rest.split_at(ny);

            let (o0, rest) = out[off..off + blk_stride].split_at_mut(ny);
            let (o1, rest) = rest.split_at_mut(ny);
            let (o2, o3) = rest.split_at_mut(ny);

            let ay_rows = explicit_ay.map(|ay| {
                let (a0, rest) = ay[off..off + blk_stride].split_at(ny);
                let (a1, rest) = rest.split_at(ny);
                let (a2, a3) = rest.split_at(ny);
                (a0, a1, a2, a3)
            });
            let src_rows = has_src.then(|| {
                let (s0, rest) = ops.half_source[off..off + blk_stride].split_at(ny);
                let (s1, rest) = rest.split_at(ny);
                let (s2, s3) = rest.split_at(ny);
                (s0, s1, s2, s3)
            });

            let rhs4 = |jj: usize| -> [f64; 4] {
                let mut v = [r0[jj], r1[jj], r2[jj], r3[jj]];
                if let Some((a0, a1, a2, a3)) = ay_rows {
                    v[0] -= alpha * a0[jj];
                    v[1] -= alpha * a1[jj];
                    v[2] -= alpha * a2[jj];
                    v[3] -= alpha * a3[jj];
                }
                if let Some((s0, s1, s2, s3)) = src_rows {
                    v[0] += alpha * s0[jj];
                    v[1] += alpha * s1[jj];
                    v[2] += alpha * s2[jj];
                    v[3] += alpha * s3[jj];
                }
                v
            };

            let bc_lo = &ops.y_bc_lower_rhs[i0..i0 + 4];
            let bc_hi = &ops.y_bc_upper_rhs[i0..i0 + 4];

            let mut c0 = rhs4(0);
            for lane in 0..4 {
                c0[lane] += alpha * bc_lo[lane];
            }

            let (mut prev, fwd_start) = if has_edge {
                let ef = &self.y_edge_factor[i0..i0 + 4];
                let c1 = rhs4(1);
                let p0 = [
                    c0[0] - ef[0] * c1[0],
                    c0[1] - ef[1] * c1[1],
                    c0[2] - ef[2] * c1[2],
                    c0[3] - ef[3] * c1[3],
                ];
                o0[0] = p0[0];
                o1[0] = p0[1];
                o2[0] = p0[2];
                o3[0] = p0[3];
                let w1 = &bw[4..8];
                let p1 = [
                    c1[0] - w1[0] * p0[0],
                    c1[1] - w1[1] * p0[1],
                    c1[2] - w1[2] * p0[2],
                    c1[3] - w1[3] * p0[3],
                ];
                o0[1] = p1[0];
                o1[1] = p1[1];
                o2[1] = p1[2];
                o3[1] = p1[3];
                (p1, 2_usize)
            } else {
                o0[0] = c0[0];
                o1[0] = c0[1];
                o2[0] = c0[2];
                o3[0] = c0[3];
                (c0, 1_usize)
            };

            for jj in fwd_start..last {
                let cj = rhs4(jj);
                let w = &bw[jj * 4..jj * 4 + 4];
                prev = [
                    cj[0] - w[0] * prev[0],
                    cj[1] - w[1] * prev[1],
                    cj[2] - w[2] * prev[2],
                    cj[3] - w[3] * prev[3],
                ];
                o0[jj] = prev[0];
                o1[jj] = prev[1];
                o2[jj] = prev[2];
                o3[jj] = prev[3];
            }

            let mut cl = rhs4(last);
            for lane in 0..4 {
                cl[lane] += alpha * bc_hi[lane];
            }
            let wl = &bw[last * 4..last * 4 + 4];
            let yl = [
                cl[0] - wl[0] * prev[0],
                cl[1] - wl[1] * prev[1],
                cl[2] - wl[2] * prev[2],
                cl[3] - wl[3] * prev[3],
            ];

            let inv_l = &binv[last * 4..last * 4 + 4];
            let mut next = [
                yl[0] * inv_l[0],
                yl[1] * inv_l[1],
                yl[2] * inv_l[2],
                yl[3] * inv_l[3],
            ];
            o0[last] = next[0];
            o1[last] = next[1];
            o2[last] = next[2];
            o3[last] = next[3];

            for jj in (0..last).rev() {
                let inv = &binv[jj * 4..jj * 4 + 4];
                let uf = &buf[jj * 4..jj * 4 + 4];
                next = [
                    o0[jj] * inv[0] - uf[0] * next[0],
                    o1[jj] * inv[1] - uf[1] * next[1],
                    o2[jj] * inv[2] - uf[2] * next[2],
                    o3[jj] * inv[3] - uf[3] * next[3],
                ];
                o0[jj] = next[0];
                o1[jj] = next[1];
                o2[jj] = next[2];
                o3[jj] = next[3];
            }
        }

        // Scalar tail for remaining nx % 4 rows
        for ii in (n_blocks * 4)..nx {
            let base = ii * ny;
            let w = &self.y_w[base..base + ny];
            let inv = &self.y_inv_d[base..base + ny];
            let uf = &self.y_u_fac[base..base + ny];
            let r = &rhs[base..base + ny];
            let o = &mut out[base..base + ny];
            let ay = explicit_ay.map(|s| &s[base..base + ny]);
            let src = has_src.then(|| &ops.half_source[base..base + ny]);

            let rhs_at = |jj: usize| -> f64 {
                let mut v = r[jj];
                if let Some(a) = ay {
                    v -= alpha * a[jj];
                }
                if let Some(s) = src {
                    v += alpha * s[jj];
                }
                v
            };

            let c0 = rhs_at(0) + alpha * ops.y_bc_lower_rhs[ii];
            let (mut prev, fwd_start) = if has_edge {
                let c1 = rhs_at(1);
                let p0 = c0 - self.y_edge_factor[ii] * c1;
                o[0] = p0;
                let p1 = c1 - w[1] * p0;
                o[1] = p1;
                (p1, 2_usize)
            } else {
                o[0] = c0;
                (c0, 1_usize)
            };

            for jj in fwd_start..last {
                prev = rhs_at(jj) - w[jj] * prev;
                o[jj] = prev;
            }

            let yl = (rhs_at(last) + alpha * ops.y_bc_upper_rhs[ii]) - w[last] * prev;
            let mut next = yl * inv[last];
            o[last] = next;
            for jj in (0..last).rev() {
                next = o[jj] * inv[jj] - uf[jj] * next;
                o[jj] = next;
            }
        }
    }
}

/// Apply the cross-derivative operator to a 2D solution vector, writing
/// `a_xy / (4 hx hy) * [u(i+1,j+1) - u(i+1,j-1) - u(i-1,j+1) + u(i-1,j-1)]`
/// into `out`.
///
/// The Modified Craig-Sneyd ADI stepper applies this into caller-owned scratch
/// buffers using branchless aligned slices along the contiguous y-dimension.
pub(super) fn apply_cross_derivative(
    out: &mut [f64],
    cross_coeffs: &[f64],
    u_full: &[f64],
    grid: &Grid2D,
    rows: SolvedRows,
) {
    let nx_int = grid.nx_interior();
    let ny_int = rows.count;
    let ny = grid.ny();
    let n_mid = ny - 2;
    let deg_offset = usize::from(rows.first == 0);

    debug_assert_eq!(u_full.len(), grid.total());
    debug_assert_eq!(cross_coeffs.len(), nx_int * ny_int);
    debug_assert_eq!(out.len(), nx_int * ny_int);

    for ii in 0..nx_int {
        let i = ii + 1;
        let row_p = &u_full[(i + 1) * ny..(i + 2) * ny];
        let row_m = &u_full[(i - 1) * ny..i * ny];
        let out_row = &mut out[ii * ny_int..(ii + 1) * ny_int];
        let cc_row = &cross_coeffs[ii * ny_int..(ii + 1) * ny_int];

        if deg_offset == 1 {
            out_row[0] = 0.0;
        }
        let out_mid = &mut out_row[deg_offset..deg_offset + n_mid];
        let cc_mid = &cc_row[deg_offset..deg_offset + n_mid];
        let up_p = &row_p[2..ny];
        let up_m = &row_p[0..n_mid];
        let um_p = &row_m[2..ny];
        let um_m = &row_m[0..n_mid];

        for k in 0..n_mid {
            out_mid[k] = cc_mid[k] * (up_p[k] - up_m[k] - um_p[k] + um_m[k]);
        }
    }
}

/// Fused MCS mixed-term corrector:
/// `y0[idx] += half_dt * (cross_y2[idx] - cross_old[idx])` directly into `y0`.
pub(super) fn add_cross_correction(
    y0: &mut [f64],
    cross_old: &[f64],
    cross_coeffs: &[f64],
    u_full: &[f64],
    grid: &Grid2D,
    rows: SolvedRows,
    half_dt: f64,
) {
    let nx_int = grid.nx_interior();
    let ny_int = rows.count;
    let ny = grid.ny();
    let n_mid = ny - 2;
    let deg_offset = usize::from(rows.first == 0);

    debug_assert_eq!(u_full.len(), grid.total());
    debug_assert_eq!(cross_coeffs.len(), nx_int * ny_int);
    debug_assert_eq!(y0.len(), nx_int * ny_int);
    debug_assert_eq!(cross_old.len(), nx_int * ny_int);

    for ii in 0..nx_int {
        let i = ii + 1;
        let row_p = &u_full[(i + 1) * ny..(i + 2) * ny];
        let row_m = &u_full[(i - 1) * ny..i * ny];
        let y0_row = &mut y0[ii * ny_int..(ii + 1) * ny_int];
        let old_row = &cross_old[ii * ny_int..(ii + 1) * ny_int];
        let cc_row = &cross_coeffs[ii * ny_int..(ii + 1) * ny_int];

        if deg_offset == 1 {
            y0_row[0] -= half_dt * old_row[0];
        }
        let y0_mid = &mut y0_row[deg_offset..deg_offset + n_mid];
        let old_mid = &old_row[deg_offset..deg_offset + n_mid];
        let cc_mid = &cc_row[deg_offset..deg_offset + n_mid];
        let up_p = &row_p[2..ny];
        let up_m = &row_p[0..n_mid];
        let um_p = &row_m[2..ny];
        let um_m = &row_m[0..n_mid];

        for k in 0..n_mid {
            let c_new = cc_mid[k] * (up_p[k] - up_m[k] - um_p[k] + um_m[k]);
            y0_mid[k] += half_dt * (c_new - old_mid[k]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forward_difference_weights_are_exact_for_quadratics() {
        let (h1, h2) = (0.3, 0.5);
        let [w0, w1, w2] = forward_difference_weights(h1, h2);
        let y0 = 0.2;
        for (u, slope) in [
            ((|_| 1.0) as fn(f64) -> f64, 0.0),
            (|y| y, 1.0),
            (|y| y * y, 2.0 * y0),
        ] {
            let approx = w0 * u(y0) + w1 * u(y0 + h1) + w2 * u(y0 + h1 + h2);
            assert!((approx - slope).abs() < 1e-13, "{approx} != {slope}");
        }
    }

    #[test]
    fn cross_derivative_of_product() {
        // u(x, y) = x * y → d²u/(dx dy) = 1 everywhere
        let gx = Grid1D::uniform(0.0, 2.0, 5).expect("valid");
        let gy = Grid1D::uniform(0.0, 3.0, 5).expect("valid");
        let grid = Grid2D::new(gx, gy);

        let nx = grid.nx();
        let ny = grid.ny();
        let mut u_full = vec![0.0; nx * ny];
        for i in 0..nx {
            for j in 0..ny {
                u_full[i * ny + j] = grid.x().points()[i] * grid.y().points()[j];
            }
        }

        // Cross coefficients: a_xy / (4 hx hy) where a_xy = 1
        let nx_int = grid.nx_interior();
        let ny_int = grid.y().n_interior();
        let cross_coeffs: Vec<f64> = (0..nx_int * ny_int)
            .map(|flat| {
                let ii = flat / ny_int;
                let jj = flat % ny_int;
                let i = ii + 1;
                let j = jj + 1;
                let hx = 0.5 * (grid.x().h_left(i) + grid.x().h_right(i));
                let hy = 0.5 * (grid.y().h_left(j) + grid.y().h_right(j));
                1.0 / (4.0 * hx * hy) // a_xy = 1
            })
            .collect();

        let mut result = vec![0.0; nx_int * ny_int];
        apply_cross_derivative(
            &mut result,
            &cross_coeffs,
            &u_full,
            &grid,
            SolvedRows::interior(&grid),
        );

        // d²(x*y)/(dx dy) = 1.0 at all interior points
        for val in &result {
            assert!(
                (val - 1.0).abs() < 1e-10,
                "cross derivative should be 1.0, got {val}"
            );
        }
    }

    /// Cross-derivative weights must use **per-cell** spacing `(h_left, h_right)`
    /// so that non-uniform grids stay consistent. The previous test only
    /// covered uniform grids; with two distinct non-uniform spacings on each
    /// axis, any off-by-one or mis-indexed `h_left/h_right` would be visible.
    #[test]
    fn cross_derivative_of_product_on_non_uniform_grid() {
        // Deliberately uneven grids so `h_left != h_right` at most interior nodes
        let gx = Grid1D::from_points(vec![0.0, 0.7, 1.5, 2.5, 4.0]).expect("valid x grid");
        let gy = Grid1D::from_points(vec![0.0, 0.4, 1.0, 2.0, 3.0]).expect("valid y grid");
        let grid = Grid2D::new(gx, gy);

        let nx = grid.nx();
        let ny = grid.ny();
        let mut u_full = vec![0.0; nx * ny];
        for i in 0..nx {
            for j in 0..ny {
                u_full[i * ny + j] = grid.x().points()[i] * grid.y().points()[j];
            }
        }

        let nx_int = grid.nx_interior();
        let ny_int = grid.y().n_interior();
        let cross_coeffs: Vec<f64> = (0..nx_int * ny_int)
            .map(|flat| {
                let ii = flat / ny_int;
                let jj = flat % ny_int;
                let i = ii + 1;
                let j = jj + 1;
                let hx = 0.5 * (grid.x().h_left(i) + grid.x().h_right(i));
                let hy = 0.5 * (grid.y().h_left(j) + grid.y().h_right(j));
                1.0 / (4.0 * hx * hy)
            })
            .collect();

        let mut result = vec![0.0; nx_int * ny_int];
        apply_cross_derivative(
            &mut result,
            &cross_coeffs,
            &u_full,
            &grid,
            SolvedRows::interior(&grid),
        );

        // d²(xy)/(dx dy) = 1 — must hold to machine epsilon on any grid because
        // the central-difference cross-derivative is exact for bilinear u.
        for (idx, val) in result.iter().enumerate() {
            assert!(
                (val - 1.0).abs() < 1e-10,
                "non-uniform cross-derivative at flat index {idx}: expected 1.0, got {val}"
            );
        }
    }
}
