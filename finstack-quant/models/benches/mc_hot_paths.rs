//! Checked serial Monte Carlo pricing, regression and rough-path workloads.
//!
//! Run with `mise run rust-bench-crate -- finstack-quant-models mc_hot_paths`.
//! Selected cases validate untimed outputs before entering the original timed
//! full-pricing or direct-step boundary. See `benches/README.md` for counts.

#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]

#[path = "support/mc_reference.rs"]
mod mc_reference;
use finstack_quant_models::monte_carlo::results::Sampling;
use mc_reference::{check_sample, preflight, reference};

#[path = "support/validity.rs"]
mod validity;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::fractional::HurstExponent;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_models::monte_carlo::discretization::exact_hw1f::ExactHullWhite1F;
use finstack_quant_models::monte_carlo::discretization::qe_heston::QeHeston;
use finstack_quant_models::monte_carlo::discretization::rough_heston::RoughHestonHybrid;
use finstack_quant_models::monte_carlo::engine::{McEngine, McEngineConfig, McPricingInputs};
use finstack_quant_models::monte_carlo::payoff::asian::{Asian, AveragingMethod};
use finstack_quant_models::monte_carlo::payoff::vanilla::European;
use finstack_quant_models::monte_carlo::pricer::european::EuropeanPricer;
use finstack_quant_models::monte_carlo::pricer::lsmc::{LsmcPricer, LsmcSettings};
use finstack_quant_models::monte_carlo::pricer::lsq::solve_least_squares;
use finstack_quant_models::monte_carlo::pricer::path_dependent::{
    PathDependentPricer, PathDependentPricerConfig, SobolConstruction, SobolProfile,
};
use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use finstack_quant_models::monte_carlo::process::heston::HestonProcess;
use finstack_quant_models::monte_carlo::process::heston::HestonProcessParams;
use finstack_quant_models::monte_carlo::process::ou::{HullWhite1FParams, HullWhite1FProcess};
use finstack_quant_models::monte_carlo::process::rough_heston::{
    RoughHestonParams, RoughHestonProcess,
};
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::simulate::TimeGridSpec;
use finstack_quant_models::monte_carlo::traits::Discretization;
use finstack_quant_models::types::OptionType;
use finstack_quant_models::volatility::heston::HestonParams;
use std::hint::black_box;
use validity::{
    check_against_reference, check_bermudan, check_estimate, check_gbm, check_heston, check_lsq,
    check_repeat, check_rough_first_step,
};

fn serial_config(num_paths: usize, num_steps: usize) -> McEngineConfig {
    let mut config = McEngineConfig::uniform(num_paths, 1.0, num_steps)
        .expect("valid benchmark engine configuration")
        .parallel(false)
        .antithetic(false);
    config.chunk_size = None;
    config
}

fn bench_european_pricer(c: &mut Criterion) {
    let mut group = c.benchmark_group("european_pricer");
    let num_paths = 10_000;
    group.throughput(Throughput::Elements(num_paths as u64));
    group.bench_with_input(BenchmarkId::new("paths", num_paths), &num_paths, |b, &n| {
        let process = GbmProcess::new(GbmParams::new(0.05, 0.02, 0.20).expect("valid GBM"));
        let payoff = European::new(OptionType::Call, 100.0, 1.0, 252);
        let df = 0.951_229_424_500_714;
        let pricer = EuropeanPricer::new(n)
            .expect("positive path count")
            .with_seed(42)
            .with_parallel(false);
        // The public pricer creates its fixed-count, no-capture engine inside
        // price. Keep grid construction timed, as in the original workload.
        let price = || {
            pricer.price(
                &process,
                100.0,
                TimeGrid::uniform(1.0, 252).expect("valid time grid"),
                &payoff,
                Currency::USD,
                df,
            )
        };
        let checked = preflight("european_pricer/paths/10000", price).expect("European price");
        let run = checked.run.as_ref().expect("European replay metadata");
        assert_eq!(run.seed, Some(42));
        assert!(!run.use_parallel && !run.antithetic);
        assert_eq!(run.num_steps, 252);
        assert_eq!(run.chunk_size, 156);
        assert!(checked.capture.is_none());
        assert_eq!(checked.estimate.sampling, Sampling::Independent);
        check_estimate(&checked.estimate, 10000, 10000);
        check_gbm(&checked.estimate);
        check_sample(&checked.estimate, reference().european);
        check_repeat(&checked.estimate, &price().unwrap().estimate);
        b.iter(|| black_box(price().expect("European price")).estimate);
    });
    group.finish();
}

