//! Common market and input capture for dated equity Monte Carlo workloads.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_test_support::volatility as volatility_support;
use time::Month;

pub(super) fn assert_usd_value(value: &Money) {
    assert!(value.amount().is_finite());
    assert_eq!(value.currency(), Currency::USD);
}

// Preserve the contractual observation dates in the serialized inputs. The simulation
// mesh, estimator and path counts are chosen by the production model.
pub(super) fn fixture_fields<I: serde::Serialize>(
    instrument: &I,
    market: &MarketContext,
    as_of: Date,
    model: ModelKey,
) -> serde_json::Value {
    serde_json::json!({
        "instrument": instrument,
        "market": market,
        "as_of": as_of.to_string(),
        "model": model,
        "requested_metrics": [],
    })
}

pub(super) fn as_of() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).expect("MC valuation date")
}

/// USD-OIS discount curve, flat vol surface and spot.
pub(super) fn create_mc_market(as_of: Date) -> MarketContext {
    let disc_curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        // Same continuously compounded 5% quotes as the seeded path panel.
        .knots([
            (0.0, 1.0),
            (1.0, 0.951_229_424_500_714),
            (2.0, 0.904_837_418_035_959_5),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("MC discount curve");

    let vol_surface = volatility_support::flat_vol_surface(
        "SPOT_VOL",
        &[0.05_f64, 0.5, 1.0, 2.0],
        &[80.0_f64, 100.0, 120.0],
        0.25,
        Some(volatility_support::act365f_clock(as_of)),
    );

    MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_price("SPOT", MarketScalar::unitless(100.0).expect("valid scalar"))
        .insert_price(
            "SPOT_DIV",
            MarketScalar::unitless(0.0).expect("valid scalar"),
        )
}
