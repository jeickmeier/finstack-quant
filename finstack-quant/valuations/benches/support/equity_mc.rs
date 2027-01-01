//! Market shared by the equity and exotics Monte Carlo benches.

#[path = "discount.rs"]
mod discount;

use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_valuations_test_support::volatility as volatility_support;
use time::macros::date;

pub(super) fn as_of() -> Date {
    date!(2025 - 01 - 01)
}

/// Spot, a flat volatility surface and the shared discount curve.
pub(super) fn create_mc_market(as_of: Date) -> MarketContext {
    let vol_surface = volatility_support::flat_vol_surface(
        "SPOT_VOL",
        &[0.05_f64, 0.5, 1.0, 2.0],
        &[80.0_f64, 100.0, 120.0],
        0.25,
        Some(volatility_support::act365f_clock(as_of)),
    );

    MarketContext::new()
        .insert(discount::discount_curve(
            "USD-OIS",
            as_of,
            InterpStyle::MonotoneConvex,
        ))
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_price("SPOT", MarketScalar::unitless(100.0).expect("valid scalar"))
        .insert_price(
            "SPOT_DIV",
            MarketScalar::unitless(0.0).expect("valid scalar"),
        )
}
