//! Two-dimensional tensor-product grid for ADI finite difference methods.
//!
//! Combines two [`Grid1D`] axes (e.g., log-spot and variance) into a
//! structured 2D grid. Values are stored in row-major order: index
//! `(i, j)` maps to `i * n_y + j`, where `i` indexes the x-axis and
//! `j` indexes the y-axis.

use super::grid::Grid1D;
use finstack_quant_core::math::scaled::ScaledFloat as Scale;
use finstack_quant_core::{Error, Result};

/// Tensor-product 2D grid built from two [`Grid1D`] axes.
///
/// The x-axis typically represents log-spot and the y-axis variance
/// (or log-variance). Grid operations index in row-major layout:
/// flat index `i * n_y + j`.
#[derive(Debug, Clone)]
pub struct Grid2D {
    /// Grid along the x-axis (e.g., log-spot).
    x: Grid1D,
    /// Grid along the y-axis (e.g., variance).
    y: Grid1D,
}

impl Grid2D {
    /// Create a tensor-product grid from two 1D grids.
    ///
    /// # Arguments
    ///
    /// * `x` - Outer spatial axis, typically log spot.
    /// * `y` - Contiguous inner axis, typically variance.
    pub fn new(x: Grid1D, y: Grid1D) -> Result<Self> {
        if x.n()
            .checked_mul(y.n())
            .is_none_or(|n| n > finstack_quant_core::math::MAX_WORKSPACE_BYTES / size_of::<f64>())
        {
            return Err(Error::Validation("PDE tensor exceeds workspace".into()));
        }
        Ok(Self { x, y })
    }

    /// Reference to the x-axis grid.
    #[inline]
    pub fn x(&self) -> &Grid1D {
        &self.x
    }

    /// Reference to the y-axis grid.
    #[inline]
    pub fn y(&self) -> &Grid1D {
        &self.y
    }

    /// Number of points along the x-axis.
    #[inline]
    pub fn nx(&self) -> usize {
        self.x.n()
    }

    /// Number of points along the y-axis.
    #[inline]
    pub fn ny(&self) -> usize {
        self.y.n()
    }

    /// Total number of grid points (`nx * ny`).
    #[inline]
    pub fn total(&self) -> usize {
        self.x.n() * self.y.n()
    }

    /// Number of interior x-points (excluding x-boundaries).
    #[inline]
    pub fn nx_interior(&self) -> usize {
        self.x.n_interior()
    }

    /// Interpolate a finite field on the closed tensor domain.
    ///
    /// # Arguments
    ///
    /// * `values` - Signed ordinates in x-major, y-contiguous order.
    /// * `x` - Outer coordinate inside the closed x axis.
    /// * `y` - Inner coordinate inside the closed y axis.
    pub fn interpolate(&self, values: &[f64], x: f64, y: f64) -> Result<f64> {
        if values.len() != self.total() || values.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation("Invalid PDE tensor field".into()));
        }
        self.interpolate_checked(values, x, y)
    }

    pub(super) fn interpolate_checked(&self, values: &[f64], x: f64, y: f64) -> Result<f64> {
        let ix = self.x.bracket(x)?;
        let iy = self.y.bracket(y)?;
        ix.sample(|i| iy.sample(|j| [Scale::new(values[i * self.ny() + j])]))[0].checked_value()
    }

    /// Interpolate first and second x derivatives at fixed y.
    ///
    /// # Arguments
    ///
    /// * `values` - One finite ordinate per node in x-major, y-contiguous order.
    /// * `x` - Query within the closed x axis, typically log spot.
    /// * `y` - Query within the closed y axis, typically variance.
    pub fn derivatives(&self, values: &[f64], x: f64, y: f64) -> Result<(f64, f64)> {
        if values.len() != self.total() || values.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation("Invalid PDE tensor field".into()));
        }
        self.derivatives_checked(values, x, y)
    }

    pub(super) fn derivatives_checked(&self, values: &[f64], x: f64, y: f64) -> Result<(f64, f64)> {
        let ix = self.x.bracket(x)?;
        let iy = self.y.bracket(y)?;
        let [first, second] = iy
            .sample(|j| ix.sample(|i| self.x.nodal_derivatives(|k| values[k * self.ny() + j], i)));
        Ok((first.checked_value()?, second.checked_value()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tensor_derivatives_hold_variance_fixed_on_uneven_axes() {
        // Tabulated f=(1+y)x²+2x at x=-1,0,2 and y=0,1,3.
        let g = Grid2D::new(
            Grid1D::from_points(vec![-1., 0., 2.]).expect("x"),
            Grid1D::from_points(vec![0., 1., 3.]).expect("y"),
        )
        .expect("tensor");
        let field = [-1., 0., 2., 0., 0., 0., 8., 12., 20.];
        for (x, y, first, second) in [(-1., 0., 0., 2.), (0.5, 2., 5., 6.), (2., 3., 18., 8.)] {
            let (dx, dxx) = g.derivatives(&field, x, y).expect("in domain");
            assert!((dx - first).abs() < 1e-13);
            assert!((dxx - second).abs() < 1e-13);
        }
        assert!(g.derivatives(&field, 0., 3.01).is_err());
    }

    #[test]
    fn grid2d_basics() {
        let gx = Grid1D::uniform(0.0, 1.0, 5).expect("valid grid");
        let gy = Grid1D::uniform(0.0, 2.0, 3).expect("valid grid");
        let g = Grid2D::new(gx, gy).expect("valid tensor");

        assert_eq!(g.nx(), 5);
        assert_eq!(g.ny(), 3);
        assert_eq!(g.total(), 15);
        assert_eq!(g.nx_interior(), 3);
        assert_eq!(g.y().n_interior(), 1);
    }

    #[test]
    fn grid2d_bilinear_interpolation() {
        let gx = Grid1D::uniform(0.0, 1.0, 3).expect("valid grid");
        let gy = Grid1D::uniform(0.0, 1.0, 3).expect("valid grid");
        let g = Grid2D::new(gx, gy).expect("valid tensor");

        // f(x, y) = x + y
        let values: Vec<f64> = (0..9)
            .map(|flat| {
                let (i, j) = (flat / g.ny(), flat % g.ny());
                i as f64 * 0.5 + j as f64 * 0.5
            })
            .collect();

        let v = g.interpolate(&values, 0.0, 0.0).expect("valid query");
        assert!((v - 0.0).abs() < 1e-12);

        let v = g.interpolate(&values, 1.0, 1.0).expect("valid query");
        assert!((v - 2.0).abs() < 1e-12);

        let v = g.interpolate(&values, 0.5, 0.5).expect("valid query");
        assert!((v - 1.0).abs() < 1e-12);
    }

    #[test]
    fn grid2d_interpolation_outside_domain() {
        let gx = Grid1D::uniform(0.0, 1.0, 3).expect("valid grid");
        let gy = Grid1D::uniform(0.0, 1.0, 3).expect("valid grid");
        let g = Grid2D::new(gx, gy).expect("valid tensor");

        let values = vec![1.0; 9];

        assert!(g.interpolate(&values, -1., -1.).is_err());
        assert!(g.interpolate(&values, 2., 2.).is_err());
        assert!(g.interpolate(&values, f64::NAN, 0.).is_err());
        assert!(g.interpolate(&values[..8], 0., 0.).is_err());
    }
}
