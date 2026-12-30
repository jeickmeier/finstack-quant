//! USD discount curve and daily fixing history.

use super::common::{curve_knots, rising_rate};
use finstack_quant_core::dates::{Date, DateExt, DayCount, calendar_by_id_strict};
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

/// `count` weekday fixings ending on `last`, moving slowly between 4% and 5%.
pub(crate) fn weekday_fixings(last: Date, count: usize) -> Vec<(Date, f64)> {
    let calendar = calendar_by_id_strict("weekends_only").expect("weekends-only calendar");
    let mut fixings = Vec::with_capacity(count);
    let mut date = last;
    for i in 0..count {
        fixings.push((date, 0.045 + 0.005 * (i as f64 / 40.0).sin()));
        date = date
            .add_business_days(-1, calendar)
            .expect("valid fixing date");
    }
    fixings.reverse();
    fixings
}
