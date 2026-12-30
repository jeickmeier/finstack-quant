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
}

#[test]
fn test_uniform_engine_configuration() {
    let engine = McEngine::new(McEngineConfig::uniform(1000, 1.0, 100).expect("valid time grid"));

    assert_eq!(engine.config().num_paths, 1000);
}

#[test]
fn test_basic_pricing() {
    use crate::monte_carlo::payoff::vanilla::European;
    use crate::types::OptionType;
    let engine = McEngine::new(
        McEngineConfig::uniform(100, 1.0, 10)
            .unwrap()
            .parallel(false),
    );
    let result = engine
        .price(McPricingInputs {
            rng: &PhiloxRng::new(42),
            process: &GbmProcess::new(GbmParams::new(0.05, 0., 0.2).unwrap()),
            disc: &ExactGbm::new(),
            initial_state: &[100.],
            payoff: &European::new(OptionType::Call, 100., 1., 10),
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
        McEngineConfig::uniform(100, 1., 10)
            .unwrap()
            .parallel(true)
            .chunk_size(50),
    );
    let err = engine
        .price(McPricingInputs {
            rng: &PhiloxRng::new(2),
            process: &GbmProcess::new(GbmParams::new(0.05, 0., 0.2).unwrap()),
            disc: &ExactGbm::new(),
            initial_state: &[100.],
            payoff: &Digital::call(156., 1e20, 10),
            currency: Currency::USD,
            discount_factor: 1e300,
        })
        .expect_err("a failed worker invalidates the estimate");
    assert!(
        err.to_string()
            .contains("non-finite discounted payoff on path 87:"),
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
        McEngineConfig::uniform(1000, 1.0, 10)
            .expect("valid time grid")
            .parallel(false),
    );

    let engine_parallel = McEngine::new(
        McEngineConfig::uniform(1000, 1.0, 10)
            .expect("valid time grid")
            .parallel(true)
            .chunk_size(200),
    );

    let rng_serial = PhiloxRng::new(42);
    let rng_parallel = PhiloxRng::new(42);
    let process = constant_spot();
    let disc = ExactGbm::new();
    let initial_state = vec![100.0];
    let payoff = Digital::call(1., 100., 1);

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
            McEngineConfig::uniform(1000, 1.0, 10)
                .expect("valid time grid")
                .parallel(parallel)
                .chunk_size(64),
        )
    };
    let engine_serial = build(false);
    let engine_parallel = build(true);

    let rng = PhiloxRng::new(42);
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
                McEngineConfig::uniform(1000, 1.0, 10)
                    .expect("valid time grid")
                    .parallel(parallel),
            );
            engine
                .price(crate::monte_carlo::engine::McPricingInputs {
                    rng: &PhiloxRng::new(42),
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

    let engine = McEngine::new(
        McEngineConfig::uniform(10, 1.0, 4)
            .expect("valid time grid")
            .parallel(false),
    );
    let payoff = equity_call(4);
    let rng = crate::monte_carlo::rng::philox::PhiloxRng::new(1);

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
    assert!(McEngine::validate_scheme_pairing(&flat, &generic).is_ok());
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

    let engine = McEngine::new(
        McEngineConfig::uniform(10, 1.0, 4)
            .expect("valid time grid")
            .parallel(false),
    );
    let payoff = equity_call(4);
    let rng = crate::monte_carlo::rng::philox::PhiloxRng::new(1);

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
    });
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
fn antithetic_lookback_consumes_initial_and_bridge_uniforms() {
    use crate::monte_carlo::payoff::lookback::Lookback;
    use crate::types::OptionType;

    let payoff = Lookback::new(OptionType::Call, 100., 1., 4)
        .with_continuous_monitoring(0.2)
        .unwrap();
    let result = McEngine::new(
        McEngineConfig::uniform(1000, 1.0, 4)
            .unwrap()
            .parallel(false)
            .antithetic(true),
    )
    .price(McPricingInputs {
        rng: &PhiloxRng::new(7),
        process: &equity_market(),
        disc: &ExactGbm::new(),
        initial_state: &[100.0],
        payoff: &payoff,
        currency: Currency::USD,
        discount_factor: 1.0,
    })
    .unwrap()
    .estimate;

    // NumPy Philox4x32-10 seed 7, conditional log-GBM maxima. The initial
    // draw precedes four bridge cells. Allow binary64 reduction roundoff.
    assert!((result.mean.amount() - 19.996813012644264).abs() < 1e-11);
    assert!((result.stderr.unwrap() - 0.21234757886501196).abs() < 1e-12);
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

    fn fill_u01(&mut self, out: &mut [f64]) {
        self.0.fill_u01(out);
    }

    fn fill_std_normals(&mut self, out: &mut [f64]) -> finstack_quant_core::Result<()> {
        self.0.fill_std_normals(out)
    }
}

