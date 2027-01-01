//! Processes, payoffs and engines shared by the Monte Carlo benches.

use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_models::monte_carlo::discretization::exact::ExactGbm;
use finstack_quant_models::monte_carlo::discretization::qe_heston::QeHeston;
use finstack_quant_models::monte_carlo::engine::{McEngine, McEngineConfig};
use finstack_quant_models::monte_carlo::payoff::vanilla::European;
use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use finstack_quant_models::monte_carlo::process::heston::{HestonProcess, HestonProcessParams};
use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
use finstack_quant_models::types::OptionType;

pub(crate) const SPOT: f64 = 100.0;
pub(crate) const STRIKE: f64 = 100.0;
pub(crate) const RATE: f64 = 0.05;
pub(crate) const DIV: f64 = 0.02;
pub(crate) const VOL: f64 = 0.20;
pub(crate) const SEED: u64 = 42;

/// One-year discount factor at [`RATE`].
pub(crate) fn discount() -> f64 {
    (-RATE).exp()
}

/// One-year discount factor at the 3% rate of [`heston`].
pub(crate) fn heston_discount() -> f64 {
    (-0.03_f64).exp()
}

pub(crate) fn gbm() -> GbmProcess {
    GbmProcess::new(GbmParams::new(RATE, DIV, VOL).expect("valid GBM"))
}

pub(crate) fn exact_gbm() -> ExactGbm {
    ExactGbm::new()
}

pub(crate) fn heston() -> HestonProcess {
    HestonProcess::new(
        HestonProcessParams::new(0.03, 0.0, 2.0, 0.04, 0.3, -0.7, 0.04).expect("valid Heston"),
    )
}

pub(crate) fn qe_heston() -> QeHeston {
    QeHeston::new()
}

pub(crate) fn european_call(num_steps: usize) -> European {
    European::new(OptionType::Call, STRIKE, 1.0, num_steps).expect("valid payoff")
}

pub(crate) fn philox() -> PhiloxRng {
    PhiloxRng::with_stream(SEED, 0)
}

/// Serial one-year engine without antithetic paths or capture.
pub(crate) fn serial_engine(num_paths: usize, num_steps: usize) -> McEngine {
    McEngine::new(McEngineConfig {
        num_paths,
        time_grid: TimeGrid::uniform(1.0, num_steps).expect("valid engine grid"),
        use_parallel: false,
        chunk_size: None,
        seed: None,
        settlement_date: None,
        capture: None,
        process_params: None,
        antithetic: false,
    })
}
