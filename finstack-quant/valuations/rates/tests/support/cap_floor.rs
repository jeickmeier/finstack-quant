//! Discount, forward and volatility inputs for cap and floor pricing.

use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::types::CurveId;

pub(crate) fn test_market_context(base_date: Date) -> MarketContext {
    let disc = DiscountCurve::builder(CurveId::new("TEST-DISC"))
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (0.5, 0.975), (1.0, 0.95), (2.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve should build");

    let fwd = ForwardCurve::builder(CurveId::new("USD-SOFR-3M"))
        .base_date(base_date)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (0.125, 0.994981385538548),
            (0.25, 0.989926085254391),
            (0.375, 0.984834915828344),
            (0.5, 0.979708696474518),
            (0.625, 0.974533021525606),
            (0.75, 0.969293813446572),
            (0.875, 0.963992393464224),
            (1.0, 0.958630093089525),
            (1.125, 0.953215700532),
            (1.25, 0.947757842271036),
            (1.375, 0.942257617495343),
            (1.5, 0.936716128957958),
            (1.625, 0.931134482611967),
            (1.75, 0.925513787247119),
            (1.875, 0.919855154127475),
            (2.0, 0.914159696630276),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("forward curve should build");

    // Create a flat vol surface at 20%
    let vol = 0.20;
    let vol_surface = VolSurface::builder(CurveId::new("TEST-VOL"))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.001, 0.5, 1.0, 2.0])
        .secondary_values(&[0.01, 0.03, 0.05, 0.07, 0.10])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .build()
        .expect("vol surface should build");

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
        .insert_surface(vol_surface)
}
