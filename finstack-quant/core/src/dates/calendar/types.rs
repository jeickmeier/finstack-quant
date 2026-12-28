//! Calendar implementation using rule-based holiday evaluation.
//!
//! The `Calendar` struct provides a clean, efficient implementation supporting:
//! - Rule-based holiday definition (see [`super::rule::Rule`])
//! - A per-year cache of the evaluated rules; a query fails when a required
//!   rule input (for example a lunar or equinox table year) is unavailable

use super::business_days::{
    CalendarMetadata, CalendarPeriod, CalendarPurpose, CalendarSource, HolidayCalendar,
};
use super::rule::Rule;
use super::year_cache;
use crate::dates::DateExt;
use time::Date;

/// A holiday calendar implementation that evaluates holiday rules at runtime.
#[derive(Debug, Clone, Copy)]
pub struct Calendar {
    /// Unique identifier (e.g., "target2", "gblo")
    pub(crate) id: &'static str,

    /// Display name for the calendar
    pub(crate) name: &'static str,

    /// The use the calendar's data is qualified for
    pub(crate) purpose: CalendarPurpose,

    /// Whether weekends should be ignored in is_holiday checks
    pub(crate) ignore_weekends: bool,

    /// The rules defining this calendar's holidays
    pub(crate) rules: &'static [Rule],

    /// Sorted, disjoint inclusive intervals admitted by this definition.
    pub(super) supported_periods: &'static [CalendarPeriod],

    /// Sorted date overrides, with true for an opening and false for a closure.
    pub(super) exceptions: &'static [(Date, bool)],

    /// Whether the last calendar day of a month stays open on a weekend.
    pub(super) open_month_ends: bool,

    /// Pinned primary sources of the dated data.
    pub(super) sources: &'static [CalendarSource],
}

impl Calendar {
    /// Build a calendar from its rules, admitted dates and sourced exceptions.
    pub(crate) const fn new(
        id: &'static str,
        name: &'static str,
        purpose: CalendarPurpose,
        ignore_weekends: bool,
        rules: &'static [Rule],
        supported_periods: &'static [CalendarPeriod],
        exceptions: &'static [(Date, bool)],
    ) -> Self {
        Self {
            id,
            name,
            purpose,
            ignore_weekends,
            rules,
            supported_periods,
            exceptions,
            open_month_ends: false,
            sources: &[],
        }
    }

    /// Attach the pinned primary sources of the calendar's dated data.
    pub(crate) const fn with_sources(mut self, sources: &'static [CalendarSource]) -> Self {
        self.sources = sources;
        self
    }

    /// Open the last calendar day of every month even on a Saturday or Sunday.
    /// A holiday rule or a dated closure on that day still closes it.
    pub(crate) const fn with_open_month_ends(mut self) -> Self {
        self.open_month_ends = true;
        self
    }

    /// Check the entire closed interval, including holes between admitted periods.
    pub(super) fn check_coverage(&self, start: Date, last: Date) -> crate::Result<()> {
        let mut cursor = start;
        for &CalendarPeriod { from, through, .. } in self.supported_periods {
            if through.is_some_and(|through| through < cursor) {
                continue;
            }
            if from.is_some_and(|from| from > cursor) {
                break;
            }
            match through {
                Some(through) if through < last => cursor = through + time::Duration::days(1),
                _ => return Ok(()),
            }
        }
        Err(crate::Error::Validation(format!(
            "calendar '{}' does not support {cursor} (requested {start}..={last})",
            self.id
        )))
    }

    #[inline]
    pub(super) fn exception(&self, date: Date) -> Option<bool> {
        if self.exceptions.is_empty() {
            return None;
        }
        self.exceptions
            .binary_search_by_key(&date, |&(day, _)| day)
            .ok()
            .map(|i| self.exceptions[i].1)
    }

    /// The calendar's normal weekend state before dated exceptions and holidays.
    #[inline]
    pub(super) fn is_closed_weekend(&self, date: Date) -> bool {
        let closed = match date.weekday() {
            time::Weekday::Sunday => true,
            time::Weekday::Saturday => {
                !super::jurisdictions::tokyo_saturday_is_session(self.id, date)
            }
            _ => false,
        };
        closed && !(self.open_month_ends && date == date.end_of_month())
    }
}

