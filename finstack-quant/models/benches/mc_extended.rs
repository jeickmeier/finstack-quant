//! Extended Monte Carlo benchmarks covering parallel scaling, path-dependent payoffs,
//! additional stochastic processes, LRM/CRN Greeks, path simulation, and Cholesky fBM.
//!
//! Fixtures and numerical/determinism preflights run only for selected
//! Criterion cases, outside `b.iter`.

#[path = "support/fixtures.rs"]
mod fixtures;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::term_structures::ForwardVarianceCurve;
use finstack_quant_core::math::fractional::{HurstExponent, fbm_increment_covariance};
use finstack_quant_core::math::special_functions::norm_cdf;
use finstack_quant_core::math::stats::OnlineStats;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::BarrierType;
use finstack_quant_models::closed_form::{
    AsianPriceParams, AsianProjection, BarrierParams, BsGreeks, asian_option_price, barrier_price,
    bs_greeks, bs_price, fixed_strike_lookback_call, heston_price,
};
use finstack_quant_models::monte_carlo::discretization::cheyette_rough::CheyetteRoughEuler;
use finstack_quant_models::monte_carlo::discretization::credit_line::CreditLineDiscretization;
use finstack_quant_models::monte_carlo::discretization::euler::LogEuler;
use finstack_quant_models::monte_carlo::discretization::rough_bergomi::RoughBergomiEuler;
use finstack_quant_models::monte_carlo::engine::{
    FractionalPath, McEngine, McEngineConfig, McPricingInputs, simulate_path_fractional,
};
use finstack_quant_models::monte_carlo::greeks::finite_diff::{
    FiniteDiffEstimate, FiniteDiffInputs, finite_diff_delta_from_inputs,
    finite_diff_gamma_from_inputs,
};
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
use finstack_quant_models::monte_carlo::payoff::autocallable::{
    AutocallableParams, AutocallablePayoff, FinalPayoffType,
};
use finstack_quant_models::monte_carlo::payoff::cliquet::{
    CliquetCallParams, CliquetCallPayoff, CliquetPayoffType,
};
use finstack_quant_models::monte_carlo::payoff::lookback::Lookback;
use finstack_quant_models::monte_carlo::payoff::range_accrual::RangeAccrualPayoff;
use finstack_quant_models::monte_carlo::payoff::vanilla::European;
use finstack_quant_models::monte_carlo::pricer::path_dependent::{
    PathDependentPricer, PathDependentPricerConfig,
};
use finstack_quant_models::monte_carlo::process::cheyette_rough::{
    BaseVolatility, CheyetteRoughVolParams, CheyetteRoughVolProcess,
};
use finstack_quant_models::monte_carlo::process::credit_line::{
    CreditLineProcess, CreditLineProcessParams, CreditSpreadParams, InterestRateSpec,
    UtilizationParams,
};
use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use finstack_quant_models::monte_carlo::process::heston::HestonProcessParams;
use finstack_quant_models::monte_carlo::process::local_vol::{LocalVolParams, LocalVolProcess};
use finstack_quant_models::monte_carlo::process::ou::HullWhite1FParams;
use finstack_quant_models::monte_carlo::process::rough_bergomi::{
    RoughBergomiParams, RoughBergomiProcess,
};
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_models::monte_carlo::rng::fbm::{CholeskyFbm, FractionalNoiseGenerator};
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::rng::volterra::RiemannLiouvilleVolterra;
use finstack_quant_models::monte_carlo::simulate::{
    PathSimulationSpec, ProcessSpec, SchemeSpec, TimeGridSpec, simulate_paths,
};
use finstack_quant_models::monte_carlo::traits::{
    Discretization, PathState, Payoff, ProcessMetadata, RandomStream, StateKey, StochasticProcess,
};
use finstack_quant_models::types::{OptionContractParams, OptionMarketParams, OptionType};
use finstack_quant_models::volatility::local_vol::LocalVolSurface;
use fixtures::{
    DIV, RATE, SEED, SPOT, SS_RHO, STRIKE, VOL, asian_call, barrier_up_out, capture_engine, cir,
    discount, european_call, exact_gbm, exact_ss, gbm, heston, philox, qe_cir, qe_heston,
    schwartz_smith, serial_engine,
};
use std::hint::black_box;

fn check_estimate(estimate: &MoneyEstimate, estimators: usize, physical: usize) {
    let ci = estimate.ci_95.expect("95% confidence interval");
    let stderr = estimate.stderr.expect("standard error");
    assert_eq!(estimate.num_paths, estimators);
    assert_eq!(estimate.num_simulated_paths, physical);
    assert_eq!(estimate.mean.currency(), Currency::USD);
    assert_eq!(ci.0.currency(), Currency::USD);
    assert_eq!(ci.1.currency(), Currency::USD);
    assert!(estimate.mean.amount().is_finite() && estimate.mean.amount() >= 0.0);
    assert!(stderr.is_finite() && stderr >= 0.0);
    assert!(ci.0.amount().is_finite() && ci.1.amount().is_finite());
    assert!(ci.0.amount() <= estimate.mean.amount());
    assert!(estimate.mean.amount() <= ci.1.amount());
    let std_dev = estimate.std_dev.expect("sample standard deviation");
    assert!(std_dev.is_finite() && std_dev >= 0.0);
}

fn check_against_reference(estimate: &MoneyEstimate, expected: f64, absolute_bias: f64) {
    let tolerance = 6.0 * estimate.stderr.expect("standard error") + absolute_bias;
    assert!(
        (estimate.mean.amount() - expected).abs() <= tolerance,
        "MC mean {} differs from reference {expected} by more than {tolerance}",
        estimate.mean.amount()
    );
}

fn check_repeat(first: &MoneyEstimate, second: &MoneyEstimate) {
    assert_eq!(
        first.mean.amount().to_bits(),
        second.mean.amount().to_bits()
    );
    assert_eq!(
        first.stderr.map(f64::to_bits),
        second.stderr.map(f64::to_bits)
    );
    assert_eq!(
        first
            .ci_95
            .expect("confidence interval")
            .0
            .amount()
            .to_bits(),
        second
            .ci_95
            .expect("confidence interval")
            .0
            .amount()
            .to_bits()
    );
    assert_eq!(
        first
            .ci_95
            .expect("confidence interval")
            .1
            .amount()
            .to_bits(),
        second
            .ci_95
            .expect("confidence interval")
            .1
            .amount()
            .to_bits()
    );
    assert_eq!(
        first.std_dev.map(f64::to_bits),
        second.std_dev.map(f64::to_bits)
    );
    assert_eq!(first.num_paths, second.num_paths);
    assert_eq!(first.num_simulated_paths, second.num_simulated_paths);
}

fn bs_call_ref() -> f64 {
    bs_price(&OptionMarketParams {
        spot: SPOT,
        strike: STRIKE,
        rate: RATE,
        dividend_yield: DIV,
        volatility: VOL,
        time_to_expiry: 1.0,
        option_type: OptionType::Call,
    })
    .expect("valid BS call reference")
}

