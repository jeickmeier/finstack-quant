//! Forward curve dependency completeness tests.
//!
//! Ensures instruments declaring forward curve dependencies can be priced
//! with only the declared market data present. For commodity options,
//! the forward price can come from either:
//! 1. A PriceCurve (preferred)
//! 2. Cost-of-carry model using spot price and discount curve (fallback)

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::MarketDependencies;
use finstack_quant_valuations::instruments::commodity::commodity_spot_option::CommoditySpotOption;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use finstack_quant_valuations::instruments::json_loader::market_dependencies_of;
use finstack_quant_valuations_test_support::commodity_curves::flat_price_curve;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount_with_tenor;
use finstack_quant_valuations_test_support::volatility::flat_vol_surface;
use time::macros::date;

fn build_market_from_deps(
    deps: &MarketDependencies,
    as_of: Date,
    spot_currency: Currency,
) -> MarketContext {
    let mut market = MarketContext::new();

    for curve_id in deps.curves.discount_curves.iter() {
        market = market
            .insert(flat_discount_with_tenor(
                curve_id.as_str(),
                as_of,
                0.02,
                5.0,
            ))
            .expect("insert market curve");
    }
    // Use PriceCurve for commodity forward prices (not ForwardCurve which is for rates)
    for curve_id in deps.curves.forward_curves.iter() {
        market = market
            .insert(flat_price_curve(
                curve_id.as_str(),
                as_of,
                80.0,
                finstack_quant_core::dates::DayCount::Act365F,
            ))
            .expect("insert market curve");
    }
    for dependency in &deps.volatility_dependencies {
        market = market.insert_surface(flat_vol_surface(
            dependency.vol_surface_id.as_str(),
            &[0.25, 0.5, 1.0],
            &[50.0, 75.0, 100.0],
            0.2,
            None,
        ));
    }
    for spot_id in deps.market_scalar_ids.iter() {
        market = market.insert_price(
            spot_id,
            MarketScalar::price(Money::new(100.0, spot_currency).expect("valid money fixture")),
        );
    }

    market
}

#[test]
fn test_forward_curve_dependencies_complete() {
    let as_of = date!(2025 - 01 - 01);
    let mut option = CommoditySpotOption::example().expect("example");
    option.spot_id = Some("WTI-SPOT".into());

    let deps = market_dependencies_of(&InstrumentJson::CommoditySpotOption(option.clone()))
        .expect("from_instrument_json");
    let market = build_market_from_deps(&deps, as_of, option.underlying.currency);

    let result = option.value(&market, as_of);
    assert!(
        result.is_ok(),
        "Commodity option pricing with minimal market should succeed, got: {:?}",
        result.err()
    );
}

#[test]
fn test_spot_option_requires_calibrated_forward_curve() {
    // Spot alone does not establish commodity storage costs and convenience yield.
    let as_of = date!(2025 - 01 - 01);
    let mut option = CommoditySpotOption::example().expect("example");
    option.spot_id = Some("WTI-SPOT".into());

    let deps = market_dependencies_of(&InstrumentJson::CommoditySpotOption(option.clone()))
        .expect("from_instrument_json");

    let mut market = MarketContext::new();
    for curve_id in deps.curves.discount_curves.iter() {
        market = market
            .insert(flat_discount_with_tenor(
                curve_id.as_str(),
                as_of,
                0.02,
                5.0,
            ))
            .expect("insert market curve");
    }
    for dependency in &deps.volatility_dependencies {
        market = market.insert_surface(flat_vol_surface(
            dependency.vol_surface_id.as_str(),
            &[0.25, 0.5, 1.0],
            &[50.0, 75.0, 100.0],
            0.2,
            None,
        ));
    }
    for spot_id in deps.market_scalar_ids.iter() {
        market = market.insert_price(
            spot_id,
            MarketScalar::price(
                Money::new(100.0, option.underlying.currency).expect("valid money fixture"),
            ),
        );
    }

    let result = option.value(&market, as_of);
    assert!(result.is_err(), "Missing commodity carry must be rejected");
}

#[test]
fn test_missing_both_forward_and_spot_fails() {
    // When neither PriceCurve nor spot_id is available, pricing should fail
    let as_of = date!(2025 - 01 - 01);
    let mut option = CommoditySpotOption::example().expect("example");
    option.spot_id = None; // No spot fallback

    let deps = market_dependencies_of(&InstrumentJson::CommoditySpotOption(option.clone()))
        .expect("from_instrument_json");

    let mut market = MarketContext::new();
    for curve_id in deps.curves.discount_curves.iter() {
        market = market
            .insert(flat_discount_with_tenor(
                curve_id.as_str(),
                as_of,
                0.02,
                5.0,
            ))
            .expect("insert market curve");
    }
    for dependency in &deps.volatility_dependencies {
        market = market.insert_surface(flat_vol_surface(
            dependency.vol_surface_id.as_str(),
            &[0.25, 0.5, 1.0],
            &[50.0, 75.0, 100.0],
            0.2,
            None,
        ));
    }
    // No spot price and no PriceCurve

    let result = option.value(&market, as_of);
    assert!(
        result.is_err(),
        "Commodity option pricing should fail when both PriceCurve and spot are missing"
    );
}
