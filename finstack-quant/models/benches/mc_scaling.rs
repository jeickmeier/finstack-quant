//! Path, step, asset and forward-rate axes of the Monte Carlo kernels.
//!
//! Each case builds its inputs before timing. Throughput units are explicit
//! below; nonlinear kernels are not assumed linear.

#[path = "support/fixtures.rs"]
mod fixtures;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::fractional::HurstExponent;
use finstack_quant_core::math::stats::OnlineStats;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_models::closed_form::bs_price;
use finstack_quant_models::monte_carlo::discretization::exact::ExactMultiGbm;
use finstack_quant_models::monte_carlo::discretization::lmm_predictor_corrector::LmmPredictorCorrector;
use finstack_quant_models::monte_carlo::discretization::rough_heston::RoughHestonHybrid;
use finstack_quant_models::monte_carlo::engine::McPricingInputs;
use finstack_quant_models::monte_carlo::pricer::european::EuropeanPricer;
use finstack_quant_models::monte_carlo::pricer::lsmc::{LsmcPricer, LsmcSettings};
use finstack_quant_models::monte_carlo::pricer::lsq::solve_least_squares;
use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, MultiGbmProcess};
use finstack_quant_models::monte_carlo::process::lmm::{LmmParams, LmmProcess};
use finstack_quant_models::monte_carlo::process::rough_heston::{
    RoughHestonParams, RoughHestonProcess,
};
use finstack_quant_models::monte_carlo::rng::volterra::RiemannLiouvilleVolterra;
use finstack_quant_models::monte_carlo::simulate::TimeGridSpec;
use finstack_quant_models::monte_carlo::traits::{Discretization, RandomStream, StochasticProcess};
use finstack_quant_models::types::OptionType;
use finstack_quant_models::volatility::heston::HestonParams;
use fixtures::{
    DIV, RATE, SEED, SPOT, VOL, discount, european_call, exact_gbm, gbm, heston, heston_discount,
    philox, qe_heston, serial_engine,
};
use std::hint::black_box;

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
            // The pricer consumes its grid, so building it is timed.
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
            let estimate = price();
            assert_eq!((estimate.num_paths, estimate.num_simulated_paths), (n, n));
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
            let pricer =
                EuropeanPricer::new(2_000, SEED, false, false).expect("at least two estimators");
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
            let estimate = price();
            assert_eq!(
                (estimate.num_paths, estimate.num_simulated_paths),
                (2_000, 2_000)
            );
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
                discount_factor: heston_discount(),
            };
            let result = engine.price(inputs).expect("Heston QE pricing");
            assert!(result.capture.is_none());
            assert_eq!(
                (
                    result.estimate.num_paths,
                    result.estimate.num_simulated_paths
                ),
                (n, n)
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
                training_paths: n,
                num_paths: n,
                use_parallel: false,
                basis_degree: 2,
                ..LsmcSettings::new(
                    TimeGridSpec::Uniform {
                        expiry: 1.0,
                        num_steps: 12,
                    },
                    false,
                    Currency::USD,
                )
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
            let estimate = price();
            assert_eq!(
                (estimate.num_paths, estimate.num_simulated_paths),
                (n, 2 * n)
            );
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
            assert_eq!(beta.len(), k);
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
                let process = RoughHestonProcess::new(
                    RoughHestonParams::new(
                        0.03,
                        0.,
                        HurstExponent::new(0.1).unwrap(),
                        HestonParams::new(0.04, 2., 0.04, 0.3, -0.7).unwrap(),
                    )
                    .unwrap(),
                );
                let scheme = RoughHestonHybrid::new(&times, &process).expect("valid rough scheme");
                let z = [0.5_f64, -0.3, 0.2];
                let mut work = vec![0.0; scheme.work_size(&process)];
                let path = |work: &mut [f64]| {
                    let mut x = [SPOT, 0.04];
                    work.fill(0.0);
                    for pair in times.windows(2) {
                        scheme
                            .step(
                                &process,
                                pair[0],
                                pair[1] - pair[0],
                                &mut x,
                                black_box(&z),
                                work,
                            )
                            .expect("valid simulation step");
                    }
                    assert!(x[0].is_finite() && x[1].is_finite());
                    x
                };
                path(&mut work);
                assert_eq!(work[n], n as f64);
                b.iter(|| black_box(path(&mut work)));
            },
        );
    }
    group.finish();
}

/// `num_forwards` annual forwards rising from 3% to 4.5%, with a 50 bp
/// displacement and two factors.
fn lmm_params(num_forwards: usize) -> LmmParams {
    let years = |i: usize| i as f64;
    LmmParams {
        num_forwards,
        num_factors: 2,
        tenors: (0..=num_forwards).map(years).collect(),
        accrual_factors: vec![1.0; num_forwards],
        displacements: vec![0.005; num_forwards],
        vol_times: vec![],
        vol_values: vec![
            (0..num_forwards)
                .map(|i| [0.15 - 0.002 * years(i), 0.05, 0.0])
                .collect(),
        ],
        initial_forwards: (0..num_forwards)
            .map(|i| 0.045 - 0.015 * (-years(i) / 4.0).exp())
            .collect(),
    }
}