fn bs_greeks_ref() -> BsGreeks {
    bs_greeks(
        &OptionMarketParams {
            spot: SPOT,
            strike: STRIKE,
            rate: RATE,
            dividend_yield: DIV,
            volatility: VOL,
            time_to_expiry: 1.0,
            option_type: OptionType::Call,
        },
        365.0,
    )
    .expect("BS greeks")
    .expect("regular domain")
}

fn sample_mean_stderr(xs: &[f64]) -> (f64, f64) {
    let n = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let var = xs.iter().map(|&x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0);
    (mean, (var / n).sqrt())
}

#[derive(Clone)]
struct ShortRateCallPayoff {
    strike: f64,
    maturity_step: usize,
    last: f64,
}

impl ShortRateCallPayoff {
    fn new(strike: f64, maturity_step: usize) -> Self {
        Self {
            strike,
            maturity_step,
            last: 0.0,
        }
    }
}

impl Payoff for ShortRateCallPayoff {
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        if state.step == self.maturity_step {
            self.last = state.get_key(StateKey::ShortRate).unwrap_or(0.0);
        }
        Ok(())
    }

    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        Money::new((self.last - self.strike).max(0.0), currency)
    }

    fn reset(&mut self) {
        self.last = 0.0;
    }

    fn max_event_step(&self) -> Option<usize> {
        Some(self.maturity_step)
    }
}

fn bench_mc_parallel_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("mc_parallel_scaling");

    for &(label, parallel) in &[("gbm_40000_serial", false), ("gbm_40000_parallel", true)] {
        group.throughput(Throughput::Elements(40_000));
        group.bench_function(label, |b| {
            let process = gbm();
            let disc = exact_gbm();
            let payoff = european_call(52);
            let rng = philox();
            let df = discount();
            let make_engine = |par: bool| {
                McEngine::new(
                    McEngineConfig::uniform(40_000, 1.0, 52)
                        .expect("valid GBM config")
                        .parallel(par)
                        .antithetic(false),
                )
            };
            let engine = make_engine(parallel);
            let counterpart = make_engine(!parallel);

            let run = |eng: &McEngine| {
                eng.price(McPricingInputs {
                    rng: &rng,
                    process: &process,
                    disc: &disc,
                    initial_state: &[SPOT],
                    payoff: &payoff,
                    currency: Currency::USD,
                    discount_factor: df,
                })
                .expect("GBM price")
                .estimate
            };
            let primary = run(&engine);
            let other = run(&counterpart);
            check_estimate(&primary, 40_000, 40_000);
            check_repeat(&primary, &other);
            check_against_reference(&primary, bs_call_ref(), 1e-8);

            b.iter(|| {
                black_box(
                    engine
                        .price(McPricingInputs {
                            rng: &rng,
                            process: black_box(&process),
                            disc: &disc,
                            initial_state: black_box(&[SPOT]),
                            payoff: &payoff,
                            currency: Currency::USD,
                            discount_factor: df,
                        })
                        .expect("bench: GBM parallel scaling")
                        .estimate,
                )
            });
        });
    }

    for &(label, parallel) in &[
        ("heston_20000_serial", false),
        ("heston_20000_parallel", true),
    ] {
        group.throughput(Throughput::Elements(20_000));
        group.bench_function(label, |b| {
            let process = heston();
            let disc = qe_heston();
            let payoff = european_call(52);
            let rng = philox();
            let df = (-0.03_f64).exp();
            let make_engine = |par: bool| {
                McEngine::new(
                    McEngineConfig::uniform(20_000, 1.0, 52)
                        .expect("valid Heston config")
                        .parallel(par)
                        .antithetic(false),
                )
            };
            let engine = make_engine(parallel);
            let counterpart = make_engine(!parallel);

            let run = |eng: &McEngine| {
                eng.price(McPricingInputs {
                    rng: &rng,
                    process: &process,
                    disc: &disc,
                    initial_state: &[SPOT, 0.04],
                    payoff: &payoff,
                    currency: Currency::USD,
                    discount_factor: df,
                })
                .expect("Heston price")
                .estimate
            };
            let primary = run(&engine);
            let other = run(&counterpart);
            check_estimate(&primary, 20_000, 20_000);
            check_repeat(&primary, &other);
            let heston_ref = heston_price(
                &OptionContractParams {
                    spot: SPOT,
                    strike: STRIKE,
                    rate: 0.03,
                    dividend_yield: 0.0,
                    time_to_expiry: 1.0,
                    option_type: OptionType::Call,
                },
                &process.params().model,
            )
            .expect("Heston Fourier ref");
            check_against_reference(&primary, heston_ref, 0.05);

            b.iter(|| {
                black_box(
                    engine
                        .price(McPricingInputs {
                            rng: &rng,
                            process: black_box(&process),
                            disc: &disc,
                            initial_state: black_box(&[SPOT, 0.04]),
                            payoff: &payoff,
                            currency: Currency::USD,
                            discount_factor: df,
                        })
                        .expect("bench: Heston parallel scaling")
                        .estimate,
                )
            });
        });
    }

    group.finish();
}

