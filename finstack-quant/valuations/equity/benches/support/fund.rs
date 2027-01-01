//! Private markets fund with a clawback waterfall.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_equity::private_markets_fund::{
    ClawbackSpec, FundEvent, PeFundWaterfallSpec, PrivateMarketsFund, WaterfallStyle,
};
use time::Month;

pub(crate) fn full_waterfall_with_clawback() -> PeFundWaterfallSpec {
    use finstack_quant_valuations_equity::private_markets_fund::PeFundWaterfallTranche as T;
    let spec = PeFundWaterfallSpec {
        style: WaterfallStyle::European,
        tranches: smallvec::smallvec![
            T::ReturnOfCapital,
            T::PromoteTier {
                hurdle_irr: 0.0,
                lp_share: 0.80,
                gp_share: 0.20,
            },
        ],
        clawback: Some(ClawbackSpec {
            holdback_decimal: Some(0.20),
            liquidation_date: None,
            settlement_date: None,
        }),
        ..Default::default()
    };
    spec.validate().unwrap();
    spec
}

/// Build a clawback workload with one aggregate contribution and many
/// distributions so the fund-end entitlement replay has a unique IRR root.
pub(crate) fn make_clawback_events(n: usize) -> Vec<FundEvent> {
    let mut events = Vec::with_capacity(n);
    events.push(FundEvent::contribution(
        Date::from_calendar_date(2020, Month::January, 1).unwrap(),
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
    ));
    for i in 0..n.saturating_sub(1) {
        let date = Date::from_calendar_date(2024, Month::January, 1).unwrap()
            + time::Duration::days((i as i64 * 365 * 6) / n.saturating_sub(1).max(1) as i64);
        events.push(FundEvent::distribution(
            date,
            Money::new(500_000.0, Currency::USD).expect("valid money fixture"),
        ));
    }
    events
}

pub(crate) fn make_fund(
    events: Vec<FundEvent>,
    spec: PeFundWaterfallSpec,
    with_discount: bool,
) -> PrivateMarketsFund {
    let fund =
        PrivateMarketsFund::new("PMF-BENCH", Currency::USD, spec, events).expect("valid fund");
    if with_discount {
        fund.with_discount_curve_id("USD-OIS")
    } else {
        fund
    }
}
