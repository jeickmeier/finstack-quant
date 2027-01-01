//! Edge case and boundary condition tests.
//!
//! Tests extreme scenarios, boundary values, and error conditions
//! to ensure robustness.

use super::helpers::*;

use finstack_quant_valuations_core::instruments::Instrument;
use time::macros::date;

#[test]
fn test_zero_volatility_call_becomes_forward() {
    // Arrange: Zero vol means option becomes forward contract
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 1.20;
    let spot = 1.20;

    let call = build_call_option(as_of, expiry, strike, 1_000_000.0);
    let params = MarketParams {
        spot,
        vol: 0.0,
        ..Default::default()
    };
    let market = build_market_context(as_of, params);

    // Act
    let pv = call.value(&market, as_of).unwrap();

    // Analytical zero-volatility limit, USD for EUR 1m, 366 ACT/365F days.
    assert!(
        (pv.amount() - 23_588.322_345_616_187).abs() < 1e-8,
        "{pv:?}"
    );
}

#[test]
fn test_very_high_volatility() {
    // Arrange: Extremely high vol (100%)
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = build_call_option(as_of, expiry, 1.20, 1_000_000.0);
    let market = build_market_context(
        as_of,
        MarketParams {
            vol: 1.0,
            ..Default::default()
        },
    );
    // Act
    let pv = call.value(&market, as_of).unwrap();
    let greeks = compute_greeks(&call, &market, as_of);

    // Assert: Should produce finite results
    assert!(
        pv.amount().is_finite() && pv.amount() > 0.0,
        "High vol PV should be finite and positive"
    );
    assert!(greeks.delta.is_finite(), "High vol delta should be finite");
    assert!(
        greeks.gamma.is_finite() && greeks.gamma >= 0.0,
        "High vol gamma should be finite and non-negative"
    );
    assert!(
        greeks.vega.is_finite() && greeks.vega > 0.0,
        "High vol vega should be finite and positive"
    );
}

#[test]
fn test_deep_itm_call_behaves_like_forward() {
    // Arrange: Very deep ITM call (strike << spot)
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 0.50; // Very deep ITM (spot = 1.20)

    let call = build_call_option(as_of, expiry, strike, 1_000_000.0);
    let market = build_market_context(as_of, MarketParams::atm());

    // Act
    let greeks = compute_greeks(&call, &market, as_of);

    // Assert: Delta should be very close to 1 (scaled by notional)
    assert!(
        greeks.delta > 950_000.0,
        "Deep ITM delta should approach notional"
    );

    // Gamma and vega should be significantly reduced for deep ITM (approaches forward behavior)
    // Deep ITM gamma is typically < 0.05 per 1M notional (vs ~0.5+ for ATM)
    assert!(
        greeks.gamma < 0.1,
        "Deep ITM gamma should be substantially reduced (forward-like behavior), got {}",
        greeks.gamma
    );
    // Vega for deep ITM is typically < 1.0 per 1M notional (vs ~100+ for ATM)
    assert!(
        greeks.vega < 5.0,
        "Deep ITM vega should be substantially reduced (forward-like behavior), got {}",
        greeks.vega
    );
}

#[test]
fn test_deep_otm_call_has_minimal_value() {
    // Arrange: Very deep OTM call (strike >> spot)
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 2.00; // Very deep OTM (spot = 1.20)

    let call = build_call_option(as_of, expiry, strike, 1_000_000.0);
    let market = build_market_context(as_of, MarketParams::atm());

    // Act
    let pv = call.value(&market, as_of).unwrap();
    let greeks = compute_greeks(&call, &market, as_of);

    // Assert: Value should be very small (strike=2.00 is 67% above spot=1.20)
    // For $1M notional, deep OTM 1Y call should be worth < $100
    assert!(
        pv.amount() < 100.0,
        "Deep OTM value should be near zero: {}",
        pv.amount()
    );
    assert!(pv.amount() >= 0.0, "Value should be non-negative");

    // Delta should be near zero (deep OTM call has near-zero probability of exercise)
    // For $1M notional call 67% OTM, delta << 1% of notional
    assert!(
        greeks.delta < 10_000.0,
        "Deep OTM delta should be near zero: {}",
        greeks.delta
    );
    assert!(greeks.delta >= 0.0, "Call delta should be non-negative");
}

