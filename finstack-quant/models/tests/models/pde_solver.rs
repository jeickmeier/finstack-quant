use finstack_quant_core::Error;
use finstack_quant_models::pde::{
    BlackScholesPde, BoundaryCondition, Grid1D, PdeProblem1D, Solver1D,
};

/// Exact bit patterns of European Black-Scholes solves, captured before
/// the `TimeStepper` trait was replaced by the concrete `ThetaStepper`.
/// macOS and the Linux libm on GitHub Actions each have one pattern.
/// Early exercise left the pin when American solves moved to BDF2 with an
/// implicit penalty; `american_put_converges_at_second_order` checks them
/// against a converged reference instead.
#[rustfmt::skip]
const STEPPER_PIN: &[u64] = &[
    0x3ff6366c68d18b32, 0x40214f8aac72c01d, 0x403b59e51713de88,
    0x3ff6368a75152363, 0x40214f6d22c78c23, 0x403b59e36da8294e,
    0x3ff6364e6aeb48be, 0x40214fa833a2fb3e, 0x403b59e6c14e546a,
    0x3ff63c7044a0ef64, 0x402149d7a22afdd8, 0x403b599778831b07,
    0x4032dfb90db5bc62, 0x401aed9809ee3a5c, 0x3ff2a510a996730b,
    0x4032dfbc0823a8f8, 0x401aed60e80f2e7f, 0x3ff2a5038ed17b84,
    0x4032dfb6142da772, 0x401aedcf26d76b42, 0x3ff2a51dd148423a,
    0x4032e04f34f7e9a7, 0x401ae2f32d9ff928, 0x3ff2a2cb7e7d85fb,
];

/// Linux libm (GitHub Actions) twin of `STEPPER_PIN`.
#[rustfmt::skip]
const LINUX_STEPPER_PIN: &[u64] = &[
    0x3ff6366c68d18b48, 0x40214f8aac72c029, 0x403b59e51713de90,
    0x3ff6368a75152376, 0x40214f6d22c78c2d, 0x403b59e36da82955,
    0x3ff6364e6aeb48d6, 0x40214fa833a2fb48, 0x403b59e6c14e5470,
    0x3ff63c7044a0ef75, 0x402149d7a22afdd6, 0x403b599778831b14,
    0x4032dfb90db5bc8c, 0x401aed9809ee3a7e, 0x3ff2a510a9967317,
    0x4032dfbc0823a91f, 0x401aed60e80f2ea6, 0x3ff2a5038ed17b91,
    0x4032dfb6142da79b, 0x401aedcf26d76b66, 0x3ff2a51dd1484248,
    0x4032e04f34f7e9de, 0x401ae2f32d9ff954, 0x3ff2a2cb7e7d8604,
];

fn stepper_pin_values() -> Vec<u64> {
    let maturity = 1.0;
    let n_time = 100;
    let grid = Grid1D::sinh_concentrated(3.912023005428146, 5.298317366548036, 101, 0.0, 0.15)
        .expect("valid grid");
    let mut out = Vec::new();
    // QuantLib 1.43 BlackCalculator at S=80, 100 and 125. The exact
    // replay pins below separately cover reproducibility across refactors.
    for (is_call, prices) in [
        (
            true,
            [1.385179684928006, 8.652528553942716, 27.345763949642336],
        ),
        (
            false,
            [18.87247945111876, 6.7309176491633105, 1.1630147061502163],
        ),
    ] {
        let pde = BlackScholesPde {
            sigma: 0.2,
            rate: 0.05,
            dividend: 0.03,
            strike: 100.0,
            is_call,
        };
        for scheme in 0..4 {
            let builder = Solver1D::builder().grid(grid.clone());
            let builder = match scheme {
                0 => builder.rannacher(2, n_time),
                1 => builder.rannacher(4, n_time),
                2 => builder.crank_nicolson(n_time),
                _ => builder.implicit(n_time),
            };
            let solution = builder
                .build()
                .expect("solver")
                .solve(&pde, maturity)
                .expect("solve");
            for (log_spot, target) in [4.382026634673881, 4.605170185988092, 4.8283137373023015]
                .into_iter()
                .zip(prices)
            {
                let price = solution.interpolate(log_spot);
                // 2.5 cents on a 100 strike covers interpolation and the
                // first-order time error of the 100-step implicit scheme.
                assert!((price - target).abs() < 0.025);
                out.push(price.to_bits());
            }
        }
    }
    out
}

