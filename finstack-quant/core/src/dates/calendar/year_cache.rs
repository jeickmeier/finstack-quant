//! Process-wide lazy year holiday bitset and business-day prefix sums.
//!
//! Built-in calendars evaluate a linear rule list per date. Materializing each
//! year once gives constant-time raw holiday lookup for covered dates inside
//! [`BASE_YEAR`, `END_YEAR`]. The inclusive business-day prefix incorporates
//! dated exceptions and allows a count to combine at most one slice per year.

use std::sync::{OnceLock, RwLock};
use time::{Date, Duration};

use super::algo::{BASE_YEAR, END_YEAR};
use super::business_days::count_business_days_by_scan;
use super::types::Calendar;
use crate::{FxHashMap, recover_lock};

/// 366-day holiday mask plus inclusive business-day prefix sums for one year.
#[derive(Clone, Copy)]
struct YearBits {
    /// Bit `ordinal - 1` is set when that day is a holiday under
    /// [`Calendar::holiday_from_rules`].
    holiday: [u64; 6],
    /// `bd_prefix[i]` is the number of business days in ordinals `1..=i`.
    /// `bd_prefix[0]` is 0.
    bd_prefix: [u16; 367],
    /// Last valid ordinal in this year (365 or 366).
    last_ordinal: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct YearKey {
    id: &'static str,
    year: i32,
    ignore_weekends: bool,
    /// Static rule slice identity (`as_ptr` / `len`), not a raw pointer (Send+Sync).
    rules_addr: usize,
    rules_len: usize,
    exceptions_addr: usize,
    exceptions_len: usize,
}

fn cache() -> &'static RwLock<FxHashMap<YearKey, YearBits>> {
    static CACHE: OnceLock<RwLock<FxHashMap<YearKey, YearBits>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(FxHashMap::default()))
}

impl YearBits {
    #[inline]
    fn is_holiday(self, ordinal: u16) -> bool {
        holiday_bit_set(&self.holiday, ordinal)
    }

    #[inline]
    fn count_range(self, from_inclusive: u16, to_exclusive: u16) -> u16 {
        if to_exclusive <= from_inclusive {
            return 0;
        }
        let hi = usize::from(to_exclusive.saturating_sub(1));
        let lo = usize::from(from_inclusive.saturating_sub(1));
        self.bd_prefix[hi].saturating_sub(self.bd_prefix[lo])
    }
}

fn holiday_bit_set(bits: &[u64; 6], ordinal: u16) -> bool {
    let i = usize::from(ordinal.saturating_sub(1));
    let word = i / 64;
    let bit = i % 64;
    bits.get(word).is_some_and(|w| (*w >> bit) & 1 == 1)
}

fn set_holiday_bit(bits: &mut [u64; 6], ordinal: u16) {
    let i = usize::from(ordinal.saturating_sub(1));
    let word = i / 64;
    let bit = i % 64;
    if let Some(slot) = bits.get_mut(word) {
        *slot |= 1_u64 << bit;
    }
}

fn materialize(cal: &Calendar, year: i32) -> crate::Result<YearBits> {
    let mut holidays = smallvec::SmallVec::<[Date; 64]>::new();
    for rule in cal.rules {
        rule.dates_in_year(year, &mut holidays)?;
    }
    let mut holiday = [0_u64; 6];
    for date in holidays {
        set_holiday_bit(&mut holiday, date.ordinal());
    }
    let mut bd_prefix = [0_u16; 367];
    let mut bd = 0_u16;
    let mut last_ordinal = 0_u16;

    for ordinal in 1_u16..=366 {
        let Some(date) = Date::from_ordinal_date(year, ordinal).ok() else {
            break;
        };
        last_ordinal = ordinal;
        let is_hol = holiday_bit_set(&holiday, ordinal);
        if cal
            .exception(date)
            .unwrap_or_else(|| !cal.is_closed_weekend(date) && !is_hol)
        {
            bd = bd.saturating_add(1);
        }
        bd_prefix[usize::from(ordinal)] = bd;
    }

    Ok(YearBits {
        holiday,
        bd_prefix,
        last_ordinal,
    })
}

/// Complete year entry for `cal`; a failed materialization is never cached.
fn year_bits(cal: &Calendar, year: i32) -> crate::Result<YearBits> {
    let key = YearKey {
        id: cal.id,
        year,
        ignore_weekends: cal.ignore_weekends,
        rules_addr: cal.rules.as_ptr() as usize,
        rules_len: cal.rules.len(),
        exceptions_addr: cal.exceptions.as_ptr() as usize,
        exceptions_len: cal.exceptions.len(),
    };
    if let Some(bits) = recover_lock(cache().read()).get(&key).copied() {
        return Ok(bits);
    }
    let mut cache = recover_lock(cache().write());
    if let Some(bits) = cache.get(&key).copied() {
        return Ok(bits);
    }
    let bits = materialize(cal, year)?;
    cache.insert(key, bits);
    Ok(bits)
}