#[test]
fn test_very_short_dated_option() {
    // Arrange: 1 day to expiry
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2024 - 01 - 02);
    let call = build_call_option(as_of, expiry, 1.20, 1_000_000.0);
    let market = build_market_context(as_of, MarketParams::atm());

    // Act
    let pv = call.value(&market, as_of).unwrap();
    let greeks = compute_greeks(&call, &market, as_of);

    // Assert: Should produce valid results
    assert!(
        pv.amount() > 0.0 && pv.amount().is_finite(),
        "Short dated PV should be positive and finite"
    );
    assert!(
        greeks.gamma >= 0.0 && greeks.gamma.is_finite(),
        "Short dated gamma should be finite"
    );

    // Theta should be large in absolute value (rapid decay)
    assert!(
        greeks.theta.abs() > 0.0,
        "Short dated theta should be non-zero"
    );
}

#[test]
fn test_at_expiry_boundary() {
    // Arrange: Valuing exactly at expiry with explicit entitled same-day cut (`Pending`).
    let expiry = date!(2024 - 01 - 01);
    let as_of = expiry;
    let strike = 1.20;
    let spot = 1.25;

    let mut call = build_call_option(expiry, expiry, strike, 1_000_000.0);
    let market = build_market_context(
        as_of,
        MarketParams {
            spot,
            ..Default::default()
        },
    );
    // Clean close returns 0.0 on expiry.
    assert_eq!(call.value(&market, as_of).unwrap().amount(), 0.0);

    // Explicit entitled cut returns intrinsic.
    call.delivery = finstack_quant_valuations_fx::fx_option::FxOptionDelivery::CashAtExpiry {
        position: finstack_quant_valuations_fx::fx_option::FxOptionPosition::Long,
        payment_date: None,
        observed_fixing: None,
        payment_status: Some(
            finstack_quant_valuations_core::instruments::PaymentDisposition::Pending,
        ),
    };
    let pv = call.value(&market, as_of).unwrap();
    assert_approx_eq(
        pv.amount(),
        50_000.0,
        1e-6,
        1e-6,
        "At expiry value = intrinsic",
    );
}

#[test]
fn test_past_expiry_is_zero() {
    // Arrange: Valuing after expiry
    let expiry = date!(2024 - 01 - 01);
    let as_of = date!(2024 - 01 - 15); // 2 weeks past expiry
    let strike = 1.20;
    let spot = 1.30;

    let call = build_call_option(expiry, expiry, strike, 1_000_000.0);
    let market = build_market_context(
        as_of,
        MarketParams {
            spot,
            ..Default::default()
        },
    );

    // Act
    let pv = call.value(&market, as_of).unwrap();

    assert_eq!(pv.amount(), 0.0);
}

#[test]
fn test_very_small_notional() {
    // Arrange: Tiny notional (1 unit)
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = build_call_option(as_of, expiry, 1.20, 1.0);
    let market = build_market_context(as_of, MarketParams::atm());

    // Act
    let pv = call.value(&market, as_of).unwrap();
    let greeks = compute_greeks(&call, &market, as_of);

    // Assert: Should scale correctly
    assert!(
        pv.amount() > 0.0 && pv.amount() < 1.0,
        "Small notional PV should be scaled"
    );
    assert!(
        greeks.delta.is_finite() && greeks.delta.abs() < 10.0,
        "Small notional delta scaled"
    );
}

#[test]
fn test_very_large_notional() {
    // Arrange: Huge notional (1 billion)
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = build_call_option(as_of, expiry, 1.20, 1_000_000_000.0);
    let market = build_market_context(as_of, MarketParams::atm());

    // Act
    let pv = call.value(&market, as_of).unwrap();
    let greeks = compute_greeks(&call, &market, as_of);

    // Assert: Should scale linearly without overflow
    assert!(
        pv.amount() > 1_000_000.0 && pv.amount().is_finite(),
        "Large notional PV should be scaled and finite"
    );
    assert!(
        greeks.delta.is_finite(),
        "Large notional delta should be finite"
    );
}

#[test]
fn test_negative_time_to_expiry_is_zero() {
    // Arrange: as_of after expiry
    let expiry = date!(2024 - 01 - 01);
    let as_of = date!(2024 - 06 - 01);
    let strike = 1.10;
    let spot = 1.20;

    let call = build_call_option(expiry, expiry, strike, 1_000_000.0);
    let market = build_market_context(
        as_of,
        MarketParams {
            spot,
            ..Default::default()
        },
    );

    // Act
    let pv = call.value(&market, as_of).unwrap();
    let greeks = compute_greeks(&call, &market, as_of);

    assert_eq!(pv.amount(), 0.0);
    assert_eq!(greeks.gamma, 0.0, "Expired gamma = 0");
}

