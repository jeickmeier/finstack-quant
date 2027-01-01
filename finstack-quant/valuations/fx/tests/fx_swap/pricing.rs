//! Core pricing tests for FX swaps.
//!
//! Tests the fundamental valuation logic including:
//! - Basic PV calculation at inception and over time
//! - Contract rates vs. model-implied rates
//! - Fair value pricing
//! - Currency consistency

use super::fixtures::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_fx::fx_swap::FxSwap;

#[test]
fn test_basic_pv_at_inception() {
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_standard_fx_swap("BASIC_PV", dates.near_date, dates.far_date_1y, 1_000_000.0);

    let pv = swap.value(&market, dates.as_of).unwrap();

    // Standard booked swap (1.10 / 1.105) vs linear USD/EUR curves at 2 and 368 ACT/365F days.
    approx_eq(
        pv.amount(),
        -565.479_452_054_929,
        1e-7,
        "booked 1Y swap PV at inception",
    );
    assert_eq!(
        pv.currency(),
        Currency::USD,
        "PV should be in quote currency"
    );
}

#[test]
fn test_pv_with_contract_rates_fair() {
    // Test that when contract rates match model rates, PV is near zero
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    // Contract fixed from the one-year 0.995 EUR and 0.99 USD pillars.
    let spot = 1.1;
    let model_fwd = 1.105_555_555_555_555_6;
    let swap = create_fx_swap_with_rates(
        "FAIR_CONTRACT",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
        spot,
        model_fwd,
    );

    let pv = swap.value(&market, dates.as_of).unwrap();

    // With fair contract rates (approximated from curve shape), PV should be small
    // The approximation error causes some deviation from zero (~$15)
    // Market standard: < $100 on $1M notional (< 1bp)
    assert!(
        pv.amount().abs() < 100.0,
        "PV with fair contract rates should be near zero, got: {}",
        pv.amount()
    );
}

#[test]
fn test_pv_with_mispriced_far_rate() {
    // Test that mispriced contract rates produce non-zero PV
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_fx_swap_with_rates(
        "MISPRICED",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
        1.10, // spot
        1.25, // significantly off-market forward
    );

    let pv = swap.value(&market, dates.as_of).unwrap();

    // With mispriced far rate, should have material PV
    assert!(
        pv.amount().abs() > 1000.0,
        "PV with mispriced far rate should be material, got: {}",
        pv.amount()
    );
}

#[test]
fn test_pv_different_tenors() {
    // Test PV calculation for various swap tenors
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap_1m =
        create_standard_fx_swap("SWAP_1M", dates.near_date, dates.far_date_1m, 1_000_000.0);

    let swap_3m =
        create_standard_fx_swap("SWAP_3M", dates.near_date, dates.far_date_3m, 1_000_000.0);

    let swap_1y =
        create_standard_fx_swap("SWAP_1Y", dates.near_date, dates.far_date_1y, 1_000_000.0);

    let pv_1m = swap_1m.value(&market, dates.as_of).unwrap();
    let pv_3m = swap_3m.value(&market, dates.as_of).unwrap();
    let pv_1y = swap_1y.value(&market, dates.as_of).unwrap();

    // Offline PVs for fixed 1.10/1.105 EUR 1M swaps against the standard curves.
    approx_eq(pv_1m.amount(), 4_528.356_164_383_474, 1e-7, "1M swap PV");
    approx_eq(pv_3m.amount(), 3_616.027_397_260_257, 1e-7, "3M swap PV");
    approx_eq(pv_1y.amount(), -565.479_452_054_929, 1e-7, "1Y swap PV");
}

#[test]
fn test_pv_with_different_notionals() {
    // Test that PV scales linearly with notional
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap_1m = create_fx_swap_with_rates(
        "NOTIONAL_1M",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
        1.10,
        1.20,
    );

    let swap_2m = create_fx_swap_with_rates(
        "NOTIONAL_2M",
        dates.near_date,
        dates.far_date_1y,
        2_000_000.0,
        1.10,
        1.20,
    );

    let pv_1m = swap_1m.value(&market, dates.as_of).unwrap();
    let pv_2m = swap_2m.value(&market, dates.as_of).unwrap();

    // Four discounted cashflows in USD at 1.10 spot. Linear discounts
    // at 2 and 368 ACT/365F days, with the same fixed contract rates.
    approx_eq(pv_1m.amount(), 93_476.712_328_766_98, 1e-7, "EUR 1m");
    approx_eq(pv_2m.amount(), 186_953.424_657_533_96, 1e-7, "EUR 2m");
}

#[test]
fn test_pv_steep_curves() {
    // Test PV calculation with steep interest rate curves
    let dates = TestDates::standard();
    let market = setup_steep_curve_market(dates.as_of);

    let swap = create_standard_fx_swap(
        "STEEP_CURVES",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
    );

    let pv = swap.value(&market, dates.as_of).unwrap();

    // Should still produce a valid PV
    assert!(
        pv.amount().is_finite(),
        "PV with steep curves should be finite"
    );
}

#[test]
fn test_pv_inverted_curves() {
    // Test PV with inverted yield curves (negative term premium)
    let dates = TestDates::standard();
    let market = setup_inverted_curve_market(dates.as_of);

    let swap = create_standard_fx_swap("INVERTED", dates.near_date, dates.far_date_1y, 1_000_000.0);

    let pv = swap.value(&market, dates.as_of).unwrap();

    // Should handle inverted curves gracefully
    assert!(
        pv.amount().is_finite(),
        "PV with inverted curves should be finite"
    );
}

