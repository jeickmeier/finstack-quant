//! Process-wide lazy year holiday bitset and business-day prefix sums.
//!
//! Built-in calendars evaluate a linear rule list per date. Materializing each
//! year once gives constant-time raw holiday lookup for covered dates inside
//! [`BASE_YEAR`, `END_YEAR`]. The inclusive business-day prefix and business-day
//! bitmask incorporate dated exceptions and allow single- and joint-calendar
//! counts to combine at most one slice per year.

use std::cell::RefCell;
use std::sync::{Arc, OnceLock, RwLock};
use time::{Date, Duration};

use super::algo::{BASE_YEAR, END_YEAR};
use super::business_days::count_business_days_by_scan;
use super::types::Calendar;
use crate::FxHashMap;

/// 366-day holiday mask, business-day mask, and inclusive business-day prefix
/// sums for one year.
///
/// Intentionally not `Copy`/`Clone` so hot callers borrow via `Arc<YearBits>`
/// rather than copying ~832 bytes on every lookup.
struct YearBits {
    /// Bit `ordinal - 1` is set when that day is a holiday under
    /// [`Calendar::holiday_from_rules`]. Padding bits `>= last_ordinal` are 0.
    holiday: [u64; 6],
    /// Bit `ordinal - 1` is set when `cal.exception(d).unwrap_or(!cal.is_closed_weekend(d) && !is_hol)`.
    /// Padding bits `>= last_ordinal` are 0.
    business_day: [u64; 6],
    /// `bd_prefix[i]` is the number of business days in ordinals `1..=i`.
    /// `bd_prefix[0]` is 0.
    bd_prefix: [u16; 367],
    /// Last valid ordinal in this year (365 or 366).
    last_ordinal: u16,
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
            id: cal.id,
        }
    }
}

type YearCacheMap = RwLock<FxHashMap<YearKey, Arc<YearBits>>>;

fn cache() -> &'static YearCacheMap {
    static CACHE: OnceLock<YearCacheMap> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(FxHashMap::default()))
}

const LOCAL_CACHE_SLOTS: usize = 4;

struct LocalYearCache {
    entries: [Option<(YearKey, Arc<YearBits>)>; LOCAL_CACHE_SLOTS],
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

impl YearBits {
    #[inline]
    fn is_holiday(&self, ordinal: u16) -> bool {
        bit_set(&self.holiday, ordinal)
    }

    #[inline]
    fn count_range(&self, from_inclusive: u16, to_exclusive: u16) -> u16 {
        if to_exclusive <= from_inclusive {
            return 0;
        }
        let hi = usize::from(to_exclusive.saturating_sub(1));
        let lo = usize::from(from_inclusive.saturating_sub(1));
        self.bd_prefix[hi].saturating_sub(self.bd_prefix[lo])
    }
}

#[inline]
fn bit_set(bits: &[u64; 6], ordinal: u16) -> bool {
    let i = usize::from(ordinal.saturating_sub(1));
    let word = i / 64;
    let bit = i % 64;
    bits.get(word).is_some_and(|w| (*w >> bit) & 1 == 1)
}

#[inline]
fn set_bit(bits: &mut [u64; 6], ordinal: u16) {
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
        set_bit(&mut holiday, date.ordinal());
    }

    let last_ordinal = time::util::days_in_year(year);
    let jan1 = Date::from_ordinal_date(year, 1).map_err(|err| {
        crate::Error::Validation(format!("unsupported calendar year {year}: {err}"))
    })?;
    let mut wd = jan1.weekday().number_days_from_monday();

    // Slice sorted exceptions for this year once; empty for almost all years.
    let exc_start = cal.exceptions.partition_point(|&(d, _)| d.year() < year);
    let exc_end =
        exc_start + cal.exceptions[exc_start..].partition_point(|&(d, _)| d.year() == year);
    let year_exceptions = &cal.exceptions[exc_start..exc_end];
    let check_tokyo_sat = year <= 1989 && matches!(cal.id, "jpto" | "jpx");

    let mut business_day = [0_u64; 6];
    let mut bd_prefix = [0_u16; 367];
    let mut bd = 0_u16;

