//! Additional coverage tests for calendar rules
//!
//! This module tests edge cases and less commonly used code paths

use super::algo;
use super::rule::{Direction, Observed, Rule};
use crate::dates::Date;
use smallvec::SmallVec;
use time::{Month, Weekday};

fn make_date(y: i32, m: u8, d: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).unwrap(), d).unwrap()
}

fn assert_applies(rule: &Rule, yes: &[(i32, u8, u8)], no: &[(i32, u8, u8)]) {
    for &(y, m, d) in yes {
        assert!(
            rule.applies(make_date(y, m, d)).expect("rule evaluation"),
            "expected {}-{}-{} to match",
            y,
            m,
            d
        );
    }
    for &(y, m, d) in no {
        assert!(
            !rule.applies(make_date(y, m, d)).expect("rule evaluation"),
            "expected {}-{}-{} to miss",
            y,
            m,
            d
        );
    }
}

fn materialize(rule: &Rule, year: i32) -> SmallVec<[Date; 32]> {
    let mut out = SmallVec::<[Date; 32]>::new();
    rule.dates_in_year(year, &mut out).expect("rule evaluation");
    out
}

#[test]
fn span_rule_cases() {
    struct SpanCase {
        start: (Month, u8),
        len: u8,
        hits: &'static [(i32, u8, u8)],
        misses: &'static [(i32, u8, u8)],
        materialize_year: Option<i32>,
    }

    static CASES: &[SpanCase] = &[
        SpanCase {
            start: (Month::December, 24),
            len: 3,
            hits: &[(2025, 12, 24), (2025, 12, 25), (2025, 12, 26)],
            misses: &[(2025, 12, 23), (2025, 12, 27)],
            materialize_year: None,
        },
        SpanCase {
            start: (Month::December, 30),
            len: 5,
            hits: &[
                (2024, 12, 30),
                (2024, 12, 31),
                (2025, 1, 1),
                (2025, 1, 2),
                (2025, 1, 3),
            ],
            misses: &[(2025, 1, 4)],
            materialize_year: Some(2025),
        },
        SpanCase {
            start: (Month::January, 1),
            len: 1,
            hits: &[(2025, 1, 1)],
            misses: &[(2025, 1, 2)],
            materialize_year: Some(2025),
        },
        SpanCase {
            start: (Month::April, 29),
            len: 5,
            hits: &[
                (2025, 4, 29),
                (2025, 4, 30),
                (2025, 5, 1),
                (2025, 5, 2),
                (2025, 5, 3),
            ],
            misses: &[],
            materialize_year: Some(2025),
        },
    ];

    // A zero-length span is an invalid definition, not an absent holiday.
    static JAN1: Rule = Rule::fixed(Month::January, 1);
    let empty = Rule::Span {
        start: &JAN1,
        len: 0,
        offset: 0,
    };
    assert!(empty.applies(make_date(2025, 1, 1)).is_err());
    for case in CASES {
        let start_rule: &'static Rule = Box::leak(Box::new(Rule::Fixed {
            month: case.start.0,
            day: case.start.1,
            observed: Observed::None,
        }));
        let rule = Rule::Span {
            start: start_rule,
            len: case.len,
            offset: 0,
        };
        assert_applies(&rule, case.hits, case.misses);

        if let Some(year) = case.materialize_year {
            let mats = materialize(&rule, year);
            for &(y, m, d) in case.hits.iter().filter(|(y, _, _)| *y == year) {
                assert!(
                    mats.contains(&make_date(y, m, d)),
                    "span should materialize {}-{}-{}",
                    y,
                    m,
                    d
                );
            }
        }
    }
}

#[test]
fn equinox_rules() {
    assert_eq!(
        algo::vernal_equinox_jp_date(2024),
        Some(make_date(2024, 3, 20))
    );
    for year in 2020..2030 {
        let eq_date = algo::autumnal_equinox_jp_date(year).unwrap();
        assert_eq!(eq_date.month(), Month::September, "autumnal {year}");
    }
}

#[test]
fn buddhas_birthday_rules() {
    for year in 2020..2030 {
        let date = algo::buddhas_birthday_date(year).unwrap();
        assert!(
            matches!(date.month(), Month::April | Month::May | Month::June),
            "Buddha's Birthday should be in Apr-Jun"
        );
    }
}

#[test]
fn astronomical_tables_match_published_festivals() {
    for (year, dragon_boat, mid_autumn) in [
        (2024, (6, 10), (9, 17)),
        (2025, (5, 31), (10, 6)),
        (2026, (6, 19), (9, 25)),
    ] {
        assert_eq!(
            algo::dragon_boat_date(year),
            Some(make_date(year, dragon_boat.0, dragon_boat.1))
        );
        assert_eq!(
            algo::mid_autumn_date(year),
            Some(make_date(year, mid_autumn.0, mid_autumn.1))
        );
    }
}

#[test]
fn span_offset_shifts_start() {
    // Spring-Festival-style: start at Lunar New Year, shift to the eve, span 3.
    static CNY: Rule = Rule::ChineseNewYear;
    let rule = Rule::Span {
        start: &CNY,
        len: 3,
        offset: -1,
    };
    // CNY 2025 = Jan 29 -> eve Jan 28; span covers Jan 28, 29, 30.
    assert_applies(
        &rule,
        &[(2025, 1, 28), (2025, 1, 29), (2025, 1, 30)],
        &[(2025, 1, 27), (2025, 1, 31)],
    );
    let mats = materialize(&rule, 2025);
    assert!(mats.contains(&make_date(2025, 1, 28)));
    assert!(mats.contains(&make_date(2025, 1, 30)));
}

