//! Tests for day count basis handling in barrier option pricing.
//!
//! These tests validate that barrier options correctly separate day count bases:
//! - Vol surface lookup uses the instrument's day count (should match vol calibration)
//! - Discounting uses the discount curve's own day count basis
//!
//! This separation is critical because mismatched time bases bias barrier crossing
//! probabilities and rebate PVs in barrier pricing.
//!
//! # Market Standards Reference
//!
//! - Equity vol surfaces are typically quoted using ACT/365F
//! - Money market curves (USD) typically use ACT/360
//! - Barrier pricing is highly time-step sensitive; mismatched bases can cause
//!   significant pricing errors

use super::helpers::*;
use finstack_quant_core::dates::DayCount;
use finstack_quant_valuations_core::instruments::Instrument;
use time::macros::date;

/// Check deterministic ACT/365F pricing and the PV range with ACT/360 discounting.
#[test]
fn test_down_and_out_call_same_day_count_basis() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2024 - 07 - 01); // 6M expiry

    let spot = 100.0;
    let strike = 100.0;
    let barrier = 80.0;
    let vol = 0.20;
    let rate = 0.05;
    let div_yield = 0.0;

    // Create barrier option with ACT/365F day count
    let option = create_down_and_out_call(as_of, expiry, strike, barrier, DayCount::Act365F);

    // Create market with ACT/365F discount curve (same basis)
    let market_365 =
        build_market_with_day_count(as_of, spot, vol, rate, div_yield, DayCount::Act365F);

    // Price with same basis
    let pv_365 = option.value(&market_365, as_of).unwrap();

    // Verify determinism by pricing twice
    let pv_365_again = option.value(&market_365, as_of).unwrap();

    assert!(
        (pv_365.amount() - pv_365_again.amount()).abs() < 1e-12,
        "Pricing should be deterministic: {} vs {}",
        pv_365.amount(),
        pv_365_again.amount()
    );

    // Now compare with ACT/360 market
    let market_360 =
        build_market_with_day_count(as_of, spot, vol, rate, div_yield, DayCount::Act360);
    let pv_360 = option.value(&market_360, as_of).unwrap();

    // QuantLib 1.43 AnalyticBarrierEngine, continuous monitoring,
    // 182 ACT/365F variance days with each discount curve's dated DF.
    assert!(
        (pv_365.amount() - 6.87437874036624).abs() < 1e-9,
        "ACT/365F {pv_365}"
    );
    assert!(
        (pv_360.amount() - 6.892701472425013).abs() < 1e-9,
        "ACT/360 {pv_360}"
    );
}

/// Test that the vol surface is queried with the correct time basis.
///
/// By using different vol surface slopes across expiries, we can detect
/// if the wrong time basis is being used for vol lookup.
#[test]
fn test_vol_lookup_uses_correct_time_basis() {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };

    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2024 - 07 - 01); // 6M expiry

    let spot = 100.0;
    let strike = 100.0;
    let barrier = 80.0;
    let rate = 0.05;
    let div_yield = 0.0;

    // Create a vol surface with distinct vol levels at different expiries
    // If the wrong time basis is used, the wrong vol will be picked
    let vol_surface = VolSurface::builder(VOL_ID)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[
            0.25,  // 3M
            0.5,   // 6M (target for ACT/365F: 182/365 ≈ 0.499)
            0.505, // Slightly above 6M (ACT/360: 182/360 ≈ 0.506)
            0.51,  // Guard band
            1.0,   // 1Y
        ])
        .secondary_values(&[50.0, 80.0, 100.0, 120.0, 150.0])
        .row(&[0.15, 0.15, 0.15, 0.15, 0.15]) // 3M vol = 15%
        .row(&[0.20, 0.20, 0.20, 0.20, 0.20]) // 6M vol = 20% (ACT/365F)
        .row(&[0.25, 0.25, 0.25, 0.25, 0.25]) // ~6M ACT/360 vol = 25%
        .row(&[0.26, 0.26, 0.26, 0.26, 0.26]) // Guard
        .row(&[0.30, 0.30, 0.30, 0.30, 0.30]) // 1Y vol = 30%
        .build()
        .unwrap();

    // Create market with the custom vol surface and ACT/360 discount curve
    let disc_curve = build_discount_curve_with_day_count(rate, as_of, DISC_ID, DayCount::Act360);

    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_price(
            SPOT_ID,
            finstack_quant_core::market_data::scalars::MarketScalar::price(
                finstack_quant_core::money::Money::new(
                    spot,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("valid money fixture"),
            ),
        )
        .insert_price(
            DIV_ID,
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(div_yield)
                .expect("valid scalar"),
        );

    // Create option with ACT/365F day count (should pick 20% vol at t=0.499)
    let option_365 = create_down_and_out_call(as_of, expiry, strike, barrier, DayCount::Act365F);
    let pv_365 = option_365.value(&market, as_of).unwrap();

    // Now create market with ACT/365F discount curve for comparison
    let disc_curve_365 =
        build_discount_curve_with_day_count(rate, as_of, DISC_ID, DayCount::Act365F);
    let market_365 = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(disc_curve_365)
        .expect("insert market curve")
        .insert_surface(
            VolSurface::builder(VOL_ID)
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .expiries(&[0.25, 0.5, 0.505, 0.51, 1.0])
                .secondary_values(&[50.0, 80.0, 100.0, 120.0, 150.0])
                .row(&[0.15, 0.15, 0.15, 0.15, 0.15])
                .row(&[0.20, 0.20, 0.20, 0.20, 0.20])
                .row(&[0.25, 0.25, 0.25, 0.25, 0.25])
                .row(&[0.26, 0.26, 0.26, 0.26, 0.26])
                .row(&[0.30, 0.30, 0.30, 0.30, 0.30])
                .build()
                .unwrap(),
        )
        .insert_price(
            SPOT_ID,
            finstack_quant_core::market_data::scalars::MarketScalar::price(
                finstack_quant_core::money::Money::new(
                    spot,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("valid money fixture"),
            ),
        )
        .insert_price(
            DIV_ID,
            finstack_quant_core::market_data::scalars::MarketScalar::unitless(div_yield)
                .expect("valid scalar"),
        );

    let pv_365_market = option_365.value(&market_365, as_of).unwrap();

    // QuantLib 1.43 AnalyticBarrierEngine using the interpolated 19.97260274%
    // ACT/365F quote and each of the two dated discount factors.
    assert!(
        (pv_365.amount() - 6.885275679938041).abs() < 1e-9,
        "ACT/360 {pv_365}"
    );
    assert!(
        (pv_365_market.amount() - 6.866948345339021).abs() < 1e-9,
        "ACT/365F {pv_365_market}"
    );
}
