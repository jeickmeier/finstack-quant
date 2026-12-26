//! One-dimensional spatial grids for finite difference methods.
//!
//! Provides uniform, non-uniform (sinh-concentrated), and user-supplied grids.
//! Grid concentration near strikes/barriers dramatically improves FD accuracy
//! without increasing the total number of nodes.

use super::boundary::GridEdge;
use finstack_quant_core::{Error, Result};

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
    /// * `n` - Count of elements, paths, or periods requested by the caller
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
        let dx = (x_max - x_min) / (n - 1) as f64;
        let mut points: Vec<f64> = (0..n).map(|i| x_min + i as f64 * dx).collect();
        points[0] = x_min;
        points[n - 1] = x_max;
        if !points
            .windows(2)
            .all(|w| w[0].is_finite() && w[1].is_finite() && w[1] > w[0])
        {
            return Err(Error::Validation(
                "Grid points must be strictly increasing".into(),
            ));
        }
        Ok(Self::from_checked(points))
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

        if !a_range.is_finite() || a_range.abs() < 1e-15 {
            // Degenerate: the sinh parameter range has collapsed, so the
            // mapping is effectively linear and the requested concentration
            // near `center` is lost. This happens when `intensity` is so
            // large that `d` dwarfs the domain width, or when `center` sits
            // far outside the domain. Silently returning a uniform grid would
            // hand back a grid with none of the requested strike resolution
            // and no signal — so this is reported as an error instead.
            return Err(degenerate_err());
        }

        let mut points = Vec::with_capacity(n);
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

        Ok(Self::from_checked(points))
    }

    /// Create a grid from user-supplied points.
    ///
    /// Points must be sorted in strictly increasing order with at least 3 elements.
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
            if !points[i].is_finite() || points[i] <= points[i - 1] {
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
    /// Valid for `i` in `1..n`.
    #[inline]
    pub fn h_left(&self, i: usize) -> f64 {
        self.points[i] - self.points[i - 1]
    }

    /// Grid spacing to the right of point `i`: `x[i+1] - x[i]`.
    ///
    /// Valid for `i` in `0..n-1`.
    #[inline]
    pub fn h_right(&self, i: usize) -> f64 {
        self.points[i + 1] - self.points[i]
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

    /// Linearly interpolate a solution vector at an arbitrary point `x`.
    ///
    /// `values` must have the same length as the grid. Returns the boundary
    /// value for points outside the grid domain.
    ///
    /// # Arguments
    ///
    /// * `values` - Solution values at each grid point, in grid order.
    /// * `x` - Coordinate at which to interpolate; values outside the grid
    ///   domain are clamped to the nearest boundary value.
    pub fn interpolate(&self, values: &[f64], x: f64) -> f64 {
        debug_assert_eq!(values.len(), self.points.len());

        if x <= self.points[0] {
            return values[0];
        }
        if x >= self.points[self.points.len() - 1] {
            return values[values.len() - 1];
        }

        let idx = match self.points.binary_search_by(|p| p.total_cmp(&x)) {
            Ok(i) => return values[i], // exact match
            Err(i) => i - 1,           // x is between points[i-1] and points[i]
        };

        let x0 = self.points[idx];
        let x1 = self.points[idx + 1];
        let t = (x - x0) / (x1 - x0);
        values[idx] * (1.0 - t) + values[idx + 1] * t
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
        if values.len() != self.n() || !(self.x_min()..=self.x_max()).contains(&x) {
            return Err(Error::Validation(format!(
                "PDE derivatives need {} values and a query in [{}, {}]; got {} values at {x}",
                self.n(),
                self.x_min(),
                self.x_max(),
                values.len()
            )));
        }
        let left = find_interval(&self.points, x);
        let weight = (x - self.points[left]) / self.h_right(left);
        let (first_left, second_left) = self.nodal_derivatives(values, left);
        let (first_right, second_right) = self.nodal_derivatives(values, left + 1);
        let first = first_left * (1.0 - weight) + first_right * weight;
        let second = second_left * (1.0 - weight) + second_right * weight;
        if !first.is_finite() || !second.is_finite() {
            return Err(Error::Validation(format!(
                "PDE derivatives at {x} are not finite"
            )));
        }
        Ok((first, second))
    }

    /// Derivatives at `node` of the parabola through its nearest three nodes.
    fn nodal_derivatives(&self, values: &[f64], node: usize) -> (f64, f64) {
        let mid = node.clamp(1, self.n() - 2);
        let (below, above) = (self.h_left(mid), self.h_right(mid));
        let slope_below = (values[mid] - values[mid - 1]) / below;
        let slope_above = (values[mid + 1] - values[mid]) / above;
        let curvature = (slope_above - slope_below) / (below + above);
        let z = self.points[node];
        let offset = (z - self.points[mid - 1]) + (z - self.points[mid]);
        (slope_below + curvature * offset, 2.0 * curvature)
    }
}

/// Find the interval index containing `x`: the largest `i` where `pts[i] <= x`.
///
/// Clamps to `0` for values below and `pts.len() - 2` for values above.
/// Uses [`f64::total_cmp`] for NaN-safety.
pub(crate) fn find_interval(pts: &[f64], x: f64) -> usize {
    match pts.binary_search_by(|p| p.total_cmp(&x)) {
        Ok(i) => i.min(pts.len().saturating_sub(2)),
        Err(i) => {
            if i == 0 {
                0
            } else {
                (i - 1).min(pts.len().saturating_sub(2))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_grid_basic() {
        let g = Grid1D::uniform(-1.0, 1.0, 5).expect("valid grid");
        assert_eq!(g.n(), 5);
        assert_eq!(g.n_interior(), 3);
        assert!((g.points()[0] - (-1.0)).abs() < 1e-15);
        assert!((g.points()[4] - 1.0).abs() < 1e-15);
        assert!((g.h_left(1) - 0.5).abs() < 1e-15);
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
        let h_center = g.h_right(mid);
        let h_boundary = g.h_right(0);
        assert!(h_center < h_boundary, "center spacing should be smaller");
    }

    #[test]
    fn from_points_rejects_unsorted() {
        assert!(Grid1D::from_points(vec![1.0, 0.5, 2.0]).is_err());
    }

    /// [P6-7] `sinh_concentrated` must **error** when the sinh parameter range
    /// collapses, rather than silently returning a uniform grid that has none
    /// of the requested strike concentration.
    ///
    /// An enormous `intensity` makes the local scale `d` dwarf the domain
    /// width, collapsing `a_range` below `1e-15`. The old code silently
    /// returned `Grid1D::uniform` here; the fix reports [`Error::Validation`].
    #[test]
    fn sinh_concentrated_errors_on_degenerate_concentration() {
        // intensity = 1e16 on a unit domain with a centred concentration
        // point collapses the sinh range (a_range ≈ 1e-16 < 1e-15).
        let result = Grid1D::sinh_concentrated(0.0, 1.0, 51, 0.5, 1e16);
        match result {
            Err(Error::Validation(msg)) => {
                assert!(msg.contains("degenerated to uniform"), "got: {msg}");
                assert!(msg.contains("intensity="), "got: {msg}");
                assert!(msg.contains("center=0.5"), "got: {msg}");
                assert!(msg.contains("[0, 1]"), "got: {msg}");
            }
            other => panic!("expected validation error, got {other:?}"),
        }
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
            let interp = g.interpolate(&values, x);
            assert!((interp - values[i]).abs() < 1e-14);
        }
    }
}
