//! Tridiagonal spatial operator and Thomas algorithm.
//!
//! Discretizes a 1D PDE on a [`Grid1D`] into a tridiagonal matrix using
//! central finite differences on (possibly non-uniform) grids, with monotone
//! one-sided convection in drift-dominated cells. The Thomas algorithm solves
//! the resulting system in O(n) time.

use super::boundary::BoundaryCondition;
use super::grid::Grid1D;
use super::problem::PdeProblem1D;
use finstack_quant_core::math::scaled::ScaledFloat;
use finstack_quant_core::{Error, Result};

#[inline]
pub(super) fn check_pivot(d: f64, row: usize, n: usize) -> Result<()> {
    if !d.is_finite() {
        return Err(Error::Internal(format!(
            "Thomas pivot range error at row {row} of {n}"
        )));
    }
    if d == 0.0 {
        return Err(Error::Internal(format!(
            "Thomas solver: degenerate pivot at row {row} of {n}"
        )));
    }
    Ok(())
}

/// Compare nonnegative products exactly, including overflows and subnormals.
/// The two 53-bit significands fit in u128.
fn product(x: f64, y: f64, power: i32) -> (i32, u128) {
    if x == 0. || y == 0. {
        return (i32::MIN, 0);
    }
    let (a, i) = libm::frexp(x);
    let (b, j) = libm::frexp(y);
    let unit = 9_007_199_254_740_992.;
    let n = ((a * unit) as u128) * ((b * unit) as u128);
    let shift = n.leading_zeros();
    (i + j + power - shift as i32, n << shift)
}

pub(super) fn admissible_diffusion(ax: f64, ay: f64, m: f64) -> bool {
    ax.is_finite()
        && ax >= 0.
        && ay.is_finite()
        && ay >= 0.
        && m.is_finite()
        && product(m.abs(), m.abs(), 0) <= product(ax, ay, 2)
}

/// Three-point directional row before boundary elimination. Form both
/// numerators with a fused subtraction, including the exact switch tie.
/// Keep products in scale if a detached width product or 2a cannot fit.
#[inline]
pub(super) fn central_stencil(a: f64, b: f64, h_m: f64, h_p: f64) -> (f64, f64, f64) {
    let sum = h_m + h_p;
    let two_a = 2. * a;
    let weight = |drift: f64, opposite: f64, width: f64| {
        let numerator = drift.mul_add(opposite, two_a);
        let denominator = width * sum;
        if numerator.is_finite()
            && denominator.is_normal()
            && !numerator.is_subnormal()
            && (numerator != 0. || product(drift.abs(), opposite, 0) == product(a, 1., 1))
        {
            return numerator / denominator;
        }
        let span = ScaledFloat::new(h_m).add_scaled(ScaledFloat::new(h_p));
        let [term, error] = ScaledFloat::new(drift).mul_exact(ScaledFloat::new(opposite));
        ScaledFloat::normalize(a, 1)
            .add_scaled(term)
            .add_scaled(error)
            .div_scaled(ScaledFloat::new(width))
            .div_scaled(span)
            .checked_value()
            .unwrap_or(f64::NAN)
    };
    let lower = weight(-b, h_p, h_m);
    let upper = weight(b, h_m, h_p);
    (lower, -(lower + upper), upper)
}

