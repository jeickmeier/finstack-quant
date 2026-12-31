//! Benchmarks for 1D and 2D finite-difference PDE solvers.
//!
//! Covers:
//! - 1D Black-Scholes European pricing (`Solver1D` with Damped Crank-Nicolson smoothing)
//! - 1D Black-Scholes American Put pricing (`Solver1D` projected Richardson layers)
//! - 2D Heston ADI pricing (`Solver2D` with `McsStepper::with_damping`)
//! - 1D implicit Thomas step kernel (`ThetaStepper::implicit(1).step`)
//!
//! Sizes are space points by time steps, or price points by variance points by
//! time steps for Heston. The kernel solves one step on 100, 200 and 400 points.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_models::pde::{
    BlackScholesPde, BoundaryCondition, Grid1D, Grid2D, HestonPde, McsStepper, PdeProblem1D,
    Solver1D, Solver2D, ThetaStepper,
};
use std::hint::black_box;

/// Log of the spot and strike, 100. Heston prices range from 5 to 1,000.
const LOG_ATM: f64 = 4.605_170_185_988_092;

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

    for &(label, nx, ny, n_steps) in &[
        ("51x25x50", 51_usize, 25_usize, 50_usize),
        ("101x41x100", 101, 41, 100),
    ] {
        group.throughput(Throughput::Elements((nx * ny * n_steps) as u64));
        group.bench_with_input(
            BenchmarkId::from_parameter(label),
            &(nx, ny, n_steps),
            |b, &(nx, ny, n_steps)| {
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

    for &n in &[100_usize, 200, 400] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let grid =
                Grid1D::uniform(0.0, std::f64::consts::PI, n + 2).expect("valid uniform heat grid");
            assert_eq!(grid.n_interior(), n);
            let dt = 1e-3_f64;
            let u_init: Vec<f64> = grid.points()[1..=n].iter().map(|&x| x.sin()).collect();
            let stepper = ThetaStepper::implicit(1);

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
