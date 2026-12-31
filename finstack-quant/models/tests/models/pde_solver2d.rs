use finstack_quant_core::Error;
use finstack_quant_core::market_data::{term_structures::DiscountCurve, traits::Discounting};
use finstack_quant_models::pde::{
    BoundaryCondition, Grid1D, Grid2D, McsStepper, PdeProblem2D, Solver2D,
};
use finstack_quant_models::types::OptionType;

struct Source {
    at_expiry: f64,
    at_valuation: f64,
    terminal: f64,
}

impl PdeProblem2D for Source {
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
    fn source(&self, _x: f64, _y: f64, t: f64) -> f64 {
        if t == 0. {
            self.at_valuation
        } else {
            self.at_expiry
        }
    }
    fn terminal_condition(&self, _x: f64, _y: f64) -> f64 {
        self.terminal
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
        )
        .expect("valid tensor");
        let solution = Solver2D::new(grid, McsStepper::with_damping(damping, 10))
            .solve(
                &Source {
                    at_expiry: 2.,
                    at_valuation: 2.,
                    terminal: 1.,
                },
                0.5,
            )
            .expect("constant source solve");
        for &value in solution.get_values() {
            assert!(
                (value - 2.0).abs() < 1e-12,
                "source integrated to {value}, expected 2"
            );
        }
    }
}

