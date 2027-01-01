//! Market contexts with one kind of curve, or with every common store.

use super::inputs::{DISCOUNT_KNOTS, SERIES, VOLS};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    MarketScalar, ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use time::Month;

const EXPIRIES: [f64; 3] = [0.25, 1.0, 2.0];
const STRIKES: [f64; 3] = [80.0, 100.0, 120.0];

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).expect("valid fixture date")
}

fn discount_curve(id: &str) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(base_date())
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(DISCOUNT_KNOTS)
        .build()
        .expect("valid discount curve fixture")
}

/// Build a context with `n_curves` discount curves.
pub(crate) fn build_context(n_curves: usize) -> (MarketContext, CurveId) {
    let mut ctx = MarketContext::new();
    let mut first = None;
    for i in 0..n_curves {
        let id = format!("CURVE_{i}");
        if first.is_none() {
            first = Some(CurveId::from(id.as_str()));
        }
        ctx.insert_mut(discount_curve(&id))
            .expect("insert market curve");
    }
    (ctx, first.expect("at least one curve"))
}

/// Add a vol surface, a spot price and a close series to `n_curves` curves.
pub(crate) fn mixed_context(n_curves: usize) -> MarketContext {
    let (ctx, _) = build_context(n_curves);
    let surface = VolSurface::builder("EQ-VOL")
        .expiries(&EXPIRIES)
        .secondary_values(&STRIKES)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&VOLS[..3])
        .row(&VOLS[3..6])
        .row(&VOLS[6..])
        .build()
        .expect("fixed varied-vol surface");
    let series = ScalarTimeSeries::new(
        "SPX-CLOSE",
        SERIES
            .into_iter()
            .enumerate()
            .map(|(i, value)| (base_date() + time::Duration::days(i as i64), value))
            .collect(),
        Some(Currency::USD),
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("fixed close series");
    ctx.insert_surface(surface)
        .insert_price(
            "SPX-SPOT",
            MarketScalar::price(Money::from((100_i64, Currency::USD))),
        )
        .insert_series(series)
}
