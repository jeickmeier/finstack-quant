//! A simulation that returns every state of every path.

use finstack_quant_models::monte_carlo::process::gbm::GbmParams;
use finstack_quant_models::monte_carlo::simulate::{
    PathSimulationSpec, ProcessSpec, SchemeSpec, TimeGridSpec,
};

/// 5,000 one-year equity paths of 100 steps.
pub(crate) fn gbm_5000x100() -> PathSimulationSpec {
    PathSimulationSpec {
        process: ProcessSpec::Gbm(GbmParams::new(0.05, 0.02, 0.20).expect("valid GBM")),
        scheme: SchemeSpec::Exact,
        initial_state: vec![100.0],
        time_grid: TimeGridSpec::Uniform {
            expiry: 1.0,
            num_steps: 100,
        },
        num_paths: 5_000,
        seed: 42,
        antithetic: false,
        use_parallel: false,
    }
}
