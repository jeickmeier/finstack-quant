//! Warm year-cache calendar classification of all 365 dates in 2025.
//!
//! Calendar resolution, date construction and cache warming are outside timing
//! and run only for the selected case. These are not raw rule-scan or cold
//! year-materialization measurements.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::dates::{HolidayCalendar, calendar_by_id_strict};
use std::hint::black_box;
use time::{Date, Month};

const CALENDARS: &[&str] = &["asx", "nyse", "jpx", "bse", "sse"];

fn fixture(id: &str) -> (&'static dyn HolidayCalendar, Vec<Date>) {
    let cal = calendar_by_id_strict(id).expect("registered benchmark calendar");
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let dates: Vec<_> = (0..365).map(|i| start + time::Duration::days(i)).collect();
    assert_eq!(dates.len(), 365);
    assert_eq!(dates.last().expect("nonempty dates").year(), 2025);

    // Warm the year cache. One date may be a listed exception, which skips it.
    for &date in &dates {
        cal.is_holiday(date).expect("calendar lookup");
    }
    (cal, dates)
}

fn bench_is_holiday(c: &mut Criterion) {
    let mut group = c.benchmark_group("calendar_is_holiday_warm_2025");
    for id in CALENDARS {
        group.bench_with_input(BenchmarkId::new(*id, 365), id, |b, id| {
            let (cal, dates) = fixture(id);
            b.iter(|| {
                for &date in &dates {
                    black_box(cal.is_holiday(black_box(date)).expect("calendar lookup"));
                }
            });
        });
    }
    group.finish();
}

fn bench_is_business_day(c: &mut Criterion) {
    let mut group = c.benchmark_group("calendar_is_business_day_warm_2025");
    for id in CALENDARS {
        group.bench_with_input(BenchmarkId::new(*id, 365), id, |b, id| {
            let (cal, dates) = fixture(id);
            b.iter(|| {
                for &date in &dates {
                    black_box(
                        cal.is_business_day(black_box(date))
                            .expect("calendar lookup"),
                    );
                }
            });
        });
    }
    group.finish();
}

criterion_group!(benches, bench_is_holiday, bench_is_business_day);
criterion_main!(benches);
