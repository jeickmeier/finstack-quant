//! Top-level 2D PDE solver.
//!
//! Combines a [`Grid2D`] and a [`McsStepper`] to solve a backward 2D
//! PDE from terminal condition to `t = 0`.
//! Returns a [`PdeSolution2D`] with bilinear interpolation.

use super::adi::{
    AdiWorkBuffers, McsStepper, StepCache2D, StepContext2D, fill_boundaries_with_ratios,
};
use super::boundary::BoundaryCondition;
use super::grid2d::Grid2D;
use super::operator2d::{GridRatios2D, SolvedRows};
use super::problem2d::PdeProblem2D;
use finstack_quant_core::{Error, Result};

/// Reject a [`BoundaryCondition::Degenerate`] edge the ADI scheme cannot
/// impose.
///
/// It is accepted on the lower y-edge alone, for every interior x at once,
/// where the y-diffusion and the mixed coefficient vanish and the y-convection
/// does not point out of the domain. The coefficients are checked at both
/// ends of the time interval.
fn validate_degenerate_edges<P: PdeProblem2D + ?Sized>(
    problem: &P,
    grid: &Grid2D,
    maturity: f64,
) -> Result<()> {
    let degenerate = |bc| matches!(bc, BoundaryCondition::Degenerate);
    let reject = |edge, reason| {
        Err(Error::Validation(format!(
            "degenerate boundary condition rejected on the {edge} edge: {reason}"
        )))
    };
    let x_interior = &grid.x().points()[1..grid.nx() - 1];
    let y_lower = grid.y().x_min();
    let solved_edge = SolvedRows::of(problem, grid).first == 0;

    for t in [maturity, 0.0] {
        for &y in grid.y().points() {
            if degenerate(problem.boundary_x_lower(y, t)) {
                return reject("lower x", "only the lower y-edge can be solved");
            }
            if degenerate(problem.boundary_x_upper(y, t)) {
                return reject("upper x", "only the lower y-edge can be solved");
            }
        }
        for &x in x_interior {
            if degenerate(problem.boundary_y_upper(x, t)) {
                return reject("upper y", "only the lower y-edge can be solved");
            }
            if degenerate(problem.boundary_y_lower(x, t)) != solved_edge {
                return reject("lower y", "the condition must hold for every x and time");
            }
            if !solved_edge {
                continue;
            }
            if problem.diffusion_yy(x, y_lower, t) != 0.0
                || problem.mixed_diffusion(x, y_lower, t) != 0.0
            {
                return reject(
                    "lower y",
                    "the y-diffusion and mixed coefficients must vanish on the edge",
                );
            }
            let convection = problem.convection_y(x, y_lower, t);
            if convection.is_nan() || convection < 0.0 {
                return reject(
                    "lower y",
                    "the y-convection must not point out of the domain",
                );
            }
        }
    }
    if solved_edge && grid.ny() < 4 {
        return reject("lower y", "the one-sided difference needs four y-nodes");
    }
    Ok(())
}

/// Terminal state on `grid`: the full solution and its solved part.
///
/// Interior x-nodes start from the cell average of the terminal condition
/// (see [`PdeProblem2D::terminal_cell_average`]); the x-edges are sampled and
/// then overwritten by the boundary conditions.
#[cfg(test)]
pub(super) fn terminal_state<P: PdeProblem2D + ?Sized>(
    problem: &P,
    grid: &Grid2D,
    maturity: f64,
) -> (Vec<f64>, Vec<f64>) {
    let ratios = GridRatios2D::new(grid);
    terminal_state_with_ratios(problem, grid, &ratios, maturity)
}

