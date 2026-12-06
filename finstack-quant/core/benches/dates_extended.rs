//! Checked benchmarks for extended calendar, date-adjustment, day-count, tenor, period, and volatility-clock paths.
//!
//! Because `year_cache::CACHE` is a process-wide private `OnceLock` spanning
//! `1970..=2150` with no public clear API, honest uncached rule evaluation is
//! measured via year `2151 > END_YEAR (2150)` on calendars with unbounded upper
//! coverage (`nyse`, `gblo`, `target2`, `usny`; `jpto` is bounded at `2150-12-31`
//! and is only queried inside `2025..2035`).
//!
//! Fixture construction and independent preflight assertions run inside each
//! selected Criterion case closure before timing.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, DayCountContext, DayCountContextState,
    PeriodId, Tenor, TenorUnit, VolatilityClock, adjust, build_periods, calendar_by_id_strict,
    create_date, ltm_window,
};
use std::hint::black_box;
use std::str::FromStr;
use time::{Duration, Month};

fn make_date(year: i32, month: Month, day: u8) -> Date {
    create_date(year, month, day).expect("valid fixture date")
}

fn year_dates(year: i32, days: i64) -> Vec<Date> {
    let start = make_date(year, Month::January, 1);
    (0..days).map(|d| start + Duration::days(d)).collect()
}

fn assert_close(actual: f64, expected: f64, tol: f64, label: &str) {
    assert!(actual.is_finite(), "{label}: non-finite actual={actual}");
    assert!(
        (actual - expected).abs() <= tol,
        "{label}: actual={actual} differs from expected={expected} (tol={tol})"
    );
}

fn bench_calendar_uncached_rule_scan_2151(c: &mut Criterion) {
    let mut group = c.benchmark_group("calendar_uncached_rule_scan_2151");

    for id in ["nyse", "gblo", "target2", "usny"] {
        group.bench_with_input(BenchmarkId::new("is_holiday", id), &id, |b, &id| {
            let cal = calendar_by_id_strict(id).expect("valid calendar");
            let dates = year_dates(2151, 365);
            let mut holidays = 0usize;
            let mut bdays = 0usize;
            for &d in &dates {
                let is_hol = cal.is_holiday(d).expect("2151 holiday");
                let is_bday = cal.is_business_day(d).expect("2151 bday");
                assert_eq!(is_bday, !d.is_weekend() && !is_hol);
                holidays += usize::from(is_hol);
                bdays += usize::from(is_bday);
            }
            assert!(
                holidays > 0 && holidays < 30,
                "{id}: unexpected 2151 holidays={holidays}"
            );
            assert!(
                (245..=262).contains(&bdays),
                "{id}: unexpected 2151 bdays={bdays}"
            );
            b.iter(|| {
                let mut count = 0usize;
                for &d in black_box(dates.as_slice()) {
                    count += usize::from(cal.is_holiday(black_box(d)).expect("2151 holiday"));
                }
                black_box(count)
            });
        });
    }

    for id in ["nyse", "target2"] {
        group.bench_with_input(BenchmarkId::new("count_1y", id), &id, |b, &id| {
            let cal = calendar_by_id_strict(id).expect("valid calendar");
            let start = make_date(2151, Month::January, 1);
            let end = make_date(2152, Month::January, 1);
            let dates = year_dates(2151, 365);
            let expected = dates
                .iter()
                .filter(|&&d| cal.is_business_day(d).expect("bday"))
                .count() as i32;
            let actual = cal.count_business_days(start, end).expect("2151 count");
            assert_eq!(actual, expected);
            assert!((245..=262).contains(&actual));
            b.iter(|| {
                black_box(
                    cal.count_business_days(black_box(start), black_box(end))
                        .expect("2151 count"),
                )
            });
        });
    }

    group.finish();
}

fn bench_calendar_joint_resolve(c: &mut Criterion) {
    let mut group = c.benchmark_group("calendar_joint_resolve");

    for (id, canonical_id, probe_closed) in [
        ("nyse+gblo", "gblo+nyse", make_date(2025, Month::July, 4)),
        (
            "usny+target2+jpto",
            "jpto+target2+usny",
            make_date(2025, Month::July, 4),
        ),
    ] {
        group.bench_function(id, |b| {
            let cal = calendar_by_id_strict(id).expect("joint calendar");
            assert_eq!(cal.calendar_id().as_deref(), Some(canonical_id));
            assert!(!cal.is_business_day(probe_closed).expect("union closed"));
            b.iter(|| black_box(calendar_by_id_strict(black_box(id)).expect("joint calendar")));
        });
    }

    group.finish();
}

