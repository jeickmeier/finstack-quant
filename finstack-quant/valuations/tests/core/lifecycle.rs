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
    let equity = Equity::new("TEST", "ACME", Currency::USD, 1.0, "USD").with_spot_id("ACME-SPOT");
    let market = MarketContext::new().insert_price(
        "ACME-SPOT",
        MarketScalar::price(Money::new(123.45, Currency::USD).expect("USD quote")),
    );
    (equity, market)
}

#[test]
fn pricing_request_does_not_claim_applied_rounding() {
    let (instrument, market) = position();
    let mut cfg = FinstackConfig::default();
    cfg = cfg
        .with_output_scale(Currency::USD, 4)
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
    assert!(
        result.meta.get_rounding_applied().is_none(),
        "requested rounding alone does not establish application"
    );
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

#[test]
// schema-rejection-test
fn wire_contracts_require_explicit_position_day_count_settlement_and_bdc() {
    use finstack_quant_valuations::instruments::commodity::commodity_forward::CommodityForward;
    use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
    use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
    use finstack_quant_valuations::instruments::fx::fx_option::FxOption;

    // Rec 19 Cl. 1: CommodityForward requires explicit `position`.
    let mut fwd = serde_json::to_value(CommodityForward::example().expect("fwd")).expect("ser");
    assert!(
        fwd.as_object_mut()
            .expect("obj")
            .remove("position")
            .is_some()
    );
    assert!(serde_json::from_value::<CommodityForward>(fwd).is_err());

    // Rec 19 Cl. 6: EquityOption requires explicit `day_count` and `settlement`.
    for field in ["day_count", "settlement"] {
        let mut opt = serde_json::to_value(EquityOption::example().expect("opt")).expect("ser");
        assert!(opt.as_object_mut().expect("obj").remove(field).is_some());
        assert!(
            serde_json::from_value::<EquityOption>(opt).is_err(),
            "EquityOption must reject missing {field}"
        );
    }

    // Rec 19 Cl. 6: FxOption requires explicit `day_count`.
    let mut fx = serde_json::to_value(FxOption::example().expect("fx")).expect("ser");
    assert!(
        fx.as_object_mut()
            .expect("obj")
            .remove("day_count")
            .is_some()
    );
    assert!(serde_json::from_value::<FxOption>(fx).is_err());

    // Rec 19 Cl. 6: TermLoan requires explicit `business_day_convention`.
    let mut loan = serde_json::to_value(TermLoan::example().expect("loan")).expect("ser");
    assert!(
        loan.as_object_mut()
            .expect("obj")
            .remove("business_day_convention")
            .is_some()
    );
    assert!(serde_json::from_value::<TermLoan>(loan).is_err());
}
