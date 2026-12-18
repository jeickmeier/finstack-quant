//! Independent ACT/360 money-market worksheet, trade date 2025-01-01.
//! Deposits settle Jan 3. The first 30-day linear discount segment fixes
//! the spot factor, then each deposit discounts from spot at simple interest.
//! The 1Y swap exchanges par on Jan 2 2026 after the holiday roll.
//! Bounds allow 1e-8 PV-per-unit fit error per leg.

use finstack_quant_core::market_data::context::MarketContext;
use time::macros::date;

pub(super) fn check_ois(market: &MarketContext) {
    let curve = market.get_discount("USD-OIS").expect("OIS");
    for (date, expected) in [
        (date!(2025 - 01 - 31), 0.9962640099626402),
        (date!(2025 - 04 - 01), 0.9886342906405293),
        (date!(2026 - 01 - 02), 0.9543959190446859),
    ] {
        let factor = curve.df_on_date(date).expect("discount factor");
        assert!(
            (factor - expected).abs() < 3e-8,
            "{date}: {factor} vs {expected}"
        );
    }
}
