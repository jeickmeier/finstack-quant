//! `jump_to_default` on CDS options.
//!
//! A single-name knockout or receiver is worth zero after a default now; a
//! non-knockout payer is paid its front-end protection. An index option
//! survives one name's default with a factor `1/N` lower and `(1 − R)/N`
//! more confirmed loss.

use super::common::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOption;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::MetricId;
use time::macros::date;

const NAMES: u32 = 125;

fn measure(option: &CdsOption, market: &MarketContext) -> (f64, f64) {
    let as_of = date!(2025 - 01 - 01);
    let result = option
        .price_with_metrics(
            market,
            as_of,
            &[MetricId::JumpToDefault],
            PricingOptions::default(),
        )
        .expect("jump to default");
    (
        result.value.amount(),
        result.get_measures()["jump_to_default"],
    )
}

fn index_option(payer: bool) -> CdsOption {
    let as_of = date!(2025 - 01 - 01);
    let builder = CdsOptionBuilder::new()
        .strike(100.0)
        .coupon_bp(100.0)
        .strike_index_factor(1.0)
        .with_index(1.0)
        .notional(10_000_000.0, Currency::USD);
    let builder = if payer { builder.call() } else { builder.put() };
    let mut option = builder.build(as_of);
    option.num_constituents = Some(NAMES);
    option
}

/// A knockout option and a receiver are worth nothing after default.
#[test]
fn single_name_knockout_or_receiver_is_worth_nothing_after_default() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    for (payer, knockout) in [(true, true), (false, true), (false, false)] {
        let builder = CdsOptionBuilder::new()
            .strike(100.0)
            .notional(10_000_000.0, Currency::USD)
            .knockout(knockout);
        let builder = if payer { builder.call() } else { builder.put() };
        let option = builder.build(as_of);
        let (pv, jump) = measure(&option, &market);
        assert!(pv > 0.0, "{pv}");
        assert_eq!(jump, -pv, "payer={payer}, knockout={knockout}");
    }
}

/// A non-knockout payer is paid `(1 − R) N` at exercise settlement (expiry
/// here) on a default before expiry, so its value after default is that cash
/// discounted on the option's discount curve.
#[test]
fn single_name_non_knockout_payer_receives_front_end_protection() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let option = CdsOptionBuilder::new()
        .call()
        .strike(100.0)
        .notional(10_000_000.0, Currency::USD)
        .knockout(false)
        .build(as_of);
    let (pv, jump) = measure(&option, &market);
    let df = market
        .get_discount("USD-OIS")
        .expect("discount")
        .df_between_dates(as_of, option.expiry)
        .expect("df");
    let protection = (1.0 - option.recovery_rate) * 10_000_000.0 * df;
    assert!(
        (jump + pv - protection).abs() < 1e-6,
        "{jump} + {pv} vs {protection}"
    );
    assert!(
        jump > 0.0,
        "the protection exceeds the option's value: {jump}"
    );
}

/// The jump equals the production value of the same option in the
/// post-default state less its current value.
#[test]
fn index_option_reprices_one_name_defaulted() {
    let market = standard_market(date!(2025 - 01 - 01));
    for payer in [true, false] {
        let option = index_option(payer);
        let (pv, jump) = measure(&option, &market);
        let mut defaulted = option.clone();
        defaulted.index_factor = 1.0 - 1.0 / f64::from(NAMES);
        defaulted.realized_loss = (1.0 - option.recovery_rate) / f64::from(NAMES);
        let after = defaulted
            .value(&market, date!(2025 - 01 - 01))
            .expect("defaulted value")
            .amount();
        assert!(
            (jump - (after - pv)).abs() < 1e-6,
            "{jump} vs {after} - {pv}"
        );
        if payer {
            assert!(jump > 0.0, "a payer gains on an index default: {jump}");
        } else {
            assert!(jump < 0.0, "a receiver loses on an index default: {jump}");
        }
    }
}

#[test]
fn index_option_without_a_pool_size_is_an_error() {
    let mut option = index_option(true);
    option.num_constituents = None;
    let error = option
        .price_with_metrics(
            &standard_market(date!(2025 - 01 - 01)),
            date!(2025 - 01 - 01),
            &[MetricId::JumpToDefault],
            PricingOptions::default(),
        )
        .expect_err("no pool size")
        .to_string();
    assert!(error.contains("num_constituents"), "{error}");
}

#[test]
fn num_constituents_is_for_index_options_only() {
    let mut option = CdsOptionBuilder::new()
        .call()
        .strike(100.0)
        .build(date!(2025 - 01 - 01));
    option.num_constituents = Some(NAMES);
    let error = option.validate_for_pricing().expect_err("single name");
    assert!(error.to_string().contains("num_constituents"), "{error}");
}
