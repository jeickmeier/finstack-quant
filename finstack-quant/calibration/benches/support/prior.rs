//! Discount curve given to a plan as an already solved input.
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};

/// Ten knots over ten years, on a zero curve rising from 4% to 5%.
pub(super) fn discount_curve(base_date: Date) -> DiscountCurve {
    let knots = [0.0, 0.25, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 7.0, 10.0]
        .map(|t: f64| (t, (-(0.05 - 0.01 * (-t / 3.0).exp()) * t).exp()));
    DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(knots)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::MonotoneConvex)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve")
}
