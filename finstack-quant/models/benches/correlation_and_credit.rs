//! Benchmarks for credit correlation copulas, portfolio loss MC, structural credit,
//! pool default/prepayment models, toggle exercise, workout LGD, and recovery waterfalls.
//!
//! Fixtures and numerical/determinism preflights run only for selected
//! Criterion cases, outside `b.iter`.

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::math::integration::GaussHermiteQuadrature;
use finstack_quant_core::math::special_functions::norm_cdf;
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
use std::hint::black_box;

const PORTFOLIO_NAMES: usize = 125;
const PORTFOLIO_PATHS: usize = 5_000;
const SEED: u64 = 42;

fn sample_mean_stderr(xs: &[f64]) -> (f64, f64) {
    let n = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let var = xs.iter().map(|&x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0);
    (mean, (var / n).sqrt())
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
    total_notional: f64,
) {
    assert_eq!(res.losses.len(), PORTFOLIO_PATHS);
    assert!(res.losses.iter().all(|&l| l.is_finite() && l >= 0.0));
    assert!(res.expected_loss.is_finite() && res.expected_loss >= 0.0);
    assert!(res.var.is_finite() && res.expected_shortfall.is_finite());
    assert!(res.expected_loss <= res.var + 1e-6);
    assert!(res.var <= res.expected_shortfall + 1e-6);
    assert!(res.expected_shortfall <= total_notional + 1e-6);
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
    let avg_pd = pds.iter().sum::<f64>() / pds.len() as f64;
    (pds, avg_pd, 0.30_f64)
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
                let mut sum = 0.0;
                let node = law.condition(&[z]).expect("valid factor node");
                for &marginal in marginals {
                    sum += node.probability(marginal).expect("valid copula inputs");
                }
                Ok(sum / marginals.len() as f64)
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
        let inv_sqrt_pi = 1.0 / std::f64::consts::PI.sqrt();
        let prepared: Vec<_> = pds
            .iter()
            .map(|&pd| spec.prepare_marginal(pd).expect("student-t threshold"))
            .collect();
        let eval = |marginals: &[PreparedMarginal]| -> f64 {
            let law = spec.prepare(rho).expect("valid calibrated copula");
            let mut total = 0.0;
            for &(scale, scale_weight) in &mixing {
                for (&z, &hermite_weight) in rule.get_points().iter().zip(rule.get_weights()) {
                    let mut sum = 0.0;
                    let factors = [std::f64::consts::SQRT_2 * z, scale];
                    let node = law.condition(&factors).expect("valid factor node");
                    for &marginal in marginals {
                        sum += node.probability(marginal).expect("valid copula inputs");
                    }
                    total += hermite_weight
                        * inv_sqrt_pi
                        * scale_weight
                        * (sum / marginals.len() as f64);
                }
            }
            total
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
                    let mut sum = 0.0;
                    let node = law.condition(&[z, eta]).expect("valid factor node");
                    for &marginal in marginals {
                        sum += node.probability(marginal).expect("valid copula inputs");
                    }
                    Ok(sum / marginals.len() as f64)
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
                    let mut sum = 0.0;
                    let node = law.condition(&[z1, z2]).expect("valid factor node");
                    for &marginal in marginals {
                        sum += node.probability(marginal).expect("valid copula inputs");
                    }
                    Ok(sum / marginals.len() as f64)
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

fn bench_portfolio_loss_mc(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_loss_mc");
    group.throughput(Throughput::Elements(PORTFOLIO_PATHS as u64));

    group.bench_function("125x5000_gaussian_serial", |b| {
        let exposures = build_portfolio_exposures();
        let total_notional: f64 = exposures.iter().map(|e| e.notional).sum();
        let analytic_el: f64 = exposures
            .iter()
            .map(|e| e.notional * e.default_probability * e.lgd)
            .sum();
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
        check_portfolio_loss_result(&ser1, &par1, total_notional);
        let (_, stderr) = sample_mean_stderr(&ser1.losses);
        assert!(
            (ser1.expected_loss - analytic_el).abs() <= 6.0 * stderr,
            "Gaussian serial EL {} vs analytic {analytic_el} (6*se={})",
            ser1.expected_loss,
            6.0 * stderr
        );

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
        let total_notional: f64 = exposures.iter().map(|e| e.notional).sum();
        let analytic_el: f64 = exposures
            .iter()
            .map(|e| e.notional * e.default_probability * e.lgd)
            .sum();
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
        check_portfolio_loss_result(&par1, &ser1, total_notional);
        let (_, stderr) = sample_mean_stderr(&par1.losses);
        assert!((par1.expected_loss - analytic_el).abs() <= 6.0 * stderr);

        b.iter(|| {
            black_box(
                simulate_portfolio_loss(black_box(&exposures), black_box(&cfg), None)
                    .expect("bench: gaussian parallel portfolio loss"),
            )
        });
    });

    group.bench_function("125x5000_student_t_parallel", |b| {
        let exposures = build_portfolio_exposures();
        let total_notional: f64 = exposures.iter().map(|e| e.notional).sum();
        let analytic_el: f64 = exposures
            .iter()
            .map(|e| e.notional * e.default_probability * e.lgd)
            .sum();
        let cfg = PortfolioLossConfig {
            num_paths: PORTFOLIO_PATHS,
            seed: SEED,
            confidence: 0.99,
            copula: CopulaSpec::student_t(5.0).expect("valid Student-t spec"),
            recovery_factor_index: None,
        };

        let res1 = simulate_portfolio_loss(&exposures, &cfg, None).expect("student-t loss");
        let res2 = simulate_portfolio_loss(&exposures, &cfg, None).expect("student-t loss repeat");
        check_portfolio_loss_result(&res1, &res2, total_notional);
        let (_, stderr) = sample_mean_stderr(&res1.losses);
        assert!((res1.expected_loss - analytic_el).abs() <= 6.0 * stderr);

        b.iter(|| {
            black_box(
                simulate_portfolio_loss(black_box(&exposures), black_box(&cfg), None)
                    .expect("bench: student-t portfolio loss"),
            )
        });
    });

    group.bench_function("125x5000_corr_recovery_parallel", |b| {
        let exposures = build_portfolio_exposures();
        let total_notional: f64 = exposures.iter().map(|e| e.notional).sum();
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
        check_portfolio_loss_result(&res1, &res2, total_notional);
        let rec_model = recovery.build().expect("valid recovery model");
        let indep_el: f64 = exposures
            .iter()
            .map(|e| e.notional * e.default_probability * (1.0 - rec_model.expected_recovery()))
            .sum();
        assert!(
            res1.expected_loss > indep_el,
            "wrong-way recovery correlation must raise expected loss ({} vs independent {indep_el})",
            res1.expected_loss
        );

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
        for (&t, &fp_pd) in horizons.iter().zip(&pds1) {
            let d2 = ((100.0_f64 / 75.0).ln() + (0.04 - 0.01 - 0.5 * 0.25 * 0.25) * t)
                / (0.25 * t.sqrt());
            let terminal_pd = norm_cdf(-d2).expect("finite norm_cdf");
            assert!(
                fp_pd > terminal_pd,
                "first-passage PD ({fp_pd}) must exceed terminal PD ({terminal_pd}) at T={t}"
            );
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
        let (mean, stderr) = sample_mean_stderr(&terminals);
        let expected_fwd = 100.0 * (0.03_f64).exp();
        assert!(
            (mean - expected_fwd).abs() <= 6.0 * stderr,
            "Merton terminal mean {mean} vs forward {expected_fwd}"
        );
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

        let run_once = |zs: &[f64]| -> (usize, Vec<bool>) {
            let mut rng = PhiloxRng::new(SEED);
            let mut out = Vec::with_capacity(100);
            let mut total_defaults = 0_usize;
            let mut residuals = PhiloxRng::new(38);
            for &z in zs {
                sim.simulate_period(z, &pds, &mut rng, |_| residuals.next_std_normal(), &mut out)
                    .expect("simulate_period");
                total_defaults += out.iter().filter(|&&d| d).count();
            }
            (total_defaults, out)
        };

        let (d1, last1) = run_once(&z_factors);
        let (d2, last2) = run_once(&z_factors);
        assert_eq!(last1.len(), 100);
        assert!(d1 <= 6_000);
        assert_eq!(d1, d2);
        assert_eq!(last1, last2);

        // Unconditional mean PD recovery check over 200 i.i.d. systematic draws.
        let mut chk_z_rng = PhiloxRng::new(777);
        let mut chk_rng = PhiloxRng::new(888);
        let mut residuals = PhiloxRng::new(89);
        let mut chk_out = Vec::with_capacity(100);
        let mut count = 0_usize;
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
            count += chk_out.iter().filter(|&&d| d).count();
        }
        let realized = count as f64 / 20_000.0;
        let expected_pd = pds.iter().sum::<f64>() / pds.len() as f64;
        assert!(
            (realized - expected_pd).abs() < 0.01,
            "per-name pool PD drift: {realized} vs {expected_pd}"
        );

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

        let eval = |zs: &[f64]| -> f64 {
            let mut sum = 0.0_f64;
            for (idx, &z) in zs.iter().enumerate() {
                let month = (idx % 60) as u32 + 1;
                sum += model
                    .conditional_mdr(month, &[z])
                    .expect("valid monthly rate");
            }
            sum
        };

        let s1 = eval(&draws);
        let s2 = eval(&draws);
        assert!(s1.is_finite() && s1 > 0.0);
        assert_eq!(s1.to_bits(), s2.to_bits());
        assert!(
            model
                .conditional_mdr(12, &[-2.0])
                .expect("valid monthly rate")
                > model
                    .conditional_mdr(12, &[2.0])
                    .expect("valid monthly rate")
        );
        let mdrs: Vec<f64> = draws
            .iter()
            .enumerate()
            .map(|(idx, &z)| {
                model
                    .conditional_mdr((idx % 60) as u32 + 1, &[z])
                    .expect("valid monthly rate")
            })
            .collect();
        assert!(mdrs.iter().all(|&m| m.is_finite() && m > 0.0 && m < 1.0));
        let (mean_mdr, se_mdr) = sample_mean_stderr(&mdrs);
        let expected_mdr = model.expected_mdr(12).expect("expected MDR");
        assert!((mean_mdr - expected_mdr).abs() <= 6.0 * se_mdr);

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
                let rate = (0.045 + 0.005 * z).clamp(0.01, 0.12);
                (z, rate)
            })
            .collect();
        let expected_smms: Vec<f64> = (1..=60)
            .map(|m| model.expected_smm(m).expect("expected SMM"))
            .collect();

        let eval = |sc: &[(f64, f64)]| -> (f64, f64) {
            let mut sum_smm = 0.0_f64;
            let mut sum_burnout = 0.0_f64;
            for path in sc.chunks_exact(60) {
                let mut state = model.initial_state(0, 0.5);
                let mut burnout = 1.0_f64;
                for (idx, &(z, rate)) in path.iter().enumerate() {
                    let month = (idx + 1) as u32;
                    let smm = model
                        .sample_smm(month, &[z], rate, burnout, &mut state, 0.5)
                        .expect("valid monthly rate");
                    burnout = model.update_burnout(burnout, smm, expected_smms[idx]);
                    sum_smm += smm;
                }
                sum_burnout += burnout;
            }
            (sum_smm, sum_burnout)
        };

        let (smm1, bo1) = eval(&scenarios);
        let (smm2, bo2) = eval(&scenarios);
        assert!(smm1.is_finite() && smm1 > 0.0 && smm1 < 6_000.0);
        assert!(bo1.is_finite() && bo1 >= 0.0 && bo1 <= 100.0);
        assert!(
            model
                .conditional_smm(36, &[0.0], 0.035, 1.0)
                .expect("valid monthly rate")
                > model
                    .conditional_smm(36, &[0.0], 0.075, 1.0)
                    .expect("valid monthly rate")
        );
        assert_eq!(smm1.to_bits(), smm2.to_bits());
        assert_eq!(bo1.to_bits(), bo2.to_bits());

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
        let gross_recovery: f64 = pieces.iter().map(CollateralPiece::liquidation_value).sum();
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
        for &ead in &eads {
            let res = model.evaluate(ead).expect("workout LGD check");
            assert!(res.lgd.is_finite() && (0.0..=1.0).contains(&res.lgd));
            assert!((res.lgd + res.recovery_rate - 1.0).abs() < 1e-14);
            assert!(res.net_recovery >= 0.0);
        }
        let res_200 = model.evaluate(200.0).expect("EAD 200");
        let expected_net =
            ((gross_recovery.min(200.0) - 0.08 * 200.0) * (1.0 + 0.06_f64).powf(-2.5)).max(0.0);
        assert!((res_200.net_recovery - expected_net).abs() < 1e-10);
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
        assert!((res1.total_distributed + res1.undistributed_estate - estate_value).abs() < 1e-11);
        for alloc in &res1.allocations {
            assert!(
                alloc.total_recovery.is_finite()
                    && alloc.total_recovery >= 0.0
                    && alloc.total_recovery <= alloc.total_claim + 1e-12
            );
            if alloc.priority >= 4 {
                assert_eq!(alloc.total_recovery, 0.0);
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
