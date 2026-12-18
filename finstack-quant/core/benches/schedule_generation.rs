//! Checked schedule construction across frequencies, genuinely irregular stubs,
//! tenor, EOM and IMM rules, plus clone-and-visit/collect workflows.
//! Each selected case creates and checks its own untimed fixture. Construction
//! cases time the complete builder and consume every emitted schedule field.

use criterion::{Bencher, BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::dates::{BusinessDayConvention, Schedule, StubKind, Tenor};
use std::hint::black_box;
use time::{Date, Month};

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).expect("month"), day)
        .expect("valid benchmark date")
}

fn start_date() -> Date {
    date(2025, 1, 15)
}

fn end_date_years(years: u32) -> Date {
    date(2025 + years as i32, 1, 15)
}

// Fixed dates from independent Gregorian and QuantLib calendar tables.
fn dates(case: &str) -> Vec<Date> {
    let mut refs: std::collections::BTreeMap<String, Vec<Date>> =
        serde_json::from_str(include_str!("data/schedules.json")).expect("schedule tables");
    refs.remove(case).expect("schedule case")
}

fn check_schedule(schedule: &Schedule, dates: &[Date], payments: &[Date]) {
    assert_eq!(schedule.get_dates(), dates);
    assert_eq!(schedule.get_payment_dates(), payments);
    assert_eq!(
        schedule.get_payment_dates().len(),
        schedule.get_dates().len() - 1
    );
    assert!(
        schedule
            .get_dates()
            .windows(2)
            .all(|pair| pair[0] < pair[1])
    );
    assert!(schedule.get_fixing_dates().is_empty());
}

fn bench_build(
    b: &mut Bencher<'_>,
    build: impl Fn() -> Schedule,
    dates: &[Date],
    payments: &[Date],
) {
    check_schedule(&build(), dates, payments);
    b.iter(|| black_box(build()));
}

fn bench_frequency_variants(c: &mut Criterion) {
    let mut group = c.benchmark_group("schedule_frequency");
    for (name, frequency, months) in [
        ("monthly", Tenor::monthly(), 1),
        ("quarterly", Tenor::quarterly(), 3),
        ("semi_annual", Tenor::semi_annual(), 6),
        ("annual", Tenor::annual(), 12),
    ] {
        group.bench_function(name, |b| {
            let start = start_date();
            let end = end_date_years(10);
            let expected = dates(&format!("{months}m_10y"));
            bench_build(
                b,
                || {
                    Schedule::builder(start, end)
                        .expect("date range")
                        .stub_rule(finstack_quant_core::dates::StubKind::None)
                        .grid(finstack_quant_core::dates::GridMode::Natural)
                        .unadjusted()
                        .frequency(frequency)
                        .build()
                        .expect("valid frequency schedule")
                },
                &expected,
                &expected[1..],
            );
        });
    }
    group.finish();
}

fn bench_stub_conventions(c: &mut Criterion) {
    let mut group = c.benchmark_group("schedule_stub_kind");
    for (name, stub) in [
        ("aligned_none", StubKind::None),
        ("irregular_short_front", StubKind::ShortFront),
        ("irregular_short_back", StubKind::ShortBack),
        ("irregular_long_front", StubKind::LongFront),
        ("irregular_long_back", StubKind::LongBack),
    ] {
        group.bench_function(name, |b| {
            let start = start_date();
            let end = if stub == StubKind::None {
                end_date_years(10)
            } else {
                date(2035, 2, 28)
            };
            let expected = dates(name);
            bench_build(
                b,
                || {
                    Schedule::builder(start, end)
                        .expect("date range")
                        .grid(finstack_quant_core::dates::GridMode::Natural)
                        .unadjusted()
                        .frequency(Tenor::quarterly())
                        .stub_rule(stub)
                        .build()
                        .expect("valid stub schedule")
                },
                &expected,
                &expected[1..],
            );
        });
    }
    group.finish();
}

fn bench_tenor_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("schedule_tenor_scaling");
    for (name, frequency, months) in [
        ("quarterly", Tenor::quarterly(), 3),
        ("monthly", Tenor::monthly(), 1),
    ] {
        for years in [1, 2, 5, 10, 20, 30] {
            group.bench_with_input(
                BenchmarkId::new(name, format!("{years}y")),
                &years,
                |b, &years| {
                    let start = start_date();
                    let end = end_date_years(years);
                    let expected = dates(&format!("{months}m_{years}y"));
                    bench_build(
                        b,
                        || {
                            Schedule::builder(start, end)
                                .expect("date range")
                                .stub_rule(finstack_quant_core::dates::StubKind::None)
                                .grid(finstack_quant_core::dates::GridMode::Natural)
                                .unadjusted()
                                .frequency(frequency)
                                .build()
                                .expect("valid tenor schedule")
                        },
                        &expected,
                        &expected[1..],
                    );
                },
            );
        }
    }
    group.finish();
}

