//! Test helpers for autocallable tests.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(dead_code)] // Helper functions may not all be used in every test configuration

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::CurveId;
use finstack_quant_models::monte_carlo::payoff::autocallable::FinalPayoffType;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_equity::autocallable::Autocallable;

/// Standard curve IDs
pub const DISC_ID: &str = "USD_DISC";
pub const SPOT_ID: &str = "SPX";
pub const VOL_ID: &str = "SPX_VOL";
pub const DIV_ID: &str = "SPX_DIV";

/// Build a flat discount curve with specified day count basis.
pub fn build_discount_curve_with_day_count(
    rate: f64,
    base_date: Date,
    curve_id: &str,
    day_count: DayCount,
) -> DiscountCurve {
    let builder = DiscountCurve::builder(curve_id)
        .base_date(base_date)
        .day_count(day_count)
        .knots([
            (0.0, 1.0),
            (
                0.25,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 0.25)
                    .expect("continuous zero rate"),
            ),
            (
                0.5,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 0.5)
                    .expect("continuous zero rate"),
            ),
            (
                1.0,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 1.0)
                    .expect("continuous zero rate"),
            ),
            (
                2.0,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 2.0)
                    .expect("continuous zero rate"),
            ),
            (
                5.0,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 5.0)
                    .expect("continuous zero rate"),
            ),
            (
                10.0,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(rate, 10.0)
                    .expect("continuous zero rate"),
            ),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend);

    builder.build().unwrap()
}

/// Build a flat vol surface.
///
/// The vol surface expiries are year fractions computed assuming the standard
/// vol surface convention (typically ACT/365F for equity options).
pub fn build_flat_vol_surface(vol: f64, _base_date: Date, vol_surface_id: &str) -> VolSurface {
    VolSurface::builder(vol_surface_id)
        .expiries(&[0.25, 0.5, 0.75, 1.0, 2.0, 5.0])
        .secondary_values(&[50.0, 80.0, 100.0, 120.0, 150.0, 200.0])
        .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
        .quote_type(finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal)
        .interpolation_mode(finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol)
        .row(&[vol, vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol, vol])
        .build()
        .unwrap()
}

/// Create a quarterly observation autocallable.
///
/// # Arguments
/// * `observation_dates` - Observation dates for autocall checking
/// * `day_count` - Day count convention for the instrument
/// * `seed_scenario` - MC seed scenario for deterministic pricing
pub fn create_quarterly_autocallable(
    observation_dates: Vec<Date>,
    day_count: DayCount,
    seed_scenario: Option<&str>,
) -> Autocallable {
    let n = observation_dates.len();
    let autocall_barriers = vec![1.0; n]; // 100% of initial spot
    let coupon_barriers = vec![0.7; n];
    let coupons = vec![0.02; n]; // 2% per observation

    Autocallable {
        id: "AUTO_DC_TEST".into(),
        underlying_ticker: SPOT_ID.into(),
        payment_dates: observation_dates.clone(),
        expiry: *observation_dates
            .last()
            .expect("observation_dates cannot be empty"),
        observation_dates,
        autocall_barriers,
        coupon_barriers,
        coupons,
        memory_coupons: false, // non-memory autocallable
        final_barrier: 0.6,    // 60% knock-in barrier
        final_payoff_type: FinalPayoffType::Participation {
            participation_rate: 1.0,
        },
        cap_level: 1.5, // 150% cap
        notional: Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        day_count,
        discount_curve_id: CurveId::new(DISC_ID),
        spot_id: SPOT_ID.into(),
        vol_surface_id: CurveId::new(VOL_ID),
        div_yield_id: Some(finstack_quant_core::types::PriceId::new(DIV_ID)),
        initial_level: None,
        past_fixings: vec![],
        instrument_pricing_overrides: seed_scenario
            .map(|scenario| InstrumentPricingOverrides::default().with_mc_seed_scenario(scenario))
            .unwrap_or_default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Attributes::new(),
    }
}

/// Create a market context with specified discount curve day count.
///
/// This allows testing scenarios where the discount curve uses a different
/// day count basis than the vol surface (vol surface is assumed ACT/365F).
pub fn build_market_with_day_count(
    as_of: Date,
    spot: f64,
    vol: f64,
    rate: f64,
    div_yield: f64,
    disc_day_count: DayCount,
) -> MarketContext {
    let disc_curve = build_discount_curve_with_day_count(rate, as_of, DISC_ID, disc_day_count);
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
