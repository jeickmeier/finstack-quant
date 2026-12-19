//! Benchmarks for credit correlation copulas, portfolio loss MC, structural credit,
//! pool default/prepayment models, toggle exercise, workout LGD, and recovery waterfalls.
//!
//! Fixtures and numerical/determinism preflights run only for selected
//! Criterion cases, outside `b.iter`.

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::math::integration::GaussHermiteQuadrature;
use finstack_quant_core::math::stats::mean;
use finstack_quant_models::correlation::{
    Copula, CopulaSpec, CreditExposure, GaussianCopula, PortfolioLossConfig, PortfolioLossResult,
    PreparedMarginal, RandomFactorLoadingCopula, RecoverySpec, StudentTCopula,
    TwoFactorGaussianCopula, simulate_portfolio_loss,
};
use finstack_quant_models::credit::lgd::{
    CollateralPiece, WorkoutCollateralType, WorkoutCosts, WorkoutLgd,
};
use finstack_quant_models::credit::pool::{
    PerNameCopulaDefault, StochasticDefault, StochasticDefaultSpec, StochasticPrepaySpec,
    StochasticPrepayment,
};
use finstack_quant_models::credit::recovery_waterfall::{RecoveryClaim, allocate_recovery};
use finstack_quant_models::credit::{
    AssetDynamics, CreditState, MertonBarrierType, MertonModel, ToggleExerciseModel,
};
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::RandomStream;
use nalgebra::DVector;
use std::hint::black_box;

const PORTFOLIO_NAMES: usize = 125;
const PORTFOLIO_PATHS: usize = 5_000;
const SEED: u64 = 42;

// Offline controls. Reflection principle for the flat Merton barrier, NumPy
// 60-node Gauss-Hermite integration of monthly CPR shocks and discounted
// collateral balances at every workout EAD. Tolerances allow rounding and
// the production quadrature's finite order.
#[derive(serde::Deserialize)]
struct PoolControls {
    merton: Vec<[f64; 2]>,
    smm: Vec<f64>,
    workout: Vec<[f64; 3]>,
}

fn pool_controls() -> PoolControls {
    serde_json::from_str(include_str!("support/pool.json")).expect("independent credit controls")
}

fn build_portfolio_exposures() -> Vec<CreditExposure> {
    (0..PORTFOLIO_NAMES)
        .map(|i| CreditExposure {
            id: format!("name_{i:03}"),
            notional: 1_000_000.0 + (i % 5) as f64 * 250_000.0,
            default_probability: 0.01 + 0.0006 * i as f64,
            lgd: 0.60,
            factor_loadings: vec![0.45, 0.25],
        })
        .collect()
}

fn check_portfolio_loss_result(
    res: &PortfolioLossResult,
    repeat: &PortfolioLossResult,
    expected: f64,
    tolerance: f64,
) {
    assert_eq!(res.losses.len(), PORTFOLIO_PATHS);
    assert!(res.losses.iter().all(|&l| l.is_finite() && l >= 0.0));
    assert!(res.expected_loss.is_finite() && res.expected_loss >= 0.0);
    assert!(res.var.is_finite() && res.expected_shortfall.is_finite());
    assert!(res.expected_loss <= res.var + 1e-6);
    assert!(res.var <= res.expected_shortfall + 1e-6);
    assert!(res.expected_shortfall <= 187_500_000.0 + 1e-6);
    assert!((res.expected_loss - expected).abs() <= tolerance);
    assert_eq!(res.expected_loss.to_bits(), repeat.expected_loss.to_bits());
    assert_eq!(res.var.to_bits(), repeat.var.to_bits());
    assert_eq!(
        res.expected_shortfall.to_bits(),
        repeat.expected_shortfall.to_bits()
    );
    assert!(
        res.losses
            .iter()
            .map(|v| v.to_bits())
            .eq(repeat.losses.iter().map(|v| v.to_bits()))
    );
}

fn copula_pds_fixture() -> (Vec<f64>, f64, f64) {
    let pds: Vec<f64> = (0..PORTFOLIO_NAMES)
        .map(|i| 0.01 + 0.0008 * i as f64)
        .collect();
    (pds, 0.0596, 0.30_f64)
}

