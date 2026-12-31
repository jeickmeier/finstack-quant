//! Benchmarks for 1D and 2D finite-difference PDE solvers.
//!
//! Covers:
//! - 1D Black-Scholes European pricing (`Solver1D` with Damped Crank-Nicolson smoothing)
//! - 1D Black-Scholes American Put pricing (`Solver1D` projected Richardson layers)
//! - 2D Heston ADI pricing (`Solver2D` with `McsStepper::with_damping`)
//! - 1D implicit Thomas step kernel (`ThetaStepper::implicit(1).step`)
//!
//! Fixtures and numerical/determinism preflights run only for selected
//! Criterion cases, outside `b.iter`.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_models::closed_form::{bs_price, heston_price};
use finstack_quant_models::pde::{
    BlackScholesPde, BoundaryCondition, Grid1D, Grid2D, HestonPde, McsStepper, PdeProblem1D,
    Solver1D, Solver2D, ThetaStepper,
};
use finstack_quant_models::trees::binomial_tree::BinomialTree;
use finstack_quant_models::types::{OptionContractParams, OptionMarketParams, OptionType};
use finstack_quant_models::volatility::heston::HestonParams;
use std::hint::black_box;

/// QuantLib 1.43 `QdFpAmericanEngine` reference for the ATM American put fixture
/// (`S = K = 100, r = 0.04, q = 0.02, sigma = 0.20, T = 1.0`).
const ATM_AMERICAN_PUT_REF: f64 = 7.018_037_180_517_479;

// QuantLib 1.43 Black and analytic Heston prices. Bounds use prepaid
// spot and discounted intrinsic from the 5%/2% annual carry fixture.
// Explicit log-price coordinates for S=K=100, wings at 5 and 1,000.
const LOG_ATM: f64 = 4.605_170_185_988_092;
const UPPER: f64 = 98.019_867_330_675_52;
const LOWER: f64 = 2.896_924_880_604_123_7;
const BLACK_CALL: f64 = 9.227_005_508_154_061;
const HESTON_CALL: f64 = 9.059_506_894_704_409;

struct Heat1D;

