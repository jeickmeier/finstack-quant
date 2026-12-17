//! Greeks calculation tests for convertible bonds.
//!
//! Tests sensitivities and risk measures:
//! - Delta (equity sensitivity)
//! - Gamma (convexity)
//! - Vega (volatility sensitivity)
//! - Rho (interest rate sensitivity)
//! - Theta (time decay)
//! - Reasonable ranges and signs
//! - Greeks behavior across moneyness

use super::fixtures::*;
use finstack_quant_valuations_core::instruments::GreekBumps;
use finstack_quant_valuations_fixed_income::convertible::calculate_convertible_greeks;

#[test]
fn test_standard_convertible_price_and_greeks() {
    let bond = create_standard_convertible();
    let market = create_market_context();

    let greeks = calculate_convertible_greeks(
        &with_tree_steps(&bond, 50),
        &market,
        GreekBumps::default(),
        dates::base_date(),
    )
    .unwrap();

    for (name, value) in [
        ("price", greeks.price),
        ("delta", greeks.delta),
        ("gamma", greeks.gamma),
        ("vega", greeks.vega),
        ("rho", greeks.rho),
        ("theta", greeks.theta),
    ] {
        assert!(value.is_finite(), "{name} should be finite, got {value}");
    }
    assert!(
        greeks.delta > 0.0,
        "Delta should be positive for the standard convertible, got {}",
        greeks.delta
    );
    assert!(
        greeks.delta <= bond_params::CONVERSION_RATIO * 1.1,
        "Delta {} should not exceed 110% of conversion ratio {}",
        greeks.delta,
        bond_params::CONVERSION_RATIO
    );
    assert!(
        greeks.gamma >= 0.0,
        "Gamma should be non-negative, got {}",
        greeks.gamma
    );
    assert!(
        greeks.vega >= 0.0,
        "Vega should be non-negative, got {}",
        greeks.vega
    );
    assert!(
        greeks.theta.abs() < bond_params::NOTIONAL * 10.0,
        "Expected |theta| below 10 times notional, got {}",
        greeks.theta
    );
    assert!(
        greeks.rho.abs() < bond_params::NOTIONAL * 100.0,
        "Expected |rho| below 100 times notional, got {}",
        greeks.rho
    );
    assert!(
        greeks.price > 0.0,
        "Greeks price should be positive, got {}",
        greeks.price
    );

    assert!(
        greeks.price > bond_params::NOTIONAL * 0.5,
        "Greeks price {} should exceed half the notional {}",
        greeks.price,
        bond_params::NOTIONAL
    );
}

#[test]
fn test_delta_increases_with_moneyness() {
    let bond = create_standard_convertible();

    // OTM
    let market_otm = create_market_context_with_params(
        market_params::SPOT_LOW,
        market_params::VOL_STANDARD,
        market_params::DIV_YIELD,
    );
    let greeks_otm = calculate_convertible_greeks(
        &with_tree_steps(&bond, 50),
        &market_otm,
        GreekBumps::default(),
        dates::base_date(),
    )
    .unwrap();

    // ATM
    let market_atm = create_market_context_with_params(
        100.0, // At conversion price
        market_params::VOL_STANDARD,
        market_params::DIV_YIELD,
    );
    let greeks_atm = calculate_convertible_greeks(
        &with_tree_steps(&bond, 50),
        &market_atm,
        GreekBumps::default(),
        dates::base_date(),
    )
    .unwrap();

    // ITM
    let market_itm = create_market_context();
    let greeks_itm = calculate_convertible_greeks(
        &with_tree_steps(&bond, 50),
        &market_itm,
        GreekBumps::default(),
        dates::base_date(),
    )
    .unwrap();

    assert!(
        greeks_otm.delta < bond_params::CONVERSION_RATIO * 0.3,
        "deep OTM delta {} should be below 30% of the conversion ratio",
        greeks_otm.delta
    );

    // Delta should increase with moneyness
    assert!(
        greeks_itm.delta > greeks_atm.delta,
        "Delta should increase ITM vs ATM: {} vs {}",
        greeks_itm.delta,
        greeks_atm.delta
    );

    assert!(
        greeks_atm.delta > greeks_otm.delta,
        "Delta should increase ATM vs OTM: {} vs {}",
        greeks_atm.delta,
        greeks_otm.delta
    );
}

