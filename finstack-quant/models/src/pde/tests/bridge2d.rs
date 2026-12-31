use super::super::adi::McsStepper;
use super::super::grid::Grid1D;
use super::super::grid2d::Grid2D;
use super::super::solver2d::Solver2D;
use super::*;

// Unit spot premiums from QuantLib 1.43 AnalyticHestonEngine (1e-12
// integration, Actual/360 with exact whole and half years). Allow for
// resolution-dependent discretization error on the specified grids.
const LOG_SPOT: f64 = 4.605_170_185_988_092;

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn heston_pde_vs_fourier_atm() {
    let strike = 100.0;
    let maturity = 1.0;
    let r = 0.05;
    let q = 0.02;
    let kappa = 2.0;
    let theta_v = 0.04; // 20% vol long-run
    let vol_of_vol = 0.3;
    let rho = -0.7;
    let v0 = 0.04;

    let exact = 9.059_506_894_704_409;

    let pde = HestonPde::new(
        crate::volatility::heston::HestonParams::new(v0, kappa, theta_v, vol_of_vol, rho)
            .expect("valid Heston parameters"),
        r,
        q,
        strike,
        true,
    )
    .expect("valid model");

    // Grid: log-spot concentrated near ln(strike), variance from 0 to 1.0
    let x_min = 1.609_437_912_434_100_3;
    let x_max = 6.907_755_278_982_137;
    let v_min = 0.0;
    let v_max = 1.5;

    let gx = Grid1D::sinh_concentrated(x_min, x_max, 201, LOG_SPOT, 0.1).expect("valid x-grid");
    let gy = Grid1D::sinh_concentrated(v_min, v_max, 81, theta_v, 0.15).expect("valid v-grid");
    let grid = Grid2D::new(gx, gy).expect("valid tensor");

    let solver = Solver2D::new(grid, McsStepper::with_damping(4, 400));

    let solution = solver
        .solve(&pde, maturity)
        .expect("Heston ATM grid is within the MCS stability regime");
    let computed = solution.interpolate(LOG_SPOT, v0).expect("within domain");

    let rel_error = (computed - exact).abs() / exact;
    assert!(
        rel_error < 0.02,
        "Heston PDE vs Fourier: computed={computed:.6}, exact={exact:.6}, rel_err={rel_error:.4e}"
    );
}

/// Fast, default-running Fourier anchor.
///
/// The full-resolution Fourier convergence tests are `#[ignore]`d as
/// slow, and a put-call parity check alone would be insensitive to
/// the mixed-derivative (correlation) term and the variance dynamics —
/// `C − P` satisfies a driftless linear PDE regardless. Without this
/// anchor, a wrong-signed `ρσ_v·v·S` cross term would pass the default
/// suite. The OTM strike is the discriminating one: at K=120 with
/// ρ=−0.7 the smile skew moves the price by far more than the coarse
/// tolerance, while at ATM the ρ-sensitivity is smallest.
#[test]
fn heston_pde_vs_fourier_coarse_anchor() {
    let maturity = 1.0;
    let r = 0.05;
    let q = 0.02;
    let kappa = 2.0;
    let theta_v = 0.04;
    let vol_of_vol = 0.3;
    let rho = -0.7;
    let v0 = 0.04;

    let x_min = 1.609_437_912_434_100_3;
    let x_max = 6.907_755_278_982_137;
    let v_min = 0.0;
    let v_max = 1.5;

    for (strike, log_strike, exact) in [
        (100.0, LOG_SPOT, 9.059_506_894_704_409),
        (120.0, 4.787_491_742_782_046, 1.801_625_189_934_198_2),
    ] {
        let pde = HestonPde::new(
            crate::volatility::heston::HestonParams::new(v0, kappa, theta_v, vol_of_vol, rho)
                .expect("valid Heston parameters"),
            r,
            q,
            strike,
            true,
        )
        .expect("valid model");

        let gx =
            Grid1D::sinh_concentrated(x_min, x_max, 141, log_strike, 0.1).expect("valid x-grid");
        let gy = Grid1D::sinh_concentrated(v_min, v_max, 61, theta_v, 0.15).expect("valid v-grid");
        let grid = Grid2D::new(gx, gy).expect("valid tensor");

        let solver = Solver2D::new(grid, McsStepper::with_damping(4, 150));

        let solution = solver
            .solve(&pde, maturity)
            .expect("Heston coarse grid is within the MCS stability regime");
        let computed = solution.interpolate(LOG_SPOT, v0).expect("within domain");

        let rel_error = (computed - exact).abs() / exact;
        assert!(
            rel_error < 0.025,
            "Heston PDE coarse anchor K={strike}: computed={computed:.6}, \
             exact={exact:.6}, rel_err={rel_error:.4e}"
        );
    }
}

