use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};

/// Build a flat discount curve via [`DiscountCurve::flat`].
///
/// # Arguments
///
/// * `id` - Curve identifier the market context is keyed by.
/// * `as_of` - Curve base date.
/// * `rate` - Continuously compounded zero rate, as a decimal.
/// * `day_count` - Explicit supported curve day-count convention.
pub fn flat_discount(id: &str, as_of: Date, rate: f64, day_count: DayCount) -> DiscountCurve {
    DiscountCurve::flat(id, as_of, rate, day_count).expect("discount curve should build in tests")
}

/// Build a flat discount curve with a configurable far-tenor knot.
///
/// # Arguments
///
/// * `id` - Curve identifier the market context is keyed by.
/// * `as_of` - Curve base date.
/// * `rate` - Continuously compounded zero rate, as a decimal; the far knot is `exp(-rate * tenor_years)`.
/// * `tenor_years` - Time of the far knot in years from `as_of`.
pub fn flat_discount_with_tenor(
    id: &str,
    as_of: Date,
    rate: f64,
    tenor_years: f64,
) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        id,
        as_of,
        &[(0.0, rate), (tenor_years, rate)],
        Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::MonotoneConvex,
        ExtrapolationPolicy::Extend,
    )
    .expect("discount curve should build in tests")
}

/// Build a flat forward curve with two knots and a constant rate.
///
/// # Arguments
///
/// * `id` - Curve identifier the market context is keyed by.
/// * `as_of` - Curve base date.
/// * `rate` - Continuous forward rate, as a decimal, applied out to the far knot.
/// * `tenor_years` - Optional standard index tenor (when matching 1M/3M/6M/1Y) and far knot time, in years.
pub fn flat_forward_with_tenor(id: &str, as_of: Date, rate: f64, tenor_years: f64) -> ForwardCurve {
    let index_tenor = [
        Tenor::monthly(),
        Tenor::quarterly(),
        Tenor::semi_annual(),
        Tenor::annual(),
    ]
    .into_iter()
    .find(|tenor| (tenor.to_years_approx() - tenor_years).abs() < 1e-6);
    let far = tenor_years.max(1.0);
    let df_far = Compounding::Continuous
        .df_from_rate(rate, far)
        .expect("finite forward factor");
    ForwardCurve::builder(id)
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .index_tenor_opt(index_tenor)
        .knots([(0.0, 1.0), (far, df_far)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("forward curve should build in tests")
}
