//! FRA theta metric tests.
//!
//! Theta measures the time decay of the FRA value - how much the
//! PV changes as one day passes with all else held constant.

use crate::fra::common::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_test_support::assertions::assert_finite;
use time::macros::date;

#[test]
fn test_theta_at_market_fra_near_zero() {
    // At-market FRA should have near-zero theta (no value, no decay)
    let market = standard_market();
    let fra = TestFraBuilder::new().fixed_rate(0.05).build();

    let result = fra
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let theta = *result.get_measures().get("theta").unwrap();

    approx_eq(
        theta.abs(),
        0.0,
        10.0,
        "At-market FRA theta should be near zero",
    );
}

#[test]
fn test_theta_scales_with_notional() {
    let market = standard_market();

    let fra_1m = TestFraBuilder::new()
        .notional(1_000_000.0, Currency::USD)
        .fixed_rate(0.06)
        .build();

    let fra_10m = TestFraBuilder::new()
        .notional(10_000_000.0, Currency::USD)
        .fixed_rate(0.06)
        .build();

    let result_1m = fra_1m
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let theta_1m = *result_1m.get_measures().get("theta").unwrap();
    // Offline 48-digit Decimal, fixed 6% against 5% simple ACT/360,
    // 91-day period settled in advance, 5% continuously compounded
    // discounting at 91 and 90 days. USD within repricing roundoff.
    approx_eq(theta_1m, 0.342_367_832_452_570_7, 1e-8, "USD 1m theta");

    let result_10m = fra_10m
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let theta_10m = *result_10m.get_measures().get("theta").unwrap();

    approx_eq(theta_10m, 3.423_678_324_525_706_5, 1e-8, "USD 10m theta");
}

#[test]
fn test_theta_short_period() {
    let market = standard_market();

    let start = date!(2024 - 02 - 01);
    let end = date!(2024 - 03 - 01);
    let fra = TestFraBuilder::new()
        .dates(start, start, end)
        .fixed_rate(0.06)
        .build();

    let result = fra
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let theta = *result.get_measures().get("theta").unwrap();

    assert_finite(theta, "Short period theta should be finite");
}

#[test]
fn test_theta_long_period() {
    let market = standard_market();

    let start = date!(2024 - 07 - 01);
    let end = date!(2025 - 01 - 01);
    let fra = TestFraBuilder::new()
        .dates(start, start, end)
        .fixed_rate(0.06)
        .build();

    let result = fra
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let theta = *result.get_measures().get("theta").unwrap();

    assert_finite(theta, "Long period theta should be finite");
}

#[test]
fn test_theta_with_other_metrics() {
    let market = standard_market();
    let fra = TestFraBuilder::new().fixed_rate(0.06).build();

    let result = fra
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Theta, MetricId::Dv01, MetricId::ParRate],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    assert!(result.get_measures().contains_key("theta"));
    assert!(result.get_measures().contains_key("dv01"));
    assert!(result.get_measures().contains_key("par_rate"));
}
