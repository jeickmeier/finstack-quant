//! Check the production joint leg request against offline USD references.

use super::{
    Criterion, Date, Instrument, InterestRateSwap, MetricId, Month, assert_metrics, black_box,
    create_market, create_ois_swap, create_swap, support,
};

pub(super) fn bench(c: &mut Criterion) {
    let mut group = c.benchmark_group("swap_leg_metrics");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valuation date");
    let metrics = [
        MetricId::ParRate,
        MetricId::Annuity,
        MetricId::PvFloat,
        MetricId::PvFixed,
    ];
    // Term reference prepared with QuantLib US settlement and SOFR
    // calendars, T+2 index periods, ACT/360 floating accruals, 30/360 fixed
    // coupons and independent log-linear forward and linear DF interpolation.
    // Overnight reference from tests/irs/validation/ois_reference.json,
    // baseline_5_base. USD and unit-rate bounds cover summation roundoff.
    for (case, make_swap, pv, fixed, floating, annuity, par) in [
        (
            "term_5Y",
            create_swap as fn(i32) -> InterestRateSwap,
            41_301.372_994_430_83,
            1_875_872.876_712_328_8,
            1_917_174.249_706_759_6,
            4.689_682_191_780_822,
            0.040_880_685_967_736_07,
        ),
        (
            "overnight_5Y",
            create_ois_swap,
            -689_034.976_367_327_4,
            1_890_239.675_291_729_9,
            1_201_204.698_924_402_5,
            4.725_599_188_229_324_5,
            0.025_419_098_215_447_515,
        ),
    ] {
        group.bench_function(case, |b| {
            let swap = make_swap(5);
            let market = create_market();
            support::bench(
                b,
                || {
                    swap.price_with_metrics(
                        black_box(&market),
                        black_box(as_of),
                        black_box(&metrics),
                        Default::default(),
                    )
                    .expect("swap leg metrics")
                },
                |result| {
                    assert_metrics(result, &metrics);
                    assert!((result.value.amount() - pv).abs() < 1e-7);
                    assert!((result.get_measures()[&MetricId::PvFixed] - fixed).abs() < 1e-7);
                    assert!((result.get_measures()[&MetricId::PvFloat] - floating).abs() < 1e-7);
                    assert!((result.get_measures()[&MetricId::Annuity] - annuity).abs() < 1e-12);
                    assert!((result.get_measures()[&MetricId::ParRate] - par).abs() < 1e-12);
                },
            );
        });
    }
    group.finish();
}
