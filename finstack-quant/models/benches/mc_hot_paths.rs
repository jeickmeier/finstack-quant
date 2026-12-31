//! Serial Monte Carlo pricing, regression and rough-path workloads.
//!
//! Run with `mise run rust-bench-crate -- finstack-quant-models mc_hot_paths`.
//! Each selected case times one full price, one regression batch or one stepped
//! path. `mc_scaling` holds the path and step axes of the shared pricers.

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
use finstack_quant_models::monte_carlo::results::Sampling;
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::simulate::TimeGridSpec;
use finstack_quant_models::monte_carlo::traits::Discretization;
use finstack_quant_models::types::OptionType;
use finstack_quant_models::volatility::heston::HestonParams;
use std::hint::black_box;

fn serial_config(num_paths: usize, num_steps: usize) -> McEngineConfig {
    let mut config = McEngineConfig::uniform(num_paths, 1.0, num_steps, false, false)
        .expect("valid benchmark engine configuration");
    config.chunk_size = None;
    config
}

fn bench_european_pricer(c: &mut Criterion) {
    let mut group = c.benchmark_group("european_pricer");
    let num_paths = 10_000;
    group.throughput(Throughput::Elements(num_paths as u64));
    group.bench_with_input(BenchmarkId::new("paths", num_paths), &num_paths, |b, &n| {
        let process = GbmProcess::new(GbmParams::new(0.05, 0.02, 0.20).expect("valid GBM"));
        let payoff = European::new(OptionType::Call, 100.0, 1.0, 252).expect("valid payoff");
        let df = (-0.05_f64).exp();
        let pricer = EuropeanPricer::new(n, 42, false, false).expect("positive path count");
        // The pricer consumes its grid and builds its engine inside `price`,
        // so both are timed.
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
        let checked = price().expect("European price");
        let run = checked.run.as_ref().expect("European replay metadata");
        assert_eq!(run.seed, Some(42));
        assert!(!run.use_parallel && !run.antithetic);
        assert_eq!(run.num_steps, 252);
        assert_eq!(run.chunk_size, 156);
        assert!(checked.capture.is_none());
        assert_eq!(checked.estimate.sampling, Sampling::Independent);
        assert_eq!(
            (
                checked.estimate.num_paths,
                checked.estimate.num_simulated_paths
            ),
            (n, n)
        );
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
            let price = || pricer.price_american(&market);
            let checked = price().expect("LSMC price");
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
            assert_eq!(
                (
                    checked.estimate.num_paths,
                    checked.estimate.num_simulated_paths
                ),
                (5000, 10000)
            );
            assert_eq!(checked.exercise_boundary.len(), 11);
            for point in &checked.exercise_boundary {
                assert_eq!(point.continuation_coeffs.len(), 3);
            }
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
        let mut design = Vec::with_capacity(n * k);
        let mut y = Vec::with_capacity(n);
        for i in 0..n {
            let x = i as f64 / n as f64;
            design.extend([1.0, x, x * x]);
            y.push(1.0 + 7.0 * x + 3.0 * x * x);
        }
        let solve = || solve_least_squares(black_box(&design), black_box(&y), n, k);
        assert_eq!(solve().expect("quadratic solve").len(), k);
        b.iter(|| solve().expect("least-squares solve should succeed"));
    });
    group.finish();
}

#[derive(Clone, Copy)]
struct Regression {
    design: &'static [f64],
    y: &'static [f64],
}

impl Regression {
    fn solve(&self) -> finstack_quant_core::Result<Vec<f64>> {
        solve_least_squares(self.design, self.y, 4, 2)
    }
}