fn bench_lsmc_pricer(c: &mut Criterion) {
    let mut group = c.benchmark_group("lsmc_pricer");
    let num_estimators = 5_000;
    group.throughput(Throughput::Elements((4 * num_estimators) as u64));
    group.bench_with_input(
        BenchmarkId::new("estimators", "5000_per_stage_physical_paths_20000"),
        &num_estimators,
        |b, &n| {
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
            let price = || pricer.price_american(&market);
            let checked = preflight(
                "lsmc_pricer/estimators/5000_per_stage_physical_paths_20000",
                price,
            )
            .expect("LSMC price");
            let reference = reference();
            assert_eq!(pricer.settings().seed, 42);
            assert_eq!(
                (checked.training_groups, checked.training_simulated_paths),
                (5000, 10000)
            );
            assert_eq!(checked.pricing_start, Some(5000));
            assert!(
                checked.capture.is_none()
                    && !checked.exercised_at_start
                    && checked.deterministic_step.is_none()
            );
            assert_eq!(checked.basis_degree, 2);
            assert_eq!(checked.rank_tolerance, 1e-10);
            assert_eq!(checked.estimate.sampling, Sampling::Antithetic);
            check_estimate(&checked.estimate, 5000, 10000);
            check_bermudan(&checked.estimate);
            check_sample(&checked.estimate, reference.bermudan);
            assert_eq!(checked.exercise_boundary.len(), 11);
            for (point, expected) in checked.exercise_boundary.iter().zip(reference.exercise) {
                assert_eq!(
                    [
                        point.step,
                        point.itm_paths,
                        point.itm_groups,
                        point.exercised_paths
                    ],
                    expected
                );
                assert!(!point.continue_only);
                assert_eq!(point.continuation_coeffs.len(), 3);
            }
            let repeat = price().unwrap();
            check_repeat(&checked.estimate, &repeat.estimate);
            assert_eq!(checked.exercise_boundary, repeat.exercise_boundary);
            b.iter(|| black_box(price().expect("LSMC price")).estimate);
        },
    );
    group.finish();
}

fn bench_lsq_regression(c: &mut Criterion) {
    let mut group = c.benchmark_group("lsq_regression");
    let n = 500;
    group.throughput(Throughput::Elements(n as u64));
    group.bench_with_input(BenchmarkId::new("observations", n), &n, |b, &n| {
        let k = 3; // Quadratic basis: {1, x, x^2}.
        let (design, y): (Vec<f64>, Vec<f64>) =
            serde_json::from_str(include_str!("support/quadratic500.json"))
                .expect("frozen design and response");
        let solve = || solve_least_squares(black_box(&design), black_box(&y), n, k);
        let checked = preflight("lsq_regression/observations/500", solve).expect("quadratic solve");
        check_lsq(&checked, &reference().quadratic, &design, &y);
        assert_eq!(
            checked,
            solve().unwrap(),
            "deterministic regression must repeat"
        );
        b.iter(|| solve().expect("least-squares solve should succeed"));
    });
    group.finish();
}

