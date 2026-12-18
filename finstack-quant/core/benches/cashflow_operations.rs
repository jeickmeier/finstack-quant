//! Benchmarks for cashflow NPV and discounting operations.
//!
//! Tests performance of:
//! - Curve-based `npv` (Money) and `npv_amounts` (f64) across 10, 60, and 360
//!   cashflows on flat and shaped curves
//! - Edge paths: valuation date `as_of != curve.base_date()` (including past
//!   and on-date skipped flows) and schedules with repeated payment dates
//!
//! Each selected case constructs its own fixture and checks dated flows and the
//! complete result against an independent scalar reference before timing. Full
//! NPV validation, date mapping, curve queries and arithmetic remain inside
//! timing.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::cashflow::{npv, npv_amounts};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use std::hint::black_box;
use time::Month;

const SHAPED_KNOTS: [(f64, f64); 12] = [
    (0.0, 1.0),
    (0.25, 0.9988),
    (0.5, 0.9975),
    (1.0, 0.9512),
    (2.0, 0.9048),
    (3.0, 0.8607),
    (5.0, 0.7788),
    (7.0, 0.7047),
    (10.0, 0.6065),
    (15.0, 0.4724),
    (20.0, 0.3679),
    (30.0, 0.2231),
];

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).expect("valid bench date")
}

fn flat_curve() -> DiscountCurve {
    // A 5% effective annual quote converted offline with 92-digit Decimal.
    const CONTINUOUS_RATE: f64 = 0.048_790_164_169_432;
    DiscountCurve::flat(
        "BENCH-FLAT",
        base_date(),
        CONTINUOUS_RATE,
        DayCount::Act365F,
    )
    .expect("valid bench curve")
}

fn shaped_curve() -> DiscountCurve {
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    let base = base_date();
    DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::MonotoneConvex)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(SHAPED_KNOTS)
        .build()
        .expect("valid bench curve")
}

fn money_flows(n: usize) -> Vec<(Date, Money)> {
    let base = base_date();
    (1..=n)
        .map(|i| {
            let date = base + time::Duration::days(i as i64 * 91);
            (
                date,
                Money::new(1000.0, Currency::USD).expect("valid money fixture"),
            )
        })
        .collect()
}

fn amount_flows(n: usize) -> Vec<(Date, f64)> {
    let base = base_date();
    (1..=n)
        .map(|i| (base + time::Duration::days(i as i64 * 91), 1000.0))
        .collect()
}

fn duplicate_date_flows(distinct_dates: usize, per_date: usize) -> Vec<(Date, f64)> {
    let base = base_date();
    let mut flows = Vec::with_capacity(distinct_dates * per_date);
    for d in 1..=distinct_dates {
        let date = base + time::Duration::days(d as i64 * 91);
        for leg in 0..per_date {
            flows.push((date, 250.0 + 50.0 * leg as f64));
        }
    }
    flows
}

fn shifted_as_of_flows(as_of: Date, n: usize) -> Vec<(Date, f64)> {
    let mut flows = Vec::with_capacity(n);
    // Include one strictly past flow and one on-date flow (both excluded when include_today=false).
    flows.push((as_of - time::Duration::days(30), 1000.0));
    flows.push((as_of, 1000.0));
    for i in 1..=(n - 2) {
        flows.push((as_of + time::Duration::days(i as i64 * 91), 1000.0));
    }
    flows
}

fn to_money_flows(flows: &[(Date, f64)]) -> Vec<(Date, Money)> {
    flows
        .iter()
        .map(|&(date, amt)| (date, Money::new(amt, Currency::USD).expect("valid money")))
        .collect()
}

// Offline uniform coupon streams discounted by flat 5% effective or split Simpson integration of Hagan-West forwards.
fn checked_npv(curve: &DiscountCurve, as_of: Date, flows: &[(Date, Money)], expected: f64) {
    assert!(!flows.is_empty());
    assert!(flows.iter().all(|(_, m)| m.currency() == Currency::USD));
    let actual = npv(curve, as_of, flows, false).expect("valid benchmark cashflows");
    assert_eq!(actual.currency(), Currency::USD);
    assert!(actual.amount().is_finite() && expected.is_finite());
    assert!(
        (actual.amount() - expected).abs() <= 1e-7 * expected.abs().max(1.0),
        "NPV {} differs from independent scalar total {expected}",
        actual.amount()
    );
}

fn checked_npv_amounts(curve: &DiscountCurve, as_of: Date, flows: &[(Date, f64)], expected: f64) {
    assert!(!flows.is_empty());

    let actual = npv_amounts(curve, as_of, flows, false).expect("valid benchmark amounts");
    assert!(actual.is_finite() && expected.is_finite());
    assert!(
        (actual - expected).abs() <= 1e-9 * expected.abs().max(1.0),
        "npv_amounts {actual} differs from independent scalar total {expected}"
    );
}

fn check_shaped_knots(curve: &DiscountCurve) {
    for (years, expected_df) in SHAPED_KNOTS {
        let actual_df = curve.df(years).expect("knot df");
        assert!(actual_df.is_finite());
        assert!((actual_df - expected_df).abs() <= 1e-12);
    }
}

