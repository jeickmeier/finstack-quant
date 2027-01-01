//! Edge case and error handling tests for FX swaps.
//!
//! Tests boundary conditions, error handling, and unusual scenarios
//! to ensure robustness and proper validation.

use super::fixtures::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fx::fx_swap::FxSwap;
use time::Month;

#[test]
fn test_zero_notional() {
    let dates = TestDates::standard();
    let result = FxSwap::builder()
        .id("ZERO_NOTIONAL".to_string().into())
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .near_date(dates.near_date)
        .far_date(dates.far_date_1y)
        .notional(Money::new(0.0, Currency::EUR).expect("valid money fixture"))
        .domestic_discount_curve_id("USD-OIS".into())
        .foreign_discount_curve_id("EUR-OIS".into())
        .near_rate(1.10)
        .far_rate(1.12)
        .build();

    assert!(result.is_err(), "zero notional must be rejected");
}

#[test]
fn test_same_near_far_dates() {
    // FX-DELIVERY-CIP #1: FX swaps require near_date < far_date.
    let dates = TestDates::standard();
    let err = FxSwap::builder()
        .id("SAME_DATES".to_string().into())
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .near_date(dates.near_date)
        .far_date(dates.near_date)
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .domestic_discount_curve_id("USD-OIS".into())
        .foreign_discount_curve_id("EUR-OIS".into())
        .near_rate(1.10)
        .far_rate(1.12)
        .build()
        .expect_err("builder must reject near_date == far_date");
    assert!(
        err.to_string().contains("near_date") && err.to_string().contains("far_date"),
        "Error should mention date ordering: {}",
        err
    );
}

#[test]
fn test_far_before_near() {
    let dates = TestDates::standard();

    let err = FxSwap::builder()
        .id("INVERTED_DATES".to_string().into())
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .near_date(dates.far_date_1y)
        .far_date(dates.near_date)
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .domestic_discount_curve_id("USD-OIS".into())
        .foreign_discount_curve_id("EUR-OIS".into())
        .near_rate(1.10)
        .far_rate(1.12)
        .build()
        .expect_err("builder should reject inverted dates");
    assert!(
        err.to_string().contains("near_date") && err.to_string().contains("far_date"),
        "Error should mention date ordering: {}",
        err
    );
}

#[test]
fn test_missing_fx_matrix() {
    // Test swap valuation when FX matrix is not provided
    let dates = TestDates::standard();

    // Create market without FX matrix
    let as_of = dates.as_of;
    let usd_curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (10.0, 0.9)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

    let eur_curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (10.0, 0.95)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(usd_curve)
        .expect("insert market curve")
        .insert(eur_curve)
        .expect("insert market curve");
    // No FX matrix!

    let swap = create_standard_fx_swap(
        "NO_FX_MATRIX",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
    );

    // Should return error when FX matrix is missing
    let result = swap.value(&market, dates.as_of);
    assert!(result.is_err(), "Should error without FX matrix");
}

#[test]
fn test_missing_fx_matrix_with_contract_rates() {
    // Contract rates are cashflow terms, not substitutes for model FX spot.
    let dates = TestDates::standard();

    // Create market without FX matrix
    let as_of = dates.as_of;
    let usd_curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (10.0, 0.9)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

    let eur_curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (10.0, 0.95)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(usd_curve)
        .expect("insert market curve")
        .insert(eur_curve)
        .expect("insert market curve");

    let swap = create_fx_swap_with_rates(
        "NO_FX_WITH_RATES",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
        1.10,
        1.15,
    );

    let result = swap.value(&market, dates.as_of);
    assert!(
        result.is_err(),
        "Should require FX matrix even when contract rates are provided"
    );
    let err = result.expect_err("expected missing FX matrix validation");
    assert!(err.to_string().contains("requires FxMatrix"));
}

#[test]
fn test_missing_discount_curve() {
    // Test swap valuation when discount curve is missing
    let dates = TestDates::standard();
    let market = finstack_quant_core::market_data::context::MarketContext::new(); // Empty market

    let swap = create_standard_fx_swap("NO_CURVE", dates.near_date, dates.far_date_1y, 1_000_000.0);

    // Should return error when curves are missing
    let result = swap.value(&market, dates.as_of);
    assert!(result.is_err(), "Should error when discount curves missing");
}

