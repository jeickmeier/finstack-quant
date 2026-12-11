//! Tridiagonal spatial operator and Thomas algorithm.
//!
//! Discretizes a 1D PDE on a [`Grid1D`] into a tridiagonal matrix using
//! central finite differences on (possibly non-uniform) grids, with monotone
//! one-sided convection in drift-dominated cells. The Thomas algorithm solves
//! the resulting system in O(n) time.

use super::boundary::BoundaryCondition;
use super::grid::Grid1D;
use super::problem::PdeProblem1D;
use finstack_quant_core::{Error, Result};

/// Relative threshold below which a Thomas-elimination pivot is treated as
/// degenerate. A pivot whose magnitude has collapsed to less than this
/// fraction of the terms that formed it has lost essentially all numerical
/// significance (catastrophic cancellation, or a genuine zero pivot); the
/// subsequent division would yield a silent `inf` / `NaN`. The threshold is
/// far above f64 machine epsilon (~2.2e-16), so a merely small — but
/// genuinely well-conditioned — pivot is not flagged.
const THOMAS_PIVOT_REL_EPS: f64 = 1e-12;

#[cold]
#[inline(never)]
fn degenerate_pivot_error(d: f64, row_scale: f64, row: usize, n: usize) -> Error {
    Error::Internal(format!(
        "Thomas solver: degenerate pivot at row {row} of {n}: |pivot| = {d:e} \
         is negligible relative to the row scale {row_scale:e} (or non-finite); \
         the implicit operator (I - alpha*A) has lost diagonal dominance — \
         check the boundary conditions or grid"
    ))
}

/// Check that a freshly computed Thomas pivot `d` (formed as the difference of
/// terms whose magnitudes are `term_a` and `term_b`) is non-degenerate.
///
/// Returns [`Error::Internal`] if `d` is non-finite or its
/// magnitude has collapsed below [`THOMAS_PIVOT_REL_EPS`] times the row scale.
#[inline]
pub(super) fn check_pivot(d: f64, term_a: f64, term_b: f64, row: usize, n: usize) -> Result<()> {
    // Row scale: largest constituent magnitude, floored at 1.0 so that a row
    // whose terms are all genuinely tiny still requires a non-zero pivot.
    let row_scale = term_a.abs().max(term_b.abs()).max(1.0);
    if !d.is_finite() || d.abs() <= THOMAS_PIVOT_REL_EPS * row_scale {
        return Err(degenerate_pivot_error(d, row_scale, row, n));
    }
    Ok(())
}

/// Second-difference weights of `a * u''` at a node with spacings `h_m`
/// (below) and `h_p` (above).
#[inline]
fn diffusion_stencil(a: f64, h_m: f64, h_p: f64) -> (f64, f64, f64) {
    let h_sum = h_m + h_p;
    let two_a = 2.0 * a;
    (
        two_a / (h_m * h_sum),
        -two_a / (h_m * h_p),
        two_a / (h_p * h_sum),
    )
}

/// Second-order diffusion/convection stencil with central convection
/// whatever the cell Péclet number.
///
/// Used along a [`BoundaryCondition::Degenerate`] edge, where the diffusion
/// in the direction of the line can vanish. A one-sided convection there adds
/// `|b| * h / 2` of numerical diffusion to a line that has none, smearing a
/// payoff kink at first order in `h`; the implicit ADI sweeps are stable with
/// central convection.
#[inline]
pub(super) fn central_stencil(a: f64, b: f64, h_m: f64, h_p: f64) -> (f64, f64, f64) {
    let h_sum = h_m + h_p;
    let hm_hsum = h_m * h_sum;
    let hm_hp = h_m * h_p;
    let hp_hsum = h_p * h_sum;
    let two_a = 2.0 * a;
    let mut lower = two_a / hm_hsum;
    let mut main = -two_a / hm_hp;
    let mut upper = two_a / hp_hsum;
    if b != 0.0 {
        lower -= b * h_p / hm_hsum;
        main += b * (h_p - h_m) / hm_hp;
        upper += b * h_m / hp_hsum;
    }
    (lower, main, upper)
}

/// Monotone diffusion/convection stencil shared by the 1D and ADI operators.
/// Central differences retain second-order accuracy where both off-diagonals
/// are non-negative; convection-dominated cells use the appropriate one-sided
/// difference so the spatial operator preserves non-negative payoffs.
/// The one-sided branch adds approximately `|b| * h / 2` numerical diffusion;
/// low-volatility prices require spatial refinement to control that bias.
#[inline]
pub(super) fn node_stencil(a: f64, b: f64, h_m: f64, h_p: f64) -> (f64, f64, f64) {
    let central_is_monotone = if b >= 0.0 {
        b * h_p <= 2.0 * a
    } else {
        -b * h_m <= 2.0 * a
    };
    if central_is_monotone {
        return central_stencil(a, b, h_m, h_p);
    }

    let (mut lower, mut main, mut upper) = diffusion_stencil(a, h_m, h_p);
    if b >= 0.0 {
        let conv = b / h_p;
        main -= conv;
        upper += conv;
    } else {
        let conv = b / h_m;
        main += conv;
        lower -= conv;
    }
    (lower, main, upper)
}

/// Pre-factored exact-division LU decomposition of `(I - alpha * A)` for a
/// strictly tridiagonal 1D operator.
///
/// Stores the exact forward multipliers `w`, modified pivots `d`, and
/// super-diagonal `c = -alpha * upper`, and performs back-substitution with
/// exact `/ d[i]` division so solutions are bit-identical to
/// [`TridiagOperator::solve_thomas_into`].
#[derive(Debug, Clone)]
pub(super) struct ThomasFactor {
    /// Bit pattern of `alpha = theta * dt` for exact cache lookup.
    alpha_bits: u64,
    /// Forward-elimination multipliers `w[i] = (-alpha * lower[i]) / d[i - 1]`.
    w: Vec<f64>,
    /// Modified main-diagonal pivots `d[i]`.
    d: Vec<f64>,
    /// Super-diagonal `-alpha * upper[i]`.
    c: Vec<f64>,
}

