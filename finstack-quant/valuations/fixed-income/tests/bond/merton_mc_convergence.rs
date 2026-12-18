//! Convergence and property tests for the Merton Monte Carlo PIK bond engine.
//!
//! Verifies:
//! - MC standard error decreases as 1/sqrt(N) with more paths
//! - Higher asset volatility increases spread differential between cash and PIK
//! - Zero-coupon PIK matches zero-coupon bond
//! - PIK prices remain bounded with and without endogenous hazard and dynamic recovery
//! - Antithetic and plain estimators agree within sampling noise
//! - Higher leverage increases default rate and expected loss and lowers price
//! - PIK accrual increases terminal notional

use finstack_quant_models::credit::DynamicRecoverySpec;
use finstack_quant_models::credit::EndogenousHazardSpec;
use finstack_quant_models::credit::{AssetDynamics, MertonBarrierType, MertonModel};
use finstack_quant_valuations_fixed_income::bond::pricing::merton_mc::{
    MertonMcEngine, MertonMcRun,
};
use finstack_quant_valuations_fixed_income::{MertonMcConfig, PikMode, PikSchedule};

/// Build a standard Merton model for tests: V=200, sigma=0.25, B=100, r=0.04.
fn base_merton() -> MertonModel {
    MertonModel::new(
        200.0,
        0.25,
        100.0,
        0.04,
        Some(0.0),
        Some(MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        }),
        Some(AssetDynamics::GeometricBrownian),
    )
    .expect("valid merton model")
}

/// Build a Merton model with a specified asset volatility.
fn merton_with_vol(vol: f64) -> MertonModel {
    MertonModel::new(
        200.0,
        vol,
        100.0,
        0.04,
        Some(0.0),
        Some(MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        }),
        Some(AssetDynamics::GeometricBrownian),
    )
    .expect("valid merton model")
}

/// Build a Merton model with a specified asset value (controls leverage).
fn merton_with_asset_value(asset_value: f64) -> MertonModel {
    MertonModel::new(
        asset_value,
        0.25,
        100.0,
        0.04,
        Some(0.0),
        Some(MertonBarrierType::FirstPassage {
            barrier_growth_rate: 0.0,
        }),
        Some(AssetDynamics::GeometricBrownian),
    )
    .expect("valid merton model")
}

#[test]
fn mc_converges_as_paths_increase() {
    // Price with 1k, 5k, 25k paths.
    // Standard error should decrease roughly as 1/sqrt(N).
    let merton = base_merton();

    let config_1k =
        MertonMcConfig::new(merton.clone(), 0.40).expect("0.40 recovery should be valid");
    let config_1k_run = MertonMcRun {
        capture: None,
        num_paths: 1_000,
        seed: 42,
        antithetic: false,
    };
    let config_5k =
        MertonMcConfig::new(merton.clone(), 0.40).expect("0.40 recovery should be valid");
    let config_5k_run = MertonMcRun {
        capture: None,
        num_paths: 5_000,
        seed: 42,
        antithetic: false,
    };
    let config_25k = MertonMcConfig::new(merton, 0.40).expect("0.40 recovery should be valid");
    let config_25k_run = MertonMcRun {
        capture: None,
        num_paths: 25_000,
        seed: 42,
        antithetic: false,
    };

    let r1k = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config_1k, &config_1k_run, 0.04)
        .expect("1k ok");
    let r5k = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config_5k, &config_5k_run, 0.04)
        .expect("5k ok");
    let r25k = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config_25k, &config_25k_run, 0.04)
        .expect("25k ok");

    // SE should decrease monotonically
    assert!(
        r25k.standard_error < r5k.standard_error,
        "SE(25k) = {} should be < SE(5k) = {}",
        r25k.standard_error,
        r5k.standard_error,
    );
    assert!(
        r5k.standard_error < r1k.standard_error,
        "SE(5k) = {} should be < SE(1k) = {}",
        r5k.standard_error,
        r1k.standard_error,
    );

    // Independent first-passage probabilities for a lognormal asset with
    // a flat barrier give USD 24.72483647 path dispersion after monthly
    // recovery settlement. The SE budgets (10%, 5%, 3%) narrow with sample size.
    assert!(
        (r1k.standard_error - 0.7818679801612566).abs() < 0.0782,
        "{}",
        r1k.standard_error
    );
    assert!(
        (r5k.standard_error - 0.34966199061420533).abs() < 0.0175,
        "{}",
        r5k.standard_error
    );
    assert!(
        (r25k.standard_error - 0.1563735960322513).abs() < 0.0047,
        "{}",
        r25k.standard_error
    );
}

