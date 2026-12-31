//! Extended Monte Carlo benchmarks covering parallel scaling, path-dependent payoffs,
//! additional stochastic processes, LRM/CRN Greeks, path simulation, and Cholesky fBM.
//!
//! Each selected case builds its processes, payoffs and engines before timing.
//! Payoffs, processes and Greeks compare methods at one path count; the scheme
//! cases time one full price or simulation per iteration.

#[path = "support/fixtures.rs"]
mod fixtures;

use criterion::{Bencher, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::term_structures::ForwardVarianceCurve;
use finstack_quant_core::math::fractional::HurstExponent;
use finstack_quant_core::math::stats::OnlineStats;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::BarrierType;
use finstack_quant_models::capture::PathRequest;
use finstack_quant_models::monte_carlo::discretization::cheyette_rough::CheyetteRoughEuler;
use finstack_quant_models::monte_carlo::discretization::credit_line::CreditLineDiscretization;
use finstack_quant_models::monte_carlo::discretization::euler::LogEuler;
use finstack_quant_models::monte_carlo::discretization::qe_cir::QeCir;
use finstack_quant_models::monte_carlo::discretization::rough_bergomi::RoughBergomiEuler;
use finstack_quant_models::monte_carlo::discretization::schwartz_smith::ExactSchwartzSmith;
use finstack_quant_models::monte_carlo::engine::{
    FractionalPath, McEngine, McEngineConfig, McPricingInputs, simulate_path_fractional,
};
use finstack_quant_models::monte_carlo::greeks::finite_diff::{
    FiniteDiffInputs, FiniteDiffUnit, finite_diff_from_inputs,
};
use finstack_quant_models::monte_carlo::payoff::asian::{Asian, AveragingMethod};
use finstack_quant_models::monte_carlo::payoff::autocallable::{
    AutocallableParams, AutocallablePayoff, FinalPayoffType, TriggerConvention,
};
use finstack_quant_models::monte_carlo::payoff::barrier::{
    BarrierBridge, BarrierMonitoring, BarrierOptionParams, BarrierOptionPayoff,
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
use finstack_quant_models::monte_carlo::process::cir::{CirParams, CirProcess};
use finstack_quant_models::monte_carlo::process::credit_line::{
    CreditLineProcess, CreditLineProcessParams, CreditSpreadParams, InterestRateSpec,
    UtilizationParams,
};
use finstack_quant_models::monte_carlo::process::gbm::GbmParams;
use finstack_quant_models::monte_carlo::process::heston::HestonProcessParams;
use finstack_quant_models::monte_carlo::process::local_vol::{LocalVolParams, LocalVolProcess};
use finstack_quant_models::monte_carlo::process::ou::HullWhite1FParams;
use finstack_quant_models::monte_carlo::process::rough_bergomi::{
    RoughBergomiParams, RoughBergomiProcess,
};
use finstack_quant_models::monte_carlo::process::schwartz_smith::{
    SchwartzSmithParams, SchwartzSmithProcess,
};
use finstack_quant_models::monte_carlo::rng::fbm::{CholeskyFbm, FractionalNoiseGenerator};
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::monte_carlo::rng::volterra::RiemannLiouvilleVolterra;
use finstack_quant_models::monte_carlo::simulate::{
    PathSimulationSpec, ProcessSpec, SchemeSpec, TimeGridSpec, simulate_paths,
};
use finstack_quant_models::monte_carlo::traits::{
    Discretization, ProcessMetadata, RandomStream, StochasticProcess,
};
use finstack_quant_models::types::OptionType;
use finstack_quant_models::volatility::local_vol::LocalVolSurface;
use fixtures::{
    DIV, RATE, SEED, SPOT, STRIKE, VOL, discount, european_call, exact_gbm, gbm, heston,
    heston_discount, philox, qe_heston, serial_engine,
};
use std::hint::black_box;

/// Times one engine price per iteration.
fn time_price<R, P, D, F>(
    b: &mut Bencher<'_>,
    engine: &McEngine,
    inputs: McPricingInputs<'_, R, P, D, F>,
) where
    R: RandomStream,
    P: StochasticProcess,
    D: Discretization<P> + Clone,
    F: Payoff,
{
    let price = || {
        engine
            .price(McPricingInputs {
                process: black_box(inputs.process),
                initial_state: black_box(inputs.initial_state),
                ..inputs
            })
            .expect("Monte Carlo price")
            .estimate
    };
    let paths = engine.config().num_paths;
    let estimate = price();
    assert_eq!(
        (estimate.num_paths, estimate.num_simulated_paths),
        (paths, paths)
    );
    b.iter(|| black_box(price()));
}

/// Call on the short rate at `maturity_step`.
#[derive(Clone)]
struct ShortRateCallPayoff {
    strike: f64,
    maturity_step: usize,
    last: Option<f64>,
}

impl ShortRateCallPayoff {
    fn new(strike: f64, maturity_step: usize) -> Self {
        Self {
            strike,
            maturity_step,
            last: None,
        }
    }
}

impl Payoff for ShortRateCallPayoff {
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        if state.step == self.maturity_step {
            let rate = state
                .get(StateKey::ShortRate)
                .filter(|v| v.is_finite())
                .ok_or_else(|| {
                    finstack_quant_core::Error::Validation("short-rate observation required".into())
                })?;
            self.last = Some(rate);
        }
        Ok(())
    }

    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        let observed = self.last.ok_or_else(|| {
            finstack_quant_core::Error::Validation("missing maturity observation".into())
        })?;
        Money::new(OptionType::Call.intrinsic(observed, self.strike), currency)
    }

    fn reset(&mut self) {
        self.last = None;
    }

    fn max_event_step(&self) -> Option<usize> {
        Some(self.maturity_step)
    }
}

