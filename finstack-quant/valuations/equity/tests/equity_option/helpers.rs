//! Shared test helpers and utilities for equity option tests.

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
pub use finstack_quant_test_utils::assert::{approx_eq, in_range};
use finstack_quant_valuations_core::instruments::SettlementType;
use finstack_quant_valuations_equity::equity_option::EquityOption;

/// Standard curve IDs
pub const DISC_ID: &str = "USD_DISC";
pub const SPOT_ID: &str = "AAPL";
pub const VOL_ID: &str = "AAPL_VOL";
pub const DIV_ID: &str = "AAPL_DIV";

pub const TIGHT_TOL: f64 = 1e-10;
pub const LOOSE_TOL: f64 = 1e-3;

/// Build a flat discount curve with constant zero rate
pub fn build_flat_discount_curve(rate: f64, base_date: Date, curve_id: &str) -> DiscountCurve {
    finstack_quant_valuations_test_support::discount_forward_curves::flat_discount(
        curve_id,
        base_date,
        rate,
        DayCount::Act365F,
    )
}

/// Build a flat volatility surface (same vol for all strikes/expiries) with an ACT/365F expiry clock.
pub fn build_flat_vol_surface(vol: f64, base_date: Date, vol_surface_id: &str) -> VolSurface {
    finstack_quant_valuations_test_support::volatility::flat_vol_surface(
        vol_surface_id,
        &[0.25, 0.5, 1.0, 2.0, 5.0],
        &[50.0, 80.0, 100.0, 120.0, 150.0],
        vol,
        Some(finstack_quant_valuations_test_support::volatility::act365f_clock(base_date)),
    )
}

/// Build a smile vol surface (higher vol at wings)
pub fn build_smile_vol_surface(base_date: Date, vol_surface_id: &str) -> VolSurface {
    let expiries = [0.25, 0.5, 1.0, 2.0];
    let strikes = [70.0, 90.0, 100.0, 110.0, 130.0];

    VolSurface::builder(vol_surface_id)
        .expiry_clock(finstack_quant_valuations_test_support::volatility::act365f_clock(base_date))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&expiries)
        .secondary_values(&strikes)
        .row(&[0.35, 0.28, 0.25, 0.28, 0.35]) // 3M
        .row(&[0.34, 0.27, 0.25, 0.27, 0.34]) // 6M
        .row(&[0.33, 0.26, 0.24, 0.26, 0.33]) // 1Y
        .row(&[0.32, 0.25, 0.23, 0.25, 0.32]) // 2Y
        .build()
        .unwrap()
}

/// Create a standard European call option
pub fn create_call(_as_of: Date, expiry: Date, strike: f64) -> EquityOption {
    let mut instrument_pricing_overrides =
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default();
    instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    EquityOption {
        id: "EQ_CALL_TEST".into(),
        underlying_ticker: SPOT_ID.into(),
        strike,
        option_type: OptionType::Call,
        exercise_style: ExerciseStyle::European,
        expiry,
        payment_date: None,
        quantity: 100.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        settlement: SettlementType::Cash,
        exercise: None,
        discount_curve_id: DISC_ID.into(),
        spot_id: SPOT_ID.into(),
        vol_surface_id: VOL_ID.into(),
        div_yield_id: Some(DIV_ID.into()),
        discrete_dividends: Vec::new(),
        instrument_pricing_overrides,
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        exercise_dates: None,
        attributes: Default::default(),
    }
}

/// Create a standard European put option
pub fn create_put(_as_of: Date, expiry: Date, strike: f64) -> EquityOption {
    let mut instrument_pricing_overrides =
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default();
    instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    EquityOption {
        id: "EQ_PUT_TEST".into(),
        underlying_ticker: SPOT_ID.into(),
        strike,
        option_type: OptionType::Put,
        exercise_style: ExerciseStyle::European,
        expiry,
        payment_date: None,
        quantity: 100.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        settlement: SettlementType::Cash,
        exercise: None,
        discount_curve_id: DISC_ID.into(),
        spot_id: SPOT_ID.into(),
        vol_surface_id: VOL_ID.into(),
        div_yield_id: Some(DIV_ID.into()),
        discrete_dividends: Vec::new(),
        instrument_pricing_overrides,
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        exercise_dates: None,
        attributes: Default::default(),
    }
}

/// Create a standard market context with flat curves
pub fn build_standard_market(
    as_of: Date,
    spot: f64,
    vol: f64,
    rate: f64,
    div_yield: f64,
) -> MarketContext {
    let disc_curve = build_flat_discount_curve(rate, as_of, DISC_ID);
    let vol_surface = build_flat_vol_surface(vol, as_of, VOL_ID);

    MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_price(
            SPOT_ID,
            MarketScalar::price(Money::new(spot, Currency::USD).expect("valid money fixture")),
        )
        .insert_price(
            DIV_ID,
            MarketScalar::unitless(div_yield).expect("valid scalar"),
        )
}

/// Create a market context with vol smile
pub fn build_smile_market(as_of: Date, spot: f64, rate: f64, div_yield: f64) -> MarketContext {
    let disc_curve = build_flat_discount_curve(rate, as_of, DISC_ID);
    let vol_surface = build_smile_vol_surface(as_of, VOL_ID);

    MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_price(
            SPOT_ID,
            MarketScalar::price(Money::new(spot, Currency::USD).expect("valid money fixture")),
        )
        .insert_price(
            DIV_ID,
            MarketScalar::unitless(div_yield).expect("valid scalar"),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Month;

    #[test]
    fn test_smile_surface_builder() {
        let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
        let surface = build_smile_vol_surface(as_of, "EQ_SMILE");
        assert_eq!(surface.id().as_str(), "EQ_SMILE");
    }

    #[test]
    fn test_smile_market_builder() {
        let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
        let market = build_smile_market(as_of, 150.0, 0.02, 0.01);
        assert!(market.get_discount(DISC_ID).is_ok());
    }
}
