//! Composite holiday calendars combining multiple market calendars.
//!
//! Allows combining multiple [`HolidayCalendar`] implementations into a single
//! logical calendar with union semantics: a date is a holiday if ANY
//! sub-calendar is closed, so settlement requires ALL markets to be open
//! (e.g. a cross-currency swap settling in both USD and EUR).
//!
//! # Performance
//!
//! The composite retains member references and their common coverage. Holiday checks allocate nothing (only
//! `calendar_id()` builds its joined id) and add no overhead beyond calling
//! each subcalendar's `is_holiday` method.
//!
//! Public callers reach a composite through a `+`-joined calendar id.
//!
//! # Examples
//! ```
//! use finstack_quant_core::dates::{calendar_by_id_strict, create_date};
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//!
//! // Treat the day as a holiday if *either* market is closed.
//! let cal_union = calendar_by_id_strict("target2+gblo")?;
//! let jan1_2025 = create_date(2025, time::Month::January, 1)?;
//! assert!(cal_union.is_holiday(jan1_2025).expect("calendar lookup"));
//! let may26_2025 = create_date(2025, time::Month::May, 26)?;
//! assert!(cal_union.is_holiday(may26_2025).expect("calendar lookup")); // U.K. spring bank holiday
//! # Ok(())
//! # }
//! ```

use super::algo::{BASE_YEAR, END_YEAR};
use super::business_days::{count_business_days_by_scan, joint_members};
use super::types::Calendar;
use super::year_cache;
use crate::dates::{CalendarPeriod, HolidayCalendar};
use time::{Date, Duration};

/// A lightweight view combining several holiday calendars (union semantics).
#[derive(Clone)]
pub(crate) struct CompositeCalendar<'a> {
    calendars: Vec<&'a dyn HolidayCalendar>,
    /// Populated when every member is a built-in `Calendar`, enabling static
    /// dispatch and `O(years)` bitwise-AND business-day counts via `year_cache`.
    builtin: Option<Vec<&'a Calendar>>,
    periods: Vec<CalendarPeriod>,
}

impl core::fmt::Debug for CompositeCalendar<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("CompositeCalendar")
            .field("calendars_len", &self.calendars.len())
            .finish()
    }
}

/// Intersect sorted inclusive ranges. Missing endpoints extend to the date limit.
fn intersect_periods(left: &[CalendarPeriod], right: &[CalendarPeriod]) -> Vec<CalendarPeriod> {
    let mut result = Vec::new();
    for &(a, b) in left {
        for &(c, d) in right {
            let from = a.max(c);
            let through = match (b, d) {
                (Some(x), Some(y)) => Some(x.min(y)),
                _ => b.or(d),
            };
            if from.unwrap_or(Date::MIN) <= through.unwrap_or(Date::MAX) {
                result.push((from, through));
            }
        }
    }
    result
}

