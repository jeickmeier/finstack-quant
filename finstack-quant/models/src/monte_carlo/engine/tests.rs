//! Execution, configuration, and diagnostics for Monte Carlo pricing.
//!
use super::*;
use crate::capture::PathRequest;
use crate::monte_carlo::results::MonteCarloResult;
use crate::monte_carlo::traits::{Discretization, PathState, Payoff, RandomStream};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::money::Money;

use crate::monte_carlo::discretization::exact::ExactGbm;
use crate::monte_carlo::payoff::vanilla::Digital;
use crate::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use crate::monte_carlo::rng::philox::PhiloxRng;

// A flat, deterministic market for event dispatch and validation checks.
fn constant_spot() -> GbmProcess {
    GbmProcess::new(GbmParams::new(0., 0., 0.).expect("flat market"))
}

fn equity_market() -> GbmProcess {
    GbmProcess::new(GbmParams::new(0.05, 0., 0.2).expect("valid GBM"))
}

fn equity_call(steps: usize) -> crate::monte_carlo::payoff::vanilla::European {
    crate::monte_carlo::payoff::vanilla::European::new(
        crate::types::OptionType::Call,
        80.,
        1.,
        steps,
    )
    .expect("valid payoff")
}

#[test]
fn test_uniform_engine_configuration() {
    let engine = McEngine::new(
        McEngineConfig::uniform(1000, 1.0, 100, true, false).expect("valid time grid"),
    );

    assert_eq!(engine.config().num_paths, 1000);
}

#[test]
fn literal_seed_grid_and_signed_discount_are_bound_to_the_run() {
    use crate::monte_carlo::payoff::vanilla::Forward;
    let grid = TimeGrid::from_times(vec![0., 0.125, 1.]).unwrap();
    let price = |discount_factor, seed| {
        let mut cfg = McEngineConfig::new(3, grid.clone(), false, true).capture(PathRequest::all());
        cfg.seed = seed;
        McEngine::new(cfg).price(McPricingInputs {
            rng: &PhiloxRng::with_stream(u64::MAX, 0),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.],
            payoff: &Forward::new(104., 1., 2).unwrap(),
            currency: Currency::EUR,
            discount_factor,
        })
    };
    // The flat forward pays -4 EUR. A negative rate can produce D > 1.
    let result = price(1.25, None).unwrap();
    assert_eq!(result.estimate.mean, Money::from((-5_i64, Currency::EUR)));
    assert_eq!(result.estimate.num_paths, 3);
    assert_eq!(result.estimate.num_simulated_paths, 6);
    let run = result.run.as_ref().unwrap();
    assert_eq!(run.seed, Some(u64::MAX));
    assert_eq!(run.times, [0., 0.125, 1.]);
    assert_eq!(
        result
            .capture
            .as_ref()
            .unwrap()
            .paths
            .as_ref()
            .unwrap()
            .run
            .as_ref(),
        Some(run)
    );
    assert!(price(1., Some(0)).is_err());
    for invalid in [0., -1., 1e-29, 1e300, f64::INFINITY, f64::NAN] {
        assert!(price(invalid, None).is_err());
    }
}

#[test]
fn test_basic_pricing() {
    use crate::monte_carlo::payoff::vanilla::European;
    use crate::types::OptionType;
    let engine = McEngine::new(McEngineConfig::uniform(100, 1.0, 10, false, false).unwrap());
    let result = engine
        .price(McPricingInputs {
            rng: &PhiloxRng::with_stream(42, 0),
            process: &GbmProcess::new(GbmParams::new(0.05, 0., 0.2).unwrap()),
            disc: &ExactGbm::new(),
            initial_state: &[100.],
            payoff: &European::new(OptionType::Call, 100., 1., 10).expect("valid payoff"),
            currency: Currency::USD,
            discount_factor: 0.951229424500714,
        })
        .expect("seeded European call")
        .estimate;
    // Independent Random123 streams and NumPy lognormal terminal payoffs.
    // Allow 1e-12 for stepwise exponentials and sample reduction.
    assert!((result.mean.amount() - 10.074660187331032).abs() < 1e-12);
    assert!((result.stderr.unwrap() - 1.283565441314876).abs() < 1e-12);
    assert_eq!(result.num_paths, 100);
}

#[test]
fn test_parallel_execution_error_propagation() {
    // Independently evaluated Philox seed 2. Only path 87 finishes above
    // 156 (160.72954), so the second worker chunk fails at discounting.
    let engine = McEngine::new(
        McEngineConfig::uniform(100, 1., 10, true, false)
            .unwrap()
            .chunk_size(50),
    );
    let err = engine
        .price(McPricingInputs {
            rng: &PhiloxRng::with_stream(2, 0),
            process: &GbmProcess::new(GbmParams::new(0.05, 0., 0.2).unwrap()),
            disc: &ExactGbm::new(),
            initial_state: &[100.],
            payoff: &Digital::call(156., Money::new(1e20, Currency::USD).unwrap(), 10).unwrap(),
            currency: Currency::USD,
            discount_factor: 1e10,
        })
        .expect_err("a failed worker invalidates the estimate");
    assert!(
        err.to_string()
            .contains("invalid discounted payoff on path 87:"),
        "{err}"
    );
}

#[test]
fn test_serial_vs_parallel_consistency() {
    // Constant-payoff case: serial and parallel agree exactly because a constant
    // reduces order-independently. See
    // `test_serial_vs_parallel_bit_identical_for_varying_payoff` for the meaningful
    // varying-payoff case that actually exercises the reduction order.
    let engine_serial = McEngine::new(
        McEngineConfig::uniform(1000, 1.0, 10, false, false).expect("valid time grid"),
    );

    let engine_parallel = McEngine::new(
        McEngineConfig::uniform(1000, 1.0, 10, true, false)
            .expect("valid time grid")
            .chunk_size(200),
    );

    let rng_serial = PhiloxRng::with_stream(42, 0);
    let rng_parallel = PhiloxRng::with_stream(42, 0);
    let process = constant_spot();
    let disc = ExactGbm::new();
    let initial_state = vec![100.0];
    let payoff = Digital::call(1., Money::new(100., Currency::USD).unwrap(), 1).unwrap();

    let serial_result = engine_serial
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &rng_serial,
            process: &process,
            disc: &disc,
            initial_state: &initial_state,
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect("should succeed")
        .estimate;

    let parallel_result = engine_parallel
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &rng_parallel,
            process: &process,
            disc: &disc,
            initial_state: &initial_state,
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect("should succeed")
        .estimate;

    // Both should succeed and produce same results (deterministic RNG)
    assert_eq!(serial_result.num_paths, 1000);
    assert_eq!(parallel_result.num_paths, 1000);
    assert_eq!(serial_result.mean.amount(), 100.);
    assert_eq!(parallel_result.mean.amount(), 100.);
    assert_eq!(serial_result.mean.amount(), parallel_result.mean.amount());
}