fn bench_mc_payoffs(c: &mut Criterion) {
    let mut group = c.benchmark_group("mc_payoffs");

    // 1. asian_arith
    group.throughput(Throughput::Elements(5_000));
    group.bench_function("asian_arith", |b| {
        let engine = serial_engine(5_000, 52);
        let process = gbm();
        let disc = exact_gbm();
        let payoff = asian_call(52);
        let rng = philox();
        let df = discount();
        let run = || {
            engine
                .price(McPricingInputs {
                    rng: &rng,
                    process: &process,
                    disc: &disc,
                    initial_state: &[SPOT],
                    payoff: &payoff,
                    currency: Currency::USD,
                    discount_factor: df,
                })
                .expect("Asian MC")
                .estimate
        };
        let first = run();
        let second = run();
        check_estimate(&first, 5_000, 5_000);
        check_repeat(&first, &second);
        let tw_ref = asian_option_price(&AsianPriceParams {
            strike: STRIKE,
            option_type: OptionType::Call,
            averaging: AveragingMethod::Arithmetic,
            volatility: VOL,
            payment_time: 1.0,
            payment_df: df,
            observed_fixings: vec![],
            projected_fixings: engine.config().time_grid.times()[1..]
                .iter()
                .map(|&time| AsianProjection {
                    time,
                    forward: SPOT * ((RATE - DIV) * time).exp(),
                })
                .collect(),
        })
        .expect("valid arithmetic Asian reference");
        check_against_reference(&first, tw_ref, 0.15);

        b.iter(|| {
            black_box(
                engine
                    .price(McPricingInputs {
                        rng: &rng,
                        process: black_box(&process),
                        disc: &disc,
                        initial_state: black_box(&[SPOT]),
                        payoff: &payoff,
                        currency: Currency::USD,
                        discount_factor: df,
                    })
                    .expect("bench: Asian arithmetic")
                    .estimate,
            )
        });
    });

    // 2. barrier_cont
    group.throughput(Throughput::Elements(5_000));
    group.bench_function("barrier_cont", |b| {
        let engine = serial_engine(5_000, 52);
        let process = gbm();
        let disc = exact_gbm();
        let payoff = barrier_up_out(52);
        let rng = philox();
        let df = discount();
        let run = || {
            engine
                .price(McPricingInputs {
                    rng: &rng,
                    process: &process,
                    disc: &disc,
                    initial_state: &[SPOT],
                    payoff: &payoff,
                    currency: Currency::USD,
                    discount_factor: df,
                })
                .expect("Barrier MC")
                .estimate
        };
        let first = run();
        let second = run();
        check_estimate(&first, 5_000, 5_000);
        check_repeat(&first, &second);
        let ref_px = barrier_price(
            &BarrierParams::new(SPOT, STRIKE, 120.0, 1.0, RATE, DIV, VOL),
            BarrierType::UpAndOut,
            OptionType::Call,
        );
        check_against_reference(&first, ref_px, 0.05);

        b.iter(|| {
            black_box(
                engine
                    .price(McPricingInputs {
                        rng: &rng,
                        process: black_box(&process),
                        disc: &disc,
                        initial_state: black_box(&[SPOT]),
                        payoff: &payoff,
                        currency: Currency::USD,
                        discount_factor: df,
                    })
                    .expect("bench: continuous barrier")
                    .estimate,
            )
        });
    });

    // 3. lookback_cont
    group.throughput(Throughput::Elements(5_000));
    group.bench_function("lookback_cont", |b| {
        let engine = serial_engine(5_000, 52);
        let process = gbm();
        let disc = exact_gbm();
        let payoff = Lookback::new(OptionType::Call, STRIKE, 1.0, 52)
            .with_continuous_monitoring(VOL)
            .expect("valid continuous lookback");
        let rng = philox();
        let df = discount();
        let run = || {
            engine
                .price(McPricingInputs {
                    rng: &rng,
                    process: &process,
                    disc: &disc,
                    initial_state: &[SPOT],
                    payoff: &payoff,
                    currency: Currency::USD,
                    discount_factor: df,
                })
                .expect("Lookback MC")
                .estimate
        };
        let first = run();
        let second = run();
        check_estimate(&first, 5_000, 5_000);
        check_repeat(&first, &second);
        let ref_px = fixed_strike_lookback_call(SPOT, STRIKE, 1.0, RATE, DIV, VOL, SPOT);
        check_against_reference(&first, ref_px, 0.15);

        b.iter(|| {
            black_box(
                engine
                    .price(McPricingInputs {
                        rng: &rng,
                        process: black_box(&process),
                        disc: &disc,
                        initial_state: black_box(&[SPOT]),
                        payoff: &payoff,
                        currency: Currency::USD,
                        discount_factor: df,
                    })
                    .expect("bench: continuous lookback")
                    .estimate,
            )
        });
    });

    // 4. autocallable_12q
    group.throughput(Throughput::Elements(5_000));
    group.bench_function("autocallable_12q", |b| {
        let grid = TimeGrid::uniform(3.0, 36).expect("3Y grid");
        let obs_dates: Vec<f64> = (1..=12).map(|q| grid.times()[q * 3]).collect();
        let payment_df_ratios: Vec<f64> = obs_dates
            .iter()
            .map(|&t| (-RATE * (t - 3.0)).exp())
            .collect();
        let payoff = AutocallablePayoff::new(AutocallableParams {
            observation_dates: obs_dates.clone(),
            autocall_barriers: vec![1.05; 12],
            coupon_barriers: vec![0.80; 12],
            coupons: vec![0.02; 12],
            memory_coupons: true,
            final_barrier: 0.70,
            final_payoff_type: FinalPayoffType::KnockInPut { strike_ratio: 1.0 },
            cap_level: 1.5,
            notional: 100.0,
            initial_spot: SPOT,
            payment_df_ratios,
        })
        .expect("valid autocallable");
        let engine = McEngine::new(McEngineConfig {
            num_paths: 5_000,
            time_grid: grid.clone(),
            use_parallel: false,
            chunk_size: None,
            seed: None,
            settlement_date: None,
            capture: None,
            process_params: None,
            antithetic: false,
        });
        let process = gbm();
        let disc = exact_gbm();
        let rng = philox();
        let df = (-RATE * 3.0).exp();
        let run = || {
            engine
                .price(McPricingInputs {
                    rng: &rng,
                    process: &process,
                    disc: &disc,
                    initial_state: &[SPOT],
                    payoff: &payoff,
                    currency: Currency::USD,
                    discount_factor: df,
                })
                .expect("Autocallable MC")
                .estimate
        };
        let first = run();
        let second = run();
        check_estimate(&first, 5_000, 5_000);
        check_repeat(&first, &second);
        assert!(first.mean.amount() > 0.0 && first.mean.amount() < 100.0 * (1.0 + 12.0 * 0.02));
        assert!(first.stderr.expect("standard error") > 0.0);
        // Deterministic zero-vol control: S_t = 100 * exp(0.03 * t) crosses 1.05 * 100 = 105
        // at quarter 7 (t = 1.75), paying 2.0 coupons at q = 1..=7 plus 100 redemption at q = 7.
        let det_engine = McEngine::new(McEngineConfig {
            num_paths: 4,
            time_grid: grid,
            use_parallel: false,
            chunk_size: None,
            seed: None,
            settlement_date: None,
            capture: None,
            process_params: None,
            antithetic: false,
        });
        let det_process = GbmProcess::new(GbmParams::new(RATE, DIV, 0.0).expect("zero-vol GBM"));
        let det = det_engine
            .price(McPricingInputs {
                rng: &rng,
                process: &det_process,
                disc: &disc,
                initial_state: &[SPOT],
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor: df,
            })
            .expect("deterministic autocallable")
            .estimate;
        let expected_det = 100.0 * (-RATE * obs_dates[6]).exp()
            + obs_dates[..7]
                .iter()
                .map(|&t_q| 100.0 * 0.02 * (-RATE * t_q).exp())
                .sum::<f64>();
        assert!(
            (det.mean.amount() - expected_det).abs() < 1e-10
                && det.stderr.expect("standard error") < 1e-12,
            "deterministic autocallable mismatch: {} vs {expected_det}",
            det.mean.amount()
        );

        b.iter(|| {
            black_box(
                engine
                    .price(McPricingInputs {
                        rng: &rng,
                        process: black_box(&process),
                        disc: &disc,
                        initial_state: black_box(&[SPOT]),
                        payoff: &payoff,
                        currency: Currency::USD,
                        discount_factor: df,
                    })
                    .expect("bench: autocallable")
                    .estimate,
            )
        });
    });

    // 5. cliquet_12m
    group.throughput(Throughput::Elements(5_000));
    group.bench_function("cliquet_12m", |b| {
        let grid = TimeGrid::uniform(1.0, 48).expect("1Y 48-step grid");
        let reset_dates: Vec<f64> = (1..=12).map(|m| grid.times()[m * 4]).collect();
        let payoff = CliquetCallPayoff::new(CliquetCallParams {
            reset_dates,
            local_cap: 0.05,
            local_floor: -0.03,
            global_cap: 0.25,
            global_floor: 0.0,
            notional: 100.0,
            initial_spot: SPOT,
            payoff_type: CliquetPayoffType::Additive,
        })
        .expect("valid cliquet");
        let engine = McEngine::new(McEngineConfig {
            num_paths: 5_000,
            time_grid: grid.clone(),
            use_parallel: false,
            chunk_size: None,
            seed: None,
            settlement_date: None,
            capture: None,
            process_params: None,
            antithetic: false,
        });
        let process = gbm();
        let disc = exact_gbm();
        let rng = philox();
        let df = discount();
        let run = || {
            engine
                .price(McPricingInputs {
                    rng: &rng,
                    process: &process,
                    disc: &disc,
                    initial_state: &[SPOT],
                    payoff: &payoff,
                    currency: Currency::USD,
                    discount_factor: df,
                })
                .expect("Cliquet MC")
                .estimate
        };
        let first = run();
        let second = run();
        check_estimate(&first, 5_000, 5_000);
        check_repeat(&first, &second);
        assert!(first.mean.amount() > 0.0 && first.mean.amount() < 100.0 * 0.25 * df);
        assert!(first.stderr.expect("standard error") > 0.0);
        // Deterministic zero-vol control: each monthly return is exp((r-q)/12) - 1, inside
        // [-0.03, 0.05], summing to 12 * (exp(0.03/12) - 1) inside [0.0, 0.25].
        let det_engine = McEngine::new(McEngineConfig {
            num_paths: 4,
            time_grid: grid,
            use_parallel: false,
            chunk_size: None,
            seed: None,
            settlement_date: None,
            capture: None,
            process_params: None,
            antithetic: false,
        });
        let det_process = GbmProcess::new(GbmParams::new(RATE, DIV, 0.0).expect("zero-vol GBM"));
        let det = det_engine
            .price(McPricingInputs {
                rng: &rng,
                process: &det_process,
                disc: &disc,
                initial_state: &[SPOT],
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor: df,
            })
            .expect("deterministic cliquet")
            .estimate;
        let expected_det = 100.0 * 12.0 * ((RATE - DIV) / 12.0).exp_m1() * df;
        assert!(
            (det.mean.amount() - expected_det).abs() < 1e-10
                && det.stderr.expect("standard error") < 1e-12,
            "deterministic cliquet mismatch: {} vs {expected_det}",
            det.mean.amount()
        );

        b.iter(|| {
            black_box(
                engine
                    .price(McPricingInputs {
                        rng: &rng,
                        process: black_box(&process),
                        disc: &disc,
                        initial_state: black_box(&[SPOT]),
                        payoff: &payoff,
                        currency: Currency::USD,
                        discount_factor: df,
                    })
                    .expect("bench: cliquet")
                    .estimate,
            )
        });
    });

    // 6. range_accrual_252
    group.throughput(Throughput::Elements(2_000));
    group.bench_function("range_accrual_252", |b| {
        let grid = TimeGrid::uniform(1.0, 252).expect("1Y 252-step grid");
        let obs_dates = grid.times()[1..].to_vec();
        let payoff = RangeAccrualPayoff::new(obs_dates.clone(), 85.0, 115.0, 0.08, 100.0)
            .expect("valid range accrual");
        let engine = McEngine::new(McEngineConfig {
            num_paths: 2_000,
            time_grid: grid,
            use_parallel: false,
            chunk_size: None,
            seed: None,
            settlement_date: None,
            capture: None,
            process_params: None,
            antithetic: false,
        });
        let process = gbm();
        let disc = exact_gbm();
        let rng = philox();
        let df = discount();
        let run = || {
            engine
                .price(McPricingInputs {
                    rng: &rng,
                    process: &process,
                    disc: &disc,
                    initial_state: &[SPOT],
                    payoff: &payoff,
                    currency: Currency::USD,
                    discount_factor: df,
                })
                .expect("Range accrual MC")
                .estimate
        };
        let first = run();
        let second = run();
        check_estimate(&first, 2_000, 2_000);
        check_repeat(&first, &second);
        assert!(first.mean.amount() > 0.0 && first.mean.amount() < 100.0 * 0.08 * df);
        assert!(first.stderr.expect("standard error") > 0.0);
        // Exact closed-form GBM expectation: df * cpn * N / M * sum_i P(85 <= S_{t_i} <= 115).
        let log_lo = (85.0_f64 / SPOT).ln();
        let log_hi = (115.0_f64 / SPOT).ln();
        let drift = RATE - DIV - 0.5 * VOL * VOL;
        let expected_in_range: f64 = obs_dates
            .iter()
            .map(|&t_i| {
                let sd = VOL * t_i.sqrt();
                let mu = drift * t_i;
                let p_hi = norm_cdf((log_hi - mu) / sd).expect("cdf hi");
                let p_lo = norm_cdf((log_lo - mu) / sd).expect("cdf lo");
                p_hi - p_lo
            })
            .sum::<f64>()
            / obs_dates.len() as f64;
        let expected_range_accrual = df * 0.08 * 100.0 * expected_in_range;
        check_against_reference(&first, expected_range_accrual, 1e-8);

        b.iter(|| {
            black_box(
                engine
                    .price(McPricingInputs {
                        rng: &rng,
                        process: black_box(&process),
                        disc: &disc,
                        initial_state: black_box(&[SPOT]),
                        payoff: &payoff,
                        currency: Currency::USD,
                        discount_factor: df,
                    })
                    .expect("bench: range accrual")
                    .estimate,
            )
        });
    });

    group.finish();
}