impl<'a> CompositeCalendar<'a> {
    /// Construct a composite calendar combining one or more sub-calendars.
    ///
    /// A date is a holiday if any member marks it as a holiday, and a business day
    /// only when every member marks it as a business day.
    ///
    /// # Arguments
    ///
    /// * `calendars` - Non-empty slice of member calendars with non-disjoint
    ///   declared coverage ranges.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Validation`] when `calendars` is empty or when
    /// member `supported_periods` intervals do not overlap.
    pub(crate) fn try_new(calendars: &[&'a dyn HolidayCalendar]) -> crate::Result<Self> {
        if calendars.is_empty() {
            return Err(crate::Error::Validation(
                "composite calendar requires at least one member calendar".to_string(),
            ));
        }
        let mut periods = vec![(None, None)];
        for calendar in calendars {
            periods = intersect_periods(&periods, calendar.supported_periods());
            if periods.is_empty() {
                return Err(crate::Error::Validation(
                    "composite calendar members have disjoint coverage periods".into(),
                ));
            }
        }
        Ok(Self {
            calendars: calendars.to_vec(),
            builtin: None,
            periods,
        })
    }

    /// Construct a composite calendar whose members are concrete built-in [`Calendar`]s.
    ///
    /// Preserves identical validation and union semantics to [`Self::try_new`]
    /// while enabling static dispatch and `O(years)` bitwise-AND business-day counts.
    pub(crate) fn try_new_builtin(calendars: &[&'a Calendar]) -> crate::Result<Self> {
        if calendars.is_empty() {
            return Err(crate::Error::Validation(
                "composite calendar requires at least one member calendar".to_string(),
            ));
        }
        let mut periods = vec![(None, None)];
        for calendar in calendars {
            periods = intersect_periods(&periods, calendar.supported_periods());
            if periods.is_empty() {
                return Err(crate::Error::Validation(
                    "composite calendar members have disjoint coverage periods".into(),
                ));
            }
        }
        let trait_calendars: Vec<&'a dyn HolidayCalendar> = calendars
            .iter()
            .map(|&cal| cal as &'a dyn HolidayCalendar)
            .collect();
        Ok(Self {
            calendars: trait_calendars,
            builtin: Some(calendars.to_vec()),
            periods,
        })
    }
}

impl HolidayCalendar for CompositeCalendar<'_> {
    fn is_holiday(&self, date: Date) -> crate::Result<bool> {
        // Every member is evaluated so a member failure is never hidden by an earlier hit.
        let mut holiday = false;
        if let Some(ref members) = self.builtin {
            for calendar in members {
                let member = calendar.is_holiday(date)?;
                holiday |= member;
            }
        } else {
            for calendar in &self.calendars {
                let member = calendar.is_holiday(date)?;
                holiday |= member;
            }
        }
        Ok(holiday)
    }

    /// A date is a business day only if it is one on **all** sub-calendars,
    /// so each member's own `is_business_day` (weekends included) is respected.
    fn is_business_day(&self, date: Date) -> crate::Result<bool> {
        let mut business = true;
        if let Some(ref members) = self.builtin {
            for calendar in members {
                let member = calendar.is_business_day(date)?;
                business &= member;
            }
        } else {
            for calendar in &self.calendars {
                let member = calendar.is_business_day(date)?;
                business &= member;
            }
        }
        Ok(business)
    }

    fn count_business_days(&self, start: Date, end: Date) -> crate::Result<i32> {
        year_cache::reject_reversed(start, end)?;
        if start == end {
            self.is_business_day(start)?;
            return Ok(0);
        }
        let Some(ref members) = self.builtin else {
            return count_business_days_by_scan(self, start, end);
        };
        let last = end - Duration::days(1);
        for member in members {
            member.check_coverage(start, last)?;
        }
        let start_year = start.year();
        let last_year = last.year();
        if start_year < BASE_YEAR || last_year > END_YEAR {
            return count_business_days_by_scan(self, start, end);
        }
        match year_cache::count_joint_business_days_cached(members, start, end)? {
            Some(total) => Ok(total),
            None => count_business_days_by_scan(self, start, end),
        }
    }

    fn supported_periods(&self) -> &[CalendarPeriod] {
        &self.periods
    }

    fn calendar_id(&self) -> Option<String> {
        let member_ids = self
            .calendars
            .iter()
            .map(|calendar| calendar.calendar_id())
            .collect::<Option<Vec<_>>>()?;
        if member_ids.is_empty() {
            return None;
        }
        Some(joint_members(&member_ids.join("+")).join("+"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::calendar::{GBLO, NYSE, TARGET2, USNY};
    use time::{Date, Month};

    fn make_date(y: i32, m: u8, d: u8) -> Date {
        Date::from_calendar_date(y, Month::try_from(m).unwrap(), d).unwrap()
    }

    #[test]
    fn union_marks_any_subcalendar_holiday() {
        let t2 = TARGET2;
        let gb = GBLO;
        let calendars = [&t2 as &dyn HolidayCalendar, &gb as &dyn HolidayCalendar];

        let cal_union = CompositeCalendar::try_new(&calendars).expect("non-empty composite");

        // Date that is holiday in both calendars (New Year's Day)
        let d1 = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");
        assert!(cal_union.is_holiday(d1).expect("calendar lookup"));

        // Date that is holiday only in GBLO (Spring bank holiday 26-May-2025)
        let d2 = Date::from_calendar_date(2025, Month::May, 26).expect("Valid test date");
        assert!(GBLO.is_holiday(d2).expect("calendar lookup"));
        assert!(!TARGET2.is_holiday(d2).expect("calendar lookup"));
        assert!(cal_union.is_holiday(d2).expect("calendar lookup"));
    }

    #[test]
    fn composite_union_any_holiday() {
        let t2 = TARGET2;
        let gb = GBLO;
        let calendars = [&t2 as &dyn HolidayCalendar, &gb as &dyn HolidayCalendar];

        let composite = CompositeCalendar::try_new(&calendars).expect("non-empty composite");

        // Jan 1 is a holiday in both
        let jan1 = make_date(2025, 1, 1);
        assert!(composite.is_holiday(jan1).expect("calendar lookup"));

        // Spring bank holiday (May 26, 2025) is only in GBLO
        let may26 = make_date(2025, 5, 26);
        assert!(GBLO.is_holiday(may26).expect("calendar lookup"));
        assert!(!TARGET2.is_holiday(may26).expect("calendar lookup"));
        assert!(composite.is_holiday(may26).expect("calendar lookup")); // Union includes it

        // Regular business day in both
        let regular_day = make_date(2025, 6, 18); // Wednesday
        assert!(!composite.is_holiday(regular_day).expect("calendar lookup"));
    }
    #[test]
    fn composite_empty_calendars_rejected() {
        let calendars: &[&dyn HolidayCalendar] = &[];
        assert!(CompositeCalendar::try_new(calendars).is_err());
    }
    #[test]
    fn composite_single_calendar_behaves_like_original() {
        let t2 = TARGET2;
        let calendars = [&t2 as &dyn HolidayCalendar];

        let composite_union = CompositeCalendar::try_new(&calendars).expect("non-empty composite");

        // Test several dates
        for day in 1..=28 {
            let date = make_date(2025, 1, day);
            let original = t2.is_holiday(date).expect("calendar lookup");
            assert_eq!(
                composite_union.is_holiday(date).expect("calendar lookup"),
                original
            );
        }
    }

    #[test]
    fn composite_multiple_calendars_union() {
        let nyse = NYSE;
        let usny = USNY;
        let t2 = TARGET2;

        let calendars = [
            &nyse as &dyn HolidayCalendar,
            &usny as &dyn HolidayCalendar,
            &t2 as &dyn HolidayCalendar,
        ];

        let composite = CompositeCalendar::try_new(&calendars).expect("non-empty composite");

        // Any US or EU holiday should be marked
        let us_labor_day = make_date(2025, 9, 1); // First Monday of Sept
        assert!(composite.is_holiday(us_labor_day).expect("calendar lookup"));

        // Christmas is a holiday everywhere
        let christmas = make_date(2025, 12, 25);
        assert!(composite.is_holiday(christmas).expect("calendar lookup"));
    }

    #[test]
    fn composite_business_day_trait_implementation() {
        let t2 = TARGET2;
        let gb = GBLO;
        let calendars = [&t2 as &dyn HolidayCalendar, &gb as &dyn HolidayCalendar];

        let composite = CompositeCalendar::try_new(&calendars).expect("non-empty composite");

        // Weekends should not be business days
        let saturday = make_date(2025, 1, 4);
        assert!(
            !composite
                .is_business_day(saturday)
                .expect("calendar lookup")
        );

        let sunday = make_date(2025, 1, 5);
        assert!(!composite.is_business_day(sunday).expect("calendar lookup"));

        // Holiday should not be business day
        let holiday = make_date(2025, 1, 1);
        assert!(!composite.is_business_day(holiday).expect("calendar lookup"));

        // Regular weekday should be business day
        let weekday = make_date(2025, 1, 2);
        assert!(composite.is_business_day(weekday).expect("calendar lookup"));
    }

    #[test]
    fn composite_intersects_exact_periods_and_rejects_disjoint_members() {
        use crate::dates::calendar::types::Calendar;
        use time::macros::date;

        let history = Calendar::new(
            "history",
            "History",
            false,
            &[],
            &[
                (None, Some(date!(2024 - 02 - 01))),
                (Some(date!(2024 - 03 - 01)), None),
            ],
            &[],
        );
        let contract = Calendar::new(
            "contract",
            "Contract",
            false,
            &[],
            &[(Some(date!(2024 - 01 - 15)), Some(date!(2024 - 03 - 15)))],
            &[],
        );
        let gap = Calendar::new(
            "gap",
            "Gap",
            false,
            &[],
            &[(Some(date!(2024 - 02 - 02)), Some(date!(2024 - 02 - 29)))],
            &[],
        );
        let members: [&dyn HolidayCalendar; 2] = [&history, &contract];
        let joint = CompositeCalendar::try_new(&members).unwrap();
        assert_eq!(
            joint.supported_periods(),
            &[
                (Some(date!(2024 - 01 - 15)), Some(date!(2024 - 02 - 01))),
                (Some(date!(2024 - 03 - 01)), Some(date!(2024 - 03 - 15)))
            ]
        );
        assert!(joint.metadata().is_none());
        assert!(
            joint
                .count_business_days(date!(2024 - 02 - 01), date!(2024 - 03 - 03))
                .is_err()
        );
        assert!(CompositeCalendar::try_new(&[&history, &gap]).is_err());
    }

    #[test]
    fn builtin_composite_bitmask_count_matches_scan_across_edge_cases() {
        use crate::dates::calendar::{BSE, JPTO, JPX, NSE};
        use time::macros::date;

        let pairs: [(&str, &[&Calendar], Date, Date); 7] = [
            (
                "nyse+gblo leap 10y",
                &[&NYSE, &GBLO],
                date!(2020 - 01 - 01),
                date!(2030 - 01 - 01),
            ),
            (
                "usny+target2+jpto 10y",
                &[&USNY, &TARGET2, &JPTO],
                date!(2020 - 01 - 01),
                date!(2030 - 01 - 01),
            ),
            (
                "single-day open",
                &[&NYSE, &GBLO],
                date!(2025 - 06 - 18),
                date!(2025 - 06 - 19),
            ),
            (
                "single-day empty",
                &[&NYSE, &GBLO],
                date!(2025 - 06 - 18),
                date!(2025 - 06 - 18),
            ),
            (
                "bse+nse weekend exceptions",
                &[&BSE, &NSE],
                date!(2024 - 01 - 01),
                date!(2026 - 03 - 01),
            ),
            (
                "bse+nyse weekend exceptions",
                &[&BSE, &NYSE],
                date!(2024 - 01 - 01),
                date!(2026 - 03 - 01),
            ),
            (
                "jpto+jpx pre-1989 saturdays",
                &[&JPTO, &JPX],
                date!(1983 - 01 - 01),
                date!(1990 - 01 - 01),
            ),
        ];

        for (label, members, start, end) in pairs {
            let fast = CompositeCalendar::try_new_builtin(members).expect("builtin composite");
            let trait_members: Vec<&dyn HolidayCalendar> =
                members.iter().map(|&c| c as &dyn HolidayCalendar).collect();
            let scan = CompositeCalendar::try_new(&trait_members).expect("trait composite");
            assert_eq!(
                fast.count_business_days(start, end).expect("fast count"),
                scan.count_business_days(start, end).expect("scan count"),
                "{label}"
            );
        }

        // Coverage boundary rejection on nyse+jpto crossing 2150 -> 2151.
        let nyse_jpto = CompositeCalendar::try_new_builtin(&[&NYSE, &JPTO]).expect("composite");
        assert!(
            nyse_jpto
                .count_business_days(date!(2150 - 12 - 20), date!(2151 - 01 - 10))
                .is_err()
        );
    }
}
