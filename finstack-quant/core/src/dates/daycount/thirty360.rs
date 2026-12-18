//! 30/360 synthetic-day kernels behind [`DayCount`](crate::dates::DayCount).
//!
//! Every variant counts `N = 360(Y₂-Y₁) + 30(M₂-M₁) + D₂' - D₁'` exactly in
//! `i64` (it cannot overflow over the supported `Date` range) and differs only
//! in the day adjustments. These are implementation details: the public
//! interval semantics (validation, equal dates, reversal) belong to
//! [`DayCount::year_fraction`](crate::dates::DayCount::year_fraction) and
//! [`DayCount::signed_year_fraction`](crate::dates::DayCount::signed_year_fraction).

use time::{Date, Month};

/// Day adjustments of the 30/360 conventions without a termination input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Thirty360Variant {
    /// Fixed US 30U/360 EOM: paired February month-end adjustment.
    UsEom,
    /// ISDA 2006 §4.16(f) bond basis: no February month-end rule.
    IsdaBondBasis,
    /// ISDA 2006 §4.16(g) 30E/360 (European).
    European,
    /// QuantLib `Thirty360::Italian`.
    Italian,
}

/// `N = 360(Y₂-Y₁) + 30(M₂-M₁) + (D₂' - D₁')` from already-decoded calendar fields.
#[inline]
fn synthetic_days_ymd(y1: i32, m1: Month, d1_adj: u8, y2: i32, m2: Month, d2_adj: u8) -> i64 {
    360 * (i64::from(y2) - i64::from(y1))
        + 30 * (i64::from(m2 as u8) - i64::from(m1 as u8))
        + (i64::from(d2_adj) - i64::from(d1_adj))
}

/// Whether `(y, m, d)` is the last day of February (28 or 29).
#[inline]
fn is_last_day_of_february(y: i32, m: Month, d: u8) -> bool {
    m == Month::February && d == m.length(y)
}

/// Synthetic day count of the forward interval `[start, end)` under `variant`.
pub(super) fn thirty_360_days(start: Date, end: Date, variant: Thirty360Variant) -> i64 {
    let (y1, m1, d1) = start.to_calendar_date();
    let (y2, m2, d2) = end.to_calendar_date();
    let (d1_adj, d2_adj) = match variant {
        Thirty360Variant::UsEom => {
            // Day 31 or February month-end start becomes 30; day 31 end becomes
            // 30 after an adjusted-30 start; February month-end end becomes 30
            // when the start is also February month-end.
            let start_feb_eom = is_last_day_of_february(y1, m1, d1);
            let d1_adj = if d1 == 31 || start_feb_eom { 30 } else { d1 };
            let d2_adj = if (d2 == 31 && d1_adj == 30)
                || (start_feb_eom && is_last_day_of_february(y2, m2, d2))
            {
                30
            } else {
                d2
            };
            (d1_adj, d2_adj)
        }
        Thirty360Variant::IsdaBondBasis => {
            let d1_adj = d1.min(30);
            let d2_adj = if d2 == 31 && d1_adj == 30 { 30 } else { d2 };
            (d1_adj, d2_adj)
        }
        Thirty360Variant::European => (d1.min(30), d2.min(30)),
        Thirty360Variant::Italian => {
            let d1_adj = if d1 == 31 || (m1 == Month::February && d1 > 27) {
                30
            } else {
                d1
            };
            let d2_adj = if d2 == 31 || (m2 == Month::February && d2 > 27) {
                30
            } else {
                d2
            };
            (d1_adj, d2_adj)
        }
    };
    synthetic_days_ymd(y1, m1, d1_adj, y2, m2, d2_adj)
}

/// Synthetic day count of the forward interval `[start, end)` under 30E/360
/// ISDA (ISDA 2006 §4.16(h)).
///
/// The start becomes 30 when it is the last day of its month. The end becomes
/// 30 when it is day 31, or the last day of February unless
/// `end_is_termination_date` (the end is the contractual termination date).
pub(super) fn thirty_e_360_isda_days(start: Date, end: Date, end_is_termination_date: bool) -> i64 {
    let (y1, m1, d1) = start.to_calendar_date();
    let (y2, m2, d2) = end.to_calendar_date();
    let d1_adj = if d1 == m1.length(y1) { 30 } else { d1 };
    let d2_adj = if d2 == 31 || (!end_is_termination_date && is_last_day_of_february(y2, m2, d2)) {
        30
    } else {
        d2
    };
    synthetic_days_ymd(y1, m1, d1_adj, y2, m2, d2_adj)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    // Exact dayCount outputs from the 18 30/360 cases in daycount_quantlib.json.
    // Keep the integer checks here, where the production kernels are visible.
    #[test]
    fn quantlib_synthetic_days() {
        use Thirty360Variant::{European, IsdaBondBasis, Italian, UsEom};
        for (start, end, variant, expected) in [
            (date!(2025 - 02 - 28), date!(2025 - 03 - 31), UsEom, 30),
            (date!(2024 - 02 - 29), date!(2024 - 03 - 31), UsEom, 30),
            (date!(2025 - 02 - 27), date!(2025 - 03 - 31), UsEom, 34),
            (date!(2024 - 02 - 28), date!(2025 - 02 - 28), UsEom, 360),
            (date!(2024 - 02 - 29), date!(2025 - 02 - 28), UsEom, 360),
            (date!(2025 - 01 - 31), date!(2025 - 02 - 28), UsEom, 28),
            (date!(2025 - 01 - 15), date!(2025 - 03 - 31), UsEom, 76),
            (
                date!(2025 - 02 - 28),
                date!(2025 - 03 - 31),
                IsdaBondBasis,
                33,
            ),
            (
                date!(2025 - 01 - 31),
                date!(2025 - 03 - 31),
                IsdaBondBasis,
                60,
            ),
            (
                date!(2024 - 02 - 29),
                date!(2025 - 02 - 28),
                IsdaBondBasis,
                359,
            ),
            (date!(2025 - 02 - 28), date!(2025 - 03 - 31), European, 32),
            (date!(2025 - 01 - 15), date!(2025 - 03 - 31), European, 75),
            (date!(2025 - 01 - 31), date!(2025 - 02 - 28), Italian, 30),
            (date!(2024 - 02 - 29), date!(2024 - 03 - 31), Italian, 30),
        ] {
            assert_eq!(
                thirty_360_days(start, end, variant),
                expected,
                "{start} to {end} under {variant:?}"
            );
        }
        for (start, end, termination, expected) in [
            (date!(2011 - 08 - 31), date!(2012 - 02 - 29), false, 180),
            (date!(2011 - 08 - 31), date!(2012 - 02 - 29), true, 179),
            (date!(2011 - 01 - 28), date!(2011 - 02 - 28), true, 30),
            (date!(2025 - 01 - 15), date!(2025 - 03 - 31), true, 75),
        ] {
            assert_eq!(
                thirty_e_360_isda_days(start, end, termination),
                expected,
                "{start} to {end}, termination={termination}"
            );
        }
    }
}
