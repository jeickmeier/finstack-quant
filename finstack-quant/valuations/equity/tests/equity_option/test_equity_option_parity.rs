//! QuantLib 1.43 BlackCalculator references, prepared offline for one share
//! with one ACT/365F year and continuous interest and dividend yields.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::types::Attributes;
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations_core::instruments::{Instrument, SettlementType};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_equity::equity_option::EquityOption;
use time::Month;

// Test parameters matching the known BS reference value
const SPOT: f64 = 100.0;
const STRIKE: f64 = 100.0;
const RATE: f64 = 0.05;
const DIV_YIELD: f64 = 0.02;
const VOL: f64 = 0.20;
const EXPECTED_CALL_PRICE: f64 = 9.22700550815406;
const EXPECTED_PUT_PRICE: f64 = 6.33008062754992;
// The production price and Greeks are the same Black-Scholes closed form on
// the same inputs (365 ACT/365F days, flat continuous 5% and 2%), so they
// differ from the references only by double-precision rounding of the normal
// CDF and exponentials. USD 1e-9 per share (and per unit of spot for the
// Greeks) is about 1e-10 relative, well above that rounding and far below
// any convention difference (one day of accrual moves the price by ~1e-2).
const CLOSED_FORM_TOL: f64 = 1e-9;

fn create_market(as_of: Date) -> MarketContext {
    let disc_curve = DiscountCurve::flat("USD-OIS", as_of, RATE, DayCount::Act365F).unwrap();
    let vol_surface = VolSurface::builder("SPOT_VOL")
        .expiry_clock(finstack_quant_valuations_test_support::volatility::act365f_clock(as_of))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.5, 1.0, 2.0])
        .secondary_values(&[80.0, 100.0, 120.0])
        .row(&[VOL, VOL, VOL])
        .row(&[VOL, VOL, VOL])
        .row(&[VOL, VOL, VOL])
        .build()
        .expect("vol surface should build");

    MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_price("SPOT", MarketScalar::unitless(SPOT).expect("valid scalar"))
        .insert_price(
            "SPOT_DIV",
            MarketScalar::unitless(DIV_YIELD).expect("valid scalar"),
        )
}

fn create_option(expiry: Date, option_type: OptionType) -> EquityOption {
    EquityOption {
        id: "EQ-OPT-PARITY".into(),
        underlying_ticker: "TEST".to_string(),
        strike: STRIKE,
        option_type,
        exercise_style: ExerciseStyle::European,
        expiry,
        payment_date: None,
        quantity: 1.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        settlement: SettlementType::Cash,
        exercise: None,
        discount_curve_id: "USD-OIS".into(),
        spot_id: "SPOT".into(),
        vol_surface_id: "SPOT_VOL".into(),
        div_yield_id: Some("SPOT_DIV".into()),
        discrete_dividends: Vec::new(),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        exercise_dates: None,
        attributes: Attributes::new(),
    }
}

/// Test: BS call price matches known reference value.
#[test]
fn test_bs_call_price_matches_reference() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let expiry = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");

    let market = create_market(as_of);
    let call = create_option(expiry, OptionType::Call);

    let pv = call.value(&market, as_of).expect("pricing should succeed");

    // Contract size is 1, so PV = per-unit price
    let price = pv.amount();

    assert!(
        (price - EXPECTED_CALL_PRICE).abs() < CLOSED_FORM_TOL,
        "BS call price should match reference. Expected {EXPECTED_CALL_PRICE}, got {price}"
    );
}

/// Test: Put-call parity: C - P = S×e^{-qT} - K×e^{-rT}
///
/// This is a fundamental no-arbitrage relationship that must hold for
/// European options regardless of the volatility model.
#[test]
fn test_put_call_parity() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let expiry = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");

    let market = create_market(as_of);
    let call = create_option(expiry, OptionType::Call);
    let put = create_option(expiry, OptionType::Put);

    let call_pv = call
        .value(&market, as_of)
        .expect("call pricing should succeed")
        .amount();
    let put_pv = put
        .value(&market, as_of)
        .expect("put pricing should succeed")
        .amount();

    assert!(
        (call_pv - EXPECTED_CALL_PRICE).abs() < CLOSED_FORM_TOL,
        "call {call_pv}"
    );
    assert!(
        (put_pv - EXPECTED_PUT_PRICE).abs() < CLOSED_FORM_TOL,
        "put {put_pv}"
    );
}

#[test]
fn test_delta_values() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let expiry = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");

    let market = create_market(as_of);
    let call = create_option(expiry, OptionType::Call);
    let put = create_option(expiry, OptionType::Put);

    let call_metrics = vec![MetricId::Delta];
    let put_metrics = vec![MetricId::Delta];

    let call_result = call
        .price_with_metrics(
            &market,
            as_of,
            &call_metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("call metrics should succeed");
    let put_result = put
        .price_with_metrics(
            &market,
            as_of,
            &put_metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("put metrics should succeed");

    let call_delta = call_result.get_measures()[&MetricId::Delta];
    let put_delta = put_result.get_measures()[&MetricId::Delta];
    assert!(
        (call_delta - 0.586851146134765).abs() < CLOSED_FORM_TOL,
        "call delta {call_delta}"
    );
    assert!(
        (put_delta - (-0.393347527171991)).abs() < CLOSED_FORM_TOL,
        "put delta {put_delta}"
    );
}

/// Test: Call gamma equals put gamma.
///
/// This is a fundamental BS property: gamma is the same for calls and puts
/// with the same strike and expiry.
#[test]
fn test_gamma_call_equals_put() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let expiry = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");

    let market = create_market(as_of);
    let call = create_option(expiry, OptionType::Call);
    let put = create_option(expiry, OptionType::Put);

    let metrics = vec![MetricId::Gamma];

    let call_result = call
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("call metrics should succeed");
    let put_result = put
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("put metrics should succeed");

    let call_gamma = call_result.get_measures()[&MetricId::Gamma];
    let put_gamma = put_result.get_measures()[&MetricId::Gamma];
    let expected = 0.0189505787550087;
    for gamma in [call_gamma, put_gamma] {
        assert!(
            (gamma - expected).abs() < CLOSED_FORM_TOL,
            "gamma {gamma}, expected {expected}"
        );
    }
    // Calls and puts on the same strike and expiry share one gamma.
    assert!(
        (call_gamma - put_gamma).abs() < 1e-12,
        "call gamma {call_gamma} vs put gamma {put_gamma}"
    );
}

/// Test: Option prices are non-negative.
#[test]
fn test_option_prices_non_negative() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let expiry = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");

    let market = create_market(as_of);

    for option_type in [OptionType::Call, OptionType::Put] {
        let opt = create_option(expiry, option_type);
        let pv = opt.value(&market, as_of).expect("pricing should succeed");
        assert!(
            pv.amount() >= 0.0,
            "{:?} price should be non-negative, got {:.4}",
            option_type,
            pv.amount()
        );
    }
}