#[test]
fn test_serial_vs_parallel_bit_identical_for_varying_payoff() {
    // Equal chunk boundaries preserve the reduction tree for a varying
    // payoff with independent Philox streams.
    let build = |parallel: bool| {
        McEngine::new(
            McEngineConfig::uniform(1000, 1.0, 10, parallel, false)
                .expect("valid time grid")
                .chunk_size(64),
        )
    };
    let engine_serial = build(false);
    let engine_parallel = build(true);

    let rng = PhiloxRng::with_stream(42, 0);
    let process = equity_market();
    let disc = ExactGbm::new();
    let initial_state = vec![100.0];
    let payoff = equity_call(10);

    let serial = engine_serial
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &rng,
            process: &process,
            disc: &disc,
            initial_state: &initial_state,
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 0.95,
        })
        .expect("serial pricing should succeed")
        .estimate;
    let parallel = engine_parallel
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &rng,
            process: &process,
            disc: &disc,
            initial_state: &initial_state,
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 0.95,
        })
        .expect("parallel pricing should succeed")
        .estimate;

    // NumPy Philox4x32-10 seed 42, ten exact GBM increments. Tolerance
    // covers the stepwise exponential and parallel reduction roundoff.
    assert!((serial.mean.amount() - 24.638769085464556).abs() < 1e-12);
    assert!((serial.stderr.unwrap() - 0.5825113070205099).abs() < 1e-12);
    assert_eq!(serial, parallel);
    assert_eq!(
        serial.mean.amount().to_bits(),
        parallel.mean.amount().to_bits()
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn test_default_chunking_bit_identical_across_thread_pool_sizes() {
    // The DEFAULT chunk size must be a pure function of `num_paths` — never
    // of `rayon::current_num_threads()` — because the chunk partition fixes
    // the float reduction tree. This locks the cross-machine determinism
    // guarantee for default configs (prior fix): the same
    // (seed, paths, steps) must price bit-identically under 1-thread and
    // multi-thread rayon pools, in both serial and parallel mode.
    let price_in_pool = |threads: usize, parallel: bool| -> f64 {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .expect("test thread pool should build");
        pool.install(|| {
            let engine = McEngine::new(
                McEngineConfig::uniform(1000, 1.0, 10, parallel, false).expect("valid time grid"),
            );
            engine
                .price(crate::monte_carlo::engine::McPricingInputs {
                    rng: &PhiloxRng::with_stream(42, 0),
                    process: &equity_market(),
                    disc: &ExactGbm::new(),
                    initial_state: &[100.0],
                    payoff: &equity_call(10),
                    currency: Currency::USD,
                    discount_factor: 0.95,
                })
                .expect("pricing should succeed")
                .estimate
                .mean
                .amount()
        })
    };

    let serial_1 = price_in_pool(1, false);
    let serial_8 = price_in_pool(8, false);
    let parallel_1 = price_in_pool(1, true);
    let parallel_8 = price_in_pool(8, true);

    // Same independently tabulated European as the fixed-chunk test.
    assert!((serial_1 - 24.638769085464556).abs() < 1e-12);
    assert_eq!(serial_1.to_bits(), serial_8.to_bits());
    assert_eq!(parallel_1.to_bits(), parallel_8.to_bits());
    assert_eq!(serial_1.to_bits(), parallel_8.to_bits());
}

#[test]
fn test_engine_rejects_generic_scheme_for_dedicated_process() {
    // Processes with dynamics a generic scheme cannot see (discrete
    // dividends) must be rejected when paired with Euler-style
    // schemes — that pairing type-checks but silently simulates only the
    // diffusion.
    use crate::monte_carlo::discretization::euler::EulerMaruyama;
    use crate::monte_carlo::process::gbm::GbmParams;
    use crate::monte_carlo::process::gbm_dividends::{Dividend, GbmWithDividends};

    let engine =
        McEngine::new(McEngineConfig::uniform(10, 1.0, 4, false, false).expect("valid time grid"));
    let payoff = equity_call(4);
    let rng = crate::monte_carlo::rng::philox::PhiloxRng::with_stream(1, 0);

    let div_process = GbmWithDividends::new(
        GbmParams::new(0.05, 0.0, 0.2).expect("valid"),
        vec![(0.5, Dividend::Cash(1.0))],
    )
    .expect("valid dividend schedule");
    let err = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &rng,
            process: &div_process,
            disc: &EulerMaruyama::new(),
            initial_state: &[100.0],
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect_err("Euler + GbmWithDividends must be rejected");
    assert!(err.to_string().contains("dedicated discretization"));
}

#[test]
fn scheduled_carry_and_credit_line_dynamics_require_their_own_steppers() {
    use crate::monte_carlo::discretization::{
        credit_line::CreditLineDiscretization, euler::EulerMaruyama, exact::ExactGbm,
    };
    use crate::monte_carlo::process::{
        credit_line::{
            CreditLineProcess, CreditLineProcessParams, CreditSpreadParams, InterestRateSpec,
            UtilizationParams,
        },
        gbm::{DriftSchedule, GbmParams, GbmProcess},
    };
    let generic = EulerMaruyama::new();
    let flat = GbmProcess::new(GbmParams::new(0.0, 0.0, 0.0).unwrap());
    // MC-04 binds both flat and scheduled GBM to the exact stepper.
    assert!(McEngine::validate_scheme_pairing(&flat, &ExactGbm::new()).is_ok());
    assert!(McEngine::validate_scheme_pairing(&flat, &generic).is_err());
    let carry = DriftSchedule::new(vec![0.0, 0.5, 1.0], vec![0.0, 0.0, 0.05]).unwrap();
    let gbm = flat.with_drift_schedule(carry.into());
    assert!(McEngine::validate_scheme_pairing(&gbm, &generic).is_err());
    assert!(McEngine::validate_scheme_pairing(&gbm, &ExactGbm::new()).is_ok());

    let credit = CreditLineProcess::new(CreditLineProcessParams::new(
        UtilizationParams::new(0.5, 0.6, 0.1).unwrap(),
        InterestRateSpec::Fixed { rate: 0.05 },
        CreditSpreadParams::new(0.3, 0.02, 0.05, 0.015).unwrap(),
    ));
    let dedicated = CreditLineDiscretization::from_process(&credit).unwrap();
    assert!(McEngine::validate_scheme_pairing(&credit, &generic).is_err());
    assert!(McEngine::validate_scheme_pairing(&credit, &dedicated).is_ok());
}

#[test]
fn test_engine_rejects_generic_scheme_for_lmm_process() {
    // LMM diffusion is an n×K matrix. Euler-Maruyama type-checks against
    // `LmmProcess` but sizes its work buffer as 2n and then slices an
    // n-vector for `diffusion`, so the pairing panics instead of pricing.
    // The dedicated-scheme check must reject it with Validation first.
    use crate::monte_carlo::discretization::euler::EulerMaruyama;
    use crate::monte_carlo::process::lmm::{LmmParams, LmmProcess};

    let engine =
        McEngine::new(McEngineConfig::uniform(10, 1.0, 4, false, false).expect("valid time grid"));
    let payoff = equity_call(4);
    let rng = crate::monte_carlo::rng::philox::PhiloxRng::with_stream(1, 0);

    let lmm = LmmProcess::new(LmmParams {
        num_forwards: 3,
        num_factors: 2,
        tenors: vec![0.0, 1.0, 2.0, 3.0],
        accrual_factors: vec![1.0, 1.0, 1.0],
        displacements: vec![0.005, 0.005, 0.005],
        vol_times: vec![],
        vol_values: vec![vec![
            [0.15, 0.05, 0.0],
            [0.12, 0.08, 0.0],
            [0.10, 0.10, 0.0],
        ]],
        initial_forwards: vec![0.03, 0.03, 0.03],
    })
    .expect("valid LMM");
    let err = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &rng,
            process: &lmm,
            disc: &EulerMaruyama::new(),
            initial_state: &[0.03, 0.03, 0.03],
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect_err("Euler + LmmProcess must be rejected");
    assert!(err.to_string().contains("dedicated discretization"));
}

#[test]
fn antithetic_lookback_consumes_one_uniform_per_bridge_only() {
    use crate::monte_carlo::payoff::lookback::Lookback;
    use crate::types::OptionType;

    let payoff = Lookback::new(OptionType::Call, 100., 1., 4)
        .with_continuous_monitoring(0.2)
        .unwrap();
    let result = McEngine::new(McEngineConfig::uniform(1000, 1.0, 4, false, true).unwrap())
        .price(McPricingInputs {
            rng: &PhiloxRng::with_stream(7, 0),
            process: &equity_market(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .unwrap()
        .estimate;

    // Offline NumPy, Philox4x32-10 seed 7, streams 0 through 999. In each
    // group of four open midpoints, Box-Muller consumes the first two
    // and the next two select conditional log-GBM maxima. No draw
    // at inception. Reflect (Z, U) to (-Z, 1-U) and use sample SE across
    // pair means. Tolerances allow binary64 transcendental and sum error.
    assert!((result.mean.amount() - 20.36965703786248).abs() < 1e-11);
    assert!((result.stderr.unwrap() - 0.21999797523563153).abs() < 1e-12);
}

#[test]
fn antithetic_lookback_matches_independent_conditional_extremum_integral() {
    use crate::monte_carlo::payoff::lookback::Lookback;
    use crate::types::OptionType;

    let payoff = Lookback::with_initial_extremum(OptionType::Call, 105., 1., 4, 120.)
        .with_continuous_monitoring(0.2)
        .unwrap();
    let engine = McEngine::new(McEngineConfig::uniform(10_000, 1.0, 4, false, true).unwrap());
    let price = || {
        engine
            .price(McPricingInputs {
                rng: &PhiloxRng::with_stream(7, 0),
                process: &GbmProcess::new(GbmParams::new(0.05, 0.02, 0.2).unwrap()),
                disc: &ExactGbm::new(),
                initial_state: &[100.0],
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor: 0.951229424500714,
            })
            .unwrap()
            .estimate
    };

    // Record 19, independent joint terminal/maximum integration. A fixed
    // five-standard-error sampling check is separate from exact replay.
    let result = price();
    let repeat = price();
    assert_eq!(result.mean, repeat.mean);
    assert_eq!(result.stderr, repeat.stderr);
    // Same offline paired calculation as the fresh call, streams 0 through 9999,
    // with the observed maximum, dividend yield and discount above.
    assert!((result.mean.amount() - 19.658595685021098).abs() < 1e-11);
    assert!((result.stderr.unwrap() - 0.06339218165173699).abs() < 1e-12);
    assert!((result.mean.amount() - 19.5704972562).abs() < 5.0 * result.stderr.unwrap());
}

// Exercise the engine's sequential-stream contract. The wrapper only
// disables splitting. Every draw is generated by production Philox.
#[derive(Clone)]
struct SequentialPhilox(PhiloxRng);

impl RandomStream for SequentialPhilox {
    fn split(&self, _stream_id: u64) -> Option<Self> {
        None
    }

    fn supports_splitting(&self) -> bool {
        false
    }

    fn fill_u01(&mut self, out: &mut [f64]) -> finstack_quant_core::Result<()> {
        self.0.fill_u01(out)
    }

    fn fill_std_normals(&mut self, out: &mut [f64]) -> finstack_quant_core::Result<()> {
        self.0.fill_std_normals(out)
    }
}

#[test]
fn test_serial_with_non_splittable_rng_fails() {
    let engine = McEngine::new(
        McEngineConfig::uniform(100, 1.0, 10, false, false).expect("valid time grid"),
    );

    let rng = SequentialPhilox(PhiloxRng::with_stream(42, 0));
    let process = equity_market();
    let disc = ExactGbm::new();
    let initial_state = vec![100.0];
    let payoff = equity_call(10);

    let result = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &rng,
            process: &process,
            disc: &disc,
            initial_state: &initial_state,
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 0.95,
        })
        .expect_err("fixed-budget pricing requires split streams");
    assert!(result.to_string().contains("splittable RNG"));
}

#[test]
fn test_parallel_with_non_splittable_rng_returns_error() {
    // Guard: McEngine::price() must return Err when use_parallel=true and
    // rng.supports_splitting() == false.
    let engine =
        McEngine::new(McEngineConfig::uniform(100, 1.0, 10, true, false).expect("valid time grid"));

    let rng = SequentialPhilox(PhiloxRng::with_stream(42, 0));
    let process = constant_spot();
    let disc = ExactGbm::new();
    let initial_state = vec![100.0];
    let payoff = Digital::call(1., Money::new(100., Currency::USD).unwrap(), 1).unwrap();

    let result = engine.price(crate::monte_carlo::engine::McPricingInputs {
        rng: &rng,
        process: &process,
        disc: &disc,
        initial_state: &initial_state,
        payoff: &payoff,
        currency: Currency::USD,
        discount_factor: 1.0,
    });

    {
        assert!(
            result.is_err(),
            "Expected Err for parallel + non-splittable RNG, got Ok"
        );
        let err = result.expect_err("parallel + non-splittable RNG should return an error");
        let err_str = err.to_string();
        assert!(
            err_str.contains("splittable RNG"),
            "Error message should mention splittable RNG, got: {err_str}"
        );
    }
}

#[test]
fn engine_propagates_normal_draw_failure() {
    #[derive(Clone)]
    struct FailedNormals(PhiloxRng);
    impl RandomStream for FailedNormals {
        fn split(&self, stream_id: u64) -> Option<Self> {
            self.0.split(stream_id).map(Self)
        }
        fn fill_u01(&mut self, out: &mut [f64]) -> finstack_quant_core::Result<()> {
            self.0.fill_u01(out)
        }
        fn fill_std_normals(&mut self, _: &mut [f64]) -> finstack_quant_core::Result<()> {
            Err(finstack_quant_core::Error::Validation(
                "test normal draw failed".into(),
            ))
        }
    }
    let engine =
        McEngine::new(McEngineConfig::uniform(2, 1.0, 1, false, false).expect("valid time grid"));
    let err = engine
        .price(McPricingInputs {
            rng: &FailedNormals(PhiloxRng::with_stream(42, 0)),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &Digital::call(1., Money::new(100., Currency::USD).unwrap(), 1).unwrap(),
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect_err("a failed path cannot produce an estimate");
    assert!(err.to_string().contains("test normal draw failed"));
}

#[test]
fn test_price_rejects_non_finite_payoffs() {
    for use_parallel in [false, true] {
        let engine = McEngine::new(
            McEngineConfig::uniform(10, 1.0, 2, use_parallel, false)
                .expect("valid time grid")
                .chunk_size(5),
        );

        let rng = PhiloxRng::with_stream(42, 0);
        let process = constant_spot();
        let disc = ExactGbm::new();
        let initial_state = vec![100.0];
        let payoff = Digital::call(1., Money::new(1e20, Currency::USD).unwrap(), 1).unwrap();

        let err = engine
            .price(crate::monte_carlo::engine::McPricingInputs {
                rng: &rng,
                process: &process,
                disc: &disc,
                initial_state: &initial_state,
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor: 1.0e10,
            })
            .expect_err("invalid discounted payoff should fail pricing");
        assert!(
            err.to_string().contains("invalid discounted payoff"),
            "unexpected error: {err}"
        );
    }
}

#[test]
fn test_captured_price_parallel_non_splittable_returns_error() {
    // Exercise the same guard with retained paths enabled.
    let engine = McEngine::new(
        McEngineConfig::uniform(100, 1.0, 10, true, false)
            .expect("valid time grid")
            .capture(PathRequest::all()),
    );

    let rng = SequentialPhilox(PhiloxRng::with_stream(42, 0));
    let process = constant_spot();
    let disc = ExactGbm::new();
    let initial_state = vec![100.0];
    let payoff = Digital::call(1., Money::new(100., Currency::USD).unwrap(), 1).unwrap();
    let engine = McEngine::new(engine.config().clone().capture(PathRequest::all()));

    let result = engine.price(crate::monte_carlo::engine::McPricingInputs {
        rng: &rng,
        process: &process,
        disc: &disc,
        initial_state: &initial_state,
        payoff: &payoff,
        currency: Currency::USD,
        discount_factor: 1.0,
    });

    {
        assert!(
            result.is_err(),
            "Expected Err for parallel + non-splittable RNG in captured_price, got Ok"
        );
    }
}

#[test]
fn test_price_rejects_zero_paths() {
    let time_grid = TimeGrid::uniform(1.0, 1).expect("grid should build");
    let engine = McEngine::new(McEngineConfig {
        num_paths: 0,
        time_grid,
        use_parallel: false,
        chunk_size: Some(1),
        capture: None,
        process_params: None,
        seed: None,
        settlement_date: None,
        antithetic: false,
    });

    let err = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &PhiloxRng::with_stream(42, 0),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &Digital::call(1., Money::new(100., Currency::USD).unwrap(), 1).unwrap(),
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect_err("zero-path configuration should be rejected");

    assert!(err.to_string().contains("num_paths"));
}

#[test]
fn test_price_rejects_one_independent_estimator_including_an_antithetic_pair() {
    for antithetic in [false, true] {
        for parallel in [false, true] {
            let engine = McEngine::new(
                McEngineConfig::uniform(1, 1.0, 1, parallel, antithetic)
                    .expect("grid should build"),
            );
            let err = engine
                .price(crate::monte_carlo::engine::McPricingInputs {
                    rng: &PhiloxRng::with_stream(42, 0),
                    process: &constant_spot(),
                    disc: &ExactGbm::new(),
                    initial_state: &[100.0],
                    payoff: &Digital::call(1., Money::new(100., Currency::USD).unwrap(), 1)
                        .unwrap(),
                    currency: Currency::USD,
                    discount_factor: 1.0,
                })
                .expect_err("one independent estimator cannot define a confidence interval");
            assert!(
                err.to_string()
                    .contains("at least 2 independent estimators")
            );
        }
    }

    let engine = McEngine::new(
        McEngineConfig::uniform(1, 1.0, 1, false, false)
            .expect("grid should build")
            .capture(PathRequest::all()),
    );
    let err = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &PhiloxRng::with_stream(42, 0),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &Digital::call(1., Money::new(100., Currency::USD).unwrap(), 1).unwrap(),
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect_err("capture must enforce the same independent sample requirement");
    assert!(
        err.to_string()
            .contains("at least 2 independent estimators")
    );
}

#[test]
fn engine_uniform_grid_preflights_knots_and_intervals() {
    assert!(McEngineConfig::check_grid_storage(31_999_999, 0).is_ok());
    assert!(McEngineConfig::uniform(2, 1.0, 32_000_000, true, false).is_err());
    assert!(McEngineConfig::check_grid_storage(usize::MAX, usize::MAX).is_err());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn uncaptured_parallel_chunks_only_charge_the_estimator() {
    use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
    use finstack_quant_core::math::stats::{OnlineCovariance, OnlineStats};
    use std::ops::Range;

    fn check<A>() {
        let row = size_of::<Range<usize>>() + size_of::<finstack_quant_core::Result<A>>();
        let count = MAX_WORKSPACE_BYTES / row;
        assert_eq!(
            pricing::chunk_storage_bytes::<A>(count, 1, true, 0).unwrap(),
            count * row,
        );
        assert!(pricing::chunk_storage_bytes::<A>(count + 1, 1, true, 0).is_err());
        assert!(pricing::chunk_storage_bytes::<A>(count, 1, true, 1).is_err());
    }
    check::<OnlineStats>();
    check::<OnlineCovariance>();
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn oversized_parallel_chunk_tables_are_rejected_before_simulation() {
    let config = McEngineConfig::uniform(MAX_NUM_PATHS, 1.0, 1, true, false)
        .unwrap()
        .chunk_size(1);
    let inputs = McPricingInputs {
        rng: &PhiloxRng::with_stream(42, 0),
        process: &constant_spot(),
        disc: &ExactGbm::new(),
        initial_state: &[100.0],
        payoff: &Digital::call(1., Money::new(100., Currency::USD).unwrap(), 1).unwrap(),
        currency: Currency::USD,
        discount_factor: 1.0,
    };
    let engine = McEngine::new(config);
    let error = engine.price(inputs).unwrap_err();
    assert!(error.to_string().contains("chunk storage"));
    let error = engine
        .paired_moments(inputs, |_, currency| Money::new(0.0, currency))
        .unwrap_err();
    assert!(error.to_string().contains("chunk storage"));
    // A serial run retains only ranges. Default chunking also fits at the path cap.
    assert!(McEngine::pricing_storage_bytes(MAX_NUM_PATHS, 1, false, 0).is_ok());
    assert!(
        McEngine::pricing_storage_bytes(MAX_NUM_PATHS, adaptive_chunk_size(MAX_NUM_PATHS), true, 0)
            .is_ok()
    );
    assert!(McEngine::pricing_storage_bytes(2, 1, true, usize::MAX).is_err());
}

#[test]
fn test_price_rejects_zero_chunk_size() {
    let time_grid = TimeGrid::uniform(1.0, 1).expect("grid should build");
    let engine = McEngine::new(McEngineConfig {
        num_paths: 10,
        time_grid,
        use_parallel: false,
        chunk_size: Some(0),
        capture: None,
        process_params: None,
        seed: None,
        settlement_date: None,
        antithetic: false,
    });

    let err = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &PhiloxRng::with_stream(42, 0),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &Digital::call(1., Money::new(100., Currency::USD).unwrap(), 1).unwrap(),
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect_err("zero chunk size should be rejected");

    assert!(err.to_string().contains("chunk_size"));
}

#[test]
fn captured_rough_heston_paths_reset_history_and_match_streaming_prices() {
    use crate::monte_carlo::discretization::rough_heston::RoughHestonHybrid;
    use crate::monte_carlo::payoff::vanilla::European;
    use crate::monte_carlo::process::rough_heston::{RoughHestonParams, RoughHestonProcess};
    use crate::monte_carlo::rng::philox::PhiloxRng;
    use crate::monte_carlo::traits::ProcessMetadata;
    use crate::types::OptionType;
    use crate::volatility::heston::HestonParams;
    use finstack_quant_core::math::fractional::HurstExponent;

    let process = RoughHestonProcess::new(
        RoughHestonParams::new(
            0.05,
            0.02,
            HurstExponent::new(0.1).unwrap(),
            HestonParams::new(0.04, 2.0, 0.04, 0.3, -0.7).expect("valid Heston parameters"),
        )
        .expect("valid rough model"),
    );
    let time_grid = TimeGrid::uniform(1.0, 3).unwrap();
    let changed = RoughHestonParams::new(
        0.05,
        0.02,
        HurstExponent::new(0.3).unwrap(),
        process.params().model,
    )
    .unwrap();
    for mismatched in [
        RoughHestonHybrid::new(&[0.0, 0.25, 0.75, 1.0], &process).unwrap(),
        RoughHestonHybrid::new(time_grid.get_times(), &RoughHestonProcess::new(changed)).unwrap(),
    ] {
        assert!(mismatched.validate_grid(&process, &time_grid).is_err());
    }
    let disc = RoughHestonHybrid::new(time_grid.get_times(), &process).unwrap();
    let payoff = European::new(OptionType::Call, 100.0, 1.0, 3).expect("valid payoff");
    let rng = PhiloxRng::with_stream(42, 0);
    for parallel in [false, true] {
        // Two paths per chunk require the captured loop to reset a used
        // Volterra history before the next path.
        let config = McEngineConfig::new(4, time_grid.clone(), parallel, false).chunk_size(2);
        let streaming = McEngine::new(config.clone())
            .price(crate::monte_carlo::engine::McPricingInputs {
                rng: &rng,
                process: &process,
                disc: &disc,
                initial_state: &[100.0, 0.04],
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor: 1.0,
            })
            .unwrap()
            .estimate;
        let captured = McEngine::new(
            config
                .capture(PathRequest::all())
                .process_params(process.metadata()),
        )
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &rng,
            process: &process,
            disc: &disc,
            initial_state: &[100.0, 0.04],
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .unwrap();
        assert!((streaming.mean.amount() - captured.estimate.mean.amount()).abs() < 1e-12);
        assert!((streaming.stderr.unwrap() - captured.estimate.stderr.unwrap()).abs() < 1e-12);
        let paths = captured.capture.unwrap().paths.unwrap().paths;
        assert_eq!(paths.len(), 4);
        assert!(paths.iter().all(|path| path.times.len() == 4));
    }
}

#[test]
fn test_price_rejects_initial_state_dimension_mismatch() {
    let engine =
        McEngine::new(McEngineConfig::uniform(10, 1.0, 1, false, false).expect("valid time grid"));

    let err = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &PhiloxRng::with_stream(42, 0),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[],
            payoff: &Digital::call(1., Money::new(100., Currency::USD).unwrap(), 1).unwrap(),
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect_err("state dimension mismatch should be rejected");

    assert!(err.to_string().contains("initial_state"));
}

#[test]
fn test_captured_price_rejects_invalid_sample_count() {
    let engine = McEngine::new(McEngineConfig {
        num_paths: 10,
        time_grid: TimeGrid::uniform(1.0, 1).expect("grid should build"),
        use_parallel: false,
        chunk_size: Some(1),
        capture: Some(PathRequest::sample(0, 99)),
        process_params: None,
        seed: None,
        settlement_date: None,
        antithetic: false,
    });

    let err = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &PhiloxRng::with_stream(42, 0),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &Digital::call(1., Money::new(100., Currency::USD).unwrap(), 1).unwrap(),
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect_err("zero sample count should be rejected");

    assert!(err.to_string().contains("sample"));
}

#[test]
fn test_captured_price_rejects_full_capture_above_budget() {
    let engine = McEngine::new(McEngineConfig {
        num_paths: 100_001,
        time_grid: TimeGrid::uniform(1.0, 1).expect("grid should build"),
        use_parallel: false,
        chunk_size: Some(1),
        capture: Some(PathRequest::all()),
        process_params: None,
        seed: None,
        settlement_date: None,
        antithetic: false,
    });

    let err = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &PhiloxRng::with_stream(42, 0),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &Digital::call(1., Money::new(100., Currency::USD).unwrap(), 1).unwrap(),
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect_err("full path capture above the diagnostics budget should be rejected");

    assert!(err.to_string().contains("Path capture budget"));
}

#[test]
fn antithetic_capture_selects_legs_without_changing_group_statistics() {
    let inputs = McPricingInputs {
        rng: &PhiloxRng::with_stream(42, 0),
        process: &equity_market(),
        disc: &ExactGbm::new(),
        initial_state: &[100.0],
        payoff: &equity_call(2),
        currency: Currency::USD,
        discount_factor: 0.95,
    };
    for parallel in [false, true] {
        let config = McEngineConfig::uniform(5, 1.0, 2, parallel, true)
            .unwrap()
            .chunk_size(2);
        let plain = McEngine::new(config.clone()).price(inputs).unwrap();
        let sampled = McEngine::new(config.capture(PathRequest::sample(3, 17).with_payoffs()))
            .price(inputs)
            .unwrap();
        // Independent NumPy Philox4x32-10 antithetic pairs, seed 42.
        // Allow binary64 step and reduction roundoff.
        assert!((sampled.estimate.mean.amount() - 24.27370190739282).abs() < 1e-12);
        assert!((sampled.estimate.stderr.unwrap() - 1.1866687382736634).abs() < 1e-12);
        assert_eq!(sampled.estimate.mean, plain.estimate.mean);
        assert_eq!(sampled.estimate.stderr, plain.estimate.stderr);
        assert_eq!(sampled.estimate.num_paths, 5);
        assert_eq!(sampled.estimate.num_simulated_paths, 10);
        let paths = sampled.capture.unwrap().paths.unwrap();
        assert!(!paths.is_complete());
        assert_eq!(
            paths.paths.iter().map(|p| p.path_id).collect::<Vec<_>>(),
            [2, 3, 5]
        );
        for (p, (cash, pv)) in paths.paths.into_iter().zip([
            (14.280350074769984, 13.566332571031484),
            (32.62543527927713, 30.994163515313268),
            (48.57226799239632, 46.1436545927765),
        ]) {
            assert_eq!(p.group, p.path_id / 2);
            assert_eq!(p.partner, Some(p.path_id ^ 1));
            assert_eq!(p.antithetic, Some(p.path_id % 2 == 1));
            assert_eq!(p.times, [0.0, 0.5, 1.0]);
            assert_eq!(p.payoffs[2], p.settlement.map(|v| v.amount()));
            assert!((p.settlement.unwrap().amount() - cash).abs() < 1e-12);
            assert!((p.pv - pv).abs() < 1e-12);
        }
    }
}

#[test]
fn fixed_capture_selection_and_workspace_limits() {
    let full = PathRequest::all();
    let sample = PathRequest::sample(100, 7);
    let retained = 100;
    assert_eq!(
        sample.storage_bytes(retained, 252, 1, false).unwrap(),
        full.storage_bytes(retained, 252, 1, false).unwrap()
    );
    assert!(
        sample.storage_bytes(100_000, 252, 1, false).unwrap()
            > full.storage_bytes(retained, 252, 1, false).unwrap()
    );
    #[cfg(not(target_arch = "wasm32"))]
    {
        let serial = full.storage_bytes(1, 1024, 1, false).unwrap();
        let count = crate::capture::CaptureBudget::MAX_BYTES / serial;
        assert!(full.storage_bytes(count, 1024, 1, false).is_ok());
        assert!(full.storage_bytes(count, 1024, 1, true).is_err());
    }
    assert!(full.storage_bytes(2, usize::MAX, 1, false).is_err());
    assert!(full.storage_bytes(100_000, 252, 16, false).is_err());
    assert!(sample.storage_bytes(100_000, 252, 16, false).is_ok());
    assert!(
        PathRequest::sample(100_001, 42)
            .selection(1_000_000)
            .is_err()
    );
    let ranked = PathRequest::sample(100_000, 42)
        .selection(1_000_000)
        .unwrap();
    let backwards = std::ops::Range {
        start: 1_000_000,
        end: 0,
    };
    assert_eq!(ranked.reserve(backwards).unwrap().capacity(), 0);
    assert_eq!(
        (0..1_000_000).filter(|&i| ranked.contains(i)).count(),
        100_000
    );
    let all = PathRequest::sample(10, 42).selection(10).unwrap();
    assert!((0..10).all(|i| all.contains(i)));
}

#[test]
fn dated_events_require_each_exact_knot_even_with_sufficient_horizon() {
    use crate::monte_carlo::payoff::range_accrual::RangeAccrualPayoff;
    let payoff = RangeAccrualPayoff::new(
        vec![0.5, 0.5, 1.0],
        95.0,
        105.0,
        0.06,
        Money::from((100_i64, Currency::USD)),
    )
    .unwrap();
    for (time, steps, valid) in [
        (0.5, 1, false),
        (1.0, 1, false),
        (1.0_f64.next_up(), 2, false),
        (1.0, 2, true),
    ] {
        let config = McEngineConfig::uniform(2, time, steps, false, false).unwrap();
        let inputs = McPricingInputs {
            rng: &PhiloxRng::with_stream(42, 0),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 1.0,
        };
        let price = McEngine::new(config.clone()).price(inputs);
        let captured = McEngine::new(config.capture(PathRequest::all())).price(inputs);
        assert_eq!(price.is_ok(), valid);
        assert_eq!(captured.is_ok(), valid);
        if valid {
            assert_eq!(price.unwrap().estimate.mean.amount(), 6.0);
        }
    }
}

#[test]
fn capture_reports_only_defined_payoffs_and_keeps_the_same_price() {
    use crate::monte_carlo::payoff::{
        range_accrual::RangeAccrualPayoff,
        vanilla::{Digital, European},
    };
    use crate::types::OptionType;
    fn check(payoff: &impl Payoff, expected: [Option<f64>; 3]) {
        let cfg = McEngineConfig::uniform(2, 1.0, 2, false, false).unwrap();
        let inputs = McPricingInputs {
            rng: &PhiloxRng::with_stream(42, 0),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[110.0],
            payoff,
            currency: Currency::USD,
            discount_factor: 0.75,
        };
        let plain = McEngine::new(cfg.clone()).price(inputs).unwrap();
        let captured = McEngine::new(cfg.capture(PathRequest::all().with_payoffs()))
            .price(inputs)
            .unwrap();
        assert_eq!(captured.estimate.mean, plain.estimate.mean);
        for path in captured.capture.unwrap().paths.unwrap().paths {
            assert_eq!(path.payoffs, expected);
            assert_eq!(path.pv, plain.estimate.mean.amount());
        }
    }
    check(
        &European::new(OptionType::Put, 100.0, 1.0, 2).expect("valid payoff"),
        [None, None, Some(0.0)],
    );
    check(
        &Digital::put(100.0, Money::new(25.0, Currency::USD).unwrap(), 2).unwrap(),
        [None, None, Some(0.0)],
    );
    check(
        &RangeAccrualPayoff::new(
            vec![0.5, 1.0],
            100.0,
            120.0,
            0.1,
            Money::from((100_i64, Currency::USD)),
        )
        .unwrap(),
        [None, Some(5.0), Some(10.0)],
    );
}

#[test]
fn captured_settlement_reads_exactly_once_per_complete_path() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    #[derive(Clone)]
    struct CountSettlements {
        digital: Digital,
        seen: usize,
        settlements: Arc<AtomicUsize>,
    }
    impl Payoff for CountSettlements {
        fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
            assert_eq!(self.seen, state.step);
            self.seen += 1;
            self.digital.on_event(state)
        }
        fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
            assert_eq!(self.seen, 3);
            self.settlements.fetch_add(1, Ordering::Relaxed);
            self.digital.value(currency)
        }
        fn reset(&mut self) {
            self.seen = 0;
            self.digital.reset();
        }
    }
    let payoff = CountSettlements {
        digital: Digital::call(95., Money::new(4., Currency::USD).unwrap(), 2).unwrap(),
        seen: 0,
        settlements: Arc::default(),
    };
    let engine = McEngine::new(
        McEngineConfig::uniform(5, 1.0, 2, false, false)
            .unwrap()
            .capture(PathRequest::sample(2, 17).with_payoffs()),
    );
    let result = engine
        .price(McPricingInputs {
            rng: &PhiloxRng::with_stream(42, 0),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 0.75,
        })
        .unwrap();
    assert_eq!(payoff.settlements.load(Ordering::Relaxed), 5);
    for path in result.capture.unwrap().paths.unwrap().paths {
        assert_eq!(path.payoffs[0], None);
        assert_eq!(path.payoffs[1], None);
        assert_eq!(path.payoffs[2], Some(4.0));
        assert_eq!(path.pv, 3.0);
    }
}

#[test]
fn check_unobserved_coordinates_and_gbm_domain_before_pricing() {
    use crate::monte_carlo::discretization::exact::ExactMultiGbm;
    use crate::monte_carlo::process::gbm::{GbmParams, MultiGbmProcess};
    let engine = McEngine::new(
        McEngineConfig::uniform(2, 1.0, 1, false, false)
            .unwrap()
            .capture(PathRequest::all()),
    );
    for (rate, second) in [(0.0, f64::NAN), (0.0, -50.0), (800.0, 100.0)] {
        let process = MultiGbmProcess::new(
            vec![
                GbmParams::new(0.0, 0.0, 0.0).unwrap(),
                GbmParams::new(rate, 0.0, 0.0).unwrap(),
            ],
            None,
            None,
        )
        .unwrap()
        .with_spot_alias(0)
        .unwrap();
        let result = engine.price(McPricingInputs {
            rng: &PhiloxRng::with_stream(42, 0),
            process: &process,
            disc: &ExactMultiGbm::new(),
            initial_state: &[100.0, second],
            payoff: &Digital::call(1., Money::new(100., Currency::USD).unwrap(), 1).unwrap(),
            currency: Currency::USD,
            discount_factor: 1.0,
        });
        assert!(result.is_err());
    }
}

#[test]
fn test_captured_price_captures_initial_payoff_snapshot() {
    let engine = McEngine::new(McEngineConfig {
        num_paths: 2,
        time_grid: TimeGrid::uniform(1.0, 1).expect("grid should build"),
        use_parallel: false,
        chunk_size: Some(1),
        capture: Some(PathRequest::all().with_payoffs()),
        process_params: None,
        seed: None,
        settlement_date: None,
        antithetic: false,
    });

    let result = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &PhiloxRng::with_stream(42, 0),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &Digital::call(95., Money::new(7., Currency::USD).unwrap(), 0).unwrap(),
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect("capture should succeed");

    let path = result
        .capture
        .as_ref()
        .unwrap()
        .paths
        .as_ref()
        .and_then(|dataset| dataset.path(0))
        .expect("captured path should exist");
    assert_eq!(path.times[0], 0.0);
    assert_eq!(path.payoffs[0], Some(7.0));
}

#[test]
fn fixed_budget_capture_records_exact_ranked_ids_and_execution() {
    for parallel in [false, true] {
        let engine = McEngine::new(
            McEngineConfig::uniform(10, 1.0, 1, parallel, false)
                .unwrap()
                .chunk_size(4)
                .antithetic(false)
                .capture(PathRequest::sample(3, 17)),
        );
        let result = engine
            .price(McPricingInputs {
                rng: &PhiloxRng::with_stream(42, 0),
                process: &constant_spot(),
                disc: &ExactGbm::new(),
                initial_state: &[100.0],
                payoff: &Digital::call(1., Money::new(100., Currency::USD).unwrap(), 1).unwrap(),
                currency: Currency::USD,
                discount_factor: 1.0,
            })
            .unwrap();
        assert_eq!(result.estimate.num_paths, 10);
        let captured = result.capture.unwrap().paths.unwrap();
        assert_eq!(captured.num_paths_total, 10);
        assert_eq!(
            captured.paths.iter().map(|p| p.path_id).collect::<Vec<_>>(),
            [2, 3, 5]
        );
        let run = result.run.unwrap();
        assert_eq!(run.chunk_size, 4);
        assert_eq!(run.use_parallel, parallel);
    }
}

fn assert_captured_path_statistics(result: &MonteCarloResult) {
    let d = result
        .capture
        .as_ref()
        .unwrap()
        .paths
        .as_ref()
        .unwrap()
        .distribution
        .as_ref()
        .unwrap();
    assert_eq!(d.count, 5);
    // NumPy Philox4x32-10 seed 42, five one-step GBM calls. The
    // quartiles are the five order statistics up to binary64 roundoff.
    let expected = [
        6.310125718812074,
        11.253374737317401,
        14.498205441798262,
        20.519372340179387,
        38.148627306629805,
    ];
    for (actual, reference) in [d.min, d.percentile_25, d.median, d.percentile_75, d.max]
        .into_iter()
        .zip(expected)
    {
        assert!((actual - reference).abs() < 1e-12);
    }
    assert!((result.estimate.mean.amount() - 18.145941108947387).abs() < 1e-12);
    assert!((result.estimate.stderr.unwrap() - 5.507452240221527).abs() < 1e-12);
}

#[test]
fn test_captured_price_serial_populates_captured_path_statistics() {
    let engine = McEngine::new(
        McEngineConfig::uniform(5, 1.0, 1, false, false)
            .expect("valid time grid")
            .capture(PathRequest::all()),
    );

    let result = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &PhiloxRng::with_stream(42, 0),
            process: &equity_market(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &equity_call(1),
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect("captured pricing should succeed");

    assert_captured_path_statistics(&result);
}

#[test]
fn test_captured_price_parallel_populates_captured_path_statistics() {
    let engine = McEngine::new(
        McEngineConfig::uniform(5, 1.0, 1, true, false)
            .expect("valid time grid")
            .chunk_size(2)
            .capture(PathRequest::all()),
    );

    let result = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &PhiloxRng::with_stream(42, 0),
            process: &equity_market(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &equity_call(1),
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect("captured pricing should succeed");

    assert_captured_path_statistics(&result);
}

/// `Estimate::new` should default `num_simulated_paths` to `num_paths`;
/// [`Estimate::with_num_simulated_paths`] overrides it (e.g. for antithetic
/// runs). [`MoneyEstimate::from_estimate`] must propagate both fields.
#[test]
fn test_estimate_num_simulated_paths_defaults_and_propagates() {
    use crate::monte_carlo::estimate::Estimate;
    use crate::monte_carlo::results::MoneyEstimate;

    let est = Estimate::new(100.0, 1.0, (98.0, 102.0), 10_000);
    assert_eq!(est.num_paths, 10_000);
    assert_eq!(
        est.num_simulated_paths, 10_000,
        "defaults to num_paths when variance reduction is off"
    );

    let est_anti = est.with_num_simulated_paths(20_000);
    assert_eq!(est_anti.num_paths, 10_000);
    assert_eq!(est_anti.num_simulated_paths, 20_000);

    let money_est = MoneyEstimate::from_estimate(est_anti, Currency::USD)
        .expect("valid money estimate fixture");
    assert_eq!(money_est.num_paths, 10_000);
    assert_eq!(money_est.num_simulated_paths, 20_000);
}

#[test]
fn test_estimate_serde_requires_canonical_path_counts() {
    use crate::monte_carlo::estimate::Estimate;

    let canonical = serde_json::json!({
        "mean": 100.0,
        "stderr": 1.0,
        "ci_95": [98.0, 102.0],
        "num_paths": 10_000,
        "num_simulated_paths": 10_000,
        "std_dev": null
    });
    let estimate: Estimate =
        serde_json::from_value(canonical.clone()).expect("canonical estimate must deserialize");
    assert_eq!(estimate.num_simulated_paths, 10_000);

    let mut missing_count = canonical.clone();
    missing_count
        .as_object_mut()
        .expect("estimate fixture must be an object")
        .remove("num_simulated_paths");
    assert!(serde_json::from_value::<Estimate>(missing_count).is_err());

    // schema-rejection-test: the removed skipped-path field is not accepted.
    for name in [
        "num_skipped",
        "median",
        "percentile_25",
        "percentile_75",
        "min",
        "max",
    ] {
        let mut retired_field = canonical.clone();
        retired_field[name] = serde_json::json!(0);
        assert!(serde_json::from_value::<Estimate>(retired_field).is_err());
    }
}

/// Antithetic pricing should produce `num_paths` estimators and
/// `2 * num_paths` simulated paths. Without antithetics both counts match.
#[test]
fn test_engine_antithetic_records_simulated_path_count() {
    use crate::monte_carlo::discretization::exact::ExactGbm;
    use crate::monte_carlo::payoff::vanilla::European;
    use crate::monte_carlo::process::gbm::GbmProcess;
    use crate::monte_carlo::rng::philox::PhiloxRng;
    use crate::types::OptionType;

    let requested = 1024usize;
    let grid = TimeGrid::uniform(0.5, 16).expect("valid grid");
    let payoff = European::new(OptionType::Call, 100.0, 0.5, 16).expect("valid payoff");
    let process = crate::monte_carlo::process::gbm::GbmParams::new(0.05, 0.0, 0.2)
        .map(GbmProcess::new)
        .expect("valid gbm");
    let disc = ExactGbm::new();
    let discount = 0.9753099120283326;

    let engine = McEngine::new(McEngineConfig::new(requested, grid.clone(), false, false));
    let rng = PhiloxRng::with_stream(7, 0);
    let res = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &rng,
            process: &process,
            disc: &disc,
            initial_state: &[100.0],
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: discount,
        })
        .expect("price")
        .estimate;
    assert_eq!(res.num_paths, requested);
    assert_eq!(res.num_simulated_paths, requested);

    let engine_anti = McEngine::new(McEngineConfig::new(requested, grid, false, true));
    let rng_anti = PhiloxRng::with_stream(7, 0);
    let res_anti = engine_anti
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &rng_anti,
            process: &process,
            disc: &disc,
            initial_state: &[100.0],
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: discount,
        })
        .expect("price")
        .estimate;
    assert_eq!(res_anti.num_paths, requested);
    assert_eq!(res_anti.num_simulated_paths, 2048);
    // NumPy Philox4x32-10, seed 7. The second sample averages paired
    // legs. Allow binary64 summation and exponential roundoff only.
    assert!((res.mean.amount() - 3.6781091153216563).abs() < 1e-11);
    assert!((res.stderr.unwrap() - 0.16943134667112156).abs() < 1e-12);
    assert!((res_anti.mean.amount() - 3.6782429279582587).abs() < 1e-11);
    assert!((res_anti.stderr.unwrap() - 0.08176232051170655).abs() < 1e-12);
}

/// Regression tests that the engine-side Cholesky correctly applies a
/// stochastic process's declared factor correlation to the shocks driving a
/// scheme that does not apply correlation internally
/// (see [`crate::monte_carlo::traits::Discretization::applies_correlation_internally`]).
mod correlation_regression {
    use super::*;
    use crate::monte_carlo::discretization::qe_heston::QeHeston;
    use crate::monte_carlo::payoff::vanilla::European;
    use crate::monte_carlo::process::gbm::{GbmParams, MultiGbmProcess};
    use crate::monte_carlo::process::heston::HestonProcess;
    use crate::monte_carlo::rng::philox::PhiloxRng;
    use crate::types::OptionType;

    fn uniform_grid(t: f64, n: usize) -> TimeGrid {
        TimeGrid::uniform(t, n).expect("valid grid")
    }

    #[test]
    fn qe_heston_matches_analytic_at_zero_rho() {
        let engine = McEngine::new(McEngineConfig::uniform(40_000, 1.0, 100, true, false).unwrap());
        let process = crate::monte_carlo::process::heston::HestonProcessParams::new(
            0.03, 0.0, 2.0, 0.04, 0.3, 0.0, 0.04,
        )
        .map(HestonProcess::new)
        .unwrap();
        let result = engine
            .price(McPricingInputs {
                rng: &PhiloxRng::with_stream(7, 0),
                process: &process,
                disc: &QeHeston::new(),
                initial_state: &[100.0, 0.04],
                payoff: &European::new(OptionType::Call, 100.0, 1.0, 100).unwrap(),
                currency: Currency::USD,
                discount_factor: 0.9704455335485082,
            })
            .unwrap()
            .estimate;

        // QuantLib 1.43 AnalyticHestonEngine, 160-point quadrature.
        // Four sample standard errors allow for Monte Carlo noise.
        assert!((result.mean.amount() - 9.223633421761209).abs() < 4.0 * result.stderr.unwrap());
    }

    /// A QE-M Heston simulation must respond to rho: negative rho should
    /// yield higher OTM put prices (and lower OTM call prices) than positive
    /// rho. Prior to scheme-owned correlation the scheme treated the two
    /// Brownian motions as independent and the effect would vanish.
    #[test]
    fn qe_heston_respects_rho() {
        let engine = McEngine::new(
            McEngineConfig::uniform(20_000, 1.0, 50, true, false).expect("valid time grid"),
        );

        let rng = PhiloxRng::with_stream(42, 0);
        let strike = 110.0; // OTM call (S0 = 100)
        let payoff = European::new(OptionType::Call, strike, 1.0, 50).expect("valid payoff");
        let disc = QeHeston::new();
        let discount = 0.9704455335485082;

        let h_neg = crate::monte_carlo::process::heston::HestonProcessParams::new(
            0.03, 0.0, 2.0, 0.04, 0.3, -0.7, 0.04,
        )
        .map(HestonProcess::new)
        .expect("valid");
        let h_pos = crate::monte_carlo::process::heston::HestonProcessParams::new(
            0.03, 0.0, 2.0, 0.04, 0.3, 0.7, 0.04,
        )
        .map(HestonProcess::new)
        .expect("valid");

        let est_neg = engine
            .price(crate::monte_carlo::engine::McPricingInputs {
                rng: &rng,
                process: &h_neg,
                disc: &disc,
                initial_state: &[100.0, 0.04],
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor: discount,
            })
            .expect("neg rho price")
            .estimate;
        let est_pos = engine
            .price(crate::monte_carlo::engine::McPricingInputs {
                rng: &rng,
                process: &h_pos,
                disc: &disc,
                initial_state: &[100.0, 0.04],
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor: discount,
            })
            .expect("pos rho price")
            .estimate;

        // QuantLib 1.43 AnalyticHestonEngine, 160-point quadrature.
        // Five standard errors allow for sampling and QE-M discretization.
        assert!((est_neg.mean.amount() - 4.583971348796547).abs() < 5.0 * est_neg.stderr.unwrap());
        assert!((est_pos.mean.amount() - 5.547119606121398).abs() < 5.0 * est_pos.stderr.unwrap());

        // Negative rho produces a heavier left tail and lighter right tail,
        // so an OTM-call should be cheaper under rho<0 than rho>0.
        assert!(
            est_neg.mean.amount() < est_pos.mean.amount(),
            "expected OTM-call price with rho<0 ({}) below rho>0 ({}) after \
             scheme-owned correlation",
            est_neg.mean.amount(),
            est_pos.mean.amount()
        );
    }

    /// The first asset drives a real European payoff. Correlation must
    /// change the second asset, leaving the first asset's path unchanged.
    #[test]
    fn multi_gbm_captures_both_correlated_assets_under_engine_cholesky() {
        use crate::monte_carlo::discretization::exact::ExactMultiGbm;
        let grid = uniform_grid(1.0, 50);
        let rng = PhiloxRng::with_stream(11, 0);
        let params = vec![GbmParams::new(0.03, 0., 0.20).unwrap(); 2];
        let low = MultiGbmProcess::new(params.clone(), Some(vec![1., -0.5, -0.5, 1.]), Some(0.0))
            .unwrap()
            .with_spot_alias(0)
            .unwrap();
        let high = MultiGbmProcess::new(params, Some(vec![1., 0.9, 0.9, 1.]), Some(0.0))
            .unwrap()
            .with_spot_alias(0)
            .unwrap();
        let payoff = European::new(OptionType::Call, 100., 1., 50).expect("valid payoff");
        let price = |process: &MultiGbmProcess| {
            let engine = McEngine::new(
                McEngineConfig::new(30_000, grid.clone(), false, false)
                    .capture(PathRequest::sample(4, 17))
                    .with_process(process),
            );
            engine
                .price(McPricingInputs {
                    rng: &rng,
                    process,
                    disc: &ExactMultiGbm::new(),
                    initial_state: &[100., 100.],
                    payoff: &payoff,
                    currency: Currency::USD,
                    discount_factor: 0.9704455335485082,
                })
                .expect("exact")
        };
        // Independent NumPy Cholesky on Random123 normal pairs. Columns
        // are the common first asset followed by the two second-asset
        // values for correlations -0.5 and 0.9. Allow stepwise roundoff.
        let a = price(&low);
        let b = price(&high);
        let pv = 9.504143708671183;
        let rows = [
            [98.71814593098661, 107.54723204365186, 101.53301319250004],
            [102.873869323371, 77.3686116388373, 90.20672190629445],
            [131.49463080324045, 100.08538262391392, 136.2334479048688],
            [124.62028641755352, 68.38928876090975, 105.72729282489352],
        ];
        {
            assert!((a.estimate.mean.amount() - pv).abs() < 1e-11);
            assert_eq!(a.estimate.mean, b.estimate.mean);
            let a = a.capture.unwrap().paths.unwrap();
            let b = b.capture.unwrap().paths.unwrap();
            assert_eq!((a.paths.len(), b.paths.len()), (4, 4));
            for ((a, b), (id, [first, lo, hi])) in a
                .paths
                .iter()
                .zip(&b.paths)
                .zip([5666, 22660, 23928, 29747].into_iter().zip(rows))
            {
                assert_eq!((a.path_id, b.path_id), (id, id));
                let a = a.state(50, 2).expect("low correlation at maturity");
                let b = b.state(50, 2).expect("high correlation at maturity");
                assert_eq!(a[0], b[0]);
                assert!((a[0] - first).abs() < 1e-11);
                assert!((a[1] - lo).abs() < 1e-11);
                assert!((b[1] - hi).abs() < 1e-11);
            }
        }
    }
}

#[test]
fn hull_white_capture_uses_metadata_for_rate_slot_zero() {
    use crate::monte_carlo::discretization::exact_hw1f::ExactHullWhite1F;
    use crate::monte_carlo::process::ou::{HullWhite1FParams, HullWhite1FProcess};
    use crate::monte_carlo::rng::philox::PhiloxRng;
    use crate::monte_carlo::traits::ProcessMetadata;

    let process =
        HullWhite1FProcess::new(HullWhite1FParams::new(0.1, 0.01, 0.03).expect("valid rates"));
    let engine = McEngine::new(
        McEngineConfig::uniform(2, 1.0, 2, false, false)
            .expect("grid")
            .capture(PathRequest::all())
            .process_params(process.metadata()),
    );
    let result = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &PhiloxRng::with_stream(42, 0),
            process: &process,
            disc: &ExactHullWhite1F::new(),
            initial_state: &[0.03],
            payoff: &crate::monte_carlo::payoff::vanilla::European::on_short_rate(
                crate::types::OptionType::Call,
                0.03,
                1.,
                2,
            )
            .unwrap(),
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect("captured rates");
    let dataset = result.capture.unwrap().paths.expect("capture enabled");
    let rate_index = dataset
        .factors
        .iter()
        .position(|factor| factor.name == "short_rate")
        .expect("rate metadata");
    assert_eq!(rate_index, 0);
    for path in &dataset.paths {
        assert_eq!(path.states[rate_index], 0.03);
        assert_eq!(path.states.len(), path.times.len());
        assert!(path.states.iter().all(|x| x.is_finite()));
    }
}

mod paired_tests {
    use super::*;
    use crate::monte_carlo::discretization::exact::ExactGbm;
    use crate::monte_carlo::payoff::asian::{Asian, AsianPair, AveragingMethod};
    use crate::monte_carlo::process::gbm::{GbmParams, GbmProcess};
    use crate::monte_carlo::rng::philox::PhiloxRng;
    use crate::monte_carlo::traits::ProcessMetadata;
    use crate::types::OptionType;
    use finstack_quant_core::math::stats::OnlineCovariance;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn components(moments: &OnlineCovariance) -> [f64; 5] {
        [
            moments
                .get_mean_x()
                .expect("finite mean_x")
                .expect("non-empty mean_x"),
            moments
                .get_mean_y()
                .expect("finite mean_y")
                .expect("non-empty mean_y"),
            moments
                .get_variance_x()
                .expect("finite variance_x")
                .expect("at least 2 samples for variance_x"),
            moments
                .get_variance_y()
                .expect("finite variance_y")
                .expect("at least 2 samples for variance_y"),
            moments
                .get_covariance()
                .expect("finite covariance")
                .expect("at least 2 samples for covariance"),
        ]
    }

    #[test]
    fn paired_moments_match_independent_captures_and_single_path_work() {
        let process = GbmProcess::new(GbmParams::new(0.03, 0.01, 0.2).expect("GBM"));
        let rng = PhiloxRng::with_stream(574_311, 0);
        let discount_factor = 0.9704455335485082;
        // Independent NumPy arithmetic/geometric sample moments, using
        // Random123 normals, seven contractual fixings, and n-1 covariance.
        for (num_paths, option_type, quantity, expected) in [
            (
                999,
                OptionType::Call,
                1.0,
                [
                    3.292079310055298,
                    3.005711933336362,
                    23.249984062563268,
                    19.00824735238533,
                    20.995134238077682,
                ],
            ),
            (
                1000,
                OptionType::Put,
                1.0,
                [
                    2.4927131097767026,
                    2.6194125247595337,
                    12.823774099282684,
                    14.116186506711182,
                    13.447475920181068,
                ],
            ),
            (
                1001,
                OptionType::Call,
                3.0,
                [
                    9.878423407140245,
                    9.0191688976512,
                    209.0461834648241,
                    170.93553491520734,
                    188.7873580766181,
                ],
            ),
        ] {
            // Include history, time-zero and repeated fixings, and distinct
            // multipliers at one model time in the same exact-path comparison.
            let payoff = |averaging| {
                Asian::with_history(
                    option_type,
                    100.0,
                    quantity,
                    averaging,
                    vec![0, 3, 3, 8, 12],
                    &[97.0, 98.0],
                )
                .expect("payoff")
                .with_fixing_multipliers(&[1.0, 0.99, 1.01, 1.02, 1.03])
                .expect("fixing multipliers")
            };
            let arithmetic = payoff(AveragingMethod::Arithmetic);
            let geometric = payoff(AveragingMethod::Geometric);
            let config = McEngineConfig::uniform(num_paths, 1.0, 12, false, false)
                .expect("grid")
                .chunk_size(1000);
            let captured_engine = McEngine::new(
                config
                    .clone()
                    .capture(PathRequest::all())
                    .process_params(process.metadata()),
            );
            let capture = |payoff: &Asian| {
                captured_engine
                    .price(McPricingInputs {
                        rng: &rng,
                        process: &process,
                        disc: &ExactGbm::new(),
                        initial_state: &[100.0],
                        payoff,
                        currency: Currency::USD,
                        discount_factor,
                    })
                    .expect("independent captured pass")
                    .capture
                    .unwrap()
                    .paths
                    .expect("captured paths")
                    .paths
            };
            let target_paths = capture(&arithmetic);
            let control_paths = capture(&geometric);

            let pair = AsianPair::new(&arithmetic).expect("arithmetic pair");
            for parallel in [false, true] {
                let engine = McEngine::new(
                    config
                        .clone()
                        .parallel(parallel)
                        .capture(PathRequest::all())
                        .process_params(process.metadata()),
                );
                let (moments, diagnostics) = engine
                    .paired_moments(
                        McPricingInputs {
                            rng: &rng,
                            process: &process,
                            disc: &ExactGbm::new(),
                            initial_state: &[100.0],
                            payoff: &pair,
                            currency: Currency::USD,
                            discount_factor,
                        },
                        AsianPair::control_value,
                    )
                    .expect("paired moments");
                let retained = diagnostics.unwrap().paths.unwrap();
                assert_eq!(retained.num_paths_total, num_paths);
                assert_eq!(retained.paths.len(), num_paths);
                for (id, path) in retained.paths.iter().enumerate() {
                    assert_eq!(path.path_id, id);
                    assert_eq!(path.times.len(), 13);
                    for reference in [&target_paths[id], &control_paths[id]] {
                        assert_eq!(path.path_id, reference.path_id);
                        assert_eq!(path.times, reference.times);
                        assert_eq!(path.states, reference.states);
                    }
                    assert_eq!(path.settlement, target_paths[id].settlement);
                    assert_eq!(path.pv, target_paths[id].pv);
                    assert_eq!(path.control, Some(control_paths[id].pv));
                }
                assert_eq!(moments.get_count(), num_paths);
                for (actual, expected) in components(&moments).into_iter().zip(expected) {
                    assert!((actual - expected).abs() <= 1e-10, "{actual} vs {expected}");
                }
            }
        }
    }

    fn two_fixing_pair() -> AsianPair {
        let target = Asian::new(
            OptionType::Call,
            100.,
            1.,
            AveragingMethod::Arithmetic,
            vec![1, 2],
        )
        .unwrap();
        AsianPair::new(&target).unwrap()
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn paired_moments_are_bit_identical_across_thread_counts_and_chunk_boundaries() {
        // Independent Random123 and NumPy sample moments of two equally
        // spaced fixings, using the same GBM market as the trace cases.
        for (num_paths, expected) in [
            (
                999,
                [
                    6.808544459007469,
                    6.6784692904018375,
                    110.8230925239295,
                    107.64414618965682,
                    109.18389110212883,
                ],
            ),
            (
                1000,
                [
                    6.801735914548462,
                    6.671790821111435,
                    110.7585147750293,
                    107.5809962436319,
                    109.12006857292424,
                ],
            ),
            (
                1001,
                [
                    6.822590886445773,
                    6.692555400392914,
                    111.08312104294477,
                    107.9050141678778,
                    109.4444262664434,
                ],
            ),
            (
                2017,
                [
                    6.851943861386316,
                    6.715374236622017,
                    110.2430555343095,
                    106.98655375324408,
                    108.56257932875822,
                ],
            ),
        ] {
            let target = two_fixing_pair();
            let process = GbmProcess::new(GbmParams::new(0.03, 0.01, 0.2).unwrap());
            for chunk_size in [257, 1000] {
                let price = |parallel| {
                    McEngine::new(
                        McEngineConfig::uniform(num_paths, 1.0, 2, parallel, false)
                            .expect("grid")
                            .chunk_size(chunk_size),
                    )
                    .paired_moments(
                        McPricingInputs {
                            rng: &PhiloxRng::with_stream(391, 0),
                            process: &process,
                            disc: &ExactGbm::new(),
                            initial_state: &[100.0],
                            payoff: &target,
                            currency: Currency::USD,
                            discount_factor: 0.97,
                        },
                        AsianPair::control_value,
                    )
                    .expect("paired moments")
                    .0
                };
                let serial = price(false);
                for (got, want) in components(&serial).into_iter().zip(expected) {
                    assert!((got - want).abs() < 1e-11, "{got} vs {want}");
                }
                for threads in [1, 2, 8] {
                    let pool = rayon::ThreadPoolBuilder::new()
                        .num_threads(threads)
                        .build()
                        .expect("test pool");
                    let parallel = pool.install(|| price(true));
                    assert_eq!(parallel.get_count(), num_paths);
                    assert_eq!(
                        components(&serial).map(f64::to_bits),
                        components(&parallel).map(f64::to_bits),
                    );
                }
            }
        }
    }

    #[test]
    fn paired_moments_reject_sequential_streams() {
        let rng = SequentialPhilox(PhiloxRng::with_stream(791, 0));
        let process = GbmProcess::new(GbmParams::new(0.03, 0.01, 0.2).unwrap());
        let payoff = two_fixing_pair();
        let inputs = McPricingInputs {
            rng: &rng,
            process: &process,
            disc: &ExactGbm::new(),
            initial_state: &[100.],
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 1.0,
        };
        let config = McEngineConfig::uniform(11, 1.0, 2, false, false).expect("grid");
        let error = McEngine::new(config.chunk_size(3))
            .paired_moments(inputs, |payoff, currency| payoff.control_value(currency))
            .expect_err("control pricing also requires absolute stream addresses");
        assert!(error.to_string().contains("splittable RNG"));
    }

    #[test]
    fn paired_moments_handle_zero_control_and_propagate_failures() {
        for parallel in [false, true] {
            let engine = McEngine::new(
                McEngineConfig::uniform(11, 1.0, 2, parallel, false)
                    .expect("grid")
                    .chunk_size(3),
            );
            let inputs = McPricingInputs {
                rng: &PhiloxRng::with_stream(42, 0),
                process: &constant_spot(),
                disc: &ExactGbm::new(),
                initial_state: &[100.0],
                payoff: &Digital::call(1., Money::new(100., Currency::USD).unwrap(), 1).unwrap(),
                currency: Currency::USD,
                discount_factor: 0.9,
            };
            let zero = engine
                .paired_moments(inputs, |_, currency| Money::new(0.0, currency))
                .expect("zero control is valid")
                .0;
            assert_eq!(zero.get_count(), 11);
            assert_eq!(components(&zero), [90.0, 0.0, 0.0, 0.0, 0.0]);

            let err = engine
                .paired_moments(inputs, |_, _| Money::new(10.0, Currency::EUR))
                .expect_err("control settlement currency must match the target");
            assert!(matches!(
                err,
                finstack_quant_core::Error::CurrencyMismatch { .. }
            ));

            let err = engine
                .paired_moments(inputs, |_, _| {
                    Err(finstack_quant_core::Error::Validation(
                        "control failure".to_owned(),
                    ))
                })
                .expect_err("control error must propagate");
            assert!(err.to_string().contains("control failure"));
            let err = engine
                .paired_moments(
                    McPricingInputs {
                        discount_factor: 1e10,
                        ..inputs
                    },
                    |_, currency| Money::new(1e20, currency),
                )
                .expect_err("discounted control overflow must fail");
            assert!(err.to_string().contains("invalid discounted payoff"));

            let calls = AtomicUsize::new(0);
            let err = engine
                .paired_moments(
                    McPricingInputs {
                        rng: inputs.rng,
                        process: inputs.process,
                        disc: inputs.disc,
                        initial_state: inputs.initial_state,
                        payoff: &Digital::call(1., Money::new(1e20, Currency::USD).unwrap(), 1)
                            .unwrap(),
                        currency: inputs.currency,
                        discount_factor: 1e10,
                    },
                    |_, currency| {
                        calls.fetch_add(1, Ordering::Relaxed);
                        Money::new(0.0, currency)
                    },
                )
                .expect_err("discounted target overflow must fail before control readout");
            assert!(err.to_string().contains("invalid discounted payoff"));
            assert_eq!(calls.load(Ordering::Relaxed), 0);
        }
    }

    #[test]
    fn paired_moments_reject_unsupported_modes_and_invalid_runtime_inputs() {
        let base = McEngineConfig::uniform(10, 1.0, 2, false, false).expect("grid");
        let inputs = McPricingInputs {
            rng: &PhiloxRng::with_stream(42, 0),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &Digital::call(1., Money::new(100., Currency::USD).unwrap(), 1).unwrap(),
            currency: Currency::USD,
            discount_factor: 1.0,
        };
        for (config, expected) in [
            (base.clone().antithetic(true), "antithetic"),
            (base.clone().chunk_size(0), "chunk_size"),
        ] {
            let err = McEngine::new(config)
                .paired_moments(inputs, |_, currency| Money::new(0.0, currency))
                .expect_err("unsupported mode must fail");
            assert!(err.to_string().contains(expected), "{err}");
        }
        for num_paths in [0, 1] {
            let mut config = base.clone();
            config.num_paths = num_paths;
            let err = McEngine::new(config)
                .paired_moments(inputs, |_, currency| Money::new(0.0, currency))
                .expect_err("insufficient observations must fail");
            assert!(
                err.to_string()
                    .contains("at least 2 independent estimators")
            );
        }
        let err = McEngine::new(base.clone())
            .paired_moments(
                McPricingInputs {
                    initial_state: &[],
                    ..inputs
                },
                |_, currency| Money::new(0.0, currency),
            )
            .expect_err("state shape must be validated");
        assert!(err.to_string().contains("initial_state"));
        let err = McEngine::new(base.clone().parallel(true))
            .paired_moments(
                McPricingInputs {
                    rng: &SequentialPhilox(PhiloxRng::with_stream(42, 0)),
                    process: inputs.process,
                    disc: inputs.disc,
                    initial_state: inputs.initial_state,
                    payoff: inputs.payoff,
                    currency: inputs.currency,
                    discount_factor: inputs.discount_factor,
                },
                |_, currency| Money::new(0.0, currency),
            )
            .expect_err("parallel streams must split");
        assert!(err.to_string().contains("splittable RNG"));

        let payoff = Asian::new(
            OptionType::Call,
            100.0,
            1.0,
            AveragingMethod::Arithmetic,
            vec![3],
        )
        .expect("payoff");
        let payoff = AsianPair::new(&payoff).expect("pair");
        let err = McEngine::new(base)
            .paired_moments(
                McPricingInputs {
                    rng: inputs.rng,
                    process: inputs.process,
                    disc: inputs.disc,
                    initial_state: inputs.initial_state,
                    payoff: &payoff,
                    currency: inputs.currency,
                    discount_factor: inputs.discount_factor,
                },
                AsianPair::control_value,
            )
            .expect_err("out-of-grid fixing must fail before simulation");
        assert!(
            err.to_string()
                .contains("payoff expects an event at step 3")
        );
    }
}

#[test]
fn snapshot_errors_do_not_invalidate_pricing_or_expose_partial_paths() {
    #[derive(Clone)]
    struct FailingProjection(Digital);
    impl Payoff for FailingProjection {
        fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
            self.0.on_event(state)
        }
        fn snapshot(&self, _: Currency) -> finstack_quant_core::Result<Option<f64>> {
            Err(finstack_quant_core::Error::Validation(
                "diagnostic unavailable".into(),
            ))
        }
        fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
            self.0.value(currency)
        }
        fn reset(&mut self) {
            self.0.reset();
        }
    }

    for parallel in [false, true] {
        let engine = McEngine::new(
            McEngineConfig::uniform(10, 1.0, 2, parallel, false)
                .unwrap()
                .chunk_size(3)
                .antithetic(true)
                .capture(PathRequest::all().with_payoffs()),
        );
        let result = engine
            .price(McPricingInputs {
                rng: &PhiloxRng::with_stream(42, 0),
                process: &constant_spot(),
                disc: &ExactGbm::new(),
                initial_state: &[1.0],
                payoff: &FailingProjection(
                    Digital::call(0.5, Money::new(4., Currency::USD).unwrap(), 2).unwrap(),
                ),
                currency: Currency::USD,
                discount_factor: 0.75,
            })
            .unwrap();
        assert_eq!(result.estimate.mean.amount(), 3.0);
        assert_eq!(result.estimate.num_simulated_paths, 20);
        let capture = result.capture.unwrap();
        assert!(capture.error.unwrap().contains("diagnostic unavailable"));
        assert!(capture.paths.is_none());
    }
}