#[test]
fn test_currency_mismatch_notional() {
    // Test swap with notional currency not matching base currency
    let dates = TestDates::standard();

    let err = FxSwap::builder()
        .id("CURRENCY_MISMATCH".to_string().into())
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .near_date(dates.near_date)
        .far_date(dates.far_date_1y)
        .notional(Money::new(1_000_000.0, Currency::GBP).expect("valid money fixture")) // Wrong currency!
        .domestic_discount_curve_id("USD-OIS".into())
        .foreign_discount_curve_id("EUR-OIS".into())
        .near_rate(1.10)
        .far_rate(1.12)
        .build()
        .expect_err("builder should reject notional currency mismatch");

    assert!(
        err.to_string().contains("notional currency"),
        "Error should mention notional currency mismatch: {}",
        err
    );
}

#[test]
fn test_valuation_at_near_date() {
    // Test valuation when as_of equals near date
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_standard_fx_swap(
        "AT_NEAR_DATE",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
    );

    let pv = swap.value(&market, dates.near_date).unwrap();

    // Should produce valid PV at near date
    assert!(pv.amount().is_finite(), "PV at near date should be finite");
}

#[test]
fn test_valuation_at_far_date() {
    use finstack_quant_valuations_core::instruments::PaymentDisposition;

    // Ordinary clean-close excludes same-day far settlement; Pending retains it.
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_fx_swap_with_rates(
        "AT_FAR_DATE",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
        1.10,
        1.15,
    );

    let pv_clean = swap.value(&market, dates.far_date_1y).unwrap();
    assert_eq!(
        pv_clean.amount(),
        0.0,
        "ordinary clean-close must exclude same-day far-leg settlement"
    );

    let mut swap_pending = swap;
    swap_pending.far_payment_status = Some(PaymentDisposition::Pending);
    let pv_pending = swap_pending.value(&market, dates.far_date_1y).unwrap();
    approx_eq(
        pv_pending.amount(),
        50_000.0,
        1e-7,
        "pending far-leg settlement on due date",
    );
}

#[test]
fn test_valuation_after_maturity() {
    // Test valuation after far date (expired swap)
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_standard_fx_swap("EXPIRED", dates.near_date, dates.far_date_1y, 1_000_000.0);

    let as_of_after = Date::from_calendar_date(2026, Month::January, 1).unwrap();
    let pv = swap.value(&market, as_of_after).unwrap();

    assert_eq!(
        pv.amount(),
        0.0,
        "swap must be extinguished after far-leg settlement"
    );
}

#[test]
fn test_extreme_contract_rates() {
    // Test swap with extreme contract rates
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_fx_swap_with_rates(
        "EXTREME_RATES",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
        0.01,  // Very low near rate
        100.0, // Very high far rate
    );

    let pv = swap.value(&market, dates.as_of).unwrap();

    // Should handle extreme rates without overflow
    assert!(pv.amount().is_finite(), "Should handle extreme rates");
}

#[test]
fn test_negative_contract_rates() {
    let dates = TestDates::standard();

    let err = FxSwap::builder()
        .id("NEGATIVE_RATES".to_string().into())
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .near_date(dates.near_date)
        .far_date(dates.far_date_1y)
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .domestic_discount_curve_id("USD-OIS".into())
        .foreign_discount_curve_id("EUR-OIS".into())
        .near_rate(1.10)
        .far_rate(-0.05)
        .build()
        .expect_err("builder should reject negative FX rates");
    let err_msg = err.to_string();
    assert!(
        err_msg.contains("positive"),
        "Error should mention rate must be positive: {}",
        err_msg
    );
}

#[test]
fn test_builder_validation() {
    // Test that builder properly validates required fields
    // Attempt to build without required fields
    let result = FxSwap::builder()
        .id("INCOMPLETE".to_string().into())
        .base_currency(Currency::EUR)
        // Missing other required fields
        .build();

    assert!(result.is_err(), "Builder should validate required fields");
}

#[test]
fn test_metric_error_handling() {
    // Test that metrics handle missing data gracefully
    let dates = TestDates::standard();
    let market = finstack_quant_core::market_data::context::MarketContext::new(); // Empty market

    let swap = create_standard_fx_swap(
        "METRIC_ERROR",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
    );

    // Should return error when trying to calculate metrics without market data
    let result = swap.price_with_metrics(
        &market,
        dates.as_of,
        &[MetricId::custom("forward_points")],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    );

    assert!(result.is_err(), "Metrics should error without market data");
}