fn bench_heston_qe_pricer(c: &mut Criterion) {
    let mut group = c.benchmark_group("heston_qe_pricer");
    let num_paths = 5_000;
    group.throughput(Throughput::Elements(num_paths as u64));
    group.bench_with_input(BenchmarkId::new("paths", num_paths), &num_paths, |b, &n| {
        let params =
            HestonProcessParams::new(0.03, 0.0, 2.0, 0.04, 0.3, -0.7, 0.04).expect("valid Heston");
        let process = HestonProcess::new(params);
        let disc = QeHeston::new();
        let payoff = European::new(OptionType::Call, 100.0, 1.0, 252);
        let rng = PhiloxRng::new(42);
        let engine = McEngine::new(serial_config(n, 252));
        let df = 0.970_445_533_548_508_2;
        let price = || {
            engine
                .price(McPricingInputs {
                    rng: &rng,
                    process: &process,
                    disc: &disc,
                    initial_state: &[100.0, 0.04],
                    payoff: &payoff,
                    currency: Currency::USD,
                    discount_factor: df,
                })
                .expect("Heston QE pricing should succeed")
                .estimate
        };
        let checked = price();
        check_estimate(&checked, n, n);
        check_repeat(&checked, &price());
        check_heston(&checked);
        b.iter(price);
    });
    group.finish();
}

fn bench_rough_heston_step(c: &mut Criterion) {
    let mut group = c.benchmark_group("rough_heston_step");
    for &num_steps in &[100_usize, 252] {
        group.throughput(Throughput::Elements(
            (num_steps * (num_steps + 1) / 2) as u64,
        ));
        group.bench_with_input(BenchmarkId::new("steps", num_steps), &num_steps, |b, &n| {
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
            let scheme = RoughHestonHybrid::new(&times, 0.1).expect("valid scheme");
            let mut work = vec![0.0; scheme.work_size(&process)];
            let z = [0.5_f64, -0.3, 0.2];
            let mut first = [100.0_f64, 0.04];
            scheme
                .step(&process, 0.0, dt, &mut first, &z, &mut work)
                .expect("valid simulation step");
            check_rough_first_step(&first, n);
            let path = |work: &mut [f64]| {
                let mut x = [100.0_f64, 0.04];
                work.fill(0.0);
                let mut t = 0.0;
                for _ in 0..n {
                    scheme
                        .step(&process, t, dt, &mut x, &z, work)
                        .expect("valid simulation step");
                    t += dt;
                }
                x
            };
            let checked = path(&mut work);
            assert!(checked.iter().all(|value| value.is_finite()));
            assert!(checked[0] > 0.0 && checked[1] >= 0.0);
            assert!(work.iter().all(|value| value.is_finite()));
            assert_eq!(work[2 * n], n as f64);
            assert_eq!(checked.map(f64::to_bits), path(&mut work).map(f64::to_bits));
            b.iter(|| black_box(path(&mut work)));
        });
    }
    group.finish();
}

fn bench_hw1f_pricer(c: &mut Criterion) {
    let mut group = c.benchmark_group("hw1f_pricer");
    let num_paths = 20_000;
    group.throughput(Throughput::Elements(num_paths as u64));
    group.bench_with_input(BenchmarkId::new("paths", num_paths), &num_paths, |b, &n| {
        let process = HullWhite1FProcess::new(
            HullWhite1FParams::new(0.1, 0.01, 0.03).expect("valid Hull-White parameters"),
        );
        let disc = ExactHullWhite1F::new();
        let payoff = European::new(OptionType::Call, 0.03, 1.0, 252);
        let rng = PhiloxRng::new(42);
        let engine = McEngine::new(serial_config(n, 252));
        let df = 0.970_445_533_548_508_2;
        let price = || {
            engine
                .price(McPricingInputs {
                    rng: &rng,
                    process: &process,
                    disc: &disc,
                    initial_state: &[0.03],
                    payoff: &payoff,
                    currency: Currency::USD,
                    discount_factor: df,
                })
                .expect("Hull-White pricing should succeed")
                .estimate
        };
        let checked = price();
        check_estimate(&checked, n, n);
        check_repeat(&checked, &price());
        // Synthetic call on r_T with a scalar discount multiplier. Its exact
        // normal-call expectation at mean=strike is df*Std[r_T]/sqrt(2*pi).
        check_against_reference(&checked, 0.003_685_770_576_764_390_3, 0.000_19, 0.000_05);
        b.iter(price);
    });
    group.finish();
}