#[test]
fn captured_terminal_cash_uses_contractual_date_and_original_discount() {
    use crate::monte_carlo::payoff::vanilla::European;
    use crate::types::OptionType;
    let mut config = McEngineConfig::uniform(2, 1., 2, false, true)
        .unwrap()
        .capture(PathRequest::all().with_payoffs());
    let settlement_date = time::macros::date!(2027 - 01 - 04);
    config.settlement_date = Some(settlement_date);
    let result = McEngine::new(config)
        .price(McPricingInputs {
            rng: &PhiloxRng::with_stream(42, 0),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[110.],
            payoff: &European::new(OptionType::Call, 100., 2., 2).expect("valid payoff"),
            currency: Currency::USD,
            discount_factor: 0.95,
        })
        .unwrap();
    let data = result.capture.unwrap().paths.unwrap();
    assert!(data.is_complete());
    assert_eq!(data.factors[0].name, "state_0");
    assert_eq!(data.parameters["settlement_discount_factor"], 0.95);
    for path in data.paths {
        assert_eq!(path.state(0, 1), Some([110.0].as_slice()));
        assert_eq!(path.state(3, 1), None);
        assert_eq!(path.payoffs, [None, None, Some(20.)]);
        assert_eq!(path.pv, 19.);
        assert_eq!(path.cashflows.len(), 1);
        let payment = &path.cashflows[0];
        assert_eq!(payment.payment_date, Some(settlement_date));
        assert_eq!(payment.discount_factor, Some(0.95));
        assert_eq!(payment.time, 1.);
        assert_eq!(payment.amount.amount(), 20.);
    }
}