fn bench_npv_flat_curve(c: &mut Criterion) {
    let mut group = c.benchmark_group("npv_flat_curve");

    for size in [10usize, 60, 360] {
        group.bench_with_input(BenchmarkId::new("money", size), &size, |b, &size| {
            let curve = flat_curve();
            let flows = money_flows(size);
            checked_npv(
                &curve,
                base_date(),
                &flows,
                match size {
                    10 => 9358.571853852056,
                    60 => 42327.19671073997,
                    360 => 80685.596589233,
                    _ => unreachable!(),
                },
            );
            b.iter(|| {
                let pv = npv(black_box(&curve), base_date(), black_box(&flows), false)
                    .expect("valid benchmark cashflows");
                black_box(pv);
            })
        });

        group.bench_with_input(BenchmarkId::new("amounts", size), &size, |b, &size| {
            let curve = flat_curve();
            let flows = amount_flows(size);
            checked_npv_amounts(
                &curve,
                base_date(),
                &flows,
                match size {
                    10 => 9358.571853852056,
                    60 => 42327.19671073997,
                    360 => 80685.596589233,
                    _ => unreachable!(),
                },
            );
            b.iter(|| {
                let pv = npv_amounts(black_box(&curve), base_date(), black_box(&flows), false)
                    .expect("valid benchmark amounts");
                black_box(pv);
            })
        });
    }

    group.finish();
}

fn bench_npv_shaped_curve(c: &mut Criterion) {
    let mut group = c.benchmark_group("npv_shaped_curve");

    for size in [10usize, 60, 360] {
        group.bench_with_input(BenchmarkId::new("money", size), &size, |b, &size| {
            let curve = shaped_curve();
            let flows = money_flows(size);
            check_shaped_knots(&curve);
            checked_npv(
                &curve,
                base_date(),
                &flows,
                match size {
                    10 => 9387.115523675497,
                    60 => 42029.63996456743,
                    360 => 78859.01419264727,
                    _ => unreachable!(),
                },
            );
            b.iter(|| {
                let pv = npv(black_box(&curve), base_date(), black_box(&flows), false)
                    .expect("valid benchmark cashflows");
                black_box(pv);
            })
        });

        group.bench_with_input(BenchmarkId::new("amounts", size), &size, |b, &size| {
            let curve = shaped_curve();
            let flows = amount_flows(size);
            check_shaped_knots(&curve);
            checked_npv_amounts(
                &curve,
                base_date(),
                &flows,
                match size {
                    10 => 9387.115523675497,
                    60 => 42029.63996456743,
                    360 => 78859.01419264727,
                    _ => unreachable!(),
                },
            );
            b.iter(|| {
                let pv = npv_amounts(black_box(&curve), base_date(), black_box(&flows), false)
                    .expect("valid benchmark amounts");
                black_box(pv);
            })
        });
    }

    group.finish();
}

fn bench_npv_edge_paths(c: &mut Criterion) {
    let mut group = c.benchmark_group("npv_edge_paths");

    group.bench_with_input(
        BenchmarkId::new("as_of_shifted_money", 60usize),
        &60usize,
        |b, &size| {
            let curve = shaped_curve();
            let as_of = base_date() + time::Duration::days(180);
            let flows = to_money_flows(&shifted_as_of_flows(as_of, size));
            check_shaped_knots(&curve);
            assert!(as_of > curve.base_date());
            checked_npv(&curve, as_of, &flows, 40141.65772699642);
            b.iter(|| {
                let pv = npv(
                    black_box(&curve),
                    black_box(as_of),
                    black_box(&flows),
                    false,
                )
                .expect("shifted npv");
                black_box(pv);
            })
        },
    );

    group.bench_with_input(
        BenchmarkId::new("as_of_shifted_amounts", 60usize),
        &60usize,
        |b, &size| {
            let curve = shaped_curve();
            let as_of = base_date() + time::Duration::days(180);
            let flows = shifted_as_of_flows(as_of, size);
            check_shaped_knots(&curve);
            assert!(as_of > curve.base_date());
            checked_npv_amounts(&curve, as_of, &flows, 40141.65772699642);
            b.iter(|| {
                let pv = npv_amounts(
                    black_box(&curve),
                    black_box(as_of),
                    black_box(&flows),
                    false,
                )
                .expect("shifted npv_amounts");
                black_box(pv);
            })
        },
    );

    group.bench_with_input(
        BenchmarkId::new("duplicate_dates_money", 180usize),
        &180usize,
        |b, _| {
            let curve = shaped_curve();
            let flows = to_money_flows(&duplicate_date_flows(30, 6));
            assert_eq!(flows.len(), 180);
            check_shaped_knots(&curve);
            checked_npv(&curve, base_date(), &flows, 56063.29480600108);
            b.iter(|| {
                let pv = npv(black_box(&curve), base_date(), black_box(&flows), false)
                    .expect("dup-date npv");
                black_box(pv);
            })
        },
    );

    group.bench_with_input(
        BenchmarkId::new("duplicate_dates_amounts", 180usize),
        &180usize,
        |b, _| {
            let curve = shaped_curve();
            let flows = duplicate_date_flows(30, 6);
            assert_eq!(flows.len(), 180);
            check_shaped_knots(&curve);
            checked_npv_amounts(&curve, base_date(), &flows, 56063.29480600108);
            b.iter(|| {
                let pv = npv_amounts(black_box(&curve), base_date(), black_box(&flows), false)
                    .expect("dup-date npv_amounts");
                black_box(pv);
            })
        },
    );

    group.finish();
}

criterion_group!(
    benches,
    bench_npv_flat_curve,
    bench_npv_shaped_curve,
    bench_npv_edge_paths,
);
criterion_main!(benches);
