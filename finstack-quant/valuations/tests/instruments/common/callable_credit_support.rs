//! Shared date and curve fixtures for the callable credit-risky baseline and
//! floating-reset test modules.

use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use time::macros::date;

pub(super) fn as_of() -> Date {
    date!(2025 - 01 - 01)
}

pub(super) fn discount_curve() -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of(),
        &[(1.0, 0.04), (5.0, 0.04), (10.0, 0.04)],
        Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::MonotoneConvex,
        ExtrapolationPolicy::Extend,
    )
    .expect("discount curve should build in callable credit tests")
}

pub(super) fn hazard_curve() -> HazardCurve {
    HazardCurve::builder("USD-HAZ")
        .base_date(as_of())
        .recovery_rate(0.4)
        .knots([(5.0, 0.03), (10.0, 0.03)])
        .day_count(DayCount::Act365F)
        .build()
        .expect("hazard curve should build in callable credit tests")
}