#[test]
fn bermudan_rights_are_unique_exact_receiving_knots_and_expiry_belongs_to_the_payoff() {
    struct Stationary(bool);
    impl PdeProblem1D for Stationary {
        fn diffusion(&self, _: f64, _: f64) -> f64 {
            0.0
        }
        fn convection(&self, _: f64, _: f64) -> f64 {
            0.0
        }
        fn reaction(&self, _: f64, _: f64) -> f64 {
            0.0
        }
        fn terminal_condition(&self, _: f64) -> f64 {
            3.0
        }
        fn lower_boundary(&self, _: f64) -> BoundaryCondition {
            BoundaryCondition::Dirichlet(0.0)
        }
        fn upper_boundary(&self, _: f64) -> BoundaryCondition {
            BoundaryCondition::Dirichlet(0.0)
        }
        fn is_time_homogeneous(&self) -> bool {
            self.0
        }
    }
    for homogeneous in [true, false] {
        let solve = |times, obstacle| {
            Solver1D::builder()
                .grid(Grid1D::uniform(0.0, 1.0, 3).unwrap())
                .implicit(2)
                .bermudan(vec![obstacle], times)
                .build()?
                .solve(&Stationary(homogeneous), 1.0)
        };
        for rejected in [
            vec![],
            vec![1.0],
            vec![0.5, 0.5],
            vec![0.5_f64.next_up()],
            vec![0.0, -0.0],
        ] {
            assert!(solve(rejected, 5.0).is_err());
        }
        assert_eq!(solve(vec![0.5], 1.0).unwrap().values[1], 3.0);
        assert_eq!(solve(vec![0.0], 5.0).unwrap().values[1], 5.0);
    }
}

#[test]
fn stepper_bit_pin() {
    let values = stepper_pin_values();
    assert!(
        values.as_slice() == STEPPER_PIN || values.as_slice() == LINUX_STEPPER_PIN,
        "PDE stepper moved off the macOS and Linux libm pins:\n{values:#x?}"
    );
}

struct LinearBoundaryDiffusion;

impl PdeProblem1D for LinearBoundaryDiffusion {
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
        2.0 + 3.0 * x
    }
    fn lower_boundary(&self, _t: f64) -> BoundaryCondition {
        BoundaryCondition::Linear
    }
    fn upper_boundary(&self, _t: f64) -> BoundaryCondition {
        BoundaryCondition::Linear
    }
}

#[test]
fn linear_boundaries_preserve_affine_profile_on_nonuniform_grid() {
    let grid = Grid1D::from_points(vec![0.0, 0.1, 0.4, 0.65, 1.0]).expect("valid grid");
    let solver = Solver1D::builder()
        .grid(grid.clone())
        .implicit(100)
        .build()
        .expect("solver");
    let solution = solver.solve(&LinearBoundaryDiffusion, 0.1).expect("solve");
    for ((&x, &actual), expected) in grid
        .points()
        .iter()
        .zip(&solution.values)
        .zip([2.0, 2.3, 3.2, 3.95, 5.0])
    {
        assert!(
            (actual - expected).abs() < 1e-10,
            "x={x}, actual={actual}, expected={expected}"
        );
    }
}

#[test]
fn linear_boundaries_preserve_constant_with_one_interior_node() {
    let grid = Grid1D::from_points(vec![0.0, 0.3, 1.0]).expect("valid grid");
    let solver = Solver1D::builder()
        .grid(grid)
        .implicit(10)
        .build()
        .expect("solver");
    let solution = solver.solve(&LinearBoundaryDiffusion, 0.1).expect("solve");
    for actual in solution.values {
        assert!((actual - 2.9).abs() < 1e-10);
    }
}

/// Heat equation: u_t = u_xx on [0, pi]
/// Terminal: u(x, T) = sin(x)
/// Exact: u(x, t) = exp(-(T-t)) * sin(x)
struct HeatSin;

impl PdeProblem1D for HeatSin {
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
        x.sin()
    }
    fn lower_boundary(&self, _t: f64) -> BoundaryCondition {
        BoundaryCondition::Dirichlet(0.0)
    }
    fn upper_boundary(&self, _t: f64) -> BoundaryCondition {
        BoundaryCondition::Dirichlet(0.0)
    }
    fn is_time_homogeneous(&self) -> bool {
        true
    }
}

