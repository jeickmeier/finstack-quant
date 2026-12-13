//! Shared fixtures and utilities for FX Spot tests.

use finstack_quant_core::FxHashMap;
use finstack_quant_core::{
    currency::Currency,
    dates::Date,
    market_data::{context::MarketContext, term_structures::DiscountCurve},
    math::interp::InterpStyle,
    money::Money,
    money::fx::{FxConversionPolicy, FxMatrix, FxProvider},
    types::InstrumentId,
};
pub use finstack_quant_test_utils::assert::approx_eq;
use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
use finstack_quant_valuations_fx::fx_spot::{FxSpot, FxSpotBuilder};
use std::sync::Arc;
use time::Month;

/// Mock FX provider for testing.
#[derive(Clone)]
pub struct MockFxProvider {
    pub rates: FxHashMap<(Currency, Currency), f64>,
}

impl MockFxProvider {
    /// Create with standard rates
    pub fn standard() -> Self {
        let mut rates = FxHashMap::default();
        rates.insert((Currency::EUR, Currency::USD), 1.20);
        rates.insert((Currency::GBP, Currency::USD), 1.40);
        rates.insert((Currency::USD, Currency::JPY), 110.0);
        rates.insert((Currency::EUR, Currency::GBP), 1.20 / 1.40);
        Self { rates }
    }
}

impl FxProvider for MockFxProvider {
    fn rate(
        &self,
        from: Currency,
        to: Currency,
        _on: Date,
        _policy: FxConversionPolicy,
    ) -> finstack_quant_core::Result<f64> {
        if let Some(&rate) = self.rates.get(&(from, to)) {
            return Ok(rate);
        }
        // Try inverse
        if let Some(&rate) = self.rates.get(&(to, from)) {
            return Ok(1.0 / rate);
        }
        Err(finstack_quant_core::Error::Internal(
            "test FX provider missing requested currency pair".into(),
        ))
    }
}

/// Helper to create Date from year, month, day
pub fn d(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).unwrap(), day).unwrap()
}

/// Standard test date
pub fn test_date() -> Date {
    d(2025, 1, 15)
}

/// One euro with a two-business-day settlement lag and weekends-only calendars.
pub(super) fn eurusd_builder() -> FxSpotBuilder {
    FxSpot::builder()
        .id(InstrumentId::new("EURUSD"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .notional(Money::from((1_i64, Currency::EUR)))
        .settlement_days(2)
        .base_calendar_id("weekends_only".into())
        .quote_calendar_id("weekends_only".into())
}

/// Create a simple EURUSD FX spot
pub fn sample_eurusd() -> FxSpot {
    eurusd_builder().build().expect("valid FX spot")
}

/// Create EURUSD with explicit notional and rate
pub fn eurusd_with_notional(notional: f64, rate: f64) -> FxSpot {
    FxSpot {
        notional: Money::new(notional, Currency::EUR).expect("valid money fixture"),
        quoted_spot: Some(rate),
        ..sample_eurusd()
    }
}

/// Create GBPUSD FX spot
pub fn sample_gbpusd() -> FxSpot {
    FxSpot::builder()
        .id(InstrumentId::new("GBPUSD"))
        .base_currency(Currency::GBP)
        .quote_currency(Currency::USD)
        .notional(Money::from((1_i64, Currency::GBP)))
        .settlement_days(2)
        .base_calendar_id("weekends_only".into())
        .quote_calendar_id("weekends_only".into())
        .build()
        .expect("valid FX spot")
}

/// Create USDJPY FX spot
pub fn sample_usdjpy() -> FxSpot {
    FxSpot::builder()
        .id(InstrumentId::new("USDJPY"))
        .base_currency(Currency::USD)
        .quote_currency(Currency::JPY)
        .notional(Money::from((1_i64, Currency::USD)))
        .settlement_days(2)
        .base_calendar_id("weekends_only".into())
        .quote_calendar_id("weekends_only".into())
        .build()
        .expect("valid FX spot")
}

/// Create a market context with FX matrix
pub fn market_with_fx_matrix() -> MarketContext {
    let provider = MockFxProvider::standard();
    let fx_matrix = FxMatrix::new(Arc::new(provider), None);

    MarketContext::new().insert_fx(fx_matrix)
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
    let provider = MockFxProvider::standard();
    let fx_matrix = FxMatrix::new(Arc::new(provider), None);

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
        .insert_fx(fx_matrix)
        .insert(eur_curve)
        .expect("insert market curve")
        .insert(usd_curve)
        .expect("insert market curve")
}

/// Floating-point comparison tolerance
pub const EPSILON: f64 = 1e-10;
pub const LARGE_EPSILON: f64 = 1e-6;

/// Calculate one FX spot metric through the production registry.
pub fn calculate_metric(
    context: &mut MetricContext,
    metric: MetricId,
) -> finstack_quant_core::Result<f64> {
    finstack_quant_valuations_fx::FX
        .metrics()
        .compute(std::slice::from_ref(&metric), context)?
        .get(&metric)
        .copied()
        .ok_or_else(|| {
            finstack_quant_core::Error::Internal("registered metric result missing".into())
        })
}
