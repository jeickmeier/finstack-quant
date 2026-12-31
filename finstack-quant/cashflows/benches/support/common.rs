//! Dates, amounts and forward curves shared by every cashflow bench.

use finstack_quant_cashflows::builder::{ScheduleParams, ScheduleParamsInput};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, GridMode, StubKind, Tenor,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use time::Month;

pub(crate) const INDEX_ID: &str = "USD-SOFR-3M";

/// Knot times in years of a 25-point curve, dense at the short end like quoted tenors.
const CURVE_TIMES: [f64; 25] = [
    0.0, 0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 12.0, 15.0,
    18.0, 20.0, 25.0, 30.0, 35.0, 40.0, 50.0,
];

pub(crate) fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 15).expect("valid base date")
}

pub(crate) fn maturity_of(base: Date, years: i32) -> Date {
    base.add_months(12 * years).expect("valid maturity")
}

/// Curve origin and valuation date, before issue so that term resets and
/// overnight lookback observations project instead of requiring fixings.
pub(crate) fn curve_base(base: Date) -> Date {
    base - time::Duration::days(45)
}

pub(crate) fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("valid USD amount")
}

/// Weekends-only modified-following schedule on unadjusted accrual dates.
pub(crate) fn schedule_params(frequency: Tenor, day_count: DayCount) -> ScheduleParams {
    schedule_params_with(frequency, day_count, |_| {})
}

/// [`schedule_params`] with `change` applied before validation.
pub(crate) fn schedule_params_with(
    frequency: Tenor,
    day_count: DayCount,
    change: impl FnOnce(&mut ScheduleParamsInput),
) -> ScheduleParams {
    let mut input = ScheduleParamsInput {
        frequency,
        day_count,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("weekends_only".into()),
        stub: StubKind::None,
        grid: GridMode::Natural,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
    };
    change(&mut input);
    ScheduleParams::new(input).expect("valid schedule conventions")
}

/// Zero rate rising from 3% to 4.5%, times `time`.
pub(crate) fn rising_rate(time: f64) -> f64 {
    (0.045 - 0.015 * (-time / 4.0).exp()) * time
}

/// 25 `(time, factor)` knots for a continuously compounded rate integrated to each time.
pub(crate) fn curve_knots(integrated_rate: impl Fn(f64) -> f64) -> [(f64, f64); 25] {
    CURVE_TIMES.map(|time| (time, (-integrated_rate(time)).exp()))
}

/// Forward curve from projection factors, which is what `ForwardCurve` stores.
pub(crate) fn forward_curve(
    id: &str,
    curve_base: Date,
    index_tenor: Option<Tenor>,
    integrated_rate: impl Fn(f64) -> f64,
) -> ForwardCurve {
    ForwardCurve::builder(id)
        .base_date(curve_base)
        .day_count(DayCount::Act360)
        .index_tenor_opt(index_tenor)
        .knots(curve_knots(integrated_rate))
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("valid forward curve")
}

pub(crate) fn forward_market(base: Date) -> MarketContext {
    MarketContext::new()
        .insert(forward_curve(
            INDEX_ID,
            curve_base(base),
            Some(Tenor::quarterly()),
            rising_rate,
        ))
        .expect("insert forward curve")
}
