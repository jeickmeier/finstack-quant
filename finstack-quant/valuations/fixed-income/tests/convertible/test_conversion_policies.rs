//! Conversion policy tests for convertible bonds.
//!
//! Tests different conversion policies and their impact on valuation:
//! - Voluntary conversion
//! - Mandatory conversion on specific date
//! - Conversion windows
//! - Event-triggered conversion
//! - Policy impact on pricing
//!
//! Independent USD values use NumPy CRR rollback on 200 steps with
//! calendar-mapped conversion dates, ACT/365F coupons and 25% volatility.

use super::fixtures::*;
use finstack_quant_core::dates::Date;
use finstack_quant_valuations_fixed_income::convertible::price_convertible_bond;
use finstack_quant_valuations_fixed_income::{ConversionEvent, ConversionPolicy, PriceTrigger};
use time::Month;

#[test]
fn test_window_conversion_policy() {
    let window_start = Date::from_calendar_date(2027, Month::January, 1).unwrap();
    let window_end = Date::from_calendar_date(2029, Month::January, 1).unwrap();

    let bond = create_convertible_with_policy(ConversionPolicy::Window {
        start: window_start,
        end: window_end,
    });
    let market = create_market_context();

    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
    assert!(
        (price.amount() - 1637.6783848624864).abs() < 1e-8,
        "{price:?}"
    );
}

#[test]
fn test_window_vs_voluntary_pricing() {
    let bond_voluntary = create_convertible_with_policy(ConversionPolicy::Voluntary);

    let market = create_market_context();

    let price_voluntary =
        price_convertible_bond(&bond_voluntary, &market, dates::base_date()).unwrap();

    let window_price = |start, end| {
        let bond = create_convertible_with_policy(ConversionPolicy::Window { start, end });
        price_convertible_bond(&bond, &market, dates::base_date()).expect("window conversion")
    };
    let price_window = window_price(
        Date::from_calendar_date(2027, Month::January, 1).unwrap(),
        Date::from_calendar_date(2029, Month::January, 1).unwrap(),
    );

    assert!(
        (price_voluntary.amount() - 1664.7215143197268).abs() < 1e-8,
        "{price_voluntary:?}"
    );
    assert!(
        (price_window.amount() - 1637.6783848624864).abs() < 1e-8,
        "{price_window:?}"
    );
    let narrow = window_price(
        Date::from_calendar_date(2027, Month::June, 1).unwrap(),
        Date::from_calendar_date(2027, Month::July, 1).unwrap(),
    );
    assert!(
        (narrow.amount() - 1589.6892612709694).abs() < 1e-8,
        "{narrow:?}"
    );
}

#[test]
fn test_mandatory_conversion_at_maturity() {
    let maturity = finstack_quant_valuations_test_support::date::date(2030, 1, 1);
    let bond = create_convertible_with_policy(ConversionPolicy::MandatoryOn(maturity));
    let market = create_market_context();

    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
    assert!(
        (price.amount() - 1589.4840022779513).abs() < 1e-8,
        "{price:?}"
    );
}

#[test]
fn test_early_conversion_window() {
    // Early window (first 2 years)
    let window_start = dates::issue();
    let window_end = Date::from_calendar_date(2027, Month::January, 1).unwrap();

    let bond = create_convertible_with_policy(ConversionPolicy::Window {
        start: window_start,
        end: window_end,
    });
    let market = create_market_context();

    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
    assert!(
        (price.amount() - 1572.087629342681).abs() < 1e-8,
        "{price:?}"
    );
}

#[test]
fn test_late_conversion_window() {
    // Late window (last 2 years)
    let window_start = Date::from_calendar_date(2028, Month::January, 1).unwrap();
    let window_end = finstack_quant_valuations_test_support::date::date(2030, 1, 1);

    let bond = create_convertible_with_policy(ConversionPolicy::Window {
        start: window_start,
        end: window_end,
    });
    let market = create_market_context();

    let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
    assert!(
        (price.amount() - 1664.2872066456366).abs() < 1e-8,
        "{price:?}"
    );
}

#[test]
fn test_conversion_policy_with_itm_bond() {
    let market = create_market_context(); // ITM scenario

    for (policy, expected) in [
        (ConversionPolicy::Voluntary, 1664.7215143197268),
        (
            ConversionPolicy::MandatoryOn(dates::mid_date()),
            1546.7592163550685,
        ),
        (
            ConversionPolicy::Window {
                start: dates::issue(),
                end: finstack_quant_valuations_test_support::date::date(2030, 1, 1),
            },
            1664.7215143197268,
        ),
    ] {
        let bond = create_convertible_with_policy(policy);
        let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
        assert!(
            (price.amount() - expected).abs() < 1e-8,
            "{:?}: {price:?}",
            bond.conversion.policy
        );
    }
}

#[test]
fn test_conversion_policy_with_otm_bond() {
    let market = create_market_context_with_params(
        market_params::SPOT_LOW,
        market_params::VOL_STANDARD,
        market_params::DIV_YIELD,
    );

    for (policy, expected) in [
        (ConversionPolicy::Voluntary, 1123.0841900606677),
        (
            ConversionPolicy::Window {
                start: dates::issue(),
                end: finstack_quant_valuations_test_support::date::date(2030, 1, 1),
            },
            1123.0841900606677,
        ),
        (
            ConversionPolicy::MandatoryOn(dates::mid_date()),
            595.5558525774793,
        ),
    ] {
        let bond = create_convertible_with_policy(policy);
        let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
        assert!(
            (price.amount() - expected).abs() < 1e-8,
            "{:?}: {price:?}",
            bond.conversion.policy
        );
    }
}

#[test]
fn test_all_conversion_policies_price_successfully() {
    let market = create_market_context();

    let policies = vec![
        ConversionPolicy::Voluntary,
        ConversionPolicy::MandatoryOn(dates::mid_date()),
        ConversionPolicy::Window {
            start: dates::issue(),
            end: finstack_quant_valuations_test_support::date::date(2030, 1, 1),
        },
        ConversionPolicy::UponEvent(ConversionEvent::QualifiedIpo),
        ConversionPolicy::UponEvent(ConversionEvent::ChangeOfControl),
        ConversionPolicy::UponEvent(ConversionEvent::PriceTrigger(PriceTrigger {
            threshold_pct: 120.0,
            observation_days: 20,
            required_days_above: 20,
        })),
    ];

    for policy in policies {
        let bond = create_convertible_with_policy(policy);
        let result = price_convertible_bond(&bond, &market, dates::base_date());

        assert!(
            result.is_ok(),
            "pricing failed for {:?} with {result:?}",
            bond.conversion.policy
        );
        let price = result.unwrap();
        assert!(
            price.amount() > 0.0 && price.amount().is_finite(),
            "expected a positive finite price for {:?}, got {price:?}",
            bond.conversion.policy
        );
    }
}
