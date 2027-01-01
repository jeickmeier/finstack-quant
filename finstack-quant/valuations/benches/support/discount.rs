//! Discount curve shared by the valuations family benches.

use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};

/// Ten knots. The zero rate rises from 4% to 5% over 30 years.
pub fn discount_curve(id: &str, base: Date, interp: InterpStyle) -> DiscountCurve {
    let zero_rates = [0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0, 20.0, 30.0]
        .map(|years| (years, 0.04 + 0.01 * years / 30.0));
    DiscountCurve::from_zero_rates(
        id,
        base,
        &zero_rates,
        Compounding::Continuous,
        DayCount::Act365F,
        interp,
        ExtrapolationPolicy::Extend,
    )
    .expect("discount curve")
}
