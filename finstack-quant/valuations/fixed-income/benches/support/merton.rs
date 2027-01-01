//! Merton model, PIK terms and path budget.

use finstack_quant_models::credit::{AssetDynamics, MertonBarrierType, MertonModel};
use finstack_quant_valuations_fixed_income::bond::pricing::merton_mc::MertonMcRun;
use finstack_quant_valuations_fixed_income::{MertonMcConfig, PikMode, PikSchedule};

/// Reference Merton model: asset=200, vol=25%, barrier=100, r=4%.
pub(crate) fn reference_merton() -> MertonModel {
    MertonModel::new(
        200.0,
        0.25,
        100.0,
        0.04,
        0.0,
        MertonBarrierType::Terminal,
        AssetDynamics::GeometricBrownian,
    )
    .expect("terminal-barrier model")
}

/// PIK coupons and a 40% recovery on [`reference_merton`].
pub(crate) fn pik_config() -> MertonMcConfig {
    MertonMcConfig::new(reference_merton(), 0.40, 12)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Pik))
}

/// `num_paths` independent estimators; an antithetic pair counts once.
pub(crate) fn mc_run(num_paths: usize, antithetic: bool) -> MertonMcRun {
    MertonMcRun {
        capture: None,
        num_paths,
        seed: 42,
        antithetic,
    }
}