#[test]
fn test_serial_with_non_splittable_rng_succeeds() {
    let engine = McEngine::new(
        McEngineConfig::uniform(100, 1.0, 10)
            .expect("valid time grid")
            .parallel(false),
    );

    let rng = SequentialPhilox(PhiloxRng::new(42));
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
        .expect("serial engine should consume non-splittable RNGs sequentially")
        .estimate;

    assert_eq!(result.num_paths, 100);
    // NumPy seed 42 with one contiguous stream of 1,000 normals,
    // ten increments per path. Allow binary64 reduction roundoff.
    assert!((result.mean.amount() - 28.408466225216767).abs() < 1e-12);
    assert!((result.stderr.unwrap() - 1.9883835228677573).abs() < 1e-12);
}

#[test]
fn test_parallel_with_non_splittable_rng_returns_error() {
    // Guard: McEngine::price() must return Err when use_parallel=true and
    // rng.supports_splitting() == false.
    let engine = McEngine::new(
        McEngineConfig::uniform(100, 1.0, 10)
            .expect("valid time grid")
            .parallel(true),
    );

    let rng = SequentialPhilox(PhiloxRng::new(42));
    let process = constant_spot();
    let disc = ExactGbm::new();
    let initial_state = vec![100.0];
    let payoff = Digital::call(1., 100., 1);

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
        fn fill_u01(&mut self, out: &mut [f64]) {
            self.0.fill_u01(out);
        }
        fn fill_std_normals(&mut self, _: &mut [f64]) -> finstack_quant_core::Result<()> {
            Err(finstack_quant_core::Error::Validation(
                "test normal draw failed".into(),
            ))
        }
    }
    let engine = McEngine::new(
        McEngineConfig::uniform(2, 1.0, 1)
            .expect("valid time grid")
            .parallel(false),
    );
    let err = engine
        .price(McPricingInputs {
            rng: &FailedNormals(PhiloxRng::new(42)),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &Digital::call(1., 100., 1),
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
            McEngineConfig::uniform(10, 1.0, 2)
                .expect("valid time grid")
                .parallel(use_parallel)
                .chunk_size(5),
        );

        let rng = PhiloxRng::new(42);
        let process = constant_spot();
        let disc = ExactGbm::new();
        let initial_state = vec![100.0];
        let payoff = Digital::call(1., 1e20, 1);

        let err = engine
            .price(crate::monte_carlo::engine::McPricingInputs {
                rng: &rng,
                process: &process,
                disc: &disc,
                initial_state: &initial_state,
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor: 1.0e300,
            })
            .expect_err("non-finite discounted payoff should fail pricing");
        assert!(
            err.to_string().contains("non-finite discounted payoff"),
            "unexpected error: {err}"
        );
    }
}

