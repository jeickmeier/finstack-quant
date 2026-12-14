use super::super::adi::fill_boundaries;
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
    let solver = Solver2D::new(grid.clone(), McsStepper::new(100));
    let solution = solver.solve(&AffineHeat2D, 0.1).expect("solve");
    for (i, &x) in grid.x().points().iter().enumerate() {
        for (j, &y) in grid.y().points().iter().enumerate() {
            let expected = 1.0 + x + 2.0 * y;
            let actual = solution.values[i * grid.ny() + j];
            assert!(
                (actual - expected).abs() < 1e-9,
                "x={x}, y={y}, actual={actual}, expected={expected}"
            );
        }
    }
}

#[test]
fn boundary_corners_use_current_adjacent_edges() {
    let gx = Grid1D::from_points(vec![0.0, 0.1, 0.4, 0.65, 1.0]).expect("x grid");
    let gy = Grid1D::from_points(vec![0.0, 0.2, 0.5, 0.8, 1.0]).expect("y grid");
    let grid = Grid2D::new(gx, gy);
    let mut full = vec![f64::NAN; grid.total()];
    let mut interior = Vec::new();
    for &x in &grid.x().points()[1..grid.nx() - 1] {
        for &y in &grid.y().points()[1..grid.ny() - 1] {
            interior.push(1.0 + x + 2.0 * y);
        }
    }
    fill_boundaries(&AffineHeat2D, &grid, &mut full, &interior, 0.0);
    for (i, &x) in grid.x().points().iter().enumerate() {
        for (j, &y) in grid.y().points().iter().enumerate() {
            let value = full[i * grid.ny() + j];
            assert!(
                (value - (1.0 + x + 2.0 * y)).abs() < 1e-12,
                "stale boundary ({i},{j}): {value}"
            );
        }
    }
}