#[test]
fn subnormal_intervals_retain_implicit_and_corrector_source_weights() {
    // The linear source falls from 2^1020 to zero. Its exact integral
    // on one or two binary64 ticks is 2^-55 or 2^-54 respectively.
    let source = Source {
        at_expiry: 0.,
        at_valuation: 1.1235582092889474e307,
        terminal: 0.,
    };
    for (ticks, reference) in [(1, 2.7755575615628914e-17), (2, 5.551115123125783e-17)] {
        let grid = Grid2D::new(
            Grid1D::uniform(0., 1., 5).expect("x"),
            Grid1D::uniform(0., 1., 5).expect("y"),
        )
        .expect("grid");
        let result = Solver2D::new(grid, McsStepper::new(1))
            .solve(&source, f64::from_bits(ticks))
            .expect("single MCS interval");
        for &value in result.get_values() {
            assert!((value - reference).abs() <= 2e-32, "{value}");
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
    let grid = Grid2D::new(gx, gy).expect("valid tensor");
    let maturity = 0.5;
    for damping in [0, 2] {
        let solution = Solver2D::new(grid.clone(), McsStepper::with_damping(damping, 20))
            .solve(&degenerate_drift(), maturity)
            .expect("degenerate-edge solve");
        // Independent samples of the affine solution at t = 0.5 in
        // x-major order. This stencil preserves an affine solution exactly.
        let expected = [
            1.6, 2.0, 2.2, 3.0, 3.6, 1.7, 2.1, 2.3, 3.1, 3.7, 2.0, 2.4, 2.6, 3.4, 4.0, 2.25, 2.65,
            2.85, 3.65, 4.25, 2.6, 3.0, 3.2, 4.0, 4.6,
        ];
        assert_eq!(solution.get_values().len(), expected.len());
        for (actual, reference) in solution.get_values().iter().zip(expected) {
            assert!(
                (actual - reference).abs() < 1e-10,
                "damping={damping}, {actual} != {reference}"
            );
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
            Grid2D::new(uniform(0.0, 6), uniform(0.1, 6)).expect("valid tensor"),
        ),
        "lower y",
    );
    // Convection out of the domain would need boundary data.
    let outward = DegenerateDrift {
        y_drift: -0.6,
        ..degenerate_drift()
    };
    rejected(
        solve(
            &outward,
            Grid2D::new(uniform(0.0, 6), uniform(0.0, 6)).expect("valid tensor"),
        ),
        "lower y",
    );
    // Only the lower y-edge is solved.
    let x_edge = DegenerateDrift {
        x_lower: BoundaryCondition::Degenerate,
        ..degenerate_drift()
    };
    rejected(
        solve(
            &x_edge,
            Grid2D::new(uniform(0.0, 6), uniform(0.0, 6)).expect("valid tensor"),
        ),
        "lower x",
    );
    // The one-sided difference needs three nodes above the edge.
    rejected(
        solve(
            &degenerate_drift(),
            Grid2D::new(uniform(0.0, 6), uniform(0.0, 3)).expect("valid tensor"),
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
    let grid = Grid2D::new(gx, gy).expect("valid tensor");

    let solver = Solver2D::new(grid, McsStepper::new(200));

    let solution = solver
        .solve(&Heat2D, t_mat)
        .expect("pure-diffusion 2D heat solve is stable");
    let exact = 0.6065306597126334; // exp(-2T) for the (1,1) heat mode
    let computed = solution
        .interpolate(pi / 2.0, pi / 2.0)
        .expect("within domain");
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
    let solver = Solver2D::new(
        Grid2D::new(gx, gy).expect("valid tensor"),
        McsStepper::new(100),
    );

    let solution = solver
        .solve(&ConvectionDominated2D, 0.25)
        .expect("convection-dominated solve must succeed via upwinding");
    // Terminal condition sin(x)·sin(y) ∈ [0, 1] on this domain with
    // zero Dirichlet boundaries and zero reaction: the solution must
    // stay finite and produce no new extrema.
    for &v in solution.get_values() {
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

    let solver = Solver2D::new(
        Grid2D::new(gx.clone(), gy.clone()).expect("valid tensor"),
        McsStepper::new(50),
    );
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
        Grid2D::new(gx.clone(), gy.clone()).expect("valid tensor"),
        McsStepper::new(64_000_000),
    );
    assert!(matches!(
        oversized.solve(&Heat2D, 1.0),
        Err(Error::Validation(_))
    ));

    let zero_step_solver = Solver2D::new(
        Grid2D::new(gx, gy).expect("valid tensor"),
        McsStepper::new(0),
    );
    assert!(
        matches!(
            zero_step_solver.solve(&Heat2D, 1.0),
            Err(Error::Validation(ref msg)) if msg.contains("n_steps = 0")
        ),
        "a zero-step stepper must be rejected"
    );
}

struct TimeVaryingDirichlet2D<'a> {
    curve: &'a DiscountCurve,
    homogeneous_flag: bool,
}

impl PdeProblem2D for TimeVaryingDirichlet2D<'_> {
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
        OptionType::Put.intrinsic(x, 1.0)
    }
    fn boundary_x_lower(&self, _y: f64, t: f64) -> BoundaryCondition {
        BoundaryCondition::Dirichlet(
            self.curve
                .df_between_times(t, 1.0)
                .expect("in-domain discount"),
        )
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
    let solver = Solver2D::new(
        Grid2D::new(gx, gy).expect("valid tensor"),
        McsStepper::new(20),
    );

    let curve = DiscountCurve::flat(
        "USD-OIS",
        finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 1)
            .unwrap(),
        0.05,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .unwrap();
    let cached = solver
        .solve(
            &TimeVaryingDirichlet2D {
                curve: &curve,
                homogeneous_flag: true,
            },
            1.0,
        )
        .expect("cached 2d solve");
    let uncached = solver
        .solve(
            &TimeVaryingDirichlet2D {
                curve: &curve,
                homogeneous_flag: false,
            },
            1.0,
        )
        .expect("uncached 2d solve");

    // The y-independent terminal and boundary data leave only the constant
    // y mode. A NumPy eigendecomposition of the 15-point x operator gives
    // these semidiscrete values at t=0. Allow 2e-4 absolute for the 20-step
    // second-order time integration, retaining roundoff-only cache parity.
    let expected = [
        0.9512294245007141,
        0.8085353870576338,
        0.6706074621512651,
        0.5344526332155921,
        0.39972447060733657,
        0.2692969278582369,
        0.15229932629628054,
        0.06566430342954664,
        0.02143159623712345,
        0.0054655431333802485,
        0.0011283668015686888,
        0.00019435444270134505,
        2.8607870155667768e-05,
        3.6244822794513093e-06,
        0.0,
    ];
    for solution in [&cached, &uncached] {
        assert_eq!(solution.get_values().len(), 165);
        for (line, reference) in solution
            .get_values()
            .as_chunks::<11>()
            .0
            .iter()
            .zip(expected)
        {
            for &value in line {
                assert!((value - reference).abs() < 2e-4, "{value} vs {reference}");
            }
        }
    }

    for (a, b) in cached.get_values().iter().zip(uncached.get_values().iter()) {
        assert!((a - b).abs() < 1e-14, "cached {a} != uncached {b}");
    }
}