fn bench_copula_conditional_pd(c: &mut Criterion) {
    let mut group = c.benchmark_group("copula_conditional_pd");
    group.throughput(Throughput::Elements(PORTFOLIO_NAMES as u64));

    group.bench_function("gaussian_125", |b| {
        let (pds, avg_pd, rho) = copula_pds_fixture();
        let copula = GaussianCopula::new();
        let spec = CopulaSpec::gaussian();
        let rule = GaussHermiteQuadrature::new(20).expect("Gauss-Hermite rule");
        let prepared: Vec<_> = pds
            .iter()
            .map(|&pd| spec.prepare_marginal(pd).expect("gaussian threshold"))
            .collect();
        let eval = |marginals: &[PreparedMarginal]| -> f64 {
            let law = spec.prepare(rho).expect("valid calibrated copula");
            rule.integrate(|z| {
                let node = law.condition(&[z]).expect("valid factor node");
                let probabilities = DVector::from_iterator(
                    marginals.len(),
                    marginals
                        .iter()
                        .map(|&marginal| node.probability(marginal).expect("valid copula inputs")),
                );
                Ok(probabilities.mean())
            })
            .expect("gaussian copula integrate")
        };
        let first = eval(&prepared);
        let second = eval(&prepared);
        assert!(first.is_finite() && (0.0..=1.0).contains(&first));
        assert!((first - avg_pd).abs() < 1e-3);
        assert!(
            copula
                .conditional_default_prob_prepared(prepared[62], &[-1.5], rho)
                .expect("valid copula inputs")
                > copula
                    .conditional_default_prob_prepared(prepared[62], &[1.5], rho)
                    .expect("valid copula inputs"),
            "Gaussian conditional PD must decrease as systematic factor increases"
        );
        assert_eq!(first.to_bits(), second.to_bits());

        b.iter(|| black_box(eval(black_box(&prepared))));
    });

    group.bench_function("student_t_125", |b| {
        let (pds, avg_pd, rho) = copula_pds_fixture();
        let copula = StudentTCopula::new(5.0).expect("valid Student-t copula");
        let spec = CopulaSpec::student_t(5.0).expect("valid Student-t spec");
        let rule = GaussHermiteQuadrature::new(20).expect("Gauss-Hermite rule");
        let mixing = StudentTCopula::mixing_quadrature(5.0, 20).expect("mixing quadrature");
        let weights =
            DVector::from_iterator(mixing.len(), mixing.iter().map(|&(_, weight)| weight));
        let prepared: Vec<_> = pds
            .iter()
            .map(|&pd| spec.prepare_marginal(pd).expect("student-t threshold"))
            .collect();
        let eval = |marginals: &[PreparedMarginal]| -> f64 {
            let law = spec.prepare(rho).expect("valid calibrated copula");
            let conditional = DVector::from_iterator(
                mixing.len(),
                mixing.iter().map(|&(scale, _)| {
                    rule.integrate(|z| {
                        let node = law.condition(&[z, scale]).expect("valid factor node");
                        let probabilities = DVector::from_iterator(
                            marginals.len(),
                            marginals.iter().map(|&marginal| {
                                node.probability(marginal).expect("valid copula inputs")
                            }),
                        );
                        Ok(probabilities.mean())
                    })
                    .expect("Student-t copula integrate")
                }),
            );
            weights.dot(&conditional)
        };
        let first = eval(&prepared);
        let second = eval(&prepared);
        assert!(first.is_finite() && (0.0..=1.0).contains(&first));
        assert!((first - avg_pd).abs() < 5e-3);
        assert!(
            copula
                .conditional_default_prob_prepared(prepared[62], &[-1.5, 1.0], rho)
                .expect("valid copula inputs")
                > copula
                    .conditional_default_prob_prepared(prepared[62], &[1.5, 1.0], rho)
                    .expect("valid copula inputs"),
            "Student-t conditional PD must decrease as systematic factor increases"
        );
        assert_eq!(first.to_bits(), second.to_bits());

        b.iter(|| black_box(eval(black_box(&prepared))));
    });

    group.bench_function("rfl_125", |b| {
        let (pds, avg_pd, rho) = copula_pds_fixture();
        let copula = RandomFactorLoadingCopula::new(0.15).expect("valid RFL copula");
        let spec = CopulaSpec::random_factor_loading(0.15).expect("valid volatility");
        let rule = GaussHermiteQuadrature::new(20).expect("Gauss-Hermite rule");
        let prepared: Vec<_> = pds
            .iter()
            .map(|&pd| spec.prepare_marginal(pd).expect("RFL threshold"))
            .collect();
        let eval = |marginals: &[PreparedMarginal]| -> f64 {
            let law = spec.prepare(rho).expect("valid calibrated copula");
            rule.integrate(|eta| {
                rule.integrate(|z| {
                    let node = law.condition(&[z, eta]).expect("valid factor node");
                    let probabilities = DVector::from_iterator(
                        marginals.len(),
                        marginals.iter().map(|&marginal| {
                            node.probability(marginal).expect("valid copula inputs")
                        }),
                    );
                    Ok(probabilities.mean())
                })
            })
            .expect("RFL copula integrate")
        };
        let first = eval(&prepared);
        let second = eval(&prepared);
        assert!(first.is_finite() && (0.0..=1.0).contains(&first));
        assert!((first - avg_pd).abs() < 1e-2);
        assert!(
            copula
                .conditional_default_prob_prepared(prepared[62], &[-1.5, 0.0], rho)
                .expect("valid copula inputs")
                > copula
                    .conditional_default_prob_prepared(prepared[62], &[1.5, 0.0], rho)
                    .expect("valid copula inputs"),
            "RFL conditional PD must decrease as market factor increases"
        );
        assert_eq!(first.to_bits(), second.to_bits());

        b.iter(|| black_box(eval(black_box(&prepared))));
    });

    group.bench_function("two_factor_gaussian_125", |b| {
        let (pds, avg_pd, rho) = copula_pds_fixture();
        let copula = TwoFactorGaussianCopula::new(0.4).expect("valid share");
        let spec = CopulaSpec::two_factor_gaussian(0.4).expect("valid share");
        let rule = GaussHermiteQuadrature::new(10).expect("Gauss-Hermite rule");
        let prepared: Vec<_> = pds
            .iter()
            .map(|&pd| spec.prepare_marginal(pd).expect("multi-factor threshold"))
            .collect();
        let eval = |marginals: &[PreparedMarginal]| -> f64 {
            let law = spec.prepare(rho).expect("valid calibrated copula");
            rule.integrate(|z1| {
                rule.integrate(|z2| {
                    let node = law.condition(&[z1, z2]).expect("valid factor node");
                    let probabilities = DVector::from_iterator(
                        marginals.len(),
                        marginals.iter().map(|&marginal| {
                            node.probability(marginal).expect("valid copula inputs")
                        }),
                    );
                    Ok(probabilities.mean())
                })
            })
            .expect("multi-factor copula integrate")
        };
        let first = eval(&prepared);
        let second = eval(&prepared);
        assert!(first.is_finite() && (0.0..=1.0).contains(&first));
        assert!((first - avg_pd).abs() < 1e-2);
        assert!(
            copula
                .conditional_default_prob_prepared(prepared[62], &[-1.5, -1.5], rho)
                .expect("valid copula inputs")
                > copula
                    .conditional_default_prob_prepared(prepared[62], &[1.5, 1.5], rho)
                    .expect("valid copula inputs"),
            "Two-factor Gaussian conditional PD must decrease as systematic factors increase"
        );
        assert_eq!(first.to_bits(), second.to_bits());

        b.iter(|| black_box(eval(black_box(&prepared))));
    });

    group.finish();
}

