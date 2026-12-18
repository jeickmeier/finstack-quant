//! ACT/360 on the quoted dates. A quarterly FRA maps the 1e-8 PV-per-unit
//! solver budget to roughly four times the error in its simple rate.
use finstack_quant_core::market_data::context::MarketContext;
use time::macros::date;

pub(super) fn check_fras(market: &MarketContext) {
    let curve = market.get_forward("USD-SOFR-3M-FWD").expect("3M forward");
    // Linear factors from the valuation anchor to the July reset,
    // followed by the quoted 92-day simple rate through October.
    for (date, expected) in [
        (date!(2025 - 07 - 01), 0.9769149568393545),
        (date!(2025 - 10 - 01), 0.9650766828629029),
    ] {
        let df = curve.df_on_date(date).expect("projection factor");
        assert!((df - expected).abs() < 5e-8, "{date}: {df} vs {expected}");
    }
    for (start, end, tau, expected) in [
        (
            date!(2025 - 04 - 01),
            date!(2025 - 07 - 01),
            0.25277777777777777,
            0.047,
        ),
        (
            date!(2025 - 07 - 01),
            date!(2025 - 10 - 01),
            0.25555555555555554,
            0.048,
        ),
    ] {
        let rate = curve
            .rate_between_dates(start, end, tau)
            .expect("project FRA rate");
        assert!(
            (rate - expected).abs() < 5e-8,
            "{start}: {rate} vs {expected}"
        );
    }
}