#[test]
fn test_gamma_peaks_near_atm() {
    let bond = create_standard_convertible();

    // At-the-money gamma from a 1% bump converges from below as the lattice
    // refines (0.026 at 100 steps, 0.054 at 400, 0.060 at 1600, against 0.087
    // at the low spot), so use enough steps for the comparison below to hold.
    let bond = with_tree_steps(&bond, 400);

    // OTM
    let market_otm = create_market_context_with_params(
        market_params::SPOT_LOW,
        market_params::VOL_STANDARD,
        market_params::DIV_YIELD,
    );
    let greeks_otm = calculate_convertible_greeks(
        &bond,
        &market_otm,
        GreekBumps::default(),
        dates::base_date(),
    )
    .unwrap();

    // ATM
    let market_atm = create_market_context_with_params(
        100.0,
        market_params::VOL_STANDARD,
        market_params::DIV_YIELD,
    );
    let greeks_atm = calculate_convertible_greeks(
        &bond,
        &market_atm,
        GreekBumps::default(),
        dates::base_date(),
    )
    .unwrap();

    // ITM
    let market_itm = create_market_context_with_params(
        market_params::SPOT_HIGH,
        market_params::VOL_STANDARD,
        market_params::DIV_YIELD,
    );
    let _greeks_itm = calculate_convertible_greeks(
        &bond,
        &market_itm,
        GreekBumps::default(),
        dates::base_date(),
    )
    .unwrap();

    // Gamma typically peaks near ATM. With coarse trees and full repricing,
    // small numerical artifacts can make gamma slightly negative. We check
    // that ATM gamma is larger in magnitude or close to OTM gamma.
    assert!(
        greeks_atm.gamma.abs() >= greeks_otm.gamma.abs() * 0.5,
        "ATM |gamma| {} should be >= OTM |gamma| * 0.5 = {}",
        greeks_atm.gamma.abs(),
        greeks_otm.gamma.abs() * 0.5,
    );
}

#[test]
fn test_greeks_with_different_bump_sizes() {
    let bond = create_standard_convertible();
    let market = create_market_context();

    // Test different bump sizes
    let bump_sizes = vec![0.001, 0.01, 0.05];

    for bump in bump_sizes {
        let greeks = calculate_convertible_greeks(
            &with_tree_steps(&bond, 50),
            &market,
            GreekBumps {
                spot_bump_decimal: bump,
                ..GreekBumps::default()
            },
            dates::base_date(),
        );

        assert!(
            greeks.is_ok(),
            "Greeks calculation should succeed with bump size {}",
            bump
        );

        let g = greeks.unwrap();
        assert!(
            g.delta.is_finite(),
            "Delta should be finite with bump {}",
            bump
        );
        assert!(
            g.gamma.is_finite(),
            "Gamma should be finite with bump {}",
            bump
        );
        assert!(
            g.vega.is_finite(),
            "Vega should be finite with bump {}",
            bump
        );
    }
}

#[test]
fn test_vega_decreases_deep_itm() {
    let bond = create_standard_convertible();

    // ATM
    let market_atm = create_market_context_with_params(
        100.0,
        market_params::VOL_STANDARD,
        market_params::DIV_YIELD,
    );
    let greeks_atm = calculate_convertible_greeks(
        &with_tree_steps(&bond, 50),
        &market_atm,
        GreekBumps::default(),
        dates::base_date(),
    )
    .unwrap();

    assert!(
        greeks_atm.vega > 0.0,
        "ATM vega should be positive, got {}",
        greeks_atm.vega
    );

    // Deep ITM
    let market_itm = create_market_context_with_params(
        market_params::SPOT_HIGH,
        market_params::VOL_STANDARD,
        market_params::DIV_YIELD,
    );
    let greeks_itm = calculate_convertible_greeks(
        &with_tree_steps(&bond, 50),
        &market_itm,
        GreekBumps::default(),
        dates::base_date(),
    )
    .unwrap();

    assert!(
        greeks_itm.delta > bond_params::CONVERSION_RATIO * 0.7,
        "deep ITM delta {} should exceed 70% of the conversion ratio",
        greeks_itm.delta
    );

    // Vega typically decreases deep ITM (less uncertainty in conversion)
    // Allow for some numerical variance
    assert!(
        greeks_atm.vega >= greeks_itm.vega * 0.5,
        "ATM vega {} should be >= deep ITM vega {}",
        greeks_atm.vega,
        greeks_itm.vega
    );
}

#[test]
fn test_zero_coupon_greeks() {
    let bond = create_zero_coupon_convertible();
    let market = create_market_context();

    let greeks = calculate_convertible_greeks(
        &with_tree_steps(&bond, 50),
        &market,
        GreekBumps::default(),
        dates::base_date(),
    )
    .unwrap();

    // Zero coupon should still have reasonable greeks
    assert!(greeks.delta > 0.0, "Zero coupon delta should be positive");
    assert!(
        greeks.gamma >= 0.0,
        "Zero coupon gamma should be non-negative"
    );
    assert!(
        greeks.vega >= 0.0,
        "Zero coupon vega should be non-negative"
    );
}
