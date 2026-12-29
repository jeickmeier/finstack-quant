//! Pricing lifecycle and metadata through a registered equity position.
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::equity::spot::Equity;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::MetricId;
use std::sync::Arc;
use time::macros::date;

fn position() -> (Equity, MarketContext) {
    let equity = Equity::new("TEST", "ACME", Currency::USD, "USD").with_spot_id("ACME-SPOT");
    let market = MarketContext::new().insert_price(
        "ACME-SPOT",
        MarketScalar::price(Money::new(123.45, Currency::USD).expect("USD quote")),
    );
    (equity, market)
}

#[test]
fn stamped_result_uses_provided_config() {
    let (instrument, market) = position();
    let mut cfg = FinstackConfig::default();
    cfg.rounding
        .output_scale
        .set_scale(Currency::USD, 4)
        .expect("valid scale");
    let result = instrument
        .price_with_metrics(
            &market,
            date!(2024 - 01 - 01),
            &[],
            PricingOptions {
                config: Some(Arc::new(cfg)),
                ..Default::default()
            },
        )
        .expect("price with caller rounding");
    assert_eq!(result.meta.rounding.output_scale(Currency::USD), 4);
    assert_eq!(result.value.amount(), 123.45);
}

#[test]
fn registry_and_direct_value_apply_the_scenario_once() {
    let (mut instrument, market) = position();
    instrument.scenario_pricing_overrides = instrument
        .scenario_pricing_overrides
        .with_scenario_price_shock_decimal(-0.10);
    let as_of = date!(2024 - 01 - 01);
    // One share, USD 123.45 quoted and USD 111.105 in the -10% scenario.
    let base = instrument.base_value(&market, as_of).expect("base");
    let direct = instrument.value(&market, as_of).expect("direct");
    let result = instrument
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            PricingOptions::default(),
        )
        .expect("registered valuation");
    assert_eq!(result.get_measures()[&MetricId::Delta], 1.0);
    assert_eq!(base.amount(), 123.45);
    assert!((direct.amount() - 111.105).abs() < 1e-9);
    assert!((result.value.amount() - 111.105).abs() < 1e-9);
}