fn bench_calendar_joint_ops(c: &mut Criterion) {
    let mut group = c.benchmark_group("calendar_joint_ops");

    for (id, members) in [
        ("nyse+gblo", vec!["nyse", "gblo"]),
        ("usny+target2+jpto", vec!["usny", "target2", "jpto"]),
    ] {
        group.bench_with_input(
            BenchmarkId::new("is_business_day_365", id),
            &(id, members.clone()),
            |b, (id, members)| {
                let cal = calendar_by_id_strict(id).expect("joint calendar");
                let member_cals: Vec<_> = members
                    .iter()
                    .map(|m| calendar_by_id_strict(m).expect("member"))
                    .collect();
                let dates = year_dates(2025, 365);
                for &d in &dates {
                    let expected = member_cals
                        .iter()
                        .all(|mc| mc.is_business_day(d).expect("member bday"));
                    assert_eq!(cal.is_business_day(d).expect("joint bday"), expected);
                }
                b.iter(|| {
                    let mut count = 0usize;
                    for &d in black_box(dates.as_slice()) {
                        count += usize::from(cal.is_business_day(black_box(d)).expect("bday"));
                    }
                    black_box(count)
                });
            },
        );

        for (span_label, end_year) in [("count_1y", 2026), ("count_10y", 2035)] {
            group.bench_with_input(
                BenchmarkId::new(span_label, id),
                &(id, members.clone(), end_year),
                |b, (id, members, end_year)| {
                    let cal = calendar_by_id_strict(id).expect("joint calendar");
                    let member_cals: Vec<_> = members
                        .iter()
                        .map(|m| calendar_by_id_strict(m).expect("member"))
                        .collect();
                    let start = make_date(2025, Month::January, 1);
                    let end = make_date(*end_year, Month::January, 1);
                    let mut expected = 0i32;
                    let mut cur = start;
                    while cur < end {
                        if member_cals
                            .iter()
                            .all(|mc| mc.is_business_day(cur).expect("member bday"))
                        {
                            expected += 1;
                        }
                        cur += Duration::days(1);
                    }
                    let actual = cal.count_business_days(start, end).expect("joint count");
                    assert_eq!(actual, expected);
                    b.iter(|| {
                        black_box(
                            cal.count_business_days(black_box(start), black_box(end))
                                .expect("joint count"),
                        )
                    });
                },
            );
        }
    }

    group.finish();
}

fn bench_date_adjust(c: &mut Criterion) {
    let mut group = c.benchmark_group("date_adjust");

    for (name, cal_id, input, conv, expected) in [
        (
            "following_holiday_target2",
            "target2",
            make_date(2025, Month::January, 1),
            BusinessDayConvention::Following,
            make_date(2025, Month::January, 2),
        ),
        (
            "modified_following_eom_target2",
            "target2",
            make_date(2025, Month::May, 31),
            BusinessDayConvention::ModifiedFollowing,
            make_date(2025, Month::May, 30),
        ),
        (
            "preceding_weekend_target2",
            "target2",
            make_date(2025, Month::January, 4),
            BusinessDayConvention::Preceding,
            make_date(2025, Month::January, 3),
        ),
        (
            "modified_following_joint",
            "nyse+gblo",
            make_date(2025, Month::May, 31),
            BusinessDayConvention::ModifiedFollowing,
            make_date(2025, Month::May, 30),
        ),
    ] {
        group.bench_function(name, |b| {
            let cal = calendar_by_id_strict(cal_id).expect("cal");
            let actual = adjust(input, conv, cal).expect("adjust");
            assert_eq!(actual, expected);
            b.iter(|| black_box(adjust(black_box(input), black_box(conv), cal).expect("adjust")));
        });
    }

    group.finish();
}