fn bench_sobol_bridge_price(c: &mut Criterion) {
    let mut group = c.benchmark_group("sobol_bridge_price");
    let cases = [
        ("arithmetic_uniform8_points4096", 8, 4_096, false, true),
        ("arithmetic_uniform32_points4096", 32, 4_096, false, true),
        ("arithmetic_uniform40_points4096", 40, 4_096, false, true),
        ("arithmetic_uniform32_points16384", 32, 16_384, false, true),
        ("arithmetic_irregular17_points4096", 17, 4_096, true, true),
        (
            "arithmetic_uniform32_points4096_no_bridge",
            32,
            4_096,
            false,
            false,
        ),
    ];
    for (id, steps, points, irregular, bridge) in cases {
        // Units are dependent Sobol points, not IID estimators. Each case uses
        // sixteen fixed-seed permutations, with 256 or 1024 points per scramble.
        group.throughput(Throughput::Elements(points as u64));
        group.bench_function(id, |b| {
            let process = GbmProcess::new(GbmParams::new(0.05, 0.02, 0.20).expect("valid GBM"));
            let payoff = Asian::new(
                OptionType::Call,
                100.0,
                1.0,
                AveragingMethod::Arithmetic,
                (1..=steps).collect(),
            )
            .expect("post-step Asian fixing schedule");
            let config = PathDependentPricerConfig {
                num_paths: points,
                seed: 42,
                use_parallel: false,
                chunk_size: 256,
                capture: None,
                steps_per_year: 252.0,
                min_steps: 8,
                antithetic: false,
                sobol: Some(SobolProfile {
                    seed: 42, replicates: 16, points_per_replicate: points/16,
                    construction: if bridge { SobolConstruction::BrownianBridge } else { SobolConstruction::Chronological }
                }),
            };
            config
                .validate()
                .expect("supported frozen Sobol configuration");
            let pricer = PathDependentPricer::new(config);
            let price = || {
                // Keep construction of the consumed grid inside the full price
                // boundary, including any future grid-owned preparation.
                let grid = if irregular {
                    TimeGrid::from_times(
                        (0..=steps)
                            .map(|i| (i * i) as f64 / (steps * steps) as f64)
                            .collect(),
                    )
                    .expect("irregular grid")
                } else {
                    TimeGrid::uniform(1.0, steps).expect("uniform grid")
                };
                pricer
                    .price(
                        &process,
                        100.0,
                        grid,
                        &payoff,
                        Currency::USD,
                        0.951_229_424_500_714,
                    )
                    .expect("supported Sobol Asian price").estimate
            };
            let checked = price();
            assert_eq!((checked.num_paths,checked.num_simulated_paths),(16,points));
            assert_eq!(checked.mean.currency(),Currency::USD);
            assert!(checked.mean.amount().is_finite() && checked.mean.amount()>0.0);
            assert!(checked.stderr.is_none() && checked.ci_95.is_none() && checked.std_dev.is_none());
            assert!(matches!(checked.sampling, finstack_quant_models::monte_carlo::results::Sampling::Sobol { replicate_std_dev, .. } if replicate_std_dev > 0.0));
            // NumPy 450,000 independent GBM draws per averaging grid.
            // Bounds are below five IID standard errors at each point count.
            let target=match steps {8=>5.717_58,17=>3.862_77,32=>5.306_21,40=>5.257_20,_=>unreachable!("Asian grid")};
            let tolerance=match points {4096=>0.42,16384=>0.21,_=>unreachable!("Sobol size")};
            assert!((checked.mean.amount()-target).abs()<=tolerance);
            drop(checked);
            b.iter(|| black_box(price()));
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_european_pricer,
    bench_lsmc_pricer,
    bench_lsq_regression,
    mc_reference::bench_regression_cases,
    bench_heston_qe_pricer,
    bench_rough_heston_step,
    bench_hw1f_pricer,
    bench_sobol_bridge_price
);
criterion_main!(benches);