impl ThomasFactor {
    /// Factor `(I - alpha * op)` into reusable exact-division Thomas factors.
    pub(super) fn factor(op: &TridiagOperator, alpha: f64) -> Result<Self> {
        debug_assert!(
            op.lower_edge_upper2 == 0.0,
            "ThomasFactor requires a strictly tridiagonal operator"
        );
        let n = op.n;
        let mut w = vec![0.0; n];
        let mut d = vec![0.0; n];
        let mut c = vec![0.0; n];
        if n == 0 {
            return Ok(Self {
                alpha_bits: alpha.to_bits(),
                w,
                d,
                c,
            });
        }

        let mut d_prev = 1.0 - alpha * op.main[0];
        check_pivot(d_prev, 1.0, alpha * op.main[0], 0, n)?;
        let mut c_prev = -alpha * op.upper[0];
        d[0] = d_prev;
        c[0] = c_prev;

        for i in 1..n {
            let a_i = -alpha * op.lower[i];
            let wi = a_i / d_prev;
            let diag = 1.0 - alpha * op.main[i];
            let off = wi * c_prev;
            let di = diag - off;
            check_pivot(di, diag, off, i, n)?;
            let ci = -alpha * op.upper[i];
            w[i] = wi;
            d[i] = di;
            c[i] = ci;
            d_prev = di;
            c_prev = ci;
        }

        Ok(Self {
            alpha_bits: alpha.to_bits(),
            w,
            d,
            c,
        })
    }

    /// Bit pattern of the `alpha` this factorization was built for.
    #[inline]
    pub(super) fn alpha_bits(&self) -> u64 {
        self.alpha_bits
    }

    /// Solve `(I - alpha * op) * out = rhs` using the cached exact factors.
    #[inline]
    pub(super) fn solve_into(&self, rhs: &[f64], out: &mut [f64]) {
        let n = self.d.len();
        debug_assert_eq!(rhs.len(), n);
        debug_assert_eq!(out.len(), n);
        if n == 0 {
            return;
        }

        let mut y_prev = rhs[0];
        out[0] = y_prev;
        for i in 1..n {
            y_prev = rhs[i] - self.w[i] * y_prev;
            out[i] = y_prev;
        }

        let mut x_next = out[n - 1] / self.d[n - 1];
        out[n - 1] = x_next;
        for i in (0..n - 1).rev() {
            x_next = (out[i] - self.c[i] * x_next) / self.d[i];
            out[i] = x_next;
        }
    }
}

/// Parameters for a fused penalized Thomas solve `(I - alpha * A + P) u = rhs + P * payoff`.
pub(crate) struct PenalizedSolveParams<'a> {
    /// Implicit weight `theta * dt` (or `dt / c0` in BDF2).
    pub(crate) alpha: f64,
    /// Penalty magnitude applied on active rows.
    pub(crate) penalty: f64,
    /// Active-set indicator per interior row.
    pub(crate) active: &'a [bool],
    /// Intrinsic payoff values per interior row.
    pub(crate) payoff: &'a [f64],
    /// Unconstrained right-hand side per interior row.
    pub(crate) rhs: &'a [f64],
    /// First row whose active-set flag changed since the previous iteration;
    /// rows `0..start_row` reuse `inv_d` and `y_fwd` directly.
    pub(crate) start_row: usize,
}

/// Tridiagonal matrix representing the spatial discretization of a 1D PDE.
///
/// For `n` interior grid points, the matrix is `n × n` with sub-diagonal,
/// main diagonal, and super-diagonal bands. Boundary conditions are incorporated
/// at assembly time by modifying the first/last rows and storing RHS corrections.
///
/// # Layout
///
/// All vectors have length `n` (number of interior points). `lower[0]` and
/// `upper[n-1]` are zero (no coupling beyond the boundary).
#[derive(Debug, Clone)]
pub struct TridiagOperator {
    /// Sub-diagonal: coupling from point `i` to `i-1`. `lower[0] = 0`.
    lower: Vec<f64>,
    /// Main diagonal coefficients.
    main: Vec<f64>,
    /// Super-diagonal: coupling from point `i` to `i+1`. `upper[n-1] = 0`.
    upper: Vec<f64>,
    /// Source term `f(x_i, t)` at each interior point.
    source: Vec<f64>,
    /// Whether any entry of `source` is non-zero.
    has_source: bool,
    /// Stencil multiplier converting lower boundary value/slope `g(t)` into `bc_lower_rhs`.
    bc_lower_scale: f64,
    /// Stencil multiplier converting upper boundary value/slope `g(t)` into `bc_upper_rhs`.
    bc_upper_scale: f64,
    /// RHS correction from lower boundary at the first interior point.
    bc_lower_rhs: f64,
    /// RHS correction from upper boundary at the last interior point.
    bc_upper_rhs: f64,
    /// Coupling from row 0 to `x[2]`: the third weight of a one-sided
    /// difference on a [`BoundaryCondition::Degenerate`] lower edge row. Zero
    /// for every other operator, which is then strictly tridiagonal.
    lower_edge_upper2: f64,
    /// Number of interior points.
    n: usize,
}

impl TridiagOperator {
    /// Construct an empty operator suitable as a reusable target for [`Self::assemble_into`].
    pub(super) fn empty() -> Self {
        Self {
            lower: Vec::new(),
            main: Vec::new(),
            upper: Vec::new(),
            source: Vec::new(),
            has_source: false,
            bc_lower_scale: 0.0,
            bc_upper_scale: 0.0,
            bc_lower_rhs: 0.0,
            bc_upper_rhs: 0.0,
            lower_edge_upper2: 0.0,
            n: 0,
        }
    }