    for ordinal in 1_u16..=last_ordinal {
        let exc = if year_exceptions.is_empty() {
            None
        } else {
            year_exceptions
                .binary_search_by_key(&ordinal, |&(d, _)| d.ordinal())
                .ok()
                .map(|idx| year_exceptions[idx].1)
        };
        let is_bd = match exc {
            Some(open) => open,
            None => {
                let closed_weekend = match wd {
                    6 => true,
                    5 => {
                        if check_tokyo_sat {
                            Date::from_ordinal_date(year, ordinal).map_or(true, |d| {
                                !super::jurisdictions::tokyo_saturday_is_session(cal.id, d)
                            })
                        } else {
                            true
                        }
                    }
                    _ => false,
                };
                !closed_weekend && !bit_set(&holiday, ordinal)
            }
        };
        if is_bd {
            set_bit(&mut business_day, ordinal);
            bd = bd.saturating_add(1);
        }
        bd_prefix[usize::from(ordinal)] = bd;
        wd = if wd == 6 { 0 } else { wd + 1 };
    }

    Ok(YearBits {
        holiday,
        business_day,
        bd_prefix,
        last_ordinal,
    })
}

fn fetch_or_materialize_global(
    cal: &Calendar,
    year: i32,
    key: YearKey,
) -> crate::Result<Arc<YearBits>> {
    {
        let guard = cache()
            .read()
            .map_err(|_| crate::Error::Internal("holiday year cache lock poisoned".into()))?;
        if let Some(existing) = guard.get(&key) {
            return Ok(Arc::clone(existing));
        }
    }
    // Materialize outside the write lock so failures never poison the cache
    // and concurrent threads building distinct years do not block each other.
    let materialized = Arc::new(materialize(cal, year)?);
    let mut guard = cache()
        .write()
        .map_err(|_| crate::Error::Internal("holiday year cache lock poisoned".into()))?;
    let entry = guard
        .entry(key)
        .or_insert_with(|| Arc::clone(&materialized));
    Ok(Arc::clone(entry))
}

/// Borrow cached `YearBits` for `(cal, year)` via a 4-slot thread-local cache
/// backed by the process-wide `RwLock<FxHashMap<YearKey, Arc<YearBits>>>`.
///
/// Zero atomic RMWs and zero `YearBits` copies on thread-local hits.
#[inline]
fn with_year_bits<R>(
    cal: &Calendar,
    year: i32,
    f: impl FnOnce(&YearBits) -> R,
) -> crate::Result<R> {
    let key = YearKey::from_calendar(cal, year);
    let mut f = Some(f);
    if let Ok(Some(res)) = LOCAL_YEAR_CACHE.try_with(|cell| {
        let local = cell.try_borrow().ok()?;
        for entry in local.entries.iter().flatten() {
            if entry.0 == key {
                return f.take().map(|cb| cb(&entry.1));
            }
        }
        None
    }) {
        return Ok(res);
    }

    let arc = fetch_or_materialize_global(cal, year, key)?;

    let _ = LOCAL_YEAR_CACHE.try_with(|cell| {
        if let Ok(mut local) = cell.try_borrow_mut() {
            let slot = local.next_evict;
            local.entries[slot] = Some((key, Arc::clone(&arc)));
            local.next_evict = (slot + 1) % LOCAL_CACHE_SLOTS;
        }
    });

    let Some(cb) = f.take() else {
        return Err(crate::Error::Internal(
            "year cache closure consumed unexpectedly".into(),
        ));
    };
    Ok(cb(&arc))
}

/// Holiday lookup via the year bitset. Caller must keep `date` inside
/// [`BASE_YEAR`, `END_YEAR`].
#[inline]
pub(super) fn is_holiday_cached(cal: &Calendar, date: Date) -> crate::Result<bool> {
    let ordinal = date.ordinal();
    with_year_bits(cal, date.year(), |bits| bits.is_holiday(ordinal))
}

/// Returns `(business_day_mask, last_ordinal)` for `cal` in `year` from cache.
///
/// Releases all TLS/lock borrows before returning so joint calendars can query
/// multiple members sequentially with zero re-entrancy.
#[inline]
pub(super) fn year_business_day_mask(cal: &Calendar, year: i32) -> crate::Result<([u64; 6], u16)> {
    with_year_bits(cal, year, |bits| (bits.business_day, bits.last_ordinal))
}