#[test]
fn higher_asset_vol_increases_spread_differential() {
    // Higher sigma_V should produce a bigger gap between cash and PIK spreads.
    let merton_low = merton_with_vol(0.15);
    let merton_high = merton_with_vol(0.40);

    let config_low_cash =
        MertonMcConfig::new(merton_low.clone(), 0.40).expect("0.40 recovery should be valid");
    let config_low_cash_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };
    let config_low_pik = MertonMcConfig::new(merton_low, 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Pik));
    let config_low_pik_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };
    let config_high_cash =
        MertonMcConfig::new(merton_high.clone(), 0.40).expect("0.40 recovery should be valid");
    let config_high_cash_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };
    let config_high_pik = MertonMcConfig::new(merton_high, 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Pik));
    let config_high_pik_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };

    let cash_low = MertonMcEngine::price(
        100.0,
        0.08,
        5.0,
        2,
        &config_low_cash,
        &config_low_cash_run,
        0.04,
    )
    .expect("ok");
    let pik_low = MertonMcEngine::price(
        100.0,
        0.08,
        5.0,
        2,
        &config_low_pik,
        &config_low_pik_run,
        0.04,
    )
    .expect("ok");
    let cash_high = MertonMcEngine::price(
        100.0,
        0.08,
        5.0,
        2,
        &config_high_cash,
        &config_high_cash_run,
        0.04,
    )
    .expect("ok");
    let pik_high = MertonMcEngine::price(
        100.0,
        0.08,
        5.0,
        2,
        &config_high_pik,
        &config_high_pik_run,
        0.04,
    )
    .expect("ok");

    // Barrier first-passage distribution integrated over 60 monthly
    // default buckets. Recovery is 40% of principal at that date, including
    // prior capitalization. Tolerances are four plain Monte Carlo SEs.
    for (actual, expected, tolerance) in [
        (cash_low.clean_price_pct, 116.90632057070742, 0.40),
        (pik_low.clean_price_pct, 120.05894210003959, 0.53),
        (cash_high.clean_price_pct, 83.50071181777798, 1.91),
        (pik_high.clean_price_pct, 80.71367981770317, 2.23),
    ] {
        assert!(
            (actual - expected).abs() < tolerance,
            "{actual} vs {expected}"
        );
    }
    assert!(pik_low.clean_price_pct > cash_low.clean_price_pct);
    assert!(pik_high.clean_price_pct < cash_high.clean_price_pct);
}

#[test]
fn zero_pik_coupon_matches_zero_coupon_bond() {
    // A full-PIK bond with 0% coupon should behave identically to a
    // cash bond with 0% coupon, because there is nothing to accrete.
    let merton = base_merton();
    let config = MertonMcConfig::new(merton, 0.40).expect("0.40 recovery should be valid");
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };

    let cash_zero = MertonMcEngine::price(100.0, 0.0, 5.0, 2, &config, &config_run, 0.04)
        .expect("cash zero ok");
    let config_pik = MertonMcConfig::new(base_merton(), 0.40)
        .expect("0.40 recovery should be valid")
        .pik_schedule(PikSchedule::Uniform(PikMode::Pik));
    let config_pik_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };
    let pik_zero = MertonMcEngine::price(100.0, 0.0, 5.0, 2, &config_pik, &config_pik_run, 0.04)
        .expect("pik zero ok");

    // Prices should be identical (same seed, same zero coupon -> same paths)
    let price_diff = (cash_zero.clean_price_pct - pik_zero.clean_price_pct).abs();
    assert!(
        price_diff < 1e-6,
        "Zero-coupon PIK and cash should match: cash={}, pik={}, diff={}",
        cash_zero.clean_price_pct,
        pik_zero.clean_price_pct,
        price_diff,
    );

    // `average_pik_fraction` records coupon-period elections, not cash amounts:
    // the full-PIK schedule elects PIK in every period even though the coupon is zero.
    assert!(
        (pik_zero.average_pik_fraction - 1.0).abs() < 1e-10,
        "Full-PIK schedule should elect PIK in every period"
    );
    assert!(
        cash_zero.average_pik_fraction.abs() < 1e-10,
        "Cash schedule should never elect PIK"
    );
}