#[test]
fn test_captured_price_parallel_non_splittable_returns_error() {
    // Exercise the same guard with retained paths enabled.
    let engine = McEngine::new(
        McEngineConfig::uniform(100, 1.0, 10)
            .expect("valid time grid")
            .parallel(true)
            .capture(PathRequest::all()),
    );

    let rng = SequentialPhilox(PhiloxRng::new(42));
    let process = constant_spot();
    let disc = ExactGbm::new();
    let initial_state = vec![100.0];
    let payoff = Digital::call(1., 100., 1);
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
            rng: &PhiloxRng::new(42),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &Digital::call(1., 100., 1),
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
                McEngineConfig::uniform(1, 1.0, 1)
                    .expect("grid should build")
                    .parallel(parallel)
                    .antithetic(antithetic),
            );
            let err = engine
                .price(crate::monte_carlo::engine::McPricingInputs {
                    rng: &PhiloxRng::new(42),
                    process: &constant_spot(),
                    disc: &ExactGbm::new(),
                    initial_state: &[100.0],
                    payoff: &Digital::call(1., 100., 1),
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
        McEngineConfig::uniform(1, 1.0, 1)
            .expect("grid should build")
            .parallel(false)
            .capture(PathRequest::all()),
    );
    let err = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &PhiloxRng::new(42),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &Digital::call(1., 100., 1),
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
    assert!(McEngineConfig::uniform(2, 1.0, 32_000_000).is_err());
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
    let config = McEngineConfig::uniform(MAX_NUM_PATHS, 1.0, 1)
        .unwrap()
        .parallel(true)
        .chunk_size(1);
    let inputs = McPricingInputs {
        rng: &PhiloxRng::new(42),
        process: &constant_spot(),
        disc: &ExactGbm::new(),
        initial_state: &[100.0],
        payoff: &Digital::call(1., 100., 1),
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
            rng: &PhiloxRng::new(42),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &Digital::call(1., 100., 1),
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

    let process = RoughHestonProcess::new(RoughHestonParams {
        r: 0.05,
        q: 0.02,
        hurst: HurstExponent::new(0.1).unwrap(),
        model: HestonParams {
            v0: 0.04,
            kappa: 2.0,
            theta: 0.04,
            vol_of_vol: 0.3,
            rho: -0.7,
        },
    });
    let time_grid = TimeGrid::uniform(1.0, 3).unwrap();
    for mismatched in [
        RoughHestonHybrid::new(&[0.0, 0.25, 0.75, 1.0], 0.1).unwrap(),
        RoughHestonHybrid::new(time_grid.get_times(), 0.3).unwrap(),
    ] {
        assert!(mismatched.validate_grid(&process, &time_grid).is_err());
    }
    let disc = RoughHestonHybrid::new(time_grid.get_times(), 0.1).unwrap();
    let payoff = European::new(OptionType::Call, 100.0, 1.0, 3);
    let rng = PhiloxRng::new(42);
    for parallel in [false, true] {
        // Two paths per chunk require the captured loop to reset a used
        // Volterra history and its terminal step counter before the next path.
        let config = McEngineConfig::new(4, time_grid.clone())
            .parallel(parallel)
            .antithetic(false)
            .chunk_size(2);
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
    let engine = McEngine::new(
        McEngineConfig::uniform(10, 1.0, 1)
            .expect("valid time grid")
            .parallel(false),
    );

    let err = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &PhiloxRng::new(42),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[],
            payoff: &Digital::call(1., 100., 1),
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
            rng: &PhiloxRng::new(42),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &Digital::call(1., 100., 1),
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
            rng: &PhiloxRng::new(42),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &Digital::call(1., 100., 1),
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect_err("full path capture above the diagnostics budget should be rejected");

    assert!(err.to_string().contains("Path capture budget"));
}

#[test]
fn antithetic_capture_selects_legs_without_changing_group_statistics() {
    let inputs = McPricingInputs {
        rng: &PhiloxRng::new(42),
        process: &equity_market(),
        disc: &ExactGbm::new(),
        initial_state: &[100.0],
        payoff: &equity_call(2),
        currency: Currency::USD,
        discount_factor: 0.95,
    };
    for parallel in [false, true] {
        let config = McEngineConfig::uniform(5, 1.0, 2)
            .unwrap()
            .antithetic(true)
            .parallel(parallel)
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
            assert_eq!(p.payoffs[2], p.settlement);
            assert!((p.settlement.unwrap() - cash).abs() < 1e-12);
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
    let payoff = RangeAccrualPayoff::new(vec![0.5, 0.5, 1.0], 95.0, 105.0, 0.06, 100.0).unwrap();
    for (time, steps, valid) in [
        (0.5, 1, false),
        (1.0, 1, false),
        (1.0_f64.next_up(), 2, false),
        (1.0, 2, true),
    ] {
        let config = McEngineConfig::uniform(2, time, steps)
            .unwrap()
            .parallel(false)
            .antithetic(false);
        let inputs = McPricingInputs {
            rng: &PhiloxRng::new(42),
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
        let cfg = McEngineConfig::uniform(2, 1.0, 2)
            .unwrap()
            .parallel(false)
            .antithetic(false);
        let inputs = McPricingInputs {
            rng: &PhiloxRng::new(42),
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
        &European::new(OptionType::Put, 100.0, 1.0, 2),
        [None, None, Some(0.0)],
    );
    check(&Digital::put(100.0, 25.0, 2), [None, None, Some(0.0)]);
    check(
        &RangeAccrualPayoff::new(vec![0.5, 1.0], 100.0, 120.0, 0.1, 100.0).unwrap(),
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
        digital: Digital::call(95., 4., 2),
        seen: 0,
        settlements: Arc::default(),
    };
    let engine = McEngine::new(
        McEngineConfig::uniform(5, 1.0, 2)
            .unwrap()
            .antithetic(false)
            .parallel(false)
            .capture(PathRequest::sample(2, 17).with_payoffs()),
    );
    let result = engine
        .price(McPricingInputs {
            rng: &PhiloxRng::new(42),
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
        McEngineConfig::uniform(2, 1.0, 1)
            .unwrap()
            .parallel(false)
            .antithetic(false)
            .capture(PathRequest::all()),
    );
    for (rate, second) in [(0.0, f64::NAN), (0.0, -50.0), (800.0, 100.0)] {
        let process = MultiGbmProcess::new(
            vec![
                GbmParams::new(0.0, 0.0, 0.0).unwrap(),
                GbmParams::new(rate, 0.0, 0.0).unwrap(),
            ],
            None,
        )
        .unwrap();
        let result = engine.price(McPricingInputs {
            rng: &PhiloxRng::new(42),
            process: &process,
            disc: &ExactMultiGbm::new(),
            initial_state: &[100.0, second],
            payoff: &Digital::call(1., 100., 1),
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
            rng: &PhiloxRng::new(42),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &Digital::call(95., 7., 0),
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
            McEngineConfig::uniform(10, 1.0, 1)
                .unwrap()
                .parallel(parallel)
                .chunk_size(4)
                .antithetic(false)
                .capture(PathRequest::sample(3, 17)),
        );
        let result = engine
            .price(McPricingInputs {
                rng: &PhiloxRng::new(42),
                process: &constant_spot(),
                disc: &ExactGbm::new(),
                initial_state: &[100.0],
                payoff: &Digital::call(1., 100., 1),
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
        McEngineConfig::uniform(5, 1.0, 1)
            .expect("valid time grid")
            .parallel(false)
            .capture(PathRequest::all()),
    );

    let result = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &PhiloxRng::new(42),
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
        McEngineConfig::uniform(5, 1.0, 1)
            .expect("valid time grid")
            .parallel(true)
            .chunk_size(2)
            .capture(PathRequest::all()),
    );

    let result = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &PhiloxRng::new(42),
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
    let payoff = European::new(OptionType::Call, 100.0, 0.5, 16);
    let process = crate::monte_carlo::process::gbm::GbmParams::new(0.05, 0.0, 0.2)
        .map(GbmProcess::new)
        .expect("valid gbm");
    let disc = ExactGbm::new();
    let discount = 0.9753099120283326;

    let engine = McEngine::new(McEngineConfig::new(requested, grid.clone()).parallel(false));
    let rng = PhiloxRng::new(7);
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

    let engine_anti = McEngine::new(
        McEngineConfig::new(requested, grid)
            .parallel(false)
            .antithetic(true),
    );
    let rng_anti = PhiloxRng::new(7);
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
    use crate::monte_carlo::discretization::euler::EulerMaruyama;
    use crate::monte_carlo::discretization::qe_heston::QeHeston;
    use crate::monte_carlo::payoff::vanilla::European;
    use crate::monte_carlo::process::gbm::{GbmParams, MultiGbmProcess};
    use crate::monte_carlo::process::heston::HestonProcess;
    use crate::monte_carlo::rng::philox::PhiloxRng;
    use crate::types::OptionType;

    fn uniform_grid(t: f64, n: usize) -> TimeGrid {
        TimeGrid::uniform(t, n).expect("valid grid")
    }

    /// An Euler+Heston simulation must respond to rho: negative rho should
    /// yield higher OTM put prices (and lower OTM call prices) than positive
    /// rho. Prior to engine-applied Cholesky the scheme treated the two
    /// Brownian motions as independent and the effect would vanish.
    #[test]
    fn euler_heston_respects_rho() {
        let engine =
            McEngine::new(McEngineConfig::uniform(20_000, 1.0, 50).expect("valid time grid"));

        let rng = PhiloxRng::new(42);
        let strike = 110.0; // OTM call (S0 = 100)
        let payoff = European::new(OptionType::Call, strike, 1.0, 50);
        let disc = EulerMaruyama::new();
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
        // Five standard errors allow for sampling and Euler discretization.
        assert!((est_neg.mean.amount() - 4.583971348796547).abs() < 5.0 * est_neg.stderr.unwrap());
        assert!((est_pos.mean.amount() - 5.547119606121398).abs() < 5.0 * est_pos.stderr.unwrap());

        // Negative rho produces a heavier left tail and lighter right tail,
        // so an OTM-call should be cheaper under rho<0 than rho>0.
        assert!(
            est_neg.mean.amount() < est_pos.mean.amount(),
            "expected OTM-call price with rho<0 ({}) below rho>0 ({}) after \
             engine-applied Cholesky",
            est_neg.mean.amount(),
            est_pos.mean.amount()
        );
    }

    /// With rho = 0 the Euler scheme (which relies on engine-applied
    /// correlation) should agree with the specialized QE Heston scheme
    /// (which encodes correlation internally) up to Monte Carlo noise.
    #[test]
    fn euler_matches_qe_heston_at_zero_rho() {
        let config =
            McEngine::new(McEngineConfig::uniform(40_000, 1.0, 100).expect("valid time grid"));
        let rng = PhiloxRng::new(7);
        let payoff = European::new(OptionType::Call, 100.0, 1.0, 100);
        let discount = 0.9704455335485082;

        let h0 = crate::monte_carlo::process::heston::HestonProcessParams::new(
            0.03, 0.0, 2.0, 0.04, 0.3, 0.0, 0.04,
        )
        .map(HestonProcess::new)
        .expect("valid");

        let euler = config
            .price(crate::monte_carlo::engine::McPricingInputs {
                rng: &rng,
                process: &h0,
                disc: &EulerMaruyama::new(),
                initial_state: &[100.0, 0.04],
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor: discount,
            })
            .expect("euler price")
            .estimate;
        let qe = config
            .price(crate::monte_carlo::engine::McPricingInputs {
                rng: &rng,
                process: &h0,
                disc: &QeHeston::new(),
                initial_state: &[100.0, 0.04],
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor: discount,
            })
            .expect("qe price")
            .estimate;

        // QuantLib 1.43 AnalyticHestonEngine with 160-point quadrature.
        // Apply the four-SE sampling tolerance to each estimate separately.
        for estimate in [&euler, &qe] {
            assert!(
                (estimate.mean.amount() - 9.223633421761209).abs() < 4.0 * estimate.stderr.unwrap()
            );
        }
        let tol = 4.0 * euler.stderr.unwrap().max(qe.stderr.unwrap());
        assert!(
            (euler.mean.amount() - qe.mean.amount()).abs() < tol,
            "Euler ({}) vs QE ({}) differ by more than 4 SE ({}) at rho=0",
            euler.mean.amount(),
            qe.mean.amount(),
            tol
        );
    }

    /// The first asset drives a real European payoff. Correlation must
    /// change the second asset, leaving the first asset's path unchanged.
    #[test]
    fn multi_gbm_captures_both_correlated_assets_under_engine_cholesky() {
        use crate::monte_carlo::discretization::exact::ExactMultiGbm;
        let grid = uniform_grid(1.0, 50);
        let rng = PhiloxRng::new(11);
        let params = vec![GbmParams::new(0.03, 0., 0.20).unwrap(); 2];
        let low = MultiGbmProcess::new(params.clone(), Some(vec![1., -0.5, -0.5, 1.])).unwrap();
        let high = MultiGbmProcess::new(params, Some(vec![1., 0.9, 0.9, 1.])).unwrap();
        let payoff = European::new(OptionType::Call, 100., 1., 50);
        let price = |process: &MultiGbmProcess| {
            let engine = McEngine::new(
                McEngineConfig::new(30_000, grid.clone())
                    .parallel(false)
                    .capture(PathRequest::sample(4, 17))
                    .with_process(process),
            );
            let inputs = McPricingInputs {
                rng: &rng,
                process,
                disc: &EulerMaruyama::new(),
                initial_state: &[100., 100.],
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor: 0.9704455335485082,
            };
            let euler = engine.price(inputs).expect("Euler");
            let exact = engine
                .price(McPricingInputs {
                    rng: &rng,
                    process,
                    disc: &ExactMultiGbm::new(),
                    initial_state: &[100., 100.],
                    payoff: &payoff,
                    currency: Currency::USD,
                    discount_factor: 0.9704455335485082,
                })
                .expect("exact");
            (euler, exact)
        };
        // Independent NumPy Cholesky on Random123 normal pairs. Columns
        // are the common first asset followed by the two second-asset
        // values for correlations -0.5 and 0.9. Allow stepwise roundoff.
        let (low_euler, low_exact) = price(&low);
        let (high_euler, high_exact) = price(&high);
        // Euler under the engine's Cholesky agrees with the exact scheme
        // within five of the engine's own standard errors, at either
        // correlation.
        for (euler, exact) in [(&low_euler, &low_exact), (&high_euler, &high_exact)] {
            let (euler, exact) = (&euler.estimate, &exact.estimate);
            let tol = 5.0 * euler.stderr.unwrap().max(exact.stderr.unwrap());
            assert!(
                (euler.mean.amount() - exact.mean.amount()).abs() < tol,
                "Euler ({}) vs ExactMultiGbm ({}) differ by > 5 SE ({tol})",
                euler.mean.amount(),
                exact.mean.amount()
            );
        }
        for (a, b, pv, rows) in [
            (
                low_euler,
                high_euler,
                9.503278679839301,
                [
                    [98.26577892147381, 107.74985851123029, 100.7388452935189],
                    [102.24459968307502, 77.0951166590028, 90.09851905410511],
                    [131.5723778223651, 100.4744948296598, 135.85497471843138],
                    [125.96486087637987, 68.63384581952403, 106.73426309400007],
                ],
            ),
            (
                low_exact,
                high_exact,
                9.504143708671183,
                [
                    [98.71814593098661, 107.54723204365186, 101.53301319250004],
                    [102.873869323371, 77.3686116388373, 90.20672190629445],
                    [131.49463080324045, 100.08538262391392, 136.2334479048688],
                    [124.62028641755352, 68.38928876090975, 105.72729282489352],
                ],
            ),
        ] {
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
        McEngineConfig::uniform(2, 1.0, 2)
            .expect("grid")
            .parallel(false)
            .capture(PathRequest::all())
            .process_params(process.metadata()),
    );
    let result = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &PhiloxRng::new(42),
            process: &process,
            disc: &ExactHullWhite1F::new(),
            initial_state: &[0.03],
            payoff: &Digital::call(0.03, 1., 2),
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
    use std::sync::{Arc, Mutex};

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

    #[derive(Clone)]
    struct CountedGbm {
        steps: Arc<AtomicUsize>,
    }

    impl Discretization<GbmProcess> for CountedGbm {
        fn step(
            &self,
            process: &GbmProcess,
            t: f64,
            dt: f64,
            x: &mut [f64],
            z: &[f64],
            work: &mut [f64],
        ) -> finstack_quant_core::Result<()> {
            self.steps.fetch_add(1, Ordering::Relaxed);
            ExactGbm::new().step(process, t, dt, x, z, work)
        }
    }

    #[derive(Clone)]
    struct TracedAsian {
        pair: AsianPair,
        states: Vec<(usize, u64, u64)>,
    }

    impl Payoff for TracedAsian {
        fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
            self.states.push((
                state.step,
                state.time.to_bits(),
                state.spot().expect("GBM spot").to_bits(),
            ));
            self.pair.on_event(state)
        }

        fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
            self.pair.value(currency)
        }

        fn reset(&mut self) {
            self.states.clear();
            self.pair.reset();
        }

        fn max_event_step(&self) -> Option<usize> {
            self.pair.max_event_step()
        }
    }

    #[test]
    fn paired_moments_match_independent_captures_and_single_path_work() {
        let process = GbmProcess::new(GbmParams::new(0.03, 0.01, 0.2).expect("GBM"));
        let rng = PhiloxRng::new(574_311);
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
            let config = McEngineConfig::uniform(num_paths, 1.0, 12)
                .expect("grid")
                .parallel(false)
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

            let mut reference_traces = Vec::new();
            for (target, control) in target_paths.iter().zip(&control_paths) {
                assert_eq!(target.path_id, control.path_id);
                let states = |path: &crate::capture::CapturedPath| {
                    path.times
                        .iter()
                        .zip(&path.states)
                        .enumerate()
                        .map(|(step, (time, state))| (step, time.to_bits(), state.to_bits()))
                        .collect::<Vec<_>>()
                };
                let target_states = states(target);
                assert_eq!(target_states, states(control));
                reference_traces.push((
                    target_states,
                    target.settlement.unwrap().to_bits(),
                    control.settlement.unwrap().to_bits(),
                ));
            }
            reference_traces.sort();
            let traced = TracedAsian {
                pair: AsianPair::new(&arithmetic).expect("arithmetic pair"),
                states: Vec::new(),
            };
            for parallel in [false, true] {
                let engine = McEngine::new(
                    config
                        .clone()
                        .parallel(parallel)
                        .capture(PathRequest::all())
                        .process_params(process.metadata()),
                );
                let steps = Arc::new(AtomicUsize::new(0));
                let traces = Mutex::new(Vec::new());
                let (moments, diagnostics) = engine
                    .paired_moments(
                        McPricingInputs {
                            rng: &rng,
                            process: &process,
                            disc: &CountedGbm {
                                steps: Arc::clone(&steps),
                            },
                            initial_state: &[100.0],
                            payoff: &traced,
                            currency: Currency::USD,
                            discount_factor,
                        },
                        |payoff, currency| {
                            let target = payoff.value(currency)?.amount();
                            let control = payoff.pair.control_value(currency)?;
                            traces.lock().expect("trace lock").push((
                                payoff.states.clone(),
                                target.to_bits(),
                                control.amount().to_bits(),
                            ));
                            Ok(control)
                        },
                    )
                    .expect("paired moments");
                let retained = diagnostics.unwrap().paths.unwrap();
                assert_eq!(retained.paths.len(), num_paths);
                for (id, path) in retained.paths.iter().enumerate() {
                    assert_eq!(path.path_id, id);
                    assert_eq!(path.pv, target_paths[id].pv);
                    assert_eq!(path.control, Some(control_paths[id].pv));
                }
                assert_eq!(moments.get_count(), num_paths);
                assert_eq!(steps.load(Ordering::Relaxed), num_paths * 12);
                let mut actual_traces = traces.into_inner().expect("trace lock");
                actual_traces.sort();
                assert_eq!(actual_traces, reference_traces);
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
                        McEngineConfig::uniform(num_paths, 1.0, 2)
                            .expect("grid")
                            .parallel(parallel)
                            .chunk_size(chunk_size),
                    )
                    .paired_moments(
                        McPricingInputs {
                            rng: &PhiloxRng::new(391),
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
    fn paired_moments_preserve_sequential_stream_across_chunks() {
        let rng = SequentialPhilox(PhiloxRng::new(791));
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
        let config = McEngineConfig::uniform(11, 1.0, 2)
            .expect("grid")
            .parallel(false);
        let captured = McEngine::new(config.clone().chunk_size(11).capture(PathRequest::all()))
            .price(inputs)
            .expect("one-chunk reference")
            .capture
            .unwrap()
            .paths
            .expect("captured reference");
        let observed = Mutex::new(Vec::new());
        let actual = McEngine::new(config.chunk_size(3))
            .paired_moments(inputs, |payoff, currency| {
                let value = payoff.value(currency)?.amount();
                observed.lock().expect("value lock").push(value.to_bits());
                payoff.control_value(currency)
            })
            .expect("sequential paired moments")
            .0;
        // Independent sample moments of the first eleven consecutive
        // Box-Muller pairs of Philox stream 791, without any split.
        let reference = [
            11.514210800918674,
            11.354738461145812,
            198.06145605245882,
            193.81573640811447,
            195.89416314492283,
        ];
        assert_eq!(actual.get_count(), 11);
        assert_eq!(
            observed.into_inner().expect("value lock"),
            captured
                .paths
                .iter()
                .map(|path| path.pv.to_bits())
                .collect::<Vec<_>>(),
        );
        for (actual, expected) in components(&actual).into_iter().zip(reference) {
            assert!((actual - expected).abs() <= 1e-12);
        }
    }

    #[test]
    fn paired_moments_handle_zero_control_and_propagate_failures() {
        for parallel in [false, true] {
            let engine = McEngine::new(
                McEngineConfig::uniform(11, 1.0, 2)
                    .expect("grid")
                    .parallel(parallel)
                    .chunk_size(3),
            );
            let inputs = McPricingInputs {
                rng: &PhiloxRng::new(42),
                process: &constant_spot(),
                disc: &ExactGbm::new(),
                initial_state: &[100.0],
                payoff: &Digital::call(1., 100., 1),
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
                        discount_factor: 1e300,
                        ..inputs
                    },
                    |_, currency| Money::new(1e20, currency),
                )
                .expect_err("discounted control overflow must fail");
            assert!(err.to_string().contains("non-finite discounted payoff"));

            let calls = AtomicUsize::new(0);
            let err = engine
                .paired_moments(
                    McPricingInputs {
                        rng: inputs.rng,
                        process: inputs.process,
                        disc: inputs.disc,
                        initial_state: inputs.initial_state,
                        payoff: &Digital::call(1., 1e20, 1),
                        currency: inputs.currency,
                        discount_factor: 1e300,
                    },
                    |_, currency| {
                        calls.fetch_add(1, Ordering::Relaxed);
                        Money::new(0.0, currency)
                    },
                )
                .expect_err("discounted target overflow must fail before control readout");
            assert!(err.to_string().contains("non-finite discounted payoff"));
            assert_eq!(calls.load(Ordering::Relaxed), 0);
        }
    }

    #[test]
    fn paired_moments_reject_unsupported_modes_and_invalid_runtime_inputs() {
        let base = McEngineConfig::uniform(10, 1.0, 2)
            .expect("grid")
            .parallel(false);
        let inputs = McPricingInputs {
            rng: &PhiloxRng::new(42),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[100.0],
            payoff: &Digital::call(1., 100., 1),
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
                    rng: &SequentialPhilox(PhiloxRng::new(42)),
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
            McEngineConfig::uniform(10, 1.0, 2)
                .unwrap()
                .parallel(parallel)
                .chunk_size(3)
                .antithetic(true)
                .capture(PathRequest::all().with_payoffs()),
        );
        let result = engine
            .price(McPricingInputs {
                rng: &PhiloxRng::new(42),
                process: &constant_spot(),
                disc: &ExactGbm::new(),
                initial_state: &[1.0],
                payoff: &FailingProjection(Digital::call(0.5, 4., 2)),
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
    let mut config = McEngineConfig::uniform(2, 1., 2)
        .unwrap()
        .parallel(false)
        .antithetic(true)
        .capture(PathRequest::all().with_payoffs());
    let settlement_date = time::macros::date!(2027 - 01 - 04);
    config.settlement_date = Some(settlement_date);
    let result = McEngine::new(config)
        .price(McPricingInputs {
            rng: &PhiloxRng::new(42),
            process: &constant_spot(),
            disc: &ExactGbm::new(),
            initial_state: &[110.],
            payoff: &European::new(OptionType::Call, 100., 2., 2),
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
    let config = McEngineConfig::uniform(n, 1.0, 1)
        .unwrap()
        .antithetic(true)
        .parallel(true);
    let inputs = McPricingInputs {
        rng: &PhiloxRng::new(42),
        process: &equity_market(),
        disc: &ExactGbm::new(),
        initial_state: &[100.],
        payoff: &Digital::call(100., 1., 1),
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
                assert_eq!((path.settlement, path.pv), expected[index]);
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