/// The 1D solver does not solve edge nodes, so a degenerate edge must be
/// rejected instead of being treated as some other condition.
#[test]
fn solver_rejects_degenerate_boundary() {
    struct DegenerateEdge;
    impl PdeProblem1D for DegenerateEdge {
        fn diffusion(&self, x: f64, _t: f64) -> f64 {
            x
        }
        fn convection(&self, _x: f64, _t: f64) -> f64 {
            1.0
        }
        fn reaction(&self, _x: f64, _t: f64) -> f64 {
            0.0
        }
        fn terminal_condition(&self, x: f64) -> f64 {
            x
        }
        fn lower_boundary(&self, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Degenerate
        }
        fn upper_boundary(&self, _t: f64) -> BoundaryCondition {
            BoundaryCondition::Linear
        }
    }
    let solver = Solver1D::builder()
        .grid(Grid1D::uniform(0.0, 1.0, 11).expect("grid"))
        .crank_nicolson(10)
        .build()
        .expect("solver");
    assert!(matches!(
        solver.solve(&DegenerateEdge, 1.0),
        Err(Error::Validation(ref msg)) if msg.contains("lower edge")
    ));
}

#[test]
fn solver_heat_equation_cn() {
    let grid = Grid1D::uniform(0.0, std::f64::consts::PI, 101).expect("valid grid");
    let solver = Solver1D::builder()
        .grid(grid)
        .crank_nicolson(200)
        .build()
        .expect("valid solver");

    let solution = solver
        .solve(&HeatSin, 0.5)
        .expect("CN solve is unconditionally stable");

    let x = std::f64::consts::FRAC_PI_2;
    let exact = 0.6065306597126334;
    let computed = solution.interpolate(x);
    let error = (computed - exact).abs();
    assert!(error < 1e-4, "CN solver error: {error:.6e}");
}

#[test]
fn solver_builder_rejects_incomplete() {
    assert!(Solver1D::builder().build().is_err());
    assert!(
        Solver1D::builder()
            .grid(Grid1D::uniform(0.0, 1.0, 5).expect("valid"))
            .build()
            .is_err()
    );
}

#[test]
fn solver_builder_rejects_invalid_exercise_payoff_shape_and_values() {
    for payoff in [vec![], vec![1.0], vec![1.0; 4]] {
        let result = Solver1D::builder()
            .grid(Grid1D::uniform(0.0, 1.0, 5).expect("grid"))
            .implicit(10)
            .american(payoff)
            .build();
        assert!(matches!(
            result,
            Err(Error::Validation(ref msg)) if msg.contains("payoff length")
        ));
    }
    let result = Solver1D::builder()
        .grid(Grid1D::uniform(0.0, 1.0, 5).expect("grid"))
        .implicit(10)
        .bermudan(vec![0.0, f64::NAN, 1.0], vec![0.5])
        .build();
    assert!(matches!(
        result,
        Err(Error::Validation(ref msg)) if msg.contains("non-finite exercise payoff")
    ));
}

