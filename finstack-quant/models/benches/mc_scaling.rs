//! Selected-case validity and scaling guards for model workloads.
//!
//! Each case constructs and checks its fixture only after Criterion selects it.
//! Throughput units are explicit below; nonlinear kernels are not assumed linear.

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

#[path = "support/fixtures.rs"]
mod fixtures;
#[path = "support/validity.rs"]
mod validity;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::fractional::HurstExponent;
use finstack_quant_core::math::stats::OnlineStats;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_models::closed_form::bs_price;
use finstack_quant_models::monte_carlo::discretization::rough_heston::RoughHestonHybrid;
use finstack_quant_models::monte_carlo::engine::McPricingInputs;
use finstack_quant_models::monte_carlo::pricer::european::EuropeanPricer;
use finstack_quant_models::monte_carlo::pricer::lsmc::{LsmcPricer, LsmcSettings};
use finstack_quant_models::monte_carlo::pricer::lsq::solve_least_squares;
use finstack_quant_models::monte_carlo::process::lmm::{LmmParams, LmmProcess};
use finstack_quant_models::monte_carlo::process::rough_heston::{
    RoughHestonParams, RoughHestonProcess,
};
use finstack_quant_models::monte_carlo::rng::fbm::FractionalNoiseGenerator;
use finstack_quant_models::monte_carlo::rng::volterra::RiemannLiouvilleVolterra;
use finstack_quant_models::monte_carlo::simulate::TimeGridSpec;
use finstack_quant_models::monte_carlo::traits::{Discretization, RandomStream, StochasticProcess};
use finstack_quant_models::types::OptionType;
use finstack_quant_models::volatility::heston::HestonParams;
use fixtures::{
    SEED, SPOT, discount, european_call, exact_gbm, gbm, heston, lmm_process, lmm_scheme,
    multi_gbm, philox, qe_heston, serial_engine,
};
use std::hint::black_box;
use validity::{
    check_bermudan, check_estimate, check_gbm, check_heston, check_lsq, check_repeat,
    check_rough_first_step,
};

// Independent two-factor terminal-measure lognormal paths and initial
// covariance drifts. Volterra uses NumPy PCG64 seed 42, exact integrated
// weights and direct convolution. All sampled differences are checked.
#[derive(serde::Deserialize)]
struct PathControls {
    drift: std::collections::BTreeMap<String, Vec<f64>>,
    terminal: std::collections::BTreeMap<String, f64>,
    volterra: std::collections::BTreeMap<String, Volterra>,
}
#[derive(serde::Deserialize)]
struct Volterra {
    normals: Vec<f64>,
    deltas: Vec<f64>,
}
fn controls() -> PathControls {
    serde_json::from_str(include_str!("support/paths.json")).expect("independent paths")
}

fn scaling_european_paths(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_european_paths");
    for &n in &[2_500_usize, 10_000, 40_000] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let process = gbm();
            let payoff = european_call(52);
            let df = discount();
            let pricer = EuropeanPricer::new(n)
                .expect("at least two estimators")
                .with_seed(SEED)
                .with_parallel(false);
            // Keep the consumed TimeGrid and pricer-internal preparation timed.
            let price = || {
                pricer
                    .price(
                        &process,
                        SPOT,
                        TimeGrid::uniform(1.0, 52).expect("valid time grid"),
                        &payoff,
                        Currency::USD,
                        df,
                    )
                    .expect("European pricing")
                    .estimate
            };
            let first = price();
            check_estimate(&first, n, n);
            check_gbm(&first);
            check_repeat(&first, &price());
            b.iter(price);
        });
    }
    group.finish();
}

fn scaling_european_steps(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_european_steps");
    for &steps in &[52_usize, 126, 252] {
        // This unit is physical path-steps, not just grid intervals.
        group.throughput(Throughput::Elements((2_000 * steps) as u64));
        group.bench_with_input(BenchmarkId::from_parameter(steps), &steps, |b, &steps| {
            let process = gbm();
            let payoff = european_call(steps);
            let df = discount();
            let pricer = EuropeanPricer::new(2_000)
                .expect("at least two estimators")
                .with_seed(SEED)
                .with_parallel(false);
            let price = || {
                pricer
                    .price(
                        &process,
                        SPOT,
                        TimeGrid::uniform(1.0, steps).expect("valid time grid"),
                        &payoff,
                        Currency::USD,
                        df,
                    )
                    .expect("European pricing")
                    .estimate
            };
            let first = price();
            check_estimate(&first, 2_000, 2_000);
            check_gbm(&first);
            check_repeat(&first, &price());
            b.iter(price);
        });
    }
    group.finish();
}

