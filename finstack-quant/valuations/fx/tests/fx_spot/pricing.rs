//! FX Spot pricing tests.

use super::common::*;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::{
    currency::Currency, market_data::context::MarketContext, money::Money, types::InstrumentId,
};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_fx::fx_spot::FxSpot;

#[test]
fn test_npv_with_explicit_rate() {
    let fx = eurusd_with_notional(1_000_000.0, 1.20);
    let market = MarketContext::new();
    let pv = fx.value(&market, test_date()).unwrap();

    assert_eq!(pv.currency(), Currency::USD);
    approx_eq(pv.amount(), 1_200_000.0, EPSILON, "NPV with explicit rate");
}

#[test]
fn test_npv_with_default_notional() {
    let fx = FxSpot {
        quoted_spot: Some(1.18),
        ..sample_eurusd()
    };
    let market = MarketContext::new();
    let pv = fx.value(&market, test_date()).unwrap();

    assert_eq!(pv.currency(), Currency::USD);
    approx_eq(pv.amount(), 1.18, EPSILON, "NPV with default notional");
}

#[test]
fn test_npv_from_fx_matrix() {
    let fx = FxSpot {
        notional: Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"),
        ..sample_eurusd()
    };
    let market = market_with_fx_matrix();
    let pv = fx.value(&market, test_date()).unwrap();

    assert_eq!(pv.currency(), Currency::USD);
    approx_eq(
        pv.amount(),
        1_200_000.0,
        LARGE_EPSILON,
        "NPV from FX matrix",
    );
}

#[test]
fn test_npv_explicit_rate_overrides_matrix() {
    let fx = eurusd_with_notional(1_000_000.0, 1.25);
    let market = market_with_fx_matrix(); // Has EUR/USD = 1.20
    let pv = fx.value(&market, test_date()).unwrap();

    // Explicit rate should override matrix
    assert_eq!(pv.currency(), Currency::USD);
    approx_eq(
        pv.amount(),
        1_250_000.0,
        EPSILON,
        "Explicit rate overrides matrix",
    );
}

#[test]
fn test_npv_without_rate_or_matrix_fails() {
    let fx = FxSpot {
        notional: Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"),
        ..sample_eurusd()
    };
    let market = MarketContext::new(); // No FX matrix

    let result = fx.value(&market, test_date());
    assert!(result.is_err());
}

#[test]
fn test_value_method() {
    let fx = eurusd_with_notional(2_000_000.0, 1.22);
    let market = MarketContext::new();
    let value = fx.value(&market, test_date()).unwrap();

    assert_eq!(value.currency(), Currency::USD);
    approx_eq(value.amount(), 2_440_000.0, EPSILON, "Value method");
}

#[test]
fn test_gbpusd_pricing() {
    let fx = FxSpot {
        notional: Money::new(500_000.0, Currency::GBP).expect("valid money fixture"),
        ..sample_gbpusd()
    };
    let market = market_with_fx_matrix(); // Has GBP/USD = 1.40
    let pv = fx.value(&market, test_date()).unwrap();

    assert_eq!(pv.currency(), Currency::USD);
    approx_eq(pv.amount(), 700_000.0, LARGE_EPSILON, "GBP/USD pricing");
}

#[test]
fn test_usdjpy_pricing() {
    let fx = FxSpot {
        notional: Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        ..sample_usdjpy()
    };
    let market = market_with_fx_matrix(); // Has USD/JPY = 110.0
    let pv = fx.value(&market, test_date()).unwrap();

    assert_eq!(pv.currency(), Currency::JPY);
    approx_eq(pv.amount(), 11_000_000.0, LARGE_EPSILON, "USD/JPY pricing");
}

#[test]
fn test_zero_notional() {
    let fx = FxSpot {
        notional: Money::new(0.0, Currency::EUR).expect("valid money fixture"),
        quoted_spot: Some(1.20),
        ..sample_eurusd()
    };
    let market = MarketContext::new();
    let pv = fx.value(&market, test_date()).unwrap();

    approx_eq(pv.amount(), 0.0, EPSILON, "Zero notional");
}

#[test]
fn test_large_notional_pricing() {
    let fx = eurusd_with_notional(1_000_000_000.0, 1.18);
    let market = MarketContext::new();
    let pv = fx.value(&market, test_date()).unwrap();

    approx_eq(pv.amount(), 1_180_000_000.0, 1.0, "Large notional");
}

#[test]
fn test_very_small_rate() {
    let fx = eurusd_with_notional(1_000_000.0, 0.0001);
    let market = MarketContext::new();
    let pv = fx.value(&market, test_date()).unwrap();

    approx_eq(pv.amount(), 100.0, EPSILON, "Very small rate");
}

#[test]
fn test_very_large_rate() {
    let fx = eurusd_with_notional(1_000.0, 1000.0);
    let market = MarketContext::new();
    let pv = fx.value(&market, test_date()).unwrap();

    approx_eq(pv.amount(), 1_000_000.0, EPSILON, "Very large rate");
}

#[test]
fn test_pricing_consistency_across_dates() {
    let fx = eurusd_with_notional(1_000_000.0, 1.20);
    let market = MarketContext::new();

    let pv1 = fx.value(&market, d(2025, 1, 15)).unwrap();
    let pv2 = fx.value(&market, d(2025, 6, 15)).unwrap();
    let pv3 = fx.value(&market, d(2026, 1, 15)).unwrap();

    // With explicit rate, PV should be independent of date
    approx_eq(
        pv1.amount(),
        pv2.amount(),
        EPSILON,
        "PV consistency date1 vs date2",
    );
    approx_eq(
        pv1.amount(),
        pv3.amount(),
        EPSILON,
        "PV consistency date1 vs date3",
    );
}