fn bench_mc_parallel_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("mc_parallel_scaling");
    let engine = |paths: usize, parallel: bool| {
        McEngine::new(
            McEngineConfig::uniform(paths, 1.0, 52)
                .expect("valid engine config")
                .parallel(parallel)
                .antithetic(false),
        )
    };

    for (label, parallel) in [("gbm_40000_serial", false), ("gbm_40000_parallel", true)] {
        group.throughput(Throughput::Elements(40_000));
        group.bench_function(label, |b| {
            time_price(
                b,
                &engine(40_000, parallel),
                McPricingInputs {
                    rng: &philox(),
                    process: &gbm(),
                    disc: &exact_gbm(),
                    initial_state: &[SPOT],
                    payoff: &european_call(52),
                    currency: Currency::USD,
                    discount_factor: discount(),
                },
            );
        });
    }

    for (label, parallel) in [
        ("heston_20000_serial", false),
        ("heston_20000_parallel", true),
    ] {
        group.throughput(Throughput::Elements(20_000));
        group.bench_function(label, |b| {
            time_price(
                b,
                &engine(20_000, parallel),
                McPricingInputs {
                    rng: &philox(),
                    process: &heston(),
                    disc: &qe_heston(),
                    initial_state: &[SPOT, 0.04],
                    payoff: &european_call(52),
                    currency: Currency::USD,
                    discount_factor: heston_discount(),
                },
            );
        });
    }

    group.finish();
}

/// Times `payoff` on one-asset GBM paths.
fn time_gbm_payoff(b: &mut Bencher<'_>, engine: &McEngine, payoff: &impl Payoff, df: f64) {
    time_price(
        b,
        engine,
        McPricingInputs {
            rng: &philox(),
            process: &gbm(),
            disc: &exact_gbm(),
            initial_state: &[SPOT],
            payoff,
            currency: Currency::USD,
            discount_factor: df,
        },
    );
}

