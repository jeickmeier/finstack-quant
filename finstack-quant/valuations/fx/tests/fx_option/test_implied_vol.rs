//! Implied volatility solver tests.
//!
//! Tests the implied volatility solver including convergence,
//! boundary handling, and numerical stability.

use super::helpers::*;
use finstack_quant_valuations_core::instruments::Instrument;
use time::macros::date;

#[test]
fn test_implied_vol_recovers_market_vol() {
    // Arrange: Price option at market vol, then solve for IV
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = build_call_option(as_of, expiry, 1.20, 1_000_000.0);
    let params = MarketParams::atm();
    let market = build_market_context(as_of, params);

    // Act: Get market price, then solve for IV
    let market_pv =
        finstack_quant_core::money::Money::new(analytical_fx_price(&call, params, as_of), QUOTE)
            .expect("valid money fixture");
    let implied_vol = call
        .implied_vol(&market, as_of, market_pv.amount())
        .unwrap();

    // Assert: Should recover market vol (15%)
    assert_approx_eq(
        implied_vol,
        0.15,
        1e-6,
        1e-6,
        "IV should recover market vol",
    );
}

#[test]
fn test_implied_vol_high_vol_scenario() {
    // Arrange: High vol environment
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = build_call_option(as_of, expiry, 1.20, 1_000_000.0);
    let params = MarketParams::high_vol();
    let market = build_market_context(as_of, params);

    // Act
    let market_pv =
        finstack_quant_core::money::Money::new(analytical_fx_price(&call, params, as_of), QUOTE)
            .expect("valid money fixture");
    let implied_vol = call
        .implied_vol(&market, as_of, market_pv.amount())
        .unwrap();

    // Assert: Should recover high vol (35%)
    assert_approx_eq(implied_vol, 0.35, 1e-6, 1e-6, "IV should recover high vol");
}

#[test]
fn test_implied_vol_low_vol_scenario() {
    // Arrange: Low vol environment
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = build_call_option(as_of, expiry, 1.20, 1_000_000.0);
    let params = MarketParams::low_vol();
    let market = build_market_context(as_of, params);

    // Act
    let market_pv =
        finstack_quant_core::money::Money::new(analytical_fx_price(&call, params, as_of), QUOTE)
            .expect("valid money fixture");
    let implied_vol = call
        .implied_vol(&market, as_of, market_pv.amount())
        .unwrap();

    // Assert: Should recover low vol (5%)
    assert_approx_eq(implied_vol, 0.05, 1e-6, 1e-6, "IV should recover low vol");
}

#[test]
fn test_implied_vol_put_option() {
    // Arrange: Test IV solver for puts
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let put = build_put_option(as_of, expiry, 1.20, 1_000_000.0);
    let params = MarketParams::atm();
    let market = build_market_context(as_of, params);

    // Act
    let market_pv =
        finstack_quant_core::money::Money::new(analytical_fx_price(&put, params, as_of), QUOTE)
            .expect("valid money fixture");
    let implied_vol = put.implied_vol(&market, as_of, market_pv.amount()).unwrap();

    // Assert
    assert_approx_eq(
        implied_vol,
        0.15,
        1e-6,
        1e-6,
        "Put IV should recover market vol",
    );
}

#[test]
fn test_implied_vol_itm_option() {
    // Arrange: ITM option
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = build_call_option(as_of, expiry, 1.10, 1_000_000.0);
    let params = MarketParams::atm();
    let market = build_market_context(as_of, params);

    // Act
    let market_pv =
        finstack_quant_core::money::Money::new(analytical_fx_price(&call, params, as_of), QUOTE)
            .expect("valid money fixture");
    let implied_vol = call
        .implied_vol(&market, as_of, market_pv.amount())
        .unwrap();

    // Assert
    assert_approx_eq(
        implied_vol,
        0.15,
        1e-6,
        1e-6,
        "ITM IV should recover market vol",
    );
}

#[test]
fn test_implied_vol_otm_option() {
    // Arrange: OTM option
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = build_call_option(as_of, expiry, 1.35, 1_000_000.0);
    let params = MarketParams::atm();
    let market = build_market_context(as_of, params);

    // Act
    let market_pv =
        finstack_quant_core::money::Money::new(analytical_fx_price(&call, params, as_of), QUOTE)
            .expect("valid money fixture");
    let implied_vol = call
        .implied_vol(&market, as_of, market_pv.amount())
        .unwrap();

    // Assert
    assert_approx_eq(
        implied_vol,
        0.15,
        1e-6,
        1e-6,
        "OTM IV should recover market vol",
    );
}

#[test]
fn test_implied_vol_short_dated_option() {
    // Arrange: 3M option
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2024 - 04 - 01);
    let call = build_call_option(as_of, expiry, 1.20, 1_000_000.0);
    let params = MarketParams::atm();
    let market = build_market_context(as_of, params);

    // Act
    let market_pv =
        finstack_quant_core::money::Money::new(analytical_fx_price(&call, params, as_of), QUOTE)
            .expect("valid money fixture");
    let implied_vol = call
        .implied_vol(&market, as_of, market_pv.amount())
        .unwrap();

    // Assert
    assert_approx_eq(
        implied_vol,
        0.15,
        1e-5,
        1e-5,
        "Short dated IV should converge",
    );
}

#[test]
fn test_implied_vol_long_dated_option() {
    // Arrange: 2Y option
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2026 - 01 - 01);
    let call = build_call_option(as_of, expiry, 1.20, 1_000_000.0);
    let params = MarketParams::atm();
    let market = build_market_context(as_of, params);

    // Act
    let market_pv =
        finstack_quant_core::money::Money::new(analytical_fx_price(&call, params, as_of), QUOTE)
            .expect("valid money fixture");
    let implied_vol = call
        .implied_vol(&market, as_of, market_pv.amount())
        .unwrap();

    // Assert
    assert_approx_eq(
        implied_vol,
        0.15,
        1e-6,
        1e-6,
        "Long dated IV should converge",
    );
}

#[test]
fn implied_vol_rejects_expiry_even_at_intrinsic_value() {
    let expiry = date!(2024 - 01 - 01);
    let call = build_call_option(expiry, expiry, 1.20, 1_000_000.0);
    let params = MarketParams::atm();
    let market = build_market_context(expiry, params);
    for target in [0.0, 10_000.0] {
        let error = call.implied_vol(&market, expiry, target).unwrap_err();
        assert!(
            matches!(error, finstack_quant_core::Error::Validation(message) if message.contains("expiry"))
        );
    }
}

#[test]
fn test_implied_vol_recovers_price_after_override_is_removed() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let mut call = build_call_option(as_of, expiry, 1.20, 1_000_000.0);
    let params = MarketParams::atm();
    assert_eq!(params.vol, 0.15, "expected the 15% market fixture");
    let market = build_market_context(as_of, params);
    let override_vol = 0.25;
    call.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(override_vol);

    // Price on the 15% surface with an explicit 25% quote on the instrument.
    let target = call.value(&market, as_of).expect("price with override");
    let expected = analytical_fx_price(
        &call,
        MarketParams {
            vol: override_vol,
            ..params
        },
        as_of,
    );
    assert_eq!(target.currency(), QUOTE);
    assert_approx_eq(
        target.amount(),
        expected,
        1e-10,
        1e-6,
        "PV at 25% volatility",
    );

    call.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = None;
    let implied_vol = call.implied_vol(&market, as_of, target.amount()).unwrap();
    assert_approx_eq(
        implied_vol,
        override_vol,
        1e-6,
        1e-6,
        "IV should recover the removed quote",
    );
}
