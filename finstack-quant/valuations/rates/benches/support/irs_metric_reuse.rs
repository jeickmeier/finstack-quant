//! Leg PVs, annuity and par rate requested together.

use super::{
    Criterion, Date, Instrument, InterestRateSwap, MetricId, Month, black_box, check_metrics,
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
    for (case, make_swap) in [
        ("term_5Y", create_swap as fn(i32) -> InterestRateSwap),
        ("overnight_5Y", create_ois_swap),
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
                |result| check_metrics(result, &metrics),
            );
        });
    }
    group.finish();
}
