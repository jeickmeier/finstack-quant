//! Market standards and industry benchmark tests for booked two-leg FX Spot.

use super::super::common::*;
use finstack_quant_core::{
    currency::Currency, market_data::context::MarketContext, money::Money, types::InstrumentId,
};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fx::fx_spot::FxSpot;

#[test]
fn test_standard_major_currency_pairs_mtm() {
    let market = market_with_fx_matrix(); // EUR/USD=1.20, GBP/USD=1.40, USD/JPY=110.0
    let as_of = test_date();

    let pairs = vec![
        (Currency::EUR, Currency::USD, "EURUSD", 1.15, 50_000.0),
        (Currency::GBP, Currency::USD, "GBPUSD", 1.35, 50_000.0),
        (Currency::USD, Currency::JPY, "USDJPY", 108.0, 2_000_000.0),
    ];

    for (base, quote, name, contract_rate, expected_pv) in pairs {
        let fx = FxSpot::builder()
            .id(InstrumentId::new(name))
            .base_currency(base)
            .quote_currency(quote)
            .settlement_date(default_settlement_date())
            .notional(Money::new(1_000_000.0, base).expect("valid money fixture"))
            .contract_rate(contract_rate)
            .build()
            .expect("valid FX spot");

        let pv = fx.value(&market, as_of).unwrap();
        assert_eq!(pv.currency(), quote);
        approx_eq(pv.amount(), expected_pv, LARGE_EPSILON, name);
    }
}

#[test]
fn test_pip_and_bp_sensitivity() {
    let market = MarketContext::new();
    let fx1 = eurusd_with_notional(100_000.0, 1.2000);
    let fx2 = eurusd_with_notional(100_000.0, 1.2001);
    let diff = fx2.value(&market, test_date()).unwrap().amount()
        - fx1.value(&market, test_date()).unwrap().amount();
    approx_eq(diff, 10.0, 1e-6, "One pip on 100k EUR = $10");
}

#[test]
fn test_spot_rate_and_triangular_arbitrage_absence() {
    let market = market_with_fx_matrix();
    let as_of = test_date();

    let eur_usd = sample_eurusd();
    let usd_jpy = sample_usdjpy();
    let eur_jpy = FxSpot::builder()
        .id(InstrumentId::new("EURJPY"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::JPY)
        .settlement_date(default_settlement_date())
        .notional(Money::from((1_i64, Currency::EUR)))
        .contract_rate(130.0)
        .build()
        .expect("eurjpy");

    let r_eu = eur_usd
        .price_with_metrics(&market, as_of, &[MetricId::SpotRate], Default::default())
        .unwrap()
        .metric(MetricId::SpotRate)
        .unwrap();
    let r_uj = usd_jpy
        .price_with_metrics(&market, as_of, &[MetricId::SpotRate], Default::default())
        .unwrap()
        .metric(MetricId::SpotRate)
        .unwrap();
    let r_ej = eur_jpy
        .price_with_metrics(&market, as_of, &[MetricId::SpotRate], Default::default())
        .unwrap()
        .metric(MetricId::SpotRate)
        .unwrap();

    approx_eq(r_eu, 1.20, LARGE_EPSILON, "EUR/USD");
    approx_eq(r_uj, 110.0, LARGE_EPSILON, "USD/JPY");
    approx_eq(r_ej, 132.0, LARGE_EPSILON, "No triangular arbitrage");
}