    /// Assemble the tridiagonal operator from PDE coefficients at time `t`.
    ///
    /// Discretizes `a(x,t) u'' + b(x,t) u' + c(x,t) u + f(x,t)` on the
    /// given grid. Central differences are second-order on smoothly varying
    /// grids; drift-dominated cells use first-order monotone convection.
    /// Boundary conditions modify the first and last rows.
    ///
    /// # Arguments
    ///
    /// * `problem` - 1D PDE supplying diffusion, convection, reaction, source,
    ///   and boundary conditions at `t`.
    /// * `grid` - Spatial 1D grid defining interior nodes and cell widths.
    /// * `t` - Time coordinate in years at which coefficients are evaluated.
    pub fn assemble<P: PdeProblem1D + ?Sized>(problem: &P, grid: &Grid1D, t: f64) -> Self {
        let mut op = Self::empty();
        op.assemble_into(problem, grid, t);
        op
    }

    /// Re-assemble the tridiagonal operator in place, reusing existing vector storage.
    pub(super) fn assemble_into<P: PdeProblem1D + ?Sized>(
        &mut self,
        problem: &P,
        grid: &Grid1D,
        t: f64,
    ) {
        let n = grid.n_interior();
        let pts = grid.points();
        self.lower.resize(n, 0.0);
        self.main.resize(n, 0.0);
        self.upper.resize(n, 0.0);
        self.source.resize(n, 0.0);
        self.n = n;
        self.lower_edge_upper2 = 0.0;

        let mut any_source = false;
        for k in 0..n {
            let i = k + 1; // grid index
            let x = pts[i];
            let h_m = pts[i] - pts[i - 1];
            let h_p = pts[i + 1] - pts[i];
            let a = problem.diffusion(x, t);
            let b = problem.convection(x, t);
            let c = problem.reaction(x, t);

            let (lo, mi, up) = node_stencil(a, b, h_m, h_p);
            self.lower[k] = lo;
            self.main[k] = mi + c;
            self.upper[k] = up;
            let src = problem.source(x, t);
            self.source[k] = src;
            any_source |= src != 0.0;
        }
        self.has_source = any_source;

        if n > 0 {
            let (bc_lower_scale, bc_lower_rhs) = apply_lower_boundary(
                problem.lower_boundary(t),
                &mut self.lower,
                &mut self.main,
                &mut self.upper,
                grid,
            );
            let (bc_upper_scale, bc_upper_rhs) = apply_upper_boundary(
                problem.upper_boundary(t),
                &mut self.lower,
                &mut self.main,
                &mut self.upper,
                grid,
                n,
            );
            self.bc_lower_scale = bc_lower_scale;
            self.bc_lower_rhs = bc_lower_rhs;
            self.bc_upper_scale = bc_upper_scale;
            self.bc_upper_rhs = bc_upper_rhs;
        } else {
            self.bc_lower_scale = 0.0;
            self.bc_lower_rhs = 0.0;
            self.bc_upper_scale = 0.0;
            self.bc_upper_rhs = 0.0;
        }
    }

    /// Construct a tridiagonal operator from pre-computed diagonals and boundary conditions.
    ///
    /// Used by tests and custom 1D operator assembly where boundary conditions
    /// are applied to caller-supplied bands.
    ///
    /// # Arguments
    ///
    /// * `lower` - Sub-diagonal coefficients of length `n`.
    /// * `main` - Main-diagonal coefficients of length `n`.
    /// * `upper` - Super-diagonal coefficients of length `n`.
    /// * `source` - Source-term values of length `n`.
    /// * `bc_lower` - Boundary condition applied at the lower edge.
    /// * `bc_upper` - Boundary condition applied at the upper edge.
    /// * `grid` - Spatial 1D grid supplying boundary cell widths.
    #[cfg(test)]
    pub fn from_parts(
        mut lower: Vec<f64>,
        mut main: Vec<f64>,
        mut upper: Vec<f64>,
        source: Vec<f64>,
        bc_lower: BoundaryCondition,
        bc_upper: BoundaryCondition,
        grid: &Grid1D,
    ) -> Self {
        let n = lower.len();
        debug_assert_eq!(main.len(), n);
        debug_assert_eq!(upper.len(), n);
        debug_assert_eq!(source.len(), n);

        let has_source = source.iter().any(|&v| v != 0.0);
        let (bc_lower_scale, bc_lower_rhs) =
            apply_lower_boundary(bc_lower, &mut lower, &mut main, &mut upper, grid);
        let (bc_upper_scale, bc_upper_rhs) =
            apply_upper_boundary(bc_upper, &mut lower, &mut main, &mut upper, grid, n);

        Self {
            lower,
            main,
            upper,
            source,
            has_source,
            bc_lower_scale,
            bc_upper_scale,
            bc_lower_rhs,
            bc_upper_rhs,
            lower_edge_upper2: 0.0,
            n,
        }
    }

    /// Set the coupling from row 0 to `x[2]` of a lower edge row that holds a
    /// one-sided three-point difference.
    ///
    /// The row stays outside the tridiagonal band; [`Self::solve_thomas_into`]
    /// eliminates the entry against row 1 before the forward sweep.
    #[cfg(test)]
    pub(super) fn with_lower_edge_coupling(mut self, upper2: f64) -> Self {
        debug_assert!(self.n >= 3, "a three-point edge row needs three unknowns");
        self.lower_edge_upper2 = upper2;
        self
    }

    /// `lower_edge_upper2 * x[2]`, or zero for a strictly tridiagonal operator.
    #[inline]
    fn lower_edge_term(&self, x: &[f64]) -> f64 {
        if self.lower_edge_upper2 == 0.0 {
            0.0
        } else {
            self.lower_edge_upper2 * x[2]
        }
    }