fn bench_mc_processes(c: &mut Criterion) {
    let mut group = c.benchmark_group("mc_processes");

    // 1. rough_bergomi
    group.throughput(Throughput::Elements(500));
    group.bench_function("rough_bergomi", |b| {
        let n_paths = 500_u64;
        let n_steps = 64_usize;
        let params = RoughBergomiParams::new(
            RATE,
            DIV,
            HurstExponent::new(0.1).expect("valid H"),
            1.9,
            -0.9,
            ForwardVarianceCurve::flat(0.04).expect("valid flat xi"),
        )
        .expect("valid RoughBergomiParams");
        let process = RoughBergomiProcess::new(params);
        let volterra = RiemannLiouvilleVolterra::new(1.0, n_steps, 0.1).expect("valid Volterra");
        let grid = TimeGrid::uniform(1.0, n_steps).expect("valid 64-step grid");
        let df = discount();

        let run_paths = |strike: f64| -> (f64, f64) {
            let mut disc = RoughBergomiEuler::new();
            disc.prepare(&process, &grid);
            let root_rng = PhiloxRng::new(SEED);
            let mut payoff = European::new(OptionType::Call, strike, 1.0, n_steps);
            let mut state = vec![0.0_f64; process.dim()];
            let mut z = vec![0.0_f64; process.num_factors()];
            let mut work = vec![0.0_f64; disc.work_size(&process)];
            let mut normals = vec![0.0_f64; n_steps * 2];
            let mut fbm_increments = vec![0.0_f64; n_steps];
            let mut driving = vec![0.0_f64; n_steps];
            let mut stats = OnlineStats::new();
            for path_id in 0..n_paths {
                let mut path_rng = root_rng.split(path_id).expect("PhiloxRng supports split");
                path_rng
                    .fill_std_normals(&mut normals)
                    .expect("valid normals");
                volterra.generate(&normals, &mut fbm_increments);
                for s in 0..n_steps {
                    driving[s] = normals[2 * s];
                }
                let fpath = FractionalPath {
                    time_grid: &grid,
                    process: &process,
                    disc: &disc,
                    initial_state: &[SPOT],
                    currency: Currency::USD,
                    fbm_increments: &fbm_increments,
                    fbm_z_index: 1,
                    aux: Some((2, &driving)),
                };
                payoff.reset();
                let val = simulate_path_fractional(
                    &mut path_rng,
                    &fpath,
                    &mut payoff,
                    &mut state,
                    &mut z,
                    &mut work,
                    None,
                )
                .expect("rough Bergomi path");
                stats.update(val * df).expect("finite rough Bergomi sample");
            }
            (
                stats.get_mean().expect("mean").expect("nonempty"),
                stats.get_stderr().expect("stderr").expect("nonempty"),
            )
        };

        let (m1, se1) = run_paths(STRIKE);
        let (m2, se2) = run_paths(STRIKE);
        assert!(m1.is_finite() && m1 > 0.0 && se1.is_finite() && se1 > 0.0);
        assert_eq!(m1.to_bits(), m2.to_bits());
        assert_eq!(se1.to_bits(), se2.to_bits());
        let (fwd_disc, fwd_se) = run_paths(0.0);
        let expected_disc_fwd = SPOT * (-DIV).exp();
        assert!((fwd_disc - expected_disc_fwd).abs() <= 6.0 * fwd_se + 0.5);

        b.iter(|| black_box(run_paths(black_box(STRIKE))));
    });

    // 2. cheyette_rough
    group.throughput(Throughput::Elements(500));
    group.bench_function("cheyette_rough", |b| {
        let n_paths = 500_u64;
        let n_steps = 64_usize;
        let params = CheyetteRoughVolParams::new(
            0.03,
            BaseVolatility::flat(0.005).expect("flat base vol"),
            HurstExponent::new(0.1).expect("valid H"),
            1.5,
            -0.3,
            &[(0.0, 0.025), (1.0, 0.03), (5.0, 0.035)],
        )
        .expect("valid CheyetteRoughVolParams");
        let process = CheyetteRoughVolProcess::new(params);
        let volterra = RiemannLiouvilleVolterra::new(1.0, n_steps, 0.1).expect("valid Volterra");
        let grid = TimeGrid::uniform(1.0, n_steps).expect("valid 64-step grid");
        let df = (-0.03_f64).exp();

        let run_paths_for = |proc: &CheyetteRoughVolProcess,
                             init_state: &[f64; 2],
                             strike: f64,
                             paths: u64|
         -> (f64, f64) {
            let mut disc = CheyetteRoughEuler::new();
            disc.prepare(proc, &grid);
            let root_rng = PhiloxRng::new(SEED);
            let mut payoff = ShortRateCallPayoff::new(strike, n_steps);
            let mut state = vec![0.0_f64; proc.dim()];
            let mut z = vec![0.0_f64; proc.num_factors()];
            let mut work = vec![0.0_f64; disc.work_size(proc)];
            let mut normals = vec![0.0_f64; n_steps * 2];
            let mut fbm_increments = vec![0.0_f64; n_steps];
            let mut driving = vec![0.0_f64; n_steps];
            let mut stats = OnlineStats::new();
            for path_id in 0..paths {
                let mut path_rng = root_rng.split(path_id).expect("PhiloxRng supports split");
                path_rng
                    .fill_std_normals(&mut normals)
                    .expect("valid normals");
                volterra.generate(&normals, &mut fbm_increments);
                for s in 0..n_steps {
                    driving[s] = normals[2 * s];
                }
                let fpath = FractionalPath {
                    time_grid: &grid,
                    process: proc,
                    disc: &disc,
                    initial_state: init_state,
                    currency: Currency::USD,
                    fbm_increments: &fbm_increments,
                    fbm_z_index: 1,
                    aux: Some((2, &driving)),
                };
                payoff.reset();
                let val = simulate_path_fractional(
                    &mut path_rng,
                    &fpath,
                    &mut payoff,
                    &mut state,
                    &mut z,
                    &mut work,
                    None,
                )
                .expect("Cheyette rough path");
                stats
                    .update(val * df)
                    .expect("finite Cheyette rough sample");
            }
            (
                stats.get_mean().expect("mean").expect("nonempty"),
                stats.get_stderr().expect("stderr").expect("nonempty"),
            )
        };

        let (m1, se1) = run_paths_for(&process, &[0.0, 0.0], 0.03, n_paths);
        let (m2, se2) = run_paths_for(&process, &[0.0, 0.0], 0.03, n_paths);
        assert!(m1.is_finite() && m1 > 0.0 && m1 < 0.05 && se1 > 0.0);
        assert_eq!(m1.to_bits(), m2.to_bits());
        assert_eq!(se1.to_bits(), se2.to_bits());

        // Deterministic zero-base-vol controls verifying phi(1.0) == 0.03 and Euler drift integration.
        let det_process = CheyetteRoughVolProcess::new(
            CheyetteRoughVolParams::new(
                0.03,
                BaseVolatility::flat(0.0).expect("zero base vol"),
                HurstExponent::new(0.1).expect("valid H"),
                1.5,
                -0.3,
                &[(0.0, 0.025), (1.0, 0.03), (5.0, 0.035)],
            )
            .expect("valid zero-vol CheyetteRoughVolParams"),
        );
        let (det_phi_disc, det_phi_se) = run_paths_for(&det_process, &[0.0, 0.0], 0.0, 4);
        assert!(
            (det_phi_disc / df - 0.03).abs() < 1e-12 && det_phi_se < 1e-15,
            "zero-vol Cheyette terminal rate mismatch: {} vs 0.03",
            det_phi_disc / df
        );
        let (det_drift_disc, det_drift_se) = run_paths_for(&det_process, &[0.01, 0.0], 0.0, 4);
        let expected_drift_rate = 0.03 + 0.01 * (1.0 - 0.03 / n_steps as f64).powi(n_steps as i32);
        assert!(
            (det_drift_disc / df - expected_drift_rate).abs() < 1e-12 && det_drift_se < 1e-15,
            "zero-vol Cheyette Euler drift mismatch: {} vs {expected_drift_rate}",
            det_drift_disc / df
        );

        b.iter(|| {
            black_box(run_paths_for(
                &process,
                &[0.0, 0.0],
                black_box(0.03),
                n_paths,
            ))
        });
    });

    // 3. schwartz_smith
    group.throughput(Throughput::Elements(5_000));
    group.bench_function("schwartz_smith", |b| {
        let engine = serial_engine(5_000, 52);
        let process = schwartz_smith();
        let disc = exact_ss(SS_RHO);
        let payoff = european_call(52);
        let rng = philox();
        let df = discount();
        let init = [0.0_f64, SPOT.ln()];

        let run = |p: &European| {
            engine
                .price(McPricingInputs {
                    rng: &rng,
                    process: &process,
                    disc: &disc,
                    initial_state: &init,
                    payoff: p,
                    currency: Currency::USD,
                    discount_factor: df,
                })
                .expect("Schwartz-Smith MC")
                .estimate
        };
        let first = run(&payoff);
        let second = run(&payoff);
        check_estimate(&first, 5_000, 5_000);
        check_repeat(&first, &second);
        let fwd_est = run(&European::new(OptionType::Call, 0.0, 1.0, 52));
        let expected_fwd = process.futures_price(1.0);
        assert!(
            (fwd_est.mean.amount() / df - expected_fwd).abs()
                <= 6.0 * (fwd_est.stderr.expect("standard error") / df),
            "Schwartz-Smith futures martingale mismatch"
        );

        b.iter(|| {
            black_box(
                engine
                    .price(McPricingInputs {
                        rng: &rng,
                        process: black_box(&process),
                        disc: &disc,
                        initial_state: black_box(&init),
                        payoff: &payoff,
                        currency: Currency::USD,
                        discount_factor: df,
                    })
                    .expect("bench: Schwartz-Smith")
                    .estimate,
            )
        });
    });

    // 4. cir_qe
    group.throughput(Throughput::Elements(5_000));
    group.bench_function("cir_qe", |b| {
        let engine = serial_engine(5_000, 52);
        let process = cir();
        let disc = qe_cir();
        let payoff = European::new(OptionType::Call, 0.04, 1.0, 52);
        let rng = philox();
        let df = (-0.04_f64).exp();

        let run = |p: &European| {
            engine
                .price(McPricingInputs {
                    rng: &rng,
                    process: &process,
                    disc: &disc,
                    initial_state: &[0.04],
                    payoff: p,
                    currency: Currency::USD,
                    discount_factor: df,
                })
                .expect("CIR QE MC")
                .estimate
        };
        let first = run(&payoff);
        let second = run(&payoff);
        check_estimate(&first, 5_000, 5_000);
        check_repeat(&first, &second);
        assert!(first.mean.amount() > 0.0 && first.mean.amount() < 0.04);
        let mean_v_est = run(&European::new(OptionType::Call, 0.0, 1.0, 52));
        assert!(
            (mean_v_est.mean.amount() / df - 0.04).abs()
                <= 6.0 * (mean_v_est.stderr.expect("standard error") / df)
        );

        b.iter(|| {
            black_box(
                engine
                    .price(McPricingInputs {
                        rng: &rng,
                        process: black_box(&process),
                        disc: &disc,
                        initial_state: black_box(&[0.04]),
                        payoff: &payoff,
                        currency: Currency::USD,
                        discount_factor: df,
                    })
                    .expect("bench: CIR QE")
                    .estimate,
            )
        });
    });

    // 5. local_vol
    group.throughput(Throughput::Elements(2_000));
    group.bench_function("local_vol", |b| {
        let surface = LocalVolSurface::new(
            vec![0.25, 0.5, 1.0],
            vec![70.0, 85.0, 100.0, 115.0, 130.0],
            vec![VOL; 15],
        )
        .expect("valid flat LocalVolSurface");
        let params = LocalVolParams::new(RATE, DIV, surface).expect("valid LocalVolParams");
        let process = LocalVolProcess::new(params).expect("valid LocalVolProcess");
        let disc = LogEuler::new();
        let payoff = european_call(100);
        let engine = serial_engine(2_000, 100);
        let rng = philox();
        let df = discount();

        let run = || {
            engine
                .price(McPricingInputs {
                    rng: &rng,
                    process: &process,
                    disc: &disc,
                    initial_state: &[SPOT],
                    payoff: &payoff,
                    currency: Currency::USD,
                    discount_factor: df,
                })
                .expect("LocalVol MC")
                .estimate
        };
        let first = run();
        let second = run();
        check_estimate(&first, 2_000, 2_000);
        check_repeat(&first, &second);
        check_against_reference(&first, bs_call_ref(), 0.05);

        b.iter(|| {
            black_box(
                engine
                    .price(McPricingInputs {
                        rng: &rng,
                        process: black_box(&process),
                        disc: &disc,
                        initial_state: black_box(&[SPOT]),
                        payoff: &payoff,
                        currency: Currency::USD,
                        discount_factor: df,
                    })
                    .expect("bench: LocalVol MC")
                    .estimate,
            )
        });
    });

    // 6. credit_line
    group.throughput(Throughput::Elements(2_000));
    group.bench_function("credit_line", |b| {
        let corr = [[1.0, 0.15, 0.35], [0.15, 1.0, -0.10], [0.35, -0.10, 1.0]];
        let util = UtilizationParams::new(0.8, 0.50, 0.15)
            .expect("valid util")
            .with_spread_sensitivity(0.20)
            .expect("valid spread sens");
        let rate = InterestRateSpec::Floating {
            params: HullWhite1FParams::new(0.10, 0.01, 0.03).expect("valid HW1F"),
            initial: 0.03,
        };
        let spread = CreditSpreadParams::new(0.50, 0.02, 0.08, 0.02).expect("valid spread");
        let params = CreditLineProcessParams::new(util, rate, spread).with_correlation(corr);
        let initial_state = params.initial_state(0.40);
        let process = CreditLineProcess::new(params);
        let disc = CreditLineDiscretization::new(Some(&corr)).expect("valid credit line disc");
        let payoff = European::new(OptionType::Call, 0.50, 1.0, 52);
        let engine = serial_engine(2_000, 52);
        let rng = philox();
        let df = (-0.03_f64).exp();

        let run = || {
            engine
                .price(McPricingInputs {
                    rng: &rng,
                    process: &process,
                    disc: &disc,
                    initial_state: &initial_state,
                    payoff: &payoff,
                    currency: Currency::USD,
                    discount_factor: df,
                })
                .expect("CreditLine MC")
                .estimate
        };
        let first = run();
        let second = run();
        check_estimate(&first, 2_000, 2_000);
        check_repeat(&first, &second);
        assert!(first.mean.amount() > 0.0 && first.mean.amount() < 0.50);

        b.iter(|| {
            black_box(
                engine
                    .price(McPricingInputs {
                        rng: &rng,
                        process: black_box(&process),
                        disc: &disc,
                        initial_state: black_box(&initial_state),
                        payoff: &payoff,
                        currency: Currency::USD,
                        discount_factor: df,
                    })
                    .expect("bench: CreditLine MC")
                    .estimate,
            )
        });
    });

    group.finish();
}