/// W-08: American put with Rannacher + penalty — pricing must agree closely
/// with the fully-implicit solver.
///
/// Background: `ThetaStepper::rannacher` uses implicit steps at the start then
/// Crank-Nicolson, and the American penalty sits inside every implicit
/// solve, so the constraint holds at each new time level.  On a
/// well-resolved grid both schemes produce the same price; any residual
/// differences are below the discretisation error.  This test asserts that:
///   1. Both Rannacher and Implicit produce a finite, positive price.
///   2. The prices agree to within 0.5% (spatial discretisation dominates).
///   3. The Rannacher price is within 1% of the analytical American put
///      lower bound (intrinsic value = max(K-S, 0)).
///
/// These conditions would be violated if CN oscillations materially
/// corrupted the price.
#[test]
fn w08_rannacher_american_put_price_matches_implicit_within_discretisation_error() {
    let sigma = 0.20_f64;
    let rate = 0.05_f64;
    let strike = 100.0_f64;
    let log_spot = 4.605170185988092; // ATM, spot 100
    let maturity = 1.0_f64;
    let x_min = 3.912023005428146;
    let x_max = 5.298317366548036;
    // Fine enough grid that discretisation error < 1%
    let n_space = 101_usize;
    let n_time = 100_usize;
    let grid = Grid1D::sinh_concentrated(x_min, x_max, n_space, 0.0, 0.15).expect("valid grid");

    let pde = BlackScholesPde {
        sigma,
        rate,
        dividend: 0.0,
        strike,
        is_call: false,
    };

    let payoff: Vec<f64> = grid.points()[1..n_space - 1]
        .iter()
        .map(|&x| pde.terminal_condition(x))
        .collect();

    let rannacher_solver = Solver1D::builder()
        .grid(grid.clone())
        .rannacher(2, n_time)
        .american(payoff.clone())
        .build()
        .expect("valid rannacher solver");
    let rannacher_sol = rannacher_solver
        .solve(&pde, maturity)
        .expect("rannacher solve");
    let rannacher_price = rannacher_sol.interpolate(log_spot);

    let implicit_solver = Solver1D::builder()
        .grid(grid)
        .implicit(n_time)
        .american(payoff)
        .build()
        .expect("valid implicit solver");
    let implicit_sol = implicit_solver
        .solve(&pde, maturity)
        .expect("implicit solve");
    let implicit_price = implicit_sol.interpolate(log_spot);

    assert!(
        rannacher_price.is_finite() && rannacher_price > 0.0,
        "Rannacher price must be finite and positive, got {rannacher_price}"
    );
    assert!(
        implicit_price.is_finite() && implicit_price > 0.0,
        "Implicit price must be finite and positive, got {implicit_price}"
    );

    // QuantLib 1.43 QdFpAmericanEngine for this one-year put, checked
    // against a 2000x2000 finite-difference grid. Both schemes use the
    // same 0.5% coarse-grid budget as their pairwise comparison below.
    for price in [rannacher_price, implicit_price] {
        assert!((price / 6.0903664682123395 - 1.0).abs() < 0.005);
    }
    let intrinsic = 0.0;
    assert!(
        rannacher_price >= intrinsic - 1e-6,
        "Rannacher price {rannacher_price:.4} must be >= intrinsic {intrinsic:.4}"
    );

    let rel_diff = (rannacher_price - implicit_price).abs() / implicit_price;
    assert!(
        rel_diff < 0.005,
        "Rannacher ({rannacher_price:.4}) and Implicit ({implicit_price:.4}) prices diverge \
         by {:.2}% — exceeds 0.5% discretisation budget. \
         This may indicate CN oscillation from post-exercise kink.",
        rel_diff * 100.0
    );
}

/// [P6-6] `Solver1D::solve` must reject a non-positive maturity and a
/// zero-step stepper instead of returning a degenerate "solution".
///
/// With `n_steps = 0` the backward time march never runs, so the old code
/// would return the *terminal payoff* — undiscounted, undiffused — as the
/// price. With `maturity <= 0` the time grid is degenerate / NaN.
#[test]
fn solver_rejects_invalid_maturity_and_zero_steps() {
    let grid = Grid1D::uniform(0.0, std::f64::consts::PI, 21).expect("valid grid");

    let solver = Solver1D::builder()
        .grid(grid.clone())
        .crank_nicolson(50)
        .build()
        .expect("valid solver");
    assert!(
        matches!(
            solver.solve(&HeatSin, 0.0),
            Err(Error::Validation(ref msg)) if msg.contains("strictly positive maturity")
        ),
        "maturity = 0 must be rejected"
    );
    assert!(
        matches!(
            solver.solve(&HeatSin, -0.5),
            Err(Error::Validation(ref msg)) if msg.contains("strictly positive maturity")
        ),
        "negative maturity must be rejected"
    );

    let oversized = Solver1D::builder()
        .grid(grid.clone())
        .crank_nicolson(usize::MAX)
        .build()
        .expect("builder");
    assert!(oversized.solve(&HeatSin, 1.0).is_err());

    let graded = Solver1D::builder()
        .grid(grid.clone())
        .crank_nicolson(64_000_000)
        .american(vec![0.0; grid.n_interior()])
        .build()
        .expect("builder");
    assert!(matches!(
        graded.solve(&HeatSin, 1.0),
        Err(Error::Validation(_))
    ));

    let zero_step_solver = Solver1D::builder()
        .grid(grid)
        .crank_nicolson(0)
        .build()
        .expect("valid solver");
    assert!(
        matches!(
            zero_step_solver.solve(&HeatSin, 1.0),
            Err(Error::Validation(ref msg)) if msg.contains("n_steps = 0")
        ),
        "a zero-step stepper must be rejected"
    );
}

