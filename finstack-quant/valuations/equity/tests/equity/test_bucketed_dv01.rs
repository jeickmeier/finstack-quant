//! Spot equities have no dated payments. Every USD rate bucket should
//! be present and zero for both contract and market spot quotes.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_equity::spot::Equity;
use time::Month;

fn assert_zero_buckets(result: &finstack_quant_valuations_core::results::ValuationResult) {
    assert_eq!(result.metric(MetricId::BucketedDv01), Some(0.0));
    for tenor in [
        "3m", "6m", "1y", "2y", "3y", "5y", "7y", "10y", "15y", "20y", "30y",
    ] {
        let key = MetricId::composite(&MetricId::BucketedDv01, &["USD", tenor]);
        assert_eq!(result.metric(key), Some(0.0), "USD {tenor}");
    }
}

#[test]
fn test_equity_bucketed_dv01_computed() {
    let as_of = Date::from_calendar_date(2024, Month::January, 1).unwrap();
    let equity = Equity::new("AAPL", "AAPL", Currency::USD, 1.0, "USD")
        .with_quantity(100.0)
        .with_quoted_spot(150.0);

    let usd_curve =
        DiscountCurve::flat("USD", as_of, 0.05, DayCount::Act365F).expect("discount curve");
    let market = MarketContext::new()
        .insert(usd_curve)
        .expect("insert market curve")
        .insert_price(
            "AAPL",
            MarketScalar::price(Money::new(150.0, Currency::USD).expect("valid money fixture")),
        );

    let result = equity
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::BucketedDv01, MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    assert_eq!(result.value.amount(), 15_000.0);
    assert_eq!(result.metric(MetricId::Dv01), Some(0.0));
    assert_zero_buckets(&result);
}

#[test]
fn test_equity_bucketed_dv01_with_market_price() {
    let as_of = Date::from_calendar_date(2024, Month::January, 1).unwrap();
    let equity = Equity::new("MSFT", "MSFT", Currency::USD, 1.0, "USD")
        .with_quantity(200.0)
        .with_spot_id("MSFT");

    let usd_curve =
        DiscountCurve::flat("USD", as_of, 0.03, DayCount::Act365F).expect("discount curve");
    let market = MarketContext::new()
        .insert(usd_curve)
        .expect("insert market curve")
        .insert_price(
            "MSFT",
            MarketScalar::price(Money::new(350.0, Currency::USD).expect("valid money fixture")),
        );

    let result = equity
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::BucketedDv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    assert_eq!(result.value.amount(), 70_000.0);
    assert_zero_buckets(&result);
}
