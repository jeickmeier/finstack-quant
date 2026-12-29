//! Basic pricing tests for convertible bonds.
//!
//! Tests fundamental valuation concepts:
//! - Parity calculation
//! - Conversion value
//! - Bond floor (debt component value)
//! - Basic present value calculation
//! - Conversion ratio vs conversion price equivalence

// Independent NumPy CRR references: 1,826 daily steps with coupons and
// 200 uniform steps without them. ACT/365F, 25% vol and 2% dividend yield.
use super::fixtures::*;
use finstack_quant_valuations_fixed_income::convertible::price_convertible_bond;

#[test]
fn test_itm_convertible_price_bounds() {
    let bond = create_standard_convertible();
    let market = create_market_context();
    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
    assert_eq!(
        price.currency(),
        finstack_quant_core::currency::Currency::USD
    );
    assert!(
        (price.amount() - 1664.7287406787502).abs() < 1e-8,
        "{price:?}"
    );
}

#[test]
fn test_conversion_ratio_vs_price_equivalence() {
    let bond_ratio = create_standard_convertible();
    let bond_price = create_convertible_with_conversion_price();
    let market = create_market_context();

    let price_ratio = price_convertible_bond(&bond_ratio, &market, dates::base_date()).unwrap();

    let price_price = price_convertible_bond(&bond_price, &market, dates::base_date()).unwrap();
    assert!(
        (price_ratio.amount() - 1664.7287406787502).abs() < 1e-8,
        "{price_ratio:?}"
    );
    assert!(
        (price_price.amount() - 1664.7287406787502).abs() < 1e-8,
        "{price_price:?}"
    );
}

#[test]
fn test_zero_coupon_convertible_pricing() {
    let bond = create_zero_coupon_convertible();
    let market = create_market_context();

    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();

    let coupon_bond = create_standard_convertible();
    let coupon_price = price_convertible_bond(&coupon_bond, &market, dates::base_date()).unwrap();
    assert!(
        (price.amount() - 1504.3583229733797).abs() < 1e-8,
        "{price:?}"
    );
    assert!(
        (coupon_price.amount() - 1664.7287406787502).abs() < 1e-8,
        "{coupon_price:?}"
    );
}

#[test]
fn test_deep_itm_convertible() {
    let bond = create_standard_convertible();
    let market = create_market_context_with_params(
        market_params::SPOT_HIGH,
        market_params::VOL_STANDARD,
        market_params::DIV_YIELD,
    );

    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
    assert!(
        (price.amount() - 2536.5378570827365).abs() < 1e-8,
        "{price:?}"
    );
}

#[test]
fn test_deep_otm_convertible() {
    let bond = create_standard_convertible();
    let market = create_market_context_with_params(
        market_params::SPOT_LOW,
        market_params::VOL_STANDARD,
        market_params::DIV_YIELD,
    );

    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
    assert!(
        (price.amount() - 1123.1064772158402).abs() < 1e-8,
        "{price:?}"
    );
}
