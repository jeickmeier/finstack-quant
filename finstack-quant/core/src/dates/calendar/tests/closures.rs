//! Adjustment and business-day searches against native calendar rules.
//! The constructor and rule definitions are crate-private.

use super::{rule::Rule, types::Calendar};
use crate::dates::{BusinessDayConvention, DateExt, HolidayCalendar, adjust};
use crate::{Error, InputError};
use std::sync::LazyLock;
use time::{Date, Month, macros::date};

// Supply the same explicit closed exception for every representable date.
// Sharing this sorted input lets even Nearest exhaust both search directions
// without evaluating compound annual holiday rules for every uncached date.
static CLOSED_DATES: LazyLock<Vec<(Date, bool)>> = LazyLock::new(|| {
    (Date::MIN.to_julian_day()..=Date::MAX.to_julian_day())
        .map(|day| (Date::from_julian_day(day).expect("date in range"), false))
        .collect()
});

fn all_closed() -> Calendar {
    Calendar::new(
        "closed",
        "All dates closed",
        false,
        &[],
        &[(None, None)],
        &CLOSED_DATES,
    )
}

const CLOSED_THROUGH_APRIL: Calendar = Calendar::new(
    "through-april",
    "January through April",
    false,
    &[Rule::Span {
        start: &Rule::fixed(Month::January, 1),
        len: 120,
        offset: 0,
    }],
    &[(None, None)],
    &[],
);

#[test]
fn all_conventions_fail_only_at_the_date_range_end_with_original_date() {
    let calendar = all_closed();
    let original = date!(2025 - 01 - 01);
    for expected in [
        BusinessDayConvention::Following,
        BusinessDayConvention::Preceding,
        BusinessDayConvention::ModifiedFollowing,
        BusinessDayConvention::ModifiedPreceding,
        BusinessDayConvention::Nearest,
    ] {
        assert_eq!(
            adjust(original, expected, &calendar),
            Err(Error::Input(InputError::AdjustmentFailed {
                date: original,
                convention: expected
            }))
        );
    }
}

#[test]
fn test_add_business_days_error_on_all_holidays() {
    let calendar = all_closed();
    for original in [date!(2025 - 01 - 01), date!(9999 - 12 - 01)] {
        let expected = InputError::AdjustmentFailed {
            date: original,
            convention: BusinessDayConvention::Following,
        };
        assert_eq!(
            original.add_business_days(1, &calendar),
            Err(Error::Input(expected))
        );
        assert_eq!(original.add_business_days(0, &calendar), Ok(original));
    }
    assert_eq!(
        adjust(
            date!(9999 - 12 - 01),
            BusinessDayConvention::Following,
            &calendar
        ),
        Err(Error::Input(InputError::AdjustmentFailed {
            date: date!(9999 - 12 - 01),
            convention: BusinessDayConvention::Following,
        }))
    );
}

#[test]
fn add_business_days_crosses_a_closure_longer_than_100_days() {
    assert_eq!(
        date!(2025 - 01 - 01).add_business_days(1, &CLOSED_THROUGH_APRIL),
        Ok(date!(2025 - 05 - 01))
    );
}

#[test]
fn rolls_and_business_day_advance_cross_a_long_closure_and_the_weekend() {
    const RULES: &[Rule] = &[Rule::Span {
        start: &Rule::fixed(Month::January, 1),
        len: 130,
        offset: 0,
    }];
    let calendar = Calendar::new(
        "through-may-ten",
        "January through May 10",
        false,
        RULES,
        &[(None, None)],
        &[],
    );
    assert_eq!(
        adjust(
            date!(2025 - 01 - 01),
            BusinessDayConvention::Following,
            &calendar
        ),
        Ok(date!(2025 - 05 - 12))
    );
    assert_eq!(
        date!(2025 - 01 - 01).add_business_days(1, &calendar),
        Ok(date!(2025 - 05 - 12))
    );
    assert!(matches!(
        date!(2025 - 01 - 02).add_business_days(i32::MIN, &calendar),
        Err(Error::Validation(_))
    ));
}

#[test]
fn following_searches_through_a_closure_longer_than_100_days() {
    let cal = CLOSED_THROUGH_APRIL;
    assert_eq!(
        adjust(
            date!(2025 - 01 - 01),
            BusinessDayConvention::Following,
            &cal
        )
        .expect("closure is searched through"),
        date!(2025 - 05 - 01)
    );
}

#[test]
fn modified_following_reverses_out_of_a_fully_closed_month() {
    // March 2025 is closed: Following lands in April, so Modified Following
    // reverses from the original date into February.
    const RULES: &[Rule] = &[Rule::Span {
        start: &Rule::fixed(Month::March, 1),
        len: 31,
        offset: 0,
    }];
    let cal = Calendar::new(
        "march",
        "March shutdown",
        false,
        RULES,
        &[(None, None)],
        &[],
    );
    assert_eq!(
        adjust(
            date!(2025 - 03 - 10),
            BusinessDayConvention::ModifiedFollowing,
            &cal
        )
        .expect("reverse search succeeds"),
        date!(2025 - 02 - 28)
    );
}

