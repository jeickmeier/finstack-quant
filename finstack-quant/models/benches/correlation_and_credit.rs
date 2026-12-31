//! Benchmarks for credit correlation copulas, portfolio loss MC, structural credit,
//! pool default/prepayment models, toggle exercise, workout LGD, and recovery waterfalls.
//!
//! Copula and loss cases hold 125 names, the size of a CDX IG or iTraxx Europe index.
//! The per-name default case runs pools of 25, 50 and 100 names. Inputs are built
//! inside the selected case, before timing.

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::integration::GaussHermiteQuadrature;
use finstack_quant_core::money::Money;
use finstack_quant_models::correlation::{
    CopulaSpec, CreditExposure, PortfolioLossConfig, PortfolioLossResult, PreparedMarginal,
    RecoverySpec, simulate_portfolio_loss, student_t_mixing_quadrature,
};
use finstack_quant_models::credit::entity_recovery::{
    ClaimLien, ClaimObligor, CollateralPool, EntityClaim, RecoveryEntity, RecoveryStructure,
    entity_recovery,
};
use finstack_quant_models::credit::lgd::{
    CollateralPiece, WorkoutCollateralType, WorkoutCosts, WorkoutLgd,
};
use finstack_quant_models::credit::pool::{
    PerNameCopulaDefault, StochasticDefault, StochasticDefaultSpec, StochasticPrepaySpec,
    StochasticPrepayment,
};
use finstack_quant_models::credit::{
    AssetDynamics, CreditState, CreditStateInput, EquityComparisonParams, MertonBarrierType,
    MertonModel, ToggleExerciseModel,
};
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::traits::RandomStream;
use nalgebra::DVector;
use std::hint::black_box;

const PORTFOLIO_NAMES: usize = 125;
const PORTFOLIO_PATHS: usize = 5_000;
const SEED: u64 = 42;

fn build_portfolio_exposures() -> Vec<CreditExposure> {
    (0..PORTFOLIO_NAMES)
        .map(|i| CreditExposure {
            id: format!("name_{i:03}"),
            notional: 1_000_000.0 + (i % 5) as f64 * 250_000.0,
            default_probability: 0.01 + 0.0006 * i as f64,
            lgd: Some(0.60),
            factor_loadings: vec![0.45, 0.25],
        })
        .collect()
}

fn require_every_path(result: &PortfolioLossResult) {
    assert_eq!(result.losses.len(), PORTFOLIO_PATHS);
    assert!(result.var.is_finite() && result.expected_shortfall.is_finite());
}

/// Default probabilities from 1% to 11%, and the pairwise correlation.
fn copula_pds_fixture() -> (Vec<f64>, f64) {
    let pds: Vec<f64> = (0..PORTFOLIO_NAMES)
        .map(|i| 0.01 + 0.0008 * i as f64)
        .collect();
    (pds, 0.30)
}

