//! One-dimensional spatial grids for finite difference methods.
//!
//! Provides uniform, non-uniform (sinh-concentrated), and user-supplied grids.
//! Grid concentration near strikes/barriers dramatically improves FD accuracy
//! without increasing the total number of nodes.

use super::boundary::GridEdge;
use finstack_quant_core::{Error, Result, math::scaled::ScaledFloat as Scale};

/// A sorted one-dimensional grid of spatial points.
///
/// Supports uniform spacing, sinh-based concentration near a point of interest
/// (strike, barrier), and user-supplied arbitrary grids. All constructors
/// guarantee monotonically increasing points.
#[derive(Debug, Clone)]
pub struct Grid1D {
    /// Sorted grid points (monotonically increasing).
    points: Vec<f64>,
    /// Boundary geometry at `points[0]`.
    lower_edge: GridEdge,
    /// Boundary geometry at the last point.
    upper_edge: GridEdge,
}

pub(super) fn blend(a: f64, b: f64, w: f64) -> f64 {
    if w == 0.0 {
        a
    } else if w >= 1.0 {
        b
    } else if a.is_sign_positive() == b.is_sign_positive() {
        (b - a).mul_add(w, a)
    } else {
        w.mul_add(b, (1.0 - w) * a)
    }
}

/// A point on an admitted axis. Work from the nearer end so a tiny but
/// economically significant distance survives even on an extreme width.
#[derive(Clone, Copy)]
pub(super) struct Bracket {
    near: usize,
    far: usize,
    fraction: Scale,
}

impl Bracket {
    pub(super) fn sample<const N: usize>(self, at: impl Fn(usize) -> [Scale; N]) -> [Scale; N] {
        let a = at(self.near);
        if self.fraction.is_zero() {
            return a;
        }
        let b = at(self.far);
        std::array::from_fn(|i| {
            let delta = b[i].add_scaled(a[i].neg_scaled());
            a[i].add_scaled(delta.mul_scaled(self.fraction))
        })
    }
}

fn points_buffer(n: usize) -> Result<Vec<f64>> {
    if n > finstack_quant_core::math::MAX_WORKSPACE_BYTES / size_of::<f64>() {
        return Err(Error::Validation("PDE grid exceeds workspace".into()));
    }
    let mut points = Vec::new();
    points
        .try_reserve_exact(n)
        .map_err(|e| Error::Internal(format!("PDE grid allocation: {e}")))?;
    Ok(points)
}

impl Grid1D {
    /// Wrap points already checked to be at least three and strictly increasing.
    fn from_checked(points: Vec<f64>) -> Self {
        let last = points.len() - 1;
        let two_interior = points.len() > 3;
        Self {
            lower_edge: GridEdge::new(points[0], points[1], two_interior.then(|| points[2])),
            upper_edge: GridEdge::new(
                points[last],
                points[last - 1],
                two_interior.then(|| points[last - 2]),
            ),
            points,
        }
    }

    /// Boundary geometry at the lower end.
    #[inline]
    pub(super) fn lower_edge(&self) -> &GridEdge {
        &self.lower_edge
    }

    /// Boundary geometry at the upper end.
    #[inline]
    pub(super) fn upper_edge(&self) -> &GridEdge {
        &self.upper_edge
    }

    /// Create a uniform grid with `n` points from `x_min` to `x_max` (inclusive).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `n < 3`, bounds are non-finite or `x_min >= x_max`,
    /// or adjacent points collapse under floating-point arithmetic.
    ///
    /// # Arguments
    ///
    /// * `x_min` - Finite lower bound of the numerical state grid.
    /// * `x_max` - Finite upper bound of the numerical state grid.
    /// * `n` - Number of nodes including both endpoints, at least three.
    pub fn uniform(x_min: f64, x_max: f64, n: usize) -> Result<Self> {
        if n < 3 {
            return Err(Error::Validation(format!(
                "Grid needs at least 3 points, got {n}"
            )));
        }
        if !x_min.is_finite() || !x_max.is_finite() || x_min >= x_max {
            return Err(Error::Validation(format!(
                "Invalid bounds: x_min={x_min} must be less than x_max={x_max}"
            )));
        }
        let mut points = points_buffer(n)?;
        points.push(x_min);
        points.extend((1..n - 1).map(|i| blend(x_min, x_max, i as f64 / (n - 1) as f64)));
        points.push(x_max);
        Self::from_points(points)
    }

