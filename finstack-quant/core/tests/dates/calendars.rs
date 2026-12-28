//! Calendar tests (sample-based to reduce duplication)

use super::common::{by_id, make_date};
use finstack_quant_core::dates::{
    BusinessDayConvention, CalendarPeriod, CalendarPurpose, CoverageBasis, Date, DateExt,
    HolidayCalendar, adjust, available_calendars, calendar_by_id_strict,
};
use std::collections::HashSet;

fn holiday_set(cal: &dyn HolidayCalendar, year: i32) -> HashSet<Date> {
    (1..=366)
        .filter_map(|d| Date::from_ordinal_date(year, d).ok())
        .filter(|&dt| cal.is_holiday(dt).expect("calendar lookup"))
        .collect()
}

#[test]
fn calendars_match_complete_published_years_including_open_days() {
    let rows = include_str!("fixtures/published_weekday_closures.csv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .skip(1);
    // Offline Python datetime expansion of the published closures above.
    // Each character records a session from January 1 onward, including
    // weekends. The full-year business-day count is a separate fixed control.
    let expected = include_str!("fixtures/published_sessions.csv")
        .lines()
        .skip(1);
    assert_eq!(rows.clone().count(), expected.clone().count());
    for (row, sessions) in rows.zip(expected) {
        let fields: Vec<_> = row.split(',').collect();
        assert_eq!(fields.len(), 3, "invalid fixture row {row}");
        let id = fields[0];
        let year = fields[1].parse::<i32>().unwrap();
        let calendar = calendar_by_id_strict(id).unwrap();
        let closed: HashSet<_> = fields[2]
            .split(';')
            .map(|value| {
                let (month, day) = value.split_once('-').unwrap();
                make_date(year, month.parse().unwrap(), day.parse().unwrap())
            })
            .collect();
        for day in closed {
            assert!(!calendar.is_business_day(day).unwrap(), "{id} {day}");
        }

        let control: Vec<_> = sessions.split(',').collect();
        assert_eq!(&control[..2], &fields[..2]);
        let expected_count = control[2].parse::<i32>().unwrap();
        let states = control[3];
        assert_eq!(states.len(), usize::from(make_date(year, 12, 31).ordinal()));
        for (index, state) in states.bytes().enumerate() {
            let date = Date::from_ordinal_date(year, u16::try_from(index + 1).unwrap()).unwrap();
            let open = match state {
                b'1' => true,
                b'0' => false,
                _ => panic!("invalid session {id} {date}"),
            };
            assert_eq!(
                calendar.is_business_day(date).expect("calendar lookup"),
                open,
                "{id} {date}"
            );
        }
        assert_eq!(
            calendar
                .count_business_days(make_date(year, 1, 1), make_date(year + 1, 1, 1))
                .expect("calendar lookup"),
            expected_count,
            "{id}: full-year accrual count {year}"
        );
    }
}

#[test]
fn india_cash_sessions_include_emergency_closures_and_weekend_trading() {
    for id in ["bse", "nse"] {
        let calendar = by_id(id);
        for (year, month, day, open) in [
            (2005, 7, 27, true),
            (2005, 7, 28, false),
            (2005, 7, 29, true),
            (2008, 11, 26, true),
            (2008, 11, 27, false),
            (2008, 11, 28, true),
            (2012, 4, 28, true),
            (2013, 11, 14, true),
            (2013, 11, 15, false),
            (2015, 2, 28, true),
            (2020, 2, 1, true),
            (2023, 6, 28, true),
            (2023, 6, 29, false),
        ] {
            let date = make_date(year, month, day);
            assert_eq!(calendar.is_business_day(date).unwrap(), open, "{id} {date}");
            assert_eq!(calendar.is_holiday(date).unwrap(), !open, "{id} {date}");
        }
    }
}

#[test]
fn calendar_conventions_preserve_neighboring_open_dates() {
    for id in ["cato", "tsx"] {
        let calendar = calendar_by_id_strict(id).unwrap();
        assert_eq!(
            adjust(
                make_date(2026, 5, 18),
                BusinessDayConvention::Following,
                calendar
            )
            .unwrap(),
            make_date(2026, 5, 19)
        );
        assert!(
            calendar
                .is_business_day(make_date(2026, 5, 25))
                .expect("calendar lookup")
        );
    }
    for id in ["asx", "auce"] {
        let calendar = calendar_by_id_strict(id).unwrap();
        assert!(
            !calendar
                .is_business_day(make_date(2024, 1, 26))
                .expect("calendar lookup")
        );
        assert!(
            calendar
                .is_business_day(make_date(2024, 1, 29))
                .expect("calendar lookup")
        );
    }
    for id in ["asx", "auce", "cato", "tsx", "nzau"] {
        let calendar = calendar_by_id_strict(id).unwrap();
        for closed in [make_date(2027, 12, 27), make_date(2027, 12, 28)] {
            assert!(
                !calendar.is_business_day(closed).expect("calendar lookup"),
                "{id}: {closed}"
            );
        }
        assert!(
            calendar
                .is_business_day(make_date(2027, 12, 29))
                .expect("calendar lookup")
        );
        assert!(
            !calendar
                .is_business_day(make_date(2022, 12, 27))
                .expect("calendar lookup")
        );
        assert!(
            calendar
                .is_business_day(make_date(2022, 12, 28))
                .expect("calendar lookup")
        );
    }
    assert!(
        by_id("nyse")
            .is_business_day(make_date(2027, 12, 31))
            .expect("calendar lookup")
    );
    assert!(
        !by_id("nyse")
            .is_business_day(make_date(2025, 1, 9))
            .expect("calendar lookup")
    );
    assert!(
        by_id("usny")
            .is_business_day(make_date(2025, 1, 9))
            .expect("calendar lookup")
    );
    assert!(
        by_id("sifma")
            .is_business_day(make_date(2026, 4, 3))
            .expect("calendar lookup")
    );
    assert!(
        !by_id("nyse")
            .is_business_day(make_date(2026, 4, 3))
            .expect("calendar lookup")
    );
    assert!(
        by_id("sgsi")
            .is_business_day(make_date(2025, 8, 11))
            .expect("calendar lookup")
    );
    assert!(
        !by_id("sgsi")
            .is_business_day(make_date(2027, 2, 8))
            .expect("calendar lookup")
    );
    // ANBIMA national accrual holidays deliberately differ from B3 trading.
    assert!(
        by_id("brbd")
            .is_business_day(make_date(2025, 12, 24))
            .expect("calendar lookup")
    );
    assert!(
        by_id("brbd")
            .is_business_day(make_date(2025, 12, 31))
            .expect("calendar lookup")
    );
    assert!(by_id("brbd").metadata().unwrap().name.contains("ANBIMA"));
}

#[test]
fn holiday_adoption_bounds_are_respected() {
    for calendar in [by_id("cato"), by_id("tsx")] {
        assert!(
            calendar
                .is_business_day(make_date(2007, 2, 19))
                .expect("calendar lookup")
        );
        assert!(
            !calendar
                .is_business_day(make_date(2008, 2, 18))
                .expect("calendar lookup")
        );
    }
    assert!(
        by_id("cato")
            .is_business_day(make_date(2020, 9, 30))
            .expect("calendar lookup")
    );
    assert!(
        !by_id("cato")
            .is_business_day(make_date(2021, 9, 30))
            .expect("calendar lookup")
    );
    let auckland = calendar_by_id_strict("nzau").unwrap();
    assert!(
        !auckland
            .is_business_day(make_date(2022, 6, 24))
            .expect("calendar lookup")
    );
    assert!(
        !auckland
            .is_business_day(make_date(2052, 6, 21))
            .expect("calendar lookup")
    );
    assert!(
        auckland
            .is_business_day(make_date(2021, 6, 25))
            .expect("calendar lookup")
    );
    assert!(
        !auckland
            .is_business_day(make_date(2022, 9, 26))
            .expect("calendar lookup")
    );
    assert!(
        auckland
            .is_business_day(make_date(2010, 4, 26))
            .expect("calendar lookup")
    );
    assert!(
        !auckland
            .is_business_day(make_date(2015, 4, 27))
            .expect("calendar lookup")
    );
    assert!(
        !auckland
            .is_business_day(make_date(2022, 1, 4))
            .expect("calendar lookup")
    );
    assert!(
        auckland
            .is_business_day(make_date(2022, 1, 5))
            .expect("calendar lookup")
    );
}

/// Rows of a `year,month,day` fixture grouped by year.
fn published_dates_by_year(fixture: &str) -> Vec<(i32, HashSet<Date>)> {
    let mut years: Vec<(i32, HashSet<Date>)> = Vec::new();
    for line in fixture.lines().skip(1) {
        let fields: Vec<_> = line.split(',').collect();
        let year = fields[0].parse::<i32>().unwrap();
        let date = make_date(year, fields[1].parse().unwrap(), fields[2].parse().unwrap());
        match years.last_mut() {
            Some((last, dates)) if *last == year => {
                dates.insert(date);
            }
            _ => years.push((year, HashSet::from([date]))),
        }
    }
    years
}

#[test]
fn hong_kong_matches_published_general_holidays() {
    // Gazetted general holidays other than Sundays, normalized from the
    // sources pinned in fixtures/published_holiday_sources.json (LegCo 1999,
    // government press releases 2010/2012/2013/2020, GovHK lists 2022-2027).
    let years = published_dates_by_year(include_str!("fixtures/hong_kong_general_holidays.csv"));
    assert_eq!(years.len(), 11);
    let hkhk = calendar_by_id_strict("hkhk").unwrap();
    for (year, expected) in &years {
        assert_eq!(&holiday_set(hkhk, *year), expected, "hkhk {year}");
    }
    // The exchange adds its own suspensions but closes every general holiday.
    let hkex = calendar_by_id_strict("hkex").unwrap();
    for (year, expected) in &years {
        for &day in expected {
            assert!(!hkex.is_business_day(day).unwrap(), "hkex {year} {day}");
        }
    }
    // HKEX's 1999 typhoon suspension and millennium closure.
    let (year, gazetted) = &years[0];
    let mut hkex_1999 = gazetted.clone();
    hkex_1999.extend([make_date(1999, 9, 16), make_date(1999, 12, 31)]);
    assert_eq!(holiday_set(hkex, *year), hkex_1999);
    for (id, calendar) in [("hkhk", hkhk), ("hkex", hkex)] {
        assert_eq!(
            make_date(2026, 4, 2)
                .add_business_days(1, calendar)
                .unwrap(),
            make_date(2026, 4, 8),
            "{id}: Easter/Ching Ming collision"
        );
        // Saturday holidays do not close the preceding Friday.
        assert!(
            calendar
                .is_business_day(make_date(2027, 4, 30))
                .expect("calendar lookup")
        );
    }
}

#[test]
fn hong_kong_historical_adoption_and_substitution() {
    // HKEX coverage begins in April 1986. The banking calendar includes
    // the royal wedding and the earlier Queen’s Birthday observances.
    for (date, holiday) in [
        (make_date(1981, 7, 29), true),
        (make_date(1982, 4, 21), true),
        (make_date(1983, 6, 13), true),
        (make_date(1984, 6, 18), true),
        (make_date(1984, 6, 11), false),
    ] {
        assert_eq!(by_id("hkhk").is_holiday(date).unwrap(), holiday, "{date}");
        assert!(by_id("hkex").is_holiday(date).is_err());
    }
    for id in ["hkhk", "hkex"] {
        let calendar = calendar_by_id_strict(id).unwrap();
        for date in [
            make_date(1986, 10, 22), // Royal visit one-off holiday.
            make_date(1997, 6, 30),  // Gazetted Monday following the Queen's Birthday.
            make_date(1997, 7, 2),   // One-off handover holiday.
            make_date(1998, 8, 17),  // Transitional Sino-Japanese War Victory Day.
            make_date(1998, 10, 2),
            make_date(1999, 5, 22), // First general Buddha birthday holiday.
            make_date(2010, 2, 13), // Pre-2012 substitution on New Year's Eve.
            make_date(2013, 2, 13), // Post-2012 fourth lunar day substitution.
            make_date(2012, 10, 2), // Mid-Autumn/National Day collision.
            make_date(2015, 9, 3),  // Published one-off special holiday.
            make_date(2020, 10, 2), // Mid-Autumn/National Day collision.
        ] {
            assert!(
                calendar.is_holiday(date).expect("calendar lookup"),
                "{id} missing {date}"
            );
        }
        for date in [
            make_date(1998, 5, 1), // Labour Day only added to general holidays in 1999.
            make_date(1997, 6, 16),
            make_date(1998, 6, 15),
            make_date(1999, 8, 16),
            make_date(1999, 10, 2),
            make_date(2010, 2, 17), // No fourth-day substitute under the older regime.
        ] {
            assert!(
                !calendar.is_holiday(date).expect("calendar lookup"),
                "{id} unexpected {date}"
            );
        }
    }
}

#[test]
fn japan_matches_cabinet_office_holidays_1970_through_2027() {
    // Cabinet Office list from 1970, normalized from the CSV pinned in
    // fixtures/published_holiday_sources.json (retrieved 2026-12-28): every
    // national holiday, substitute day, citizens' holiday, the 2019 accession
    // days and the 2020/2021 Olympic moves, with equinoxes through 2027.
    let expected: HashSet<_> = include_str!("fixtures/japan_public_holidays.csv")
        .lines()
        .skip(1)
        .map(|line| {
            let fields: Vec<_> = line.split(',').collect();
            make_date(
                fields[0].parse().unwrap(),
                fields[1].parse().unwrap(),
                fields[2].parse().unwrap(),
            )
        })
        .collect();
    // The separately cited JPX and bank calendars specify additional
    // year-end closures, January sessions and the 2020 exchange outage.
    let services = include_str!("fixtures/japan_service_holidays.csv")
        .lines()
        .skip(1);
    assert_eq!(services.clone().count(), 116);
    for row in services {
        let fields: Vec<_> = row.split(',').collect();
        let id = fields[0];
        let year = fields[1].parse::<i32>().unwrap();
        let additional = fields[2].split(';').map(|value| {
            let (month, day) = value.split_once('-').unwrap();
            make_date(year, month.parse().unwrap(), day.parse().unwrap())
        });
        let days: HashSet<_> = expected
            .iter()
            .copied()
            .filter(|day| day.year() == year)
            .chain(additional)
            .collect();
        assert_eq!(holiday_set(by_id(id), year), days, "{id} {year}");
    }
}

#[test]
fn tokyo_saturday_sessions_and_dated_closures() {
    // JPX historical trading hours and Japanese Bankers Association Saturday
    // closures are cited separately in the two calendar definitions.
    let banks = by_id("jpto");
    let exchange = by_id("jpx");
    for (date, bank_open, exchange_open) in [
        (make_date(1979, 10, 20), true, false),
        (make_date(1983, 8, 13), false, false),
        (make_date(1983, 8, 20), true, true),
        (make_date(1986, 8, 16), false, false),
        (make_date(1989, 1, 28), true, true),
        (make_date(1989, 2, 4), false, false),
        (make_date(1988, 12, 30), true, false),
        (make_date(1992, 12, 31), true, false),
        (make_date(1993, 12, 31), false, false),
        (make_date(2020, 10, 1), true, false),
    ] {
        for (calendar, open) in [(banks, bank_open), (exchange, exchange_open)] {
            assert_eq!(calendar.is_business_day(date).unwrap(), open);
            assert_eq!(
                calendar
                    .count_business_days(date, date.next_day().unwrap())
                    .unwrap(),
                i32::from(open)
            );
        }
    }
}

#[test]
fn japan_golden_week_and_citizens_holiday_adjustments() {
    for id in ["jpto", "jpx"] {
        let calendar = calendar_by_id_strict(id).unwrap();
        assert_eq!(
            adjust(
                make_date(2026, 5, 5),
                BusinessDayConvention::Following,
                calendar
            )
            .unwrap(),
            make_date(2026, 5, 7),
            "{id}: substitute skips May 4 and May 5"
        );
        assert!(
            !calendar
                .is_business_day(make_date(2026, 9, 22))
                .expect("calendar lookup")
        );
        assert!(
            calendar
                .is_business_day(make_date(2026, 9, 24))
                .expect("calendar lookup")
        );
        assert!(
            calendar
                .is_business_day(make_date(2023, 2, 10))
                .expect("calendar lookup"),
            "{id}: Saturday Feb 11 has no Friday substitute"
        );
        assert!(
            !calendar
                .is_business_day(make_date(2027, 3, 22))
                .expect("calendar lookup")
        );
        assert!(
            !calendar
                .is_business_day(make_date(2026, 12, 31))
                .expect("calendar lookup")
        );
    }
}

#[derive(Clone, Copy)]
struct YearCheck {
    year: i32,
    expected_count: Option<usize>,
    must_have: &'static [(i32, u8, u8)],
}

#[derive(Clone, Copy)]
struct CalendarCase {
    name: &'static str,
    cal: &'static str,
    checks: &'static [YearCheck],
}

const CASES: &[CalendarCase] = &[
    CalendarCase {
        name: "USNY",
        cal: "usny",
        checks: &[
            YearCheck {
                year: 2024,
                expected_count: Some(11),
                must_have: &[(2024, 1, 1), (2024, 7, 4), (2024, 12, 25)],
            },
            YearCheck {
                year: 2025,
                expected_count: Some(11),
                must_have: &[(2025, 1, 1), (2025, 7, 4), (2025, 12, 25)],
            },
        ],
    },
    CalendarCase {
        name: "NYSE",
        cal: "nyse",
        checks: &[
            YearCheck {
                year: 2024,
                expected_count: Some(10),
                must_have: &[(2024, 1, 1), (2024, 3, 29), (2024, 12, 25)],
            },
            YearCheck {
                year: 2025,
                expected_count: Some(11),
                must_have: &[(2025, 1, 1), (2025, 4, 18), (2025, 12, 25)],
            },
        ],
    },
    CalendarCase {
        name: "SIFMA",
        cal: "sifma",
        checks: &[
            YearCheck {
                year: 2024,
                expected_count: Some(12),
                must_have: &[(2024, 3, 29), (2024, 10, 14), (2024, 11, 11)],
            },
            YearCheck {
                year: 2025,
                expected_count: Some(12),
                must_have: &[(2025, 4, 18), (2025, 10, 13), (2025, 11, 11)],
            },
        ],
    },
    CalendarCase {
        name: "TARGET2",
        cal: "target2",
        checks: &[
            YearCheck {
                year: 2024,
                expected_count: Some(6),
                must_have: &[(2024, 3, 29), (2024, 12, 26)],
            },
            YearCheck {
                year: 2025,
                expected_count: Some(6),
                must_have: &[(2025, 4, 18), (2025, 12, 26)],
            },
        ],
    },
    CalendarCase {
        name: "DEFR",
        cal: "defr",
        checks: &[
            YearCheck {
                year: 2024,
                expected_count: Some(12),
                must_have: &[
                    (2024, 5, 1),
                    (2024, 5, 9),
                    (2024, 5, 30),
                    (2024, 10, 3),
                    (2024, 12, 24),
                ],
            },
            YearCheck {
                year: 2025,
                expected_count: Some(12),
                must_have: &[(2025, 5, 1), (2025, 5, 29), (2025, 6, 19), (2025, 12, 31)],
            },
        ],
    },
    CalendarCase {
        name: "GBLO",
        cal: "gblo",
        checks: &[
            YearCheck {
                year: 2024,
                expected_count: Some(8),
                must_have: &[(2024, 3, 29), (2024, 5, 6), (2024, 12, 25)],
            },
            YearCheck {
                year: 2025,
                expected_count: Some(8),
                must_have: &[(2025, 4, 18), (2025, 5, 5), (2025, 12, 25)],
            },
        ],
    },
    CalendarCase {
        name: "CHZH",
        cal: "chzh",
        checks: &[
            YearCheck {
                year: 2024,
                expected_count: Some(10),
                must_have: &[(2024, 5, 9), (2024, 8, 1)],
            },
            YearCheck {
                year: 2025,
                expected_count: Some(10),
                must_have: &[(2025, 5, 29), (2025, 8, 1)],
            },
        ],
    },
    CalendarCase {
        name: "HKHK",
        cal: "hkhk",
        checks: &[
            YearCheck {
                year: 2024,
                expected_count: Some(17),
                must_have: &[(2024, 2, 10), (2024, 7, 1), (2024, 12, 25)],
            },
            YearCheck {
                year: 2025,
                expected_count: Some(17),
                must_have: &[(2025, 1, 29), (2025, 4, 4), (2025, 10, 1)],
            },
        ],
    },
    CalendarCase {
        name: "HKEX",
        cal: "hkex",
        checks: &[
            YearCheck {
                year: 2024,
                expected_count: Some(18),
                must_have: &[(2024, 2, 10), (2024, 5, 15), (2024, 9, 6)],
            },
            YearCheck {
                year: 2025,
                expected_count: Some(17),
                must_have: &[(2025, 1, 29), (2025, 10, 1)],
            },
        ],
    },
    CalendarCase {
        name: "SSE",
        cal: "sse",
        checks: &[
            YearCheck {
                year: 2024,
                expected_count: Some(29),
                // Dragon Boat (6/10), Mid-Autumn (9/17), CNY eve (2/9) were
                // previously missing / hardcoded.
                must_have: &[
                    (2024, 2, 9),
                    (2024, 2, 10),
                    (2024, 5, 1),
                    (2024, 6, 10),
                    (2024, 9, 17),
                    (2024, 10, 1),
                ],
            },
            YearCheck {
                year: 2025,
                expected_count: Some(28),
                must_have: &[
                    (2025, 1, 28),
                    (2025, 1, 29),
                    (2025, 5, 1),
                    (2025, 6, 2),
                    (2025, 10, 1),
                    (2025, 10, 8),
                ],
            },
            YearCheck {
                year: 2026,
                expected_count: Some(33),
                must_have: &[
                    (2026, 2, 16),
                    (2026, 4, 6),
                    (2026, 6, 19),
                    (2026, 9, 25),
                    (2026, 10, 1),
                ],
            },
        ],
    },
    CalendarCase {
        name: "SGSI",
        cal: "sgsi",
        checks: &[
            YearCheck {
                year: 2024,
                expected_count: Some(12),
                must_have: &[(2024, 2, 10), (2024, 3, 29)],
            },
            YearCheck {
                year: 2025,
                expected_count: Some(12),
                must_have: &[(2025, 1, 29), (2025, 8, 9)],
            },
        ],
    },
    CalendarCase {
        name: "ASX",
        cal: "asx",
        checks: &[
            YearCheck {
                year: 2024,
                expected_count: Some(8),
                must_have: &[(2024, 1, 26), (2024, 3, 29)],
            },
            YearCheck {
                year: 2025,
                expected_count: Some(8),
                must_have: &[(2025, 1, 27), (2025, 4, 18)],
            },
        ],
    },
    CalendarCase {
        name: "AUCE",
        cal: "auce",
        checks: &[
            YearCheck {
                year: 2024,
                expected_count: Some(10),
                must_have: &[(2024, 1, 26), (2024, 6, 10), (2024, 10, 7)],
            },
            YearCheck {
                year: 2025,
                expected_count: Some(10),
                must_have: &[(2025, 1, 27), (2025, 6, 9), (2025, 10, 6)],
            },
        ],
    },
    CalendarCase {
        name: "BRBD",
        cal: "brbd",
        checks: &[
            YearCheck {
                year: 2024,
                expected_count: Some(9),
                must_have: &[(2024, 2, 12), (2024, 11, 20)],
            },
            YearCheck {
                year: 2025,
                expected_count: Some(9),
                must_have: &[(2025, 3, 3), (2025, 11, 20)],
            },
        ],
    },
    CalendarCase {
        name: "CATO",
        cal: "cato",
        checks: &[
            YearCheck {
                year: 2024,
                expected_count: Some(12),
                must_have: &[(2024, 2, 19), (2024, 7, 1), (2024, 10, 14)],
            },
            YearCheck {
                year: 2025,
                expected_count: Some(12),
                must_have: &[(2025, 2, 17), (2025, 7, 1), (2025, 10, 13)],
            },
        ],
    },
    CalendarCase {
        name: "EUREX",
        cal: "eurex",
        checks: &[YearCheck {
            year: 2025,
            expected_count: Some(8),
            must_have: &[(2025, 4, 18), (2025, 12, 24), (2025, 12, 31)],
        }],
    },
    CalendarCase {
        name: "SIX",
        cal: "six",
        checks: &[YearCheck {
            year: 2025,
            expected_count: Some(12),
            must_have: &[(2025, 5, 29), (2025, 8, 1), (2025, 12, 24), (2025, 12, 31)],
        }],
    },
    CalendarCase {
        name: "TSX",
        cal: "tsx",
        checks: &[
            YearCheck {
                year: 2025,
                expected_count: Some(10),
                must_have: &[(2025, 2, 17), (2025, 7, 1), (2025, 10, 13)],
            },
            YearCheck {
                year: 2026,
                expected_count: Some(10),
                must_have: &[(2026, 12, 28)],
            },
        ],
    },
    CalendarCase {
        name: "NSE",
        cal: "nse",
        checks: &[YearCheck {
            year: 2026,
            expected_count: None,
            must_have: &[(2026, 1, 26), (2026, 3, 3)],
        }],
    },
    CalendarCase {
        name: "BSE",
        cal: "bse",
        checks: &[YearCheck {
            year: 2026,
            expected_count: None,
            must_have: &[(2026, 1, 26), (2026, 3, 3)],
        }],
    },
];

/// Exchange calendars are not aliases of the nearest country/settlement set.
#[test]
fn exchange_calendars_are_not_aliases() {
    let eve = make_date(2025, 12, 24);
    let nye = make_date(2025, 12, 31);
    assert!(by_id("eurex").is_holiday(eve).expect("calendar lookup"));
    assert!(by_id("eurex").is_holiday(nye).expect("calendar lookup"));
    // Frankfurt/Hesse bank-centre days are not Eurex trading days: Eurex
    // trades on Ascension and Corpus Christi, when Frankfurt banks close.
    let ascension = make_date(2025, 5, 29);
    let corpus_christi = make_date(2025, 6, 19);
    for day in [ascension, corpus_christi] {
        assert!(
            by_id("eurex")
                .is_business_day(day)
                .expect("calendar lookup"),
            "{day}"
        );
        assert!(
            by_id("defr").is_holiday(day).expect("calendar lookup"),
            "{day}"
        );
    }
    assert!(
        by_id("target2")
            .is_business_day(ascension)
            .expect("calendar lookup")
    );

    let truth = make_date(2025, 9, 30);
    let remembrance = make_date(2025, 11, 11);
    assert!(
        by_id("tsx")
            .is_business_day(truth)
            .expect("calendar lookup"),
        "TSX trades on National Day for Truth and Reconciliation"
    );
    assert!(
        by_id("tsx")
            .is_business_day(remembrance)
            .expect("calendar lookup"),
        "TSX trades on Remembrance Day"
    );
    assert!(by_id("cato").is_holiday(truth).expect("calendar lookup"));
    assert!(
        by_id("cato")
            .is_holiday(remembrance)
            .expect("calendar lookup")
    );

    assert!(
        by_id("nse")
            .is_holiday(make_date(2026, 1, 26))
            .expect("calendar lookup")
    );
    assert!(
        by_id("nse")
            .is_holiday(make_date(2026, 3, 3))
            .expect("calendar lookup")
    );
    let independence_saturday = make_date(2026, 8, 15);
    assert_eq!(
        independence_saturday.weekday(),
        time::Weekday::Saturday,
        "2026-08-15 must be Saturday for this regression"
    );
    assert!(
        by_id("nse")
            .is_business_day(make_date(2026, 8, 14))
            .expect("calendar lookup"),
        "Independence Day 2026 is Saturday; Friday is not an observed weekday holiday"
    );
    assert!(
        by_id("nse")
            .is_business_day(make_date(2026, 8, 17))
            .expect("calendar lookup"),
        "Independence Day 2026 is Saturday; Monday is not an observed weekday holiday"
    );
    assert!(
        by_id("bse")
            .is_holiday(make_date(2026, 1, 26))
            .expect("calendar lookup")
    );
    assert!(
        by_id("bse")
            .is_holiday(make_date(2026, 3, 3))
            .expect("calendar lookup")
    );

    let ids = available_calendars();
    for id in ["eurex", "six", "tsx", "nse", "bse"] {
        assert!(ids.contains(&id), "available_calendars must include {id}");
    }
}

#[test]
fn calendars_match_sample_expectations() {
    for case in CASES {
        for check in case.checks {
            let holidays = holiday_set(by_id(case.cal), check.year);
            if let Some(expected) = check.expected_count {
                assert_eq!(
                    holidays.len(),
                    expected,
                    "{} {} expected {} holidays",
                    case.name,
                    check.year,
                    expected
                );
            }
            for &(y, m, d) in check.must_have {
                assert!(
                    holidays.contains(&make_date(y, m, d)),
                    "{} {} should include {:04}-{:02}-{:02}",
                    case.name,
                    check.year,
                    y,
                    m,
                    d
                );
            }
        }
    }
}

#[test]
fn test_calendar_by_id_lookup() {
    for &id in available_calendars() {
        let cal = calendar_by_id_strict(id);
        assert!(cal.is_ok(), "Calendar '{}' should be found", id);

        let mid_week_date = make_date(2025, 6, 18);
        let _ = cal
            .unwrap()
            .is_holiday(mid_week_date)
            .expect("calendar lookup");
    }
}

#[test]
fn test_calendar_weekend_behavior() {
    let cal = by_id("gblo");
    assert!(
        !cal.is_business_day(make_date(2025, 6, 21))
            .expect("calendar lookup")
    );
    assert!(
        !cal.is_business_day(make_date(2025, 6, 22))
            .expect("calendar lookup")
    );
    assert!(
        cal.is_business_day(make_date(2025, 6, 18))
            .expect("calendar lookup")
    );
}

// Chinese New Year Edge Cases (1970-2150)

fn check_cny_dates(dates: &[(i32, u8, u8)]) {
    let hkhk = by_id("hkhk");

    for &(y, m, d) in dates {
        let date = make_date(y, m, d);
        assert!(
            hkhk.is_holiday(date).expect("calendar lookup"),
            "Calendar {} should have holiday on {}-{}-{}",
            hkhk.metadata().unwrap().id,
            y,
            m,
            d
        );
        // The historical and far-future dates in this table are outside
        // Singapore's declared range.
        assert!(by_id("sgsi").is_holiday(date).is_err(), "sgsi {date}");
    }
}

#[test]
fn hong_kong_exchange_suspensions_do_not_close_the_banking_convention() {
    let venue = by_id("hkex");
    let centre = by_id("hkhk");
    // HKEX Fact Book 2005, historical events; HKEX market notices 2309012,
    // 2309083 and 2409062. The latter three cover full-day weather closures.
    for d in [
        make_date(1987, 10, 23),
        make_date(2023, 9, 1),
        make_date(2023, 9, 8),
        make_date(2024, 9, 6),
    ] {
        assert!(!venue.is_business_day(d).unwrap());
        assert!(centre.is_business_day(d).unwrap());
        assert_eq!(
            venue.count_business_days(d, d.next_day().unwrap()).unwrap(),
            0
        );
    }
    assert!(venue.is_business_day(make_date(1987, 10, 26)).unwrap());
    // HKEX's July 24, 2012 morning closure still left an afternoon session.
    assert!(venue.is_business_day(make_date(2012, 7, 24)).unwrap());
    // HKEX's 2025 Sustainability Report records trading during Typhoon Ragasa.
    assert!(venue.is_business_day(make_date(2025, 9, 24)).unwrap());
}

#[test]
fn ficc_gsd_uses_regular_way_treasury_settlement_notices() {
    let gsd = by_id("ficc_gsd");
    assert!(gsd.is_business_day(make_date(2023, 12, 28)).unwrap());
    assert_eq!(
        make_date(2023, 12, 28).add_business_days(1, gsd).unwrap(),
        make_date(2023, 12, 29)
    );
    assert_eq!(
        make_date(2023, 12, 29).add_business_days(1, gsd).unwrap(),
        make_date(2024, 1, 2)
    );
    // CME BrokerTec's April 2023 notice gives April 11 for the Good Friday
    // T+2 trade and for the following Monday's ordinary T+1 trade.
    for (trade, lag) in [(make_date(2023, 4, 7), 2), (make_date(2023, 4, 10), 1)] {
        assert_eq!(
            trade.add_business_days(lag, gsd).unwrap(),
            make_date(2023, 4, 11)
        );
    }
    // GOV2130-26 puts regular settlement of the April 2 trade on April 6.
    assert_eq!(
        make_date(2026, 4, 2).add_business_days(1, gsd).unwrap(),
        make_date(2026, 4, 6)
    );
    assert_eq!(
        make_date(2026, 7, 2).add_business_days(1, gsd).unwrap(),
        make_date(2026, 7, 6)
    );
    assert!(gsd.is_business_day(make_date(2025, 1, 9)).unwrap());
    assert!(gsd.is_business_day(make_date(2001, 9, 12)).unwrap());
    assert!(gsd.is_business_day(make_date(2012, 10, 29)).unwrap());
    assert!(gsd.is_business_day(make_date(1970, 1, 2)).is_err());
    assert!(gsd.is_business_day(make_date(2027, 1, 4)).is_err());
}

#[test]
fn shanghai_inception_notice_gaps_and_amended_closures() {
    let cal = by_id("sse");
    assert!(cal.is_business_day(make_date(1990, 12, 18)).is_err());
    assert!(cal.is_business_day(make_date(1990, 12, 19)).unwrap());
    assert!(cal.is_business_day(make_date(1995, 5, 2)).is_err());
    // The January 2000 SSE notice republished by Sina confirms the complete
    // Spring Festival interval and the reopening, but neither adjacent week.
    assert!(cal.is_business_day(make_date(2000, 1, 28)).is_err());
    assert_eq!(
        cal.count_business_days(make_date(2000, 1, 31), make_date(2000, 2, 14))
            .unwrap(),
        0
    );
    assert!(cal.is_business_day(make_date(2000, 2, 14)).unwrap());
    assert!(cal.is_business_day(make_date(2000, 2, 15)).is_err());
    // SSE announcement on National Day 2008, published September 2008.
    // The exchange closed Sep 29–Oct 3 and reopened on Monday Oct 6.
    assert_eq!(
        cal.count_business_days(make_date(2008, 9, 29), make_date(2008, 10, 6))
            .unwrap(),
        0
    );
    assert!(cal.is_business_day(make_date(2008, 9, 26)).unwrap());
    assert!(cal.is_business_day(make_date(2008, 10, 6)).unwrap());
    // SSE's Jan 27, 2020 amendment moved reopening to Feb 3.
    assert!(!cal.is_business_day(make_date(2020, 1, 31)).unwrap());
    assert!(cal.is_business_day(make_date(2020, 2, 3)).unwrap());
    assert!(cal.is_business_day(make_date(2027, 1, 4)).is_err());
}

// Mainland China (SSE) closure notices

/// Every date SSE officially announced as closed for 2024-2026 must be a
/// non-business day, and each post-holiday reopen weekday must be a business
/// day. Ranges transcribed from the SSE 休市安排 notices (2023-12, 2024-12,
#[test]
fn sse_matches_official_closure_notices_2024_2026() {
    // Inclusive (start, end) closed ranges per SSE notices.
    type Ymd = (i32, u8, u8);
    let closed: &[(Ymd, Ymd)] = &[
        // 2024
        ((2024, 1, 1), (2024, 1, 1)),
        ((2024, 2, 9), (2024, 2, 17)),
        ((2024, 4, 4), (2024, 4, 6)),
        ((2024, 5, 1), (2024, 5, 5)),
        ((2024, 6, 8), (2024, 6, 10)),
        ((2024, 9, 15), (2024, 9, 17)),
        ((2024, 10, 1), (2024, 10, 7)),
        // 2025
        ((2025, 1, 1), (2025, 1, 1)),
        ((2025, 1, 28), (2025, 2, 4)),
        ((2025, 4, 4), (2025, 4, 6)),
        ((2025, 5, 1), (2025, 5, 5)),
        ((2025, 5, 31), (2025, 6, 2)),
        ((2025, 10, 1), (2025, 10, 8)),
        // 2026
        ((2026, 1, 1), (2026, 1, 3)),
        ((2026, 2, 15), (2026, 2, 23)),
        ((2026, 4, 4), (2026, 4, 6)),
        ((2026, 5, 1), (2026, 5, 5)),
        ((2026, 6, 19), (2026, 6, 21)),
        ((2026, 9, 25), (2026, 9, 27)),
        ((2026, 10, 1), (2026, 10, 7)),
    ];

    // Post-holiday reopen weekdays (business days again).
    let reopen: &[Ymd] = &[
        (2024, 1, 2),
        (2024, 2, 19),
        (2024, 5, 6),
        (2025, 1, 2),
        (2025, 2, 5),
        (2025, 5, 6),
        (2025, 6, 3),
        (2026, 1, 5),
        (2026, 2, 24),
        (2026, 5, 6),
        (2026, 6, 22),
        (2026, 9, 28),
        (2026, 10, 8),
    ];

    {
        let cal = by_id("sse") as &dyn HolidayCalendar;
        let id = cal.metadata().unwrap().id;
        for &((sy, sm, sd), (ey, em, ed)) in closed {
            let mut d = make_date(sy, sm, sd);
            let end = make_date(ey, em, ed);
            while d <= end {
                assert!(
                    !cal.is_business_day(d).expect("calendar lookup"),
                    "{id}: {d} should be closed (official holiday range)"
                );
                d += time::Duration::days(1);
            }
        }
        for &(y, m, d) in reopen {
            assert!(
                cal.is_business_day(make_date(y, m, d))
                    .expect("calendar lookup"),
                "{id}: {y}-{m:02}-{d:02} should be a business day (reopen)"
            );
        }
    }
}

/// Published SSE annual notices define these festival observances and bridge days.
#[test]
fn sse_lunar_festivals_and_bridges_present() {
    // (date, note) — every one is a weekday, so is_holiday must be true.
    let must_be_holiday: &[(i32, u8, u8)] = &[
        (2024, 6, 10), // Dragon Boat (Mon)
        (2024, 9, 16), // Mid-Autumn bridge (Mon)
        (2024, 9, 17), // Mid-Autumn (Tue)
        (2024, 2, 9),  // Spring Festival eve (Fri)
        (2024, 4, 5),  // Qingming bridge (Fri)
        (2025, 1, 28), // Spring Festival eve (Tue)
        (2025, 6, 2),  // Dragon Boat substitute Monday
        (2025, 10, 8), // National / Mid-Autumn merged 8th day
        (2026, 6, 19), // Dragon Boat (Fri)
        (2026, 9, 25), // Mid-Autumn (Fri)
        (2026, 4, 6),  // Qingming substitute Monday
        (2026, 1, 2),  // New Year bridge Friday
        (2026, 2, 16), // Spring Festival eve (Mon)
    ];
    for &(y, m, d) in must_be_holiday {
        assert!(
            by_id("sse")
                .is_holiday(make_date(y, m, d))
                .expect("calendar lookup"),
            "SSE should mark {y}-{m:02}-{d:02} as a holiday"
        );
    }

    // Dragon Boat and Mid-Autumn only became statutory in 2008; SSE traded on
    // them before then. 2007 Dragon Boat = Jun 19, 2007 Mid-Autumn = Sep 25.
    assert!(
        by_id("sse")
            .is_business_day(make_date(2007, 6, 19))
            .expect("calendar lookup"),
        "Dragon Boat pre-dates its 2008 adoption"
    );
    assert!(
        by_id("sse")
            .is_business_day(make_date(2007, 9, 25))
            .expect("calendar lookup"),
        "Mid-Autumn pre-dates its 2008 adoption"
    );
    // 2008 was the first year Dragon Boat was observed; it fell on Sunday
    // Jun 8, so the market closure is the substitute Monday Jun 9.
    assert!(
        by_id("sse")
            .is_holiday(make_date(2008, 6, 9))
            .expect("calendar lookup"),
        "Dragon Boat 2008 substitute Monday"
    );
}

#[test]
fn mainland_calendars_use_published_2022_closure_boundaries() {
    {
        let (name, calendar) = ("sse", by_id("sse") as &dyn HolidayCalendar);
        assert!(
            calendar
                .is_holiday(make_date(2022, 1, 31))
                .expect("calendar lookup"),
            "{name} must close on the first published Spring Festival day"
        );
        assert!(
            calendar
                .is_business_day(make_date(2022, 2, 7))
                .expect("calendar lookup"),
            "{name} must reopen after the published Spring Festival closure"
        );
        assert!(
            calendar
                .is_holiday(make_date(2022, 4, 30))
                .expect("calendar lookup")
        );
        assert!(
            calendar
                .is_holiday(make_date(2022, 5, 4))
                .expect("calendar lookup")
        );
        assert!(
            calendar
                .is_business_day(make_date(2022, 5, 5))
                .expect("calendar lookup")
        );
    }
}

#[test]
fn mainland_calendars_include_historical_official_one_off_closures() {
    let closures = [
        make_date(2009, 10, 8),
        make_date(2010, 9, 23),
        make_date(2010, 9, 24),
        make_date(2015, 9, 3),
        make_date(2015, 9, 4),
    ];
    let adjacent_business_days = [
        make_date(2009, 9, 30),
        make_date(2009, 10, 9),
        make_date(2010, 9, 21),
        make_date(2010, 9, 27),
        make_date(2015, 9, 2),
        make_date(2015, 9, 7),
    ];

    {
        let (name, calendar) = ("sse", by_id("sse") as &dyn HolidayCalendar);
        for date in closures {
            assert!(
                calendar.is_holiday(date).expect("calendar lookup"),
                "{name} must close on {date}"
            );
        }
        for date in adjacent_business_days {
            assert!(
                calendar.is_business_day(date).expect("calendar lookup"),
                "{name} must remain open on published boundary {date}"
            );
        }
    }
}

#[test]
fn test_cny_early_years_1970s() {
    check_cny_dates(&[(1970, 2, 6), (1975, 2, 11), (1980, 2, 16), (1989, 2, 6)]);
}

/// Hong Kong Observatory conversion tables T2052e and T2099e (retrieved
/// 2026-12-27) place the first day of the first lunar month on these weekdays;
/// the earlier hand-kept table had 2052-01-31 and 2099-01-22.
#[test]
fn cny_follows_hong_kong_observatory_in_late_years() {
    check_cny_dates(&[(2052, 2, 1), (2099, 1, 21)]);
}

// Observance-convention regressions
// ( — Major: schedules/calendars)

/// Federal Reserve convention (USNY): Sunday holidays move to Monday; Saturday
/// holidays get NO substitute (banks open the preceding Friday). NYSE keeps the
/// OPM-style Fri-if-Sat rule.
#[test]
fn usny_fed_observance_saturday_no_substitute_sunday_to_monday() {
    // July 4, 2026 is a Saturday: Fri 2026-07-03 is a USNY BUSINESS day but an
    // NYSE holiday.
    let fri_jul3_2026 = make_date(2026, 7, 3);
    assert!(
        by_id("usny")
            .is_business_day(fri_jul3_2026)
            .expect("calendar lookup"),
        "Fed convention: no Friday substitute when July 4 falls on Saturday"
    );
    assert!(
        by_id("nyse")
            .is_holiday(fri_jul3_2026)
            .expect("calendar lookup"),
        "NYSE observes Saturday July 4 on the preceding Friday"
    );

    // Christmas 2027 falls on Saturday: Fri 2027-12-24 is a USNY business day.
    let fri_dec24_2027 = make_date(2027, 12, 24);
    assert!(
        by_id("usny")
            .is_business_day(fri_dec24_2027)
            .expect("calendar lookup"),
        "Fed convention: banks open Fri 2027-12-24 (Christmas on Saturday)"
    );

    // New Year's Day 2023 fell on Sunday: Mon 2023-01-02 is a USNY holiday.
    let mon_jan2_2023 = make_date(2023, 1, 2);
    assert!(
        by_id("usny")
            .is_holiday(mon_jan2_2023)
            .expect("calendar lookup"),
        "Fed convention: Sunday holiday observed the following Monday"
    );
}

#[test]
fn sofr_calendar_follows_repo_closures_independently_of_banking_and_trading() {
    let sofr = calendar_by_id_strict("sofr").expect("registered SOFR calendar");
    // NY Fed operating policies 250328a, 260312a and 260618a: there is no
    // SOFR value date on these Fridays; Thursday's fixing covers to Monday.
    for (holiday, following) in [
        (make_date(2025, 4, 18), make_date(2025, 4, 21)),
        (make_date(2026, 4, 3), make_date(2026, 4, 6)),
        (make_date(2026, 7, 3), make_date(2026, 7, 6)),
    ] {
        assert!(
            !sofr.is_business_day(holiday).expect("calendar lookup"),
            "SOFR closure: {holiday}"
        );
        assert!(
            by_id("usny")
                .is_business_day(holiday)
                .expect("calendar lookup"),
            "banking day: {holiday}"
        );
        assert_eq!(
            adjust(holiday, BusinessDayConvention::Following, sofr).unwrap(),
            following
        );
    }
    // Good Friday 2026 is a SIFMA early-close trading session, but the
    // cleared repo market is closed and SOFR does not fix.
    assert!(
        by_id("sifma")
            .is_business_day(make_date(2026, 4, 3))
            .expect("calendar lookup")
    );

    // Repo observance is holiday-specific; do not import the federal-workforce
    // Friday-substitution rule for New Year's Day or Veterans Day.
    assert!(
        sofr.is_business_day(make_date(2021, 12, 31))
            .expect("calendar lookup")
    );
    assert!(
        sofr.is_business_day(make_date(2023, 11, 10))
            .expect("calendar lookup")
    );
    assert!(
        !sofr
            .is_business_day(make_date(2021, 12, 24))
            .expect("calendar lookup")
    );
    assert!(
        !sofr
            .is_business_day(make_date(2023, 1, 2))
            .expect("calendar lookup")
    );
    assert!(
        !sofr
            .is_business_day(make_date(2022, 6, 20))
            .expect("calendar lookup")
    );
    assert!(
        !sofr
            .is_business_day(make_date(2018, 12, 5))
            .expect("calendar lookup")
    );
    // The 2025 Carter mourning day was an early close, with unchanged SOFR.
    assert!(
        sofr.is_business_day(make_date(2025, 1, 9))
            .expect("calendar lookup")
    );
}

/// UK chained substitution for Christmas/Boxing Day: the two observed days
/// never collide and never drop a substitute day.
#[test]
fn gblo_christmas_boxing_day_chained_substitution() {
    // 2021: Dec 25 = Saturday, Dec 26 = Sunday.
    // Actual UK bank holidays: Mon 27 Dec + Tue 28 Dec.
    assert!(
        by_id("gblo")
            .is_holiday(make_date(2021, 12, 27))
            .expect("calendar lookup")
    );
    assert!(
        by_id("gblo")
            .is_holiday(make_date(2021, 12, 28))
            .expect("calendar lookup")
    );
    assert!(
        by_id("gblo")
            .is_business_day(make_date(2021, 12, 24))
            .expect("calendar lookup"),
        "Fri 2021-12-24 was a UK working day"
    );
    assert!(
        by_id("gblo")
            .is_business_day(make_date(2021, 12, 29))
            .expect("calendar lookup"),
        "Wed 2021-12-29 was a UK working day"
    );

    // 2022: Dec 25 = Sunday, Dec 26 = Monday.
    // Actual UK bank holidays: Mon 26 Dec (Boxing Day) + Tue 27 Dec (substitute).
    assert!(
        by_id("gblo")
            .is_holiday(make_date(2022, 12, 26))
            .expect("calendar lookup")
    );
    assert!(
        by_id("gblo")
            .is_holiday(make_date(2022, 12, 27))
            .expect("calendar lookup"),
        "Tue 2022-12-27 was the Christmas Day substitute (previously collapsed)"
    );
    assert!(
        by_id("gblo")
            .is_business_day(make_date(2022, 12, 28))
            .expect("calendar lookup"),
        "Wed 2022-12-28 was a UK working day"
    );

    // 2027: Dec 25 = Saturday, Dec 26 = Sunday (same shape as 2021).
    assert!(
        by_id("gblo")
            .is_holiday(make_date(2027, 12, 27))
            .expect("calendar lookup")
    );
    assert!(
        by_id("gblo")
            .is_holiday(make_date(2027, 12, 28))
            .expect("calendar lookup"),
        "Tue 2027-12-28 substitute was previously missing"
    );
    assert!(
        by_id("gblo")
            .is_business_day(make_date(2027, 12, 29))
            .expect("calendar lookup")
    );
}

/// UK one-off bank holidays and moved May bank holidays (gov.uk history).
#[test]
fn gblo_one_off_and_moved_bank_holidays() {
    // 2012 Diamond Jubilee: Spring BH moved to Mon Jun 4, extra day Tue Jun 5;
    // the regular last-Monday-of-May (May 28) was a working day.
    assert!(
        by_id("gblo")
            .is_holiday(make_date(2012, 6, 4))
            .expect("calendar lookup")
    );
    assert!(
        by_id("gblo")
            .is_holiday(make_date(2012, 6, 5))
            .expect("calendar lookup")
    );
    assert!(
        by_id("gblo")
            .is_business_day(make_date(2012, 5, 28))
            .expect("calendar lookup"),
        "Spring Bank Holiday was moved out of May in 2012"
    );

    // 2020 VE Day 75th anniversary: Early May BH moved from Mon May 4 to Fri May 8.
    assert!(
        by_id("gblo")
            .is_holiday(make_date(2020, 5, 8))
            .expect("calendar lookup")
    );
    assert!(
        by_id("gblo")
            .is_business_day(make_date(2020, 5, 4))
            .expect("calendar lookup"),
        "Early May Bank Holiday was moved to May 8 in 2020"
    );

    // 2022 Platinum Jubilee: Spring BH moved to Thu Jun 2, extra day Fri Jun 3;
    // last Monday of May (May 30) was a working day.
    assert!(
        by_id("gblo")
            .is_holiday(make_date(2022, 6, 2))
            .expect("calendar lookup")
    );
    assert!(
        by_id("gblo")
            .is_holiday(make_date(2022, 6, 3))
            .expect("calendar lookup")
    );
    assert!(
        by_id("gblo")
            .is_business_day(make_date(2022, 5, 30))
            .expect("calendar lookup"),
        "Spring Bank Holiday was moved out of May in 2022"
    );

    // 2022-09-19: State Funeral of Queen Elizabeth II.
    assert!(
        by_id("gblo")
            .is_holiday(make_date(2022, 9, 19))
            .expect("calendar lookup")
    );

    // 2023-05-08: Coronation of King Charles III (extra; Early May BH May 1 kept).
    assert!(
        by_id("gblo")
            .is_holiday(make_date(2023, 5, 8))
            .expect("calendar lookup")
    );
    assert!(
        by_id("gblo")
            .is_holiday(make_date(2023, 5, 1))
            .expect("calendar lookup")
    );
}

/// Dia da Consciência Negra became a Brazilian national holiday only from 2024
/// (Law 14.759/2023); ANBIMA national accrual holidays include it from 2024.
#[test]
fn brbd_consciencia_negra_year_gated_from_2024() {
    assert!(
        by_id("brbd")
            .is_business_day(make_date(2023, 11, 20))
            .expect("calendar lookup"),
        "National accrual holiday applies from 2024"
    );
    assert!(
        by_id("brbd")
            .is_holiday(make_date(2024, 11, 20))
            .expect("calendar lookup")
    );
}

#[test]
fn swiss_and_frankfurt_calendars_do_not_substitute_weekend_holidays() {
    for calendar in [by_id("six") as &dyn HolidayCalendar, by_id("chzh")] {
        assert!(
            calendar
                .is_holiday(make_date(2026, 8, 1))
                .expect("calendar lookup")
        );
        assert!(
            calendar
                .is_business_day(make_date(2026, 8, 3))
                .expect("calendar lookup")
        );
        assert!(
            calendar
                .is_holiday(make_date(2026, 12, 25))
                .expect("calendar lookup")
        );
        assert!(
            calendar
                .is_holiday(make_date(2026, 12, 26))
                .expect("calendar lookup")
        );
        assert!(
            calendar
                .is_business_day(make_date(2026, 12, 28))
                .expect("calendar lookup")
        );
    }

    assert!(
        by_id("defr")
            .is_holiday(make_date(2026, 12, 25))
            .expect("calendar lookup")
    );
    assert!(
        by_id("defr")
            .is_holiday(make_date(2026, 12, 26))
            .expect("calendar lookup")
    );
    assert!(
        by_id("defr")
            .is_business_day(make_date(2026, 12, 28))
            .expect("calendar lookup")
    );
}

#[test]
fn nerc_observes_sunday_holidays_on_monday_and_leaves_saturday_holidays() {
    let nerc = calendar_by_id_strict("nerc").unwrap();
    // 2026-07-04 is a Saturday: not moved, so Friday 2026-07-03 trades.
    assert!(
        nerc.is_business_day(make_date(2026, 7, 3))
            .expect("calendar lookup")
    );
    // 2027-07-04 is a Sunday: observed on Monday 2027-07-05.
    assert!(
        !nerc
            .is_business_day(make_date(2027, 7, 5))
            .expect("calendar lookup")
    );
    // Federal-only holidays (MLK Day) are NERC business days.
    assert!(
        nerc.is_business_day(make_date(2026, 1, 19))
            .expect("calendar lookup")
    );
    for holiday in [
        make_date(2026, 1, 1),
        make_date(2026, 5, 25),
        make_date(2026, 9, 7),
        make_date(2026, 11, 26),
        make_date(2026, 12, 25),
    ] {
        assert!(
            !nerc.is_business_day(holiday).expect("calendar lookup"),
            "{holiday}"
        );
    }
}

#[test]
fn sifma_nfp_good_fridays_are_open_and_sse_2020_oct8_is_closed() {
    let sifma = by_id("sifma");
    for open_good_friday in [
        make_date(2021, 4, 2),
        make_date(2023, 4, 7),
        make_date(2026, 4, 3),
    ] {
        assert!(
            sifma
                .is_business_day(open_good_friday)
                .expect("calendar lookup"),
            "SIFMA {open_good_friday} should be an early-close business day"
        );
        assert!(
            !sifma.is_holiday(open_good_friday).expect("calendar lookup"),
            "SIFMA {open_good_friday} should not be a full-day holiday"
        );
    }
    for closed_good_friday in [
        make_date(2020, 4, 10),
        make_date(2022, 4, 15),
        make_date(2024, 3, 29),
        make_date(2025, 4, 18),
        make_date(2027, 3, 26),
    ] {
        assert!(
            !sifma
                .is_business_day(closed_good_friday)
                .expect("calendar lookup"),
            "SIFMA {closed_good_friday} should be closed"
        );
    }

    let sse = by_id("sse");
    let sse_2020_oct8 = make_date(2020, 10, 8);
    assert!(
        sse.is_holiday(sse_2020_oct8).expect("calendar lookup")
            && !sse.is_business_day(sse_2020_oct8).expect("calendar lookup"),
        "SSE 2020-10-08 merged National Day / Mid-Autumn closure must be closed"
    );
}

#[test]
fn metadata_records_purpose_and_projected_ranges_separately_from_rule_ranges() {
    let jpto = by_id("jpto").metadata().unwrap();
    assert_eq!(jpto.purpose, CalendarPurpose::BankingCentre);
    assert_eq!(
        jpto.supported_periods,
        &[
            CalendarPeriod {
                from: Some(make_date(1970, 1, 1)),
                through: Some(make_date(2027, 12, 31)),
                basis: Some(CoverageBasis::RecurringRule),
            },
            CalendarPeriod {
                from: Some(make_date(2028, 1, 1)),
                through: Some(make_date(2150, 12, 31)),
                basis: Some(CoverageBasis::Projected),
            },
        ]
    );
    // The basis split does not open a coverage gap at the boundary.
    assert!(
        by_id("jpto")
            .count_business_days(make_date(2027, 12, 1), make_date(2028, 2, 1))
            .is_ok()
    );
    assert_eq!(
        by_id("nyse").metadata().unwrap().purpose,
        CalendarPurpose::ExchangeTrading
    );
    // A joint calendar keeps the weaker basis wherever its members overlap.
    assert_eq!(
        by_id("hkhk+jpto").supported_periods(),
        &[
            CalendarPeriod {
                from: Some(make_date(1970, 1, 1)),
                through: Some(make_date(2027, 12, 31)),
                basis: Some(CoverageBasis::RecurringRule),
            },
            CalendarPeriod {
                from: Some(make_date(2028, 1, 1)),
                through: Some(make_date(2100, 12, 31)),
                basis: Some(CoverageBasis::Projected),
            },
            CalendarPeriod {
                from: Some(make_date(2101, 1, 1)),
                through: Some(make_date(2150, 12, 31)),
                basis: Some(CoverageBasis::Projected),
            },
        ]
    );
}

#[test]
fn holiday_label_calendars_cannot_roll_settle_or_join() {
    let nerc = by_id("nerc");
    assert_eq!(
        nerc.metadata().unwrap().purpose,
        CalendarPurpose::HolidayLabels
    );
    // Labels and business-day classification stay available.
    assert!(nerc.is_holiday(make_date(2026, 7, 3)).is_ok());
    let saturday = make_date(2026, 7, 4);
    for convention in [
        BusinessDayConvention::Unadjusted,
        BusinessDayConvention::Following,
    ] {
        assert!(
            adjust(saturday, convention, nerc).is_err(),
            "{convention:?}"
        );
    }
    assert!(make_date(2026, 7, 2).add_business_days(1, nerc).is_err());
    assert!(make_date(2026, 7, 2).add_business_days(0, nerc).is_err());
    assert!(calendar_by_id_strict("nerc+usny").is_err());
}

#[test]
fn declared_coverage_rejects_unsupported_dates_and_intersects_member_periods() {
    let sgsi = by_id("sgsi");
    let last_sg = make_date(2027, 12, 31);
    assert!(sgsi.is_holiday(make_date(1972, 9, 2)).is_ok());
    assert!(
        sgsi.count_business_days(make_date(2005, 1, 1), make_date(2006, 1, 1))
            .is_ok()
    );
    assert_eq!(
        sgsi.supported_periods().last().unwrap().through,
        Some(last_sg)
    );
    assert_eq!(
        sgsi.metadata().unwrap().supported_periods,
        sgsi.supported_periods()
    );
    assert!(sgsi.is_business_day(make_date(2028, 1, 26)).is_err());
    assert!(sgsi.is_business_day(make_date(2028, 1, 29)).is_err());
    let boundary = make_date(2028, 1, 1);
    assert!(
        sgsi.count_business_days(make_date(2027, 1, 1), boundary)
            .is_ok()
    );
    assert!(sgsi.count_business_days(boundary, boundary).is_err());
    assert!(
        sgsi.count_business_days(last_sg, make_date(2028, 1, 2))
            .is_err()
    );

    let period = |from, through, basis| CalendarPeriod {
        from: Some(from),
        through: Some(through),
        basis: Some(basis),
    };
    assert_eq!(
        by_id("nse").supported_periods(),
        &[
            period(
                make_date(2000, 1, 1),
                make_date(2014, 12, 31),
                CoverageBasis::RecurringRule
            ),
            period(
                make_date(2015, 1, 1),
                make_date(2026, 12, 31),
                CoverageBasis::Published
            ),
        ]
    );
    let bse = by_id("bse");
    let metadata = serde_json::to_value(bse.metadata().unwrap()).unwrap();
    assert_eq!(
        metadata["supported_periods"][3],
        serde_json::json!({"from": "2015-01-01", "through": "2026-12-31", "basis": "published"})
    );
    assert_eq!(
        bse.supported_periods(),
        &[
            period(
                make_date(2005, 7, 27),
                make_date(2005, 7, 29),
                CoverageBasis::RecurringRule
            ),
            period(
                make_date(2008, 11, 26),
                make_date(2008, 11, 28),
                CoverageBasis::RecurringRule
            ),
            period(
                make_date(2011, 1, 1),
                make_date(2014, 12, 31),
                CoverageBasis::RecurringRule
            ),
            period(
                make_date(2015, 1, 1),
                make_date(2026, 12, 31),
                CoverageBasis::Published
            ),
        ]
    );
    assert!(
        bse.count_business_days(make_date(2005, 7, 29), make_date(2008, 11, 27))
            .is_err()
    );
    for id in ["nse", "bse"] {
        let calendar = by_id(id);
        assert_eq!(
            calendar.supported_periods().last().unwrap().through,
            Some(make_date(2026, 12, 31))
        );
        assert!(calendar.is_business_day(make_date(2027, 1, 26)).is_err());
    }

    let nzau = by_id("nzau");
    assert_eq!(
        nzau.supported_periods().last().unwrap().through,
        Some(make_date(2052, 12, 31))
    );
    assert!(nzau.is_business_day(make_date(2053, 6, 20)).is_err());
    assert!(nzau.is_business_day(make_date(2010, 4, 26)).is_ok());

    let joint = by_id("nyse+sgsi");
    assert_eq!(
        joint.supported_periods(),
        by_id("sgsi+nyse").supported_periods()
    );
    // Same ranges as SGSI; each records the weaker basis: SGSI's secondary
    // years before 2015, NYSE's rule-based basis over SGSI's published years.
    let ranges = |periods: &[CalendarPeriod]| {
        periods
            .iter()
            .map(|period| (period.from, period.through, period.basis))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ranges(joint.supported_periods()),
        ranges(sgsi.supported_periods())
            .into_iter()
            .map(|(from, through, basis)| {
                let joint = match basis {
                    Some(CoverageBasis::Published) => CoverageBasis::RecurringRule,
                    _ => CoverageBasis::Secondary,
                };
                (from, through, Some(joint))
            })
            .collect::<Vec<_>>()
    );
    assert!(joint.is_business_day(boundary).is_err());
    assert!(joint.count_business_days(boundary, boundary).is_err());
}

/// Coverage edges of the Japanese, Hong Kong and Shanghai calendars: the last
/// covered date answers, the first uncovered one is a coverage error naming it,
/// and a count that crosses the edge fails rather than truncating.
#[test]
fn calendar_coverage_edges_fail_explicitly() {
    for (id, covered_edge, first_uncovered) in [
        ("jpto", (1970, 1, 1), (1969, 12, 31)),
        ("jpx", (1970, 1, 1), (1969, 12, 31)),
        ("jpto", (2150, 12, 31), (2151, 1, 1)),
        ("jpx", (2150, 12, 31), (2151, 1, 1)),
        ("hkhk", (1970, 1, 1), (1969, 12, 31)),
        ("hkhk", (2150, 12, 31), (2151, 1, 1)),
        ("hkex", (1986, 4, 2), (1986, 4, 1)),
        ("hkex", (2150, 12, 31), (2151, 1, 1)),
        // SSE: the inaugural session, the 1991-1999 notice gap and the first
        // year without an annual notice.
        ("sse", (1990, 12, 19), (1990, 12, 20)),
        ("sse", (2026, 12, 31), (2027, 1, 1)),
    ] {
        let calendar = by_id(id);
        let covered = make_date(covered_edge.0, covered_edge.1, covered_edge.2);
        let uncovered = make_date(first_uncovered.0, first_uncovered.1, first_uncovered.2);
        assert!(calendar.is_holiday(covered).is_ok(), "{id} {covered}");
        let error = calendar.is_business_day(uncovered).unwrap_err().to_string();
        assert!(
            error.contains(&format!("does not support {uncovered}")),
            "{id}: {error}"
        );
        let (start, end) = if uncovered < covered {
            (uncovered, covered)
        } else {
            (covered, uncovered.next_day().unwrap())
        };
        assert!(calendar.count_business_days(start, end).is_err(), "{id}");
    }
    assert!(by_id("sse").is_holiday(make_date(1999, 12, 31)).is_ok());
    assert!(by_id("sse").is_holiday(make_date(1999, 12, 30)).is_err());
}

#[test]
fn historical_full_day_closures_roll_to_the_first_open_session() {
    for (id, previous, closure, next) in [
        ("nyse", (1972, 12, 27), (1972, 12, 28), (1972, 12, 29)),
        ("nyse", (2001, 9, 10), (2001, 9, 11), (2001, 9, 17)),
        ("sse", (2008, 9, 26), (2008, 9, 29), (2008, 10, 6)),
        ("gblo", (2011, 4, 28), (2011, 4, 29), (2011, 5, 3)),
        ("jpx", (2020, 9, 30), (2020, 10, 1), (2020, 10, 2)),
        ("asx", (2022, 9, 21), (2022, 9, 22), (2022, 9, 23)),
    ] {
        let cal = by_id(id);
        let date = |(y, m, d)| make_date(y, m, d);
        assert!(cal.is_business_day(date(previous)).unwrap(), "{id}");
        assert_eq!(
            adjust(date(closure), BusinessDayConvention::Following, cal).unwrap(),
            date(next),
            "{id}"
        );
        assert_eq!(
            cal.count_business_days(date(previous), date(next)).unwrap(),
            1,
            "{id}"
        );
    }
}

#[test]
fn historical_openings_and_holidays_are_specific_to_the_service() {
    let target = by_id("target2");
    assert!(target.is_business_day(make_date(1999, 4, 2)).unwrap());
    assert!(target.is_holiday(make_date(2000, 4, 21)).unwrap());
    assert!(target.is_holiday(make_date(1999, 12, 31)).unwrap());
    assert!(target.is_holiday(make_date(2001, 12, 31)).unwrap());
    assert!(target.is_business_day(make_date(1998, 12, 31)).is_err());

    let reformation = make_date(2017, 10, 31);
    assert!(by_id("defr").is_holiday(reformation).unwrap());
    assert!(target.is_business_day(reformation).unwrap());
    let royal_wedding = make_date(2011, 4, 29);
    assert!(by_id("nyse").is_business_day(royal_wedding).unwrap());
    assert!(
        by_id("jpto")
            .is_business_day(make_date(2020, 10, 1))
            .unwrap()
    );
}

/// Weekdays and annual counts below come from an offline Python `datetime`
/// expansion of the stated convention.
#[test]
fn weekday_me_opens_weekdays_and_weekend_month_ends() {
    let cal = by_id("WEEKDAY-ME");
    assert_eq!(cal.calendar_id().as_deref(), Some("weekday-me"));
    assert_eq!(
        cal.supported_periods(),
        &[CalendarPeriod {
            from: None,
            through: None,
            basis: Some(CoverageBasis::RecurringRule),
        }]
    );

    for (y, m, d) in [
        (2026, 1, 30),  // Friday
        (2026, 1, 31),  // Saturday month-end
        (2026, 5, 31),  // Sunday month-end
        (2020, 2, 29),  // Saturday leap-year month-end
        (2026, 2, 28),  // Saturday month-end in a common year
        (2022, 12, 31), // Saturday year-end
        (2026, 7, 3),   // Friday, closed on US calendars
        (2021, 12, 24), // Friday before a Saturday Christmas
        (2021, 12, 27), // Monday after a Saturday Christmas
        (2022, 12, 26), // Monday after a Sunday Christmas
        (2022, 1, 3),   // Monday after a Saturday New Year's Day
    ] {
        let date = make_date(y, m, d);
        assert!(cal.is_business_day(date).unwrap(), "{date} is open");
        assert!(!cal.is_holiday(date).unwrap(), "{date} has no holiday");
    }
    for (y, m, d, holiday) in [
        (2026, 1, 1, true),   // Thursday
        (2026, 12, 25, true), // Friday
        (2022, 1, 1, true),   // Saturday
        (2022, 12, 25, true), // Sunday
        (2026, 1, 24, false), // Saturday
        (2026, 2, 1, false),  // Sunday after a month-end
        (2026, 5, 30, false), // Saturday before a month-end
        (2020, 2, 22, false), // Saturday
        (2024, 2, 25, false), // Sunday
    ] {
        let date = make_date(y, m, d);
        assert!(!cal.is_business_day(date).unwrap(), "{date} is closed");
        assert_eq!(cal.is_holiday(date).unwrap(), holiday, "{date} label");
    }
}

#[test]
fn weekday_me_month_ends_drive_counts_rolls_and_unions() {
    let cal = by_id("weekday-me");
    for (start, end, expected) in [
        ((2026, 1, 1), (2027, 1, 1), 263),
        ((2026, 1, 1), (2028, 1, 1), 527),
        ((2026, 1, 30), (2026, 2, 3), 3),
    ] {
        let (start, end) = (
            make_date(start.0, start.1, start.2),
            make_date(end.0, end.1, end.2),
        );
        assert_eq!(
            cal.count_business_days(start, end).unwrap(),
            expected,
            "{start}..{end}"
        );
    }

    // May 30, 2026 is a Saturday and May 31 a Sunday month-end.
    let saturday = make_date(2026, 5, 30);
    let month_end = make_date(2026, 5, 31);
    for convention in [
        BusinessDayConvention::Following,
        BusinessDayConvention::ModifiedFollowing,
    ] {
        assert_eq!(adjust(saturday, convention, cal).unwrap(), month_end);
        assert_eq!(adjust(month_end, convention, cal).unwrap(), month_end);
    }
    assert_eq!(
        make_date(2026, 5, 29).add_business_days(2, cal).unwrap(),
        make_date(2026, 6, 1)
    );

    // A union is open only when every member is, so NYSE closes the Sunday.
    let joint = by_id("nyse+WEEKDAY-ME");
    assert_eq!(joint.calendar_id().as_deref(), Some("nyse+weekday-me"));
    assert!(!joint.is_business_day(month_end).unwrap());
}