fn bench_copula_conditional_pd(c: &mut Criterion) {
    let mut group = c.benchmark_group("copula_conditional_pd");
    group.throughput(Throughput::Elements(PORTFOLIO_NAMES as u64));

    group.bench_function("gaussian_125", |b| {
        let (pds, rho) = copula_pds_fixture();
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

        b.iter(|| black_box(eval(black_box(&prepared))));
    });

    group.bench_function("student_t_125", |b| {
        let (pds, rho) = copula_pds_fixture();
        let spec = CopulaSpec::student_t(5.0).expect("valid Student-t spec");
        let rule = GaussHermiteQuadrature::new(20).expect("Gauss-Hermite rule");
        let mixing = student_t_mixing_quadrature(5.0, 20).expect("mixing quadrature");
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

        b.iter(|| black_box(eval(black_box(&prepared))));
    });

    group.bench_function("rfl_125", |b| {
        let (pds, rho) = copula_pds_fixture();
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

        b.iter(|| black_box(eval(black_box(&prepared))));
    });

    group.bench_function("two_factor_gaussian_125", |b| {
        let (pds, rho) = copula_pds_fixture();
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

        b.iter(|| black_box(eval(black_box(&prepared))));
    });

    group.finish();
}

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

        let result = serial_pool
            .install(|| simulate_portfolio_loss(&exposures, &cfg, None))
            .expect("serial portfolio loss");
        require_every_path(&result);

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

        let result = simulate_portfolio_loss(&exposures, &cfg, None).expect("parallel loss");
        require_every_path(&result);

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

        let result = simulate_portfolio_loss(&exposures, &cfg, None).expect("student-t loss");
        require_every_path(&result);

        b.iter(|| {
            black_box(
                simulate_portfolio_loss(black_box(&exposures), black_box(&cfg), None)
                    .expect("bench: student-t portfolio loss"),
            )
        });
    });

    group.bench_function("125x5000_corr_recovery_parallel", |b| {
        let mut exposures = build_portfolio_exposures();
        for exposure in &mut exposures {
            exposure.lgd = None;
        }
        let recovery =
            RecoverySpec::logistic_normal(0.4, 1.0416666666666667, 0.40).expect("valid recovery");
        let cfg = PortfolioLossConfig {
            num_paths: PORTFOLIO_PATHS,
            seed: SEED,
            confidence: 0.99,
            copula: CopulaSpec::gaussian(),
            recovery_factor_index: Some(0),
        };

        let result =
            simulate_portfolio_loss(&exposures, &cfg, Some(&recovery)).expect("corr recovery loss");
        require_every_path(&result);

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
                    MertonModel::from_equity(
                        e,
                        se,
                        debt,
                        0.04,
                        0.01,
                        1.0,
                        finstack_quant_models::credit::MertonEquityControls {
                            max_iterations: 100,
                            value_rel_tol: 1e-11,
                            vol_rel_tol: 1e-11,
                        },
                    )
                    .expect("Merton calibration")
                    .0
                })
                .collect()
        };

        b.iter(|| black_box(cal_all(black_box(&firms))));
    });

    group.throughput(Throughput::Elements(20));
    group.bench_function("default_prob_term_20", |b| {
        let model = MertonModel::new(
            100.0,
            0.25,
            75.0,
            0.04,
            0.01,
            MertonBarrierType::FirstPassage {
                barrier_growth_rate: 0.0,
            },
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid first-passage Merton model");
        let horizons: Vec<f64> = (1..=20).map(|k| k as f64 * 0.5).collect();

        let pds = model
            .default_probabilities(&horizons)
            .expect("Merton term PDs");
        assert_eq!(pds.len(), 20);

        b.iter(|| {
            black_box(
                model
                    .default_probabilities(black_box(&horizons))
                    .expect("bench: Merton term PDs"),
            )
        });
    });

    group.throughput(Throughput::Elements(2_000));
    group.bench_function("simulate_2000x52", |b| {
        let model = MertonModel::new(
            100.0,
            0.25,
            75.0,
            0.04,
            0.01,
            finstack_quant_models::credit::MertonBarrierType::Terminal,
            finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
        )
        .expect("valid Merton model");

        let paths = model
            .simulate_paths(2_000, 52, 1.0, SEED, true)
            .expect("Merton simulate");
        assert_eq!(paths.num_paths, 2_000);
        assert_eq!(paths.num_steps, 52);
        assert_eq!(paths.times.len(), 53);

        b.iter(|| {
            black_box(
                model
                    .simulate_paths(
                        black_box(2_000),
                        black_box(52),
                        black_box(1.0),
                        black_box(SEED),
                        black_box(0),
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

    // Monthly default probabilities rise by 0.4 bp per name.
    for names in [25_usize, 50, 100] {
        group.throughput(Throughput::Elements(60 * names as u64));
        group.bench_function(format!("per_name_{names}_60m"), |b| {
            let sim = PerNameCopulaDefault::new(&CopulaSpec::Gaussian, 0.25)
                .expect("valid PerNameCopulaDefault");
            let pds: Vec<f64> = (0..names).map(|i| 0.001 + 0.00004 * i as f64).collect();
            let mut factor_rng = PhiloxRng::new(100);
            let z_factors: Vec<f64> = (0..60)
                .map(|_| factor_rng.next_std_normal().expect("valid normal"))
                .collect();

            let run_once = |zs: &[f64]| {
                let mut rng = PhiloxRng::new(SEED);
                let mut out = Vec::with_capacity(names);
                let mut events = Vec::with_capacity(60 * names);
                let mut residuals = PhiloxRng::new(38);
                for &z in zs {
                    sim.simulate_period(
                        z,
                        &pds,
                        &mut rng,
                        |_| residuals.next_std_normal(),
                        &mut out,
                    )
                    .expect("simulate_period");
                    events.extend_from_slice(&out);
                }
                events
            };
            assert_eq!(run_once(&z_factors).len(), 60 * names);

            b.iter(|| black_box(run_once(black_box(&z_factors))));
        });
    }

    // 100 paths of 60 months.
    group.throughput(Throughput::Elements(6_000));
    group.bench_function("copula_based_60m", |b| {
        let model: Box<dyn StochasticDefault> = StochasticDefaultSpec::gaussian_copula(0.03, 0.25)
            .build()
            .expect("valid default spec");
        let mut rng = PhiloxRng::with_stream(SEED, 0);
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

        b.iter(|| black_box(eval(black_box(&draws))));
    });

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
            .map(|m| {
                model
                    .expected_smm(
                        m,
                        Some(finstack_quant_models::credit::pool::MonthlyControls {
                            cutoff: 10.0,
                            tail_budget: 1e-20,
                            order: 16,
                            tolerance: 1e-12,
                            max_depth: 24,
                            max_evaluations: 20_000,
                        }),
                    )
                    .expect("expected SMM")
                    .rate
            })
            .collect();

        let eval = |sc: &[(f64, f64)]| {
            let mut events = Vec::with_capacity(sc.len());
            for path in sc.as_chunks::<60>().0 {
                let mut state = model.initial_state(0, 0.5);
                let mut burnout = 1.0_f64;
                for (idx, &(z, rate)) in path.iter().enumerate() {
                    let month = (idx + 1) as u32;
                    let smm = model
                        .sample_smm(month, &[z], rate, burnout, &mut state, None)
                        .expect("valid monthly rate");
                    burnout = model
                        .update_burnout(burnout, smm, expected_smms[idx])
                        .expect("valid burnout");
                    events.push((smm, burnout));
                }
            }
            events
        };

        assert_eq!(eval(&scenarios).len(), 6_000);

        b.iter(|| black_box(eval(black_box(&scenarios))));
    });

    group.finish();
}

fn bench_credit_toggle_lgd_waterfall(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_toggle_lgd_waterfall");

    group.throughput(Throughput::Elements(1_000));
    group.bench_function("nested_mc_toggle_1000", |b| {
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

        b.iter(|| {
            black_box(
                model
                    .compare_equity(black_box(&state))
                    .expect("paired equity"),
            )
        });
    });

    group.throughput(Throughput::Elements(100));
    group.bench_function("workout_lgd_100", |b| {
        let pieces = vec![
            CollateralPiece::new(2, WorkoutCollateralType::Cash, 15.0, 0.02).expect("cash"),
            CollateralPiece::new(3, WorkoutCollateralType::Securities, 25.0, 0.05).expect("sec"),
            CollateralPiece::new(4, WorkoutCollateralType::Receivables, 30.0, 0.25).expect("rec"),
            CollateralPiece::new(5, WorkoutCollateralType::Inventory, 20.0, 0.40).expect("inv"),
            CollateralPiece::new(6, WorkoutCollateralType::Equipment, 35.0, 0.35).expect("equip"),
            CollateralPiece::new(1, WorkoutCollateralType::RealEstate, 50.0, 0.30).expect("re"),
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

        b.iter(|| black_box(eval(black_box(&eads))));
    });

    group.throughput(Throughput::Elements(50));
    group.bench_function("entity_recovery_50", |b| {
        let usd = |amount: i64| Money::from((amount, Currency::USD));
        let secured = |i: usize| i < 20;
        let structure = RecoveryStructure {
            entities: vec![RecoveryEntity {
                id: "borrower".into(),
                assets: usd(1_800),
                administrative_cost: None,
                owner: None,
            }],
            pools: (0..50)
                .filter(|i| secured(*i))
                .map(|i| CollateralPool {
                    id: format!("pool_{i:02}"),
                    entity: "borrower".into(),
                    value: usd(40),
                    haircut: 0.25,
                })
                .collect(),
            claims: (0..50)
                .map(|i| EntityClaim {
                    id: format!("claim_{i:02}"),
                    amount: usd(105),
                    liens: secured(i)
                        .then(|| ClaimLien {
                            pool: format!("pool_{i:02}"),
                            rank: 1,
                        })
                        .into_iter()
                        .collect(),
                    obligors: vec![ClaimObligor {
                        entity: "borrower".into(),
                        rank: (i / 10) as u32 + 1,
                        cap: None,
                    }],
                })
                .collect(),
            intercompany: vec![],
        };

        b.iter(|| {
            black_box(entity_recovery(black_box(&structure)).expect("bench: entity recovery"))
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
