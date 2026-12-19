use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::term_structures::PriceCurve;

/// Build a flat price curve with a constant price level (for commodity forward prices).
///
/// # Arguments
///
/// * `id` - Curve identifier the market context is keyed by.
/// * `as_of` - Curve base date.
/// * `price` - Forward price level, in the commodity's quote units, used as spot and at both knots.
/// * `tenor_years` - Time of the far knot in years from `as_of`.
pub fn flat_price_curve(id: &str, as_of: Date, price: f64, tenor_years: f64) -> PriceCurve {
    PriceCurve::builder(id)
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .knots([(0.0, price), (tenor_years, price)])
        .build()
        .expect("price curve should build in tests")
}

/// Build a contango price curve (forward prices increase with time).
///
/// # Arguments
///
/// * `id` - Curve identifier the market context is keyed by.
/// * `as_of` - Curve base date.
/// * `spot` - Spot price in the commodity's quote units; the near knot.
/// * `far_price` - Quoted forward price at the far knot, in the same units as spot.
/// * `tenor_years` - Time of the far knot in years from `as_of`.
pub fn contango_price_curve(
    id: &str,
    as_of: Date,
    spot: f64,
    far_price: f64,
    tenor_years: f64,
) -> PriceCurve {
    PriceCurve::builder(id)
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .knots([(0.0, spot), (tenor_years, far_price)])
        .build()
        .expect("price curve should build in tests")
}