fn bench_mc_payoffs(c: &mut Criterion) {
    let mut group = c.benchmark_group("mc_payoffs");

    group.throughput(Throughput::Elements(5_000));
    group.bench_function("asian_arith", |b| {
        let payoff = Asian::new(
            OptionType::Call,
            STRIKE,
            1.0,
            AveragingMethod::Arithmetic,
            (1..=52).collect(),
        )
        .expect("weekly fixing schedule");
        time_gbm_payoff(b, &serial_engine(5_000, 52), &payoff, discount());
    });

    group.bench_function("barrier_cont", |b| {
        let payoff = BarrierOptionPayoff::new(BarrierOptionParams {
            strike: STRIKE,
            barrier: 120.0,
            barrier_type: BarrierType::UpAndOut,
            option_type: OptionType::Call,
            rebate: None,
            notional: 1.0,
            maturity_step: 52,
            bridge: BarrierBridge::Gbm { sigma: VOL },
            time_grid: &TimeGrid::uniform(1.0, 52).expect("weekly grid"),
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
        });
        time_gbm_payoff(b, &serial_engine(5_000, 52), &payoff, discount());
    });

    group.bench_function("lookback_cont", |b| {
        let payoff = Lookback::new(OptionType::Call, STRIKE, 1.0, 52)
            .with_continuous_monitoring(VOL)
            .expect("valid continuous lookback");
        time_gbm_payoff(b, &serial_engine(5_000, 52), &payoff, discount());
    });

    group.bench_function("autocallable_12q", |b| {
        let grid = TimeGrid::uniform(3.0, 36).expect("3Y grid");
        let observation_dates: Vec<f64> = (1..=12).map(|q| grid.get_times()[q * 3]).collect();
        // Each payment is discounted from its own date, relative to year three.
        let payment_df_ratios = observation_dates
            .iter()
            .map(|t| (RATE * (3.0 - t)).exp())
            .collect();
        let payoff = AutocallablePayoff::new(AutocallableParams {
            observation_dates,
            autocall_barriers: vec![1.05; 12],
            coupon_barriers: vec![0.80; 12],
            coupons: vec![0.02; 12],
            memory_coupons: true,
            final_payoff_type: FinalPayoffType::KnockInPut {
                final_barrier: 0.70,
                strike_ratio: 1.0,
            },
            notional: Money::from((100_i64, Currency::USD)),
            initial_spot: SPOT,
            payment_df_ratios,
        })
        .expect("valid autocallable");
        let engine = McEngine::new(McEngineConfig {
            num_paths: 5_000,
            time_grid: grid,
            use_parallel: false,
            chunk_size: None,
            seed: None,
            settlement_date: None,
            capture: None,
            process_params: None,
            antithetic: false,
        });
        time_gbm_payoff(b, &engine, &payoff, (-3.0 * RATE).exp());
    });

    group.bench_function("cliquet_12m", |b| {
        let grid = TimeGrid::uniform(1.0, 48).expect("1Y 48-step grid");
        let payoff = CliquetCallPayoff::new(CliquetCallParams {
            reset_dates: (1..=12).map(|m| grid.get_times()[m * 4]).collect(),
            local_cap: 0.05,
            local_floor: -0.03,
            global_cap: 0.25,
            global_floor: 0.0,
            notional: Money::from((100_i64, Currency::USD)),
            initial_spot: SPOT,
            payoff_type: CliquetPayoffType::Additive,
        })
        .expect("valid cliquet");
        time_gbm_payoff(b, &serial_engine(5_000, 48), &payoff, discount());
    });

    group.throughput(Throughput::Elements(2_000));
    group.bench_function("range_accrual_252", |b| {
        let grid = TimeGrid::uniform(1.0, 252).expect("1Y 252-step grid");
        let payoff =
            RangeAccrualPayoff::new(grid.get_times()[1..].to_vec(), 85.0, 115.0, 0.08, 100.0)
                .expect("valid range accrual");
        time_gbm_payoff(b, &serial_engine(2_000, 252), &payoff, discount());
    });

    group.finish();
}