#[test]
fn modified_following_compares_year_and_month_across_a_year_end() {
    // Closed from 2025-01-15 to 2026-01-20: the first later business day is in
    // January 2026, the same month number a year later, which is still a
    // different month, so the roll reverses into January 2025.
    // Two dated spans cover January 15 through June 30, then July 1
    // through January 19 of the next year.
    const RULES: &[Rule] = &[
        Rule::Span {
            start: &Rule::Effective {
                from_year: Some(2025),
                to_year: Some(2025),
                inner: &Rule::fixed(Month::January, 15),
            },
            len: 167,
            offset: 0,
        },
        Rule::Span {
            start: &Rule::Effective {
                from_year: Some(2025),
                to_year: Some(2025),
                inner: &Rule::fixed(Month::July, 1),
            },
            len: 203,
            offset: 0,
        },
    ];
    let cal = Calendar::new(
        "year-end",
        "Year-end shutdown",
        false,
        RULES,
        &[(None, None)],
        &[],
    );
    assert_eq!(
        adjust(
            date!(2025 - 01 - 20),
            BusinessDayConvention::Following,
            &cal
        ),
        Ok(date!(2026 - 01 - 20))
    );
    assert_eq!(
        adjust(
            date!(2025 - 01 - 20),
            BusinessDayConvention::ModifiedFollowing,
            &cal
        )
        .expect("reverse search succeeds"),
        date!(2025 - 01 - 14)
    );
}

#[test]
fn modified_following_does_not_classify_the_next_month() {
    // 2025-01-31 is closed and February has no data: Modified Following must
    // reverse without classifying any February date.
    let cal = Calendar::new(
        "feb-gap",
        "No February data",
        false,
        &[],
        &[
            (None, Some(date!(2025 - 01 - 31))),
            (Some(date!(2025 - 03 - 01)), None),
        ],
        &[(date!(2025 - 01 - 31), false)],
    );
    assert!(matches!(
        cal.is_business_day(date!(2025 - 02 - 01)),
        Err(Error::Validation(_))
    ));
    assert_eq!(
        adjust(
            date!(2025 - 01 - 31),
            BusinessDayConvention::ModifiedFollowing,
            &cal
        )
        .expect("no February date is needed"),
        date!(2025 - 01 - 30)
    );
}

#[test]
fn nearest_stops_once_the_following_tie_is_proved() {
    // The following day is open at distance one; the preceding day has no
    // data but cannot beat the preferred tie, so it is never classified.
    let cal = Calendar::new(
        "jan-gap",
        "January 7 unavailable",
        false,
        &[],
        &[
            (None, Some(date!(2025 - 01 - 06))),
            (Some(date!(2025 - 01 - 08)), None),
        ],
        &[(date!(2025 - 01 - 08), false)],
    );
    assert!(matches!(
        cal.is_business_day(date!(2025 - 01 - 07)),
        Err(Error::Validation(_))
    ));
    assert_eq!(
        adjust(date!(2025 - 01 - 08), BusinessDayConvention::Nearest, &cal)
            .expect("tie resolved without the preceding date"),
        date!(2025 - 01 - 09)
    );
}

#[test]
fn nearest_propagates_missing_data_on_a_needed_date() {
    // Following is closed at distance one, so the preceding day is needed.
    let cal = Calendar::new(
        "jan-gap",
        "January 7 unavailable",
        false,
        &[],
        &[
            (None, Some(date!(2025 - 01 - 06))),
            (Some(date!(2025 - 01 - 08)), None),
        ],
        &[
            (date!(2025 - 01 - 08), false),
            (date!(2025 - 01 - 09), false),
        ],
    );
    assert!(matches!(
        cal.is_business_day(date!(2025 - 01 - 07)),
        Err(Error::Validation(_))
    ));
    let err = adjust(date!(2025 - 01 - 08), BusinessDayConvention::Nearest, &cal)
        .expect_err("a needed date without data is an error");
    assert!(
        matches!(&err, Error::Validation(message) if message.contains("2025-01-07")),
        "{err:?}"
    );
}

#[test]
fn unadjusted_does_not_classify_the_date() {
    let day = date!(2025 - 01 - 08);
    let cal = Calendar::new(
        "missing",
        "January 8 unavailable",
        false,
        &[],
        &[
            (None, Some(date!(2025 - 01 - 07))),
            (Some(date!(2025 - 01 - 09)), None),
        ],
        &[],
    );
    assert!(matches!(
        cal.is_business_day(day),
        Err(Error::Validation(_))
    ));
    assert_eq!(
        adjust(day, BusinessDayConvention::Unadjusted, &cal).expect("identity"),
        day
    );
}