fn bench_date_add_business_days(c: &mut Criterion) {
    let mut group = c.benchmark_group("date_add_business_days");

    for (name, cal_id, n) in [
        ("t_plus_2_target2", "target2", 2i32),
        ("t_plus_30_target2", "target2", 30i32),
        ("t_plus_2_joint", "usny+target2+jpto", 2i32),
        ("t_plus_30_joint", "usny+target2+jpto", 30i32),
    ] {
        group.bench_function(name, |b| {
            let cal = calendar_by_id_strict(cal_id).expect("cal");
            let start = make_date(2025, Month::January, 2);
            let res = start.add_business_days(n, cal).expect("add_business_days");
            assert!(cal.is_business_day(res).expect("res bday"));
            let counted = cal
                .count_business_days(start + Duration::days(1), res + Duration::days(1))
                .expect("count check");
            assert_eq!(counted, n);
            b.iter(|| {
                black_box(
                    black_box(start)
                        .add_business_days(black_box(n), cal)
                        .expect("add_business_days"),
                )
            });
        });
    }

    group.finish();
}

fn bench_daycount_extended(c: &mut Criterion) {
    let mut group = c.benchmark_group("daycount_extended");

    group.bench_function("act_365l_leap", |b| {
        let start = make_date(2024, Month::February, 1);
        let end = make_date(2024, Month::March, 1);
        let ctx = DayCountContext {
            coupon_period: Some((
                make_date(2024, Month::January, 1),
                make_date(2024, Month::July, 1),
            )),
            ..Default::default()
        };
        let actual = DayCount::Act365L
            .year_fraction(start, end, ctx)
            .expect("Act365L leap");
        assert_close(actual, 29.0 / 366.0, 1e-15, "act_365l_leap");
        b.iter(|| {
            black_box(
                DayCount::Act365L
                    .year_fraction(black_box(start), black_box(end), black_box(ctx))
                    .expect("Act365L leap"),
            )
        });
    });

    group.bench_function("act_365l_nonleap", |b| {
        let start = make_date(2025, Month::February, 1);
        let end = make_date(2025, Month::March, 1);
        let ctx = DayCountContext {
            coupon_period: Some((
                make_date(2025, Month::January, 1),
                make_date(2025, Month::July, 1),
            )),
            ..Default::default()
        };
        let actual = DayCount::Act365L
            .year_fraction(start, end, ctx)
            .expect("Act365L nonleap");
        assert_close(actual, 28.0 / 365.0, 1e-15, "act_365l_nonleap");
        b.iter(|| {
            black_box(
                DayCount::Act365L
                    .year_fraction(black_box(start), black_box(end), black_box(ctx))
                    .expect("Act365L nonleap"),
            )
        });
    });

    for (name, end, expected) in [
        (
            "act_act_afb_1y",
            make_date(2025, Month::January, 15),
            1.0_f64,
        ),
        (
            "act_act_afb_10y",
            make_date(2034, Month::July, 15),
            10.0 + 182.0 / 366.0,
        ),
        (
            "act_act_afb_30y",
            make_date(2054, Month::July, 15),
            30.0 + 182.0 / 366.0,
        ),
    ] {
        group.bench_function(name, |b| {
            let start = make_date(2024, Month::January, 15);
            let ctx = DayCountContext::default();
            let actual = DayCount::ActActAfb
                .year_fraction(start, end, ctx)
                .expect("ActActAfb");
            assert_close(actual, expected, 1e-12, name);
            b.iter(|| {
                black_box(
                    DayCount::ActActAfb
                        .year_fraction(black_box(start), black_box(end), ctx)
                        .expect("ActActAfb"),
                )
            });
        });
    }

    group.bench_function("30_360_isda", |b| {
        let start = make_date(2025, Month::January, 31);
        let end = make_date(2025, Month::August, 31);
        let ctx = DayCountContext::default();
        let actual = DayCount::Thirty360Isda
            .year_fraction(start, end, ctx)
            .expect("30/360 ISDA");
        assert_close(actual, 210.0 / 360.0, 1e-15, "30_360_isda");
        b.iter(|| {
            black_box(
                DayCount::Thirty360Isda
                    .year_fraction(black_box(start), black_box(end), ctx)
                    .expect("30/360 ISDA"),
            )
        });
    });

    for (name, is_term, expected) in [
        ("30e_360_isda_ordinary", false, 180.0 / 360.0),
        ("30e_360_isda_terminal", true, 179.0 / 360.0),
    ] {
        group.bench_function(name, |b| {
            let start = make_date(2023, Month::August, 31);
            let end = make_date(2024, Month::February, 29);
            let ctx = DayCountContext {
                end_is_termination_date: Some(is_term),
                ..Default::default()
            };
            let actual = DayCount::ThirtyE360Isda
                .year_fraction(start, end, ctx)
                .expect("30E/360 ISDA");
            assert_close(actual, expected, 1e-15, name);
            b.iter(|| {
                black_box(
                    DayCount::ThirtyE360Isda
                        .year_fraction(black_box(start), black_box(end), black_box(ctx))
                        .expect("30E/360 ISDA"),
                )
            });
        });
    }

    group.bench_function("30_360_it", |b| {
        let start = make_date(2025, Month::January, 31);
        let end = make_date(2025, Month::February, 28);
        let ctx = DayCountContext::default();
        let actual = DayCount::Thirty360It
            .year_fraction(start, end, ctx)
            .expect("30/360 IT");
        assert_close(actual, 30.0 / 360.0, 1e-15, "30_360_it");
        b.iter(|| {
            black_box(
                DayCount::Thirty360It
                    .year_fraction(black_box(start), black_box(end), ctx)
                    .expect("30/360 IT"),
            )
        });
    });

    for (name, end, expected) in [
        ("nl_365_1y", make_date(2025, Month::January, 1), 1.0_f64),
        ("nl_365_10y", make_date(2034, Month::January, 1), 10.0),
        ("nl_365_30y", make_date(2054, Month::January, 1), 30.0),
    ] {
        group.bench_function(name, |b| {
            let start = make_date(2024, Month::January, 1);
            let ctx = DayCountContext::default();
            let actual = DayCount::Nl365
                .year_fraction(start, end, ctx)
                .expect("nl_365");
            assert_close(actual, expected, 1e-15, name);
            b.iter(|| {
                black_box(
                    DayCount::Nl365
                        .year_fraction(black_box(start), black_box(end), ctx)
                        .expect("nl_365"),
                )
            });
        });
    }

    group.bench_function("one_one", |b| {
        let start = make_date(2025, Month::January, 1);
        let end = make_date(2025, Month::July, 1);
        let ctx = DayCountContext::default();
        let actual = DayCount::OneOne
            .year_fraction(start, end, ctx)
            .expect("one_one");
        assert_eq!(actual, 1.0);
        b.iter(|| {
            black_box(
                DayCount::OneOne
                    .year_fraction(black_box(start), black_box(end), ctx)
                    .expect("one_one"),
            )
        });
    });

    for (name, cal_id, end) in [
        (
            "bus252_target2_10y",
            "target2",
            make_date(2035, Month::January, 1),
        ),
        (
            "bus252_joint_1y",
            "nyse+gblo",
            make_date(2026, Month::January, 1),
        ),
        (
            "bus252_joint_10y",
            "nyse+gblo",
            make_date(2035, Month::January, 1),
        ),
    ] {
        group.bench_function(name, |b| {
            let start = make_date(2025, Month::January, 1);
            let cal = calendar_by_id_strict(cal_id).expect("cal");
            let ctx = DayCountContext {
                calendar: Some(cal),
                ..Default::default()
            };
            let actual = DayCount::Bus252
                .year_fraction(start, end, ctx)
                .expect("bus_252");
            let expected = cal.count_business_days(start, end).expect("count") as f64 / 252.0;
            assert_close(actual, expected, 1e-15, name);
            b.iter(|| {
                black_box(
                    DayCount::Bus252
                        .year_fraction(black_box(start), black_box(end), black_box(ctx))
                        .expect("bus_252"),
                )
            });
        });
    }

    group.finish();
}

