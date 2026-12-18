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
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Suite {
        cases: Vec<Case>,
    }

    #[derive(Deserialize)]
    struct Case {
        id: String,
        convention: String,
        start_date: String,
        end_date: String,
        #[serde(default)]
        end_is_termination_date: Option<bool>,
        expected: Expected,
    }

    #[derive(Deserialize)]
    struct Expected {
        #[serde(default)]
        days: Option<i64>,
    }

    fn parse_date(s: &str) -> Date {
        let mut parts = s.split('-');
        let y: i32 = parts.next().unwrap().parse().unwrap();
        let m: u8 = parts.next().unwrap().parse().unwrap();
        let d: u8 = parts.next().unwrap().parse().unwrap();
        Date::from_calendar_date(y, Month::try_from(m).unwrap(), d).unwrap()
    }

    // Read daycount_quantlib.json directly so all expected.days values stay
    // continuously enforced against the QuantLib fixture without drift.
    #[test]
    fn quantlib_synthetic_days() {
        use Thirty360Variant::{European, IsdaBondBasis, Italian, UsEom};
        let suite: Suite = serde_json::from_str(include_str!(
            "../../../tests/golden/data/daycount_quantlib.json"
        ))
        .expect("parse daycount_quantlib.json");
        let mut checked = 0usize;
        for case in suite.cases {
            if !case.convention.starts_with("30") {
                continue;
            }
            let expected = case
                .expected
                .days
                .unwrap_or_else(|| panic!("{} missing expected.days", case.id));
            let start = parse_date(&case.start_date);
            let end = parse_date(&case.end_date);
            let actual = match case.convention.as_str() {
                "30_360" => thirty_360_days(start, end, UsEom),
                "30_360_isda" => thirty_360_days(start, end, IsdaBondBasis),
                "30e_360" => thirty_360_days(start, end, European),
                "30_360_it" => thirty_360_days(start, end, Italian),
                "30e_360_isda" => thirty_e_360_isda_days(
                    start,
                    end,
                    case.end_is_termination_date
                        .expect("30e_360_isda requires end_is_termination_date"),
                ),
                other => panic!("unexpected 30/360 convention {other}"),
            };
            assert_eq!(actual, expected, "case {}", case.id);
            checked += 1;
        }
        assert_eq!(checked, 18);
    }
}