    /// Refresh the boundary RHS corrections for time-varying boundary values
    /// while reusing the cached interior tridiagonal matrix.
    pub(super) fn set_boundary_rhs(
        &mut self,
        bc_lower: BoundaryCondition,
        bc_upper: BoundaryCondition,
    ) {
        self.bc_lower_rhs = self.bc_lower_scale * boundary_scalar(bc_lower);
        self.bc_upper_rhs = self.bc_upper_scale * boundary_scalar(bc_upper);
    }

    /// Compute `y = A * x + source` for interior points, writing into `out`.
    ///
    /// Boundary contributions are added from the stored corrections.
    ///
    /// # Arguments
    ///
    /// * `x` - Interior solution values, length `n`.
    /// * `out` - Pre-allocated output slice of length `n`, overwritten with
    ///   `A * x + source` plus the boundary corrections.
    #[cfg(test)]
    pub fn apply(&self, x: &[f64], out: &mut [f64]) {
        debug_assert_eq!(x.len(), self.n);
        debug_assert_eq!(out.len(), self.n);

        if self.n == 0 {
            return;
        }

        out[0] = self.main[0] * x[0] + self.source[0] + self.bc_lower_rhs + self.lower_edge_term(x);
        if self.n > 1 {
            out[0] += self.upper[0] * x[1];
        }

        if self.n > 2 {
            let last = self.n - 1;
            let lo = &self.lower[1..last];
            let mi = &self.main[1..last];
            let up = &self.upper[1..last];
            let xm = &x[0..last - 1];
            let xc = &x[1..last];
            let xp = &x[2..self.n];
            let dst = &mut out[1..last];
            if self.has_source {
                let src = &self.source[1..last];
                for i in 0..dst.len() {
                    dst[i] = lo[i] * xm[i] + mi[i] * xc[i] + up[i] * xp[i] + src[i];
                }
            } else {
                for i in 0..dst.len() {
                    dst[i] = lo[i] * xm[i] + mi[i] * xc[i] + up[i] * xp[i];
                }
            }
        }

        if self.n > 1 {
            let last = self.n - 1;
            out[last] = self.lower[last] * x[last - 1]
                + self.main[last] * x[last]
                + self.source[last]
                + self.bc_upper_rhs;
        } else {
            // n == 1: single interior point gets both boundary corrections
            out[0] += self.bc_upper_rhs;
        }
    }

    /// Solve `(I - alpha * A) * x_new = rhs` using the Thomas algorithm.
    ///
    /// This is the implicit step in the theta scheme, where `alpha = theta * dt`.
    /// The system is tridiagonal and solved in O(n) with no heap allocation
    /// beyond the output vector.
    ///
    /// # Arguments
    ///
    /// * `alpha` — scalar multiplier (typically `theta * dt`)
    /// * `rhs` — right-hand side vector (length `n`)
    ///
    /// Returns the solution vector of length `n`, or [`Error::Internal`] if the
    /// forward elimination hits a degenerate pivot (a sign that `(I - alpha*A)`
    /// has lost diagonal dominance, e.g. via a boundary-condition modification).
    /// Without the guard such a pivot would yield a silent `inf` / `NaN` solution.
    #[cfg(test)]
    pub fn solve_thomas(&self, alpha: f64, rhs: &[f64]) -> Result<Vec<f64>> {
        let mut x = vec![0.0; self.n];
        let mut scratch = vec![0.0; self.n];
        self.solve_thomas_into(alpha, rhs, &mut x, &mut scratch)?;
        Ok(x)
    }

    /// Solve `(I - alpha * A) * x_new = rhs` using the Thomas algorithm,
    /// writing the result into `out`.
    ///
    /// Allocation-free Thomas solve: `out` holds the forward-eliminated
    /// right-hand side before back-substitution and `scratch` holds the
    /// modified main diagonal. Returns [`Error::Internal`] on a degenerate pivot.
    ///
    /// # Arguments
    ///
    /// * `alpha` — scalar multiplier (typically `theta * dt`)
    /// * `rhs` — right-hand side vector (length `n`)
    /// * `out` — solution buffer (length `n`), overwritten
    /// * `scratch` — work buffer (length `n`), overwritten
    pub fn solve_thomas_into(
        &self,
        alpha: f64,
        rhs: &[f64],
        out: &mut [f64],
        scratch: &mut [f64],
    ) -> Result<()> {
        self.solve_shifted_into(alpha, None, rhs, out, scratch)
    }

    /// Solve `(I - alpha * A + diag(shift)) * x_new = rhs` with the Thomas
    /// algorithm, writing the result into `out`.
    ///
    /// The non-negative diagonal `shift` carries an early-exercise penalty:
    /// adding it keeps `(I - alpha*A)` diagonally dominant. Returns
    /// [`Error::Internal`] on a degenerate pivot.
    ///
    /// # Arguments
    ///
    /// * `alpha` — scalar multiplier (typically `theta * dt`)
    /// * `shift` — non-negative addition to each main-diagonal entry (length `n`)
    /// * `rhs` — right-hand side vector (length `n`)
    /// * `out` — solution buffer (length `n`), overwritten
    /// * `scratch` — work buffer (length `n`), overwritten
    #[cfg(test)]
    pub(crate) fn solve_thomas_shifted_into(
        &self,
        alpha: f64,
        shift: &[f64],
        rhs: &[f64],
        out: &mut [f64],
        scratch: &mut [f64],
    ) -> Result<()> {
        debug_assert_eq!(shift.len(), self.n);
        self.solve_shifted_into(alpha, Some(shift), rhs, out, scratch)
    }