#[test]
fn capture_reserves_both_legs_before_observing_events() {
    use super::simulation::Trace;
    use crate::capture::CapturedPath;
    use std::sync::atomic::AtomicUsize;

    let request = PathRequest::all().with_payoffs();
    let single = size_of::<f64>() + 3 * (2 * size_of::<f64>() + size_of::<Option<f64>>());
    let remaining = AtomicUsize::new(single);
    let make_trace = |id| Trace::new(CapturedPath::new(id), request, None, 1., &remaining, 3, 1);
    let first = make_trace(0);
    let other = make_trace(1);
    assert!(first.error.is_none());
    assert!(other.error.unwrap().contains("budget"));
    assert_eq!(other.path.times.capacity(), 0);
    assert_eq!(other.path.states.capacity(), 0);
    assert_eq!(other.path.payoffs.capacity(), 0);
}

#[test]
fn streamed_all_preserves_each_antithetic_leg_above_the_retained_limit() {
    use std::{cell::Cell, rc::Rc};
    let mut request = PathRequest::all();
    request.states = false;
    request.events = false;
    request.cashflows = false;
    let n = 60_000;
    let config = McEngineConfig::uniform(n, 1.0, 1, true, true).unwrap();
    let inputs = McPricingInputs {
        rng: &PhiloxRng::with_stream(42, 0),
        process: &equity_market(),
        disc: &ExactGbm::new(),
        initial_state: &[100.],
        payoff: &Digital::call(100., Money::new(1., Currency::USD).unwrap(), 1).unwrap(),
        currency: Currency::USD,
        discount_factor: 0.95,
    };
    let base = McEngine::new(config.clone()).price(inputs).unwrap();
    // Offline NumPy Philox4x32-10, seed 42. Exactly one digit per
    // physical leg selects its fixed (cash, PV) record. Keep all 120,000
    // observations independent of the engine's chunk and group order.
    let records = [(Some(0.), 0.), (Some(1.), 0.95)];
    let expected: Vec<_> = include_str!("streamed_digital.txt")
        .lines()
        .flat_map(str::chars)
        .map(|digit| records[digit.to_digit(2).expect("binary record") as usize])
        .collect();
    assert_eq!(expected.len(), 120_000);
    assert!((base.estimate.mean.amount() - 0.5315883333333332).abs() < 1e-12);
    assert!((base.estimate.stderr.unwrap() - 0.0006281933551964766).abs() < 1e-14);
    let delivered = Rc::new(Cell::new(0));
    let count = Rc::clone(&delivered);
    let streamed = crate::capture::with_path_chunks(
        move |chunk| {
            assert_eq!(chunk.chunk_start, Some(count.get()));
            assert_eq!(chunk.num_paths_total, 2 * n);
            for path in chunk.paths {
                let index = count.get();
                assert_eq!(path.path_id, index);
                assert_eq!(path.group, index / 2);
                assert_eq!(path.partner, Some(index ^ 1));
                assert_eq!(path.antithetic, Some(index % 2 == 1));
                assert!(path.times.is_empty() && path.states.is_empty());
                assert_eq!(
                    (path.settlement.map(|v| v.amount()), path.pv),
                    expected[index]
                );
                count.set(index + 1);
            }
            Ok(())
        },
        || McEngine::new(config.capture(request)).price(inputs),
    )
    .unwrap();
    assert_eq!(delivered.get(), 2 * n);
    assert_eq!(base.estimate.mean, streamed.estimate.mean);
    assert_eq!(base.estimate.stderr, streamed.estimate.stderr);
    let capture = streamed.capture.unwrap();
    assert_eq!(capture.streamed_paths, 2 * n);
    assert!(capture.paths.is_none());
}