fn bench_lmm_case(b: &mut criterion::Bencher<'_>, forwards: usize, steps: usize) {
    let process = LmmProcess::new(lmm_params(forwards));
    let scheme = LmmPredictorCorrector::new();
    let grid = TimeGrid::uniform(2.0, steps).expect("two-year LMM grid");
    process
        .validate_time_grid(&grid)
        .expect("all annual fixing knots represented");
    let mut work = vec![0.0; scheme.work_size(&process)];
    let z = [0.4_f64, -0.2];
    let initial = process.params().initial_forwards.clone();
    let mut path = || {
        // Retain the initial-state clone and work reset in the measured boundary.
        let mut x = initial.clone();
        work.fill(0.0);
        for step in 0..steps {
            scheme
                .step(
                    &process,
                    grid.get_time(step).expect("grid time"),
                    grid.get_dt(step).expect("grid step"),
                    &mut x,
                    black_box(&z),
                    &mut work,
                )
                .expect("valid simulation step");
        }
        assert!(x.iter().all(|value| value.is_finite()));
        x
    };
    assert_eq!(path().len(), forwards);
    b.iter(|| black_box(path()));
}

fn scaling_lmm_forwards(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_lmm_forwards_fixed_2y_8_steps");
    for &n in &[10_usize, 20, 40] {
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
            let mut params = lmm_params(forwards);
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
            params.validate().expect("valid LMM parameters");
            let process = LmmProcess::new(params);
            let scheme = LmmPredictorCorrector::new();
            let grid = TimeGrid::uniform(2.0, 8).expect("two-year LMM grid");
            process
                .validate_time_grid(&grid)
                .expect("exact model knots");
            let z = [0.4_f64, -0.2, 0.1];
            let mut work = vec![0.0; scheme.work_size(&process)];
            let path = |work: &mut [f64]| {
                let mut state = process.params().initial_forwards.clone();
                work.fill(0.0);
                for step in 0..grid.get_num_steps() {
                    scheme
                        .step(
                            &process,
                            grid.get_time(step).expect("grid time"),
                            grid.get_dt(step).expect("grid step"),
                            &mut state,
                            black_box(&z[..factors]),
                            work,
                        )
                        .expect("valid simulation step");
                }
                assert!(state.iter().all(|value| value.is_finite()));
                state
            };
            assert_eq!(path(&mut work).len(), forwards);
            b.iter(|| black_box(path(&mut work)));
        });
    }
    group.finish();
}

fn run_lmm_paths(params: &LmmParams, grid: &TimeGrid) -> OnlineStats {
    params.validate().expect("valid LMM caplet model");
    let process = LmmProcess::new(params.clone()).expect("valid LMM");
    process
        .validate_time_grid(grid)
        .expect("valid caplet simulation grid");
    let scheme = LmmPredictorCorrector::new();
    let root_rng = philox();
    let mut state = params.initial_forwards.clone();
    let mut work = vec![0.0; scheme.work_size(&process)];
    let mut z = vec![0.0; params.num_factors];
    let mut stats = OnlineStats::new();
    for path_id in 0..2_048 {
        let mut rng = root_rng.substream(path_id);
        state.copy_from_slice(&params.initial_forwards);
        work.fill(0.0);
        for step in 0..grid.get_num_steps() {
            rng.fill_std_normals(&mut z).expect("normal draws");
            scheme
                .step(
                    &process,
                    grid.get_time(step).expect("grid time"),
                    grid.get_dt(step).expect("grid step"),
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
        let params = lmm_params(40);
        let grid = TimeGrid::uniform(2.0, 8).expect("two-year LMM grid");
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
        b.iter(|| bs_price(black_box(&market)).expect("displaced Black call"));
    });
    group.finish();
}

/// Equicorrelated multi-asset GBM with exact correlated log steps.
fn multi_gbm(num_assets: usize) -> MultiGbmProcess {
    let params = (0..num_assets)
        .map(|i| GbmParams::new(RATE, DIV, VOL + 0.01 * i as f64).expect("valid GBM params"))
        .collect();
    let corr = (0..num_assets * num_assets)
        .map(|cell| {
            if cell % (num_assets + 1) == 0 {
                1.0
            } else {
                0.30
            }
        })
        .collect();
    MultiGbmProcess::new(params, Some(corr)).expect("valid multi-GBM")
}

fn scaling_multi_gbm_assets(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_multi_gbm_assets");
    for &n in &[2_usize, 5, 10] {
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let process = multi_gbm(n);
            let disc = ExactMultiGbm::new();
            let spots = vec![SPOT; n];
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
            assert_eq!(
                (
                    result.estimate.num_paths,
                    result.estimate.num_simulated_paths
                ),
                (2_000, 2_000)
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
            let mut normals = vec![0.0; 2 * n];
            philox()
                .fill_std_normals(&mut normals)
                .expect("normal draws");
            let mut out = vec![0.0; n];
            generator.generate(&normals, &mut out);
            assert!(out.iter().all(|value| value.is_finite()));
            b.iter(|| {
                generator.generate(black_box(&normals), &mut out);
                assert!(out[n - 1].is_finite());
                black_box(&out);
            });
        });
    }
    group.finish();
}

fn scaling_exact_gbm_steps(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_exact_gbm_steps");
    for &n in &[52_usize, 126, 252] {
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