    /// Solve the penalized American system `(I - alpha * A + P) * out = rhs + P * payoff`
    /// in place, resuming forward elimination from `params.start_row` and storing
    /// reciprocal pivots `inv_d[i] = 1.0 / d[i]` to halve total divisions.
    pub(crate) fn solve_penalized_into(
        &self,
        params: PenalizedSolveParams<'_>,
        out: &mut [f64],
        inv_d: &mut [f64],
        y_fwd: &mut [f64],
    ) -> Result<()> {
        let n = self.n;
        debug_assert!(self.lower_edge_upper2 == 0.0);
        debug_assert_eq!(params.active.len(), n);
        debug_assert_eq!(params.payoff.len(), n);
        debug_assert_eq!(params.rhs.len(), n);
        debug_assert_eq!(out.len(), n);
        debug_assert_eq!(inv_d.len(), n);
        debug_assert_eq!(y_fwd.len(), n);

        if n == 0 {
            return Ok(());
        }

        let alpha = params.alpha;
        let penalty = params.penalty;
        let active = params.active;
        let payoff = params.payoff;
        let rhs = params.rhs;
        let start_row = params.start_row.min(n);

        let lower = &self.lower[..n];
        let main = &self.main[..n];
        let upper = &self.upper[..n];

        if start_row == 0 {
            let (pen, r0) = if active[0] {
                (penalty, rhs[0] + penalty * payoff[0])
            } else {
                (0.0, rhs[0])
            };
            let d0 = 1.0 - alpha * main[0] + pen;
            check_pivot(d0, 1.0, alpha * main[0], 0, n)?;
            let id0 = 1.0 / d0;
            if !id0.is_finite() {
                return Err(degenerate_pivot_error(
                    d0,
                    (alpha * main[0]).abs().max(1.0),
                    0,
                    n,
                ));
            }
            inv_d[0] = id0;
            y_fwd[0] = r0;
        }

        let fwd_start = start_row.max(1);
        if fwd_start < n {
            let mut inv_d_prev = inv_d[fwd_start - 1];
            let mut y_prev = y_fwd[fwd_start - 1];
            for i in fwd_start..n {
                let a_i = -alpha * lower[i];
                let c_prev = -alpha * upper[i - 1];
                let w = a_i * inv_d_prev;
                let (pen, rhs_i) = if active[i] {
                    (penalty, rhs[i] + penalty * payoff[i])
                } else {
                    (0.0, rhs[i])
                };
                let diag = 1.0 - alpha * main[i] + pen;
                let off = w * c_prev;
                let d_i = diag - off;
                check_pivot(d_i, diag, off, i, n)?;
                let id_i = 1.0 / d_i;
                if !id_i.is_finite() {
                    return Err(degenerate_pivot_error(
                        d_i,
                        diag.abs().max(off.abs()).max(1.0),
                        i,
                        n,
                    ));
                }
                inv_d[i] = id_i;
                y_prev = rhs_i - w * y_prev;
                y_fwd[i] = y_prev;
                inv_d_prev = id_i;
            }
        }

        let mut u_next = y_fwd[n - 1] * inv_d[n - 1];
        out[n - 1] = u_next;
        for i in (0..n - 1).rev() {
            let c_i = -alpha * upper[i];
            u_next = (y_fwd[i] - c_i * u_next) * inv_d[i];
            out[i] = u_next;
        }
        Ok(())
    }

    fn solve_shifted_into(
        &self,
        alpha: f64,
        shift: Option<&[f64]>,
        rhs: &[f64],
        out: &mut [f64],
        scratch: &mut [f64],
    ) -> Result<()> {
        debug_assert_eq!(rhs.len(), self.n);
        debug_assert_eq!(out.len(), self.n);
        debug_assert_eq!(scratch.len(), self.n);

        if self.n == 0 {
            return Ok(());
        }

        let n = self.n;
        let d = &mut scratch[..n];
        let lower = &self.lower[..n];
        let main = &self.main[..n];
        let upper = &self.upper[..n];
        let rhs = &rhs[..n];
        let out = &mut out[..n];

        if self.lower_edge_upper2 == 0.0 && shift.is_none() {
            let mut d_prev = 1.0 - alpha * main[0];
            check_pivot(d_prev, 1.0, alpha * main[0], 0, n)?;
            let mut y_prev = rhs[0];
            d[0] = d_prev;
            out[0] = y_prev;

            for i in 1..n {
                let a_i = -alpha * lower[i];
                let c_prev = -alpha * upper[i - 1];
                let w = a_i / d_prev;
                let diag = 1.0 - alpha * main[i];
                let off = w * c_prev;
                let d_i = diag - off;
                check_pivot(d_i, diag, off, i, n)?;
                d_prev = d_i;
                y_prev = rhs[i] - w * y_prev;
                d[i] = d_i;
                out[i] = y_prev;
            }

            let mut x_next = y_prev / d_prev;
            out[n - 1] = x_next;
            for i in (0..n - 1).rev() {
                let c_i = -alpha * upper[i];
                x_next = (out[i] - c_i * x_next) / d[i];
                out[i] = x_next;
            }
            return Ok(());
        }

        let shift_at = |i: usize| shift.map_or(0.0, |values| values[i]);

        // Row 0 of `(I - alpha*A)`: diagonal, super-diagonal and right-hand side.
        let mut upper0 = -alpha * upper.first().copied().unwrap_or(0.0);
        d[0] = 1.0 - alpha * main[0] + shift_at(0);
        out[0] = rhs[0];
        if self.lower_edge_upper2 != 0.0 {
            // A one-sided edge row also couples to x[2]. Subtract the multiple
            // of row 1 that cancels that entry, leaving a tridiagonal system.
            check_pivot(upper[1], self.lower_edge_upper2, 0.0, 1, n)?;
            let factor = self.lower_edge_upper2 / upper[1];
            d[0] += factor * alpha * lower[1];
            upper0 -= factor * (1.0 - alpha * main[1] + shift_at(1));
            out[0] -= factor * rhs[1];
        }
        check_pivot(d[0], 1.0, alpha * main[0], 0, n)?;

        for i in 1..n {
            let a_i = -alpha * lower[i];
            let c_prev = if i == 1 {
                upper0
            } else {
                -alpha * upper[i - 1]
            };
            let w = a_i / d[i - 1];
            let diag = 1.0 - alpha * main[i] + shift_at(i);
            let off = w * c_prev;
            d[i] = diag - off;
            check_pivot(d[i], diag, off, i, n)?;
            out[i] = rhs[i] - w * out[i - 1];
        }

        out[n - 1] /= d[n - 1];
        for i in (0..n - 1).rev() {
            let c_i = if i == 0 { upper0 } else { -alpha * upper[i] };
            out[i] = (out[i] - c_i * out[i + 1]) / d[i];
        }
        Ok(())
    }

