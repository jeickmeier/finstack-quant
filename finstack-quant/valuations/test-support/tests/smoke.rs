//! Smoke test: the shared builders compose into a priceable market context.

use finstack_quant_core::dates::DayCount;
use finstack_quant_valuations_test_support::builders::TestMarketBuilder;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use finstack_quant_valuations_test_support::fixtures::{base_date, usd_discount_curve};

#[test]
fn builders_and_fixtures_agree_on_the_discount_factor() {
    let as_of = base_date();
    let market = TestMarketBuilder::new(as_of).rate(0.05).build();
    let from_builder = market
        .get_discount("USD-OIS")
        .expect("builder writes USD-OIS")
        .df(1.0)
        .expect("builder DF");
    let from_helper = flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360)
        .df(1.0)
        .expect("helper DF");
    // One-year unit payment at 5% continuous interest. Both inputs
    // must recover the independently tabulated present value.
    let expected = 0.951_229_424_500_714;
    assert!((from_builder - expected).abs() < 1e-14);
    assert!((from_helper - expected).abs() < 1e-14);
    let usd = usd_discount_curve(as_of, "USD-OIS")
        .df(1.0)
        .expect("USD DF");
    assert_eq!(usd, 0.98);
}