fn terminal_state_with_ratios<P: PdeProblem2D + ?Sized>(
    problem: &P,
    grid: &Grid2D,
    ratios: &GridRatios2D,
    maturity: f64,
) -> (Vec<f64>, Vec<f64>) {
    let nx = grid.nx();
    let ny = grid.ny();
    let x_pts = grid.x().points();
    let y_pts = grid.y().points();

    let mut u_full = vec![0.0; nx * ny];
    for i in 0..nx {
        for j in 0..ny {
            u_full[i * ny + j] = if i == 0 || i == nx - 1 {
                problem.terminal_condition(x_pts[i], y_pts[j])
            } else {
                problem.terminal_cell_average(
                    x_pts[i],
                    y_pts[j],
                    0.5 * (x_pts[i - 1] + x_pts[i]),
                    0.5 * (x_pts[i] + x_pts[i + 1]),
                )
            };
        }
    }

    let rows = SolvedRows::of(problem, grid);
    let nx_int = grid.nx_interior();
    let mut u_int = vec![0.0; nx_int * rows.count];
    for ii in 0..nx_int {
        let src_start = (ii + 1) * ny + rows.first;
        u_int[ii * rows.count..(ii + 1) * rows.count]
            .copy_from_slice(&u_full[src_start..src_start + rows.count]);
    }
    fill_boundaries_with_ratios(problem, grid, ratios, &mut u_full, &u_int, maturity);
    (u_full, u_int)
}

/// Two-dimensional PDE solver using Modified Craig-Sneyd (MCS) ADI splitting.
pub struct Solver2D {
    /// Tensor-product grid.
    grid: Grid2D,
    /// ADI time-stepper.
    stepper: McsStepper,
}

impl Solver2D {
    /// Create a solver over `grid` using the given ADI `stepper`.
    ///
    /// # Arguments
    ///
    /// * `grid` - Tensor-product spatial grid for the solve
    /// * `stepper` - Modified Craig-Sneyd ADI time-stepper (see
    ///   [`McsStepper::new`] and
    ///   [`McsStepper::with_damping`])
    #[must_use]
    pub fn new(grid: Grid2D, stepper: McsStepper) -> Self {
        Self { grid, stepper }
    }

    /// Solve the 2D PDE problem and return the solution at `t = 0`.
    ///
    /// # Arguments
    ///
    /// * `problem` - Backward 2D PDE definition (diffusion, convection,
    ///   reaction, mixed term, terminal condition, and the four edge
    ///   boundaries) evaluated on this solver's grid.
    /// * `maturity` - Time horizon `T > 0` (in years) from which the
    ///   terminal condition is marched back to `t = 0`.
    ///
    /// # Errors
    ///
    /// - [`Error::Validation`] if `maturity <= 0`, the stepper has zero time
    ///   steps, a [`BoundaryCondition::Degenerate`] edge cannot be imposed, or
    ///   a step width is non-positive.
    /// - [`Error::Internal`] if a Modified Craig-Sneyd ADI tridiagonal solve
    ///   hits a degenerate pivot.
    pub fn solve<P: PdeProblem2D + ?Sized>(
        &self,
        problem: &P,
        maturity: f64,
    ) -> Result<PdeSolution2D> {
        if !maturity.is_finite() || maturity <= 0.0 {
            return Err(Error::Validation(format!(
                "PDE solve requires a strictly positive maturity, got {maturity:e}"
            )));
        }
        let n_steps = self.stepper.n_steps();
        if n_steps == 0 {
            return Err(Error::Validation(
                "PDE solve requires at least one time step, got n_steps = 0".into(),
            ));
        }

        validate_degenerate_edges(problem, &self.grid, maturity)?;

        let ratios = GridRatios2D::new(&self.grid);
        let (mut u_full, mut u_int) =
            terminal_state_with_ratios(problem, &self.grid, &ratios, maturity);

        let levels = self.stepper.time_levels(maturity);
        let mut buffers = AdiWorkBuffers::for_problem(problem, &self.grid);
        let mut cache = StepCache2D::for_solve(problem, &self.grid, &ratios, levels[0]);
        let mut ctx = StepContext2D {
            buffers: &mut buffers,
            ratios: &ratios,
            cache: Some(&mut cache),
        };

        for step in 0..n_steps {
            self.stepper.step_with_context(
                problem,
                &self.grid,
                (&mut u_full, &mut u_int),
                (levels[step], levels[step + 1]),
                step,
                &mut ctx,
            )?;
        }

        Ok(PdeSolution2D {
            grid: self.grid.clone(),
            values: u_full,
        })
    }
}

/// Solution of a 2D PDE at `t = 0`.
///
/// Contains the full solution on the tensor-product grid (including boundaries)
/// and bilinear interpolation.
#[derive(Debug, Clone)]
pub struct PdeSolution2D {
    /// Tensor-product grid.
    pub grid: Grid2D,
    /// Solution values at `t = 0` in row-major layout (`nx * ny`).
    pub values: Vec<f64>,
}