#[test]
fn antithetic_and_plain_prices_are_consistent() {
    // Match 10,000 plain paths with 5,000 antithetic pairs.
    let config = MertonMcConfig::new(base_merton(), 0.40).expect("0.40 recovery should be valid");
    let config_no_anti_run = MertonMcRun {
        capture: None,
        num_paths: 10_000,
        seed: 42,
        antithetic: false,
    };
    let config_anti_run = MertonMcRun {
        num_paths: 5000,
        antithetic: true,
        ..config_no_anti_run
    };

    let r_no = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_no_anti_run, 0.04)
        .expect("plain price");
    let r_anti = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_anti_run, 0.04)
        .expect("antithetic price");

    // Both should produce reasonable prices
    assert!(
        r_no.clean_price_pct > 50.0 && r_no.clean_price_pct < 150.0,
        "Non-antithetic price unreasonable: {}",
        r_no.clean_price_pct
    );
    // Discounting an 8% semiannual coupon at a continuous 4% gives
    // a risk-free price near 118. Allow for Monte Carlo noise.
    assert!(
        r_anti.clean_price_pct > 50.0 && r_anti.clean_price_pct < 120.0,
        "Antithetic price unreasonable: {}",
        r_anti.clean_price_pct
    );

    // Both methods should produce similar prices (within MC noise)
    let price_diff = (r_no.clean_price_pct - r_anti.clean_price_pct).abs();
    assert!(
        price_diff < 3.0,
        "Antithetic and non-antithetic prices should be close: no_anti={}, anti={}, diff={}",
        r_no.clean_price_pct,
        r_anti.clean_price_pct,
        price_diff,
    );
}

#[test]
fn default_rate_increases_with_leverage() {
    // Higher leverage (lower asset value relative to debt barrier)
    // should produce higher default rates.
    let merton_low_leverage = merton_with_asset_value(300.0); // V/B = 3.0
    let merton_high_leverage = merton_with_asset_value(120.0); // V/B = 1.2

    let config_low =
        MertonMcConfig::new(merton_low_leverage, 0.40).expect("0.40 recovery should be valid");
    let config_high =
        MertonMcConfig::new(merton_high_leverage, 0.40).expect("0.40 recovery should be valid");
    let run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };

    let result_low =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config_low, &run, 0.04).expect("low ok");
    let result_high =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config_high, &run, 0.04).expect("high ok");

    assert!(
        result_high.path_statistics.default_rate > result_low.path_statistics.default_rate,
        "Higher leverage default rate ({}) should exceed lower leverage ({})",
        result_high.path_statistics.default_rate,
        result_low.path_statistics.default_rate,
    );

    let loss_low = result_low
        .expected_loss
        .expect("low-leverage expected loss");
    let loss_high = result_high
        .expected_loss
        .expect("high-leverage expected loss");
    assert!(
        loss_high > loss_low,
        "Higher leverage expected loss ({loss_high}) should exceed lower leverage ({loss_low})"
    );

    assert!(
        result_high.clean_price_pct < result_low.clean_price_pct,
        "Higher leverage price ({}) should be below lower leverage ({})",
        result_high.clean_price_pct,
        result_low.clean_price_pct,
    );
}

