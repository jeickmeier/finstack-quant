//! Canonical text for timestamp entries of key columns.
//!
//! Key columns (`entity`, `order`, `time_key`, `groups`) are opaque strings
//! ordered lexicographically. A timestamp only sorts chronologically as text
//! when every entry uses one timezone and one fixed precision, so hosts that
//! accept native timestamp objects format them here instead of inventing
//! their own spelling.

use finstack_quant_core::{Error, Result};
use time::{OffsetDateTime, PrimitiveDateTime, UtcOffset};

/// Keys sort chronologically only while every year has exactly four digits.
fn out_of_range() -> Error {
    Error::Validation("timestamp keys support years 0001 through 9999".into())
}

/// Order key for a timezone-naive timestamp: wall time at nanosecond precision.
///
/// Produces `YYYY-MM-DDTHH:MM:SS.fffffffff` (always nine fractional digits),
/// so naive keys of one column sort chronologically as strings.
///
/// # Arguments
///
/// * `datetime` - Naive wall-clock timestamp in years 0001 through 9999; no
///   timezone is assumed or applied.
///
/// # Errors
///
/// Returns a validation error for a year outside 0001 through 9999, where
/// text order would stop following time order.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::dates::Date;
/// use time::{Month, PrimitiveDateTime};
/// use finstack_quant_features::naive_datetime_order_key;
///
/// let date = Date::from_calendar_date(2025, Month::January, 2)?;
/// let at = PrimitiveDateTime::new(date, time::Time::from_hms(9, 30, 0)?);
/// assert_eq!(naive_datetime_order_key(at)?, "2025-01-02T09:30:00.000000000");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn naive_datetime_order_key(datetime: PrimitiveDateTime) -> Result<String> {
    if !(1..=9999).contains(&datetime.year()) {
        return Err(out_of_range());
    }
    Ok(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:09}",
        datetime.year(),
        u8::from(datetime.month()),
        datetime.day(),
        datetime.hour(),
        datetime.minute(),
        datetime.second(),
        datetime.nanosecond()
    ))
}

/// Order key for a timezone-aware timestamp: the UTC instant at nanosecond
/// precision with a `+00:00` suffix.
///
/// Aware timestamps in any offset normalize to UTC, so equal instants give
/// equal keys and keys sort chronologically as strings. Do not mix aware and
/// naive keys in one column: they do not order against each other.
///
/// # Arguments
///
/// * `datetime` - Timezone-aware timestamp; converted to UTC before
///   formatting.
///
/// # Errors
///
/// Returns a validation error when the UTC instant falls outside years 0001
/// through 9999, which an offset can cause for a wall time inside them.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::dates::Date;
/// use time::{Month, PrimitiveDateTime};
/// use finstack_quant_features::datetime_order_key;
///
/// let date = Date::from_calendar_date(2025, Month::January, 2)?;
/// let wall = PrimitiveDateTime::new(date, time::Time::from_hms(9, 30, 0)?);
/// let at = wall.assume_offset(time::UtcOffset::from_hms(1, 0, 0)?);
/// assert_eq!(datetime_order_key(at)?, "2025-01-02T08:30:00.000000000+00:00");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn datetime_order_key(datetime: OffsetDateTime) -> Result<String> {
    let utc = datetime
        .checked_to_offset(UtcOffset::UTC)
        .ok_or_else(out_of_range)?;
    let wall = naive_datetime_order_key(PrimitiveDateTime::new(utc.date(), utc.time()))?;
    Ok(format!("{wall}+00:00"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::ErrorKind;
    use finstack_quant_core::dates::Date;
    use time::{Month, Time};

    fn wall(year: i32, month: Month, day: u8, hour: u8, nanos: u32) -> PrimitiveDateTime {
        PrimitiveDateTime::new(
            Date::from_calendar_date(year, month, day).unwrap(),
            Time::from_hms_nano(hour, 5, 7, nanos).unwrap(),
        )
    }

    fn at_offset(wall: PrimitiveDateTime, hours: i8) -> OffsetDateTime {
        wall.assume_offset(UtcOffset::from_hms(hours, 0, 0).unwrap())
    }

    #[test]
    fn naive_keys_use_fixed_nanosecond_precision() {
        let key = |nanos| naive_datetime_order_key(wall(2025, Month::March, 9, 1, nanos)).unwrap();
        assert_eq!(key(1_000), "2025-03-09T01:05:07.000001000");
        assert!(key(999) < key(1_000));
    }

    #[test]
    fn aware_keys_normalize_to_utc() {
        let utc = "2025-03-09T01:05:07.000000000+00:00";
        for (hour, offset) in [(1, 0), (3, 2)] {
            let at = at_offset(wall(2025, Month::March, 9, hour, 0), offset);
            assert_eq!(datetime_order_key(at).unwrap(), utc);
        }
    }

    #[test]
    fn keys_cover_years_1_through_9999_after_normalization() {
        let first = wall(1, Month::January, 1, 0, 0);
        let last = wall(9999, Month::December, 31, 23, 0);
        assert_eq!(
            naive_datetime_order_key(first).unwrap(),
            "0001-01-01T00:05:07.000000000"
        );
        assert_eq!(
            datetime_order_key(at_offset(last, 1)).unwrap(),
            "9999-12-31T22:05:07.000000000+00:00"
        );
        for (what, result) in [
            (
                "year 0",
                naive_datetime_order_key(wall(0, Month::December, 31, 0, 0)),
            ),
            (
                "year -1",
                naive_datetime_order_key(wall(-1, Month::June, 1, 0, 0)),
            ),
            (
                "before year 1 in UTC",
                datetime_order_key(at_offset(first, 1)),
            ),
            (
                "after year 9999 in UTC",
                datetime_order_key(at_offset(last, -1)),
            ),
        ] {
            assert_eq!(result.expect_err(what).kind(), ErrorKind::Validation);
        }
    }
}