impl HolidayCalendar for Calendar {
    fn is_holiday(&self, date: Date) -> crate::Result<bool> {
        self.check_coverage(date, date)?;
        let holiday = match self.exception(date) {
            Some(open) => !open,
            None => year_cache::is_holiday_cached(self, date)?,
        };
        Ok(holiday && !(self.ignore_weekends && self.is_closed_weekend(date)))
    }

    fn is_business_day(&self, date: Date) -> crate::Result<bool> {
        self.check_coverage(date, date)?;
        if let Some(open) = self.exception(date) {
            return Ok(open);
        }
        if self.is_closed_weekend(date) {
            return Ok(false);
        }
        Ok(!year_cache::is_holiday_cached(self, date)?)
    }

    fn supported_periods(&self) -> &[CalendarPeriod] {
        self.supported_periods
    }

    fn count_business_days(&self, start: Date, end: Date) -> crate::Result<i32> {
        year_cache::count_business_days_cached(self, &[self], start, end)
    }

    fn metadata(&self) -> Option<CalendarMetadata> {
        Some(CalendarMetadata {
            id: self.id,
            name: self.name,
            purpose: self.purpose,
            ignore_weekends: self.ignore_weekends,
            supported_periods: self.supported_periods,
            sources: self.sources,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use time::Month;

    #[test]
    fn borrowed_and_trait_object_calendars_preserve_weekends_and_counts() {
        fn generic_business<C: HolidayCalendar>(calendar: C, date: Date) -> bool {
            calendar.is_business_day(date).expect("calendar lookup")
        }

        let calendar = Calendar::new(
            "borrowed",
            "Borrowed calendar",
            crate::dates::CalendarPurpose::BankingCentre,
            true,
            &[],
            &[crate::dates::CalendarPeriod::UNBOUNDED],
            &[],
        );
        let borrowed = &calendar;
        let object: &dyn HolidayCalendar = &borrowed;
        // The first week of October 2026 starts on a Thursday.
        for (day, expected, count) in [
            (1, true, 1),
            (2, true, 1),
            (3, false, 0),
            (4, false, 0),
            (5, true, 1),
            (6, true, 1),
            (7, true, 1),
        ] {
            let date =
                Date::from_calendar_date(2026, Month::October, day).expect("valid test date");
            assert_eq!(
                calendar.is_business_day(date).expect("calendar lookup"),
                expected
            );
            assert_eq!(generic_business(borrowed, date), expected);
            assert_eq!(
                object.is_business_day(date).expect("calendar lookup"),
                expected
            );
            assert_eq!(
                object
                    .count_business_days(date, date.next_day().expect("next date"))
                    .expect("calendar lookup"),
                count
            );
        }
    }

    #[test]
    fn calendar_exceptions_drive_queries_rolls_counts_and_bus252() {
        use crate::dates::{BusinessDayConvention, DayCount, DayCountContext, adjust};
        use time::macros::date;

        static NEW_YEAR: [Rule; 1] = [Rule::fixed(Month::January, 1)];
        let calendar = Calendar::new(
            "sample",
            "Sample",
            crate::dates::CalendarPurpose::BankingCentre,
            false,
            &NEW_YEAR,
            &[crate::dates::CalendarPeriod::UNBOUNDED],
            &[
                (date!(1968 - 01 - 01), true),
                (date!(1968 - 01 - 02), false),
                (date!(1968 - 01 - 06), true),
                (date!(2024 - 01 - 01), true),
                (date!(2024 - 01 - 02), false),
                (date!(2024 - 01 - 06), true),
            ],
        );
        let ordinary = Calendar::new(
            "sample",
            "Sample",
            crate::dates::CalendarPurpose::BankingCentre,
            false,
            &NEW_YEAR,
            &[crate::dates::CalendarPeriod::UNBOUNDED],
            &[],
        );
        // Both years begin on a Monday. 1968 precedes the lunar and equinox tables.
        for year in [1968, 2024] {
            let jan = |day| Date::from_calendar_date(year, Month::January, day).unwrap();
            for (day, open) in [(1, true), (2, false), (5, true), (6, true)] {
                assert_eq!(calendar.is_business_day(jan(day)).unwrap(), open);
                assert_eq!(calendar.is_holiday(jan(day)).unwrap(), !open);
                assert_eq!(
                    calendar
                        .count_business_days(jan(day), jan(day + 1))
                        .unwrap(),
                    i32::from(open)
                );
            }
            assert_eq!(calendar.count_business_days(jan(1), jan(8)).unwrap(), 5);
            assert_eq!(ordinary.count_business_days(jan(1), jan(8)).unwrap(), 4);
            assert_eq!(
                adjust(jan(2), BusinessDayConvention::Preceding, &calendar).unwrap(),
                jan(1)
            );
            let ctx = DayCountContext {
                calendar: Some(&calendar),
                ..Default::default()
            };
            assert_eq!(
                DayCount::Bus252.year_fraction(jan(1), jan(8), ctx).unwrap(),
                0.01984126984126984
            );
        }
    }

    #[test]
    fn calendar_rejects_uncovered_days_inside_ranges_and_rolls() {
        use crate::dates::{BusinessDayConvention, adjust};
        use time::macros::date;

        let closed = date!(2001 - 09 - 10);
        let gap = date!(2001 - 09 - 11);
        let reopen = date!(2001 - 09 - 12);
        let calendar = Calendar::new(
            "sample",
            "Sample",
            crate::dates::CalendarPurpose::BankingCentre,
            false,
            &[],
            &[
                crate::dates::CalendarPeriod {
                    from: Some(date!(2001 - 09 - 10)),
                    through: Some(date!(2001 - 09 - 10)),
                    basis: None,
                },
                crate::dates::CalendarPeriod {
                    from: Some(date!(2001 - 09 - 12)),
                    through: None,
                    basis: None,
                },
            ],
            &[(date!(2001 - 09 - 10), false)],
        );
        assert_eq!(calendar.count_business_days(closed, gap).unwrap(), 0);
        assert!(calendar.is_holiday(gap).is_err());
        assert!(calendar.is_business_day(gap).is_err());
        assert!(calendar.count_business_days(gap, gap).is_err());
        let ctx = crate::dates::DayCountContext {
            calendar: Some(&calendar),
            ..Default::default()
        };
        assert!(
            crate::dates::DayCount::Bus252
                .year_fraction(gap, gap, ctx)
                .is_err()
        );
        assert!(calendar.count_business_days(closed, reopen).is_err());
        assert!(adjust(closed, BusinessDayConvention::Following, &calendar).is_err());
        assert!(calendar.is_business_day(reopen).unwrap());
    }

    #[test]
    fn indian_exchange_calendars_count_exceptional_trading_days() {
        use crate::dates::calendar::business_days::calendar_by_id_strict;
        use time::macros::date;

        for id in ["bse", "nse"] {
            let calendar = calendar_by_id_strict(id).expect("exchange calendar");
            for date in [
                date!(2024 - 01 - 20),
                date!(2024 - 03 - 02),
                date!(2024 - 05 - 18),
                date!(2025 - 02 - 01),
                date!(2026 - 02 - 01),
            ] {
                assert!(
                    calendar.is_business_day(date).expect("trading day"),
                    "{id} {date}"
                );
                assert!(
                    !calendar.is_holiday(date).expect("holiday lookup"),
                    "{id} {date}"
                );
                assert_eq!(
                    calendar
                        .count_business_days(date, date.next_day().expect("next date"))
                        .expect("business-day count"),
                    1,
                    "{id} {date}"
                );
            }
            for date in [
                date!(2024 - 01 - 21),
                date!(2024 - 01 - 22),
                date!(2024 - 05 - 20),
                date!(2024 - 11 - 20),
                date!(2026 - 01 - 15),
            ] {
                assert!(
                    !calendar.is_business_day(date).expect("business-day lookup"),
                    "{id} {date}"
                );
            }
        }
    }

    #[test]
    fn sifma_veterans_day_observes_sunday_only() {
        use crate::dates::calendar::business_days::calendar_by_id_strict;
        use time::macros::date;

        let calendar = calendar_by_id_strict("sifma").expect("bond market calendar");
        assert!(
            calendar
                .is_business_day(date!(2023 - 11 - 10))
                .expect("trading day")
        );
        assert!(
            calendar
                .is_business_day(date!(2017 - 11 - 10))
                .expect("trading day")
        );
        assert!(
            !calendar
                .is_business_day(date!(2018 - 11 - 12))
                .expect("observed holiday")
        );
    }

    #[test]
    fn calendar_weekends_are_saturday_and_sunday() {
        let cal = Calendar::new(
            "weekend_test",
            "Weekend Test",
            crate::dates::CalendarPurpose::BankingCentre,
            true,
            &[],
            &[crate::dates::CalendarPeriod::UNBOUNDED],
            &[],
        );

        let saturday = Date::from_calendar_date(2025, Month::January, 4).expect("Valid test date");
        let sunday = Date::from_calendar_date(2025, Month::January, 5).expect("Valid test date");
        let friday = Date::from_calendar_date(2025, Month::January, 3).expect("Valid test date");

        assert!(!cal.is_business_day(saturday).expect("calendar lookup"));
        assert!(!cal.is_business_day(sunday).expect("calendar lookup"));
        assert!(cal.is_business_day(friday).expect("calendar lookup"));
    }
}

// The production calendar constructor is crate-private. Exercise explicit
// closure dates through that constructor and the public adjustment API.
#[cfg(test)]
mod adjustments {
    use super::*;
    use crate::dates::{BusinessDayConvention, adjust};
    use time::macros::date;

    fn adjustment_calendar(exceptions: &'static [(Date, bool)]) -> Calendar {
        Calendar::new(
            "roll-test",
            "Adjustment dates",
            crate::dates::CalendarPurpose::BankingCentre,
            false,
            &[],
            &[crate::dates::CalendarPeriod::UNBOUNDED],
            exceptions,
        )
    }

    #[test]
    fn test_holiday_calendar_trait() {
        let cal = adjustment_calendar(&[(date!(2025 - 01 - 01), false)]);

        // Wednesday New Year should be a holiday
        assert!(
            cal.is_holiday(date!(2025 - 01 - 01))
                .expect("calendar lookup")
        );

        // Regular weekday should not be a holiday
        assert!(
            !cal.is_holiday(date!(2025 - 01 - 02))
                .expect("calendar lookup")
        ); // Thursday

        // Weekend should not be a business day
        assert!(
            !cal.is_business_day(date!(2025 - 01 - 04))
                .expect("calendar lookup")
        ); // Saturday
        assert!(
            !cal.is_business_day(date!(2025 - 01 - 05))
                .expect("calendar lookup")
        ); // Sunday

        // Holiday should not be a business day
        assert!(
            !cal.is_business_day(date!(2025 - 01 - 01))
                .expect("calendar lookup")
        ); // New Year

        // Regular weekday should be a business day
        assert!(
            cal.is_business_day(date!(2025 - 01 - 02))
                .expect("calendar lookup")
        ); // Thursday
    }

    // Unadjusted Convention

    #[test]
    fn test_adjust_unadjusted() {
        let cal = adjustment_calendar(&[]);
        let saturday = date!(2025 - 01 - 04); // Saturday

        // Unadjusted should return the same date even if it's a weekend
        let result = adjust(saturday, BusinessDayConvention::Unadjusted, &cal).unwrap();
        assert_eq!(result, saturday);
    }

    // Following Convention

    #[test]
    fn test_adjust_following() {
        let cal = adjustment_calendar(&[(date!(2025 - 01 - 02), false)]);

        // Saturday should move to Monday
        let saturday = date!(2025 - 01 - 04);
        let result = adjust(saturday, BusinessDayConvention::Following, &cal).unwrap();
        assert_eq!(result, date!(2025 - 01 - 06)); // Monday

        // Holiday Thursday should move to Friday
        let thursday = date!(2025 - 01 - 02);
        let result = adjust(thursday, BusinessDayConvention::Following, &cal).unwrap();
        assert_eq!(result, date!(2025 - 01 - 03)); // Friday

        // Business day should remain unchanged
        let friday = date!(2025 - 01 - 03);
        let result = adjust(friday, BusinessDayConvention::Following, &cal).unwrap();
        assert_eq!(result, friday);
    }

    #[test]
    fn following_skips_multiple_consecutive_holidays() {
        // Set up calendar with back-to-back weekday holidays surrounding a weekend.
        let cal = adjustment_calendar(&[
            (date!(2025 - 07 - 03), false),
            (date!(2025 - 07 - 04), false),
        ]);

        // Start from Thursday holiday: should roll forward to Monday July 7th.
        let thursday = date!(2025 - 07 - 03);
        let adjusted = adjust(thursday, BusinessDayConvention::Following, &cal)
            .expect("Following adjustment should succeed");
        assert_eq!(adjusted, date!(2025 - 07 - 07));
    }

    // Preceding Convention

    #[test]
    fn test_adjust_preceding() {
        let cal = adjustment_calendar(&[(date!(2025 - 01 - 03), false)]);

        // Sunday should move to Friday (but Friday is holiday, so Thursday)
        let sunday = date!(2025 - 01 - 05);
        let result = adjust(sunday, BusinessDayConvention::Preceding, &cal).unwrap();
        assert_eq!(result, date!(2025 - 01 - 02)); // Thursday

        // Holiday Friday should move to Thursday
        let friday = date!(2025 - 01 - 03);
        let result = adjust(friday, BusinessDayConvention::Preceding, &cal).unwrap();
        assert_eq!(result, date!(2025 - 01 - 02)); // Thursday
    }

    #[test]
    fn preceding_skips_multiple_consecutive_holidays() {
        let cal = adjustment_calendar(&[
            (date!(2025 - 12 - 29), false),
            (date!(2025 - 12 - 30), false),
        ]);

        let holiday = date!(2025 - 12 - 30);
        let adjusted = adjust(holiday, BusinessDayConvention::Preceding, &cal)
            .expect("Preceding adjustment should succeed");
        assert_eq!(adjusted, date!(2025 - 12 - 26)); // Friday, skipping weekend + holidays
    }

    // ModifiedFollowing Convention

    #[test]
    fn test_adjust_modified_following() {
        let cal = adjustment_calendar(&[]);

        // End of month Saturday that would roll to next month
        let jan25_sat = date!(2025 - 01 - 25); // Saturday

        // This should go following (Monday) since it stays in same month
        let result = adjust(jan25_sat, BusinessDayConvention::ModifiedFollowing, &cal).unwrap();
        assert_eq!(result, date!(2025 - 01 - 27)); // Monday

        // Test a case where following would cross month boundary
        // January 31, 2025 is a Friday, so let's use January 30 (Thursday) as a holiday
        let cal_with_holiday = adjustment_calendar(&[
            (date!(2025 - 01 - 30), false),
            (date!(2025 - 01 - 31), false),
        ]);

        let jan30 = date!(2025 - 01 - 30);
        let result = adjust(
            jan30,
            BusinessDayConvention::ModifiedFollowing,
            &cal_with_holiday,
        )
        .unwrap();
        // Following would go to Feb 3 (Monday), but that crosses month, so go preceding to Jan 29
        assert_eq!(result, date!(2025 - 01 - 29)); // Wednesday
    }

    // ModifiedPreceding Convention

    #[test]
    fn test_adjust_modified_preceding() {
        let cal = adjustment_calendar(&[(date!(2025 - 02 - 03), false)]);

        // February 1, 2025 is a Saturday
        let feb1_sat = date!(2025 - 02 - 01);
        let result = adjust(feb1_sat, BusinessDayConvention::ModifiedPreceding, &cal).unwrap();
        // Preceding would go to Jan 31, but that crosses month, so go following to Feb 4
        assert_eq!(result, date!(2025 - 02 - 04)); // Tuesday (since Feb 3 is holiday)
    }

    #[test]
    fn test_adjust_nearest_tie_rolls_following() {
        let cal = adjustment_calendar(&[(date!(2025 - 01 - 01), false)]);
        let wednesday = date!(2025 - 01 - 01);
        let result = adjust(wednesday, BusinessDayConvention::Nearest, &cal).unwrap();
        assert_eq!(result, date!(2025 - 01 - 02));
    }

    #[test]
    fn calendar_metadata_and_holiday_rule_are_respected() {
        static NEW_YEAR: [Rule; 1] = [Rule::fixed(time::Month::January, 1)];
        let cal = Calendar::new(
            "meta-cal",
            "Metadata Calendar",
            crate::dates::CalendarPurpose::BankingCentre,
            false,
            &NEW_YEAR,
            &[crate::dates::CalendarPeriod::UNBOUNDED],
            &[],
        );

        let metadata = cal.metadata().expect("metadata should be present");
        assert_eq!(metadata.id, "meta-cal");
        assert_eq!(metadata.name, "Metadata Calendar");
        assert!(!metadata.ignore_weekends);

        // Non-holiday weekday should be business day.
        let jan2 = date!(2025 - 01 - 02);
        assert!(cal.is_business_day(jan2).expect("calendar lookup"));

        // Holiday should not be business day.
        let new_year = date!(2025 - 01 - 01);
        assert!(!cal.is_business_day(new_year).expect("calendar lookup"));
    }
}