impl PdeSolution2D {
    /// Bilinear interpolation of the solution at `(x, y)`.
    pub fn interpolate(&self, x: f64, y: f64) -> f64 {
        self.grid.interpolate(&self.values, x, y)
    }
}

#[cfg(test)]
mod tests {
    use super::super::adi::fill_boundaries;
    use super::super::boundary::BoundaryCondition;
    use super::super::grid::Grid1D;
    use super::super::problem2d::PdeProblem2D;
    use super::*;

    struct ConstantSource;

    impl PdeProblem2D for ConstantSource {
        fn diffusion_xx(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            0.0
        }
        fn diffusion_yy(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            0.0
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
        fn source(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            2.0
        }
        fn terminal_condition(&self, _x: f64, _y: f64) -> f64 {
            1.0
        }
        fn boundary_x_lower(&self, _y: f64, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Neumann(0.0)
        }
        fn boundary_x_upper(&self, _y: f64, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Neumann(0.0)
        }
        fn boundary_y_lower(&self, _x: f64, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Neumann(0.0)
        }
        fn boundary_y_upper(&self, _x: f64, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Neumann(0.0)
        }
    }

    #[test]
    fn source_is_integrated_once_by_mcs_and_implicit_start() {
        for damping in [0, 2] {
            let grid = Grid2D::new(
                Grid1D::uniform(0.0, 1.0, 5).expect("x grid"),
                Grid1D::uniform(0.0, 1.0, 5).expect("y grid"),
            );
            let solution = Solver2D::new(grid, McsStepper::with_damping(damping, 10))
                .solve(&ConstantSource, 0.5)
                .expect("constant source solve");
            for value in solution.values {
                assert!(
                    (value - 2.0).abs() < 1e-12,
                    "source integrated to {value}, expected 2"
                );
            }
        }
    }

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

    /// `du/dt = a·y·d²u/dy² + b·du/dy` on `y >= 0`, with the equation itself
    /// as the condition at `y = 0`. The surface `1 + x + 2y` stays affine and
    /// rises by `2b` per unit time.
    struct DegenerateDrift {
        y_diffusion: f64,
        y_drift: f64,
        x_lower: BoundaryCondition,
    }

    impl PdeProblem2D for DegenerateDrift {
        fn diffusion_xx(&self, _x: f64, y: f64, _t: f64) -> f64 {
            y
        }
        fn diffusion_yy(&self, _x: f64, y: f64, _t: f64) -> f64 {
            self.y_diffusion * y
        }
        fn mixed_diffusion(&self, _x: f64, y: f64, _t: f64) -> f64 {
            0.5 * y
        }
        fn convection_x(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            0.0
        }
        fn convection_y(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            self.y_drift
        }
        fn reaction(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            0.0
        }
        fn terminal_condition(&self, x: f64, y: f64) -> f64 {
            1.0 + x + 2.0 * y
        }
        fn boundary_x_lower(&self, _y: f64, _t: f64) -> BoundaryCondition {
            self.x_lower
        }
        fn boundary_x_upper(&self, _y: f64, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Linear
        }
        fn boundary_y_lower(&self, _x: f64, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Degenerate
        }
        fn boundary_y_upper(&self, _x: f64, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Linear
        }
    }

    fn degenerate_drift() -> DegenerateDrift {
        DegenerateDrift {
            y_diffusion: 0.8,
            y_drift: 0.6,
            x_lower: BoundaryCondition::Linear,
        }
    }

    #[test]
    fn degenerate_lower_edge_is_solved_with_the_interior() {
        let gx = Grid1D::from_points(vec![0.0, 0.1, 0.4, 0.65, 1.0]).expect("x grid");
        let gy = Grid1D::from_points(vec![0.0, 0.2, 0.3, 0.7, 1.0]).expect("y grid");
        let grid = Grid2D::new(gx, gy);
        let maturity = 0.5;
        for damping in [0, 2] {
            let solution = Solver2D::new(grid.clone(), McsStepper::with_damping(damping, 20))
                .solve(&degenerate_drift(), maturity)
                .expect("degenerate-edge solve");
            for (i, &x) in grid.x().points().iter().enumerate() {
                for (j, &y) in grid.y().points().iter().enumerate() {
                    let expected = 1.0 + x + 2.0 * y + 2.0 * 0.6 * maturity;
                    let actual = solution.values[i * grid.ny() + j];
                    assert!(
                        (actual - expected).abs() < 1e-10,
                        "damping={damping}, x={x}, y={y}: {actual} != {expected}"
                    );
                }
            }
        }
    }

