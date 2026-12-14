//! Execution, configuration, and diagnostics for Monte Carlo pricing.
//!
use super::*;
use crate::capture::PathRequest;
use crate::monte_carlo::results::MonteCarloResult;
use crate::monte_carlo::traits::{
    Discretization, PathState, Payoff, RandomStream, StochasticProcess,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::money::Money;

struct TestEngineBuilder {
    num_paths: usize,
    time_grid: finstack_quant_core::Result<Option<TimeGrid>>,
    parallel: bool,
    chunk_size: Option<usize>,
    capture: Option<PathRequest>,
    antithetic: bool,
}

impl McEngine {
    fn builder() -> TestEngineBuilder {
        TestEngineBuilder {
            num_paths: 100_000,
            time_grid: Ok(None),
            parallel: true,
            chunk_size: None,
            capture: None,
            antithetic: false,
        }
    }
}

impl TestEngineBuilder {
    fn num_paths(mut self, value: usize) -> Self {
        self.num_paths = value;
        self
    }

    fn uniform_grid(mut self, t_max: f64, num_steps: usize) -> Self {
        self.time_grid = TimeGrid::uniform(t_max, num_steps).map(Some);
        self
    }

    fn time_grid(mut self, grid: TimeGrid) -> Self {
        self.time_grid = Ok(Some(grid));
        self
    }

    fn parallel(mut self, value: bool) -> Self {
        self.parallel = value;
        self
    }

    fn chunk_size(mut self, value: usize) -> Self {
        self.chunk_size = Some(value);
        self
    }

    fn antithetic(mut self, value: bool) -> Self {
        self.antithetic = value;
        self
    }

    fn capture_all_paths(mut self) -> Self {
        self.capture = Some(PathRequest::all());
        self
    }

    fn build(self) -> finstack_quant_core::Result<McEngine> {
        let time_grid = self.time_grid?.ok_or_else(|| {
            finstack_quant_core::Error::Validation("time grid is required".to_string())
        })?;
        let mut config = McEngineConfig::new(self.num_paths, time_grid)
            .parallel(self.parallel)
            .antithetic(self.antithetic);
        config.capture = self.capture;
        if let Some(chunk_size) = self.chunk_size {
            config = config.chunk_size(chunk_size);
        }
        Ok(McEngine::new(config))
    }
}

#[derive(Clone)]
struct DummyRng;
impl RandomStream for DummyRng {
    fn split(&self, _id: u64) -> Option<Self> {
        Some(DummyRng)
    }
    fn fill_u01(&mut self, out: &mut [f64]) {
        for x in out {
            *x = 0.5;
        }
    }
    fn fill_std_normals(&mut self, out: &mut [f64]) -> finstack_quant_core::Result<()> {
        out.fill(0.0);
        Ok(())
    }
}

#[derive(Clone)]
struct PathIndexedRng {
    path_id: u64,
}

impl PathIndexedRng {
    fn root() -> Self {
        Self { path_id: 0 }
    }
}

impl RandomStream for PathIndexedRng {
    fn split(&self, stream_id: u64) -> Option<Self> {
        Some(Self { path_id: stream_id })
    }

    fn fill_u01(&mut self, out: &mut [f64]) {
        let value = (self.path_id % 7 + 1) as f64 / 8.0;
        for x in out {
            *x = value;
        }
    }

    fn fill_std_normals(&mut self, out: &mut [f64]) -> finstack_quant_core::Result<()> {
        out.fill(0.0);
        Ok(())
    }
}

struct DummyProcess;
impl StochasticProcess for DummyProcess {
    fn dim(&self) -> usize {
        1
    }
    fn drift(&self, _t: f64, _x: &[f64], out: &mut [f64]) {
        out[0] = 0.0;
    }
    fn diffusion(&self, _t: f64, _x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        out[0] = 0.1;
        Ok(())
    }
}

#[derive(Clone)]
struct DummyDisc;
impl Discretization<DummyProcess> for DummyDisc {
    fn step(
        &self,
        _process: &DummyProcess,
        _t: f64,
        _dt: f64,
        _x: &mut [f64],
        _z: &[f64],
        _work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        // Just keep state constant
        Ok(())
    }
}

#[derive(Clone)]
struct DummyPayoff;
impl Payoff for DummyPayoff {
    fn on_event(&mut self, _state: &mut PathState) -> finstack_quant_core::Result<()> {
        Ok(())
    }
    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        Ok(Money::from((100_i64, currency)))
    }
    fn reset(&mut self) {}
}

