use super::option::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use std::sync::Arc;
use time::macros::date;

fn market(as_of: Date) -> MarketContext {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.960_789_439_152_323_2)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("valid discount");
    let foreign = DiscountCurve::builder("EUR-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.980_198_673_306_755_3)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("valid foreign");
    let vol = VolSurface::builder("EURUSD-VOL")
        .expiries(&[1.0])
        .secondary_values(&[1.1])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.20])
        .build()
        .expect("valid vol");
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.1)])
        .expect("valid rate");
    let fx = FxMatrix::new(provider, None);
    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(foreign)
        .expect("insert market curve")
        .insert_surface(vol)
        .insert_fx(fx)
        .insert_price(
            "EURUSD-SPOT",
            MarketScalar::price(Money::new(1.1, Currency::USD).expect("valid money fixture")),
        )
}

#[test]
fn shared_fx_option_inputs_resolve_date_based_discount_rates() {
    let as_of = date!(2026 - 01 - 01);
    let expiry = date!(2027 - 01 - 01);
    let market = market(as_of);

    let inputs = collect_fx_option_inputs(FxOptionInputRequest {
        market: &market,
        as_of,
        base_currency: Currency::EUR,
        quote_currency: Currency::USD,
        expiry,
        delivery: expiry,
        spot_basis: crate::market_inputs::FxSpotBasis::Cash,
        day_count: DayCount::Act365F,
        domestic_discount_curve_id: &CurveId::new("USD-OIS"),
        foreign_discount_curve_id: &CurveId::new("EUR-OIS"),
        vol_surface_id: "EURUSD-VOL",
        vol_strike: Some(1.1),
        instrument_pricing_overrides: &InstrumentPricingOverrides::default(),
        spot_id: None,
        rate_context: "test",
    })
    .expect("inputs should resolve");

    // One ACT/365F year at the fixture's continuous USD and EUR rates.
    // Corresponding discount factors are fixed to floating-point precision.
    assert_eq!(inputs.t, 1.0);
    assert!((inputs.r_domestic - 0.04).abs() < 1e-12);
    assert!((inputs.r_foreign - 0.02).abs() < 1e-12);
    assert!((inputs.df_domestic - 0.960_789_439_152_323_2).abs() < 1e-12);
    assert!((inputs.df_foreign - 0.980_198_673_306_755_3).abs() < 1e-12);
    assert_eq!(inputs.spot, 1.1);
    assert_eq!(inputs.sigma, 0.20);
}

#[test]
fn shared_fx_option_inputs_can_source_spot_from_scalar_id() {
    let as_of = date!(2026 - 01 - 01);
    let expiry = date!(2027 - 01 - 01);
    let market = market(as_of);
    let spot_id = finstack_quant_core::types::PriceId::new("EURUSD-SPOT");

    let inputs = collect_fx_option_inputs(FxOptionInputRequest {
        market: &market,
        as_of,
        base_currency: Currency::EUR,
        quote_currency: Currency::USD,
        expiry,
        delivery: expiry,
        spot_basis: crate::market_inputs::FxSpotBasis::Cash,
        day_count: DayCount::Act365F,
        domestic_discount_curve_id: &CurveId::new("USD-OIS"),
        foreign_discount_curve_id: &CurveId::new("EUR-OIS"),
        vol_surface_id: "EURUSD-VOL",
        vol_strike: Some(1.1),
        instrument_pricing_overrides: &InstrumentPricingOverrides::default(),
        spot_id: Some(&spot_id),
        rate_context: "test",
    })
    .expect("inputs should resolve");

    assert_eq!(inputs.spot, 1.1);
}

#[test]
fn forward_carry_preserves_common_discount_shifts() {
    // EUR/USD December 2026, spot 1.1, 230 days on ACT/365F. For each
    // binary64 DF pair (base, +1 bp, -1 bp), exact rational evaluation
    // of spot × EUR DF / USD DF rounds to 0x3ff1c4639aded9df.
    for (foreign, domestic) in [
        (0.9843700115058918, 0.9751095264702878),
        (0.9843079846649371, 0.9750480831483612),
        (0.9844320422555103, 0.9751709736641073),
    ] {
        let rate = super::cip_forward_from_dfs(1.1, foreign, domestic, "EUR/USD")
            .expect("positive factors");
        assert_eq!(rate, 1.11044655319494);
    }
}

#[test]
fn resolve_fx_spot_rejects_wrong_currency_price_scalar() {
    let as_of = date!(2026 - 01 - 01);
    let wrong_currency = market(as_of).insert_price(
        "EURUSD-SPOT",
        MarketScalar::price(Money::new(1.1, Currency::EUR).expect("valid money fixture")),
    );
    let spot_id = finstack_quant_core::types::PriceId::new("EURUSD-SPOT");

    let err = resolve_fx_spot(
        &wrong_currency,
        as_of,
        Currency::EUR,
        Currency::USD,
        Some(&spot_id),
        "test",
    )
    .expect_err("EUR price scalar must be rejected for EUR/USD quote currency");
    assert!(
        matches!(
            err,
            finstack_quant_core::Error::CurrencyMismatch {
                expected: Currency::USD,
                actual: Currency::EUR,
            }
        ),
        "unexpected error: {err:?}"
    );

    let unitless = market(as_of).insert_price(
        "EURUSD-SPOT",
        MarketScalar::unitless(1.12).expect("valid scalar"),
    );
    let spot = resolve_fx_spot(
        &unitless,
        as_of,
        Currency::EUR,
        Currency::USD,
        Some(&spot_id),
        "test",
    )
    .expect("unitless scalar must remain accepted");
    assert_eq!(spot, 1.12);
}