/// Count set bits in `bits` for 1-based half-open ordinal interval
/// `[from_inclusive, to_exclusive)`.
///
/// Padding bits above `last_ordinal` in `bits` are zero.
#[inline]
pub(super) fn count_bits_in_range(bits: &[u64; 6], from_inclusive: u16, to_exclusive: u16) -> u16 {
    if from_inclusive == 0 || to_exclusive <= from_inclusive {
        return 0;
    }
    let lo = usize::from(from_inclusive - 1);
    let hi_inc = usize::from(to_exclusive - 2).min(365);
    let first_word = lo / 64;
    let first_bit = lo % 64;
    let last_word = hi_inc / 64;
    let last_bit = hi_inc % 64;

    let start_mask = u64::MAX << first_bit;
    let end_mask = u64::MAX >> (63 - last_bit);

    if first_word == last_word {
        return (bits[first_word] & start_mask & end_mask).count_ones() as u16;
    }

    let mut count = (bits[first_word] & start_mask).count_ones();
    for &word in &bits[(first_word + 1)..last_word] {
        count += word.count_ones();
    }
    count += (bits[last_word] & end_mask).count_ones();
    count as u16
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

/// Business days for a built-in composite calendar in `[start, end)` when
/// `start..last` lies inside `[BASE_YEAR, END_YEAR]`.
///
/// Uses TLS for single-year spans and a single shared read lock for multi-year
/// spans so 10y+ counts incur zero `Arc` refcount churn and zero TLS thrashing.
/// Returns `Ok(None)` if any member year cannot be materialized so callers can
/// fall back to day-by-day scanning.
pub(super) fn count_joint_business_days_cached(
    members: &[&Calendar],
    start: Date,
    end: Date,
) -> crate::Result<Option<i32>> {
    let last = end - Duration::days(1);
    let start_year = start.year();
    let last_year = last.year();
    let end_year = end.year();

    if start_year == last_year {
        let mut combined = [u64::MAX; 6];
        let mut last_ordinal = 0_u16;
        for member in members {
            let Ok((mask, member_last_ord)) = year_business_day_mask(member, start_year) else {
                return Ok(None);
            };
            for (acc, m) in combined.iter_mut().zip(mask) {
                *acc &= m;
            }
            last_ordinal = member_last_ord;
        }
        let to_exclusive = if start_year == end_year {
            end.ordinal()
        } else {
            last_ordinal.saturating_add(1)
        };
        return Ok(Some(i32::from(count_bits_in_range(
            &combined,
            start.ordinal(),
            to_exclusive,
        ))));
    }

    let mut total = 0_i32;
    let mut year = start_year;
    while year <= last_year {
        let guard = cache()
            .read()
            .map_err(|_| crate::Error::Internal("holiday year cache lock poisoned".into()))?;
        let mut missing: Option<(&Calendar, YearKey)> = None;
        while year <= last_year {
            let mut combined = [u64::MAX; 6];
            let mut last_ordinal = 0_u16;
            for &member in members {
                let key = YearKey::from_calendar(member, year);
                if let Some(bits) = guard.get(&key) {
                    for (acc, &m) in combined.iter_mut().zip(&bits.business_day) {
                        *acc &= m;
                    }
                    last_ordinal = bits.last_ordinal;
                } else {
                    missing = Some((member, key));
                    break;
                }
            }
            if missing.is_some() {
                break;
            }
            let from = if year == start_year {
                start.ordinal()
            } else {
                1
            };
            let to_exclusive = if year == end_year {
                end.ordinal()
            } else {
                last_ordinal.saturating_add(1)
            };
            total += i32::from(count_bits_in_range(&combined, from, to_exclusive));
            year += 1;
        }
        drop(guard);
        if let Some((member, key)) = missing
            && fetch_or_materialize_global(member, year, key).is_err()
        {
            return Ok(None);
        }
    }
    Ok(Some(total))
}

/// Business days in `[start, end)` using per-year prefix sums when the
/// half-open interval lies inside the cache year range, or fresh uncached
/// per-year materialization for longer spans outside [`BASE_YEAR`, `END_YEAR`].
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

    let start_year = start.year();
    let last_year = last.year();
    let end_year = end.year();

    if start_year < BASE_YEAR || last_year > END_YEAR {
        if (end - start).whole_days() < 14 {
            return count_business_days_by_scan(cal, start, end);
        }
        // Uncached fresh per-year evaluation (never inserts into CACHE or TLS).
        let mut total = 0_i32;
        for year in start_year..=last_year {
            let Ok(bits) = materialize(cal, year) else {
                return count_business_days_by_scan(cal, start, end);
            };
            let from = if year == start_year {
                start.ordinal()
            } else {
                1
            };
            let to_exclusive = if year == end_year {
                end.ordinal()
            } else {
                bits.last_ordinal.saturating_add(1)
            };
            total += i32::from(bits.count_range(from, to_exclusive));
        }
        return Ok(total);
    }

    if start_year == last_year {
        let from = start.ordinal();
        let Ok(year_count) = with_year_bits(cal, start_year, |bits| {
            let to_exclusive = if start_year == end_year {
                end.ordinal()
            } else {
                bits.last_ordinal.saturating_add(1)
            };
            bits.count_range(from, to_exclusive)
        }) else {
            return count_business_days_by_scan(cal, start, end);
        };
        return Ok(i32::from(year_count));
    }

    // Multi-year span: hold one shared read lock across all cached years to
    // avoid TLS eviction thrashing and per-year Arc refcount atomics.
    let mut total = 0_i32;
    let mut year = start_year;
    while year <= last_year {
        let guard = cache()
            .read()
            .map_err(|_| crate::Error::Internal("holiday year cache lock poisoned".into()))?;
        let mut missing_key: Option<YearKey> = None;
        while year <= last_year {
            let key = YearKey::from_calendar(cal, year);
            let Some(bits) = guard.get(&key) else {
                missing_key = Some(key);
                break;
            };
            let from = if year == start_year {
                start.ordinal()
            } else {
                1
            };
            let to_exclusive = if year == end_year {
                end.ordinal()
            } else {
                bits.last_ordinal.saturating_add(1)
            };
            total += i32::from(bits.count_range(from, to_exclusive));
            year += 1;
        }
        drop(guard);
        if let Some(key) = missing_key
            && fetch_or_materialize_global(cal, year, key).is_err()
        {
            // A published session or a routine weekend has a definite state
            // even if a different date prevents building this whole year.
            return count_business_days_by_scan(cal, start, end);
        }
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

    #[test]
    fn year_bits_match_rule_scan_for_high_rule_calendars() {
        for (cal, years) in [
            (&SSE, [2024, 2025, 2026]),
            (&BSE, [2024, 2025, 2026]),
            (&NYSE, [2024, 2025, 2028]),
            (&TARGET2, [2024, 2025, 2028]),
        ] {
            for year in years {
                let (bits, _) = year_business_day_mask(cal, year).expect("year mask");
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
                    // Check the public business-day route against the cached mask.
                    let cached = count_bits_in_range(&bits, ordinal, ordinal + 1);
                    assert_eq!(
                        u16::from(cal.is_business_day(d).unwrap()),
                        cached,
                        "{} {d}",
                        cal.id
                    );
                }
            }
        }
        let d_out = date(2028, Month::January, 26);
        assert!(BSE.is_holiday(d_out).is_err());
        assert!(BSE.is_business_day(d_out).is_err());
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
            true,
            &RULES,
            &[(None, None)],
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

    #[test]
    fn count_bits_in_range_matches_prefix_sums_across_word_boundaries() {
        for (cal, year) in [(&NYSE, 2024), (&NYSE, 2025), (&BSE, 2024), (&TARGET2, 2025)] {
            let (mask, last_ord) = year_business_day_mask(cal, year).expect("mask");
            for &from in &[1_u16, 2, 63, 64, 65, 128, 129, 300, last_ord] {
                for &to in &[from, from + 1, 64, 65, 66, 129, 256, last_ord, last_ord + 1] {
                    if to < from || to > last_ord + 1 {
                        continue;
                    }
                    let via_mask = count_bits_in_range(&mask, from, to);
                    let via_prefix =
                        with_year_bits(cal, year, |b| b.count_range(from, to)).expect("prefix");
                    assert_eq!(via_mask, via_prefix, "{} {year} [{from}..{to})", cal.id);
                }
            }
        }
    }
}
