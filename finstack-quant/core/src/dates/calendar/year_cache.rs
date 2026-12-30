//! Process-wide holiday and business-day bitsets, built one calendar year at a time.
//!
//! Built-in calendars evaluate a linear rule list per year. Keeping each year's
//! result gives constant-time holiday lookup and lets single and joint
//! calendars count business days by combining bitsets. Any year a calendar
//! supports is cached on first use.

use std::cell::RefCell;
use std::sync::{OnceLock, RwLock, RwLockReadGuard};
use time::{Date, Duration};

use super::business_days::{HolidayCalendar, count_business_days_by_scan};
use super::types::Calendar;
use crate::FxHashMap;

/// One bit per day of a year: bit `ordinal - 1`. Bits past the year end are 0.
type DayBits = [u64; 6];

/// Holidays and business days of one calendar year.
struct YearBits {
    /// Days that a holiday rule closes, before weekends and dated exceptions.
    holiday: DayBits,
    /// Open days after dated exceptions, weekends and holidays.
    business_day: DayBits,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct YearKey {
    year: i32,
    /// Static rule slice identity (`as_ptr` / `len`), not a raw pointer (Send+Sync).
    rules_addr: usize,
    exceptions_addr: usize,
    rules_len: usize,
    exceptions_len: usize,
    ignore_weekends: bool,
    open_month_ends: bool,
    id: &'static str,
}

impl YearKey {
    #[inline]
    fn from_calendar(cal: &Calendar, year: i32) -> Self {
        Self {
            year,
            rules_addr: cal.rules.as_ptr() as usize,
            exceptions_addr: cal.exceptions.as_ptr() as usize,
            rules_len: cal.rules.len(),
            exceptions_len: cal.exceptions.len(),
            ignore_weekends: cal.ignore_weekends,
            open_month_ends: cal.open_month_ends,
            id: cal.id,
        }
    }
}

/// Entries are never evicted, so each is leaked once and shared by reference.
type YearCacheMap = FxHashMap<YearKey, &'static YearBits>;

fn cache() -> &'static RwLock<YearCacheMap> {
    static CACHE: OnceLock<RwLock<YearCacheMap>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(FxHashMap::default()))
}

fn lock_poisoned() -> crate::Error {
    crate::Error::Internal("holiday year cache lock poisoned".into())
}

fn read_cache() -> crate::Result<RwLockReadGuard<'static, YearCacheMap>> {
    cache().read().map_err(|_| lock_poisoned())
}

const LOCAL_CACHE_SLOTS: usize = 4;