// Notional-weighted Bernoulli loss at 60% LGD. Fixed sampling budgets
// use under six standard errors from 200,000 independent NumPy draws
// of the Gaussian and five-d.f. t copulas, scaled to 5,000 paths.
fn bench_portfolio_loss_mc(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_loss_mc");
    group.throughput(Throughput::Elements(PORTFOLIO_PATHS as u64));

    group.bench_function("125x5000_gaussian_serial", |b| {
        let exposures = build_portfolio_exposures();
        let cfg = PortfolioLossConfig {
            num_paths: PORTFOLIO_PATHS,
            seed: SEED,
            confidence: 0.99,
            copula: CopulaSpec::gaussian(),
            recovery_factor_index: None,
        };
        let serial_pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("single-thread rayon pool");

        let ser1 = serial_pool
            .install(|| simulate_portfolio_loss(&exposures, &cfg, None))
            .expect("serial portfolio loss");
        let par1 = simulate_portfolio_loss(&exposures, &cfg, None).expect("parallel check");
        check_portfolio_loss_result(&ser1, &par1, 5_332_500.0, 580_000.0);
        b.iter(|| {
            black_box(
                serial_pool
                    .install(|| {
                        simulate_portfolio_loss(black_box(&exposures), black_box(&cfg), None)
                    })
                    .expect("bench: gaussian serial portfolio loss"),
            )
        });
    });

    group.bench_function("125x5000_gaussian_parallel", |b| {
        let exposures = build_portfolio_exposures();
        let cfg = PortfolioLossConfig {
            num_paths: PORTFOLIO_PATHS,
            seed: SEED,
            confidence: 0.99,
            copula: CopulaSpec::gaussian(),
            recovery_factor_index: None,
        };
        let serial_pool = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("single-thread rayon pool");

        let par1 = simulate_portfolio_loss(&exposures, &cfg, None).expect("parallel loss");
        let ser1 = serial_pool
            .install(|| simulate_portfolio_loss(&exposures, &cfg, None))
            .expect("serial check");
        check_portfolio_loss_result(&par1, &ser1, 5_332_500.0, 580_000.0);
        b.iter(|| {
            black_box(
                simulate_portfolio_loss(black_box(&exposures), black_box(&cfg), None)
                    .expect("bench: gaussian parallel portfolio loss"),
            )
        });
    });

    group.bench_function("125x5000_student_t_parallel", |b| {
        let exposures = build_portfolio_exposures();
        let cfg = PortfolioLossConfig {
            num_paths: PORTFOLIO_PATHS,
            seed: SEED,
            confidence: 0.99,
            copula: CopulaSpec::student_t(5.0).expect("valid Student-t spec"),
            recovery_factor_index: None,
        };

        let res1 = simulate_portfolio_loss(&exposures, &cfg, None).expect("student-t loss");
        let res2 = simulate_portfolio_loss(&exposures, &cfg, None).expect("student-t loss repeat");
        check_portfolio_loss_result(&res1, &res2, 5_332_500.0, 790_000.0);
        b.iter(|| {
            black_box(
                simulate_portfolio_loss(black_box(&exposures), black_box(&cfg), None)
                    .expect("bench: student-t portfolio loss"),
            )
        });
    });

    group.bench_function("125x5000_corr_recovery_parallel", |b| {
        let exposures = build_portfolio_exposures();
        let recovery = RecoverySpec::market_correlated(0.40, 0.25, 0.40).expect("valid recovery");
        let cfg = PortfolioLossConfig {
            num_paths: PORTFOLIO_PATHS,
            seed: SEED,
            confidence: 0.99,
            copula: CopulaSpec::gaussian(),
            recovery_factor_index: Some(0),
        };

        let res1 =
            simulate_portfolio_loss(&exposures, &cfg, Some(&recovery)).expect("corr recovery loss");
        let res2 = simulate_portfolio_loss(&exposures, &cfg, Some(&recovery))
            .expect("corr recovery repeat");
        // 60-node Gaussian integration of the logistic-normal recovery,
        // first coupled to defaults and then independent of them.
        check_portfolio_loss_result(&res1, &res2, 5_833_530.91, 580_000.0);
        assert!(res1.expected_loss > 5_173_110.60);
        b.iter(|| {
            black_box(
                simulate_portfolio_loss(
                    black_box(&exposures),
                    black_box(&cfg),
                    Some(black_box(&recovery)),
                )
                .expect("bench: corr recovery portfolio loss"),
            )
        });
    });

    group.finish();
}

