//! European IV from offline QuantLib 1.43 BlackCalculator premiums in USD
//! for 100 shares, ACT/365F, continuously compounded rates and dividends.
//! The expired premium is the contractual cash amount.

use super::helpers::*;
use finstack_quant_models::closed_form::IvControls;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use time::macros::date;

fn iv_controls() -> IvControls {
    IvControls::new(20.0, 1e-14, 150, 0.0, 1e-8).expect("valid IvControls")
}

#[test]
fn test_implied_vol_recovers_premium_vol() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 100.0;
    let spot = 100.0;
    let vol = 0.30;

    let mut call = create_call(as_of, expiry, strike);
    let market = build_standard_market(as_of, spot, 0.31, 0.05, 0.02);

    let market_price = 1303.8884301073;

    // Supply only the independent premium. The surface is deliberately 31% in all inversion cases.
    call.instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(market_price);
    call.metric_pricing_overrides.iv_controls = Some(iv_controls());

    // Calculate implied vol
    let result = call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let implied_vol = *result.get_measures().get("implied_vol").unwrap();

    // Assert solver converged (implied_vol > 0 indicates success)
    assert!(
        implied_vol > 0.0,
        "Implied vol solver failed to converge (returned {})",
        implied_vol
    );
    approx_eq(
        implied_vol,
        vol,
        1e-4,
        "Implied vol should recover the premium's volatility",
    );
}

#[test]
fn test_implied_vol_atm_option() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 100.0;
    let spot = 100.0;
    let vol = 0.25;

    let mut call = create_call(as_of, expiry, strike);
    let market = build_standard_market(as_of, spot, 0.31, 0.05, 0.0);

    let market_price = 1235.58532932574;
    call.instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(market_price);
    call.metric_pricing_overrides.iv_controls = Some(iv_controls());

    let result = call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let implied_vol = *result.get_measures().get("implied_vol").unwrap();

    // Assert solver converged
    assert!(
        implied_vol > 0.0,
        "Implied vol solver failed to converge (returned {})",
        implied_vol
    );
    approx_eq(implied_vol, vol, 1e-5, "ATM implied vol");
}

#[test]
fn test_implied_vol_itm_option() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 90.0;
    let spot = 100.0;
    let vol = 0.28;

    let mut call = create_call(as_of, expiry, strike);
    let market = build_standard_market(as_of, spot, 0.31, 0.05, 0.0);

    let market_price = 1908.44316529345;
    call.instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(market_price);
    call.metric_pricing_overrides.iv_controls = Some(iv_controls());

    let result = call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let implied_vol = *result.get_measures().get("implied_vol").unwrap();

    // Assert solver converged
    assert!(
        implied_vol > 0.0,
        "Implied vol solver failed to converge (returned {})",
        implied_vol
    );
    approx_eq(implied_vol, vol, 1e-5, "ITM implied vol");
}

#[test]
fn test_implied_vol_otm_option() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 110.0;
    let spot = 100.0;
    let vol = 0.32;

    let mut call = create_call(as_of, expiry, strike);
    let market = build_standard_market(as_of, spot, 0.31, 0.05, 0.0);

    let market_price = 1084.08603540866;
    call.instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(market_price);
    call.metric_pricing_overrides.iv_controls = Some(iv_controls());

    let result = call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let implied_vol = *result.get_measures().get("implied_vol").unwrap();

    // Assert solver converged
    assert!(
        implied_vol > 0.0,
        "Implied vol solver failed to converge (returned {})",
        implied_vol
    );
    approx_eq(implied_vol, vol, 1e-5, "OTM implied vol");
}

#[test]
fn test_implied_vol_short_dated() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2024 - 02 - 01); // 1 month
    let strike = 100.0;
    let spot = 100.0;
    let vol = 0.40;

    let mut call = create_call(as_of, expiry, strike);
    let market = build_standard_market(as_of, spot, 0.31, 0.05, 0.0);

    let market_price = 485.302408161504;
    call.instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(market_price);
    call.metric_pricing_overrides.iv_controls = Some(iv_controls());

    let result = call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let implied_vol = *result.get_measures().get("implied_vol").unwrap();

    // Assert solver converged
    assert!(
        implied_vol > 0.0,
        "Implied vol solver failed to converge (returned {})",
        implied_vol
    );
    approx_eq(implied_vol, vol, 1e-5, "Short dated implied vol");
}

#[test]
fn test_implied_vol_long_dated() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2026 - 01 - 01); // 2 years
    let strike = 100.0;
    let spot = 100.0;
    let vol = 0.22;

    let mut call = create_call(as_of, expiry, strike);
    let market = build_standard_market(as_of, spot, 0.31, 0.05, 0.0);

    let market_price = 1714.43158174705;
    call.instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(market_price);
    call.metric_pricing_overrides.iv_controls = Some(iv_controls());

    let result = call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let implied_vol = *result.get_measures().get("implied_vol").unwrap();

    // Assert solver converged
    assert!(
        implied_vol > 0.0,
        "Implied vol solver failed to converge (returned {})",
        implied_vol
    );
    approx_eq(implied_vol, vol, 1e-5, "Long dated implied vol");
}