/// Monotone diffusion/convection stencil shared by the 1D and ADI operators.
/// Central differences retain second-order accuracy where both off-diagonals
/// are non-negative; convection-dominated cells use the appropriate one-sided
/// difference so the spatial operator preserves non-negative payoffs.
/// The one-sided branch adds approximately `|b| * h / 2` numerical diffusion;
/// low-volatility prices require spatial refinement to control that bias.
#[inline]
pub(super) fn node_stencil(a: f64, b: f64, h_m: f64, h_p: f64) -> (f64, f64, f64) {
    let spacing = if b >= 0. { h_p } else { h_m };
    let central_is_monotone = product(b.abs(), spacing, 0) <= product(a, 1., 1);
    if central_is_monotone {
        return central_stencil(a, b, h_m, h_p);
    }

    let (mut lower, mut main, mut upper) = central_stencil(a, 0., h_m, h_p);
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

/// A checked line factorization. Preserve the original bands for the
/// componentwise residual against the unmodified stage RHS.
#[derive(Debug, Clone)]
pub(super) struct ThomasFactor {
    alpha_bits: u64,
    bands: Vec<[f64; 3]>,
    pivots: Vec<(f64, f64)>,
}

impl ThomasFactor {
    pub(super) fn factor(op: &TridiagOperator, alpha: f64) -> Result<Self> {
        Self::line(alpha, op.n, |i| {
            [
                -alpha * op.lower[i],
                (-alpha).mul_add(op.main[i], 1.),
                -alpha * op.upper[i],
            ]
        })
    }

    pub(super) fn line(alpha: f64, n: usize, row: impl Fn(usize) -> [f64; 3]) -> Result<Self> {
        if n == 0 || !alpha.is_finite() {
            return Err(Error::Validation("invalid Thomas line".into()));
        }
        let mut bands = Vec::with_capacity(n);
        let mut pivots = Vec::with_capacity(n);
        let (mut previous, mut upper) = (1., 0.);
        for i in 0..n {
            let [lo, diag, hi] = row(i);
            if !lo.is_finite() || !diag.is_finite() || !hi.is_finite() {
                return Err(Error::Validation(format!(
                    "non-finite Thomas bands at row {i}"
                )));
            }
            let w = lo / previous;
            let d = (-w).mul_add(upper, diag);
            check_pivot(d, i, n)?;
            pivots.push((w, d));
            bands.push([lo, diag, hi]);
            previous = d;
            upper = hi;
        }
        Ok(Self {
            alpha_bits: alpha.to_bits(),
            bands,
            pivots,
        })
    }

    pub(super) fn alpha_bits(&self) -> u64 {
        self.alpha_bits
    }

    pub(super) fn solve_into(&self, rhs: &[f64], out: &mut [f64]) -> Result<()> {
        let n = self.bands.len();
        if rhs.len() != n || out.len() != n || rhs.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation("invalid Thomas state or RHS".into()));
        }
        let mut y: f64 = 0.;
        for ((&(w, _), &b), v) in self.pivots.iter().zip(rhs).zip(out.iter_mut()) {
            if y != 0. && w != 0. && y.abs() < f64::MIN_POSITIVE {
                return self.solve_scaled(rhs, out);
            }
            y = (-w).mul_add(y, b);
            *v = y;
        }
        let mut next: f64 = 0.;
        for ((&(_, d), band), v) in self
            .pivots
            .iter()
            .zip(&self.bands)
            .zip(out.iter_mut())
            .rev()
        {
            next = (-band[2]).mul_add(next, *v) / d;
            if next.is_subnormal() {
                return self.solve_scaled(rhs, out);
            }
            *v = next;
        }
        for (i, (&[l, d, r], &b)) in self.bands.iter().zip(rhs).enumerate() {
            let before = if i > 0 { out[i - 1] } else { 0. };
            let after = if i + 1 < n { out[i + 1] } else { 0. };
            if !row_accepted([b, -l, -d, -r], [1., before, out[i], after]) {
                return Err(Error::Internal(format!(
                    "Thomas componentwise residual exceeds 64 epsilon at row {i} of {n}"
                )));
            }
        }
        Ok(())
    }

    // A very long diffusion tail can span more than 1074 powers of two.
    // Use the same pivots and multipliers in exponent-separated form and
    // verify the complete line before converting it to grid storage.
    #[cold]
    fn solve_scaled(&self, rhs: &[f64], out: &mut [f64]) -> Result<()> {
        let n = rhs.len();
        let zero = ScaledFloat::new(0.);
        let mut solution = Vec::with_capacity(n);
        let mut y = zero;
        for (&(w, _), &b) in self.pivots.iter().zip(rhs) {
            y = ScaledFloat::new(b).add_scaled(y.mul_scaled(ScaledFloat::new(-w)));
            solution.push(y);
        }
        let mut next = zero;
        for i in (0..n).rev() {
            let upper = ScaledFloat::new(-self.bands[i][2]);
            next = solution[i]
                .add_scaled(next.mul_scaled(upper))
                .div_scaled(ScaledFloat::new(self.pivots[i].1));
            solution[i] = next;
        }
        for (i, (&[l, d, r], &b)) in self.bands.iter().zip(rhs).enumerate() {
            let before = if i > 0 { solution[i - 1] } else { zero };
            let after = if i + 1 < n { solution[i + 1] } else { zero };
            let terms = [
                ScaledFloat::new(b),
                before.mul_scaled(ScaledFloat::new(-l)),
                solution[i].mul_scaled(ScaledFloat::new(-d)),
                after.mul_scaled(ScaledFloat::new(-r)),
            ];
            if !scaled_row_accepted(terms) {
                return Err(Error::Internal(format!(
                    "Thomas componentwise residual exceeds 64 epsilon at row {i} of {n}"
                )));
            }
        }
        for (v, x) in out.iter_mut().zip(solution) {
            *v = x.to_f64()?;
        }
        Ok(())
    }
}

