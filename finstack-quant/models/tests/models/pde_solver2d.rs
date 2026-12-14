use finstack_quant_core::Error;
use finstack_quant_models::pde::{
    BoundaryCondition, Grid1D, Grid2D, McsStepper, PdeProblem2D, Solver2D,
};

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

    let oversized = Solver2D::new(
        Grid2D::new(gx.clone(), gy.clone()),
        McsStepper::new(64_000_000),
    );
    assert!(matches!(
        oversized.solve(&Heat2D, 1.0),
        Err(Error::Validation(_))
    ));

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
