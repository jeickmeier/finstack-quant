//! Common test utilities and fixtures for portfolio integration tests.
//!
//! This module provides shared testing infrastructure including helper functions
//! for creating market contexts, discount curves, and FX providers used across
//! multiple test files.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::fx::{FxConversionPolicy, FxMatrix, FxProvider, SimpleFxProvider};
use std::sync::Arc;
mod markets;
pub use markets::{
    base_date, build_test_market_at, market_with_usd, sensitivity_market, sensitivity_spot_market,
};

/// Simulate an isolated metric failure after a test instrument has admitted PV.
pub(crate) fn failed_metric_batch(
    mut result: finstack_quant_valuations::results::ValuationResult,
    metrics: &[finstack_quant_valuations::metrics::MetricId],
    options: &finstack_quant_valuations::instruments::PricingOptions,
    message: String,
) -> Result<
    finstack_quant_valuations::results::ValuationResult,
    finstack_quant_valuations::pricer::PricingError,
> {
    if !options.retain_base_on_metric_failure {
        return Err(finstack_quant_core::Error::Validation(message).into());
    }
    result.metric_failure = Some(Box::new(
        finstack_quant_valuations::results::MetricFailure {
            metric_id: Some(metrics[0].clone()),
            withheld_metrics: metrics[1..].to_vec(),
            cause: finstack_quant_core::ErrorKind::Validation,
            message,
        },
    ));
    Ok(result)
}

// Discount Curves

/// Build a flat EUR discount curve (DF=1.0 at all tenors).
fn eur_curve() -> DiscountCurve {
    DiscountCurve::builder("EUR")
        .base_date(base_date())
        .knots(vec![(0.0, 1.0), (1.0, 1.0), (5.0, 1.0)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat EUR curve should build")
}

/// Create a USD discount curve with a flat rate in basis points.
///
/// DF(t) = exp(-rate * t) where rate = bp / 10000
pub fn usd_curve_at_rate(rate_bp: f64) -> DiscountCurve {
    let rate = rate_bp / 10000.0;
    DiscountCurve::builder("USD")
        .base_date(base_date())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots(vec![
            (0.0, 1.0),
            (1.0, (-rate * 1.0_f64).exp()),
            (5.0, (-rate * 5.0_f64).exp()),
        ])
        .interp(InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("USD curve at rate should build")
}

// Market Contexts

/// Create a market context with USD curve at a specific rate level (in basis points).
pub fn market_with_usd_at_rate(rate_bp: f64) -> MarketContext {
    MarketContext::new()
        .insert(usd_curve_at_rate(rate_bp))
        .expect("insert market curve")
}

/// Create a market context with a flat EUR discount curve.
pub fn market_with_eur() -> MarketContext {
    MarketContext::new()
        .insert(eur_curve())
        .expect("insert market curve")
}

/// Create a market context with EUR curve and an FX matrix at the given rate.
pub fn market_with_eur_and_fx(rate: f64) -> MarketContext {
    market_with_eur().insert_fx(fx_matrix(rate))
}

// FX Infrastructure

/// Simple FX provider that returns a static rate for any currency pair.
pub struct StaticFx {
    /// Static exchange rate returned for every requested currency pair.
    pub rate: f64,
}

impl FxProvider for StaticFx {
    fn rate(
        &self,
        _from: Currency,
        _to: Currency,
        _on: Date,
        _policy: FxConversionPolicy,
    ) -> finstack_quant_core::Result<f64> {
        Ok(self.rate)
    }
}

/// Build an FX matrix with a static rate provider.
fn fx_matrix(rate: f64) -> FxMatrix {
    FxMatrix::new(Arc::new(StaticFx { rate }), None)
}

/// Create a market context with a flat USD curve and an FX matrix at the given rate.
pub fn market_with_usd_and_fx(rate: f64) -> MarketContext {
    market_with_usd().insert_fx(fx_matrix(rate))
}

/// Attach an independent USD curve for selective sensitivity repricing.
pub fn with_other_curve(
    market: MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<MarketContext> {
    let other_curve = DiscountCurve::builder("USD-OTHER")
        .base_date(as_of)
        .interp(InterpStyle::MonotoneConvex)
        .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.75), (10.0, 0.55)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()?;
    market.insert(other_curve)
}

/// A triangulated EUR/USD/JPY market for cross-rate sensitivity tests.
pub fn test_fx_market() -> finstack_quant_core::Result<MarketContext> {
    let provider = Arc::new(SimpleFxProvider::new());
    provider.set_quotes(&[
        (Currency::EUR, Currency::USD, 1.10),
        (Currency::USD, Currency::JPY, 150.0),
    ])?;
    Ok(MarketContext::new().insert_fx(FxMatrix::new(provider, Some(Currency::USD))))
}