    /// Create a non-uniform grid concentrated near `center` using a sinh transformation.
    ///
    /// The grid maps a uniform parameter `xi` in `[0, 1]` through:
    /// ```text
    /// x(xi) = center + d * sinh(a_min + xi * (a_max - a_min))
    /// ```
    /// where `d` controls the local scale near `center`, and `a_min`, `a_max` are
    /// chosen so that `x(0) = x_min` and `x(1) = x_max` exactly. Since `sinh` is
    /// monotonically increasing, the mapping is guaranteed monotonic.
    ///
    /// # Arguments
    ///
    /// * `x_min`, `x_max` — domain bounds
    /// * `n` — number of grid points (must be >= 3)
    /// * `center` — concentration point (typically `ln(K)` for strike `K`)
    /// * `intensity` — local scale as fraction of domain width; smaller = tighter concentration (typical: 0.05–0.5)
    pub fn sinh_concentrated(
        x_min: f64,
        x_max: f64,
        n: usize,
        center: f64,
        intensity: f64,
    ) -> Result<Self> {
        if n < 3 {
            return Err(Error::Validation(format!(
                "Grid needs at least 3 points, got {n}"
            )));
        }
        if !x_min.is_finite() || !x_max.is_finite() || x_min >= x_max {
            return Err(Error::Validation(format!(
                "Invalid bounds: x_min={x_min} must be less than x_max={x_max}"
            )));
        }
        if !center.is_finite() {
            return Err(Error::Validation(format!(
                "Invalid parameter 'center'={center}: must be finite"
            )));
        }
        if !intensity.is_finite() || intensity <= 0.0 {
            return Err(Error::Validation(format!(
                "Invalid parameter 'intensity'={intensity}: must be positive"
            )));
        }

        // d = intensity * domain_width controls local spacing near center.
        // Small d → tight concentration; large d → approaches uniform.
        let d = intensity * (x_max - x_min);

        // Inverse sinh at the endpoints:
        // a_min = asinh((x_min - center) / d)
        // a_max = asinh((x_max - center) / d)
        let a_min = ((x_min - center) / d).asinh();
        let a_max = ((x_max - center) / d).asinh();
        let a_range = a_max - a_min;

        let degenerate_err = || {
            Error::Validation(format!(
                "sinh_concentrated grid degenerated to uniform: intensity={intensity} with \
                 center={center} on domain [{x_min}, {x_max}] collapses the sinh range — \
                 the requested strike concentration is lost; use a smaller intensity, a \
                 center inside the domain, or Grid1D::uniform"
            ))
        };

        if !a_range.is_finite() || a_range <= 0.0 {
            return Err(degenerate_err());
        }
        let mut points = points_buffer(n)?;
        for i in 0..n {
            let xi = i as f64 / (n - 1) as f64;
            let x = center + d * (a_min + xi * a_range).sinh();
            points.push(x);
        }

        // Exact endpoints (remove floating-point drift)
        points[0] = x_min;
        points[n - 1] = x_max;

        if !points
            .windows(2)
            .all(|w| w[0].is_finite() && w[1].is_finite() && w[1] > w[0])
        {
            return Err(degenerate_err());
        }

        Self::from_points(points)
    }

    /// Create a grid from user-supplied points.
    ///
    /// # Arguments
    ///
    /// * `points` - At least three finite increasing knots, including both edges.
    ///   Each adjacent spacing must be finite and positive.
    pub fn from_points(points: Vec<f64>) -> Result<Self> {
        if points.len() < 3 {
            return Err(Error::Validation(format!(
                "Grid needs at least 3 points, got {}",
                points.len()
            )));
        }
        if !points[0].is_finite() {
            return Err(Error::Validation(
                "Grid points must be strictly increasing".into(),
            ));
        }
        for i in 1..points.len() {
            if !points[i].is_finite()
                || points[i] <= points[i - 1]
                || !(points[i] - points[i - 1]).is_finite()
            {
                return Err(Error::Validation(
                    "Grid points must be strictly increasing".into(),
                ));
            }
        }
        Ok(Self::from_checked(points))
    }

    /// Total number of grid points (including boundaries).
    #[inline]
    pub fn n(&self) -> usize {
        self.points.len()
    }

    /// Number of interior points (excluding boundaries).
    #[inline]
    pub fn n_interior(&self) -> usize {
        self.points.len() - 2
    }

    /// Reference to the grid points.
    #[inline]
    pub fn points(&self) -> &[f64] {
        &self.points
    }

    /// Grid spacing to the left of point `i`: `x[i] - x[i-1]`.
    ///
    /// # Arguments
    ///
    /// * `i` - Node index in `1..n`.
    #[inline]
    pub fn h_left(&self, i: usize) -> Result<f64> {
        if i == 0 || i >= self.n() {
            return Err(Error::Validation("PDE spacing index outside grid".into()));
        }
        Ok(self.points[i] - self.points[i - 1])
    }