fn bench_merton_credit(c: &mut Criterion) {
    let mut group = c.benchmark_group("merton_credit");

    // 1. calibrate_from_equity_64
    group.throughput(Throughput::Elements(64));
    group.bench_function("calibrate_from_equity_64", |b| {
        let firms: Vec<(f64, f64, f64)> = (0..64)
            .map(|i| {
                let equity = 40.0 + i as f64 * 2.0;
                let equity_vol = 0.25 + (i % 10) as f64 * 0.02;
                let debt = 60.0 + (i % 8) as f64 * 5.0;
                (equity, equity_vol, debt)
            })
            .collect();

        let cal_all = |xs: &[(f64, f64, f64)]| -> Vec<MertonModel> {
            xs.iter()
                .map(|&(e, se, debt)| {
                    MertonModel::from_equity(e, se, debt, 0.04, 0.01, 1.0)
                        .expect("Merton calibration")
                })
                .collect()
        };

        let models1 = cal_all(&firms);
        let models2 = cal_all(&firms);
        for ((m1, m2), &(e, se, _)) in models1.iter().zip(&models2).zip(&firms) {
            let (e_rt, se_rt) = m1.implied_equity(1.0).expect("implied equity");
            let (e_rt2, se_rt2) = m2.implied_equity(1.0).expect("implied equity repeat");
            assert!((e_rt - e).abs() <= 1e-5 * e);
            assert!((se_rt - se).abs() <= 1e-5 * se);
            assert_eq!(e_rt.to_bits(), e_rt2.to_bits());
            assert_eq!(se_rt.to_bits(), se_rt2.to_bits());
        }

        b.iter(|| black_box(cal_all(black_box(&firms))));
    });

    // 2. default_prob_term_20
    group.throughput(Throughput::Elements(20));
    group.bench_function("default_prob_term_20", |b| {
        let model = MertonModel::new(
            100.0,
            0.25,
            75.0,
            0.04,
            Some(0.01),
            Some(MertonBarrierType::FirstPassage {
                barrier_growth_rate: 0.0,
            }),
            Some(AssetDynamics::GeometricBrownian),
        )
        .expect("valid first-passage Merton model");
        let horizons: Vec<f64> = (1..=20).map(|k| k as f64 * 0.5).collect();

        let pds1 = model
            .default_probabilities(&horizons)
            .expect("Merton term PDs");
        let pds2 = model
            .default_probabilities(&horizons)
            .expect("Merton term PDs repeat");
        assert_eq!(pds1.len(), 20);
        assert!(pds1.iter().all(|&p| p.is_finite() && p > 0.0 && p < 1.0));
        assert!(pds1.windows(2).all(|w| w[1] >= w[0]));
        let reference = pool_controls().merton;
        assert_eq!(pds1.len(), reference.len());
        for (&fp_pd, [terminal_pd, first_passage_pd]) in pds1.iter().zip(reference) {
            assert!(fp_pd > terminal_pd);
            assert!((fp_pd - first_passage_pd).abs() < 1e-10);
        }
        assert!(
            pds1.iter()
                .map(|v| v.to_bits())
                .eq(pds2.iter().map(|v| v.to_bits()))
        );

        b.iter(|| {
            black_box(
                model
                    .default_probabilities(black_box(&horizons))
                    .expect("bench: Merton term PDs"),
            )
        });
    });

    // 3. simulate_2000x52
    group.throughput(Throughput::Elements(2_000));
    group.bench_function("simulate_2000x52", |b| {
        let model = MertonModel::new(100.0, 0.25, 75.0, 0.04, Some(0.01), None, None)
            .expect("valid Merton model");

        let p1 = model
            .simulate_paths(2_000, 52, 1.0, SEED, true)
            .expect("Merton simulate");
        let p2 = model
            .simulate_paths(2_000, 52, 1.0, SEED, true)
            .expect("Merton simulate repeat");
        assert_eq!(p1.num_paths, 2_000);
        assert_eq!(p1.num_steps, 52);
        assert_eq!(p1.times.len(), 53);
        assert!(p1.asset_values.iter().all(|&v| v.is_finite() && v > 0.0));
        let terminals = p1.terminal_values();
        // GBM terminal expectation and six analytic standard errors.
        let terminal_mean = mean(&terminals)
            .expect("sample mean")
            .expect("terminal samples");
        assert!((terminal_mean - 103.045_453_395_351_7).abs() <= 3.51);
        assert!(
            p1.asset_values
                .iter()
                .map(|v| v.to_bits())
                .eq(p2.asset_values.iter().map(|v| v.to_bits()))
        );

        b.iter(|| {
            black_box(
                model
                    .simulate_paths(
                        black_box(2_000),
                        black_box(52),
                        black_box(1.0),
                        black_box(SEED),
                        black_box(true),
                    )
                    .expect("bench: Merton simulate"),
            )
        });
    });

    group.finish();
}