// Scale extreme rows by the largest product exponent, without a unit floor.
// For ordinary magnitudes use the direct row sum. The tolerance is inclusive.
fn row_accepted(coeff: [f64; 4], values: [f64; 4]) -> bool {
    let terms = [
        coeff[0],
        coeff[1] * values[1],
        coeff[2] * values[2],
        coeff[3] * values[3],
    ];
    let scale = terms[0].abs() + terms[1].abs() + terms[2].abs() + terms[3].abs();
    let limit = 64. * f64::EPSILON;
    if scale.is_finite() && scale >= 1e-280 {
        return (terms[0] + terms[1] + terms[2] + terms[3]).abs() <= limit * scale;
    }
    if !values.iter().all(|v| v.is_finite()) {
        return false;
    }
    scaled_row_accepted(std::array::from_fn(|i| {
        ScaledFloat::new(coeff[i]).mul_scaled(ScaledFloat::new(values[i]))
    }))
}

fn scaled_row_accepted(terms: [ScaledFloat; 4]) -> bool {
    let Some(power) = terms
        .iter()
        .filter(|v| !v.is_zero())
        .map(|v| v.exponent())
        .max()
    else {
        return true;
    };
    let scaled = terms.map(|value| value.at_exponent(power));
    scaled.iter().sum::<f64>().abs()
        <= 64. * f64::EPSILON * scaled.iter().map(|v| v.abs()).sum::<f64>()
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
    pub fn assemble<P: PdeProblem1D + ?Sized>(problem: &P, grid: &Grid1D, t: f64) -> Result<Self> {
        let mut op = Self::empty();
        op.assemble_into(problem, grid, t)?;
        Ok(op)
    }

    /// Re-assemble the tridiagonal operator in place, reusing existing vector storage.
    pub(super) fn assemble_into<P: PdeProblem1D + ?Sized>(
        &mut self,
        problem: &P,
        grid: &Grid1D,
        t: f64,
    ) -> Result<()> {
        let n = grid.n_interior();
        let pts = grid.points();
        self.lower.resize(n, 0.0);
        self.main.resize(n, 0.0);
        self.upper.resize(n, 0.0);
        self.source.resize(n, 0.0);
        self.n = n;

        let mut any_source = false;
        let bands = self.lower.iter_mut().zip(&mut self.main);
        let bands = bands.zip(self.upper.iter_mut().zip(&mut self.source));
        for (nodes, ((lower, main), (upper, source))) in pts.windows(3).zip(bands) {
            let x = nodes[1];
            let diffusion = problem.diffusion(x, t);
            if !diffusion.is_finite() || diffusion < 0. {
                return Err(Error::Validation(format!(
                    "invalid PDE diffusion {diffusion} at ({x},{t})"
                )));
            }
            let (lo, mi, up) = node_stencil(
                diffusion,
                problem.convection(x, t),
                x - nodes[0],
                nodes[2] - x,
            );
            *lower = lo;
            *main = mi + problem.reaction(x, t);
            *upper = up;
            *source = problem.source(x, t);
            if ![lo, *main, up, *source].iter().all(|v| v.is_finite()) {
                return Err(Error::Validation(format!(
                    "non-finite PDE stencil at ({x},{t})"
                )));
            }
            any_source |= *source != 0.0;
        }
        self.has_source = any_source;

        self.eliminate_boundaries(grid, problem.lower_boundary(t), problem.upper_boundary(t));
        Ok(())
    }

    /// Eliminate both edge nodes from the first and last rows.
    fn eliminate_boundaries(
        &mut self,
        grid: &Grid1D,
        bc_lower: BoundaryCondition,
        bc_upper: BoundaryCondition,
    ) {
        let last = self.n - 1;
        self.bc_lower_scale = grid.lower_edge().eliminate(
            bc_lower,
            &mut self.lower[0],
            &mut self.main[0],
            &mut self.upper[0],
        );
        self.bc_upper_scale = grid.upper_edge().eliminate(
            bc_upper,
            &mut self.upper[last],
            &mut self.main[last],
            &mut self.lower[last],
        );
        self.set_boundary_rhs(bc_lower, bc_upper);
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
        lower: Vec<f64>,
        main: Vec<f64>,
        upper: Vec<f64>,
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
        let mut op = Self {
            lower,
            main,
            upper,
            source,
            has_source,
            n,
            ..Self::empty()
        };
        op.eliminate_boundaries(grid, bc_lower, bc_upper);
        op
    }

    /// Refresh the boundary RHS corrections for time-varying boundary values
    /// while reusing the cached interior tridiagonal matrix.
    pub(super) fn set_boundary_rhs(
        &mut self,
        bc_lower: BoundaryCondition,
        bc_upper: BoundaryCondition,
    ) {
        self.bc_lower_rhs = self.bc_lower_scale * bc_lower.scalar();
        self.bc_upper_rhs = self.bc_upper_scale * bc_upper.scalar();
    }

    /// When a detached interval weight cannot retain its significand,
    /// fold its complete scaled product into the assembled row. A caller
    /// must discard that weighted row after this stage.
    pub(super) fn stage_weight(&mut self, dt: f64, fraction: f64) -> f64 {
        let weight = dt * fraction;
        if fraction == 0. || weight.is_normal() {
            return weight;
        }
        let scale = ScaledFloat::new(dt).mul_scaled(ScaledFloat::new(fraction));
        for value in self
            .lower
            .iter_mut()
            .chain(&mut self.main)
            .chain(&mut self.upper)
            .chain(&mut self.source)
            .chain([&mut self.bc_lower_rhs, &mut self.bc_upper_rhs])
        {
            *value = scale
                .mul_scaled(ScaledFloat::new(*value))
                .to_f64()
                .unwrap_or(f64::NAN);
        }
        1.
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
        self.solve_thomas_into(alpha, rhs, &mut x)?;
        Ok(x)
    }

    /// Solve `(I - alpha * A) * x_new = rhs` using the Thomas algorithm,
    /// writing the result into `out`.
    ///
    pub fn solve_thomas_into(&self, alpha: f64, rhs: &[f64], out: &mut [f64]) -> Result<()> {
        ThomasFactor::factor(self, alpha)?.solve_into(rhs, out)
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

        y[0] = x[0] + beta * (self.main[0] * x[0] + self.source[0] + self.bc_lower_rhs);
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
    fn convection_gate_survives_overflow_and_keeps_the_exact_tie() {
        // MODELS-NUMERICAL-012 exact-arithmetic rows.
        assert_eq!(
            node_stencil(3., 2., 2., 3.),
            (0., -0.666_666_666_666_666_6, 0.666_666_666_666_666_6)
        );
        assert_eq!(
            node_stencil(8.988_465_674_311_58e307, 8.988_465_674_311_58e307, 1., 3.),
            (
                4.494_232_837_155_79e307,
                -8.988_465_674_311_58e307,
                4.494_232_837_155_79e307
            )
        );
    }

    #[test]
    fn operator_assembly_size() {
        let grid = Grid1D::uniform(0.0, 1.0, 11).expect("valid grid");
        let op = TridiagOperator::assemble(&HeatEquation, &grid, 0.0).expect("valid operator");
        assert_eq!(op.n, 9); // 11 points - 2 boundaries
    }

    #[test]
    fn thomas_lines_match_independent_dense_solutions() {
        // NumPy linalg.solve for two three-row systems with off-diagonals
        // -1. Both are from the retired active-row regression.
        for (diag, rhs, expected) in [
            ([4., 3., 4.], [3., 2., 7.], [1.2, 1.8, 2.2]),
            (
                [4., 4., 3.],
                [3., 5., 3.],
                [1.2439024390243902, 1.975609756097561, 1.6585365853658536],
            ),
        ] {
            let factor =
                ThomasFactor::line(1., 3, |i| [[0., -1., -1.][i], diag[i], [-1., -1., 0.][i]])
                    .expect("invertible line");
            let mut out = [0.; 3];
            factor
                .solve_into(&rhs, &mut out)
                .expect("dense reference system");
            for (value, reference) in out.into_iter().zip(expected) {
                assert!((value - reference).abs() < 1e-14);
            }
        }
    }

    #[test]
    fn thomas_solve_identity() {
        // With alpha=0, solve (I)*x = rhs → x = rhs
        let grid = Grid1D::uniform(0.0, 1.0, 5).expect("valid grid");
        let op = TridiagOperator::assemble(&HeatEquation, &grid, 0.0).expect("valid operator");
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
        assert!(
            matches!(
                op.solve_thomas_into(1.0, &rhs, &mut out ),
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
        let op = TridiagOperator::assemble(&HeatEquation, &grid, 0.0).expect("valid operator");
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
                let op = TridiagOperator::assemble(&problem, &grid, 0.25).expect("valid operator");
                let alpha = 0.0125;
                let factor = ThomasFactor::factor(&op, alpha).expect("well-conditioned factor");
                let mut factored_out = vec![0.0; n];
                factor
                    .solve_into(&rhs, &mut factored_out)
                    .expect("factored solve");

                let mut direct_out = vec![0.0; n];
                op.solve_thomas_into(alpha, &rhs, &mut direct_out)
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

    #[test]
    fn diffusion_cone_includes_exact_boundary_and_excludes_next_float() {
        assert!(admissible_diffusion(0.5, 0.5, 1.));
        assert!(!admissible_diffusion(0.5, 0.5, 1.0000000000000002));
        assert!(!admissible_diffusion(0., 1., f64::from_bits(1)));
        assert!(!admissible_diffusion(-1., -1., 0.));
    }

    #[test]
    fn small_pivots_and_componentwise_residual_have_no_absolute_floor() {
        let line = ThomasFactor::line(1., 1, |_| [0., 1e-250, 0.]).unwrap();
        let mut out = [0.];
        line.solve_into(&[2e-250], &mut out).unwrap();
        assert_eq!(out, [2.]);
        assert!(!row_accepted([1e-250, 0., -1e-250, 0.], [1., 0., 2., 0.]));
        assert!(row_accepted([0.; 4], [1., 0., 0., 0.]));
    }
}