// Raw terminal payoff controls. The production engine populates observables,
// settles each European and reports the independent-stream sampling error.
fn terminal_estimate<P: StochasticProcess, D: Discretization<P> + Clone>(
    engine: &McEngine,
    process: &P,
    disc: &D,
    initial_state: &[f64],
    payoff: &European,
) -> MoneyEstimate {
    engine
        .price(McPricingInputs {
            rng: &philox(),
            process,
            disc,
            initial_state,
            payoff,
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect("raw terminal payoff")
        .estimate
}

fn bench_mc_processes(c: &mut Criterion) {
    let mut group = c.benchmark_group("mc_processes");

    group.throughput(Throughput::Elements(500));
    group.bench_function("rough_bergomi_10_knots", |b| {
        // Expected variance rising from 4% to 5.3% over the year.
        let forward_variance: Vec<(f64, f64)> = (0..10)
            .map(|i| {
                let t = f64::from(i) / 9.0;
                (t, 0.055 - 0.015 * (-2.0 * t).exp())
            })
            .collect();
        let n_paths = 500_u64;
        let n_steps = 64_usize;
        let params = RoughBergomiParams::new(
            RATE,
            DIV,
            HurstExponent::new(0.1).expect("valid H"),
            1.9,
            -0.9,
            ForwardVarianceCurve::from_points(&forward_variance).expect("valid variance curve"),
        )
        .expect("valid RoughBergomiParams");
        let spec = PathSimulationSpec {
            process: ProcessSpec::RoughBergomi(params.clone()),
            scheme: SchemeSpec::RoughBergomiEuler,
            initial_state: vec![SPOT],
            time_grid: TimeGridSpec::Uniform {
                expiry: 1.,
                num_steps: n_steps,
            },
            num_paths: n_paths,
            seed: SEED,
            antithetic: false,
            use_parallel: false,
        };
        let first = simulate_paths(&spec).unwrap();
        assert_eq!(first.values, simulate_paths(&spec).unwrap().values);
        assert!(first.values.iter().all(|&v| v > 0. && v.is_finite()));
        assert_eq!(first.validate().unwrap(), [500, 65, 1]);
        // Offline V8 Philox replay of all 500 streams, using direct RL
        // convolution and the discrete Gaussian variance compensator.
        let spots = first.terminal_values(0).unwrap().expect("terminal spots");
        assert!((mean(&spots).unwrap().unwrap() - 102.649_269_513_059_11).abs() < 1e-10);
        assert!((std_dev(&spots).unwrap().unwrap() - 16.944_304_085_635_94).abs() < 1e-10);

        b.iter(|| black_box(run_paths(black_box(STRIKE))));
    });

    group.bench_function("cheyette_rough_10_knots", |b| {
        // Initial forward curve rising from 2.5% to 3.8% over nine years.
        let forward_curve: Vec<(f64, f64)> = (0..10)
            .map(|year| {
                let t = f64::from(year);
                (t, 0.04 - 0.015 * (-t / 4.0).exp())
            })
            .collect();
        let n_paths = 500_u64;
        let n_steps = 64_usize;
        let params = CheyetteRoughVolParams::new(
            0.03,
            BaseVolatility::flat(0.005).expect("flat base vol"),
            HurstExponent::new(0.1).expect("valid H"),
            1.5,
            -0.3,
            &forward_curve,
        )
        .expect("valid CheyetteRoughVolParams");
        let process = CheyetteRoughVolProcess::new(params);
        let volterra = RiemannLiouvilleVolterra::new(1.0, n_steps, 0.1).expect("valid Volterra");
        let grid = TimeGrid::uniform(1.0, n_steps).expect("valid 64-step grid");
        let run_paths = |strike: f64| -> (f64, f64) {
            let mut disc = CheyetteRoughEuler::new();
            disc.prepare(&process, &grid);
            let root_rng = PhiloxRng::new(SEED);
            let mut payoff = ShortRateCallPayoff::new(strike, n_steps);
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
                volterra.driving_normals_into(&normals, &mut driving);
                let fpath = FractionalPath {
                    time_grid: &grid,
                    process: &process,
                    disc: &disc,
                    initial_state: &[0.0, 0.0],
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
                stats.update(val).expect("finite Cheyette rough sample");
            }
            (
                stats.get_mean().expect("mean").expect("nonempty"),
                stats.get_stderr().expect("stderr").expect("nonempty"),
            )
        };

        b.iter(|| black_box(run_paths(black_box(0.03))));
    });

    group.throughput(Throughput::Elements(5_000));
    group.bench_function("schwartz_smith", |b| {
        let params = SchwartzSmithParams::new(1.5, 0.3, 0.02, 0.15, -0.3).expect("valid SS");
        let process =
            SchwartzSmithProcess::from_spot(params, SPOT, Some(0.0)).expect("Schwartz-Smith spot");
        time_price(
            b,
            &serial_engine(5_000, 52),
            McPricingInputs {
                rng: &philox(),
                process: &process,
                disc: &ExactSchwartzSmith::new(),
                initial_state: &process.initial_state(),
                payoff: &european_call(52),
                currency: Currency::USD,
                discount_factor: discount(),
            },
        );
    });

    group.bench_function("cir_qe", |b| {
        time_price(
            b,
            &serial_engine(5_000, 52),
            McPricingInputs {
                rng: &philox(),
                process: &CirProcess::new(CirParams::new(2.0, 0.04, 0.3).expect("valid CIR")),
                disc: &QeCir::new(),
                initial_state: &[0.04],
                payoff: &European::new(OptionType::Call, 0.04, 1.0, 52),
                currency: Currency::USD,
                discount_factor: (-0.04_f64).exp(),
            },
        );
    });

    group.throughput(Throughput::Elements(2_000));
    group.bench_function("local_vol", |b| {
        let expiries = vec![0.25, 0.5, 1.0];
        let strikes = vec![70.0, 85.0, 100.0, 115.0, 130.0];
        // Downward skew that flattens with expiry.
        let vols = expiries
            .iter()
            .flat_map(|t| {
                strikes
                    .iter()
                    .map(move |k| VOL - 0.10 * (k / SPOT).ln() / (0.5 + t))
            })
            .collect();
        let surface = LocalVolSurface::new(expiries, strikes, vols).expect("valid local vols");
        let params = LocalVolParams::new(RATE, DIV, surface).expect("valid LocalVolParams");
        time_price(
            b,
            &serial_engine(2_000, 100),
            McPricingInputs {
                rng: &philox(),
                process: &LocalVolProcess::new(params).expect("valid LocalVolProcess"),
                disc: &LogEuler::new(),
                initial_state: &[SPOT],
                payoff: &european_call(100),
                currency: Currency::USD,
                discount_factor: discount(),
            },
        );
    });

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
        time_price(
            b,
            &serial_engine(2_000, 52),
            McPricingInputs {
                rng: &philox(),
                process: &CreditLineProcess::new(params),
                disc: &CreditLineDiscretization::new(Some(&corr)).expect("valid credit line disc"),
                initial_state: &initial_state,
                payoff: &European::new(OptionType::Call, 0.50, 1.0, 52),
                currency: Currency::USD,
                discount_factor: (-0.03_f64).exp(),
            },
        );
    });

    group.finish();
}