fn bench_credit_pool(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_pool");
    group.throughput(Throughput::Elements(6_000));

    // 1. per_name_100_60m
    group.bench_function("per_name_100_60m", |b| {
        let sim = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 0.25)
            .expect("valid PerNameCopulaDefault");
        let pds: Vec<f64> = (0..100).map(|i| 0.001 + 0.00004 * i as f64).collect();
        let mut factor_rng = PhiloxRng::new(100);
        let z_factors: Vec<f64> = (0..60)
            .map(|_| factor_rng.next_std_normal().expect("valid normal"))
            .collect();

        let run_once = |zs: &[f64]| {
            let mut rng = PhiloxRng::new(SEED);
            let mut out = Vec::with_capacity(100);
            let mut events = Vec::with_capacity(6000);
            let mut residuals = PhiloxRng::new(38);
            for &z in zs {
                sim.simulate_period(z, &pds, &mut rng, |_| residuals.next_std_normal(), &mut out)
                    .expect("simulate_period");
                events.extend_from_slice(&out);
            }
            events
        };

        let first = run_once(&z_factors);
        assert_eq!(first.len(), 6000);
        assert_eq!(first, run_once(&z_factors));

        // Unconditional mean PD recovery check over 200 i.i.d. systematic draws.
        let mut chk_z_rng = PhiloxRng::new(777);
        let mut chk_rng = PhiloxRng::new(888);
        let mut residuals = PhiloxRng::new(89);
        let mut chk_out = Vec::with_capacity(100);
        let mut events = Vec::with_capacity(20_000);
        for _ in 0..200 {
            let z = chk_z_rng.next_std_normal().expect("valid normal");
            sim.simulate_period(
                z,
                &pds,
                &mut chk_rng,
                |_| residuals.next_std_normal(),
                &mut chk_out,
            )
            .expect("chk simulate_period");
            events.extend_from_slice(&chk_out);
        }
        // Mean PD .00298 implies 59.6 events. The original one percentage
        // point allowance is 200 events for this panel.
        assert_eq!(events.len(), 20_000);
        assert!((1..260).contains(&events.iter().filter(|&&d| d).count()));
        b.iter(|| black_box(run_once(black_box(&z_factors))));
    });

    // 2. copula_based_60m
    group.bench_function("copula_based_60m", |b| {
        let model: Box<dyn StochasticDefault> = StochasticDefaultSpec::gaussian_copula(0.03, 0.25)
            .build()
            .expect("valid default spec")
            .expect("stochastic default model");
        let mut rng = PhiloxRng::new(SEED);
        let draws: Vec<f64> = (0..6_000)
            .map(|_| rng.next_std_normal().expect("valid normal"))
            .collect();

        let eval = |zs: &[f64]| -> Vec<f64> {
            zs.iter()
                .enumerate()
                .map(|(idx, &z)| {
                    model
                        .conditional_mdr((idx % 60) as u32 + 1, &[z])
                        .expect("valid monthly rate")
                })
                .collect()
        };
        let mdrs = eval(&draws);
        assert_eq!(mdrs, eval(&draws));
        assert!(
            model
                .conditional_mdr(12, &[-2.0])
                .expect("valid monthly rate")
                > model
                    .conditional_mdr(12, &[2.0])
                    .expect("valid monthly rate")
        );
        assert!(mdrs.iter().all(|&m| m.is_finite() && m > 0.0 && m < 1.0));
        // 3% annual default converted to monthly, with six standard
        // errors of the 6,000-draw conditional mean from Gaussian quadrature.
        let expected_mdr = 0.002_535_048_613_836_688;
        assert!((model.expected_mdr(12).expect("expected MDR") - expected_mdr).abs() < 1e-14);
        assert!(
            (mean(&mdrs).expect("sample mean").expect("monthly rates") - expected_mdr).abs()
                <= 0.000_491
        );
        b.iter(|| black_box(eval(black_box(&draws))));
    });

    // 3. richard_roll_prepay_60m
    group.bench_function("richard_roll_prepay_60m", |b| {
        let model: Box<dyn StochasticPrepayment> =
            StochasticPrepaySpec::richard_roll(0.06, 2.0, 0.055, 0.15)
                .build()
                .expect("valid prepayment spec")
                .expect("stochastic prepayment model");
        let mut rng = PhiloxRng::new(SEED);
        let scenarios: Vec<(f64, f64)> = (0..6_000)
            .map(|_| {
                let z = rng.next_std_normal().expect("valid normal");
                let rate = 0.045 + 0.005 * z;
                (z, rate)
            })
            .collect();
        let expected_smms: Vec<f64> = (1..=60)
            .map(|m| model.expected_smm(m).expect("expected SMM"))
            .collect();

        let baseline = pool_controls().smm;
        assert_eq!(expected_smms.len(), baseline.len());
        for (raw, reference) in expected_smms.iter().zip(baseline) {
            assert!((raw - reference).abs() < 1e-11);
        }
        let eval = |sc: &[(f64, f64)]| {
            let mut events = Vec::with_capacity(sc.len());
            for path in sc.chunks_exact(60) {
                let mut state = model.initial_state(0, 0.5);
                let mut burnout = 1.0_f64;
                for (idx, &(z, rate)) in path.iter().enumerate() {
                    let month = (idx + 1) as u32;
                    let smm = model
                        .sample_smm(month, &[z], rate, burnout, &mut state, 0.5)
                        .expect("valid monthly rate");
                    burnout = model.update_burnout(burnout, smm, expected_smms[idx]);
                    events.push((smm, burnout));
                }
            }
            events
        };

        let events = eval(&scenarios);
        assert_eq!(events.len(), 6000);
        assert_eq!(events, eval(&scenarios));
        for &(smm, burnout) in &events {
            assert!((0.0..1.0).contains(&smm));
            assert!((0.0..=1.0).contains(&burnout));
        }
        // Fully seasoned zero-shock SMM at +/-200 bp refi incentives.
        for (rate, reference) in [
            (0.035, 0.007_743_829_781_360_234),
            (0.075, 0.002_614_902_728_986_457),
        ] {
            assert!(
                (model
                    .conditional_smm(36, &[0.0], rate, 1.0)
                    .expect("valid monthly rate")
                    - reference)
                    .abs()
                    < 1e-14
            );
        }
        b.iter(|| black_box(eval(black_box(&scenarios))));
    });

    group.finish();
}