/// Holiday lookup via the year bitset. Caller must keep `date` inside
/// [`BASE_YEAR`, `END_YEAR`].
#[inline]
pub(super) fn is_holiday_cached(cal: &Calendar, date: Date) -> crate::Result<bool> {
    Ok(year_bits(cal, date.year())?.is_holiday(date.ordinal()))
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

/// Business days in `[start, end)` using per-year prefix sums when the
/// half-open interval lies inside the cache year range.
pub(super) fn count_business_days_cached(
    cal: &Calendar,
    start: Date,
    end: Date,
) -> crate::Result<i32> {
    reject_reversed(start, end)?;
    if start == end {
        cal.check_coverage(start, start)?;
        return Ok(0);
    }
    let last = end - Duration::days(1);
    cal.check_coverage(start, last)?;
    if start.year() < BASE_YEAR || last.year() > END_YEAR {
        return count_business_days_by_scan(cal, start, end);
    }

    let mut total = 0_i32;
    let mut year = start.year();
    let last_year = last.year();
    while year <= last_year {
        let Ok(bits) = year_bits(cal, year) else {
            // A published session or a routine weekend has a definite state
            // even if a different date prevents building this whole year.
            return count_business_days_by_scan(cal, start, end);
        };
        let from = if year == start.year() {
            start.ordinal()
        } else {
            1
        };
        let to_exclusive = if year == end.year() {
            end.ordinal()
        } else {
            bits.last_ordinal.saturating_add(1)
        };
        total += i32::from(bits.count_range(from, to_exclusive));
        year += 1;
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::HolidayCalendar;
    use crate::dates::calendar::rule::Rule;
    use crate::dates::calendar::types::Calendar;
    use crate::dates::calendar::{BSE, NYSE, SSE, TARGET2, WEEKENDS_ONLY};
    use time::Month;

    fn date(year: i32, month: Month, day: u8) -> Date {
        Date::from_calendar_date(year, month, day).expect("valid test date")
    }

    struct DefaultScan<'a>(&'a Calendar);

    impl HolidayCalendar for DefaultScan<'_> {
        fn is_holiday(&self, date: Date) -> crate::Result<bool> {
            Ok(self.0.is_holiday(date).expect("calendar lookup"))
        }

        fn is_business_day(&self, date: Date) -> crate::Result<bool> {
            Ok(self.0.is_business_day(date).expect("calendar lookup"))
        }
    }

    fn assert_cached_count_matches_default_scan(
        name: &str,
        cal: &Calendar,
        start: Date,
        end: Date,
    ) {
        if start > end {
            assert!(cal.count_business_days(start, end).is_err(), "{name}");
            assert!(
                DefaultScan(cal).count_business_days(start, end).is_err(),
                "{name}"
            );
            return;
        }
        let cached = cal
            .count_business_days(start, end)
            .expect("calendar lookup");
        let scanned = DefaultScan(cal)
            .count_business_days(start, end)
            .expect("calendar lookup");
        assert_eq!(
            cached, scanned,
            "{name}: cached count {cached} != default scan {scanned} for {start}..{end}"
        );
    }

    #[test]
    fn year_bits_match_rule_scan_for_high_rule_calendars() {
        for (cal, years) in [
            (&SSE, [2024, 2025, 2026]),
            (&BSE, [2024, 2025, 2026]),
            (&NYSE, [2024, 2025, 2028]),
            (&TARGET2, [2024, 2025, 2028]),
        ] {
            for year in years {
                for ordinal in 1_u16..=366 {
                    let Some(d) = Date::from_ordinal_date(year, ordinal).ok() else {
                        break;
                    };
                    let rule_holiday = cal.holiday_from_rules(d).expect("rule evaluation");
                    assert_eq!(
                        is_holiday_cached(cal, d).expect("cache lookup"),
                        rule_holiday,
                        "{} {} holiday bit must match the rule scan",
                        cal.id,
                        d
                    );
                    let expected_public_holiday =
                        cal.exception(d).map_or(rule_holiday, |open| !open)
                            && !(cal.ignore_weekends && cal.is_closed_weekend(d));
                    assert_eq!(
                        cal.is_holiday(d).expect("calendar lookup"),
                        expected_public_holiday,
                        "{} {} public holiday must preserve the weekend override",
                        cal.id,
                        d
                    );
                    assert_eq!(
                        cal.is_business_day(d).expect("calendar lookup"),
                        cal.exception(d)
                            .unwrap_or(!cal.is_closed_weekend(d) && !rule_holiday),
                        "{} {} business-day bit must match weekend + rule scan",
                        cal.id,
                        d
                    );
                }
            }
        }
        let d_out = date(2028, Month::January, 26);
        assert!(BSE.is_holiday(d_out).is_err());
        assert!(BSE.is_business_day(d_out).is_err());
    }

    #[test]
    fn cached_counts_match_default_scan_for_interval_shapes() {
        let cases = [
            (
                "single year",
                date(2025, Month::January, 2),
                date(2025, Month::March, 10),
            ),
            (
                "cross year",
                date(2024, Month::December, 15),
                date(2026, Month::March, 10),
            ),
            (
                "empty",
                date(2025, Month::January, 6),
                date(2025, Month::January, 6),
            ),
            (
                "reversed",
                date(2025, Month::January, 7),
                date(2025, Month::January, 6),
            ),
        ];

        assert_cached_count_matches_default_scan(
            "crosses cache boundary",
            &WEEKENDS_ONLY,
            date(1969, Month::December, 20),
            date(1970, Month::January, 10),
        );
        for (name, start, end) in cases {
            assert_cached_count_matches_default_scan(name, &NYSE, start, end);
        }
    }

    #[test]
    fn count_known_sessions_when_a_full_year_cannot_be_materialized() {
        use time::macros::date;

        static INVALID: [Rule; 1] = [Rule::fixed(Month::April, 31)];
        let cal = Calendar::new(
            "sample",
            "Sample",
            false,
            &INVALID,
            &[(None, None)],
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
            false,
            &RULES_JAN1,
            &[(None, None)],
            &[],
        );
        let cal_july4 = Calendar::new(
            "dup_id",
            "July 4 only",
            false,
            &RULES_JULY4,
            &[(None, None)],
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
}