    /// Compute the explicit-side RHS for a theta step:
    /// `y = (I + beta * A) * x + beta * (source + bc_corrections)`
    ///
    /// where `beta = (1 - theta) * dt`. This is the explicit contribution
    /// in the Crank-Nicolson or other theta schemes.
    ///
    /// # Arguments
    ///
    /// * `beta` - Explicit step weight `(1 - theta) * dt`.
    /// * `x` - Interior solution slice of length `n`.
    #[cfg(test)]
    pub fn apply_explicit(&self, beta: f64, x: &[f64]) -> Vec<f64> {
        let mut y = vec![0.0; self.n];
        self.apply_explicit_into(beta, x, &mut y);
        y
    }

    /// Apply `(I + beta * A) x + beta * (source + bc)` directly into `y`
    /// without allocating.
    pub(super) fn apply_explicit_into(&self, beta: f64, x: &[f64], y: &mut [f64]) {
        debug_assert_eq!(x.len(), self.n);
        debug_assert_eq!(y.len(), self.n);

        if self.n == 0 {
            return;
        }

        if beta == 0.0 {
            for (dst, &src) in y.iter_mut().zip(x.iter()) {
                *dst = src + 0.0;
            }
            return;
        }

        y[0] = x[0]
            + beta
                * (self.main[0] * x[0]
                    + self.source[0]
                    + self.bc_lower_rhs
                    + self.lower_edge_term(x));
        if self.n > 1 {
            y[0] += beta * self.upper[0] * x[1];
        }

        if self.n > 2 {
            let last = self.n - 1;
            let lo = &self.lower[1..last];
            let mi = &self.main[1..last];
            let up = &self.upper[1..last];
            let xm = &x[0..last - 1];
            let xc = &x[1..last];
            let xp = &x[2..self.n];
            let dst = &mut y[1..last];
            if self.has_source {
                let src = &self.source[1..last];
                for i in 0..dst.len() {
                    dst[i] =
                        xc[i] + beta * (lo[i] * xm[i] + mi[i] * xc[i] + up[i] * xp[i] + src[i]);
                }
            } else {
                for i in 0..dst.len() {
                    dst[i] = xc[i] + beta * (lo[i] * xm[i] + mi[i] * xc[i] + up[i] * xp[i]);
                }
            }
        }

        if self.n > 1 {
            let last = self.n - 1;
            y[last] = x[last]
                + beta
                    * (self.lower[last] * x[last - 1]
                        + self.main[last] * x[last]
                        + self.source[last]
                        + self.bc_upper_rhs);
        } else {
            y[0] += beta * self.bc_upper_rhs;
        }
    }

    /// Add implicit-side boundary and source corrections to a RHS vector.
    ///
    /// Adds `alpha * (source + bc_corrections)` to `rhs`, where
    /// `alpha = theta * dt`. Used by the theta stepper for the implicit
    /// contribution of source/boundary terms.
    ///
    /// # Arguments
    ///
    /// * `alpha` - Implicit step weight `theta * dt`.
    /// * `rhs` - Mutable right-hand side slice of length `n`.
    pub fn add_implicit_corrections(&self, alpha: f64, rhs: &mut [f64]) {
        debug_assert_eq!(rhs.len(), self.n);

        if self.n == 0 {
            return;
        }

        if self.has_source {
            for (source_val, rhs_val) in self.source.iter().zip(rhs.iter_mut()) {
                *rhs_val += alpha * source_val;
            }
        }

        rhs[0] += alpha * self.bc_lower_rhs;
        if self.n > 1 {
            rhs[self.n - 1] += alpha * self.bc_upper_rhs;
        } else {
            rhs[0] += alpha * self.bc_upper_rhs;
        }
    }
}

#[inline]
pub(super) fn boundary_scalar(bc: BoundaryCondition) -> f64 {
    match bc {
        BoundaryCondition::Dirichlet(g) | BoundaryCondition::Neumann(g) => g,
        BoundaryCondition::Linear
        | BoundaryCondition::LinearInExp
        | BoundaryCondition::Degenerate => 0.0,
    }
}