fn bench_credit_toggle_lgd_waterfall(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_toggle_lgd_waterfall");

    // 1. nested_mc_toggle_1000
    group.throughput(Throughput::Elements(1_000));
    group.bench_function("nested_mc_toggle_1000", |b| {
        use finstack_quant_models::credit::{CreditStateInput, EquityComparisonParams};
        let params = EquityComparisonParams {
            paths: 1000,
            steps: 12,
            asset_vol: 0.30,
            risk_free_rate: 0.04,
            horizon: 1.0,
            seed: 42,
            stream: 1,
            work_budget: 12000,
        };
        let model = ToggleExerciseModel::equity_comparison(params).expect("model");
        let state = CreditState::new(CreditStateInput::EquityComparison {
            asset_value: 140.0,
            debt: 100.0,
            cash_outflow: 8.0,
            pik_addition: 8.0,
        })
        .expect("state");
        let replay = model.compare_equity(&state).expect("first comparison");
        assert_eq!(model.compare_equity(&state).expect("replay"), replay);
        // 400,000 paired NumPy GBM paths with monthly monitoring,
        // six standard errors for a 1,000-path run.
        assert!((replay.mean_difference - 0.477_18).abs() < 0.903);
        assert!(!replay.cash_breached && !replay.pik_breached);
        b.iter(|| {
            black_box(
                model
                    .compare_equity(black_box(&state))
                    .expect("paired equity"),
            )
        });
    });

    // 2. workout_lgd_100
    group.throughput(Throughput::Elements(100));
    group.bench_function("workout_lgd_100", |b| {
        let pieces = vec![
            CollateralPiece::new(WorkoutCollateralType::Cash, 15.0, 0.02).expect("cash"),
            CollateralPiece::new(WorkoutCollateralType::Securities, 25.0, 0.05).expect("sec"),
            CollateralPiece::new(WorkoutCollateralType::Receivables, 30.0, 0.25).expect("rec"),
            CollateralPiece::new(WorkoutCollateralType::Inventory, 20.0, 0.40).expect("inv"),
            CollateralPiece::new(WorkoutCollateralType::Equipment, 35.0, 0.35).expect("equip"),
            CollateralPiece::new(WorkoutCollateralType::RealEstate, 50.0, 0.30).expect("re"),
        ];
        let model = WorkoutLgd::builder()
            .collateral_pieces(pieces)
            .workout_years(2.5)
            .discount_rate(0.06)
            .costs(WorkoutCosts::new(0.05, 0.03).expect("valid workout costs"))
            .build()
            .expect("valid WorkoutLgd");
        let eads: Vec<f64> = (1..=100).map(|i| 50.0 + i as f64 * 5.0).collect();

        let eval = |xs: &[f64]| -> Vec<f64> {
            xs.iter()
                .map(|&ead| model.evaluate(ead).expect("workout LGD").lgd)
                .collect()
        };

        let out1 = eval(&eads);
        let out2 = eval(&eads);
        let controls = pool_controls().workout;
        assert_eq!(eads.len(), controls.len());
        for (&ead, [net, rate, lgd]) in eads.iter().zip(controls) {
            let res = model.evaluate(ead).expect("workout LGD check");
            assert!((res.net_recovery - net).abs() < 1e-10);
            assert!((res.recovery_rate - rate).abs() < 1e-14);
            assert!((res.lgd - lgd).abs() < 1e-14);
        }
        assert!(
            out1.iter()
                .map(|v| v.to_bits())
                .eq(out2.iter().map(|v| v.to_bits()))
        );

        b.iter(|| black_box(eval(black_box(&eads))));
    });

    // 3. recovery_waterfall_50
    group.throughput(Throughput::Elements(50));
    group.bench_function("recovery_waterfall_50", |b| {
        // Interleaved in reverse priority order so sorting is exercised.
        let claims: Vec<RecoveryClaim> = (0..50)
            .rev()
            .map(|i| {
                let priority = (i / 10) as u32 + 1;
                let (collateral_value, collateral_haircut) = if priority <= 2 {
                    (Some(40.0), 0.25)
                } else {
                    (None, 0.0)
                };
                RecoveryClaim {
                    id: format!("claim_{i:02}"),
                    seniority: format!("tier_{priority}"),
                    priority,
                    principal: 100.0,
                    accrued: 4.0,
                    penalties: 1.0,
                    collateral_value,
                    collateral_haircut,
                }
            })
            .collect();
        let estate_value = 2_400.0_f64;

        let res1 = allocate_recovery(estate_value, &claims).expect("allocate_recovery");
        let res2 = allocate_recovery(estate_value, &claims).expect("allocate_recovery repeat");
        assert!(res1.apr_satisfied);
        assert_eq!(res1.allocations.len(), 50);
        assert!((res1.total_distributed - 2400.0).abs() < 1e-11);
        assert_eq!(res1.undistributed_estate, 0.0);
        // Estate includes net collateral. The first two tiers are paid
        // in full, with 300 left for ten equal third-tier claims.
        let tiers = [105.0, 105.0, 30.0, 0.0, 0.0];
        for (rank, (rows, expected)) in res1.allocations.chunks_exact(10).zip(tiers).enumerate() {
            for alloc in rows {
                assert_eq!(alloc.priority, rank as u32 + 1);
                assert!((alloc.total_recovery - expected).abs() < 1e-12);
            }
        }
        assert_eq!(
            res1.total_distributed.to_bits(),
            res2.total_distributed.to_bits()
        );
        assert_eq!(
            res1.undistributed_estate.to_bits(),
            res2.undistributed_estate.to_bits()
        );
        assert!(
            res1.allocations
                .iter()
                .map(|a| a.total_recovery.to_bits())
                .eq(res2.allocations.iter().map(|a| a.total_recovery.to_bits()))
        );

        b.iter(|| {
            black_box(
                allocate_recovery(black_box(estate_value), black_box(&claims))
                    .expect("bench: recovery waterfall"),
            )
        });
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_copula_conditional_pd,
    bench_portfolio_loss_mc,
    bench_merton_credit,
    bench_credit_pool,
    bench_credit_toggle_lgd_waterfall
);
criterion_main!(benches);