/// A strong-mean-reversion Heston configuration (κ=10) drives the cell
/// Péclet number in the variance direction well above the old
/// `MCS_PECLET_MAX = 4` ceiling near the `v`-floor. The solver must
/// handle it via the per-node upwind switch (first-order, monotone in
/// convection-dominated cells) rather than rejecting the solve outright
/// — and the price must still track the Fourier reference.
#[test]
fn heston_pde_high_kappa_solves_via_upwinding() {
    let strike = 100.0;
    let maturity = 1.0;
    let r = 0.05;
    let q = 0.02;
    let kappa = 10.0;
    let theta_v = 0.04;
    let vol_of_vol = 0.3;
    let rho = -0.7;
    let v0 = 0.04;

    let exact = 9.219_056_519_024_148;

    let pde = HestonPde::new(
        crate::volatility::heston::HestonParams::new(v0, kappa, theta_v, vol_of_vol, rho)
            .expect("valid Heston parameters"),
        r,
        q,
        strike,
        true,
    )
    .expect("valid model");

    let x_min = 1.609_437_912_434_100_3;
    let x_max = 6.907_755_278_982_137;
    let gx = Grid1D::sinh_concentrated(x_min, x_max, 141, LOG_SPOT, 0.1).expect("valid x-grid");
    let gy = Grid1D::sinh_concentrated(0.0, 1.5, 61, theta_v, 0.15).expect("valid v-grid");
    let grid = Grid2D::new(gx, gy).expect("valid tensor");

    let solver = Solver2D::new(grid, McsStepper::with_damping(4, 150));

    let solution = solver
        .solve(&pde, maturity)
        .expect("high-kappa Heston must solve via upwinding, not PecletViolation");
    let computed = solution.interpolate(LOG_SPOT, v0).expect("within domain");

    let rel_error = (computed - exact).abs() / exact;
    assert!(
        rel_error < 0.025,
        "high-kappa Heston vs Fourier: computed={computed:.6}, exact={exact:.6}, \
         rel_err={rel_error:.4e}"
    );
}

/// Near the attainable zero-variance boundary, spatial refinement is
/// material even when the ADI time scheme is stable. This tests convergence
/// against Fourier, not a claim that the coarse production mesh delivers
/// a tight price tolerance in this difficult Feller-violating regime.
///
/// Both directions are refined together: with the zero-variance edge
/// solved, the variance error no longer dominates a fixed log-spot grid.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn heston_pde_feller_violation_converges_with_spatial_refinement() {
    let problem = HestonPde::new(
        crate::volatility::heston::HestonParams::new(0.04, 0.1, 0.04, 1.0, -0.7)
            .expect("valid Heston parameters"),
        0.03,
        0.0,
        100.0,
        true,
    )
    .expect("valid model");
    let exact = 6.491_350_207_690_585;
    let mut errors = Vec::new();
    for (spot_nodes, variance_nodes) in [(201, 41), (401, 81), (801, 161)] {
        let x_grid = Grid1D::sinh_concentrated(
            1.609_437_912_434_100_3,
            6.907_755_278_982_137,
            spot_nodes,
            LOG_SPOT,
            0.1,
        )
        .expect("log-spot grid");
        let v_grid =
            Grid1D::sinh_concentrated(0.0, 1.5, variance_nodes, 0.04, 0.15).expect("variance grid");
        let solution = Solver2D::new(
            Grid2D::new(x_grid, v_grid).expect("valid tensor"),
            McsStepper::with_damping(4, 400),
        )
        .solve(&problem, 1.0)
        .expect("Feller-violating solve");
        let value = solution.interpolate(LOG_SPOT, 0.04).expect("within domain");
        assert!(
            value.is_finite() && value >= 0.0,
            "invalid Heston value {value}"
        );
        errors.push((value - exact).abs());
    }
    assert!(
        errors.windows(2).all(|pair| pair[1] < pair[0]),
        "Fourier errors {errors:?}"
    );
    assert!(
        errors[2] < 0.5 * errors[0],
        "spatial refinement did not reduce error: {errors:?}"
    );
}