fn bench_mc_greeks(c: &mut Criterion) {
    let mut group = c.benchmark_group("mc_greeks");
    group.throughput(Throughput::Elements(5_000));

    // 1. lrm_delta_vega
    group.bench_function("lrm_delta_vega", |b| {
        let bs = bs_greeks_ref();
        let pricer = PathDependentPricer::new(
            PathDependentPricerConfig::new(5_000)
                .with_seed(SEED)
                .with_parallel(false),
        );
        let process = gbm();
        let payoff = european_call(52);
        let df = discount();
        let run = || {
            let grid = TimeGrid::uniform(1.0, 52).expect("valid grid");
            pricer
                .price_with_lrm_greeks_from_payoff(&process, SPOT, grid, &payoff, Currency::USD, df)
                .expect("LRM Greeks")
        };
        let r1 = run();
        let r2 = run();
        check_against_reference(&r1.price, bs_call_ref(), 1e-8);
        assert!((r1.delta.mean - bs.get_delta()).abs() <= 6.0 * r1.delta.stderr + 1e-6);
        assert!((r1.vega.mean - bs.get_vega()).abs() <= 6.0 * r1.vega.stderr + 1e-6);
        assert_eq!(
            r1.price.mean.amount().to_bits(),
            r2.price.mean.amount().to_bits()
        );
        assert_eq!(r1.delta.mean.to_bits(), r2.delta.mean.to_bits());
        assert_eq!(r1.vega.mean.to_bits(), r2.vega.mean.to_bits());

        b.iter(|| {
            let grid = TimeGrid::uniform(1.0, 52).expect("valid grid");
            black_box(
                pricer
                    .price_with_lrm_greeks_from_payoff(
                        black_box(&process),
                        black_box(SPOT),
                        grid,
                        &payoff,
                        Currency::USD,
                        df,
                    )
                    .expect("bench: LRM Greeks"),
            )
        });
    });

    // 2. finite_diff_delta_crn
    group.bench_function("finite_diff_delta_crn", |b| {
        let bs = bs_greeks_ref();
        let engine = serial_engine(5_000, 52);
        let process = gbm();
        let disc = exact_gbm();
        let payoff = european_call(52);
        let inputs = FiniteDiffInputs {
            engine: &engine,
            seed: SEED,
            process: &process,
            disc: &disc,
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: discount(),
        };
        let FiniteDiffEstimate {
            mean: d1,
            stderr: se1,
            ..
        } = finite_diff_delta_from_inputs(&inputs, SPOT, 0.01).expect("CRN delta");
        let FiniteDiffEstimate {
            mean: d2,
            stderr: se2,
            ..
        } = finite_diff_delta_from_inputs(&inputs, SPOT, 0.01).expect("CRN delta repeat");
        assert!(d1.is_finite() && se1.is_finite() && se1 > 0.0);
        assert!((d1 - bs.get_delta()).abs() <= 6.0 * se1 + 0.002);
        assert_eq!(d1.to_bits(), d2.to_bits());
        assert_eq!(se1.to_bits(), se2.to_bits());

        b.iter(|| {
            black_box(
                finite_diff_delta_from_inputs(&inputs, black_box(SPOT), black_box(0.01))
                    .expect("bench: CRN delta"),
            )
        });
    });

    // 3. finite_diff_gamma_crn
    group.bench_function("finite_diff_gamma_crn", |b| {
        let bs = bs_greeks_ref();
        let engine = serial_engine(5_000, 52);
        let process = gbm();
        let disc = exact_gbm();
        let payoff = european_call(52);
        let inputs = FiniteDiffInputs {
            engine: &engine,
            seed: SEED,
            process: &process,
            disc: &disc,
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: discount(),
        };
        let FiniteDiffEstimate {
            mean: g1,
            stderr: se1,
            ..
        } = finite_diff_gamma_from_inputs(&inputs, SPOT, 0.02).expect("CRN gamma");
        let FiniteDiffEstimate {
            mean: g2,
            stderr: se2,
            ..
        } = finite_diff_gamma_from_inputs(&inputs, SPOT, 0.02).expect("CRN gamma repeat");
        assert!(g1.is_finite() && se1.is_finite() && se1 > 0.0);
        assert!((g1 - bs.get_gamma()).abs() <= 6.0 * se1 + 0.005);
        assert_eq!(g1.to_bits(), g2.to_bits());
        assert_eq!(se1.to_bits(), se2.to_bits());

        b.iter(|| {
            black_box(
                finite_diff_gamma_from_inputs(&inputs, black_box(SPOT), black_box(0.02))
                    .expect("bench: CRN gamma"),
            )
        });
    });

    group.finish();
}

