//! Market standards and industry benchmark tests for FX Spot.

use super::super::common::*;

use finstack_quant_core::{
    currency::Currency, market_data::context::MarketContext, money::Money, types::InstrumentId,
};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_fx::fx_spot::FxSpot;

#[test]
fn test_standard_major_currency_pairs() {
    // Test standard major currency pairs
    let market = market_with_fx_matrix();
    let as_of = test_date();

    let pairs = vec![
        (Currency::EUR, Currency::USD, "EURUSD", 1_200_000.0),
        (Currency::GBP, Currency::USD, "GBPUSD", 1_400_000.0),
        (Currency::USD, Currency::JPY, "USDJPY", 110_000_000.0),
    ];

    for (base, quote, name, expected_pv) in pairs {
        let fx = FxSpot::builder()
            .id(InstrumentId::new(name))
            .base_currency(base)
            .quote_currency(quote)
            .notional(Money::new(1_000_000.0, base).expect("valid money fixture"))
            .settlement_days(2)
            .base_calendar_id("weekends_only".into())
            .quote_calendar_id("weekends_only".into())
            .build()
            .expect("valid FX spot");

        let pv = fx.value(&market, as_of).unwrap();
        assert_eq!(pv.currency(), quote);

        approx_eq(pv.amount(), expected_pv, LARGE_EPSILON, name);
    }
}

#[test]
fn test_standard_notional_sizes() {
    // Test industry-standard notional sizes
    let market = MarketContext::new();
    let rate = 1.20;

    let notionals = vec![
        (1_000_000.0, "Standard", 1_200_000.0),
        (5_000_000.0, "Large", 6_000_000.0),
        (10_000_000.0, "Very Large", 12_000_000.0),
        (100_000.0, "Small", 120_000.0),
    ];

    for (notional, desc, expected) in notionals {
        let fx = eurusd_with_notional(notional, rate);
        let pv = fx.value(&market, test_date()).unwrap();

        approx_eq(pv.amount(), expected, LARGE_EPSILON, desc);
    }
}

#[test]
fn test_spot_rate_market_convention() {
    // Spot rate convention: base per quote (e.g., EUR/USD = USD per 1 EUR)
    let fx = eurusd_with_notional(1.0, 1.20); // 1 EUR = 1.20 USD
    let market = MarketContext::new();
    let pv = fx.value(&market, test_date()).unwrap();

    assert_eq!(pv.amount(), 1.20, "1 EUR = 1.20 USD");
}

