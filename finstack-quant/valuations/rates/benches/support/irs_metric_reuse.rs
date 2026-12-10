//! Leg and annuity requests checked against the exported, signed coupons.

use super::{
    CFKind, CashflowProvider, Criterion, Date, Instrument, InterestRateSwap, MetricId, Month,
    assert_metrics, black_box, create_market, create_ois_swap, create_swap, support,
};
use finstack_quant_core::market_data::traits::Discounting;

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
                |result| {
                    assert_metrics(result, &metrics);
                    let disc = market
                        .get_discount(&swap.fixed_leg.discount_curve_id)
                        .expect("discount curve");
                    let schedule = swap
                        .cashflow_schedule(&market, as_of)
                        .expect("swap coupons");
                    let (mut fixed, mut floating, mut annuity) = (0.0, 0.0, 0.0);
                    for flow in schedule.get_flows() {
                        if flow.get_date() <= as_of {
                            continue;
                        }
                        let df = disc.df_between_dates(as_of, flow.get_date()).expect("DF");
                        let amount = flow.get_amount().amount() * df;
                        match flow.get_kind() {
                            CFKind::Fixed | CFKind::Stub => {
                                fixed -= amount;
                                annuity += flow.get_accrual_factor() * df;
                            }
                            CFKind::Floating => floating += amount,
                            _ => panic!("unexpected principal or fee"),
                        }
                    }
                    assert!(fixed > 0.0 && floating > 0.0 && annuity > 0.0);
                    assert!((result.value.amount() - (floating - fixed)).abs() < 1e-7);
                    assert!((result.measures[&MetricId::PvFixed] - fixed).abs() < 1e-7);
                    assert!((result.measures[&MetricId::PvFloat] - floating).abs() < 1e-7);
                    assert!((result.measures[&MetricId::Annuity] - annuity).abs() < 1e-12);
                    let par = floating / (swap.notional.amount() * annuity);
                    assert!((result.measures[&MetricId::ParRate] - par).abs() < 1e-12);
                },
            );
        });
    }
    group.finish();
}