impl PdeProblem1D for Heat1D {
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

fn bench_pde_1d_bs_european(c: &mut Criterion) {
    let mut group = c.benchmark_group("pde_1d_bs_european");

    for &(label, n_space, n_time) in &[("100x100", 100_usize, 100_usize), ("200x200", 200, 200)] {
        group.throughput(Throughput::Elements((n_space * n_time) as u64));
        group.bench_with_input(
            BenchmarkId::from_parameter(label),
            &(n_space, n_time),
            |b, &(n_space, n_time)| {
                let spot = 100.0_f64;
                let strike = 100.0_f64;
                let rate = 0.05_f64;
                let dividend = 0.02_f64;
                let sigma = 0.20_f64;
                let maturity = 1.0_f64;
                let pde =
                    BlackScholesPde::new(sigma, rate, dividend, strike, true).expect("valid model");
                let spread = 1.03;
                let ln_k = LOG_ATM;
                let grid =
                    Grid1D::sinh_concentrated(ln_k - spread, ln_k + spread, n_space, ln_k, 0.1)
                        .expect("valid 1D sinh grid");
                let solver = Solver1D::builder()
                    .grid(grid)
                    .damped_crank_nicolson(4, n_time)
                    .build()
                    .expect("valid 1D European solver");

                let sol1 = solver.solve(&pde, maturity).expect("1D BS European solve");
                let sol2 = solver.solve(&pde, maturity).expect("1D BS European repeat");
                let price = sol1.interpolate(LOG_ATM).expect("within domain");
                let exact = bs_price(&OptionMarketParams {
                    spot,
                    strike,
                    rate,
                    volatility: sigma,
                    time_to_expiry: maturity,
                    dividend_yield: dividend,
                    option_type: OptionType::Call,
                })
                .expect("BS exact reference");
                assert!((exact - BLACK_CALL).abs() < 1e-12);
                assert!((price - BLACK_CALL).abs() < 2e-3 * BLACK_CALL);
                assert!(price.is_finite() && price > 0.0);
                assert!(
                    price >= LOWER - 1e-9 && price <= UPPER + 1e-9,
                    "1D BS European violates no-arbitrage bounds: {price}"
                );
                assert!(
                    (price - exact).abs() / exact < 2e-3,
                    "1D BS European disagrees with BS exact: {price} vs {exact}"
                );
                assert_eq!(
                    price.to_bits(),
                    sol2.interpolate(LOG_ATM).expect("within domain").to_bits()
                );
                assert!(
                    sol1.get_values()
                        .iter()
                        .map(|v| v.to_bits())
                        .eq(sol2.get_values().iter().map(|v| v.to_bits()))
                );

                let ln_spot = LOG_ATM;
                b.iter(|| {
                    let sol = solver
                        .solve(black_box(&pde), black_box(maturity))
                        .expect("bench: 1D BS European");
                    black_box((sol.interpolate(ln_spot).expect("within domain"), sol))
                });
            },
        );
    }

    group.finish();
}

fn bench_pde_1d_bs_american(c: &mut Criterion) {
    let mut group = c.benchmark_group("pde_1d_bs_american");

    for &(label, n_space, n_time) in &[("100x100", 100_usize, 100_usize), ("200x200", 200, 200)] {
        group.throughput(Throughput::Elements((n_space * n_time) as u64));
        group.bench_with_input(
            BenchmarkId::from_parameter(label),
            &(n_space, n_time),
            |b, &(n_space, n_time)| {
                let spot = 100.0_f64;
                let strike = 100.0_f64;
                let rate = 0.04_f64;
                let dividend = 0.02_f64;
                let sigma = 0.20_f64;
                let maturity = 1.0_f64;
                let pde = BlackScholesPde::new(sigma, rate, dividend, strike, false)
                    .expect("valid model");
                let spread = 1.02;
                let ln_k = LOG_ATM;
                let grid =
                    Grid1D::sinh_concentrated(ln_k - spread, ln_k + spread, n_space, ln_k, 0.1)
                        .expect("valid 1D sinh grid");
                let payoff: Vec<f64> = grid.points()[1..grid.n() - 1]
                    .iter()
                    .map(|&x| pde.terminal_condition(x))
                    .collect();
                let solver = Solver1D::builder()
                    .grid(grid)
                    .damped_crank_nicolson(4, n_time)
                    .american(payoff)
                    .build()
                    .expect("valid 1D American solver");

                let sol1 = solver.solve(&pde, maturity).expect("1D BS American solve");
                let sol2 = solver.solve(&pde, maturity).expect("1D BS American repeat");
                let price = sol1.interpolate(LOG_ATM).expect("within domain");
                let put_market = OptionMarketParams {
                    spot,
                    strike,
                    rate,
                    volatility: sigma,
                    time_to_expiry: maturity,
                    dividend_yield: dividend,
                    option_type: OptionType::Put,
                };
                let euro_bs = bs_price(&put_market).expect("BS European put");
                assert!((euro_bs - 6.798_564_496_167_167).abs() < 1e-11);
                let crr_ref = BinomialTree::new(1201, 10_000_000)
                    .expect("valid lattice count")
                    .price_american(&put_market, &[])
                    .expect("LR-1201 reference");
                assert!(price.is_finite() && price > euro_bs && price >= 0.0);
                assert!(
                    (price - ATM_AMERICAN_PUT_REF).abs() < 3e-3,
                    "1D BS American disagrees with QuantLib ref: {price} vs {ATM_AMERICAN_PUT_REF}"
                );
                assert!(
                    (price - crr_ref).abs() < 5e-3,
                    "1D BS American disagrees with LR-1201: {price} vs {crr_ref}"
                );
                assert_eq!(
                    price.to_bits(),
                    sol2.interpolate(LOG_ATM).expect("within domain").to_bits()
                );
                assert!(
                    sol1.get_values()
                        .iter()
                        .map(|v| v.to_bits())
                        .eq(sol2.get_values().iter().map(|v| v.to_bits()))
                );

                let ln_spot = LOG_ATM;
                b.iter(|| {
                    let sol = solver
                        .solve(black_box(&pde), black_box(maturity))
                        .expect("bench: 1D BS American");
                    black_box((sol.interpolate(ln_spot).expect("within domain"), sol))
                });
            },
        );
    }

    group.finish();
}

fn bench_pde_2d_heston_adi(c: &mut Criterion) {
    let mut group = c.benchmark_group("pde_2d_heston_adi");

    for &(label, nx, ny, n_steps, rel_tol) in &[
        ("51x25x50", 51_usize, 25_usize, 50_usize, 0.05_f64),
        ("101x41x100", 101, 41, 100, 0.02),
    ] {
        group.throughput(Throughput::Elements((nx * ny * n_steps) as u64));
        group.bench_with_input(
            BenchmarkId::from_parameter(label),
            &(nx, ny, n_steps, rel_tol),
            |b, &(nx, ny, n_steps, rel_tol)| {
                let spot = 100.0_f64;
                let strike = 100.0_f64;
                let maturity = 1.0_f64;
                let r = 0.05_f64;
                let q = 0.02_f64;
                let kappa = 2.0_f64;
                let theta_v = 0.04_f64;
                let vol_of_vol = 0.3_f64;
                let rho = -0.7_f64;
                let v0 = 0.04_f64;

                let pde = HestonPde::new(
                    finstack_quant_models::volatility::heston::HestonParams::new(
                        v0, kappa, theta_v, vol_of_vol, rho,
                    )
                    .expect("valid Heston parameters"),
                    r,
                    q,
                    strike,
                    true,
                )
                .expect("valid model");
                let gx = Grid1D::sinh_concentrated(
                    1.609_437_912_434_100_3,
                    6.907_755_278_982_137,
                    nx,
                    LOG_ATM,
                    0.1,
                )
                .expect("valid 2D x-grid");
                // Degenerate lower variance boundary requires v_min == 0.0 exactly.
                let gy = Grid1D::sinh_concentrated(0.0, 1.5, ny, theta_v, 0.15)
                    .expect("valid 2D v-grid");
                let solver = Solver2D::new(
                    Grid2D::new(gx, gy).expect("valid tensor"),
                    McsStepper::with_damping(4, n_steps),
                );

                let sol1 = solver.solve(&pde, maturity).expect("2D Heston ADI solve");
                let sol2 = solver.solve(&pde, maturity).expect("2D Heston ADI repeat");
                let price = sol1.interpolate(LOG_ATM, v0).expect("within domain");
                let contract = OptionContractParams {
                    spot,
                    strike,
                    rate: r,
                    time_to_expiry: maturity,
                    dividend_yield: q,
                    option_type: OptionType::Call,
                };
                let heston = HestonParams::new(v0, kappa, theta_v, vol_of_vol, rho)
                    .expect("valid Heston params");
                let exact = heston_price(&contract, &heston).expect("Heston Fourier reference");
                assert!((exact - HESTON_CALL).abs() < 1e-7);
                assert!((price - HESTON_CALL).abs() < rel_tol * HESTON_CALL);
                assert!(price.is_finite() && price >= LOWER - 1e-9 && price <= UPPER + 1e-9);
                assert!(
                    (price - exact).abs() / exact < rel_tol,
                    "2D Heston ADI disagrees with Fourier ref: {price} vs {exact}"
                );
                assert_eq!(
                    price.to_bits(),
                    sol2.interpolate(LOG_ATM, v0)
                        .expect("within domain")
                        .to_bits()
                );
                assert!(
                    sol1.get_values()
                        .iter()
                        .map(|v| v.to_bits())
                        .eq(sol2.get_values().iter().map(|v| v.to_bits()))
                );

                let ln_spot = LOG_ATM;
                b.iter(|| {
                    let sol = solver
                        .solve(black_box(&pde), black_box(maturity))
                        .expect("bench: 2D Heston ADI");
                    black_box((sol.interpolate(ln_spot, v0).expect("within domain"), sol))
                });
            },
        );
    }

    group.finish();
}

fn bench_pde_1d_thomas_kernel(c: &mut Criterion) {
    let mut group = c.benchmark_group("pde_1d_thomas_kernel");

    for &n in &[200_usize, 1000_usize] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let grid =
                Grid1D::uniform(0.0, std::f64::consts::PI, n + 2).expect("valid uniform heat grid");
            assert_eq!(grid.n_interior(), n);
            let dt = 1e-3_f64;
            let u_init: Vec<f64> = grid.points()[1..=n].iter().map(|&x| x.sin()).collect();
            let stepper = ThetaStepper::implicit(1);

            let mut u1 = u_init.clone();
            let mut u2 = u_init.clone();
            stepper
                .step(&Heat1D, &grid, &mut u1, dt, 0.0, 0)
                .expect("implicit Thomas step");
            stepper
                .step(&Heat1D, &grid, &mut u2, dt, 0.0, 0)
                .expect("implicit Thomas repeat");

            // First Dirichlet sine mode under one implicit step.
            // Independent discrete eigenvalue solution for each grid.
            let controls: std::collections::BTreeMap<String, Vec<f64>> =
                serde_json::from_str(include_str!("support/heat.json"))
                    .expect("heat equation controls");
            let expected = &controls[&n.to_string()];
            assert_eq!(u1.len(), expected.len());
            for (raw, target) in u1.iter().zip(expected) {
                assert!((raw - target).abs() < 1e-12);
            }
            assert!(u1.iter().all(|v| v.is_finite() && *v > 0.0));
            assert!(
                u1.iter()
                    .map(|v| v.to_bits())
                    .eq(u2.iter().map(|v| v.to_bits()))
            );

            let mut u = vec![0.0_f64; n];
            b.iter(|| {
                u.copy_from_slice(black_box(&u_init));
                stepper
                    .step(black_box(&Heat1D), black_box(&grid), &mut u, dt, 0.0, 0)
                    .expect("bench: 1D Thomas implicit step");
                black_box(u.as_slice());
            });
        });
    }

    group.finish();
}

criterion_group!(
    benches,
    bench_pde_1d_bs_european,
    bench_pde_1d_bs_american,
    bench_pde_2d_heston_adi,
    bench_pde_1d_thomas_kernel
);
criterion_main!(benches);