#[test]
fn antithetic_legs_request_their_own_conditional_uniforms() {
    #[derive(Clone, Default)]
    struct ConditionalPayoff {
        eligible: bool,
        paid: bool,
    }

    impl Payoff for ConditionalPayoff {
        fn needs_uniform_at(&self, step: usize) -> bool {
            step == 0 || self.eligible
        }

        fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
            if state.step == 0 {
                self.eligible = state.uniform_random() > 0.5;
            } else {
                self.paid = self.eligible && state.uniform_random() > 0.5;
            }
            Ok(())
        }

        fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
            Money::new(if self.paid { 1.0 } else { 0.0 }, currency)
        }

        fn reset(&mut self) {
            *self = Self::default();
        }
    }

    // The first two primary streams repeatedly draw 1/8 and 2/8.
    // Only the reflected legs qualify for a second draw, both paying 1.
    let estimate = McEngine::new(
        McEngineConfig::uniform(2, 1.0, 1)
            .unwrap()
            .antithetic(true)
            .parallel(false),
    )
    .price(crate::monte_carlo::engine::McPricingInputs {
        rng: &PathIndexedRng::root(),
        process: &DummyProcess,
        disc: &DummyDisc,
        initial_state: &[100.0],
        payoff: &ConditionalPayoff::default(),
        currency: Currency::USD,
        discount_factor: 1.0,
    })
    .unwrap()
    .estimate;
    assert_eq!(estimate.mean.amount(), 0.5);
}

#[derive(Clone, Default)]
struct CapturedValuePayoff {
    value: Option<f64>,
}

/// Pays the per-path uniform drawn at the initial event.
impl Payoff for CapturedValuePayoff {
    fn needs_uniform_random(&self) -> bool {
        true
    }

    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        if state.step == 0 {
            self.value = Some(state.uniform_random());
        }
        Ok(())
    }

    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        Money::new(self.value.unwrap_or_default(), currency)
    }

    fn reset(&mut self) {
        self.value = None;
    }
}

#[test]
fn test_engine_builder() {
    let engine = McEngine::builder()
        .num_paths(1000)
        .uniform_grid(1.0, 100)
        .build()
        .expect("McEngine builder should succeed with valid test data");

    assert_eq!(engine.config().num_paths, 1000);
}

#[test]
fn test_basic_pricing() {
    let engine = McEngine::builder()
        .num_paths(100)
        .uniform_grid(1.0, 10)
        .parallel(false)
        .build()
        .expect("McEngine builder should succeed with valid test data");

    let rng = DummyRng;
    let process = DummyProcess;
    let disc = DummyDisc;
    let initial_state = vec![100.0];
    let payoff = DummyPayoff;

    let result = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &rng,
            process: &process,
            disc: &disc,
            initial_state: &initial_state,
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect("should succeed")
        .estimate;

    assert_eq!(result.mean.amount(), 100.0);
    assert_eq!(result.num_paths, 100);
}

#[test]
fn test_parallel_execution_error_propagation() {
    let engine = McEngine::builder()
        .num_paths(100)
        .uniform_grid(1.0, 10)
        .parallel(true)
        .chunk_size(50)
        .build()
        .expect("McEngine builder should succeed with valid test data");

    let rng = DummyRng;
    let process = DummyProcess;
    let disc = DummyDisc;
    let initial_state = vec![100.0];
    let payoff = DummyPayoff;

    let result = engine.price(crate::monte_carlo::engine::McPricingInputs {
        rng: &rng,
        process: &process,
        disc: &disc,
        initial_state: &initial_state,
        payoff: &payoff,
        currency: Currency::USD,
        discount_factor: 1.0,
    });

    assert!(result.is_ok());
    let estimate = result.expect("MC pricing should succeed in test").estimate;
    assert_eq!(estimate.num_paths, 100);
}