    #[test]
    fn degenerate_edge_is_rejected_where_it_cannot_be_imposed() {
        let uniform = |lo: f64, n| Grid1D::uniform(lo, lo + 1.0, n).expect("grid");
        let solve = |problem: &DegenerateDrift, grid: Grid2D| {
            Solver2D::new(grid, McsStepper::new(4))
                .solve(problem, 0.5)
                .map(|_| ())
        };
        let rejected = |result, expected_edge| {
            let expected_phrase = format!("rejected on the {expected_edge} edge:");
            assert!(
                matches!(result, Err(Error::Validation(ref msg)) if msg.contains(&expected_phrase)),
                "expected a rejection on the {expected_edge} edge, got {result:?}"
            );
        };

        // Diffusion does not vanish on an edge away from y = 0.
        rejected(
            solve(
                &degenerate_drift(),
                Grid2D::new(uniform(0.0, 6), uniform(0.1, 6)),
            ),
            "lower y",
        );
        // Convection out of the domain would need boundary data.
        let outward = DegenerateDrift {
            y_drift: -0.6,
            ..degenerate_drift()
        };
        rejected(
            solve(&outward, Grid2D::new(uniform(0.0, 6), uniform(0.0, 6))),
            "lower y",
        );
        // Only the lower y-edge is solved.
        let x_edge = DegenerateDrift {
            x_lower: BoundaryCondition::Degenerate,
            ..degenerate_drift()
        };
        rejected(
            solve(&x_edge, Grid2D::new(uniform(0.0, 6), uniform(0.0, 6))),
            "lower x",
        );
        // The one-sided difference needs three nodes above the edge.
        rejected(
            solve(
                &degenerate_drift(),
                Grid2D::new(uniform(0.0, 6), uniform(0.0, 3)),
            ),
            "lower y",
        );
    }

    /// 2D heat equation on [0,pi]^2 with Dirichlet BCs.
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
    fn solver2d_heat_equation() {
        let pi = std::f64::consts::PI;
        let t_mat = 0.25;

        let gx = Grid1D::uniform(0.0, pi, 41).expect("valid");
        let gy = Grid1D::uniform(0.0, pi, 41).expect("valid");
        let grid = Grid2D::new(gx, gy);

        let solver = Solver2D::new(grid, McsStepper::new(200));

        let solution = solver
            .solve(&Heat2D, t_mat)
            .expect("pure-diffusion 2D heat solve is stable");
        let exact = (-2.0 * t_mat).exp();
        let computed = solution.interpolate(pi / 2.0, pi / 2.0);
        let error = (computed - exact).abs();
        assert!(
            error < 0.01,
            "Solver2D heat error = {error:.6e}, exact={exact:.6}, computed={computed:.6}"
        );
    }

    /// A strongly convection-dominated 2D problem (small diffusion, large
    /// convection) — used to exercise the MCS Péclet stability guard.
    struct ConvectionDominated2D;

