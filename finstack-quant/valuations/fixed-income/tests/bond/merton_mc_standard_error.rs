//! The standard error the Merton Monte Carlo bond engine reports for itself,
//! over many seeds. The `merton_mc` golden checks the price.

use finstack_quant_models::credit::{AssetDynamics, MertonBarrierType, MertonModel};
use finstack_quant_valuations_fixed_income::MertonMcConfig;
use finstack_quant_valuations_fixed_income::bond::pricing::merton_mc::{
    MertonMcEngine, MertonMcRun,
};

/// The reported standard error describes the actual one.
///
/// One monthly step to a terminal barrier at 97% of the assets, no coupon and
/// 40% recovery. The closed-form price is
/// `100 exp(-rT) (1 - 0.6 N(-d2))`, evaluated in double precision outside the
/// engine.
///
/// Correct 95% intervals miss in Binomial(100, 0.05) of the seeds, and
/// P(more than 14 misses) is 1.4e-4. Numbering the PCG streams by path left
/// neighbouring paths correlated, and 57 of these intervals missed.
#[test]
fn reported_standard_error_covers_the_closed_form_price() {
    const REFERENCE_PRICE: f64 = 79.764_893_117_351_28;
    let merton = MertonModel::new(
        100.0,
        0.25,
        97.0,
        0.04,
        Some(0.0),
        Some(MertonBarrierType::Terminal),
        Some(AssetDynamics::GeometricBrownian),
    )
    .expect("valid model");
    let config = MertonMcConfig::new(merton, 0.4)
        .expect("valid recovery")
        .steps_per_year(12);
    let misses = (0..100)
        .filter(|&seed| {
            let run = MertonMcRun {
                capture: None,
                num_paths: 100_000,
                seed,
                antithetic: false,
            };
            let result = MertonMcEngine::price(100.0, 0.0, 1.0 / 12.0, 12, &config, &run, 0.04)
                .expect("one-month bond prices");
            let error = result.dirty_price_pct - REFERENCE_PRICE;
            error.abs() > 1.96 * result.standard_error
        })
        .count();
    assert!(misses <= 14, "{misses} of 100 intervals miss");
}