/// Apply Dirichlet/Neumann/Linear boundary condition at row 0 of a line of length `n`.
#[inline]
pub(super) fn apply_lower_boundary_row(
    bc: BoundaryCondition,
    lower0: &mut f64,
    main0: &mut f64,
    upper0: &mut f64,
    n: usize,
    grid: &Grid1D,
) -> (f64, f64) {
    let scale = match bc {
        BoundaryCondition::Dirichlet(_) => {
            let scale = *lower0;
            *lower0 = 0.0;
            scale
        }
        BoundaryCondition::Neumann(_) => {
            let h = grid.h_left(1);
            let scale = -*lower0 * h;
            *main0 += *lower0;
            *lower0 = 0.0;
            scale
        }
        BoundaryCondition::Linear | BoundaryCondition::LinearInExp => {
            if n > 1 {
                let ratio = bc.extrapolation_ratio(grid.h_left(1), grid.h_right(1), true);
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

/// Apply Dirichlet/Neumann/Linear boundary condition at the last row of a line of length `n`.
#[inline]
pub(super) fn apply_upper_boundary_row(
    bc: BoundaryCondition,
    lower_last: &mut f64,
    main_last: &mut f64,
    upper_last: &mut f64,
    n: usize,
    grid: &Grid1D,
) -> (f64, f64) {
    let scale = match bc {
        BoundaryCondition::Dirichlet(_) => {
            let scale = *upper_last;
            *upper_last = 0.0;
            scale
        }
        BoundaryCondition::Neumann(_) => {
            let h = grid.h_right(grid.n() - 2);
            let scale = *upper_last * h;
            *main_last += *upper_last;
            *upper_last = 0.0;
            scale
        }
        BoundaryCondition::Linear | BoundaryCondition::LinearInExp => {
            if n > 1 {
                let interior = grid.n() - 2;
                let ratio =
                    bc.extrapolation_ratio(grid.h_right(interior), grid.h_left(interior), false);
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

/// Apply Dirichlet/Neumann/Linear boundary condition at the lower edge.
///
/// Returns `(scale, rhs)` for the first interior point.
fn apply_lower_boundary(
    bc: BoundaryCondition,
    lower: &mut [f64],
    main: &mut [f64],
    upper: &mut [f64],
    grid: &Grid1D,
) -> (f64, f64) {
    let n = upper.len();
    apply_lower_boundary_row(bc, &mut lower[0], &mut main[0], &mut upper[0], n, grid)
}

/// Apply Dirichlet/Neumann/Linear boundary condition at the upper edge.
///
/// Returns `(scale, rhs)` for the last interior point.
fn apply_upper_boundary(
    bc: BoundaryCondition,
    lower: &mut [f64],
    main: &mut [f64],
    upper: &mut [f64],
    grid: &Grid1D,
    n: usize,
) -> (f64, f64) {
    let last = n - 1;
    apply_upper_boundary_row(
        bc,
        &mut lower[last],
        &mut main[last],
        &mut upper[last],
        n,
        grid,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Simple constant-coefficient PDE: u_t = u_xx (heat equation)
    struct HeatEquation;

    impl PdeProblem1D for HeatEquation {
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
            x * x
        }
        fn lower_boundary(&self, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Dirichlet(0.0)
        }
        fn upper_boundary(&self, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Dirichlet(1.0)
        }
    }

    /// A lower edge row with a third weight is solved by eliminating that
    /// weight against row 1: `solve_thomas` must invert exactly what `apply`
    /// applies.
    #[test]
    fn thomas_inverts_operator_with_lower_edge_coupling() {
        let grid = Grid1D::from_points(vec![0.0, 0.1, 0.25, 0.45, 0.7, 1.0]).expect("grid");
        let n = grid.n() - 1;
        let lower = vec![0.0, 3.0, 2.5, 2.0, 1.5];
        let main = vec![-4.0, -7.0, -6.0, -5.0, -4.0];
        let upper = vec![5.0, 3.5, 3.0, 2.5, 2.0];
        let op = TridiagOperator::from_parts(
            lower,
            main,
            upper,
            vec![0.0; n],
            BoundaryCondition::Degenerate,
            BoundaryCondition::Dirichlet(0.0),
            &grid,
        )
        .with_lower_edge_coupling(-1.25);

        let x = [1.0, -0.5, 2.0, 0.25, -1.5];
        let mut applied = vec![0.0; n];
        op.apply(&x, &mut applied);
        // Row 0 carries the entry outside the band.
        assert!((applied[0] - (-4.0 * 1.0 + 5.0 * -0.5 - 1.25 * 2.0)).abs() < 1e-14);

        let alpha = 0.3;
        let rhs: Vec<f64> = x
            .iter()
            .zip(&applied)
            .map(|(x, ax)| x - alpha * ax)
            .collect();
        let solved = op.solve_thomas(alpha, &rhs).expect("edge-row solve");
        for (solved, expected) in solved.iter().zip(&x) {
            assert!((solved - expected).abs() < 1e-12, "{solved} != {expected}");
        }
    }

    /// The upwind branch must be untouched by the stencil split, and the
    /// central stencil must differentiate a quadratic exactly on a
    /// non-uniform grid even with no diffusion.
    #[test]
    fn central_stencil_is_exact_for_quadratics_without_diffusion() {
        let (h_m, h_p, b) = (0.2, 0.5, 1.7);
        let (lower, main, upper) = central_stencil(0.0, b, h_m, h_p);
        let u = |x: f64| 3.0 - 2.0 * x + 4.0 * x * x;
        let x0 = 0.9;
        let approx = lower * u(x0 - h_m) + main * u(x0) + upper * u(x0 + h_p);
        assert!((approx - b * (-2.0 + 8.0 * x0)).abs() < 1e-12);
        // With no diffusion the monotone stencil is one-sided instead.
        assert_eq!(node_stencil(0.0, b, h_m, h_p), (0.0, -b / h_p, b / h_p));
    }

    #[test]
    fn operator_assembly_size() {
        let grid = Grid1D::uniform(0.0, 1.0, 11).expect("valid grid");
        let op = TridiagOperator::assemble(&HeatEquation, &grid, 0.0);
        assert_eq!(op.n, 9); // 11 points - 2 boundaries
    }

    #[test]
    fn thomas_solve_identity() {
        // With alpha=0, solve (I)*x = rhs → x = rhs
        let grid = Grid1D::uniform(0.0, 1.0, 5).expect("valid grid");
        let op = TridiagOperator::assemble(&HeatEquation, &grid, 0.0);
        let rhs = vec![1.0, 2.0, 3.0];
        let x = op
            .solve_thomas(0.0, &rhs)
            .expect("alpha=0 gives the identity — pivots are all 1");
        for (xi, ri) in x.iter().zip(rhs.iter()) {
            assert!((xi - ri).abs() < 1e-14);
        }
    }

    /// [P6-5] `solve_thomas` must reject a degenerate pivot with
    /// [`Error::Internal`] rather than dividing by it and
    /// returning a silent `inf` / `NaN` solution.
    ///
    /// A `(I - alpha*A)` system whose first pivot `d[0] = 1 - alpha*main[0]`
    /// is engineered to vanish (`alpha * main[0] == 1`) is the simplest
    /// degenerate case. The constructor below builds an operator directly
    /// from diagonals so the pivot can be forced to zero.
    #[test]
    fn thomas_rejects_degenerate_pivot() {
        // 3x3 tridiagonal operator. With alpha = 1 and main[0] = 1, the first
        // pivot d[0] = 1 - 1*1 = 0 — a genuine zero pivot.
        let grid = Grid1D::uniform(0.0, 1.0, 5).expect("valid grid");
        let op = TridiagOperator::from_parts(
            vec![0.0, 0.1, 0.1],
            vec![1.0, 2.0, 2.0],
            vec![0.1, 0.1, 0.0],
            vec![0.0, 0.0, 0.0],
            BoundaryCondition::Dirichlet(0.0),
            BoundaryCondition::Dirichlet(0.0),
            &grid,
        );
        let rhs = vec![1.0, 1.0, 1.0];

        let result = op.solve_thomas(1.0, &rhs);
        match result {
            Err(Error::Internal(msg)) => {
                assert!(
                    msg.contains("degenerate pivot at row 0 of 3"),
                    "unexpected message: {msg}"
                );
            }
            other => panic!("expected degenerate pivot Internal error, got {other:?}"),
        }

        // The buffer variant must reject it identically.
        let mut out = vec![0.0; 3];
        let mut scratch = vec![0.0; 3];
        assert!(
            matches!(
                op.solve_thomas_into(1.0, &rhs, &mut out, &mut scratch),
                Err(Error::Internal(ref msg)) if msg.contains("degenerate pivot")
            ),
            "solve_thomas_into must also reject the degenerate pivot"
        );
    }

    /// A well-conditioned diagonally-dominant system must still solve cleanly
    /// — the pivot guard must not false-positive on a healthy operator.
    #[test]
    fn thomas_accepts_well_conditioned_system() {
        let grid = Grid1D::uniform(0.0, 1.0, 5).expect("valid grid");
        let op = TridiagOperator::assemble(&HeatEquation, &grid, 0.0);
        // alpha small and positive → (I - alpha*A) is strongly diagonally
        // dominant, pivots ≈ 1.
        let rhs = vec![0.3, 0.5, 0.7];
        let x = op
            .solve_thomas(0.01, &rhs)
            .expect("a diagonally-dominant implicit operator must solve cleanly");
        assert_eq!(x.len(), 3);
        for xi in &x {
            assert!(xi.is_finite(), "solution must be finite");
        }
    }

    #[test]
    fn thomas_factor_matches_solve_thomas_into_bit_for_bit_across_bcs() {
        struct BcProblem {
            lower: BoundaryCondition,
            upper: BoundaryCondition,
        }
        impl PdeProblem1D for BcProblem {
            fn diffusion(&self, x: f64, _t: f64) -> f64 {
                0.04 + 0.01 * x.abs()
            }
            fn convection(&self, x: f64, _t: f64) -> f64 {
                0.03 - 0.02 * x
            }
            fn reaction(&self, _x: f64, _t: f64) -> f64 {
                -0.05
            }
            fn source(&self, x: f64, _t: f64) -> f64 {
                0.1 * x
            }
            fn terminal_condition(&self, x: f64) -> f64 {
                x.sin()
            }
            fn lower_boundary(&self, _t: f64) -> BoundaryCondition {
                self.lower
            }
            fn upper_boundary(&self, _t: f64) -> BoundaryCondition {
                self.upper
            }
        }

        let grid = Grid1D::sinh_concentrated(-1.2, 1.5, 29, 0.1, 0.2).expect("nonuniform grid");
        let n = grid.n_interior();
        let rhs: Vec<f64> = (0..n).map(|i| ((i as f64) * 0.37).cos() + 2.0).collect();

        let bcs = [
            BoundaryCondition::Dirichlet(1.25),
            BoundaryCondition::Neumann(-0.4),
            BoundaryCondition::Linear,
            BoundaryCondition::LinearInExp,
        ];
        for lower in bcs {
            for upper in bcs {
                let problem = BcProblem { lower, upper };
                let op = TridiagOperator::assemble(&problem, &grid, 0.25);
                let alpha = 0.0125;
                let factor = ThomasFactor::factor(&op, alpha).expect("well-conditioned factor");
                let mut factored_out = vec![0.0; n];
                factor.solve_into(&rhs, &mut factored_out);

                let mut direct_out = vec![0.0; n];
                let mut scratch = vec![0.0; n];
                op.solve_thomas_into(alpha, &rhs, &mut direct_out, &mut scratch)
                    .expect("direct solve");

                assert!(
                    factored_out
                        .iter()
                        .map(|v| v.to_bits())
                        .eq(direct_out.iter().map(|v| v.to_bits())),
                    "ThomasFactor drifted from solve_thomas_into for ({lower:?}, {upper:?})"
                );
            }
        }
    }

    #[test]
    fn thomas_factor_rejects_degenerate_pivot() {
        let grid = Grid1D::uniform(0.0, 1.0, 5).expect("valid grid");
        let op = TridiagOperator::from_parts(
            vec![0.0, 0.1, 0.1],
            vec![1.0, 2.0, 2.0],
            vec![0.1, 0.1, 0.0],
            vec![0.0, 0.0, 0.0],
            BoundaryCondition::Dirichlet(0.0),
            BoundaryCondition::Dirichlet(0.0),
            &grid,
        );
        assert!(matches!(
            ThomasFactor::factor(&op, 1.0),
            Err(Error::Internal(ref msg)) if msg.contains("degenerate pivot")
        ));
    }
}
