//! USD discount curve.

use super::common::{curve_knots, rising_rate};
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};

pub(crate) fn discount_market(base: Date) -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots(curve_knots(rising_rate))
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("valid discount curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert discount curve")
}