fn scaling_heston_paths(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_heston_paths");
    for &n in &[1_000_usize, 4_000, 8_000] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let process = heston();
            let disc = qe_heston();
            let payoff = european_call(52);
            let rng = philox();
            let engine = serial_engine(n, 52);
            let inputs = McPricingInputs {
                rng: &rng,
                process: &process,
                disc: &disc,
                initial_state: &[SPOT, 0.04],
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor: 0.970_445_533_548_508_2,
            };
            let result = engine.price(inputs).expect("Heston QE pricing");
            assert!(result.capture.is_none());
            let first = result.estimate;
            check_estimate(&first, n, n);
            check_heston(&first);
            check_repeat(
                &first,
                &engine.price(inputs).expect("repeat Heston price").estimate,
            );
            b.iter(|| engine.price(inputs).expect("Heston QE pricing"));
        });
    }
    group.finish();
}

fn scaling_lsmc_paths(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_lsmc_estimators");
    for &n in &[1_000_usize, 2_500, 5_000] {
        group.throughput(Throughput::Elements((4 * n) as u64));
        let id = format!("{n}_per_stage_{}_physical_paths", 4 * n);
        group.bench_with_input(BenchmarkId::from_parameter(id), &n, |b, &n| {
            let pricer = LsmcPricer::new(LsmcSettings {
                time_grid: TimeGridSpec::Uniform {
                    expiry: 1.0,
                    num_steps: 12,
                },
                exercise_at_start: false,
                training_paths: n,
                num_paths: n,
                seed: 42,
                antithetic: true,
                use_parallel: false,
                basis_degree: 2,
                rank_tolerance: 1e-10,
                max_iterations: 100,
                currency: Currency::USD,
            })
            .expect("monthly Bermudan grid");
            let market = finstack_quant_models::types::OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                dividend_yield: 0.02,
                volatility: 0.20,
                time_to_expiry: 1.0,
                option_type: OptionType::Put,
            };
            let price = || {
                pricer
                    .price_american(&market)
                    .expect("LSMC pricing")
                    .estimate
            };
            let checked = price();
            check_estimate(&checked, n, 2 * n);
            check_repeat(&checked, &price());
            // Allow for policy approximation and tree convergence in this smoke test.
            check_bermudan(&checked);
            b.iter(price);
        });
    }
    group.finish();
}

fn scaling_lsq_observations(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_lsq_observations");
    for &n in &[100_usize, 500, 2_000] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let k = 3;
            let mut design = vec![0.0; n * k];
            let mut y = vec![0.0; n];
            for i in 0..n {
                let x = i as f64 / n as f64;
                design[i * k..(i + 1) * k].copy_from_slice(&[1.0, x, x * x]);
                y[i] = 1.0 + 2.0 * x + 3.0 * x * x;
            }
            let beta = solve_least_squares(&design, &y, n, k).expect("full-rank least squares");
            check_lsq(&beta, &[1.0, 2.0, 3.0], &design, &y);
            b.iter(|| {
                solve_least_squares(black_box(&design), black_box(&y), n, k)
                    .expect("full-rank least squares")
            });
        });
    }
    group.finish();
}