fn bench_tenor_ops(c: &mut Criterion) {
    let mut group = c.benchmark_group("tenor_ops");

    for (name, input, count, unit) in [
        ("parse_3m", "3M", 3u32, TenorUnit::Months),
        ("parse_10y", "10Y", 10u32, TenorUnit::Years),
        ("parse_2w", "2W", 2u32, TenorUnit::Weeks),
    ] {
        group.bench_function(name, |b| {
            let parsed = Tenor::parse(input).expect("tenor parse");
            assert_eq!(parsed.count(), count);
            assert_eq!(parsed.unit(), unit);
            b.iter(|| black_box(Tenor::parse(black_box(input)).expect("tenor parse")));
        });
    }

    group.bench_function("add_to_date_unadjusted_3m", |b| {
        let tenor = Tenor::new(3, TenorUnit::Months).expect("3M");
        let start = make_date(2025, Month::January, 31);
        let actual = tenor
            .add_to_date(start, None, BusinessDayConvention::Unadjusted)
            .expect("add_to_date unadj");
        assert_eq!(actual, make_date(2025, Month::April, 30));
        b.iter(|| {
            black_box(
                black_box(&tenor)
                    .add_to_date(black_box(start), None, BusinessDayConvention::Unadjusted)
                    .expect("add_to_date unadj"),
            )
        });
    });

    group.bench_function("add_to_date_mod_following_2m", |b| {
        let tenor = Tenor::new(2, TenorUnit::Months).expect("2M");
        let cal = calendar_by_id_strict("target2").expect("target2");
        let start = make_date(2025, Month::March, 31);
        // 2025-03-31 + 2M = Sat 2025-05-31 -> ModifiedFollowing rolls back to Fri 2025-05-30.
        let actual = tenor
            .add_to_date(start, Some(cal), BusinessDayConvention::ModifiedFollowing)
            .expect("add_to_date MF");
        assert_eq!(actual, make_date(2025, Month::May, 30));
        b.iter(|| {
            black_box(
                black_box(&tenor)
                    .add_to_date(
                        black_box(start),
                        Some(cal),
                        BusinessDayConvention::ModifiedFollowing,
                    )
                    .expect("add_to_date MF"),
            )
        });
    });

    group.finish();
}