/// Pure diffusion with a linear profile and matching Neumann fluxes is
/// stationary: u(x, t) = 2 + 3x for all t when du/dx = 3 is imposed at
/// both edges. On a NON-uniform grid this is only preserved if the
/// operator's Neumann elimination and the boundary reconstruction impose
/// the same one-sided derivative at the same location — the previous
/// central "ghost node" elimination used `2·h_left` where the true node
/// span differs on non-uniform spacing, distorting the profile near the
/// boundary.
struct LinearNeumannDiffusion;

impl PdeProblem1D for LinearNeumannDiffusion {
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
        3.0f64.mul_add(x, 2.0)
    }
    fn lower_boundary(&self, _t: f64) -> BoundaryCondition {
        BoundaryCondition::Neumann(3.0)
    }
    fn upper_boundary(&self, _t: f64) -> BoundaryCondition {
        BoundaryCondition::Neumann(3.0)
    }
}

#[test]
fn neumann_preserves_linear_profile_on_nonuniform_grid() {
    // Sinh concentration makes the spacing genuinely non-uniform near 0.4.
    let grid = Grid1D::sinh_concentrated(0.0, 1.0, 41, 0.4, 0.1).expect("valid grid");
    let solver = Solver1D::builder()
        .grid(grid.clone())
        .crank_nicolson(50)
        .build()
        .expect("valid solver");

    let solution = solver
        .solve(&LinearNeumannDiffusion, 0.5)
        .expect("stationary Neumann problem must solve");

    // Independent affine ordinates on a uniform mesh in inverse-sinh
    // coordinates with centre 0.4 and scale 0.1.
    let profile = [
        2.0,
        2.13424331770644,
        2.25445929915435,
        2.36223020981148,
        2.4589745149127,
        2.54596554909556,
        2.62434827584772,
        2.69515435735181,
        2.75931573307481,
        2.8176768858213,
        2.87100595669479,
        2.9200048552605,
        2.96531849797816,
        3.00754329649976,
        3.04723500755397,
        3.08491604773632,
        3.12108236948135,
        3.15620998871726,
        3.19076125011913,
        3.22519091242305,
        3.25995213389531,
        3.29550243673626,
        3.33230972892184,
        3.37085846274105,
        3.41165601108735,
        3.45523934542775,
        3.50218210334411,
        3.55310213866848,
        3.60866965358646,
        3.66961601974201,
        3.73674340444595,
        3.81093532868673,
        3.89316829590673,
        3.98452464460017,
        4.08620679389684,
        4.19955306962979,
        4.32605531918763,
        4.46737854699537,
        4.62538282906335,
        4.80214779504034,
        5.0,
    ];
    assert_eq!(solution.values.len(), profile.len());
    for ((&x, &v), expected) in grid.points().iter().zip(&solution.values).zip(profile) {
        assert!(
            (v - expected).abs() < 1e-8,
            "linear profile not preserved at x={x}: got {v}, want {expected}"
        );
    }
}

struct TimeVaryingDirichlet1D {
    homogeneous_flag: bool,
}

impl PdeProblem1D for TimeVaryingDirichlet1D {
    fn diffusion(&self, _x: f64, _t: f64) -> f64 {
        0.02
    }
    fn convection(&self, _x: f64, _t: f64) -> f64 {
        0.03
    }
    fn reaction(&self, _x: f64, _t: f64) -> f64 {
        -0.05
    }
    fn terminal_condition(&self, x: f64) -> f64 {
        BlackScholesPde {
            sigma: 0.2,
            rate: 0.05,
            dividend: 0.0,
            strike: 100.0,
            is_call: false,
        }
        .terminal_condition(x)
    }
    fn lower_boundary(&self, t: f64) -> BoundaryCondition {
        // Prescribed time-varying Dirichlet data for the cache test.
        BoundaryCondition::Dirichlet(t)
    }
    fn upper_boundary(&self, _t: f64) -> BoundaryCondition {
        BoundaryCondition::Dirichlet(0.0)
    }
    fn is_time_homogeneous(&self) -> bool {
        self.homogeneous_flag
    }
}