fn bench_mc_simulate_paths(c: &mut Criterion) {
    let mut group = c.benchmark_group("mc_simulate_paths");

    // 1. gbm_5000x100
    group.throughput(Throughput::Elements(5_000));
    group.bench_function("gbm_5000x100", |b| {
        let spec = PathSimulationSpec {
            process: ProcessSpec::Gbm(GbmParams::new(RATE, DIV, VOL).expect("valid GBM")),
            scheme: SchemeSpec::Default,
            initial_state: vec![SPOT],
            time_grid: TimeGridSpec::Uniform {
                expiry: 1.0,
                num_steps: 100,
            },
            num_paths: 5_000,
            seed: SEED,
            antithetic: false,
            fbm: None,
        };
        let s1 = simulate_paths(&spec).expect("simulate GBM paths");
        let s2 = simulate_paths(&spec).expect("simulate GBM paths repeat");
        assert_eq!(s1.validate().expect("valid summary"), [5_000, 101, 1]);
        let terms = s1
            .terminal_values(0)
            .expect("terminal values")
            .expect("spot factor");
        let (mean, stderr) = sample_mean_stderr(&terms);
        let expected_fwd = SPOT * (RATE - DIV).exp();
        assert!((mean - expected_fwd).abs() <= 6.0 * stderr);
        assert!(
            s1.values
                .iter()
                .map(|v| v.to_bits())
                .eq(s2.values.iter().map(|v| v.to_bits()))
        );

        b.iter(|| black_box(simulate_paths(black_box(&spec)).expect("bench: simulate GBM")));
    });

    // 2. heston_2000x52
    group.throughput(Throughput::Elements(2_000));
    group.bench_function("heston_2000x52", |b| {
        let spec = PathSimulationSpec {
            process: ProcessSpec::Heston(
                HestonProcessParams::new(0.03, 0.0, 2.0, 0.04, 0.3, -0.7, 0.04)
                    .expect("valid Heston"),
            ),
            scheme: SchemeSpec::Default,
            initial_state: vec![SPOT],
            time_grid: TimeGridSpec::Uniform {
                expiry: 1.0,
                num_steps: 52,
            },
            num_paths: 2_000,
            seed: SEED,
            antithetic: false,
            fbm: None,
        };
        let s1 = simulate_paths(&spec).expect("simulate Heston paths");
        let s2 = simulate_paths(&spec).expect("simulate Heston paths repeat");
        assert_eq!(s1.validate().expect("valid summary"), [2_000, 53, 2]);
        let spots = s1
            .terminal_values(0)
            .expect("terminal spots")
            .expect("spot factor");
        let vars = s1
            .terminal_values(1)
            .expect("terminal variances")
            .expect("variance factor");
        let (mean, stderr) = sample_mean_stderr(&spots);
        assert!((mean - SPOT * 0.03_f64.exp()).abs() <= 6.0 * stderr + 0.5);
        assert!(vars.iter().all(|&v| v.is_finite() && v >= 0.0));
        assert!(
            s1.values
                .iter()
                .map(|v| v.to_bits())
                .eq(s2.values.iter().map(|v| v.to_bits()))
        );

        b.iter(|| black_box(simulate_paths(black_box(&spec)).expect("bench: simulate Heston")));
    });

    // 3. path_capture_500_of_5000
    group.throughput(Throughput::Elements(5_000));
    group.bench_function("path_capture_500_of_5000", |b| {
        let engine = capture_engine(5_000, 52, 500);
        let process = gbm();
        let disc = exact_gbm();
        let payoff = european_call(52);
        let rng = philox();
        let df = discount();
        let engine = McEngine::new(engine.config().clone().process_params(process.metadata()));

        let run = || {
            engine
                .price(McPricingInputs {
                    rng: &rng,
                    process: &process,
                    disc: &disc,
                    initial_state: &[SPOT],
                    payoff: &payoff,
                    currency: Currency::USD,
                    discount_factor: df,
                })
                .expect("price")
        };

        let r1 = run();
        let r2 = run();
        let est = &r1.estimate;
        assert_eq!(est.num_paths, 5_000);
        assert_eq!(est.num_simulated_paths, 5_000);
        assert_eq!(est.mean.currency(), Currency::USD);
        let ds1 = r1
            .capture
            .as_ref()
            .expect("capture and distribution requested")
            .paths
            .as_ref()
            .expect("captured paths");
        let ds2 = r2
            .capture
            .as_ref()
            .expect("capture and distribution requested")
            .paths
            .as_ref()
            .expect("captured paths repeat");
        let distribution = ds1
            .distribution
            .as_ref()
            .expect("capture and distribution requested");
        let med = distribution.median;
        assert!(
            distribution.min <= distribution.percentile_25
                && distribution.percentile_25 <= med
                && med <= distribution.percentile_75
                && distribution.percentile_75 <= distribution.max
        );
        assert_eq!(ds1.num_paths_total, 5_000);
        assert_eq!(ds1.paths.len(), 500);
        assert_eq!(ds1.paths.len(), ds2.paths.len());
        check_against_reference(est, bs_call_ref(), 1e-8);
        assert_eq!(
            est.mean.amount().to_bits(),
            r2.estimate.mean.amount().to_bits()
        );
        assert_eq!(
            est.stderr.expect("standard error").to_bits(),
            r2.estimate.stderr.expect("standard error").to_bits()
        );
        assert_eq!(
            med.to_bits(),
            ds2.distribution
                .as_ref()
                .expect("capture and distribution requested")
                .median
                .to_bits()
        );

        b.iter(|| {
            black_box(
                engine
                    .price(McPricingInputs {
                        rng: &rng,
                        process: black_box(&process),
                        disc: &disc,
                        initial_state: black_box(&[SPOT]),
                        payoff: &payoff,
                        currency: Currency::USD,
                        discount_factor: df,
                    })
                    .expect("bench: price"),
            )
        });
    });

    group.finish();
}