fn bench_period_ops(c: &mut Criterion) {
    let mut group = c.benchmark_group("period_ops");

    group.bench_function("period_id_from_str_q", |b| {
        let parsed = PeriodId::from_str("2025Q3").expect("quarter");
        assert_eq!(parsed, PeriodId::quarter(2025, 3).expect("q3"));
        b.iter(|| black_box(PeriodId::from_str(black_box("2025Q3")).expect("quarter")));
    });

    group.bench_function("period_id_from_str_m", |b| {
        let parsed = PeriodId::from_str("2025M11").expect("month");
        assert_eq!(parsed, PeriodId::month(2025, 11).expect("m11"));
        b.iter(|| black_box(PeriodId::from_str(black_box("2025M11")).expect("month")));
    });

    group.bench_function("period_id_from_str_fy", |b| {
        let parsed = PeriodId::from_str("FY2025Q2").expect("fiscal quarter");
        assert!(parsed.is_fiscal() && parsed.year() == 2025 && parsed.index() == 2);
        b.iter(|| black_box(PeriodId::from_str(black_box("FY2025Q2")).expect("fiscal")));
    });

    group.bench_function("build_periods_quarterly_5y", |b| {
        let plan = build_periods("2021Q1..2025Q4", Some("2024Q4")).expect("5y quarterly");
        assert_eq!(plan.len(), 20);
        assert!(plan[15].is_actual && !plan[16].is_actual);
        drop(plan);
        b.iter(|| {
            black_box(
                build_periods(black_box("2021Q1..2025Q4"), black_box(Some("2024Q4")))
                    .expect("5y quarterly"),
            )
        });
    });

    group.bench_function("build_periods_monthly_10y", |b| {
        let plan = build_periods("2016M01..2025M12", Some("2024M12")).expect("10y monthly");
        assert_eq!(plan.len(), 120);
        assert!(plan[107].is_actual && !plan[108].is_actual);
        drop(plan);
        b.iter(|| {
            black_box(
                build_periods(black_box("2016M01..2025M12"), black_box(Some("2024M12")))
                    .expect("10y monthly"),
            )
        });
    });

    group.bench_function("ltm_window_quarterly", |b| {
        let plan = build_periods("2020Q1..2025Q4", None).expect("quarterly plan");
        let target = PeriodId::quarter(2025, 4).expect("target");
        let w = ltm_window(target, &plan).expect("ltm quarterly");
        assert!(w.is_complete() && w.slots.len() == 4);
        drop(w);
        b.iter(|| black_box(ltm_window(black_box(target), black_box(&plan)).expect("ltm")));
    });

    group.bench_function("ltm_window_monthly", |b| {
        let plan = build_periods("2016M01..2025M12", None).expect("monthly plan");
        let target = PeriodId::month(2025, 12).expect("target");
        let w = ltm_window(target, &plan).expect("ltm monthly");
        assert!(w.is_complete() && w.slots.len() == 12);
        drop(w);
        b.iter(|| black_box(ltm_window(black_box(target), black_box(&plan)).expect("ltm")));
    });

    group.bench_function("ltm_window_daily", |b| {
        let plan = build_periods("2024D001..2025D365", None).expect("daily plan");
        let target = PeriodId::day(2025, 365).expect("target");
        let w = ltm_window(target, &plan).expect("ltm daily");
        assert!(w.is_complete() && w.slots.len() == 365);
        drop(w);
        b.iter(|| black_box(ltm_window(black_box(target), black_box(&plan)).expect("ltm")));
    });

    group.finish();
}