    /// Grid spacing to the right of point `i`: `x[i+1] - x[i]`.
    ///
    /// # Arguments
    ///
    /// * `i` - Node index in `0..n-1`.
    #[inline]
    pub fn h_right(&self, i: usize) -> Result<f64> {
        self.h_left(i.saturating_add(1))
    }

    /// Lower boundary value `x[0]`.
    #[inline]
    pub fn x_min(&self) -> f64 {
        self.points[0]
    }

    /// Upper boundary value `x[n-1]`.
    #[inline]
    pub fn x_max(&self) -> f64 {
        self.points[self.points.len() - 1]
    }

    /// Interpolate within the closed axis, preserving exact knot values.
    ///
    /// # Arguments
    ///
    /// * `values` - Finite signed ordinates, one per grid node.
    /// * `x` - Finite query coordinate inside the closed axis.
    pub fn interpolate(&self, values: &[f64], x: f64) -> Result<f64> {
        self.check_field(values)?;
        self.interpolate_checked(values, x)
    }

    fn check_field(&self, values: &[f64]) -> Result<()> {
        if values.len() != self.n() || values.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "PDE field must have one finite ordinate per knot".into(),
            ));
        }
        Ok(())
    }

    pub(super) fn bracket(&self, x: f64) -> Result<Bracket> {
        if !(self.x_min()..=self.x_max()).contains(&x) {
            return Err(Error::Validation(format!(
                "PDE query {x} outside [{}, {}]",
                self.x_min(),
                self.x_max()
            )));
        }
        let i = self
            .points
            .partition_point(|&v| v <= x)
            .saturating_sub(1)
            .min(self.n() - 2);
        let left = x - self.points[i];
        let right = self.points[i + 1] - x;
        let (near, far, distance) = if left <= right {
            (i, i + 1, left)
        } else {
            (i + 1, i, right)
        };
        Ok(Bracket {
            near,
            far,
            fraction: Scale::new(distance).div_scaled(Scale::new(self.h_right(i)?)),
        })
    }

    pub(super) fn interpolate_checked(&self, values: &[f64], x: f64) -> Result<f64> {
        self.bracket(x)?.sample(|i| [Scale::new(values[i])])[0].checked_value()
    }

    /// First and second derivative of a solution vector at `x`, in the grid's
    /// own coordinate.
    ///
    /// Each node takes the derivatives of the parabola through itself and its
    /// two neighbours; an end node uses the parabola of the node beside it.
    /// Between nodes the two estimates are blended linearly, so both
    /// derivatives are continuous in `x`. They are not the derivatives of
    /// [`Grid1D::interpolate`], whose second derivative is zero between nodes.
    ///
    /// # Arguments
    ///
    /// * `values` - Solution at every grid node, boundaries included.
    /// * `x` - Query coordinate inside the closed grid domain, for example
    ///   log-spot. For spot Greeks at `x = ln S` use `delta = u_x / S` and
    ///   `gamma = (u_xx - u_x) / S²`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `values` does not have one entry per
    /// node, `x` is outside the domain or not finite, or a derivative is not
    /// finite.
    pub fn derivatives(&self, values: &[f64], x: f64) -> Result<(f64, f64)> {
        self.check_field(values)?;
        self.derivatives_checked(values, x)
    }

    pub(super) fn derivatives_checked(&self, values: &[f64], x: f64) -> Result<(f64, f64)> {
        let [first, second] = self
            .bracket(x)?
            .sample(|i| self.nodal_derivatives(|k| values[k], i));
        Ok((first.checked_value()?, second.checked_value()?))
    }

    /// Derivatives of the local quadratic at the actual node. Keep spans,
    /// slopes and curvature scaled through the final interpolation.
    pub(super) fn nodal_derivatives(
        &self,
        value: impl Fn(usize) -> f64,
        node: usize,
    ) -> [Scale; 2] {
        let mid = node.clamp(1, self.n() - 2);
        let below = Scale::new(self.points[mid] - self.points[mid - 1]);
        let above = Scale::new(self.points[mid + 1] - self.points[mid]);
        let u = Scale::new(value(mid));
        let left = u.add_scaled(Scale::new(-value(mid - 1))).div_scaled(below);
        let right = Scale::new(value(mid + 1))
            .add_scaled(u.neg_scaled())
            .div_scaled(above);
        let curvature = right
            .add_scaled(left.neg_scaled())
            .div_scaled(below.add_scaled(above));
        let offset = match node.cmp(&mid) {
            std::cmp::Ordering::Less => below.neg_scaled(),
            std::cmp::Ordering::Equal => below,
            std::cmp::Ordering::Greater => below.add_scaled(above).add_scaled(above),
        };
        [
            left.add_scaled(curvature.mul_scaled(offset)),
            curvature.mul_scaled(Scale::new(2.)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extraction_keeps_the_full_scale_of_affine_data() {
        // y=x on the binary64 endpoints. Its slope is exactly one and the
        // full span exceeds binary64 even though both cell widths fit.
        let grid = Grid1D::from_points(vec![-f64::MAX, 0., f64::MAX]).expect("axis");
        let (first, second) = grid.derivatives(grid.points(), f64::MAX).expect("affine");
        assert_eq!(first.to_bits(), 1f64.to_bits());
        assert_eq!(second.abs().to_bits(), 0);
        let price = grid
            .interpolate(grid.points(), f64::from_bits(1))
            .expect("subnormal query");
        assert_eq!(price.to_bits(), 1);
    }

    #[test]
    fn uniform_grid_basic() {
        let g = Grid1D::uniform(-1.0, 1.0, 5).expect("valid grid");
        assert_eq!(g.n(), 5);
        assert_eq!(g.n_interior(), 3);
        assert!((g.points()[0] - (-1.0)).abs() < 1e-15);
        assert!((g.points()[4] - 1.0).abs() < 1e-15);
        assert!((g.h_left(1).expect("valid spacing") - 0.5).abs() < 1e-15);
    }

    #[test]
    fn uniform_grid_rejects_too_few() {
        assert!(Grid1D::uniform(0.0, 1.0, 2).is_err());
    }

    #[test]
    fn sinh_grid_concentrates_near_center() {
        let g = Grid1D::sinh_concentrated(-5.0, 5.0, 101, 0.0, 0.1).expect("valid grid");
        assert_eq!(g.n(), 101);
        let mid = g.n() / 2;
        let h_center = g.h_right(mid).expect("valid spacing");
        let h_boundary = g.h_right(0).expect("valid spacing");
        assert!(h_center < h_boundary, "center spacing should be smaller");
    }

    #[test]
    fn from_points_rejects_unsorted() {
        assert!(Grid1D::from_points(vec![1.0, 0.5, 2.0]).is_err());
    }

    #[test]
    fn valid_near_linear_sinh_and_wide_uniform_axes() {
        let g = Grid1D::sinh_concentrated(0., 1., 51, 0.5, 1e16).expect("distinct knots");
        assert_eq!(g.points()[25], 0.5);
        let wide = Grid1D::uniform(-f64::MAX, f64::MAX, 3).expect("finite adjacent widths");
        assert_eq!(wide.points(), &[-f64::MAX, 0., f64::MAX]);
        assert!(wide.h_left(0).is_err());
        assert!(wide.h_right(usize::MAX).is_err());
        assert!(Grid1D::uniform(0., 1., usize::MAX).is_err());
    }

    /// `u = 3x² − 2x + 1` is its own parabola on every triple, so both
    /// derivatives are exact at the nodes, between them and at both ends.
    #[test]
    fn derivatives_are_exact_for_a_parabola_on_an_uneven_grid() {
        let g = Grid1D::from_points(vec![0.0, 0.5, 2.0, 3.0]).expect("valid grid");
        let values = [1.0, 0.75, 9.0, 22.0];
        for (x, first) in [
            (0.0, -2.0),
            (0.25, -0.5),
            (0.5, 1.0),
            (1.5, 7.0),
            (2.0, 10.0),
            (3.0, 16.0),
        ] {
            let (u_x, u_xx) = g.derivatives(&values, x).expect("query in the domain");
            assert!((u_x - first).abs() < 1e-13, "u_x({x}) = {u_x}");
            assert!((u_xx - 6.0).abs() < 1e-13, "u_xx({x}) = {u_xx}");
        }
    }

    #[test]
    fn derivatives_reject_queries_they_cannot_answer() {
        let g = Grid1D::from_points(vec![0.0, 0.5, 2.0]).expect("valid grid");
        let values = [1.0, 0.75, 9.0];
        for x in [-1e-9, 2.0 + 1e-9, f64::NAN, f64::INFINITY] {
            assert!(g.derivatives(&values, x).is_err(), "query {x}");
        }
        assert!(g.derivatives(&values[..2], 0.5).is_err());
        assert!(g.derivatives(&[1.0, f64::NAN, 9.0], 0.5).is_err());
    }

    #[test]
    fn interpolation_exact_at_nodes() {
        let g = Grid1D::uniform(0.0, 1.0, 5).expect("valid grid");
        let values: Vec<f64> = g.points().iter().map(|x| x * x).collect();
        for (i, &x) in g.points().iter().enumerate() {
            let interp = g.interpolate(&values, x).expect("valid query");
            assert!((interp - values[i]).abs() < 1e-14);
        }
    }
}
