//! Quote-currency PV (`ValuationResult.value`) tests for booked two-leg FX Spot.

use super::super::common::*;
use finstack_quant_core::{currency::Currency, market_data::context::MarketContext, money::Money};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_fx::fx_spot::FxSpot;

#[test]
fn test_quote_amount_equals_npv() {
    let fx = eurusd_with_notional(2_000_000.0, 1.22); // booked 1.10, spot 1.22 -> +240,000 USD
    let market = MarketContext::new();
    let result = fx
        .price_with_metrics(
            &market,
            test_date(),
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let direct_npv = fx.value(&market, test_date()).unwrap();

    assert_eq!(direct_npv.currency(), Currency::USD);
    approx_eq(
        direct_npv.amount(),
        240_000.0,
        EPSILON,
        "EUR/USD direct NPV",
    );
    approx_eq(
        result.value.amount(),
        direct_npv.amount(),
        EPSILON,
        "Equals NPV",
    );
}

#[test]
fn test_quote_amount_various_currencies() {
    let market = MarketContext::new();

    let gbp_fx = FxSpot {
        notional: Money::new(500_000.0, Currency::GBP).expect("valid money fixture"),
        contract_rate: 1.35,
        quoted_spot: Some(1.40),
        ..sample_gbpusd()
    };
    let gbp_result = gbp_fx
        .price_with_metrics(&market, test_date(), &[], Default::default())
        .unwrap();
    approx_eq(gbp_result.value.amount(), 25_000.0, EPSILON, "GBP/USD PV");

    let jpy_fx = FxSpot {
        notional: Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        contract_rate: 108.0,
        quoted_spot: Some(110.0),
        ..sample_usdjpy()
    };
    let jpy_result = jpy_fx
        .price_with_metrics(&market, test_date(), &[], Default::default())
        .unwrap();
    approx_eq(jpy_result.value.amount(), 200_000.0, EPSILON, "USD/JPY PV");
}