#[test]
fn test_implied_vol_high_volatility() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 100.0;
    let spot = 100.0;
    let vol = 0.80; // High vol

    let mut call = create_call(as_of, expiry, strike);
    let market = build_standard_market(as_of, spot, 0.31, 0.05, 0.0);

    let market_price = 3286.5027044408;
    call.instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(market_price);
    call.metric_pricing_overrides.iv_controls = Some(iv_controls());

    let result = call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let implied_vol = *result.get_measures().get("implied_vol").unwrap();

    // Assert solver converged
    assert!(
        implied_vol > 0.0,
        "Implied vol solver failed to converge (returned {})",
        implied_vol
    );
    // Solver uses 1e-8 tolerance internally; 1e-4 is achievable for high vol
    approx_eq(implied_vol, vol, 1e-4, "High vol implied vol");
}

#[test]
fn test_implied_vol_low_volatility() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 100.0;
    let spot = 100.0;
    let vol = 0.10; // Low vol

    let mut call = create_call(as_of, expiry, strike);
    let market = build_standard_market(as_of, spot, 0.31, 0.05, 0.0);

    let market_price = 681.843018533215;
    call.instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(market_price);
    call.metric_pricing_overrides.iv_controls = Some(iv_controls());

    let result = call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let implied_vol = *result.get_measures().get("implied_vol").unwrap();

    // Assert solver converged
    assert!(
        implied_vol > 0.0,
        "Implied vol solver failed to converge (returned {})",
        implied_vol
    );
    approx_eq(implied_vol, vol, 1e-5, "Low vol implied vol");
}

#[test]
fn test_implied_vol_rejects_expired() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = as_of; // Already expired
    let strike = 100.0;
    let spot = 110.0;
    let vol = 0.25;

    let mut call = create_call(as_of, expiry, strike);
    call.exercise = Some(
        finstack_quant_valuations_equity::equity_option::EquityOptionExercise::new(
            expiry, spot, expiry, true,
        ),
    );
    let market = build_standard_market(as_of, spot, vol, 0.05, 0.0);

    let market_price = 1000.0;
    call.instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(market_price);
    call.metric_pricing_overrides.iv_controls = Some(iv_controls());

    let error = call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("expired volatility is unidentifiable");
    assert!(error.to_string().contains("live, unexercised"));
}

/// The observed premium comes only from
/// `instrument_pricing_overrides.market_quotes.quoted_premium`; the retired
/// `attributes.meta["market_price"]` channel is ignored, so a missing premium
/// is an error naming the canonical wire path.
#[test]
fn test_implied_vol_requires_quoted_premium() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 100.0;
    let spot = 100.0;

    let mut call = create_call(as_of, expiry, strike);
    let market = build_standard_market(as_of, spot, 0.25, 0.05, 0.0);
    call.attributes
        .meta
        .insert("market_price".to_string(), "12.5".to_string());

    let error = call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("implied vol needs market_quotes.quoted_premium");
    assert!(
        error
            .to_string()
            .contains("instrument_pricing_overrides.market_quotes.quoted_premium"),
        "{error}"
    );
}

#[test]
fn test_implied_vol_with_dividends() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 100.0;
    let spot = 100.0;
    let vol = 0.25;
    let div_yield = 0.03;

    let mut call = create_call(as_of, expiry, strike);
    // The surface is deliberately 31% in all inversion cases.
    let market = build_standard_market(as_of, spot, 0.31, 0.05, div_yield);

    let market_price = 1056.3902745558;
    call.instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(market_price);
    call.metric_pricing_overrides.iv_controls = Some(iv_controls());

    let result = call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let implied_vol = *result.get_measures().get("implied_vol").unwrap();

    // Assert solver converged
    assert!(
        implied_vol > 0.0,
        "Implied vol solver failed to converge (returned {})",
        implied_vol
    );
    approx_eq(implied_vol, vol, 1e-5, "Implied vol with dividends");
}

#[test]
fn test_implied_vol_requires_explicit_iv_controls() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let mut call = create_call(as_of, expiry, 100.0);
    let market = build_standard_market(as_of, 100.0, 0.31, 0.05, 0.02);
    call.instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(1303.8884301073);

    let err = call
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ImpliedVol],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("missing metric_pricing_overrides.iv_controls must error");
    assert!(
        err.to_string()
            .contains("metric_pricing_overrides.iv_controls"),
        "{err}"
    );
}