#[test]
fn test_serial_vs_parallel_consistency() {
    // Constant-payoff case: serial and parallel agree exactly because a constant
    // reduces order-independently. See
    // `test_serial_vs_parallel_bit_identical_for_varying_payoff` for the meaningful
    // varying-payoff case that actually exercises the reduction order.
    let engine_serial = McEngine::builder()
        .num_paths(1000)
        .uniform_grid(1.0, 10)
        .parallel(false)
        .build()
        .expect("McEngine builder should succeed with valid test data");

    let engine_parallel = McEngine::builder()
        .num_paths(1000)
        .uniform_grid(1.0, 10)
        .parallel(true)
        .chunk_size(200)
        .build()
        .expect("McEngine builder should succeed with valid test data");

    let rng_serial = DummyRng;
    let rng_parallel = DummyRng;
    let process = DummyProcess;
    let disc = DummyDisc;
    let initial_state = vec![100.0];
    let payoff = DummyPayoff;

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
    assert_eq!(serial_result.mean.amount(), parallel_result.mean.amount());
}

#[test]
fn test_serial_vs_parallel_bit_identical_for_varying_payoff() {
    // Workspace determinism invariant: with a splittable RNG, serial and parallel must be bit-identical. `PathIndexedRng`
    // cycles through values by path id, and both engines use the
    // SAME chunk size, so the per-path values and the chunk -> merge
    // reduction tree match exactly.
    let build = |parallel: bool| {
        McEngine::builder()
            .num_paths(1000)
            .uniform_grid(1.0, 10)
            .parallel(parallel)
            .chunk_size(64)
            .build()
            .expect("McEngine builder should succeed with valid test data")
    };
    let engine_serial = build(false);
    let engine_parallel = build(true);

    let rng = PathIndexedRng::root();
    let process = DummyProcess;
    let disc = DummyDisc;
    let initial_state = vec![100.0];
    let payoff = CapturedValuePayoff::default();

    let serial = engine_serial
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &rng,
            process: &process,
            disc: &disc,
            initial_state: &initial_state,
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 1.0,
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
            discount_factor: 1.0,
        })
        .expect("parallel pricing should succeed")
        .estimate;

    assert_eq!(serial.num_paths, parallel.num_paths);
    // Bit-identical, not merely close: the reduction tree and per-path values match.
    assert_eq!(serial.mean.amount(), parallel.mean.amount());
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
            let engine = McEngine::builder()
                .num_paths(1000)
                .uniform_grid(1.0, 10)
                .parallel(parallel)
                // No .chunk_size(): exercise the default (adaptive) path.
                .build()
                .expect("McEngine builder should succeed");
            engine
                .price(crate::monte_carlo::engine::McPricingInputs {
                    rng: &PathIndexedRng::root(),
                    process: &DummyProcess,
                    disc: &DummyDisc,
                    initial_state: &[100.0],
                    payoff: &CapturedValuePayoff::default(),
                    currency: Currency::USD,
                    discount_factor: 1.0,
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

    let engine = McEngine::builder()
        .num_paths(10)
        .uniform_grid(1.0, 4)
        .parallel(false)
        .build()
        .expect("engine should build");
    let payoff = CapturedValuePayoff::default();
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

    let engine = McEngine::builder()
        .num_paths(10)
        .uniform_grid(1.0, 4)
        .parallel(false)
        .build()
        .expect("engine should build");
    let payoff = CapturedValuePayoff::default();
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
fn test_antithetic_mirrors_initial_uniform() {
    // `CapturedValuePayoff` pays the uniform drawn at the initial event.
    // The antithetic leg receives exactly `1 − u`, so every pair averages
    // to ½ and the standard error collapses to floating-point noise.
    // Independent draws would leave stderr at the i.i.d. level σ/√n ≈ 0.29/√n.
    let engine = McEngine::builder()
        .num_paths(1000)
        .uniform_grid(1.0, 4)
        .parallel(false)
        .antithetic(true)
        .build()
        .expect("engine should build");

    let result = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &crate::monte_carlo::rng::philox::PhiloxRng::new(7),
            process: &DummyProcess,
            disc: &DummyDisc,
            initial_state: &[100.0],
            payoff: &CapturedValuePayoff::default(),
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect("pricing should succeed")
        .estimate;

    assert!(
        (result.mean.amount() - 0.5).abs() < 1e-12,
        "pair means must be exactly ½, got {}",
        result.mean.amount()
    );
    assert!(
        result.stderr.unwrap() < 1e-12,
        "mirrored initial uniforms must collapse the stderr, got {}",
        result.stderr.unwrap()
    );
}

/// A minimal RNG that declares it does not support splitting (mimicking SobolRng).
#[derive(Clone)]
enum NonSplittableRng {
    Pseudo,
    FailedDraw,
}
impl RandomStream for NonSplittableRng {
    fn split(&self, _id: u64) -> Option<Self> {
        None
    }
    fn fill_u01(&mut self, out: &mut [f64]) {
        for x in out {
            *x = 0.5;
        }
    }
    fn fill_std_normals(&mut self, out: &mut [f64]) -> finstack_quant_core::Result<()> {
        if matches!(self, Self::FailedDraw) {
            return Err(finstack_quant_core::Error::Validation(
                "test normal draw failed".into(),
            ));
        }
        out.fill(0.0);
        Ok(())
    }
    fn supports_splitting(&self) -> bool {
        false
    }
}

#[test]
fn test_serial_with_non_splittable_rng_succeeds() {
    let engine = McEngine::builder()
        .num_paths(100)
        .uniform_grid(1.0, 10)
        .parallel(false)
        .build()
        .expect("McEngine builder should succeed with valid test data");

    let rng = NonSplittableRng::Pseudo;
    let process = DummyProcess;
    let disc = DummyDisc;
    let initial_state = vec![100.0];
    let payoff = DummyPayoff;

    let result = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &rng,
            process: &process,
            disc: &disc,
            initial_state: &initial_state,
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect("serial engine should consume non-splittable RNGs sequentially")
        .estimate;

    assert_eq!(result.num_paths, 100);
    assert_eq!(result.mean.amount(), 100.0);
}

#[test]
fn test_parallel_with_non_splittable_rng_returns_error() {
    // Guard: McEngine::price() must return Err when use_parallel=true and
    // rng.supports_splitting() == false.
    let engine = McEngine::builder()
        .num_paths(100)
        .uniform_grid(1.0, 10)
        .parallel(true)
        .build()
        .expect("McEngine builder should succeed with valid test data");

    let rng = NonSplittableRng::Pseudo;
    let process = DummyProcess;
    let disc = DummyDisc;
    let initial_state = vec![100.0];
    let payoff = DummyPayoff;

    let result = engine.price(crate::monte_carlo::engine::McPricingInputs {
        rng: &rng,
        process: &process,
        disc: &disc,
        initial_state: &initial_state,
        payoff: &payoff,
        currency: Currency::USD,
        discount_factor: 1.0,
    });

    // When the parallel feature is enabled this must be an Err; when it is
    // disabled the engine falls back to serial, so the guard is never
    // reached and the call succeeds.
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
    let engine = McEngine::builder()
        .num_paths(2)
        .uniform_grid(1.0, 1)
        .parallel(false)
        .build()
        .expect("engine");
    let err = engine
        .price(McPricingInputs {
            rng: &NonSplittableRng::FailedDraw,
            process: &DummyProcess,
            disc: &DummyDisc,
            initial_state: &[100.0],
            payoff: &DummyPayoff,
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect_err("a failed path cannot produce an estimate");
    assert!(err.to_string().contains("test normal draw failed"));
}

#[derive(Clone)]
struct OverflowAfterDiscountPayoff;

impl Payoff for OverflowAfterDiscountPayoff {
    fn on_event(&mut self, _state: &mut PathState) -> finstack_quant_core::Result<()> {
        Ok(())
    }

    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        Money::new(1.0e20, currency)
    }

    fn reset(&mut self) {}
}

#[test]
fn test_price_rejects_non_finite_payoffs() {
    for use_parallel in [false, true] {
        let engine = McEngine::builder()
            .num_paths(10)
            .uniform_grid(1.0, 2)
            .parallel(use_parallel)
            .chunk_size(5)
            .build()
            .expect("McEngine builder should succeed with valid test data");

        let rng = DummyRng;
        let process = DummyProcess;
        let disc = DummyDisc;
        let initial_state = vec![100.0];
        let payoff = OverflowAfterDiscountPayoff;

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
    // Same guard must fire in captured_price().
    let engine = McEngine::builder()
        .num_paths(100)
        .uniform_grid(1.0, 10)
        .parallel(true)
        .build()
        .expect("McEngine builder should succeed with valid test data");

    let rng = NonSplittableRng::Pseudo;
    let process = DummyProcess;
    let disc = DummyDisc;
    let initial_state = vec![100.0];
    let payoff = DummyPayoff;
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
            rng: &DummyRng,
            process: &DummyProcess,
            disc: &DummyDisc,
            initial_state: &[100.0],
            payoff: &DummyPayoff,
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
                    rng: &DummyRng,
                    process: &DummyProcess,
                    disc: &DummyDisc,
                    initial_state: &[100.0],
                    payoff: &DummyPayoff,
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
            rng: &DummyRng,
            process: &DummyProcess,
            disc: &DummyDisc,
            initial_state: &[100.0],
            payoff: &DummyPayoff,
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
        rng: &DummyRng,
        process: &DummyProcess,
        disc: &DummyDisc,
        initial_state: &[100.0],
        payoff: &DummyPayoff,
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
            rng: &DummyRng,
            process: &DummyProcess,
            disc: &DummyDisc,
            initial_state: &[100.0],
            payoff: &DummyPayoff,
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
        RoughHestonHybrid::new(time_grid.times(), 0.3).unwrap(),
    ] {
        assert!(mismatched.validate_grid(&process, &time_grid).is_err());
    }
    let disc = RoughHestonHybrid::new(time_grid.times(), 0.1).unwrap();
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
    let engine = McEngine::builder()
        .num_paths(10)
        .uniform_grid(1.0, 1)
        .parallel(false)
        .build()
        .expect("McEngine builder should succeed with valid test data");

    let err = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &DummyRng,
            process: &DummyProcess,
            disc: &DummyDisc,
            initial_state: &[],
            payoff: &DummyPayoff,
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
            rng: &DummyRng,
            process: &DummyProcess,
            disc: &DummyDisc,
            initial_state: &[100.0],
            payoff: &DummyPayoff,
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
            rng: &DummyRng,
            process: &DummyProcess,
            disc: &DummyDisc,
            initial_state: &[100.0],
            payoff: &DummyPayoff,
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect_err("full path capture above the diagnostics budget should be rejected");

    assert!(err.to_string().contains("Path capture budget"));
}

#[test]
fn antithetic_capture_selects_legs_without_changing_group_statistics() {
    let inputs = McPricingInputs {
        rng: &PathIndexedRng::root(),
        process: &DummyProcess,
        disc: &DummyDisc,
        initial_state: &[100.0],
        payoff: &CapturedValuePayoff::default(),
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
        for p in paths.paths {
            assert_eq!(p.group, p.path_id / 2);
            assert_eq!(p.partner, Some(p.path_id ^ 1));
            assert_eq!(p.antithetic, Some(p.path_id % 2 == 1));
            assert_eq!(p.times, [0.0, 0.5, 1.0]);
            assert_eq!(p.payoffs[2], p.settlement);
            assert_eq!(p.pv, p.settlement.unwrap() * 0.95);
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
            rng: &DummyRng,
            process: &DummyProcess,
            disc: &DummyDisc,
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
            rng: &DummyRng,
            process: &DummyProcess,
            disc: &DummyDisc,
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
    #[derive(Clone, Default)]
    struct CountSettlements {
        seen: usize,
        settlements: Arc<AtomicUsize>,
    }
    impl Payoff for CountSettlements {
        fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
            assert_eq!(self.seen, state.step);
            self.seen += 1;
            Ok(())
        }
        fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
            assert_eq!(self.seen, 3);
            self.settlements.fetch_add(1, Ordering::Relaxed);
            Money::new(4.0, currency)
        }
        fn reset(&mut self) {
            self.seen = 0;
        }
    }
    let payoff = CountSettlements::default();
    let engine = McEngine::new(
        McEngineConfig::uniform(5, 1.0, 2)
            .unwrap()
            .antithetic(false)
            .parallel(false)
            .capture(PathRequest::sample(2, 17).with_payoffs()),
    );
    let result = engine
        .price(McPricingInputs {
            rng: &DummyRng,
            process: &DummyProcess,
            disc: &DummyDisc,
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
            rng: &DummyRng,
            process: &process,
            disc: &ExactMultiGbm::new(),
            initial_state: &[100.0, second],
            payoff: &DummyPayoff,
            currency: Currency::USD,
            discount_factor: 1.0,
        });
        assert!(result.is_err());
    }
}

#[derive(Clone)]
struct ConstantPayoff {
    value: f64,
}

impl Payoff for ConstantPayoff {
    fn snapshot(&self, _currency: Currency) -> finstack_quant_core::Result<Option<f64>> {
        Ok(Some(self.value))
    }

    fn on_event(&mut self, _state: &mut PathState) -> finstack_quant_core::Result<()> {
        Ok(())
    }

    fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
        Money::new(self.value, currency)
    }

    fn reset(&mut self) {}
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
            rng: &DummyRng,
            process: &DummyProcess,
            disc: &DummyDisc,
            initial_state: &[100.0],
            payoff: &ConstantPayoff { value: 7.0 },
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
                rng: &DummyRng,
                process: &DummyProcess,
                disc: &DummyDisc,
                initial_state: &[100.0],
                payoff: &DummyPayoff,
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
    assert_eq!(
        [d.min, d.percentile_25, d.median, d.percentile_75, d.max],
        [0.125, 0.25, 0.375, 0.5, 0.625]
    );
}

#[test]
fn test_captured_price_serial_populates_captured_path_statistics() {
    let engine = McEngine::builder()
        .num_paths(5)
        .uniform_grid(1.0, 1)
        .parallel(false)
        .capture_all_paths()
        .build()
        .expect("McEngine builder should succeed with valid test data");

    let result = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &PathIndexedRng::root(),
            process: &DummyProcess,
            disc: &DummyDisc,
            initial_state: &[100.0],
            payoff: &CapturedValuePayoff::default(),
            currency: Currency::USD,
            discount_factor: 1.0,
        })
        .expect("captured pricing should succeed");

    assert_captured_path_statistics(&result);
}