fn scaling_rough_heston_steps(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_rough_heston_steps");
    for &num_steps in &[50_usize, 100, 200] {
        let kernel_terms = num_steps * (num_steps + 1) / 2;
        group.throughput(Throughput::Elements(kernel_terms as u64));
        group.bench_with_input(
            BenchmarkId::from_parameter(num_steps),
            &num_steps,
            |b, &n| {
                let times: Vec<f64> = (0..=n).map(|i| i as f64 / n as f64).collect();
                let dt = 1.0 / n as f64;
                let process = RoughHestonProcess::new(RoughHestonParams {
                    r: 0.03,
                    q: 0.0,
                    hurst: HurstExponent::new(0.1).expect("valid Hurst exponent"),
                    model: HestonParams {
                        v0: 0.04,
                        kappa: 2.0,
                        theta: 0.04,
                        vol_of_vol: 0.3,
                        rho: -0.7,
                    },
                });
                let scheme = RoughHestonHybrid::new(&times, 0.1).expect("valid rough scheme");
                let z = [0.5_f64, -0.3, 0.2];
                let mut work = vec![0.0; scheme.work_size(&process)];
                let mut first_step = [SPOT, 0.04];
                scheme
                    .step(&process, 0.0, dt, &mut first_step, &z, &mut work)
                    .expect("valid simulation step");
                check_rough_first_step(&first_step, n);
                let path = |work: &mut [f64]| {
                    let mut x = [SPOT, 0.04];
                    work.fill(0.0);
                    let mut t = 0.0;
                    for _ in 0..n {
                        scheme
                            .step(&process, t, dt, &mut x, black_box(&z), work)
                            .expect("valid simulation step");
                        t += dt;
                    }
                    assert!(x[0].is_finite() && x[1].is_finite());
                    x
                };
                let first = path(&mut work);
                assert!(first[0] > 0.0 && first[1] >= 0.0);
                let repeated = path(&mut work);
                assert_eq!(first.map(f64::to_bits), repeated.map(f64::to_bits));
                assert_eq!(work[2 * n], n as f64);
                b.iter(|| black_box(path(&mut work)));
            },
        );
    }
    group.finish();
}

fn check_lmm_fixture(process: &LmmProcess, terminal: &[f64], steps: usize) {
    let params = process.params();
    let n = params.num_forwards;
    assert_eq!(terminal.len(), n);
    assert!(terminal.iter().all(|value| value.is_finite()));
    assert!(terminal.iter().all(|value| *value > -0.005));
    assert_eq!(terminal[0].to_bits(), 0.03_f64.to_bits());
    assert_ne!(terminal[1].to_bits(), 0.03_f64.to_bits());
    let reference = controls();
    let expected = reference.terminal[&format!("{n}/{steps}")];
    assert!((terminal[n - 1] - expected).abs() < 1e-12);
    let mut drift = vec![0.0; n];
    process.drift(0.0, &vec![0.03; n], &mut drift);
    let targets = &reference.drift[&n.to_string()];
    assert_eq!(drift.len(), targets.len());
    for (actual, target) in drift.iter().zip(targets) {
        assert!((actual - target).abs() < 1e-15);
    }
    assert!(drift[1] < 0.0);
}

fn bench_lmm_case(b: &mut criterion::Bencher<'_>, forwards: usize, steps: usize) {
    let process = lmm_process(forwards);
    let scheme = lmm_scheme();
    let grid = TimeGrid::uniform(2.0, steps).expect("two-year LMM grid");
    process
        .validate_time_grid(&grid)
        .expect("all annual fixing knots represented");
    let mut work = vec![0.0; scheme.work_size(&process)];
    let z = [0.4_f64, -0.2];
    let initial = vec![0.03; forwards];
    let mut path = || {
        // Retain the initial-state clone and work reset in the measured boundary.
        let mut x = initial.clone();
        work.fill(0.0);
        for step in 0..steps {
            scheme
                .step(
                    &process,
                    grid.time(step),
                    grid.dt(step),
                    &mut x,
                    black_box(&z),
                    &mut work,
                )
                .expect("valid simulation step");
        }
        assert!(x.iter().all(|value| value.is_finite()));
        x
    };
    let first = path();
    check_lmm_fixture(&process, &first, steps);
    let repeated = path();
    assert!(
        first
            .iter()
            .zip(&repeated)
            .all(|(a, b)| a.to_bits() == b.to_bits())
    );
    b.iter(|| black_box(path()));
}

fn scaling_lmm_forwards(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_lmm_forwards_fixed_2y_8_steps");
    for &n in &[10_usize, 20, 40, 80] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            bench_lmm_case(b, n, 8)
        });
    }
    group.finish();
}

fn scaling_lmm_steps(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_lmm_steps_fixed_2y_20_forwards");
    for &steps in &[8_usize, 16, 32] {
        group.throughput(Throughput::Elements(steps as u64));
        group.bench_with_input(BenchmarkId::from_parameter(steps), &steps, |b, &steps| {
            bench_lmm_case(b, 20, steps);
        });
    }
    group.finish();
}