fn bench_end_of_month(c: &mut Criterion) {
    let mut group = c.benchmark_group("schedule_eom");
    for (name, eom) in [("eom_false", false), ("eom_true", true)] {
        group.bench_function(name, |b| {
            // February month-end distinguishes preserving day 28 from snapping
            // later months to their last day; a January-31 anchor did not.
            let start = date(2025, 2, 28);
            let end = date(2035, 2, 28);
            let expected = dates(name);
            bench_build(
                b,
                || {
                    Schedule::builder(start, end)
                        .expect("date range")
                        .stub_rule(finstack_quant_core::dates::StubKind::None)
                        .unadjusted()
                        .frequency(Tenor::monthly())
                        .grid(if eom {
                            finstack_quant_core::dates::GridMode::EndOfMonth
                        } else {
                            finstack_quant_core::dates::GridMode::Natural
                        })
                        .build()
                        .expect("valid EOM schedule")
                },
                &expected,
                &expected[1..],
            );
        });
    }
    group.finish();
}

/// First date of an IMM schedule: CDS accrues from the prior roll; a
/// standard IMM grid starts on its own on-cycle anchor (2025-03-19).
fn imm_start(cds: bool) -> Date {
    if cds {
        date(2024, 12, 20)
    } else {
        date(2025, 3, 19)
    }
}

fn bench_imm_schedules(c: &mut Criterion) {
    let mut group = c.benchmark_group("schedule_imm");
    for years in [1, 5, 10] {
        for (name, cds) in [("cds_imm", true), ("standard_imm", false)] {
            group.bench_with_input(
                BenchmarkId::new(name, format!("{years}y")),
                &years,
                |b, &years| {
                    let start = imm_start(cds);
                    let end = end_date_years(years);
                    let expected = dates(&format!("{name}_{years}"));
                    bench_build(
                        b,
                        || {
                            let builder = Schedule::builder(start, end)
                                .expect("date range")
                                .frequency(finstack_quant_core::dates::Tenor::monthly())
                                .stub_rule(finstack_quant_core::dates::StubKind::None)
                                .grid(finstack_quant_core::dates::GridMode::Natural)
                                .unadjusted();
                            let builder = if cds {
                                builder
                                    .frequency(finstack_quant_core::dates::Tenor::quarterly())
                                    .stub_rule(finstack_quant_core::dates::StubKind::ShortBack)
                            } else {
                                builder
                                    .grid(finstack_quant_core::dates::GridMode::QuarterlyImm)
                                    .frequency(finstack_quant_core::dates::Tenor::quarterly())
                                    .stub_rule(finstack_quant_core::dates::StubKind::ShortBack)
                            };
                            builder.build().expect("valid IMM schedule")
                        },
                        &expected,
                        &expected[1..],
                    );
                },
            );
        }
    }
    group.finish();
}

// Independent date scan for the benchmark's payment-date expectation.
fn bench_business_day_adjustment(c: &mut Criterion) {
    let mut group = c.benchmark_group("schedule_bday_adjust");
    for (name, convention) in [
        ("unadjusted", None),
        (
            "mod_following_nyse",
            Some(BusinessDayConvention::ModifiedFollowing),
        ),
        ("following_nyse", Some(BusinessDayConvention::Following)),
    ] {
        group.bench_function(name, |b| {
            let start = start_date();
            let end = end_date_years(10);
            let expected = dates("3m_10y");
            let payments = dates(name);
            if convention.is_some() {
                assert_ne!(payments, expected[1..]);
            }
            bench_build(
                b,
                || {
                    let builder = Schedule::builder(start, end)
                        .expect("date range")
                        .stub_rule(finstack_quant_core::dates::StubKind::None)
                        .grid(finstack_quant_core::dates::GridMode::Natural)
                        .unadjusted()
                        .frequency(Tenor::quarterly());
                    let builder = match convention {
                        Some(convention) => builder.adjust_with(convention, "nyse"),
                        None => builder,
                    };
                    builder.build().expect("valid adjusted schedule")
                },
                &expected,
                &payments,
            );
        });
    }
    group.finish();
}

fn visit_dates(schedule: Schedule) -> (usize, i64) {
    schedule.into_iter().fold((0, 0), |(count, checksum), day| {
        (
            count + 1,
            checksum + i64::from(black_box(day).to_julian_day()),
        )
    })
}

fn bench_schedule_iteration(c: &mut Criterion) {
    let mut group = c.benchmark_group("schedule_iteration");
    for (name, collect) in [
        ("clone_and_visit_30y_monthly", false),
        ("clone_and_collect_30y_monthly", true),
    ] {
        group.bench_function(name, |b| {
            let expected = dates("1m_30y");
            let schedule = Schedule::builder(start_date(), end_date_years(30))
                .expect("date range")
                .stub_rule(finstack_quant_core::dates::StubKind::None)
                .grid(finstack_quant_core::dates::GridMode::Natural)
                .unadjusted()
                .frequency(Tenor::monthly())
                .build()
                .expect("valid iteration fixture");
            check_schedule(&schedule, &expected, &expected[1..]);
            if collect {
                let collected: Vec<_> = schedule.clone().into_iter().collect();
                assert_eq!(collected, expected);
                b.iter(|| {
                    let dates: Vec<_> = black_box(schedule.clone()).into_iter().collect();
                    black_box(dates)
                });
            } else {
                let checksum: i64 = 890286894;
                assert_eq!(visit_dates(schedule.clone()), (361, checksum));
                b.iter(|| black_box(visit_dates(black_box(schedule.clone()))));
            }
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_frequency_variants,
    bench_stub_conventions,
    bench_tenor_scaling,
    bench_end_of_month,
    bench_imm_schedules,
    bench_business_day_adjustment,
    bench_schedule_iteration,
);
criterion_main!(benches);