#[test]
fn test_captured_price_parallel_populates_captured_path_statistics() {
    let engine = McEngine::builder()
        .num_paths(5)
        .uniform_grid(1.0, 1)
        .parallel(true)
        .chunk_size(2)
        .capture_all_paths()
        .build()
        .expect("McEngine builder should succeed with valid test data");

    let result = engine
        .price(crate::monte_carlo::engine::McPricingInputs {
            rng: &PathIndexedRng::root(),
            process: &DummyProcess,
            disc: &DummyDisc,
            initial_state: &[100.0],
            payoff: &CapturedValuePayoff::default(),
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
    let discount = (-0.05_f64 * 0.5).exp();

    let engine = McEngine::builder()
        .num_paths(requested)
        .time_grid(grid.clone())
        .parallel(false)
        .build()
        .expect("build engine");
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

    let engine_anti = McEngine::builder()
        .num_paths(requested)
        .time_grid(grid)
        .parallel(false)
        .antithetic(true)
        .build()
        .expect("build engine");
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
    assert_eq!(res_anti.num_simulated_paths, requested * 2);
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
        let engine = McEngine::builder()
            .num_paths(20_000)
            .uniform_grid(1.0, 50)
            .build()
            .expect("valid config");

        let rng = PhiloxRng::new(42);
        let strike = 110.0; // OTM call (S0 = 100)
        let payoff = European::new(OptionType::Call, strike, 1.0, 50);
        let disc = EulerMaruyama::new();
        let discount = (-0.03_f64).exp();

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
        let config = McEngine::builder()
            .num_paths(40_000)
            .uniform_grid(1.0, 100)
            .build()
            .expect("valid config");
        let rng = PhiloxRng::new(7);
        let payoff = European::new(OptionType::Call, 100.0, 1.0, 100);
        let discount = (-0.03_f64).exp();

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

        let tol = 4.0 * euler.stderr.unwrap().max(qe.stderr.unwrap());
        assert!(
            (euler.mean.amount() - qe.mean.amount()).abs() < tol,
            "Euler ({}) vs QE ({}) differ by more than 4 SE ({}) at rho=0",
            euler.mean.amount(),
            qe.mean.amount(),
            tol
        );
    }

    /// The MultiGBM spread option price must respond to the correlation
    /// between the two asset drivers. This exercises the engine Cholesky
    /// path (EulerMaruyama) and contrasts it with the specialized scheme
    /// that applies correlation internally (ExactMultiGbmCorrelated).
    ///
    /// Higher correlation implies a thinner spread distribution and thus a
    /// cheaper spread call.
    #[test]
    fn multi_gbm_spread_responds_to_rho_under_engine_cholesky() {
        use finstack_quant_core::money::Money;

        #[derive(Clone, Default)]
        struct SpreadCall {
            strike: f64,
            maturity_idx: usize,
            s0: f64,
            s1: f64,
        }
        impl crate::monte_carlo::traits::Payoff for SpreadCall {
            fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
                if state.step == self.maturity_idx {
                    self.s0 = state.get("spot_0").unwrap_or(0.0);
                    self.s1 = state.get("spot_1").unwrap_or(0.0);
                }
                Ok(())
            }
            fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
                let payoff = (self.s0 - self.s1 - self.strike).max(0.0);
                Money::new(payoff, currency)
            }
            fn reset(&mut self) {
                self.s0 = 0.0;
                self.s1 = 0.0;
            }
        }

        let grid = uniform_grid(1.0, 50);
        let config = McEngineConfig {
            num_paths: 30_000,
            time_grid: grid,
            use_parallel: false,
            chunk_size: None,
            capture: None,
            process_params: None,
            seed: None,
            settlement_date: None,
            antithetic: false,
        };
        let engine = McEngine::new(config);

        let rng = PhiloxRng::new(11);
        let params = vec![
            GbmParams::new(0.03, 0.0, 0.20).expect("valid"),
            GbmParams::new(0.03, 0.0, 0.20).expect("valid"),
        ];
        let corr_low = vec![1.0, -0.5, -0.5, 1.0];
        let corr_high = vec![1.0, 0.9, 0.9, 1.0];
        let p_low = MultiGbmProcess::new(params.clone(), Some(corr_low)).expect("valid");
        let p_high = MultiGbmProcess::new(params, Some(corr_high)).expect("valid");

        let discount = (-0.03_f64).exp();
        let payoff = SpreadCall {
            strike: 0.0,
            maturity_idx: 50,
            s0: 0.0,
            s1: 0.0,
        };
        let disc = EulerMaruyama::new();

        let v_low = engine
            .price(crate::monte_carlo::engine::McPricingInputs {
                rng: &rng,
                process: &p_low,
                disc: &disc,
                initial_state: &[100.0, 100.0],
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor: discount,
            })
            .expect("low corr price")
            .estimate;
        let v_high = engine
            .price(crate::monte_carlo::engine::McPricingInputs {
                rng: &rng,
                process: &p_high,
                disc: &disc,
                initial_state: &[100.0, 100.0],
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor: discount,
            })
            .expect("high corr price")
            .estimate;

        assert!(
            v_low.mean.amount() > v_high.mean.amount(),
            "spread call under rho=-0.5 ({}) should exceed rho=0.9 ({}) when \
             engine applies Cholesky to the shocks",
            v_low.mean.amount(),
            v_high.mean.amount()
        );

        // Sanity check that the EulerMaruyama (engine Cholesky) result
        // agrees with ExactMultiGbm (also using engine Cholesky).
        let disc_exact = crate::monte_carlo::discretization::exact::ExactMultiGbm::new();
        let v_exact_low = engine
            .price(crate::monte_carlo::engine::McPricingInputs {
                rng: &rng,
                process: &p_low,
                disc: &disc_exact,
                initial_state: &[100.0, 100.0],
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor: discount,
            })
            .expect("exact low corr price")
            .estimate;
        let tol = 5.0 * v_low.stderr.unwrap().max(v_exact_low.stderr.unwrap());
        assert!(
            (v_low.mean.amount() - v_exact_low.mean.amount()).abs() < tol,
            "Euler ({}) vs ExactMultiGbm ({}) differ by > 5 SE ({})",
            v_low.mean.amount(),
            v_exact_low.mean.amount(),
            tol
        );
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
            payoff: &DummyPayoff,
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
        let discount_factor = (-0.03_f64).exp();
        for (num_paths, option_type, quantity) in [
            (999, OptionType::Call, 1.0),
            (1000, OptionType::Put, 1.0),
            (1001, OptionType::Call, 3.0),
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
            let mut reference = OnlineCovariance::new();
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
                reference_traces.push((target_states, target.pv.to_bits(), control.pv.to_bits()));
                reference
                    .update(target.pv, control.pv)
                    .expect("finite paired payoffs");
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
                            let target = payoff.value(currency)?.amount() * discount_factor;
                            let control = payoff.pair.control_value(currency)?;
                            traces.lock().expect("trace lock").push((
                                payoff.states.clone(),
                                target.to_bits(),
                                (control.amount() * discount_factor).to_bits(),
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
                for (index, (actual, expected)) in components(&moments)
                    .into_iter()
                    .zip(components(&reference))
                    .enumerate()
                {
                    let scale = if index < 2 {
                        quantity
                    } else {
                        quantity * quantity
                    };
                    assert!((actual - expected).abs() / scale <= 1e-10);
                }
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn paired_moments_are_bit_identical_across_thread_counts_and_chunk_boundaries() {
        for num_paths in [999, 1000, 1001, 2017] {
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
                            process: &DummyProcess,
                            disc: &DummyDisc,
                            initial_state: &[100.0],
                            payoff: &CapturedValuePayoff::default(),
                            currency: Currency::USD,
                            discount_factor: 0.97,
                        },
                        |payoff, currency| {
                            let value = payoff.value(currency)?.amount();
                            Money::new(value * value, currency)
                        },
                    )
                    .expect("paired moments")
                    .0
                };
                let serial = price(false);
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
    fn paired_moments_preserve_sequential_stream_across_chunks() {
        let rng = SequentialPhilox(PhiloxRng::new(791));
        let payoff = CapturedValuePayoff::default();
        let inputs = McPricingInputs {
            rng: &rng,
            process: &DummyProcess,
            disc: &DummyDisc,
            initial_state: &[100.0],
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
                Money::new(value * value, currency)
            })
            .expect("sequential paired moments")
            .0;
        let mut reference = OnlineCovariance::new();
        for path in &captured.paths {
            reference
                .update(path.pv, path.pv * path.pv)
                .expect("finite paired values");
        }
        assert_eq!(actual.get_count(), 11);
        assert_eq!(
            observed.into_inner().expect("value lock"),
            captured
                .paths
                .iter()
                .map(|path| path.pv.to_bits())
                .collect::<Vec<_>>(),
        );
        for (actual, expected) in components(&actual).into_iter().zip(components(&reference)) {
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
                rng: &DummyRng,
                process: &DummyProcess,
                disc: &DummyDisc,
                initial_state: &[100.0],
                payoff: &DummyPayoff,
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
                        payoff: &OverflowAfterDiscountPayoff,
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
            rng: &DummyRng,
            process: &DummyProcess,
            disc: &DummyDisc,
            initial_state: &[100.0],
            payoff: &DummyPayoff,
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
                    rng: &NonSplittableRng::Pseudo,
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
    struct FailingProjection;
    impl Payoff for FailingProjection {
        fn on_event(&mut self, _: &mut PathState) -> finstack_quant_core::Result<()> {
            Ok(())
        }
        fn snapshot(&self, _: Currency) -> finstack_quant_core::Result<Option<f64>> {
            Err(finstack_quant_core::Error::Validation(
                "diagnostic unavailable".into(),
            ))
        }
        fn value(&self, currency: Currency) -> finstack_quant_core::Result<Money> {
            Money::new(4.0, currency)
        }
        fn reset(&mut self) {}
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
                rng: &DummyRng,
                process: &DummyProcess,
                disc: &DummyDisc,
                initial_state: &[1.0],
                payoff: &FailingProjection,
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
            rng: &DummyRng,
            process: &DummyProcess,
            disc: &DummyDisc,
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
        rng: &PathIndexedRng::root(),
        process: &DummyProcess,
        disc: &DummyDisc,
        initial_state: &[100.],
        payoff: &CapturedValuePayoff::default(),
        currency: Currency::USD,
        discount_factor: 0.95,
    };
    let base = McEngine::new(config.clone()).price(inputs).unwrap();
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
                assert_eq!(path.pv, path.settlement.unwrap() * 0.95);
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