#[test]
fn heston_pde_call_and_put_against_quantlib() {
    let strike = 105.0;
    let maturity = 0.5;
    let r = 0.03;
    let q = 0.01;
    let kappa = 1.5;
    let theta_v = 0.04;
    let vol_of_vol = 0.4;
    let rho = -0.5;
    let v0 = 0.06;

    let x_min = std::f64::consts::LN_10;
    let x_max = 6.214_608_098_422_191;
    let v_min = 0.0;
    let v_max = 1.0;

    let gx = Grid1D::sinh_concentrated(x_min, x_max, 121, LOG_SPOT, 0.1).expect("valid x-grid");
    let gy = Grid1D::sinh_concentrated(v_min, v_max, 51, theta_v, 0.2).expect("valid v-grid");

    let pde_call = HestonPde::new(
        crate::volatility::heston::HestonParams::new(v0, kappa, theta_v, vol_of_vol, rho)
            .expect("valid Heston parameters"),
        r,
        q,
        strike,
        true,
    )
    .expect("valid model");
    let grid_call = Grid2D::new(gx.clone(), gy.clone()).expect("valid tensor");
    let solver_call = Solver2D::new(grid_call, McsStepper::new(200));
    let sol_call = solver_call
        .solve(&pde_call, maturity)
        .expect("Heston call grid is within the MCS stability regime");
    let call_price = sol_call.interpolate(LOG_SPOT, v0).expect("within domain");

    let pde_put = HestonPde::new(
        crate::volatility::heston::HestonParams::new(v0, kappa, theta_v, vol_of_vol, rho)
            .expect("valid Heston parameters"),
        r,
        q,
        strike,
        false,
    )
    .expect("valid model");
    let grid_put = Grid2D::new(gx, gy).expect("valid tensor");
    let solver_put = Solver2D::new(grid_put, McsStepper::new(200));
    let sol_put = solver_put
        .solve(&pde_put, maturity)
        .expect("Heston put grid is within the MCS stability regime");
    let put_price = sol_put.interpolate(LOG_SPOT, v0).expect("within domain");

    // Two independently priced legs catch offsetting price errors.
    assert!((call_price - 4.374_529_626_185_013).abs() < 0.087);
    assert!((put_price - 8.310_035_365_238_363).abs() < 0.166);
}

/// Strong negative correlation on a fixed spatial grid with successive
/// time refinements. Every price goes through the supported MCS solver.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn heston_pde_mcs_negative_correlation() {
    let strike = 100.0;
    let maturity = 1.0;
    let r = 0.03;
    let q = 0.0;
    let kappa = 1.5;
    let theta_v = 0.04;
    let vol_of_vol = 0.3;
    let rho = -0.9; // strong negative correlation
    let v0 = 0.04;

    let exact = 9.187_679_416_343_453;

    let pde = HestonPde::new(
        crate::volatility::heston::HestonParams::new(v0, kappa, theta_v, vol_of_vol, rho)
            .expect("valid Heston parameters"),
        r,
        q,
        strike,
        true,
    )
    .expect("valid model");

    // Use one spatial grid throughout. Differences between time
    // refinements then isolate temporal error from the spatial bias.
    let x_min = 1.609_437_912_434_100_3;
    let x_max = 6.907_755_278_982_137;
    let v_min = 0.0;
    let v_max = 1.5;
    let gx = Grid1D::sinh_concentrated(x_min, x_max, 201, LOG_SPOT, 0.1).expect("valid x-grid");
    let gy = Grid1D::sinh_concentrated(v_min, v_max, 81, theta_v, 0.15).expect("valid v-grid");
    let grid = Grid2D::new(gx, gy).expect("valid tensor");

    let [mcs_coarse, mcs_price, mcs_fine] = [100, 200, 400].map(|steps| {
        Solver2D::new(grid.clone(), McsStepper::with_damping(4, steps))
            .solve(&pde, maturity)
            .expect("negative correlation")
            .interpolate(LOG_SPOT, v0)
            .expect("within domain")
    });
    for price in [mcs_coarse, mcs_price, mcs_fine] {
        assert!(
            (price - exact).abs() / exact < 1e-3,
            "MCS refinement violated the existing Fourier pricing bound: {price}"
        );
    }
    let coarse_difference = (mcs_coarse - mcs_price).abs();
    let fine_difference = (mcs_price - mcs_fine).abs();
    let refinement_ratio = coarse_difference / fine_difference;
    assert!(
        (3.5..4.5).contains(&refinement_ratio),
        "expected second-order MCS time convergence: prices=\
         [{mcs_coarse}, {mcs_price}, {mcs_fine}], ratio={refinement_ratio}"
    );
}

