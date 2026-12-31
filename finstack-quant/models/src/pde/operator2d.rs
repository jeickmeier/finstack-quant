//! Two-dimensional ADI operator infrastructure.
//!
//! Provides directional tridiagonal operators for ADI splitting and an
//! explicit cross-derivative operator using the tensor product of centered first differences
//! on the tensor-product grid.
//!
//! Each ADI sweep applies a 1D tridiagonal solve along one dimension while
//! holding the other dimension fixed. The cross-derivative term is always
//! treated explicitly.

use super::boundary::BoundaryCondition;
use super::grid2d::Grid2D;
use super::operator::{
    ThomasFactor, admissible_diffusion, central_stencil, check_pivot, node_stencil,
};
use super::problem2d::PdeProblem2D;
use finstack_quant_core::{Error, Result};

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
    /// Mixed coefficients `a_xy` before applying the two first derivatives.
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
    /// True when every x-line shares bit-identical y-operator bands and boundary scales,
    /// allowing `y_lower`, `y_main`, and `y_upper` to be stored once at length `ny_int`.
    y_uniform_x: bool,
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
        t: f64,
    ) -> Result<Self> {
        let mut ops = Self::default();
        ops.assemble_into(problem, grid, t)?;
        Ok(ops)
    }

    /// Change time units on a freshly assembled interval, including all
    /// affine terms. Never cache this copy across time levels.
    pub(super) fn rescale_time(&mut self, scale: f64) {
        for band in [
            &mut self.x_lower,
            &mut self.x_main,
            &mut self.x_upper,
            &mut self.y_lower,
            &mut self.y_main,
            &mut self.y_upper,
            &mut self.y_lower_edge_upper2,
            &mut self.cross_deriv,
            &mut self.half_source,
            &mut self.x_bc_lower_rhs,
            &mut self.x_bc_upper_rhs,
            &mut self.y_bc_lower_rhs,
            &mut self.y_bc_upper_rhs,
        ] {
            for value in band {
                *value *= scale;
            }
        }
    }

    /// Single-pass in-place assembly reusing existing flat allocations.
    pub(super) fn assemble_into<P: PdeProblem2D + ?Sized>(
        &mut self,
        problem: &P,
        grid: &Grid2D,
        t: f64,
    ) -> Result<()> {
        let nx_int = grid.nx_interior();
        let rows = SolvedRows::of(problem, grid);
        let ny_int = rows.count;
        let interior = nx_int * ny_int;

        self.nx_int = nx_int;
        self.ny_int = ny_int;
        self.rows = rows;
        self.y_uniform_x = false;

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
                let ay = problem.diffusion_yy(x, y, t);
                let a_xy = problem.mixed_diffusion(x, y, t);
                let by = problem.convection_y(x, y, t);
                if !admissible_diffusion(ax, ay, a_xy)
                    || ![bx, by, src, reaction].iter().all(|v| v.is_finite())
                    || (j == 0 && (ay != 0. || a_xy != 0. || by < 0.))
                {
                    return Err(Error::Validation(format!(
                        "inadmissible PDE sample at ({i},{j}) time {t}"
                    )));
                }
                let (xlo, xmi, xup) = if j == 0 {
                    central_stencil(ax, bx, hx_m, hx_p)
                } else {
                    node_stencil(ax, bx, hx_m, hx_p)
                };
                self.x_lower[idx] = xlo;
                self.x_main[idx] = xmi + c_half;
                self.x_upper[idx] = xup;

                if j == 0 {
                    self.y_lower[idx] = 0.0;
                    self.y_main[idx] = by * deg_weights[0] + c_half;
                    self.y_upper[idx] = by * deg_weights[1];
                    self.y_lower_edge_upper2[ii] = by * deg_weights[2];
                    self.cross_deriv[idx] = 0.0;
                } else {
                    let hy_m = y_pts[j] - y_pts[j - 1];
                    let hy_p = y_pts[j + 1] - y_pts[j];

                    let (ylo, ymi, yup) = node_stencil(ay, by, hy_m, hy_p);
                    self.y_lower[idx] = ylo;
                    self.y_main[idx] = ymi + c_half;
                    self.y_upper[idx] = yup;

                    self.cross_deriv[idx] = a_xy;
                }
            }

            // Apply lower and upper y-boundaries for x-line `ii`.
            self.y_bc_lower_scale[ii] = grid.y().lower_edge().eliminate(
                problem.boundary_y_lower(x, t),
                &mut self.y_lower[row_base],
                &mut self.y_main[row_base],
                &mut self.y_upper[row_base],
            );
            let last_y = row_base + ny_int - 1;
            self.y_bc_upper_scale[ii] = grid.y().upper_edge().eliminate(
                problem.boundary_y_upper(x, t),
                &mut self.y_upper[last_y],
                &mut self.y_main[last_y],
                &mut self.y_lower[last_y],
            );
        }

        // Apply lower and upper x-boundaries for each y-level `jj`.
        let last_x_base = (nx_int - 1) * ny_int;
        for jj in 0..ny_int {
            let y = y_pts[jj + rows.first];
            self.x_bc_lower_scale[jj] = grid.x().lower_edge().eliminate(
                problem.boundary_x_lower(y, t),
                &mut self.x_lower[jj],
                &mut self.x_main[jj],
                &mut self.x_upper[jj],
            );
            let last_x = last_x_base + jj;
            self.x_bc_upper_scale[jj] = grid.x().upper_edge().eliminate(
                problem.boundary_x_upper(y, t),
                &mut self.x_upper[last_x],
                &mut self.x_main[last_x],
                &mut self.x_lower[last_x],
            );
        }
        self.set_boundary_rhs(problem, grid, t);

        // Collapse identical y-lines to one L1-resident band when y-operators do not vary with x.
        if nx_int > 1 && ny_int > 0 {
            let ylo0 = &self.y_lower[..ny_int];
            let ymi0 = &self.y_main[..ny_int];
            let yup0 = &self.y_upper[..ny_int];
            let bc_lo0 = self.y_bc_lower_scale[0].to_bits();
            let bc_hi0 = self.y_bc_upper_scale[0].to_bits();
            let has_deg = rows.first == 0;
            let deg0 = if has_deg {
                self.y_lower_edge_upper2[0].to_bits()
            } else {
                0
            };
            let same = |a: &[f64], b: &[f64]| {
                a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
            };
            let uniform = (1..nx_int).all(|ii| {
                let base = ii * ny_int;
                self.y_bc_lower_scale[ii].to_bits() == bc_lo0
                    && self.y_bc_upper_scale[ii].to_bits() == bc_hi0
                    && (!has_deg || self.y_lower_edge_upper2[ii].to_bits() == deg0)
                    && same(&self.y_lower[base..base + ny_int], ylo0)
                    && same(&self.y_main[base..base + ny_int], ymi0)
                    && same(&self.y_upper[base..base + ny_int], yup0)
            });
            if uniform {
                self.y_lower.truncate(ny_int);
                self.y_main.truncate(ny_int);
                self.y_upper.truncate(ny_int);
                self.y_uniform_x = true;
            }
        }
        Ok(())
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
                self.x_bc_lower_scale[jj] * problem.boundary_x_lower(y, t).scalar();
            self.x_bc_upper_rhs[jj] =
                self.x_bc_upper_scale[jj] * problem.boundary_x_upper(y, t).scalar();
        }
        for ii in 0..self.nx_int {
            let x = x_pts[ii + 1];
            self.y_bc_lower_rhs[ii] =
                self.y_bc_lower_scale[ii] * problem.boundary_y_lower(x, t).scalar();
            self.y_bc_upper_rhs[ii] =
                self.y_bc_upper_scale[ii] * problem.boundary_y_upper(x, t).scalar();
        }
    }

    /// Half of the source term at every solved point, unless it is zero everywhere.
    fn source(&self) -> Option<&[f64]> {
        (!self.half_source.is_empty()).then_some(self.half_source.as_slice())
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
        if nx > 2 {
            let lo_all = &self.x_lower[ny..(nx - 1) * ny];
            let mi_all = &self.x_main[ny..(nx - 1) * ny];
            let up_all = &self.x_upper[ny..(nx - 1) * ny];
            let dst_all = &mut out[ny..(nx - 1) * ny];
            let src_all = has_src.then(|| &self.half_source[ny..(nx - 1) * ny]);
            let row_fn = |k: usize, dst: &mut [f64]| {
                let ii = k + 1;
                let base = ii * ny;
                let off = k * ny;
                let lo = &lo_all[off..off + ny];
                let mi = &mi_all[off..off + ny];
                let up = &up_all[off..off + ny];
                let um = &u_int[base - ny..base];
                let uc = &u_int[base..base + ny];
                let up_u = &u_int[base + ny..base + 2 * ny];
                if let Some(src_slice) = src_all {
                    let src = &src_slice[off..off + ny];
                    for jj in 0..ny {
                        dst[jj] = lo[jj] * um[jj] + mi[jj] * uc[jj] + up[jj] * up_u[jj] + src[jj];
                    }
                } else {
                    for jj in 0..ny {
                        dst[jj] = lo[jj] * um[jj] + mi[jj] * uc[jj] + up[jj] * up_u[jj];
                    }
                }
            };
            for (k, dst) in dst_all.chunks_mut(ny).enumerate() {
                row_fn(k, dst);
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
                let m_idx = if self.y_uniform_x { 0 } else { ii };
                let mut v = self.y_main[m_idx] * u_int[ii]
                    + self.y_bc_lower_rhs[ii]
                    + self.y_bc_upper_rhs[ii];
                if has_src {
                    v += self.half_source[ii];
                }
                out[ii] = v;
            }
            return;
        }

        let last = ny - 1;
        let apply_row = |ii: usize, dst: &mut [f64]| {
            let base = ii * ny;
            let band_base = if self.y_uniform_x { 0 } else { base };
            let lo = &self.y_lower[band_base..band_base + ny];
            let mi = &self.y_main[band_base..band_base + ny];
            let up = &self.y_upper[band_base..band_base + ny];
            let u = &u_int[base..base + ny];

            let mut v0 = mi[0] * u[0] + up[0] * u[1] + self.y_bc_lower_rhs[ii];
            if has_deg {
                let deg_idx = if self.y_uniform_x { 0 } else { ii };
                v0 += self.y_lower_edge_upper2[deg_idx] * u[2];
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
        };
        for (ii, dst) in out.chunks_mut(ny).enumerate() {
            apply_row(ii, dst);
        }
    }
}