#[test]
fn tiny_positive_spot_propagates_the_premium_range_error() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = build_call_option(as_of, expiry, 1.20, 1_000_000.0);
    let market = build_market_context(
        as_of,
        MarketParams {
            spot: 1e-10,
            ..Default::default()
        },
    );

    // MODELS-ANALYTIC-01 §8. At a positive spot and nonzero volatility
    // the call has a strictly positive premium below binary64 range.
    assert!(matches!(
        call.value(&market, as_of),
        Err(finstack_quant_core::Error::Internal(message))
            if message.contains("premium is outside the representable range")
    ));
}

#[test]
fn test_strike_zero_edge_case() {
    // FX-VANILLA-DELTA Clause 4: zero strike shortcut is removed; strike must be strictly positive.
    let mut call = build_call_option(
        date!(2024 - 01 - 01),
        date!(2025 - 01 - 01),
        1.20,
        1_000_000.0,
    );
    call.strike = 0.0;
    assert!(call.validate().is_err());
    let market = build_market_context(date!(2024 - 01 - 01), MarketParams::atm());
    assert!(call.value(&market, date!(2024 - 01 - 01)).is_err());
}

#[test]
fn test_put_type_with_various_moneyness() {
    // Arrange: Test puts across moneyness spectrum
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let spot = 1.20;

    // Deep ITM put
    let put_itm = build_put_option(as_of, expiry, 1.40, 1_000_000.0);
    // ATM put
    let put_atm = build_put_option(as_of, expiry, 1.20, 1_000_000.0);
    // OTM put
    let put_otm = build_put_option(as_of, expiry, 1.00, 1_000_000.0);

    let market = build_market_context(
        as_of,
        MarketParams {
            spot,
            ..Default::default()
        },
    );

    // Act
    let pv_itm = put_itm.value(&market, as_of).unwrap();
    let pv_atm = put_atm.value(&market, as_of).unwrap();
    let pv_otm = put_otm.value(&market, as_of).unwrap();

    // Assert: ITM > ATM > OTM
    assert!(pv_itm.amount() > pv_atm.amount(), "ITM put > ATM put");
    assert!(pv_atm.amount() > pv_otm.amount(), "ATM put > OTM put");
    assert!(pv_otm.amount() > 0.0, "OTM put has time value");
}

#[test]
fn physical_exercise_outcome_is_required_only_until_delivery() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_fx::fx_option::{FxOptionDelivery, FxOptionPosition};

    let expiry = date!(2026 - 12 - 07);
    let delivery = date!(2026 - 12 - 09);
    let settled = date!(2026 - 12 - 10);
    let option = build_call_option(expiry, expiry, 1.1, 1_000_000.0);
    let empty = MarketContext::new();
    use finstack_quant_valuations_core::pricer::PricingError;
    let price = |exercised, date, status| {
        let mut contract = option.clone();
        contract.delivery = FxOptionDelivery::Physical {
            date: delivery,
            position: FxOptionPosition::Long,
            exercised,
            payment_status: status,
        };
        contract.price_with_metrics(&empty, date, &[MetricId::Delta], Default::default())
    };
    for (date, status) in [
        (expiry, None),
        (
            delivery,
            Some(finstack_quant_valuations_core::instruments::PaymentDisposition::Pending),
        ),
    ] {
        let missing_status = price(None, date, status).expect_err("exercise confirmation required");
        assert!(missing_status.to_string().contains("confirmed exercise"));
        let error = price(Some(true), date, status)
            .expect_err("unsettled exchange requires USD discounting");
        assert!(
            matches!(error, PricingError::MissingMarketData { ref missing_id, .. }
            if missing_id == DOMESTIC_ID),
            "{error}"
        );
    }
    for (status, date) in [
        (Some(false), expiry),
        (Some(false), delivery),
        (None, delivery),
        (None, settled),
        (Some(false), settled),
        (Some(true), settled),
    ] {
        let result = price(status, date, None).expect("closed contract");
        assert_eq!(result.value.amount(), 0.0);
        assert_eq!(result.metric(MetricId::Delta), Some(0.0));
    }
}
