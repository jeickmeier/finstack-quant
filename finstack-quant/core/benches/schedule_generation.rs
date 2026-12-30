//! Schedule construction across frequencies, genuinely irregular stubs, tenor,
//! EOM and IMM rules, plus clone-and-visit/collect workflows.
//! Each selected case creates its own untimed fixture. Construction cases time
//! the complete builder.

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

fn bench_build(b: &mut Bencher<'_>, build: impl Fn() -> Schedule) {
    // The untimed build also caches the calendar years of an adjusted schedule.
    let schedule = build();
    assert_eq!(
        schedule.get_payment_dates().len(),
        schedule.get_dates().len() - 1
    );
    b.iter(|| black_box(build()));
}

fn bench_frequency_variants(c: &mut Criterion) {
    let mut group = c.benchmark_group("schedule_frequency");
    for (name, frequency) in [
        ("monthly", Tenor::monthly()),
        ("quarterly", Tenor::quarterly()),
        ("semi_annual", Tenor::semi_annual()),
        ("annual", Tenor::annual()),
    ] {
        group.bench_function(name, |b| {
            let start = start_date();
            let end = end_date_years(10);
            bench_build(b, || {
                Schedule::builder(start, end)
                    .expect("date range")
                    .stub_rule(finstack_quant_core::dates::StubKind::None)
                    .grid(finstack_quant_core::dates::GridMode::Natural)
                    .unadjusted()
                    .frequency(frequency)
                    .build()
                    .expect("valid frequency schedule")
            });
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
            bench_build(b, || {
                Schedule::builder(start, end)
                    .expect("date range")
                    .grid(finstack_quant_core::dates::GridMode::Natural)
                    .unadjusted()
                    .frequency(Tenor::quarterly())
                    .stub_rule(stub)
                    .build()
                    .expect("valid stub schedule")
            });
        });
    }
    group.finish();
}

fn bench_tenor_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("schedule_tenor_scaling");
    for (name, frequency) in [
        ("quarterly", Tenor::quarterly()),
        ("monthly", Tenor::monthly()),
    ] {
        for years in [1, 2, 5, 10, 20, 30] {
            group.bench_with_input(
                BenchmarkId::new(name, format!("{years}y")),
                &years,
                |b, &years| {
                    let start = start_date();
                    let end = end_date_years(years);
                    bench_build(b, || {
                        Schedule::builder(start, end)
                            .expect("date range")
                            .stub_rule(finstack_quant_core::dates::StubKind::None)
                            .grid(finstack_quant_core::dates::GridMode::Natural)
                            .unadjusted()
                            .frequency(frequency)
                            .build()
                            .expect("valid tenor schedule")
                    });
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
            bench_build(b, || {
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
            });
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
                    bench_build(b, || {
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
                    });
                },
            );
        }
    }
    group.finish();
}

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
            let build = || {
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
            };
            if convention.is_some() {
                // A date must fall on a closed day, or no adjustment is timed.
                let schedule = build();
                assert_ne!(schedule.get_payment_dates(), &schedule.get_dates()[1..]);
            }
            bench_build(b, build);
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
            let schedule = Schedule::builder(start_date(), end_date_years(30))
                .expect("date range")
                .stub_rule(finstack_quant_core::dates::StubKind::None)
                .grid(finstack_quant_core::dates::GridMode::Natural)
                .unadjusted()
                .frequency(Tenor::monthly())
                .build()
                .expect("valid iteration fixture");
            assert_eq!(
                schedule.get_payment_dates().len(),
                schedule.get_dates().len() - 1
            );
            if collect {
                b.iter(|| {
                    let dates: Vec<_> = black_box(schedule.clone()).into_iter().collect();
                    black_box(dates)
                });
            } else {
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
