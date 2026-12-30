//! Built-in calendars against published holiday lists and exchange closures.
//!
//! `normalize_published_holidays.py`, beside the data, writes the Japan and Hong
//! Kong lists from the sources pinned in `core/published_holiday_sources.json`.

use std::collections::HashSet;

use finstack_quant_core::dates::{Date, DateExt, HolidayCalendar, calendar_by_id_strict};
use time::Month;

fn make_date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).unwrap(), day).unwrap()
}

fn holiday_set(cal: &dyn HolidayCalendar, year: i32) -> HashSet<Date> {
    (1..=366)
        .filter_map(|d| Date::from_ordinal_date(year, d).ok())
        .filter(|&dt| cal.is_holiday(dt).expect("calendar lookup"))
        .collect()
}

#[test]
fn calendars_match_complete_published_years_including_open_days() {
    let rows = include_str!("../../../data/core/published_weekday_closures.csv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .skip(1);
    // Offline Python datetime expansion of the published closures above.
    // Each character records a session from January 1 onward, including
    // weekends. The full-year business-day count is a separate fixed control.
    let expected = include_str!("../../../data/core/published_sessions.csv")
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
    // sources pinned in published_holiday_sources.json (LegCo 1999,
    // government press releases 2010/2012/2013/2020, GovHK lists 2022-2027).
    let years = published_dates_by_year(include_str!(
        "../../../data/core/hong_kong_general_holidays.csv"
    ));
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
fn japan_matches_cabinet_office_holidays_1970_through_2027() {
    // Cabinet Office list from 1970, normalized from the CSV pinned in
    // published_holiday_sources.json (retrieved 2026-12-28): every
    // national holiday, substitute day, citizens' holiday, the 2019 accession
    // days and the 2020/2021 Olympic moves, with equinoxes through 2027.
    let expected: HashSet<_> = include_str!("../../../data/core/japan_public_holidays.csv")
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
    let services = include_str!("../../../data/core/japan_service_holidays.csv")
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
        assert_eq!(
            holiday_set(calendar_by_id_strict(id).unwrap(), year),
            days,
            "{id} {year}"
        );
    }
}