/// `out[k] += weight * values[k]`.
#[inline]
fn add_scaled(out: &mut [f64], weight: f64, values: &[f64]) {
    for (out, &value) in out.iter_mut().zip(values) {
        *out += weight * value;
    }
}

/// `out[k] += weight * (new[k] - old[k])`.
#[inline]
pub(super) fn add_change(out: &mut [f64], weight: f64, new: &[f64], old: &[f64]) {
    for ((out, &new), &old) in out.iter_mut().zip(new).zip(old) {
        *out += weight * (new - old);
    }
}

/// `out = rhs - alpha * explicit + alpha * source`, skipping absent terms.
#[inline]
fn load_rhs(
    out: &mut [f64],
    alpha: f64,
    rhs: &[f64],
    explicit: Option<&[f64]>,
    source: Option<&[f64]>,
) {
    out.copy_from_slice(rhs);
    if let Some(explicit) = explicit {
        add_scaled(out, -alpha, explicit);
    }
    if let Some(source) = source {
        add_scaled(out, alpha, source);
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct Factor2D {
    alpha_bits: u64,
    x: Vec<ThomasFactor>,
    y: Vec<ThomasFactor>,
    edge: Vec<f64>,
}

impl Factor2D {
    pub(super) fn alpha_bits(&self) -> u64 {
        self.alpha_bits
    }
    pub(super) fn factor(ops: &Operators2D, alpha: f64) -> Result<Self> {
        let mut result = Self::default();
        result.factor_into(ops, alpha)?;
        Ok(result)
    }

    pub(super) fn factor_into(&mut self, ops: &Operators2D, alpha: f64) -> Result<()> {
        let (nx, ny) = (ops.nx_int, ops.ny_int);
        self.alpha_bits = alpha.to_bits();
        self.x.clear();
        self.y.clear();
        self.edge.clear();
        for j in 0..ny {
            self.x.push(ThomasFactor::line(alpha, nx, |i| {
                let k = i * ny + j;
                [
                    -alpha * ops.x_lower[k],
                    (-alpha).mul_add(ops.x_main[k], 1.),
                    -alpha * ops.x_upper[k],
                ]
            })?);
        }
        for i in 0..if ops.y_uniform_x { 1 } else { nx } {
            let base = i * ny;
            // Eliminate the third point of the solved v=0 equation by
            // subtracting a multiple of the adjacent variance row.
            let mut edge = 0.;
            if let Some(&v) = ops.y_lower_edge_upper2.get(i)
                && v != 0.
            {
                let upper = ops.y_upper[base + 1];
                check_pivot(upper, 1, ny)?;
                edge = v / upper;
            }
            self.edge.push(edge);
            self.y.push(ThomasFactor::line(alpha, ny, |j| {
                let k = base + j;
                let mut d = (-alpha).mul_add(ops.y_main[k], 1.);
                let mut upper = -alpha * ops.y_upper[k];
                if j == 0 && edge != 0. {
                    d = edge.mul_add(alpha * ops.y_lower[k + 1], d);
                    upper = (-edge).mul_add((-alpha).mul_add(ops.y_main[k + 1], 1.), upper);
                }
                [-alpha * ops.y_lower[k], d, upper]
            })?);
        }
        Ok(())
    }

    pub(super) fn solve_x(
        &self,
        ops: &Operators2D,
        alpha: f64,
        rhs: &[f64],
        explicit: Option<&[f64]>,
        out: &mut [f64],
    ) -> Result<()> {
        let (nx, ny) = (ops.nx_int, ops.ny_int);
        let mut line = vec![0.; nx];
        let mut solved = vec![0.; nx];
        let source = ops.source();
        for (j, factor) in self.x.iter().enumerate() {
            for (i, v) in line.iter_mut().enumerate() {
                let k = i * ny + j;
                *v = rhs[k] + alpha * (source.map_or(0., |s| s[k]) - explicit.map_or(0., |s| s[k]));
            }
            line[0] += alpha * ops.x_bc_lower_rhs[j];
            line[nx - 1] += alpha * ops.x_bc_upper_rhs[j];
            factor
                .solve_into(&line, &mut solved)
                .map_err(|e| Error::Internal(format!("ADI x line {j}: {e}")))?;
            for (i, &v) in solved.iter().enumerate() {
                out[i * ny + j] = v;
            }
        }
        Ok(())
    }

    pub(super) fn solve_y(
        &self,
        ops: &Operators2D,
        alpha: f64,
        rhs: &[f64],
        explicit: Option<&[f64]>,
        out: &mut [f64],
    ) -> Result<()> {
        let ny = ops.ny_int;
        let mut line = vec![0.; ny];
        for (i, solved) in out.chunks_exact_mut(ny).enumerate() {
            let k = i * ny..(i + 1) * ny;
            load_rhs(
                &mut line,
                alpha,
                &rhs[k.clone()],
                explicit.map(|s| &s[k.clone()]),
                ops.source().map(|s| &s[k.clone()]),
            );
            line[0] += alpha * ops.y_bc_lower_rhs[i];
            line[ny - 1] += alpha * ops.y_bc_upper_rhs[i];
            let index = if ops.y_uniform_x { 0 } else { i };
            if self.edge[index] != 0. {
                line[0] = (-self.edge[index]).mul_add(line[1], line[0]);
            }
            self.y[index]
                .solve_into(&line, solved)
                .map_err(|e| Error::Internal(format!("ADI y line {i}: {e}")))?;
        }
        Ok(())
    }
}

/// Four 1D boundary edges avoiding full-grid copies during cross-derivative evaluation.
#[derive(Clone, Default)]
pub(super) struct EdgeHalo2D {
    /// Lower x-edge (`i = 0`, length `ny`).
    pub(super) x_lo: Vec<f64>,
    /// Upper x-edge (`i = nx - 1`, length `ny`).
    pub(super) x_hi: Vec<f64>,
    /// Lower y-edge (`j = 0`, length `nx`, interior populated).
    pub(super) y_lo: Vec<f64>,
    /// Upper y-edge (`j = ny - 1`, length `nx`, interior populated).
    pub(super) y_hi: Vec<f64>,
}

impl EdgeHalo2D {
    pub(super) fn resize(&mut self, nx: usize, ny: usize) {
        self.x_lo.resize(ny, 0.0);
        self.x_hi.resize(ny, 0.0);
        self.y_lo.resize(nx, 0.0);
        self.y_hi.resize(nx, 0.0);
    }
}

/// Read-only view of the solved interior values and surrounding 1D boundary halo.
pub(super) struct HaloView<'a> {
    pub(super) u_int: &'a [f64],
    pub(super) halo: &'a EdgeHalo2D,
    pub(super) grid: &'a Grid2D,
    pub(super) rows: SolvedRows,
}

impl HaloView<'_> {
    #[inline]
    fn row_at(&self, ii_neighbor: isize, j: usize) -> f64 {
        let nx_int = self.grid.nx_interior();
        let ny = self.grid.ny();
        if ii_neighbor < 0 {
            self.halo.x_lo[j]
        } else if ii_neighbor as usize >= nx_int {
            self.halo.x_hi[j]
        } else {
            let idx = ii_neighbor as usize;
            if j == 0 && self.rows.first == 1 {
                self.halo.y_lo[idx + 1]
            } else if j == ny - 1 {
                self.halo.y_hi[idx + 1]
            } else {
                self.u_int[idx * self.rows.count + (j - self.rows.first)]
            }
        }
    }
}

