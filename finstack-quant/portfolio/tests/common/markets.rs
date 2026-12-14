//! Market fixtures shared by unit and integration tests.

use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use time::macros::date;

/// Standard base date used across portfolio tests.
pub fn base_date() -> Date {
    date!(2024 - 01 - 01)
}

/// Build a test market context with a flat USD discount curve.
///
/// Discount factors are 1.0 at every tenor.
pub fn market_with_usd() -> MarketContext {
    let curve = DiscountCurve::builder("USD")
        .base_date(base_date())
        .knots(vec![(0.0, 1.0), (1.0, 1.0), (5.0, 1.0)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("test curve should build");

    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// Build a test market context with a USD-OIS curve at a specified as-of date.
///
/// This variant allows tests to specify a custom valuation date while still
/// using a simple downward-sloping curve for realistic discounting behavior.
pub fn build_test_market_at(as_of: Date) -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (1.0, 0.98), (5.0, 0.90)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("test curve should build");

    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// USD-OIS market for sensitivity calculations.
pub fn sensitivity_market(as_of: Date) -> Result<MarketContext> {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .interp(InterpStyle::MonotoneConvex)
        .knots([(0.0, 1.0), (1.0, 0.97), (5.0, 0.80), (10.0, 0.60)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()?;
    Ok(MarketContext::new()
        .insert(curve)
        .expect("insert market curve"))
}

/// USD-OIS and equity spot inputs for testing market bumps.
pub fn sensitivity_spot_market(as_of: Date) -> Result<MarketContext> {
    Ok(sensitivity_market(as_of)?
        .insert_price("SPOT", MarketScalar::unitless(100.0).expect("valid scalar")))
}