#[test]
fn time_homogeneous_cache_refreshes_time_varying_boundaries_1d() {
    let grid = Grid1D::uniform(3.5, 5.5, 41).expect("valid grid");
    let solver = Solver1D::builder()
        .grid(grid)
        .crank_nicolson(40)
        .build()
        .expect("valid solver");

    let cached = solver
        .solve(
            &TimeVaryingDirichlet1D {
                homogeneous_flag: true,
            },
            1.0,
        )
        .expect("cached solve");
    let uncached = solver
        .solve(
            &TimeVaryingDirichlet1D {
                homogeneous_flag: false,
            },
            1.0,
        )
        .expect("uncached solve");

    // Offline NumPy dense Crank-Nicolson propagator to power 40, with
    // time and a constant appended to carry the linear boundary data.
    // Allow 1e-10 for dense versus tridiagonal floating-point roundoff.
    let profile = [
        0.0,
        12.412592316487352,
        23.079508211928278,
        31.57626485912683,
        37.75323368580409,
        41.71577612098763,
        43.75188224781125,
        44.23903883923023,
        43.56046543389819,
        42.04880284868043,
        39.96102434999889,
        37.47817740963969,
        34.71970599089242,
        31.763154881378142,
        28.6632601621765,
        25.467504707618897,
        22.22711017724478,
        19.003169238063904,
        15.867779873888766,
        12.900276749056506,
        10.179324644244307,
        7.772658096821278,
        5.727141556879007,
        4.062000613502548,
        2.7672312279625593,
        1.807556248555282,
        1.1305470609740502,
        0.6764154291216267,
        0.38690273491615845,
        0.21151070765084748,
        0.11051232471917061,
        0.055201581815697336,
        0.026373102120499058,
        0.012059285766267856,
        0.00528170419304911,
        0.002217685006069092,
        0.0008934183130624967,
        0.00034524763132211104,
        0.00012678097196895191,
        4.042199185275515e-05,
        0.0,
    ];
    assert_eq!(cached.values.len(), profile.len());
    assert_eq!(uncached.values.len(), profile.len());
    for ((a, b), target) in cached.values.iter().zip(&uncached.values).zip(profile) {
        assert!((a - target).abs() < 1e-10);
        assert!((b - target).abs() < 1e-10);
        assert!((a - b).abs() < 1e-14, "cached {a} != uncached {b}");
    }
}

/// One-year ATM American put (S = K = 100, r = 4%, q = 2%, sigma = 20%) on
/// the equity pricer's strike-concentrated grid.
fn atm_american_put(space: usize, steps: usize) -> f64 {
    let (strike, sigma, rate, dividend, maturity) = (100.0_f64, 0.2_f64, 0.04, 0.02, 1.0_f64);
    // Independently tabulated log-price domain for this one-year put.
    let ln_k = 4.605170185988092;
    let grid = Grid1D::sinh_concentrated(3.585170185988092, 5.625170185988091, space, ln_k, 0.1)
        .expect("valid grid");
    let pde = BlackScholesPde {
        sigma,
        rate,
        dividend,
        strike,
        is_call: false,
    };
    let payoff = grid.points()[1..grid.n() - 1]
        .iter()
        .map(|&x| pde.terminal_condition(x))
        .collect();
    Solver1D::builder()
        .grid(grid)
        .rannacher(4, steps)
        .american(payoff)
        .build()
        .expect("valid American solver")
        .solve(&pde, maturity)
        .expect("American solve")
        .interpolate(ln_k)
}

/// QuantLib 1.43 `QdFpAmericanEngine`, high-precision scheme, for
/// [`atm_american_put`]'s contract.
const ATM_AMERICAN_PUT_REFERENCE: f64 = 7.018037180517479;

/// The American march is second order: refining space and time together
/// cuts the error by about four. Projecting onto the payoff after each
/// Crank-Nicolson step instead was first order (error 4.7e-3 at 200 by
/// 100, halving per refinement).
#[test]
fn american_put_converges_at_second_order() {
    let errors: Vec<f64> = [(100, 50), (200, 100), (400, 200)]
        .iter()
        .map(|&(space, steps)| (atm_american_put(space, steps) - ATM_AMERICAN_PUT_REFERENCE).abs())
        .collect();
    assert!(
        errors[1] < 5e-4,
        "production-grid error {} too large",
        errors[1]
    );
    for pair in errors.windows(2) {
        let ratio = pair[0] / pair[1];
        assert!(
            ratio > 3.2,
            "error ratio {ratio} per refinement is below second order ({errors:?})"
        );
    }
}

/// A fine grid under coarse steps must still let nodes leave the exercise
/// region as the boundary moves. A fixed 1e10 penalty hid the residual's
/// sign there and priced this put at 4.0 against 7.018.
#[test]
fn american_put_is_robust_to_fine_space_and_coarse_time() {
    let error = (atm_american_put(3200, 100) - ATM_AMERICAN_PUT_REFERENCE).abs();
    assert!(error < 5e-4, "fine-space coarse-time error {error}");
}