struct LocalYearCache {
    entries: [Option<(YearKey, &'static YearBits)>; LOCAL_CACHE_SLOTS],
    next_evict: usize,
}

thread_local! {
    static LOCAL_YEAR_CACHE: RefCell<LocalYearCache> = const {
        RefCell::new(LocalYearCache {
            entries: [const { None }; LOCAL_CACHE_SLOTS],
            next_evict: 0,
        })
    };
}

#[inline]
fn bit_set(bits: &DayBits, ordinal: u16) -> bool {
    let i = usize::from(ordinal - 1);
    (bits[i / 64] >> (i % 64)) & 1 == 1
}

#[inline]
fn set_bit(bits: &mut DayBits, ordinal: u16) {
    let i = usize::from(ordinal - 1);
    bits[i / 64] |= 1_u64 << (i % 64);
}

/// Count set bits for ordinals `first..=last`, where `1 <= first <= last <= 366`.
#[inline]
fn count_days(bits: &DayBits, first: u16, last: u16) -> i32 {
    let (lo, hi) = (usize::from(first - 1), usize::from(last - 1));
    let (first_word, last_word) = (lo / 64, hi / 64);
    let from_first = u64::MAX << (lo % 64);
    let to_last = u64::MAX >> (63 - hi % 64);
    if first_word == last_word {
        return (bits[first_word] & from_first & to_last).count_ones() as i32;
    }
    let mut count = (bits[first_word] & from_first).count_ones();
    for &word in &bits[first_word + 1..last_word] {
        count += word.count_ones();
    }
    count += (bits[last_word] & to_last).count_ones();
    count as i32
}

fn materialize(cal: &Calendar, year: i32) -> crate::Result<YearBits> {
    let mut holidays = smallvec::SmallVec::<[Date; 64]>::new();
    for rule in cal.rules {
        rule.dates_in_year(year, &mut holidays)?;
    }
    let mut holiday = [0; 6];
    for date in holidays {
        set_bit(&mut holiday, date.ordinal());
    }
    let mut business_day = [0; 6];
    for ordinal in 1..=time::util::days_in_year(year) {
        let date = Date::from_ordinal_date(year, ordinal).map_err(|err| {
            crate::Error::Validation(format!("unsupported calendar year {year}: {err}"))
        })?;
        let open = cal
            .exception(date)
            .unwrap_or_else(|| !cal.is_closed_weekend(date) && !bit_set(&holiday, ordinal));
        if open {
            set_bit(&mut business_day, ordinal);
        }
    }
    Ok(YearBits {
        holiday,
        business_day,
    })
}

/// Build one year and store it in the process-wide cache.
///
/// The year is built before the write lock is taken, so a failure stores
/// nothing and threads building different years do not block each other.
fn build_year(cal: &Calendar, key: YearKey) -> crate::Result<&'static YearBits> {
    let bits = materialize(cal, key.year)?;
    let mut years = cache().write().map_err(|_| lock_poisoned())?;
    Ok(years
        .entry(key)
        .or_insert_with(|| Box::leak(Box::new(bits))))
}

/// One year of `cal`, from a 4-slot thread-local cache backed by the
/// process-wide cache. A thread-local hit takes no lock.
#[inline]
fn year_bits(cal: &Calendar, year: i32) -> crate::Result<&'static YearBits> {
    let key = YearKey::from_calendar(cal, year);
    let local = LOCAL_YEAR_CACHE.with_borrow(|local| {
        let mut entries = local.entries.iter().flatten();
        entries.find(|entry| entry.0 == key).map(|entry| entry.1)
    });
    if let Some(bits) = local {
        return Ok(bits);
    }
    let shared = read_cache()?.get(&key).copied();
    let bits = match shared {
        Some(bits) => bits,
        None => build_year(cal, key)?,
    };
    LOCAL_YEAR_CACHE.with_borrow_mut(|local| {
        let slot = local.next_evict;
        local.entries[slot] = Some((key, bits));
        local.next_evict = (slot + 1) % LOCAL_CACHE_SLOTS;
    });
    Ok(bits)
}

/// Whether a holiday rule closes `date`, before weekends and dated exceptions.
#[inline]
pub(super) fn is_holiday_cached(cal: &Calendar, date: Date) -> crate::Result<bool> {
    let bits = year_bits(cal, date.year())?;
    Ok(bit_set(&bits.holiday, date.ordinal()))
}

/// Reject a reversed `[start, end)` business-day range.
pub(super) fn reject_reversed(start: Date, end: Date) -> crate::Result<()> {
    if start > end {
        return Err(crate::Error::Validation(format!(
            "business-day count range is reversed: start {start} is after end {end}"
        )));
    }
    Ok(())
}

/// Days in `[start, end)` that are open on every one of `members`.
///
/// `calendar` is the calendar those members make up. When a full year cannot
/// be built, its dates are tested one by one instead: a dated exception or a
/// routine weekend has a definite state even if another date does not.
///
/// A single-year range uses the thread-local cache. A longer range holds one
/// shared read lock, so it does not cycle the four thread-local slots.
pub(super) fn count_business_days_cached(
    calendar: &dyn HolidayCalendar,
    members: &[&Calendar],
    start: Date,
    end: Date,
) -> crate::Result<i32> {
    reject_reversed(start, end)?;
    let last = if start == end {
        start
    } else {
        end - Duration::days(1)
    };
    for member in members {
        member.check_coverage(start, last)?;
    }
    if start == end {
        return Ok(0);
    }

    if start.year() == last.year() {
        let mut open = [u64::MAX; 6];
        for member in members {
            let Ok(bits) = year_bits(member, start.year()) else {
                return count_business_days_by_scan(calendar, start, end);
            };
            intersect(&mut open, &bits.business_day);
        }
        return Ok(count_days(&open, start.ordinal(), last.ordinal()));
    }

    loop {
        // The read lock is released at the end of this statement.
        let counted = count_cached_years(&*read_cache()?, members, start, last);
        if let Some(total) = counted {
            return Ok(total);
        }
        // Entries are never evicted, so the next pass finds every year.
        for year in start.year()..=last.year() {
            for member in members {
                if year_bits(member, year).is_err() {
                    return count_business_days_by_scan(calendar, start, end);
                }
            }
        }
    }
}