fn bench_volatility_clock_expiry_time(c: &mut Criterion) {
    let mut group = c.benchmark_group("volatility_clock_expiry_time");

    group.bench_function("bus252_target2_1y", |b| {
        let ref_date = make_date(2025, Month::January, 15);
        let expiry = make_date(2026, Month::January, 15);
        let state = DayCountContextState::new(Some("target2".into()), None, None, None, None)
            .expect("state");
        let clock = VolatilityClock::new(ref_date, DayCount::Bus252, state).expect("clock");
        let cal = calendar_by_id_strict("target2").expect("target2");
        let expected = DayCount::Bus252
            .year_fraction(
                ref_date,
                expiry,
                DayCountContext {
                    calendar: Some(cal),
                    ..Default::default()
                },
            )
            .expect("ref yf");
        assert_close(
            clock.expiry_time(expiry).expect("expiry_time"),
            expected,
            1e-12,
            "bus252_target2_1y",
        );
        b.iter(|| {
            black_box(
                black_box(&clock)
                    .expiry_time(black_box(expiry))
                    .expect("expiry_time"),
            )
        });
    });

    group.bench_function("bus252_joint_1y", |b| {
        let ref_date = make_date(2025, Month::January, 15);
        let expiry = make_date(2026, Month::January, 15);
        let state = DayCountContextState::new(Some("usny+target2".into()), None, None, None, None)
            .expect("state");
        let clock = VolatilityClock::new(ref_date, DayCount::Bus252, state).expect("clock");
        assert_eq!(clock.get_context().get_calendar_id(), Some("target2+usny"));
        let cal = calendar_by_id_strict("target2+usny").expect("joint");
        let expected = DayCount::Bus252
            .year_fraction(
                ref_date,
                expiry,
                DayCountContext {
                    calendar: Some(cal),
                    ..Default::default()
                },
            )
            .expect("ref yf");
        assert_close(
            clock.expiry_time(expiry).expect("expiry_time"),
            expected,
            1e-12,
            "bus252_joint_1y",
        );
        b.iter(|| {
            black_box(
                black_box(&clock)
                    .expiry_time(black_box(expiry))
                    .expect("expiry_time"),
            )
        });
    });

    group.bench_function("act_365f_1y", |b| {
        let ref_date = make_date(2025, Month::January, 15);
        let expiry = make_date(2026, Month::January, 15);
        let clock =
            VolatilityClock::new(ref_date, DayCount::Act365F, DayCountContextState::default())
                .expect("clock");
        assert_close(
            clock.expiry_time(expiry).expect("expiry_time"),
            1.0,
            1e-15,
            "act_365f_1y",
        );
        b.iter(|| {
            black_box(
                black_box(&clock)
                    .expiry_time(black_box(expiry))
                    .expect("expiry_time"),
            )
        });
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_calendar_uncached_rule_scan_2151,
    bench_calendar_joint_resolve,
    bench_calendar_joint_ops,
    bench_date_adjust,
    bench_date_add_business_days,
    bench_daycount_extended,
    bench_tenor_ops,
    bench_period_ops,
    bench_volatility_clock_expiry_time,
);
criterion_main!(benches);