#[test]
fn pik_accrual_increases_terminal_notional() {
    // Full PIK bonds should have higher average terminal notional
    // than cash bonds, because coupons accrete to the notional.
    let merton = base_merton();
    let config = MertonMcConfig::new(merton, 0.40).expect("0.40 recovery should be valid");
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };

    let cash =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config, &config_run, 0.04).expect("cash ok");
    let config_pik = config.pik_schedule(PikSchedule::Uniform(PikMode::Pik));
    let pik = MertonMcEngine::price(100.0, 0.08, 5.0, 2, &config_pik, &config_run, 0.04)
        .expect("PIK price");

    assert!(
        pik.path_statistics.avg_terminal_notional > cash.path_statistics.avg_terminal_notional,
        "PIK terminal notional ({}) should exceed cash ({})",
        pik.path_statistics.avg_terminal_notional,
        cash.path_statistics.avg_terminal_notional,
    );

    // Cash bond terminal notional should be approximately par (100)
    // (no accrual, so surviving paths all have notional = 100)
    assert!(
        (cash.path_statistics.avg_terminal_notional - 100.0).abs() < 1.0,
        "Cash terminal notional should be ~100, got {}",
        cash.path_statistics.avg_terminal_notional,
    );

    // PIK bond with 8% coupon over 5 years semi-annual should have
    // terminal notional > 100 due to accrual
    assert!(
        pik.path_statistics.avg_terminal_notional > 100.0,
        "PIK terminal notional should exceed par, got {}",
        pik.path_statistics.avg_terminal_notional,
    );

    // PIK fraction for the full PIK bond should be 1.0
    assert!(
        (pik.average_pik_fraction - 1.0).abs() < 1e-10,
        "Full PIK bond should have PIK fraction = 1.0, got {}",
        pik.average_pik_fraction,
    );

    let with_credit_models = config_pik
        .endogenous_hazard(EndogenousHazardSpec::power_law(0.06, 0.5, 2.5).expect("valid hazard"))
        .dynamic_recovery(
            DynamicRecoverySpec::floored_inverse(0.40, 100.0, 0.10).expect("valid recovery"),
        );
    let adjusted =
        MertonMcEngine::price(100.0, 0.08, 5.0, 2, &with_credit_models, &config_run, 0.04)
            .expect("PIK price with endogenous hazard and dynamic recovery");
    let plain_price = pik.clean_price_pct;
    let adjusted_price = adjusted.clean_price_pct;
    assert!(
        plain_price > 0.0 && plain_price < 200.0,
        "Unexpected PIK price {plain_price}"
    );
    assert!(
        adjusted_price > 0.0 && adjusted_price < 200.0,
        "Unexpected adjusted PIK price {adjusted_price}"
    );
    assert!(
        (plain_price - adjusted_price).abs() < 15.0,
        "Adjustment should stay below 15 points of par, got {plain_price} and {adjusted_price}"
    );
}

#[test]
fn longer_maturity_increases_expected_loss() {
    // For a risky firm, longer maturity means more time to default,
    // so expected loss should increase.
    let merton = merton_with_asset_value(150.0); // moderate leverage

    let config = MertonMcConfig::new(merton, 0.40).expect("0.40 recovery should be valid");
    let config_run = MertonMcRun {
        capture: None,
        num_paths: 5000,
        seed: 42,
        antithetic: true,
    };

    let result_2y =
        MertonMcEngine::price(100.0, 0.08, 2.0, 2, &config, &config_run, 0.04).expect("2y ok");
    let result_10y =
        MertonMcEngine::price(100.0, 0.08, 10.0, 2, &config, &config_run, 0.04).expect("10y ok");

    assert!(
        result_10y.path_statistics.default_rate > result_2y.path_statistics.default_rate,
        "10Y default rate ({}) should exceed 2Y ({})",
        result_10y.path_statistics.default_rate,
        result_2y.path_statistics.default_rate,
    );

    assert!(
        result_10y.expected_loss.expect("deterministic benchmark")
            > result_2y.expected_loss.expect("deterministic benchmark"),
        "10Y expected loss ({}) should exceed 2Y ({})",
        result_10y.expected_loss.expect("deterministic benchmark"),
        result_2y.expected_loss.expect("deterministic benchmark"),
    );
}