#[test]
fn test_price_with_metrics_base_value() {
    // Test price_with_metrics returns correct structure
    let fx = eurusd_with_notional(1_000_000.0, 1.20);
    let market = MarketContext::new();

    let result = fx
        .price_with_metrics(
            &market,
            test_date(),
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    assert_eq!(result.instrument_id, "EURUSD");
    approx_eq(result.value.amount(), 1_200_000.0, EPSILON, "Base value");
}

#[test]
fn test_triangulated_rate() {
    // EUR/GBP should be EUR/USD / GBP/USD = 1.20 / 1.40
    let fx = FxSpot::builder()
        .id(InstrumentId::new("EURGBP"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::GBP)
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .settlement_days(2)
        .base_calendar_id("weekends_only".into())
        .quote_calendar_id("weekends_only".into())
        .build()
        .expect("valid FX spot");

    let market = market_with_fx_matrix();
    let pv = fx.value(&market, test_date()).unwrap();

    assert_eq!(pv.currency(), Currency::GBP);
    let expected = 1_000_000.0 * (1.20 / 1.40);
    approx_eq(pv.amount(), expected, LARGE_EPSILON, "Triangulated rate");
}

#[test]
fn test_inverse_pair() {
    // Test USD/EUR (inverse of EUR/USD)
    let fx = FxSpot::builder()
        .id(InstrumentId::new("USDEUR"))
        .base_currency(Currency::USD)
        .quote_currency(Currency::EUR)
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .settlement_days(2)
        .base_calendar_id("weekends_only".into())
        .quote_calendar_id("weekends_only".into())
        .build()
        .expect("valid FX spot");

    let market = market_with_fx_matrix(); // Has EUR/USD = 1.20
    let pv = fx.value(&market, test_date()).unwrap();

    assert_eq!(pv.currency(), Currency::EUR);
    let expected = 1_000_000.0 / 1.20; // Inverse of EUR/USD rate
    approx_eq(pv.amount(), expected, LARGE_EPSILON, "Inverse pair");
}

#[test]
fn test_multiple_currencies_independence() {
    let eurusd = eurusd_with_notional(1_000_000.0, 1.20);
    let gbpusd = FxSpot {
        notional: Money::new(500_000.0, Currency::GBP).expect("valid money fixture"),
        quoted_spot: Some(1.40),
        ..sample_gbpusd()
    };

    let market = MarketContext::new();

    let pv_eur = eurusd.value(&market, test_date()).unwrap();
    let pv_gbp = gbpusd.value(&market, test_date()).unwrap();

    approx_eq(pv_eur.amount(), 1_200_000.0, EPSILON, "EUR/USD PV");
    approx_eq(pv_gbp.amount(), 700_000.0, EPSILON, "GBP/USD PV");
}

#[test]
fn test_fx_spot_with_explicit_rate() {
    let spot = eurusd_builder()
        .quoted_spot(1.10)
        .build()
        .expect("valid FX spot");

    let market = MarketContext::new();
    let as_of = test_date();
    let pv = spot
        .value(&market, as_of)
        .expect("should price with explicit rate");

    // 1 EUR * 1.10 = 1.10 USD
    assert!((pv.amount() - 1.10).abs() < 1e-10);
    assert_eq!(pv.currency(), Currency::USD);
}

#[test]
fn test_fx_spot_returns_zero_when_settled() {
    let settle_date = d(2025, 1, 10);
    let spot = eurusd_builder()
        .settlement_date(settle_date)
        .quoted_spot(1.10)
        .build()
        .expect("valid FX spot");

    let market = MarketContext::new();
    let as_of = test_date(); // After settlement
    let pv = spot.value(&market, as_of).expect("should price");

    assert_eq!(pv.amount(), 0.0, "Should return zero when settled");
}

#[test]
fn test_fx_spot_with_notional() {
    let spot = eurusd_builder()
        .notional(Money::from((1_000_000_i64, Currency::EUR)))
        .quoted_spot(1.10)
        .build()
        .expect("valid FX spot");

    let market = MarketContext::new();
    let as_of = test_date();
    let pv = spot.value(&market, as_of).expect("should price");

    // 1,000,000 EUR * 1.10 = 1,100,000 USD
    assert!((pv.amount() - 1_100_000.0).abs() < 1e-6);
}

#[test]
fn settlement_cashflow_is_discounted_when_curve_configured() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = test_date();
    let settle = d(2026, 1, 15); // 1y out: visible discount
    let rate = 0.05_f64;
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (2.0, (-rate * 2.0_f64).exp())])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let undiscounted = eurusd_builder()
        .quoted_spot(1.10)
        .settlement_date(settle)
        .build()
        .expect("valid FX spot");
    let mut discounted = undiscounted.clone();
    discounted.domestic_discount_curve_id =
        Some(finstack_quant_core::types::CurveId::new("USD-OIS"));

    let pv_undisc = undiscounted.value(&market, as_of).expect("pv");
    let pv_disc = discounted.value(&market, as_of).expect("pv");

    let df = market
        .get_discount("USD-OIS")
        .expect("curve")
        .df_between_dates(as_of, settle)
        .expect("df");
    assert!(
        df < 0.96,
        "1y DF at 5% must be materially below 1, got {df}"
    );
    assert!((pv_undisc.amount() - 1.10).abs() < 1e-10);
    assert!(
        (pv_disc.amount() - 1.10 * df).abs() < 1e-10,
        "settlement cashflow must be discounted: got {}, expected {}",
        pv_disc.amount(),
        1.10 * df
    );
}