#[test]
fn chinese_new_year_rules() {
    let rule = Rule::ChineseNewYear;
    for year in 2020..2030 {
        let out = materialize(&rule, year);
        assert_eq!(out.len(), 1);
        let date = out[0];
        assert!(
            matches!(date.month(), Month::January | Month::February),
            "CNY should be Jan/Feb"
        );
    }

    let known = [
        (2020, 1, 25),
        (2021, 2, 12),
        (2022, 2, 1),
        (2023, 1, 22),
        (2024, 2, 10),
        (2025, 1, 29),
    ];
    assert_applies(&rule, &known, &[]);
}

#[test]
fn fixed_feb_29_rules() {
    let rule = Rule::Fixed {
        month: Month::February,
        day: 29,
        observed: Observed::None,
    };

    assert_applies(&rule, &[(2024, 2, 29)], &[(2023, 2, 28), (2023, 3, 1)]);

    let non_leap = materialize(&rule, 2023);
    assert!(
        non_leap.is_empty() || non_leap.iter().all(|d| d.year() != 2023),
        "non-leap year should not produce 2023 dates"
    );

    let leap = materialize(&rule, 2024);
    assert_eq!(leap.len(), 1);
    assert_eq!(leap[0], make_date(2024, 2, 29));
}

#[test]
fn equinox_rules_out_of_supported_range_do_not_fabricate_dates() {
    assert!(algo::vernal_equinox_jp_date(1800).is_none());
    assert!(algo::autumnal_equinox_jp_date(2201).is_none());
}

#[test]
fn weekday_shift_rules() {
    let after = Rule::WeekdayShift {
        weekday: Weekday::Tuesday,
        month: Month::November,
        day: 2,
        dir: Direction::After,
    };
    let after_out = materialize(&after, 2024);
    assert_eq!(after_out.len(), 1);
    assert_eq!(after_out[0], make_date(2024, 11, 5));
    assert_eq!(after_out[0].weekday(), Weekday::Tuesday);

    let before = Rule::WeekdayShift {
        weekday: Weekday::Friday,
        month: Month::June,
        day: 15,
        dir: Direction::Before,
    };
    let before_out = materialize(&before, 2025);
    assert_eq!(before_out.len(), 1);
    assert_eq!(before_out[0].weekday(), Weekday::Friday);
    assert!(before_out[0] <= make_date(2025, 6, 15));
}

#[test]
fn nth_weekday_rules() {
    let fifth_monday = Rule::NthWeekday {
        n: 5,
        weekday: Weekday::Monday,
        month: Month::December,
    };
    let fifth_out = materialize(&fifth_monday, 2025);
    assert_eq!(fifth_out.as_slice(), &[make_date(2025, 12, 29)]);

    let second_last_friday = Rule::NthWeekday {
        n: -2,
        weekday: Weekday::Friday,
        month: Month::November,
    };
    let sl_out = materialize(&second_last_friday, 2025);
    assert_eq!(sl_out.as_slice(), &[make_date(2025, 11, 21)]);
}

#[test]
fn easter_offset_rules() {
    let ascension = Rule::EasterOffset(38);
    let whit = Rule::EasterOffset(49);

    let ascension_out = materialize(&ascension, 2025);
    assert_eq!(ascension_out.len(), 1);
    assert_eq!(ascension_out[0], make_date(2025, 5, 29));
    assert_eq!(ascension_out[0].weekday(), Weekday::Thursday);

    let whit_out = materialize(&whit, 2025);
    assert_eq!(whit_out.len(), 1);
    assert_eq!(whit_out[0], make_date(2025, 6, 9));
    assert_eq!(whit_out[0].weekday(), Weekday::Monday);
}

#[test]
fn observed_variants() {
    let july4 = Rule::Fixed {
        month: Month::July,
        day: 4,
        observed: Observed::FriIfSatMonIfSun,
    };
    assert_applies(
        &july4,
        &[(2020, 7, 3), (2021, 7, 5)],
        &[(2020, 7, 4), (2021, 7, 4), (2021, 7, 2)],
    );

    let christmas = Rule::Fixed {
        month: Month::December,
        day: 25,
        observed: Observed::NextMonday,
    };
    assert_applies(
        &christmas,
        &[(2021, 12, 27), (2022, 12, 26)],
        &[(2021, 12, 25), (2022, 12, 25)],
    );
}

#[test]
fn direction_same_day() {
    let after = Rule::WeekdayShift {
        weekday: Weekday::Wednesday,
        month: Month::January,
        day: 1,
        dir: Direction::After,
    };
    let before = Rule::WeekdayShift {
        weekday: Weekday::Wednesday,
        month: Month::January,
        day: 1,
        dir: Direction::Before,
    };

    assert!(
        after
            .applies(make_date(2025, 1, 1))
            .expect("rule evaluation")
    );
    assert!(
        before
            .applies(make_date(2025, 1, 1))
            .expect("rule evaluation")
    );
}