/// Days in `start..=last` open on every member, or `None` if a year is not cached.
fn count_cached_years(
    years: &YearCacheMap,
    members: &[&Calendar],
    start: Date,
    last: Date,
) -> Option<i32> {
    let mut total = 0;
    for year in start.year()..=last.year() {
        let mut open = [u64::MAX; 6];
        for member in members {
            let bits = years.get(&YearKey::from_calendar(member, year))?;
            intersect(&mut open, &bits.business_day);
        }
        let first = if year == start.year() {
            start.ordinal()
        } else {
            1
        };
        let through = if year == last.year() {
            last.ordinal()
        } else {
            366
        };
        total += count_days(&open, first, through);
    }
    Some(total)
}

#[inline]
fn intersect(open: &mut DayBits, member: &DayBits) {
    for (word, &member_word) in open.iter_mut().zip(member) {
        *word &= member_word;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::calendar::rule::Rule;
    use crate::dates::calendar::types::Calendar;
    use crate::dates::calendar::{BSE, NYSE, TARGET2, WEEKENDS_ONLY};
    use time::Month;

    fn date(year: i32, month: Month, day: u8) -> Date {
        Date::from_calendar_date(year, month, day).expect("valid test date")
    }

    #[test]
    fn dates_outside_coverage_are_errors() {
        let uncovered = date(2028, Month::January, 26);
        assert!(BSE.is_holiday(uncovered).is_err());
        assert!(BSE.is_business_day(uncovered).is_err());
    }

    #[test]
    fn weekend_labels_and_explicit_sessions_have_fixed_precedence() {
        use time::macros::date;
        static RULES: [Rule; 2] = [
            Rule::fixed(Month::January, 4),
            Rule::fixed(Month::January, 5),
        ];
        let calendar = Calendar::new(
            "weekend_session",
            "Weekend session",
            crate::dates::CalendarPurpose::BankingCentre,
            true,
            &RULES,
            &[crate::dates::CalendarPeriod::UNBOUNDED],
            &[
                (date!(2025 - 01 - 03), false),
                (date!(2025 - 01 - 04), true),
            ],
        );
        // Friday is an extraordinary closure, Saturday reopens despite a
        // holiday, Sunday stays closed without a label, Monday is ordinary.
        for (day, holiday, open) in [
            (date!(2025 - 01 - 03), true, false),
            (date!(2025 - 01 - 04), false, true),
            (date!(2025 - 01 - 05), false, false),
            (date!(2025 - 01 - 06), false, true),
        ] {
            assert_eq!(calendar.is_holiday(day).unwrap(), holiday, "{day}");
            assert_eq!(calendar.is_business_day(day).unwrap(), open, "{day}");
        }
    }

    #[test]
    fn cached_counts_match_default_scan_for_interval_shapes() {
        // QuantLib 1.43 UnitedStates(NYSE) and WeekendsOnly, [start, end).
        // Both production counting paths must reproduce the same session count.
        for (calendar, start, end, expected) in [
            (
                &NYSE,
                date(2025, Month::January, 2),
                date(2025, Month::March, 10),
                44,
            ),
            (
                &NYSE,
                date(2024, Month::December, 15),
                date(2026, Month::March, 10),
                306,
            ),
            (
                &NYSE,
                date(2025, Month::January, 6),
                date(2025, Month::January, 6),
                0,
            ),
            (
                &WEEKENDS_ONLY,
                date(1969, Month::December, 20),
                date(1970, Month::January, 10),
                15,
            ),
        ] {
            assert_eq!(
                calendar.count_business_days(start, end),
                Ok(expected),
                "cached {start}..{end}"
            );
            assert_eq!(
                count_business_days_by_scan(calendar, start, end),
                Ok(expected),
                "scan {start}..{end}"
            );
        }
        let start = date(2025, Month::January, 7);
        let end = date(2025, Month::January, 6);
        assert!(matches!(
            NYSE.count_business_days(start, end),
            Err(crate::Error::Validation(_))
        ));
        assert!(matches!(
            count_business_days_by_scan(&NYSE, start, end),
            Err(crate::Error::Validation(_))
        ));
    }

    #[test]
    fn count_known_sessions_when_a_full_year_cannot_be_materialized() {
        use time::macros::date;

        static INVALID: [Rule; 1] = [Rule::fixed(Month::April, 31)];
        let cal = Calendar::new(
            "sample",
            "Sample",
            crate::dates::CalendarPurpose::BankingCentre,
            false,
            &INVALID,
            &[crate::dates::CalendarPeriod::UNBOUNDED],
            &[(date!(2025 - 01 - 03), true)],
        );
        assert!(cal.is_business_day(date!(2025 - 01 - 03)).unwrap());
        assert_eq!(
            cal.count_business_days(date!(2025 - 01 - 03), date!(2025 - 01 - 06))
                .unwrap(),
            1
        );
        assert!(
            cal.count_business_days(date!(2025 - 01 - 03), date!(2025 - 01 - 07))
                .is_err()
        );
    }

    #[test]
    fn year_cache_distinguishes_same_id_different_rule_slices() {
        static RULES_JAN1: [Rule; 1] = [Rule::fixed(Month::January, 1)];
        static RULES_JULY4: [Rule; 1] = [Rule::fixed(Month::July, 4)];

        let cal_jan1 = Calendar::new(
            "dup_id",
            "Jan 1 only",
            crate::dates::CalendarPurpose::BankingCentre,
            false,
            &RULES_JAN1,
            &[crate::dates::CalendarPeriod::UNBOUNDED],
            &[],
        );
        let cal_july4 = Calendar::new(
            "dup_id",
            "July 4 only",
            crate::dates::CalendarPurpose::BankingCentre,
            false,
            &RULES_JULY4,
            &[crate::dates::CalendarPeriod::UNBOUNDED],
            &[],
        );

        let jan1 = date(2025, Month::January, 1);
        let july4 = date(2025, Month::July, 4);

        // Populate both years in the process-wide cache.
        assert!(is_holiday_cached(&cal_jan1, jan1).expect("cache lookup"));
        assert!(is_holiday_cached(&cal_july4, july4).expect("cache lookup"));

        assert!(is_holiday_cached(&cal_jan1, jan1).expect("cache lookup"));
        assert!(!is_holiday_cached(&cal_july4, jan1).expect("cache lookup"));
        assert!(!is_holiday_cached(&cal_jan1, july4).expect("cache lookup"));
        assert!(is_holiday_cached(&cal_july4, july4).expect("cache lookup"));
    }

    #[test]
    fn counts_match_published_sessions_across_word_boundaries() {
        // Open days per ordinal range, counted from the published session
        // strings that the `published_holidays` golden compares in full.
        for (cal, year, counts) in [
            (
                &NYSE,
                2025,
                [
                    (1, 1, 0),
                    (1, 64, 42),
                    (64, 64, 1),
                    (63, 65, 3),
                    (65, 128, 45),
                    (128, 129, 2),
                    (300, 365, 46),
                    (1, 365, 250),
                ],
            ),
            (
                &NYSE,
                2028,
                [
                    (1, 1, 0),
                    (1, 64, 43),
                    (64, 64, 0),
                    (63, 65, 1),
                    (65, 128, 44),
                    (128, 129, 1),
                    (300, 366, 45),
                    (1, 366, 251),
                ],
            ),
            (
                &TARGET2,
                2025,
                [
                    (1, 1, 0),
                    (1, 64, 45),
                    (64, 64, 1),
                    (63, 65, 3),
                    (65, 128, 43),
                    (128, 129, 2),
                    (300, 365, 46),
                    (1, 365, 255),
                ],
            ),
        ] {
            let day = |ordinal| Date::from_ordinal_date(year, ordinal).expect("valid test date");
            for (first, last, expected) in counts {
                let end = day(last).next_day().expect("next date");
                assert_eq!(
                    cal.count_business_days(day(first), end),
                    Ok(expected),
                    "{} {year} {first}..={last}",
                    cal.id
                );
            }
        }
    }
}