#[test]
fn test_pv_currency_consistency() {
    // Verify that PV is always returned in quote currency
    let dates = TestDates::standard();
    let market = setup_standard_market(dates.as_of);

    let swap = create_standard_fx_swap(
        "CURRENCY_CHECK",
        dates.near_date,
        dates.far_date_1y,
        1_000_000.0,
    );

    let pv = swap.value(&market, dates.as_of).unwrap();

    assert_eq!(
        pv.currency(),
        Currency::USD,
        "PV must be in quote currency (USD)"
    );
}

#[test]
fn test_builder_requires_both_near_and_far_rates() {
    // FX-DELIVERY-CIP #1: FX swaps are booked contracts; omitting near or far strike is rejected.
    let dates = TestDates::standard();

    let missing_far = FxSwap::builder()
        .id("NEAR_RATE_ONLY".to_string().into())
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .near_date(dates.near_date)
        .far_date(dates.far_date_1y)
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .domestic_discount_curve_id("USD-OIS".into())
        .foreign_discount_curve_id("EUR-OIS".into())
        .near_rate(1.10)
        .build();
    assert!(missing_far.is_err(), "omitting far_rate must be rejected");

    let missing_near = FxSwap::builder()
        .id("FAR_RATE_ONLY".to_string().into())
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .near_date(dates.near_date)
        .far_date(dates.far_date_1y)
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .domestic_discount_curve_id("USD-OIS".into())
        .foreign_discount_curve_id("EUR-OIS".into())
        .far_rate(1.20)
        .build();
    assert!(missing_near.is_err(), "omitting near_rate must be rejected");
}

/// CIP parity regression test.
///
/// Validates covered interest parity formula: F = S × (DF_for/DF_dom)
/// Derivation: F = S × (1 + r_dom × T) / (1 + r_for × T) = S × DF_for / DF_dom
/// When domestic rate > foreign rate, forward should be at premium (F > S).
///
/// Test case:
/// - r_dom = 5%, r_for = 0.5%, S = 1
/// - Expected: F > 1 (forward at premium)
/// - PV at model forward should be near zero
#[test]
fn test_cip_parity_forward_at_premium() {
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;

    let as_of = Date::from_calendar_date(2024, time::Month::January, 1).unwrap();
    let near_date = Date::from_calendar_date(2024, time::Month::January, 3).unwrap();
    let far_date_1m = Date::from_calendar_date(2024, time::Month::February, 3).unwrap();
    let far_date_2m = Date::from_calendar_date(2024, time::Month::March, 3).unwrap();

    // r_dom = 5% (USD), r_for = 0.5% (EUR)
    // For 5% over 1 year: DF ≈ 0.9512
    // For 0.5% over 1 year: DF ≈ 0.995
    let usd_curve = DiscountCurve::builder("USD-HIGH")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.9512)]) // ~5% rate
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let eur_curve = DiscountCurve::builder("EUR-LOW")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.995)]) // ~0.5% rate
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let fx_matrix = eurusd_matrix(1.0);

    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(usd_curve)
        .expect("insert market curve")
        .insert(eur_curve)
        .expect("insert market curve")
        .insert_fx(fx_matrix);

    // Create 1M and 2M swaps booked at offline CIP outright rates
    // F(t) = S * DF_for(t) / DF_dom(t) with S = 1.0, linear DFs at 2, 33, 62 ACT/365F days.
    let swap_1m = FxSwap::builder()
        .id("CIP_1M".to_string().into())
        .base_currency(Currency::EUR) // foreign
        .quote_currency(Currency::USD) // domestic
        .near_date(near_date)
        .far_date(far_date_1m)
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .domestic_discount_curve_id("USD-HIGH".into())
        .foreign_discount_curve_id("EUR-LOW".into())
        .near_rate(1.000_240_064_192_507)
        .far_rate(1.003_977_549_164_863)
        .build()
        .unwrap();

    let swap_2m = FxSwap::builder()
        .id("CIP_2M".to_string().into())
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .near_date(near_date)
        .far_date(far_date_2m)
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .domestic_discount_curve_id("USD-HIGH".into())
        .foreign_discount_curve_id("EUR-LOW".into())
        .near_rate(1.000_240_064_192_507)
        .far_rate(1.007_502_188_000_035)
        .build()
        .unwrap();

    // At fair CIP outright rates, PV is zero.
    let pv_1m = swap_1m.value(&market, as_of).unwrap();
    let pv_2m = swap_2m.value(&market, as_of).unwrap();

    approx_eq(pv_1m.amount(), 0.0, 1e-6, "1M CIP par swap PV");
    approx_eq(pv_2m.amount(), 0.0, 1e-6, "2M CIP par swap PV");

    // Test with explicit forward rates to verify direction
    // Model forward ≈ 1 × 0.995 / 0.9512 ≈ 1.046 at 1Y (approx 1.004 at 2M)
    // Test that underpriced forward (F < S = 1) produces negative PV
    let swap_underpriced = FxSwap::builder()
        .id("CIP_UNDERPRICED".to_string().into())
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .near_date(near_date)
        .far_date(far_date_2m)
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .domestic_discount_curve_id("USD-HIGH".into())
        .foreign_discount_curve_id("EUR-LOW".into())
        .near_rate(1.0)
        .far_rate(0.99) // Underpriced forward (< spot when it should be > spot)
        .build()
        .unwrap();

    let pv_underpriced = swap_underpriced.value(&market, as_of).unwrap();

    // Underpriced forward should produce material negative PV
    // because we contracted to receive EUR at far at 0.99 USD/EUR but model says > 1.0
    assert!(
        pv_underpriced.amount() < -1000.0,
        "Underpriced forward (0.99 vs model > 1.0) should have negative PV, got: {}",
        pv_underpriced.amount()
    );
}
