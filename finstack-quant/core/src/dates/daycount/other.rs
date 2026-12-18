//! Actual/fixed and business-day convention implementations.

use time::Date;

use super::DayCountContext;
use crate::InputError;

/// The enclosing calculation period ACT/365L requires.
fn act_365l_period(ctx: DayCountContext<'_>) -> crate::Result<(Date, Date)> {
    ctx.coupon_period.ok_or_else(|| {
        crate::Error::Validation(
            "ACT/365L requires the enclosing coupon_period in DayCountContext".into(),
        )
    })
}

/// Check that ACT/365L's enclosing period is present.
pub(super) fn validate_act_365l_context(ctx: DayCountContext<'_>) -> crate::Result<()> {
    act_365l_period(ctx).map(|_| ())
}

#[cold]
#[inline(never)]
fn act_365l_bounds_err(
    start: Date,
    end: Date,
    coupon_start: Date,
    coupon_end: Date,
) -> crate::Error {
    crate::Error::Validation(format!(
        "ACT/365L accrual {start}..{end} must lie within its coupon_period \
         {coupon_start}..{coupon_end}"
    ))
}

/// Check that `[start, end]` lies within the enclosing ACT/365L period and
/// compute the ACT/365L year fraction.
pub(super) fn year_fraction_act_365l_checked(
    start: Date,
    end: Date,
    ctx: DayCountContext<'_>,
) -> crate::Result<f64> {
    let (coupon_start, coupon_end) = act_365l_period(ctx)?;
    if start < coupon_start || end > coupon_end {
        return Err(act_365l_bounds_err(start, end, coupon_start, coupon_end));
    }
    if start == end {
        return Ok(0.0);
    }
    let actual_days = f64::from(end.to_julian_day() - start.to_julian_day());
    let denominator = if time::util::is_leap_year(coupon_end.year()) {
        366.0
    } else {
        365.0
    };
    Ok(actual_days / denominator)
}

#[inline]
const fn leap_years_up_to(y: i64) -> i64 {
    y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400)
}

#[inline]
fn feb29_up_to(d: Date) -> i64 {
    let y = i64::from(d.year());
    let last_year = if d.ordinal() >= 60 { y } else { y - 1 };
    leap_years_up_to(last_year)
}

/// Count February 29 dates falling in the interval `(start, end]` (exclusive of
/// start, inclusive of end) in O(1) time.
#[inline]
fn count_feb_29_in_interval(start: Date, end: Date) -> i64 {
    feb29_up_to(end) - feb29_up_to(start)
}

// NL/365 helper
/// Calculate year fraction for NL/365 (Actual/365 No Leap).
///
/// Counts actual days in `(start, end]` excluding any February 29, divided by
/// a fixed 365-day year. Precondition: `start < end`.
#[inline]
pub(super) fn year_fraction_nl_365(start: Date, end: Date) -> f64 {
    let actual_days = i64::from(end.to_julian_day()) - i64::from(start.to_julian_day());
    let leap_days = count_feb_29_in_interval(start, end);
    (actual_days - leap_days) as f64 / 365.0
}

/// Bus/252: business days of the context calendar in `[start, end)` over
/// the basis (252 unless overridden). The context was validated by the
/// caller; a count outside `0..=elapsed days` is an error.
pub(super) fn year_fraction_bus252(
    start: Date,
    end: Date,
    ctx: DayCountContext<'_>,
) -> crate::Result<f64> {
    let cal = ctx.calendar.ok_or(InputError::MissingCalendarForBus252)?;
    let basis = ctx.bus_basis.unwrap_or(252);
    let business_days = cal.count_business_days(start, end)?;
    let elapsed = (end - start).whole_days();
    if business_days < 0 || i64::from(business_days) > elapsed {
        return Err(crate::Error::Internal(format!(
            "calendar counted {business_days} business days in {elapsed} calendar days \
             from {start} to {end}"
        )));
    }
    Ok(f64::from(business_days) / f64::from(basis))
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Month;

    #[test]
    fn nl365_feb29_counts_across_centuries_and_negative_years() {
        // Offline Python calendar.monthrange and calendar.isleap, proleptic
        // Gregorian years -405 through 2404. Each row gives one start date
        // and the exact number of leap days in (start, end] for each later
        // endpoint in order. Include year zero and non-leap centuries.
        let cases: Vec<((i32, u8, u8), Vec<i64>)> =
            serde_json::from_str(include_str!("feb29_intervals.json")).expect("reference counts");
        assert_eq!(cases.len(), 85);
        let endpoints: Vec<_> = cases
            .iter()
            .map(|&((year, month, day), _)| {
                Date::from_calendar_date(year, Month::try_from(month).expect("month"), day)
                    .expect("reference date")
            })
            .collect();
        for (i, (_, counts)) in cases.iter().enumerate() {
            let start = endpoints[i];
            let ends = &endpoints[i + 1..];
            assert_eq!(counts.len(), ends.len());
            for (&end, &expected) in ends.iter().zip(counts) {
                assert_eq!(
                    count_feb_29_in_interval(start, end),
                    expected,
                    "NL/365 ({start}, {end}]"
                );
            }
        }
    }
}
