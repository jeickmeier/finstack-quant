//! Shared fixtures and utilities for FX Spot tests.

use finstack_quant_core::{
    currency::Currency,
    dates::Date,
    market_data::{context::MarketContext, term_structures::DiscountCurve},
    math::interp::InterpStyle,
    money::Money,
    money::fx::{FxMatrix, SimpleFxProvider},
    types::InstrumentId,
};
pub use finstack_quant_test_utils::assert::approx_eq;
use finstack_quant_valuations_core::{
    instruments::Instrument, metrics::MetricId, pricer::PricingError,
};
use finstack_quant_valuations_fx::fx_spot::{FxSpot, FxSpotBuilder};
pub use finstack_quant_valuations_test_support::date::date as d;
use std::sync::Arc;

/// Supply only USD crosses. The production matrix owns inversion and triangulation.
fn usd_matrix() -> FxMatrix {
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[
            (Currency::EUR, Currency::USD, 1.20),
            (Currency::GBP, Currency::USD, 1.40),
            (Currency::USD, Currency::JPY, 110.0),
        ])
        .expect("USD crosses");
    FxMatrix::new(Arc::new(provider), Some(Currency::USD))
}

/// Standard test date
pub fn test_date() -> Date {
    d(2025, 1, 15)
}

/// Standard settlement date (T+2 after `test_date()`).
pub fn default_settlement_date() -> Date {
    d(2025, 1, 17)
}

/// One euro with a fixed T+2 settlement date and booked contract rate 1.10.
pub(super) fn eurusd_builder() -> FxSpotBuilder {
    FxSpot::builder()
        .id(InstrumentId::new("EURUSD"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .settlement_date(default_settlement_date())
        .notional(Money::from((1_i64, Currency::EUR)))
        .contract_rate(1.10)
        .base_calendar_id_opt(Some("weekends_only".into()))
        .quote_calendar_id_opt(Some("weekends_only".into()))
}

/// Create a simple EURUSD FX spot booked at 1.10.
pub fn sample_eurusd() -> FxSpot {
    eurusd_builder().build().expect("valid FX spot")
}

/// Create EURUSD with explicit notional and market spot override (booked at 1.10).
pub fn eurusd_with_notional(notional: f64, rate: f64) -> FxSpot {
    FxSpot {
        notional: Money::new(notional, Currency::EUR).expect("valid money fixture"),
        quoted_spot: Some(rate),
        ..sample_eurusd()
    }
}

/// Create GBPUSD FX spot booked at 1.35.
pub fn sample_gbpusd() -> FxSpot {
    FxSpot::builder()
        .id(InstrumentId::new("GBPUSD"))
        .base_currency(Currency::GBP)
        .quote_currency(Currency::USD)
        .settlement_date(default_settlement_date())
        .notional(Money::from((1_i64, Currency::GBP)))
        .contract_rate(1.35)
        .base_calendar_id_opt(Some("weekends_only".into()))
        .quote_calendar_id_opt(Some("weekends_only".into()))
        .build()
        .expect("valid FX spot")
}

/// Create USDJPY FX spot booked at 108.0.
pub fn sample_usdjpy() -> FxSpot {
    FxSpot::builder()
        .id(InstrumentId::new("USDJPY"))
        .base_currency(Currency::USD)
        .quote_currency(Currency::JPY)
        .settlement_date(default_settlement_date())
        .notional(Money::from((1_i64, Currency::USD)))
        .contract_rate(108.0)
        .base_calendar_id_opt(Some("weekends_only".into()))
        .quote_calendar_id_opt(Some("weekends_only".into()))
        .build()
        .expect("valid FX spot")
}

/// Create a market context with FX matrix
pub fn market_with_fx_matrix() -> MarketContext {
    MarketContext::new().insert_fx(usd_matrix())
}

/// Create market context with discount curves
#[allow(dead_code)]
pub fn market_with_curves() -> MarketContext {
    let as_of = test_date();

    let eur_curve = DiscountCurve::builder("EUR.OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (10.0, 0.98)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let usd_curve = DiscountCurve::builder("USD.OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (10.0, 0.975)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    MarketContext::new()
        .insert(eur_curve)
        .expect("insert market curve")
        .insert(usd_curve)
        .expect("insert market curve")
}

/// Create comprehensive market context with both curves and FX
pub fn market_full() -> MarketContext {
    let as_of = test_date();
    let eur_curve = DiscountCurve::builder("EUR.OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.998), (10.0, 0.98)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let usd_curve = DiscountCurve::builder("USD.OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.9975), (10.0, 0.975)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    MarketContext::new()
        .insert_fx(usd_matrix())
        .insert(eur_curve)
        .expect("insert market curve")
        .insert(usd_curve)
        .expect("insert market curve")
}

/// Floating-point comparison tolerance
pub const EPSILON: f64 = 1e-10;
pub const LARGE_EPSILON: f64 = 1e-6;

/// Calculate one FX spot metric through the production registry.
pub fn calculate_metric(fx: &FxSpot, as_of: Date, metric: MetricId) -> Result<f64, PricingError> {
    let result = fx.price_with_metrics(
        &MarketContext::new(),
        as_of,
        std::slice::from_ref(&metric),
        Default::default(),
    )?;
    Ok(result.metric(metric).expect("requested metric"))
}