fn bench_regression_cases(c: &mut Criterion) {
    // One line fit in ordinary and extreme units, duplicate columns, and a
    // response one row short, which times the dimension error.
    const EXACT: Regression = Regression {
        design: &[1., 0., 1., 1., 1., 2., 1., 3.],
        y: &[2., 5., 8., 11.],
    };
    const SCALED: Regression = Regression {
        design: &[1e300, 0., 1e300, 1e300, 1e300, 2e300, 1e300, 3e300],
        y: &[2e300, 5e300, 8e300, 11e300],
    };
    const SINGULAR: Regression = Regression {
        design: &[1., 1., 2., 2., 3., 3., 4., 4.],
        y: &[4., 8., 12., 16.],
    };
    const INVALID: Regression = Regression {
        design: EXACT.design,
        y: &[2., 5., 8.],
    };
    const TINY: Regression = Regression {
        design: &[1e-300, -1e-300, 1e-300, 0., 1e-300, 1e-300, 1e-300, 2e-300],
        y: &[9e-300, 5e-300, 1e-300, -3e-300],
    };
    let mut group = c.benchmark_group("mc_remediation");
    for (name, sequence) in [
        ("exact", &[EXACT][..]),
        ("scaled", &[SCALED][..]),
        ("singular", &[SINGULAR][..]),
        ("invalid", &[INVALID][..]),
        ("mixed", &[EXACT, EXACT, SCALED, SINGULAR, INVALID][..]),
        ("held_out", &[INVALID, TINY, SINGULAR, EXACT, TINY][..]),
    ] {
        group.throughput(Throughput::Elements(sequence.len() as u64));
        group.bench_function(name, |b| {
            // Only the short response may fail.
            assert!(
                sequence
                    .iter()
                    .all(|input| input.solve().is_ok() == (input.y.len() == 4))
            );
            b.iter(|| {
                for input in black_box(sequence) {
                    drop(black_box(input.solve()));
                }
            });
        });
    }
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
        let payoff = European::new(OptionType::Call, 100.0, 1.0, 252).expect("valid payoff");
        let rng = PhiloxRng::with_stream(42, 0);
        let engine = McEngine::new(serial_config(n, 252));
        let df = (-0.03_f64).exp();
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
        assert_eq!((checked.num_paths, checked.num_simulated_paths), (n, n));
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
            let process = RoughHestonProcess::new(
                RoughHestonParams::new(
                    0.03,
                    0.0,
                    HurstExponent::new(0.1).expect("valid Hurst exponent"),
                    HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7).expect("valid Heston"),
                )
                .expect("valid rough Heston"),
            );
            let scheme = RoughHestonHybrid::new(&times, &process).expect("valid scheme");
            let mut work = vec![0.0; scheme.work_size(&process)];
            let z = [0.5_f64, -0.3, 0.2];
            let path = |work: &mut [f64]| {
                let mut x = [100.0_f64, 0.04];
                work.fill(0.0);
                for pair in times.windows(2) {
                    scheme
                        .step(&process, pair[0], pair[1] - pair[0], &mut x, &z, work)
                        .expect("valid simulation step");
                }
                x
            };
            let checked = path(&mut work);
            assert!(checked.iter().all(|value| value.is_finite()));
            assert!(work.iter().all(|value| value.is_finite()));
            assert_eq!(work.len(), n);
            b.iter(|| black_box(path(&mut work)));
        });
    }
    group.finish();
}

fn bench_hw1f_pricer(c: &mut Criterion) {
    let mut group = c.benchmark_group("hw1f_pricer");
    for num_paths in [1_000_usize, 5_000, 20_000] {
        group.throughput(Throughput::Elements(num_paths as u64));
        group.bench_with_input(BenchmarkId::new("paths", num_paths), &num_paths, |b, &n| {
            let process = HullWhite1FProcess::new(
                HullWhite1FParams::new(0.1, 0.01, 0.03).expect("valid Hull-White parameters"),
            );
            let disc = ExactHullWhite1F::new();
            let payoff =
                European::on_short_rate(OptionType::Call, 0.03, 1.0, 252).expect("valid payoff");
            let rng = PhiloxRng::with_stream(42, 0);
            let engine = McEngine::new(serial_config(n, 252));
            let df = (-0.03_f64).exp();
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
            assert_eq!((checked.num_paths, checked.num_simulated_paths), (n, n));
            b.iter(price);
        });
    }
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
                    seed: 42,
                    replicates: 16,
                    points_per_replicate: points / 16,
                    construction: if bridge {
                        SobolConstruction::BrownianBridge
                    } else {
                        SobolConstruction::Chronological
                    },
                }),
            };
            config.validate().expect("supported Sobol configuration");
            let pricer = PathDependentPricer::new(config);
            let price = || {
                // The pricer consumes its grid, so building it is timed.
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
                        (-0.05_f64).exp(),
                    )
                    .expect("supported Sobol Asian price")
                    .estimate
            };
            let checked = price();
            assert_eq!(
                (checked.num_paths, checked.num_simulated_paths),
                (16, points)
            );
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
    bench_regression_cases,
    bench_heston_qe_pricer,
    bench_rough_heston_step,
    bench_hw1f_pricer,
    bench_sobol_bridge_price
);
criterion_main!(benches);
