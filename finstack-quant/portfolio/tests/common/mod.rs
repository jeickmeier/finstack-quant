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
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use std::sync::Arc;
mod fixed_trade;
mod markets;
pub use fixed_trade::FixedTrade;
pub use markets::{
    base_date, build_test_market_at, market_with_usd, sensitivity_market, sensitivity_spot_market,
};

/// A live mixed-basis composite. Its market admits PV, but DV01
/// cannot aggregate workout-yield risk with direct curve risk.
pub(crate) fn incompatible_book_leg()
-> finstack_quant_valuations::instruments::composite::CompositeInstrument {
    crate::composite_valuation::deposit_and_bullet_with_issue(base_date(), true)
}
pub(crate) fn mixed_market() -> MarketContext {
    MarketContext::new()
        .insert(
            DiscountCurve::flat(
                "USD-OIS",
                base_date(),
                0.04,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .unwrap(),
        )
        .unwrap()
        .insert(
            DiscountCurve::flat(
                "USD",
                base_date(),
                0.0,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .unwrap(),
        )
        .unwrap()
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

/// Continuous ACT/365F USD curve, rate in decimal units.
pub fn market_with_usd_at_rate(rate: f64) -> MarketContext {
    MarketContext::new()
        .insert(
            DiscountCurve::flat(
                "USD",
                base_date(),
                rate,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .expect("USD curve"),
        )
        .expect("USD market")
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

/// Explicit EUR/USD quote with a distinct USD/JPY cross.
pub(crate) fn fx_matrix(rate: f64) -> FxMatrix {
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[
            (Currency::EUR, Currency::USD, rate),
            (Currency::USD, Currency::JPY, 150.0),
        ])
        .unwrap();
    FxMatrix::new(provider, Some(Currency::USD))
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
    let market = MarketContext::new().insert_fx(fx_matrix(1.10));
    fx_curves(market)
}
pub(crate) fn fx_curves(mut market: MarketContext) -> finstack_quant_core::Result<MarketContext> {
    for id in ["JPY", "EUR", "USD"] {
        market = market.insert(DiscountCurve::flat(
            id,
            base_date(),
            0.0,
            finstack_quant_core::dates::DayCount::Act365F,
        )?)?;
    }
    Ok(market)
}
pub(crate) fn eur_forward(
    id: &str,
    quote: Currency,
    amount: i64,
    rate: f64,
) -> finstack_quant_valuations::instruments::fx::fx_forward::FxForward {
    use finstack_quant_valuations::instruments::fx::{FxSpotBasis, fx_forward::FxForward};
    FxForward::builder()
        .id(id.into())
        .spot_basis(FxSpotBasis::Cash)
        .base_currency(Currency::EUR)
        .quote_currency(quote)
        .maturity(time::macros::date!(2026 - 01 - 05))
        .contract_rate(rate)
        .notional(finstack_quant_core::money::Money::from((
            amount,
            Currency::EUR,
        )))
        .domestic_discount_curve_id(quote.to_string().into())
        .foreign_discount_curve_id("EUR".into())
        .attributes(Default::default())
        .build()
        .unwrap()
}
#[test]
fn quote_directions_and_missing_pair() {
    use finstack_quant_core::money::fx::{FxConversionPolicy, FxQuery};
    let matrix = fx_matrix(1.25);
    let q = |from, to| {
        matrix.rate(FxQuery::new(
            from,
            to,
            base_date(),
            FxConversionPolicy::CashflowDate,
        ))
    };
    assert_eq!(q(Currency::EUR, Currency::USD).unwrap().rate, 1.25);
    assert_eq!(q(Currency::USD, Currency::EUR).unwrap().rate, 0.8);
    assert_eq!(q(Currency::EUR, Currency::JPY).unwrap().rate, 187.5);
    assert!(q(Currency::GBP, Currency::JPY).is_err());
}

/// One bp for each curve, one relative percent for spot and FX, and one absolute vol point.
pub(crate) fn one_unit_bumps() -> finstack_quant_factor::BumpSizeConfig {
    finstack_quant_factor::BumpSizeConfig {
        rates_bp: Some(1.0),
        credit_bp: Some(1.0),
        equity_pct: Some(1.0),
        fx_pct: Some(1.0),
        vol_points: Some(1.0),
        overrides: Default::default(),
    }
}