    impl PdeProblem2D for ConvectionDominated2D {
        fn diffusion_xx(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            0.01
        }
        fn diffusion_yy(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            0.01
        }
        fn mixed_diffusion(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            0.0
        }
        fn convection_x(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            5.0
        }
        fn convection_y(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            5.0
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

    /// [P6-1, revised] A convection-dominated 2D solve must now SUCCEED via
    /// the per-node upwind switch in the operator assembly (the former
    /// global `PecletViolation` rejection was removed) and stay finite —
    /// the monotone upwind stencil keeps `theta = 1/3` MCS inside its
    /// stable envelope for any convection strength.
    #[test]
    fn solver2d_solves_convection_dominated_grid_via_upwinding() {
        let pi = std::f64::consts::PI;
        let gx = Grid1D::uniform(0.0, pi, 41).expect("valid grid");
        let gy = Grid1D::uniform(0.0, pi, 41).expect("valid grid");
        let solver = Solver2D::new(Grid2D::new(gx, gy), McsStepper::new(100));

        let solution = solver
            .solve(&ConvectionDominated2D, 0.25)
            .expect("convection-dominated solve must succeed via upwinding");
        // Terminal condition sin(x)·sin(y) ∈ [0, 1] on this domain with
        // zero Dirichlet boundaries and zero reaction: the solution must
        // stay finite and produce no new extrema.
        for &v in &solution.values {
            assert!(v.is_finite(), "upwinded 2D solution must stay finite");
            assert!(
                (-1e-6..=1.0 + 1e-6).contains(&v),
                "monotone scheme must not create new extrema, got {v}"
            );
        }
    }

    /// [P6-6] `Solver2D::solve` must reject a non-positive maturity and a
    /// zero-step stepper instead of returning a degenerate "solution".
    #[test]
    fn solver2d_solve_rejects_invalid_maturity_and_zero_steps() {
        let pi = std::f64::consts::PI;
        let gx = Grid1D::uniform(0.0, pi, 21).expect("valid grid");
        let gy = Grid1D::uniform(0.0, pi, 21).expect("valid grid");

        let solver = Solver2D::new(Grid2D::new(gx.clone(), gy.clone()), McsStepper::new(50));
        assert!(
            matches!(
                solver.solve(&Heat2D, 0.0),
                Err(Error::Validation(ref msg)) if msg.contains("strictly positive maturity")
            ),
            "maturity = 0 must be rejected"
        );
        assert!(
            matches!(
                solver.solve(&Heat2D, -1.0),
                Err(Error::Validation(ref msg)) if msg.contains("strictly positive maturity")
            ),
            "negative maturity must be rejected"
        );

        let zero_step_solver = Solver2D::new(Grid2D::new(gx, gy), McsStepper::new(0));
        assert!(
            matches!(
                zero_step_solver.solve(&Heat2D, 1.0),
                Err(Error::Validation(ref msg)) if msg.contains("n_steps = 0")
            ),
            "a zero-step stepper must be rejected"
        );
    }

    struct TimeVaryingDirichlet2D {
        homogeneous_flag: bool,
    }

    impl PdeProblem2D for TimeVaryingDirichlet2D {
        fn diffusion_xx(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            0.02
        }
        fn diffusion_yy(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            0.02
        }
        fn mixed_diffusion(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            0.005
        }
        fn convection_x(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            0.01
        }
        fn convection_y(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            0.01
        }
        fn reaction(&self, _x: f64, _y: f64, _t: f64) -> f64 {
            -0.05
        }
        fn terminal_condition(&self, x: f64, _y: f64) -> f64 {
            (1.0 - x).max(0.0)
        }
        fn boundary_x_lower(&self, _y: f64, t: f64) -> BoundaryCondition {
            BoundaryCondition::Dirichlet((-0.05 * (1.0 - t)).exp())
        }
        fn boundary_x_upper(&self, _y: f64, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Dirichlet(0.0)
        }
        fn boundary_y_lower(&self, _x: f64, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Linear
        }
        fn boundary_y_upper(&self, _x: f64, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Linear
        }
        fn is_time_homogeneous(&self) -> bool {
            self.homogeneous_flag
        }
    }

    #[test]
    fn time_homogeneous_cache_refreshes_time_varying_boundaries_2d() {
        let gx = Grid1D::uniform(0.0, 2.0, 15).expect("valid x-grid");
        let gy = Grid1D::uniform(0.0, 1.0, 11).expect("valid y-grid");
        let solver = Solver2D::new(Grid2D::new(gx, gy), McsStepper::new(20));

        let cached = solver
            .solve(
                &TimeVaryingDirichlet2D {
                    homogeneous_flag: true,
                },
                1.0,
            )
            .expect("cached 2d solve");
        let uncached = solver
            .solve(
                &TimeVaryingDirichlet2D {
                    homogeneous_flag: false,
                },
                1.0,
            )
            .expect("uncached 2d solve");

        for (a, b) in cached.values.iter().zip(uncached.values.iter()) {
            assert!((a - b).abs() < 1e-14, "cached {a} != uncached {b}");
        }
    }
}