fn bench_mc_greeks(c: &mut Criterion) {
    let mut group = c.benchmark_group("mc_greeks");
    group.throughput(Throughput::Elements(5_000));

    group.bench_function("lrm_delta_vega", |b| {
        let pricer =
            PathDependentPricer::new(PathDependentPricerConfig::new(5_000, SEED, false, false));
        let process = gbm();
        let payoff = european_call(52);
        let df = discount();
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

    group.bench_function("finite_diff_delta_crn", |b| {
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
        b.iter(|| {
            black_box(
                finite_diff_from_inputs(
                    &inputs,
                    black_box(SPOT),
                    black_box(0.01),
                    FiniteDiffUnit::CurrencyPerSpot,
                )
                .expect("bench: CRN delta"),
            )
        });
    });

    group.bench_function("finite_diff_gamma_crn", |b| {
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
        b.iter(|| {
            black_box(
                finite_diff_from_inputs(
                    &inputs,
                    black_box(SPOT),
                    black_box(0.02),
                    FiniteDiffUnit::CurrencyPerSpotSquared,
                )
                .expect("bench: CRN gamma"),
            )
        });
    });

    group.finish();
}

fn bench_mc_simulate_paths(c: &mut Criterion) {
    let mut group = c.benchmark_group("mc_simulate_paths");

    group.throughput(Throughput::Elements(5_000));
    group.bench_function("gbm_5000x100", |b| {
        let spec = PathSimulationSpec {
            process: ProcessSpec::Gbm(GbmParams::new(RATE, DIV, VOL).expect("valid GBM")),
            scheme: SchemeSpec::Exact,
            initial_state: vec![SPOT],
            time_grid: TimeGridSpec::Uniform {
                expiry: 1.0,
                num_steps: 100,
            },
            num_paths: 5_000,
            seed: SEED,
            antithetic: false,
            use_parallel: false,
        };
        let paths = simulate_paths(&spec).expect("simulated paths");
        assert_eq!(paths.validate().expect("valid summary"), [5_000, 101, 1]);

        b.iter(|| black_box(simulate_paths(black_box(&spec)).expect("bench: simulate GBM")));
    });

    group.throughput(Throughput::Elements(2_000));
    group.bench_function("heston_2000x52", |b| {
        let spec = PathSimulationSpec {
            process: ProcessSpec::Heston(
                HestonProcessParams::new(0.03, 0.0, 2.0, 0.04, 0.3, -0.7, 0.04)
                    .expect("valid Heston"),
            ),
            scheme: SchemeSpec::QeM,
            initial_state: vec![SPOT],
            time_grid: TimeGridSpec::Uniform {
                expiry: 1.0,
                num_steps: 52,
            },
            num_paths: 2_000,
            seed: SEED,
            antithetic: false,
            use_parallel: false,
        };
        let paths = simulate_paths(&spec).expect("simulated paths");
        assert_eq!(paths.validate().expect("valid summary"), [2_000, 53, 2]);

        b.iter(|| black_box(simulate_paths(black_box(&spec)).expect("bench: simulate Heston")));
    });

    group.throughput(Throughput::Elements(5_000));
    group.bench_function("path_capture_500_of_5000", |b| {
        let process = gbm();
        let disc = exact_gbm();
        let payoff = european_call(52);
        let rng = philox();
        let df = discount();
        let engine = McEngine::new(
            McEngineConfig::uniform(5_000, 1.0, 52)
                .expect("valid engine")
                .parallel(false)
                .antithetic(false)
                .capture(PathRequest::sample(500, SEED))
                .process_params(process.metadata()),
        );
        let price = || {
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
                .expect("captured price")
        };

        let result = price();
        assert_eq!(
            (
                result.estimate.num_paths,
                result.estimate.num_simulated_paths
            ),
            (5_000, 5_000)
        );
        let captured = result
            .capture
            .as_ref()
            .and_then(|capture| capture.paths.as_ref())
            .expect("captured paths");
        assert_eq!(
            (captured.num_paths_total, captured.paths.len()),
            (5_000, 500)
        );
        b.iter(|| black_box(price()));
    });

    group.finish();
}

fn bench_mc_cholesky_fbm(c: &mut Criterion) {
    let mut group = c.benchmark_group("mc_cholesky_fbm");

    for &n in &[64_usize, 128] {
        group.throughput(Throughput::Elements((n * (n + 1) / 2) as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            let times: Vec<f64> = (0..=n).map(|i| i as f64 / n as f64).collect();
            let generator = CholeskyFbm::new(&times, 0.1).expect("valid CholeskyFbm");
            assert_eq!(generator.num_steps(), n);
            assert_eq!(generator.normals_per_step(), 1);

            let mut rng = philox();
            let mut normals = vec![0.0_f64; n];
            rng.fill_std_normals(&mut normals).expect("valid normals");
            let mut out = vec![0.0_f64; n];
            generator.generate(&normals, &mut out);
            assert!(out.iter().all(|value| value.is_finite()));
            b.iter(|| {
                black_box(generator.generate(black_box(&normals)).unwrap());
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
