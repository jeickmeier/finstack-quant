//! Higher-order Greek references prepared offline with QuantLib 1.43
//! BlackCalculator for 100 shares. Charm and color use the annualized
//! one-day ACT/365F change in delta and gamma. Speed uses the symmetric
//! change in gamma at USD 99 and 101. The 5% tolerance covers discretization.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::SettlementType;
use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
use finstack_quant_valuations_equity::equity_option::EquityOption;
use std::sync::Arc;
use time::macros::date;

const HIGHER_ORDER_GREEK_REL_TOLERANCE: f64 = 0.05;

fn create_test_option(expiry: Date, strike: f64, option_type: OptionType) -> EquityOption {
    EquityOption {
        id: "TEST_OPTION".into(),
        underlying_ticker: "AAPL".to_string(),
        strike,
        option_type,
        exercise_style: ExerciseStyle::European,
        expiry,
        payment_date: None,
        quantity: 100.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        settlement: SettlementType::Cash,
        exercise: None,
        discount_curve_id: "USD-OIS".into(),
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL_VOL".into(),
        div_yield_id: Some("AAPL_DIV".into()),
        discrete_dividends: Vec::new(),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        exercise_dates: None,
        attributes: Default::default(),
    }
}

fn metric_value(
    option: &EquityOption,
    market: &MarketContext,
    as_of: Date,
    metric: MetricId,
) -> f64 {
    let pv = option.value(market, as_of).unwrap();
    let mut context = MetricContext::new(
        Arc::new(option.clone()),
        Arc::new(market.clone()),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let results = finstack_quant_valuations_equity::EQUITY
        .metrics()
        .compute(std::slice::from_ref(&metric), &mut context)
        .unwrap_or_else(|error| panic!("{metric} computation failed: {error}"));
    let value = *results
        .get(&metric)
        .unwrap_or_else(|| panic!("{metric} was omitted from metric results"));
    assert!(value.is_finite(), "{metric} should be finite, got {value}");
    value
}

fn assert_matches_finite_difference(metric: &str, actual: f64, expected: f64) {
    assert!(
        expected.is_finite(),
        "{metric} finite-difference reference should be finite, got {expected}"
    );
    let scaled_error = (actual - expected).abs() / expected.abs().max(1e-8);
    assert!(
        scaled_error < HIGHER_ORDER_GREEK_REL_TOLERANCE,
        "{metric} should match its finite-difference reference within {:.1}%: metric={actual}, fd={expected}, scaled_error={:.2}%",
        HIGHER_ORDER_GREEK_REL_TOLERANCE * 100.0,
        scaled_error * 100.0,
    );
}

fn create_market_context(
    as_of: Date,
    spot: f64,
    vol: f64,
    rate: f64,
    div_yield: f64,
) -> MarketContext {
    let disc_curve = DiscountCurve::flat("USD-OIS", as_of, rate, DayCount::Act365F).unwrap();
    let vol_surface = VolSurface::builder("AAPL_VOL")
        .expiry_clock(finstack_quant_valuations_test_support::volatility::act365f_clock(as_of))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 0.5, 1.0, 2.0])
        .secondary_values(&[80.0, 90.0, 100.0, 110.0, 120.0])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .build()
        .unwrap();

    MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_price(
            "AAPL",
            MarketScalar::price(Money::new(spot, Currency::USD).expect("valid money fixture")),
        )
        .insert_price(
            "AAPL_DIV",
            MarketScalar::unitless(div_yield).expect("valid scalar"),
        )
}

#[test]
fn test_charm_equals_delta_decay() {
    // Charm = ∂Δ/∂t should equal finite difference of delta with time
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 100.0;
    let spot = 100.0;

    let option = create_test_option(expiry, strike, OptionType::Call);
    let market = create_market_context(as_of, spot, 0.25, 0.05, 0.02);

    let charm = metric_value(&option, &market, as_of, MetricId::Charm);
    assert_matches_finite_difference("Charm", charm, -3.47513804437621);
}

#[test]
fn test_color_equals_gamma_decay() {
    // Color = ∂Γ/∂t should equal finite difference of gamma with time
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 100.0;
    let spot = 100.0;

    let option = create_test_option(expiry, strike, OptionType::Call);
    let market = create_market_context(as_of, spot, 0.25, 0.05, 0.02);

    let color = metric_value(&option, &market, as_of, MetricId::Color);
    assert_matches_finite_difference("Color", color, 0.833212004717915);
}

#[test]
fn test_speed_equals_gamma_convexity() {
    // Speed = ∂Γ/∂S should equal finite difference of gamma with spot
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 100.0;
    let spot = 100.0;

    let option = create_test_option(expiry, strike, OptionType::Call);
    let market = create_market_context(as_of, spot, 0.25, 0.05, 0.02);

    let speed = metric_value(&option, &market, as_of, MetricId::Speed);
    assert_matches_finite_difference("Speed", speed, -0.0299795943101572);
}

// NOTE: Sign convention tests for Gamma and Vega (non-negativity for long positions)
// are located in sign_conventions.rs to avoid duplication. This module focuses on
// mathematical relationships between Greeks (e.g., Charm = ∂Δ/∂t, Speed = ∂Γ/∂S).