fn bench_mc_cholesky_fbm(c: &mut Criterion) {
    let mut group = c.benchmark_group("mc_cholesky_fbm");

    for &n in &[64_usize, 128] {
        group.throughput(Throughput::Elements((n * (n + 1) / 2) as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let times: Vec<f64> = (0..=n).map(|i| i as f64 / n as f64).collect();
            let h = 0.1_f64;
            let generator = CholeskyFbm::new(&times, h).expect("valid CholeskyFbm");
            assert_eq!(generator.num_steps(), n);
            assert_eq!(generator.normals_per_step(), 1);

            let mut rng = philox();
            let mut normals = vec![0.0_f64; n];
            rng.fill_std_normals(&mut normals).expect("valid normals");
            let mut out1 = vec![0.0_f64; n];
            let mut out2 = vec![0.0_f64; n];
            let mut dirty_out = vec![999.0_f64; n];
            generator.generate(&normals, &mut out1);
            generator.generate(&normals, &mut out2);
            generator.generate(&normals, &mut dirty_out);
            assert!(out1.iter().all(|v| v.is_finite()));
            assert!(
                out1.iter()
                    .map(|v| v.to_bits())
                    .eq(out2.iter().map(|v| v.to_bits()))
            );
            assert!(
                out1.iter()
                    .map(|v| v.to_bits())
                    .eq(dirty_out.iter().map(|v| v.to_bits())),
                "CholeskyFbm::generate must overwrite dirty buffer bit-for-bit"
            );

            // Exact algebraic covariance check: recover L via basis vectors and verify L L^T == Sigma.
            let mut l_cols = vec![vec![0.0_f64; n]; n];
            let mut e_col = vec![0.0_f64; n];
            for col in 0..n {
                e_col[col] = 1.0;
                generator.generate(&e_col, &mut l_cols[col]);
                e_col[col] = 0.0;
            }
            let hurst = HurstExponent::new(h).expect("valid H");
            for i in 0..n {
                for j in i..n {
                    let dot: f64 = (0..=i).map(|k| l_cols[k][i] * l_cols[k][j]).sum();
                    let expected = fbm_increment_covariance(
                        times[i],
                        times[i + 1],
                        times[j],
                        times[j + 1],
                        hurst,
                    )
                    .expect("valid fbm covariance");
                    assert!(
                        (dot - expected).abs() < 1e-12,
                        "CholeskyFbm covariance mismatch at ({i}, {j}): {dot} vs {expected}"
                    );
                }
            }

            let mut out = vec![0.0_f64; n];
            b.iter(|| {
                generator.generate(black_box(&normals), &mut out);
                black_box(out.as_slice());
            });
        });
    }

    group.finish();
}

criterion_group!(
    benches,
    bench_mc_parallel_scaling,
    bench_mc_payoffs,
    bench_mc_processes,
    bench_mc_greeks,
    bench_mc_simulate_paths,
    bench_mc_cholesky_fbm
);
criterion_main!(benches);
