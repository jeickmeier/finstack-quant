//! SPX replication market shared with the pricer unit tests.
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;

pub(super) fn build_market(as_of: Date) -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.970_445_533_548_508_2)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let strikes = [50.0, 75.0, 90.0, 100.0, 110.0, 125.0, 150.0];
    let mut surface = VolSurface::builder("SPX-VOL")
        .expiries(&[0.001, 0.25, 0.5, 1.0, 2.0])
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol);
    for _ in 0..5 {
        surface = surface.row(&[0.20; 7]);
    }
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_surface(surface.build().expect("surface"))
        .insert_price("SPX", MarketScalar::unitless(100.0).expect("valid scalar"))
        .insert_price(
            "SPX-DIVYIELD",
            MarketScalar::unitless(0.0).expect("valid scalar"),
        )
}
