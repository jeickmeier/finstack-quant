//! Market snapshots of discount curves and scalar prices.

use super::curves::flat_discount_knots;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use time::Month;

pub(crate) fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 15).expect("valid fixture date")
}

pub(crate) fn build_market_state(n_curves: usize, n_prices: usize) -> MarketContextState {
    let mut ctx = MarketContext::new();
    for c in 0..n_curves {
        // Twenty rate levels from 3%, 5 bp apart.
        let rate = 0.03 + 0.0005 * (c % 20) as f64;
        let curve = DiscountCurve::builder(format!("CURVE_{c:03}"))
            .base_date(base_date())
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .knots(flat_discount_knots(rate, 40))
            .build()
            .expect("valid curve");
        ctx.insert_mut(curve).expect("insert curve");
    }
    for p in 0..n_prices {
        ctx = ctx.insert_price(
            format!("SCALAR_{p:02}"),
            MarketScalar::unitless(100.0 + p as f64 * 1.25).expect("valid unitless scalar"),
        );
    }
    MarketContextState::try_from(&ctx).expect("state snapshot")
}