/// Evaluate `A_xy * u` directly from `view` (interior values + 1D boundary halo).
pub(super) fn apply_cross_derivative_halo(
    out: &mut [f64],
    cross_coeffs: &[f64],
    view: &HaloView<'_>,
) {
    // The axis derivative is the spacing-weighted mean of the two
    // secants. Apply it first in y on three rows, then in x. Four corners
    // alone are sufficient only when both local meshes are symmetric.
    let derivative = |nodes: &[f64], k: usize, a: f64, b: f64, c: f64| {
        let l = nodes[k] - nodes[k - 1];
        let r = nodes[k + 1] - nodes[k];
        let weight = if l > r {
            1. / (1. + r / l)
        } else {
            (l / r) / (1. + l / r)
        };
        super::grid::blend((b - a) / l, (c - b) / r, weight)
    };
    let (x, y) = (view.grid.x().points(), view.grid.y().points());
    for (ii, row) in out.chunks_exact_mut(view.rows.count).enumerate() {
        for (jj, v) in row.iter_mut().enumerate() {
            let m = cross_coeffs[ii * view.rows.count + jj];
            if m == 0. {
                *v = 0.;
                continue;
            }
            let j = jj + view.rows.first;
            let dy = |i| {
                derivative(
                    y,
                    j,
                    view.row_at(i, j - 1),
                    view.row_at(i, j),
                    view.row_at(i, j + 1),
                )
            };
            let i = ii as isize;
            *v = m * derivative(x, ii + 1, dy(i - 1), dy(i), dy(i + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::grid::Grid1D;
    use super::*;

    fn bilinear_halo_inputs(grid: &Grid2D) -> (Vec<f64>, EdgeHalo2D) {
        let nx = grid.nx();
        let ny = grid.ny();
        let nx_int = grid.nx_interior();
        let ny_int = grid.y().n_interior();
        let x_pts = grid.x().points();
        let y_pts = grid.y().points();
        let mut u_int = vec![0.0; nx_int * ny_int];
        for ii in 0..nx_int {
            for jj in 0..ny_int {
                u_int[ii * ny_int + jj] = x_pts[ii + 1] * y_pts[jj + 1];
            }
        }
        let mut halo = EdgeHalo2D::default();
        halo.resize(nx, ny);
        for j in 0..ny {
            halo.x_lo[j] = x_pts[0] * y_pts[j];
            halo.x_hi[j] = x_pts[nx - 1] * y_pts[j];
        }
        for i in 0..nx {
            halo.y_lo[i] = x_pts[i] * y_pts[0];
            halo.y_hi[i] = x_pts[i] * y_pts[ny - 1];
        }
        (u_int, halo)
    }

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
        let grid = Grid2D::new(gx, gy).expect("valid tensor");
        let (u_int, halo) = bilinear_halo_inputs(&grid);

        // Full mixed coefficient a_xy = 1.
        let nx_int = grid.nx_interior();
        let ny_int = grid.y().n_interior();
        let cross_coeffs = vec![1.; nx_int * ny_int];

        let mut result = vec![0.0; nx_int * ny_int];
        let view = HaloView {
            u_int: &u_int,
            halo: &halo,
            grid: &grid,
            rows: SolvedRows::interior(&grid),
        };
        apply_cross_derivative_halo(&mut result, &cross_coeffs, &view);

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
        let grid = Grid2D::new(gx, gy).expect("valid tensor");
        let (u_int, halo) = bilinear_halo_inputs(&grid);

        let nx_int = grid.nx_interior();
        let ny_int = grid.y().n_interior();
        let cross_coeffs = vec![1.; nx_int * ny_int];

        let mut result = vec![0.0; nx_int * ny_int];
        let view = HaloView {
            u_int: &u_int,
            halo: &halo,
            grid: &grid,
            rows: SolvedRows::interior(&grid),
        };
        apply_cross_derivative_halo(&mut result, &cross_coeffs, &view);

        // d²(xy)/(dx dy) = 1 — must hold to machine epsilon on any grid because
        // the central-difference cross-derivative is exact for bilinear u.
        for (idx, val) in result.iter().enumerate() {
            assert!(
                (val - 1.0).abs() < 1e-10,
                "non-uniform cross-derivative at flat index {idx}: expected 1.0, got {val}"
            );
        }
    }

    #[test]
    fn nonlinear_mixed_action_on_asymmetric_cells_uses_all_nine_nodes() {
        // f(x,y)=x²y² on x=(0,1,3), y=(0,2,5). The exact derivative at
        // (1,2) is eight. A four-corner secant gives fifteen.
        let grid = Grid2D::new(
            Grid1D::from_points(vec![0., 1., 3.]).unwrap(),
            Grid1D::from_points(vec![0., 2., 5.]).unwrap(),
        )
        .unwrap();
        let halo = EdgeHalo2D {
            x_lo: vec![0., 0., 0.],
            x_hi: vec![0., 36., 225.],
            y_lo: vec![0., 0., 0.],
            y_hi: vec![0., 25., 225.],
        };
        let view = HaloView {
            u_int: &[4.],
            halo: &halo,
            grid: &grid,
            rows: SolvedRows::interior(&grid),
        };
        let mut result = [0.];
        apply_cross_derivative_halo(&mut result, &[1.], &view);
        assert!((result[0] - 8.).abs() < 1e-13);
    }
}