/// Modified Craig-Sneyd ADI at strong *positive* correlation (rho = +0.9),
/// validated against the Heston Fourier closed form.
///
/// Companion to [`heston_pde_mcs_negative_correlation`], which uses
/// rho = -0.9. The mixed-derivative term `rho * vol_of_vol * v` flips sign
/// with rho, so the cross-derivative stencil contributes with the opposite
/// sign here. Pinning MCS against the independent Fourier reference at
/// rho = +0.9 is cheap insurance against a sign-of-rho cross-stencil bug
/// that a single-sign test would miss.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn heston_pde_mcs_positive_correlation() {
    let strike = 100.0;
    let maturity = 1.0;
    let r = 0.03;
    let q = 0.0;
    let kappa = 1.5;
    let theta_v = 0.04;
    let vol_of_vol = 0.3;
    let rho = 0.9; // strong positive correlation
    let v0 = 0.04;

    let exact = 8.998_545_113_487_124;

    let pde = HestonPde::new(
        crate::volatility::heston::HestonParams::new(v0, kappa, theta_v, vol_of_vol, rho)
            .expect("valid Heston parameters"),
        r,
        q,
        strike,
        true,
    )
    .expect("valid model");

    let x_min = 1.609_437_912_434_100_3;
    let x_max = 6.907_755_278_982_137;
    let v_min = 0.0;
    let v_max = 1.5;
    let gx = Grid1D::sinh_concentrated(x_min, x_max, 201, LOG_SPOT, 0.1).expect("valid x-grid");
    let gy = Grid1D::sinh_concentrated(v_min, v_max, 81, theta_v, 0.15).expect("valid v-grid");

    let mcs_price = Solver2D::new(
        Grid2D::new(gx, gy).expect("valid tensor"),
        McsStepper::with_damping(4, 200),
    )
    .solve(&pde, maturity)
    .expect("positive correlation")
    .interpolate(LOG_SPOT, v0)
    .expect("within domain");

    let mcs_err = (mcs_price - exact).abs() / exact;
    assert!(
        mcs_err < 1e-3,
        "MCS vs Fourier at rho=+0.9: mcs={mcs_price:.6}, exact={exact:.6}, rel_err={mcs_err:.4e}"
    );
}

#[test]
fn heston_diffusion_is_directed_near_both_correlation_limits() {
    // Python Fraction.from_float products, rounded once toward +infinity
    // on the diagonal and toward zero on the signed cross coefficient.
    for (rho, mixed) in [
        (0.9999999999999999, 0.011999999999999997),
        (-0.9999999999999999, -0.011999999999999997),
    ] {
        let params = crate::volatility::heston::HestonParams::new(0., 2., 0.04, 0.3, rho).unwrap();
        let pde = HestonPde::new(params, -0.01, 0.02, 100., true).unwrap();
        assert_eq!(pde.diffusion_xx(0., 0.04, 0.), 0.02);
        assert_eq!(pde.diffusion_yy(0., 0.04, 0.), 0.0018);
        assert_eq!(pde.mixed_diffusion(0., 0.04, 0.), mixed);
        assert_eq!(pde.mixed_diffusion(0., 0., 0.), 0.);
        assert_eq!(pde.convection_y(0., 0., 0.), 0.08);
    }
}
