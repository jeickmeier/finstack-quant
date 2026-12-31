//! Market validation tests for option moneyness behavior (ITM/ATM/OTM).

use super::common::*;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations_test_support::assertions::{
    assert_finite, assert_non_negative, assert_positive,
};
use time::macros::date;

#[test]
fn test_itm_call_delta_higher() {
    let as_of = date!(2025 - 01 - 01);
    let market = replayable_market(as_of, 120.0);
    let [itm, atm, otm] = [50.0, 120.0, 500.0].map(|strike| {
        CdsOptionBuilder::new()
            .call()
            .strike(strike)
            .build(as_of)
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Delta],
                crate::instruments::test_support::credit::pricing_options(),
            )
            .expect("call pricing")
            .get_metric("delta")
            .expect("call delta")
    });

    assert_positive(atm, "ATM call delta");
    assert_finite(atm, "ATM call delta");
    assert!(itm > atm, "ITM delta {itm} should exceed ATM delta {atm}");
    assert!(atm > otm, "ATM delta {atm} should exceed OTM delta {otm}");
}

#[test]
fn test_moneyness_value_ordering_calls() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let [deep_itm, itm, atm, otm, deep_otm] = [50.0, 100.0, 200.0, 400.0, 500.0].map(|strike| {
        CdsOptionBuilder::new()
            .call()
            .strike(strike)
            .build(as_of)
            .value(&market, as_of)
            .expect("call pricing")
            .amount()
    });

    assert_positive(deep_itm, "50 bp call value");
    assert_positive(deep_otm, "500 bp call time value");
    assert!(
        deep_itm > itm && itm > atm && atm > otm && otm > deep_otm,
        "Call PV should fall as strike increases from 50 to 500 bp: {deep_itm}, {itm}, {atm}, {otm}, {deep_otm}"
    );
}

#[test]
fn test_moneyness_value_ordering_puts() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let [otm, atm, itm] = [100.0, 200.0, 400.0].map(|strike| {
        CdsOptionBuilder::new()
            .put()
            .strike(strike)
            .build(as_of)
            .value(&market, as_of)
            .expect("put pricing")
            .amount()
    });

    assert_positive(itm, "400 bp put value");
    assert_positive(otm, "100 bp put time value");
    assert!(
        otm < atm && atm < itm,
        "Put PV should rise as strike increases from 100 to 400 bp: {otm}, {atm}, {itm}"
    );
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn test_gamma_positive_all_strikes() {
    // Gamma should be positive for all strikes (convexity)
    let as_of = date!(2025 - 01 - 01);
    let market = replayable_market(as_of, 120.0);

    for strike in [100.0, 150.0, 200.0, 250.0, 400.0] {
        let gamma = *CdsOptionBuilder::new()
            .strike(strike)
            .build(as_of)
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::SpreadGamma],
                crate::instruments::test_support::credit::pricing_options(),
            )
            .unwrap()
            .get_measures()
            .get("spread_gamma")
            .unwrap();

        assert_non_negative(gamma, &format!("Gamma for strike {}", strike));
        assert_finite(gamma, &format!("Gamma for strike {}", strike));
    }
}

#[test]
fn test_vega_positive_all_strikes() {
    // Vega should be positive for all strikes
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);

    for strike in [100.0, 150.0, 200.0, 250.0, 400.0] {
        let vega = *CdsOptionBuilder::new()
            .strike(strike)
            .build(as_of)
            .price_with_metrics(&market, as_of, &[MetricId::Vega], PricingOptions::default())
            .unwrap()
            .get_measures()
            .get("vega")
            .unwrap();

        assert_positive(vega, &format!("Vega for strike {}", strike));
        assert_finite(vega, &format!("Vega for strike {}", strike));
    }
}