#[test]
fn test_cross_rate_consistency() {
    // Test cross-rate consistency: EUR/GBP = EUR/USD / GBP/USD
    let market = market_with_fx_matrix();
    let as_of = test_date();

    let eur_usd = FxSpot {
        notional: Money::new(1.0, Currency::EUR).expect("valid money fixture"),
        ..sample_eurusd()
    };
    let gbp_usd = FxSpot {
        notional: Money::new(1.0, Currency::GBP).expect("valid money fixture"),
        ..sample_gbpusd()
    };

    let eur_usd_rate = eur_usd.value(&market, as_of).unwrap().amount(); // 1.20
    let gbp_usd_rate = gbp_usd.value(&market, as_of).unwrap().amount(); // 1.40

    approx_eq(eur_usd_rate, 1.20, LARGE_EPSILON, "EUR/USD");
    approx_eq(gbp_usd_rate, 1.40, LARGE_EPSILON, "GBP/USD");
    let expected_eur_gbp = 0.857_142_857_142_857_1;

    let eur_gbp = FxSpot::builder()
        .id(InstrumentId::new("EURGBP"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::GBP)
        .notional(Money::new(1.0, Currency::EUR).expect("valid money fixture"))
        .settlement_days(2)
        .base_calendar_id("weekends_only".into())
        .quote_calendar_id("weekends_only".into())
        .build()
        .expect("valid FX spot");

    let eur_gbp_rate = eur_gbp.value(&market, as_of).unwrap().amount();

    approx_eq(
        eur_gbp_rate,
        expected_eur_gbp,
        LARGE_EPSILON,
        "Cross-rate consistency",
    );
}

#[test]
fn test_inverse_pair_consistency() {
    // EUR/USD and USD/EUR should be reciprocals
    let market = market_with_fx_matrix();
    let as_of = test_date();

    let eur_usd = FxSpot {
        notional: Money::new(1.0, Currency::EUR).expect("valid money fixture"),
        ..sample_eurusd()
    };
    let usd_eur = FxSpot::builder()
        .id(InstrumentId::new("USDEUR"))
        .base_currency(Currency::USD)
        .quote_currency(Currency::EUR)
        .notional(Money::new(1.0, Currency::USD).expect("valid money fixture"))
        .settlement_days(2)
        .base_calendar_id("weekends_only".into())
        .quote_calendar_id("weekends_only".into())
        .build()
        .expect("valid FX spot");

    let eur_usd_rate = eur_usd.value(&market, as_of).unwrap().amount();
    let usd_eur_rate = usd_eur.value(&market, as_of).unwrap().amount();

    approx_eq(eur_usd_rate, 1.20, LARGE_EPSILON, "EUR/USD");
    approx_eq(
        usd_eur_rate,
        0.833_333_333_333_333_4,
        LARGE_EPSILON,
        "USD/EUR",
    );
}

#[test]
fn test_pip_value_calculation() {
    // Standard pip value calculation for FX
    // 1 pip = 0.0001 for most pairs
    let fx = eurusd_with_notional(100_000.0, 1.2000);
    let market = MarketContext::new();

    let pv1 = fx.value(&market, test_date()).unwrap().amount();

    let fx_plus_pip = eurusd_with_notional(100_000.0, 1.2001);
    let pv2 = fx_plus_pip.value(&market, test_date()).unwrap().amount();

    approx_eq(pv1, 120_000.0, LARGE_EPSILON, "USD base amount");
    approx_eq(pv2, 120_010.0, LARGE_EPSILON, "USD amount one pip higher");
}

#[test]
fn test_basis_point_sensitivity() {
    // Test 1 basis point (0.01%) sensitivity
    let fx = eurusd_with_notional(1_000_000.0, 1.20);
    let market = MarketContext::new();

    let pv_base = fx.value(&market, test_date()).unwrap().amount();

    // 1 bp change in rate
    let fx_shifted = eurusd_with_notional(1_000_000.0, 1.20012);
    let pv_shifted = fx_shifted.value(&market, test_date()).unwrap().amount();

    approx_eq(pv_base, 1_200_000.0, LARGE_EPSILON, "USD base amount");
    approx_eq(
        pv_shifted,
        1_200_120.0,
        LARGE_EPSILON,
        "USD amount one bp higher",
    );
}

#[test]
fn test_triangular_arbitrage_absence() {
    // Verify no triangular arbitrage: EUR/USD * USD/JPY = EUR/JPY
    let market = market_with_fx_matrix();
    let as_of = test_date();

    let eur_usd = FxSpot {
        notional: Money::new(1.0, Currency::EUR).expect("valid money fixture"),
        ..sample_eurusd()
    }
    .value(&market, as_of)
    .unwrap()
    .amount();

    let usd_jpy = FxSpot {
        notional: Money::new(1.0, Currency::USD).expect("valid money fixture"),
        ..sample_usdjpy()
    }
    .value(&market, as_of)
    .unwrap()
    .amount();

    approx_eq(eur_usd, 1.20, LARGE_EPSILON, "EUR/USD");
    approx_eq(usd_jpy, 110.0, LARGE_EPSILON, "USD/JPY");

    let eur_jpy = FxSpot::builder()
        .id(InstrumentId::new("EURJPY"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::JPY)
        .notional(Money::new(1.0, Currency::EUR).expect("valid money fixture"))
        .settlement_days(2)
        .base_calendar_id("weekends_only".into())
        .quote_calendar_id("weekends_only".into())
        .build()
        .expect("valid FX spot")
        .value(&market, as_of)
        .unwrap()
        .amount();

    approx_eq(eur_jpy, 132.0, LARGE_EPSILON, "No triangular arbitrage");
}
