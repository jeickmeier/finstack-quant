use super::super::boundary::BoundaryCondition;
use super::super::grid::Grid1D;
use super::super::problem2d::PdeProblem2D;
use super::*;

struct AffineHeat2D;

impl PdeProblem2D for AffineHeat2D {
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
        1.0 + x + 2.0 * y
    }
    fn boundary_x_lower(&self, _y: f64, _t: f64) -> BoundaryCondition {
        BoundaryCondition::Linear
    }
    fn boundary_x_upper(&self, _y: f64, _t: f64) -> BoundaryCondition {
        BoundaryCondition::Linear
    }
    fn boundary_y_lower(&self, _x: f64, _t: f64) -> BoundaryCondition {
        BoundaryCondition::Linear
    }
    fn boundary_y_upper(&self, _x: f64, _t: f64) -> BoundaryCondition {
        BoundaryCondition::Linear
    }
}

#[test]
fn linear_boundaries_preserve_affine_surface_on_nonuniform_grid() {
    let gx = Grid1D::from_points(vec![0.0, 0.1, 0.4, 0.65, 1.0]).expect("x grid");
    let gy = Grid1D::from_points(vec![0.0, 0.2, 0.3, 0.7, 1.0]).expect("y grid");
    let grid = Grid2D::new(gx, gy);
    let solver = Solver2D::new(grid, McsStepper::new(100));
    let solution = solver.solve(&AffineHeat2D, 0.1).expect("solve");
    // Stationary affine values in x-major order, tabulated in decimal.
    let expected = [
        [1.0, 1.4, 1.6, 2.4, 3.0],
        [1.1, 1.5, 1.7, 2.5, 3.1],
        [1.4, 1.8, 2.0, 2.8, 3.4],
        [1.65, 2.05, 2.25, 3.05, 3.65],
        [2.0, 2.4, 2.6, 3.4, 4.0],
    ];
    assert_eq!(solution.values.len(), 25);
    for (actual, target) in solution.values.iter().zip(expected.into_iter().flatten()) {
        assert!((actual - target).abs() < 1e-9, "{actual} vs {target}");
    }
}

#[test]
fn boundary_corners_use_current_adjacent_edges() {
    let gx = Grid1D::from_points(vec![0.0, 0.1, 0.4, 0.65, 1.0]).expect("x grid");
    let gy = Grid1D::from_points(vec![0.0, 0.2, 0.5, 0.8, 1.0]).expect("y grid");
    let grid = Grid2D::new(gx, gy);
    let mut full = vec![f64::NAN; grid.total()];
    let interior = [1.5, 2.1, 2.7, 1.8, 2.4, 3.0, 2.05, 2.65, 3.25];
    fill_boundaries_with_ratios(
        &AffineHeat2D,
        &grid,
        &GridRatios2D::new(&grid),
        &mut full,
        &interior,
        0.0,
    );
    // Same affine surface with the middle y knots at 0.5 and 0.8.
    let expected = [
        [1.0, 1.4, 2.0, 2.6, 3.0],
        [1.1, 1.5, 2.1, 2.7, 3.1],
        [1.4, 1.8, 2.4, 3.0, 3.4],
        [1.65, 2.05, 2.65, 3.25, 3.65],
        [2.0, 2.4, 3.0, 3.6, 4.0],
    ];
    assert_eq!(full.len(), 25);
    for (actual, target) in full.iter().zip(expected.into_iter().flatten()) {
        assert!((actual - target).abs() < 1e-12, "{actual} vs {target}");
    }
}