fn scaling_lmm_controls(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_lmm_controls_fixed_2y_8_steps");
    for &(id, forwards, factors) in &[
        ("factors3_forwards40", 40_usize, 3_usize),
        ("loading_knots_forwards20", 20, 2),
    ] {
        group.throughput(Throughput::Elements(forwards as u64));
        group.bench_function(id, |b| {
            let mut params = lmm_process(forwards).params().clone();
            params.num_factors = factors;
            if factors == 3 {
                for loading in &mut params.vol_values[0] {
                    loading[2] = 0.02;
                }
            } else {
                let base = params.vol_values[0].clone();
                params.vol_times = vec![0.75, 1.25];
                params.vol_values = vec![
                    base.clone(),
                    base.iter().map(|row| [1.2 * row[0], 0.03, 0.0]).collect(),
                    base.iter().map(|row| [0.8 * row[0], -0.04, 0.0]).collect(),
                ];
            }
            params.validate().expect("supported LMM control");
            let process = LmmProcess::new(params);
            let scheme = lmm_scheme();
            let grid = TimeGrid::uniform(2.0, 8).expect("two-year LMM grid");
            process
                .validate_time_grid(&grid)
                .expect("exact model knots");
            let z = [0.4_f64, -0.2, 0.1];
            let mut work = vec![0.0; scheme.work_size(&process)];
            let path = |work: &mut [f64]| {
                let mut state = process.params().initial_forwards.clone();
                work.fill(0.0);
                for step in 0..grid.num_steps() {
                    scheme
                        .step(
                            &process,
                            grid.time(step),
                            grid.dt(step),
                            &mut state,
                            black_box(&z[..factors]),
                            work,
                        )
                        .expect("valid simulation step");
                }
                assert!(state.iter().all(|value| value.is_finite()));
                state
            };
            let checked = path(&mut work);
            assert_eq!(checked.len(), forwards);
            assert_eq!(checked[0].to_bits(), 0.03_f64.to_bits());
            assert_ne!(checked[1].to_bits(), 0.03_f64.to_bits());
            assert!(checked.iter().all(|forward| *forward > -0.005));
            let expected = controls().terminal[id];
            assert!((checked[forwards - 1] - expected).abs() < 1e-12);
            let repeated = path(&mut work);
            assert!(
                checked
                    .iter()
                    .zip(&repeated)
                    .all(|(a, b)| a.to_bits() == b.to_bits())
            );
            b.iter(|| black_box(path(&mut work)));
        });
    }
    group.finish();
}

fn run_lmm_paths(params: &LmmParams, grid: &TimeGrid) -> OnlineStats {
    params.validate().expect("valid LMM caplet model");
    let process = LmmProcess::new(params.clone());
    process
        .validate_time_grid(grid)
        .expect("valid caplet simulation grid");
    let scheme = lmm_scheme();
    let root_rng = philox();
    let mut state = params.initial_forwards.clone();
    let mut work = vec![0.0; scheme.work_size(&process)];
    let mut z = vec![0.0; params.num_factors];
    let mut stats = OnlineStats::new();
    for path_id in 0..2_048 {
        let mut rng = root_rng.substream(path_id);
        state.copy_from_slice(&params.initial_forwards);
        work.fill(0.0);
        for step in 0..grid.num_steps() {
            rng.fill_std_normals(&mut z).expect("normal draws");
            scheme
                .step(
                    &process,
                    grid.time(step),
                    grid.dt(step),
                    &mut state,
                    &z,
                    &mut work,
                )
                .expect("valid simulation step");
        }
        stats.update(state[39]).expect("terminal forward");
    }
    stats
}

fn bench_lmm_caplet(c: &mut Criterion) {
    // Bench the simulated terminal-measure state and the displaced option
    // engine separately. Product settlement belongs to valuations/rates.
    let mut group = c.benchmark_group("lmm_terminal_measure");
    group.throughput(Throughput::Elements(2048));
    group.bench_function("forwards40_estimators2048_steps8", |b| {
        let params = lmm_process(40).params().clone();
        let grid = TimeGrid::uniform(2.0, 8).expect("two-year LMM grid");
        let checked = run_lmm_paths(&params, &grid);
        // Driftless terminal forward, five analytic sampling errors.
        assert!(
            (checked
                .get_mean()
                .expect("valid mean")
                .expect("terminal forward draws")
                - 0.03)
                .abs()
                < 0.000_48
        );
        b.iter(|| run_lmm_paths(black_box(&params), black_box(&grid)));
    });
    group.throughput(Throughput::Elements(1));
    group.bench_function("displaced_black_unit_call", |b| {
        let market = finstack_quant_models::types::OptionMarketParams {
            spot: 0.035,
            strike: 0.035,
            rate: 0.0,
            dividend_yield: 0.0,
            volatility: 0.154_324_333_790_883_4,
            time_to_expiry: 2.0,
            option_type: OptionType::Call,
        };
        // QuantLib blackFormula, unit notional, no discounting.
        assert!(
            (bs_price(&market).expect("displaced Black call") - 0.003_041_349_098_047_757).abs()
                < 1e-14
        );
        b.iter(|| bs_price(black_box(&market)).expect("displaced Black call"));
    });
    group.finish();
}

