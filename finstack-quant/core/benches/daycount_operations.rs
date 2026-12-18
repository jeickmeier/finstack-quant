//! Checked day-count conventions, effective ISMA contexts and TARGET2 Bus/252.
//! Fixtures and numerical preflights run only inside each selected case.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::dates::{
    Date, DateExt, DayCount, DayCountContext, Tenor, calendar_by_id_strict,
};
use std::hint::black_box;
use time::Month;

fn date(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).expect("valid benchmark date")
}

fn assert_fraction(actual: f64, expected: f64) {
    assert!(actual.is_finite() && expected.is_finite());
    assert!(
        (actual - expected).abs() <= 1e-12,
        "year fraction {actual} differs from reference {expected}"
    );
}

fn bench_daycount_year_fraction(c: &mut Criterion) {
    let conventions = [
        (
            "act_360",
            DayCount::Act360,
            [
                1.013_888_888_888_888_8,
                5.072_222_222_222_222,
                10.144_444_444_444_444,
            ],
        ),
        (
            "act_365f",
            DayCount::Act365F,
            [1.0, 5.002_739_726_027_397, 10.005_479_452_054_795],
        ),
        ("act_act", DayCount::ActAct, [1., 5., 10.]),
        ("30_360", DayCount::Thirty360, [1., 5., 10.]),
        ("30e_360", DayCount::ThirtyE360, [1., 5., 10.]),
    ];
    let mut group = c.benchmark_group("daycount_year_fraction");
    for (name, convention, fractions) in conventions {
        for (years, expected) in [1, 5, 10].into_iter().zip(fractions) {
            group.bench_function(format!("{name}_{years}y"), |b| {
                let start = date(2025, Month::January, 1);
                let end = date(2025 + years, Month::January, 1);
                let actual = convention
                    .year_fraction(start, end, DayCountContext::default())
                    .expect("valid day-count fixture");
                assert_fraction(actual, expected);
                b.iter(|| {
                    let yf = black_box(convention)
                        .year_fraction(black_box(start), black_box(end), DayCountContext::default())
                        .expect("valid day-count fixture");
                    black_box(yf)
                });
            });
        }
    }
    group.finish();
}

fn bench_daycount_actact_isma(c: &mut Criterion) {
    let frequencies = [
        ("Annual", Tenor::annual(), 2025, Month::January, 1.0),
        ("SemiAnnual", Tenor::semi_annual(), 2024, Month::July, 0.5),
        ("Quarterly", Tenor::quarterly(), 2024, Month::April, 0.25),
        (
            "Monthly",
            Tenor::monthly(),
            2024,
            Month::February,
            0.083_333_333_333_333_33,
        ),
    ];
    for (name, frequency, end_year, end_month, expected) in frequencies {
        c.bench_function(&format!("daycount_actact_isma_frequency_{name}"), |b| {
            let start = date(2024, Month::January, 1);
            let end = date(end_year, end_month, 1);
            let ctx = DayCountContext {
                frequency: Some(frequency),
                coupon_period: Some((start, end)),
                ..DayCountContext::default()
            };
            assert!(start < end);
            assert_fraction(
                DayCount::ActActIsma
                    .year_fraction(start, end, ctx)
                    .expect("regular coupon"),
                expected,
            );
            b.iter(|| {
                black_box(
                    DayCount::ActActIsma
                        .year_fraction(black_box(start), black_box(end), ctx)
                        .expect("regular coupon"),
                )
            });
        });
    }
    c.bench_function("daycount_actact_isma_reference_partial", |b| {
        let start = date(2024, Month::February, 15);
        let end = date(2024, Month::May, 15);
        let reference_start = date(2024, Month::January, 1);
        let reference_end = date(2024, Month::July, 1);
        let ctx = DayCountContext {
            frequency: Some(Tenor::semi_annual()),
            coupon_period: Some((reference_start, reference_end)),
            ..DayCountContext::default()
        };
        assert!(reference_start < start && end < reference_end);
        let expected = 0.24725274725274726;
        assert_fraction(
            DayCount::ActActIsma
                .year_fraction(start, end, ctx)
                .expect("partial coupon"),
            expected,
        );
        b.iter(|| {
            black_box(
                DayCount::ActActIsma
                    .year_fraction(black_box(start), black_box(end), ctx)
                    .expect("partial coupon"),
            )
        });
    });
}

fn bench_daycount_bus252(c: &mut Criterion) {
    let periods = [
        ("1m", 2025, Month::February),
        ("3m", 2025, Month::April),
        ("6m", 2025, Month::July),
        ("1y", 2026, Month::January),
    ];
    for (name, end_year, end_month) in periods {
        c.bench_function(&format!("daycount_bus252_{name}"), |b| {
            let calendar = calendar_by_id_strict("target2").expect("TARGET2 calendar");
            let start = date(2025, Month::January, 1);
            let end = date(end_year, end_month, 1);
            assert!(start < end);
            let expected = match name {
                "1m" => 0.0873015873015873,
                "3m" => 0.25,
                "6m" => 0.49603174603174605,
                "1y" => 1.0119047619047619,
                _ => unreachable!(),
            };
            let ctx = DayCountContext {
                calendar: Some(calendar),
                ..DayCountContext::default()
            };
            assert_fraction(
                DayCount::Bus252
                    .year_fraction(start, end, ctx)
                    .expect("valid Bus/252"),
                expected,
            );
            b.iter(|| {
                black_box(
                    DayCount::Bus252
                        .year_fraction(black_box(start), black_box(end), ctx)
                        .expect("valid Bus/252"),
                )
            });
        });
    }
    c.bench_function("daycount_bus252_empty", |b| {
        let calendar = calendar_by_id_strict("target2").expect("TARGET2 calendar");
        let start = date(2025, Month::January, 1);
        let ctx = DayCountContext {
            calendar: Some(calendar),
            ..DayCountContext::default()
        };
        assert_fraction(
            DayCount::Bus252
                .year_fraction(start, start, ctx)
                .expect("empty period"),
            0.0,
        );
        b.iter(|| {
            black_box(
                DayCount::Bus252
                    .year_fraction(black_box(start), black_box(start), ctx)
                    .expect("empty period"),
            )
        });
    });
}

fn bench_daycount_batch_calculations(c: &mut Criterion) {
    let mut group = c.benchmark_group("daycount_batch");
    let size = 100;
    group.bench_with_input(
        BenchmarkId::new("year_fractions", size),
        &size,
        |b, &size| {
            let start = date(2025, Month::January, 1);
            let dates: Vec<_> = (1..=size)
                .map(|i| start.add_months(i).expect("valid monthly grid"))
                .collect();
            let calculate = || {
                dates
                    .iter()
                    .map(|&end| {
                        DayCount::Act360
                            .year_fraction(start, end, DayCountContext::default())
                            .expect("valid batch date")
                    })
                    .collect::<Vec<_>>()
            };
            let results = calculate();
            assert_eq!(results.len(), size as usize);
            let expected: Vec<f64> =
                serde_json::from_str(include_str!("data/fractions.json")).expect("ACT/360 grid");
            assert_eq!(expected.len(), results.len());
            for (expected, &actual) in expected.into_iter().zip(&results) {
                assert_fraction(actual, expected);
            }
            b.iter(|| black_box(calculate()));
        },
    );
    group.finish();
}

criterion_group!(
    benches,
    bench_daycount_year_fraction,
    bench_daycount_actact_isma,
    bench_daycount_bus252,
    bench_daycount_batch_calculations,
);
criterion_main!(benches);