fn scaling_multi_gbm_assets(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_multi_gbm_assets");
    for &n in &[2_usize, 5, 10] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let (process, disc, spots) = multi_gbm(n);
            let payoff = european_call(52);
            let engine = serial_engine(2_000, 52);
            let rng = philox();
            let inputs = McPricingInputs {
                rng: &rng,
                process: &process,
                disc: &disc,
                initial_state: &spots,
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor: discount(),
            };
            let result = engine.price(inputs).expect("multi-GBM pricing");
            assert!(result.capture.is_none());
            let first = result.estimate;
            check_estimate(&first, 2_000, 2_000);
            // European reads the first marginal, not a basket. Correlating other
            // assets must not change that marginal's Black-Scholes value.
            check_gbm(&first);
            check_repeat(
                &first,
                &engine
                    .price(inputs)
                    .expect("repeat multi-GBM price")
                    .estimate,
            );
            b.iter(|| engine.price(inputs).expect("multi-GBM pricing"));
        });
    }
    group.finish();
}

fn scaling_volterra_steps(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_volterra_steps");
    for &n in &[64_usize, 128, 256] {
        group.throughput(Throughput::Elements((n * (n + 1) / 2) as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let generator = RiemannLiouvilleVolterra::new(1.0, n, 0.1).expect("valid Volterra");
            assert_eq!(generator.num_steps(), n);
            assert_eq!(generator.normals_per_step(), 2);
            let original = controls();
            let Volterra { normals, deltas } = &original.volterra[&n.to_string()];
            let mut out = vec![0.0; n];
            generator.generate(normals, &mut out);
            assert!(out.iter().all(|value| value.is_finite()));
            assert!(out.iter().skip(1).any(|value| *value != 0.0));
            assert_eq!(deltas.len(), n);
            for (actual, target) in out.iter().zip(deltas) {
                assert!((actual - target).abs() < 1e-11);
            }
            let mut repeated = vec![f64::NAN; n];
            generator.generate(normals, &mut repeated);
            assert!(
                out.iter()
                    .zip(&repeated)
                    .all(|(a, b)| a.to_bits() == b.to_bits())
            );
            b.iter(|| {
                generator.generate(black_box(normals), &mut out);
                assert!(out[n - 1].is_finite());
                black_box(&out);
            });
        });
    }
    group.finish();
}

fn scaling_exact_gbm_steps(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_exact_gbm_steps");
    for &n in &[52_usize, 126, 252, 504] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let process = gbm();
            let scheme = exact_gbm();
            let z = [0.5_f64];
            let dt = 1.0 / n as f64;
            let path = || {
                let mut x = [SPOT];
                let mut t = 0.0;
                for _ in 0..n {
                    scheme
                        .step(&process, t, dt, &mut x, black_box(&z), &mut [])
                        .expect("valid simulation step");
                    t += dt;
                }
                assert!(x[0].is_finite());
                x
            };
            // Lognormal solution under the declared constant shock.
            let expected = match n {
                52 => 207.738_575_590_124_87,
                126 => 310.339_668_359_971_4,
                252 => 494.042_216_790_629_65,
                504 => 953.524_021_839_515_1,
                _ => unreachable!("GBM grid"),
            };
            let first = path();
            assert!((first[0] - expected).abs() < 1e-11 * expected);
            assert_eq!(first.map(f64::to_bits), path().map(f64::to_bits));
            b.iter(|| black_box(path()));
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    scaling_european_paths,
    scaling_european_steps,
    scaling_heston_paths,
    scaling_lsmc_paths,
    scaling_lsq_observations,
    scaling_rough_heston_steps,
    scaling_lmm_forwards,
    scaling_lmm_steps,
    scaling_lmm_controls,
    bench_lmm_caplet,
    scaling_multi_gbm_assets,
    scaling_volterra_steps,
    scaling_exact_gbm_steps
);
criterion_main!(benches);
