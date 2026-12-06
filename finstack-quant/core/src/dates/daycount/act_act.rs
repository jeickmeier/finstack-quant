//! Actual/Actual convention implementations.

use time::{Date, Month};

use super::DayCountContext;
use crate::InputError;
use crate::dates::tenor::{Tenor, TenorUnit};

/// Resolve the nominal period length in months for supported ICMA coupon frequencies.
fn icma_period_months(frequency: Tenor) -> crate::Result<i32> {
    match (frequency.unit(), frequency.count()) {
        (TenorUnit::Months, m @ (1 | 2 | 3 | 4 | 6 | 12)) => Ok(m as i32),
        (TenorUnit::Years, 1) => Ok(12),
        _ => Err(InputError::ActActIsmaUnsupportedFrequency {
            frequency: frequency.to_string(),
        }
        .into()),
    }
}

/// Validate ACT/ACT (ICMA) context and return `(period_months, (period_start, period_end))`.
pub(super) fn validated_act_act_isma(
    ctx: DayCountContext<'_>,
) -> crate::Result<(i32, (Date, Date))> {
    let frequency = ctx
        .frequency
        .ok_or(InputError::MissingFrequencyForActActIsma)?;
    let period_months = icma_period_months(frequency)?;
    let (period_start, period_end) = ctx
        .coupon_period
        .ok_or(InputError::MissingCouponPeriodForActActIsma)?;
    if period_start >= period_end {
        return Err(InputError::InvalidDateRange.into());
    }

    let (ps_y, ps_m, ps_d) = period_start.to_calendar_date();
    let (pe_y, pe_m, pe_d) = period_end.to_calendar_date();
    let month_span = (pe_y - ps_y) * 12 + (i32::from(u8::from(pe_m)) - i32::from(u8::from(ps_m)));
    let shares_nominal_grid = month_span == period_months
        && (ps_d.min(pe_m.length(pe_y)) == pe_d
            || pe_d.min(ps_m.length(ps_y)) == ps_d
            || (crate::dates::is_imm_date(period_start) && crate::dates::is_imm_date(period_end)));
    if !shares_nominal_grid {
        return Err(crate::Error::Validation(
            "ACT/ACT ISMA coupon_period endpoints must share one unadjusted nominal month grid of frequency"
                .to_string(),
        ));
    }

    Ok((period_months, (period_start, period_end)))
}

/// ACT/ACT (ISDA): the integer count of complete calendar years between the
/// two partial years, plus at most two partial-year fractions (days over that
/// year's 365 or 366). Precondition: `start < end`.
pub(super) fn year_fraction_act_act_isda(start: Date, end: Date) -> f64 {
    let start_year = start.year();
    let end_year = end.year();
    let year_days = |year: i32| f64::from(time::util::days_in_year(year));
    if start_year == end_year {
        return f64::from(i32::from(end.ordinal()) - i32::from(start.ordinal()))
            / year_days(start_year);
    }
    // Days in `[start, Jan 1 of the next year)` and `[Jan 1 of end's year, end)`;
    // the ordinal arithmetic needs no out-of-range January 1 date.
    let start_days =
        i32::from(time::util::days_in_year(start_year)) - i32::from(start.ordinal()) + 1;
    let end_days = i32::from(end.ordinal()) - 1;
    let complete_years = end_year - start_year - 1;
    f64::from(complete_years)
        + f64::from(start_days) / year_days(start_year)
        + f64::from(end_days) / year_days(end_year)
}

#[cold]
#[inline(never)]
fn act_act_isma_bounds_err(
    start: Date,
    end: Date,
    period_start: Date,
    period_end: Date,
) -> crate::Error {
    crate::Error::Validation(format!(
        "ACT/ACT ISMA accrual [{start}, {end}] must lie within coupon_period [{period_start}, {period_end}]"
    ))
}

/// Validate ACT/ACT (ICMA) context and interval and compute the single-period year fraction.
pub(super) fn year_fraction_act_act_isma_checked(
    start: Date,
    end: Date,
    ctx: DayCountContext<'_>,
) -> crate::Result<f64> {
    let (period_months, (period_start, period_end)) = validated_act_act_isma(ctx)?;
    if start < period_start || end > period_end {
        return Err(act_act_isma_bounds_err(
            start,
            end,
            period_start,
            period_end,
        ));
    }
    if start == end {
        return Ok(0.0);
    }
    let actual_days = f64::from(end.to_julian_day() - start.to_julian_day());
    let period_days = f64::from(period_end.to_julian_day() - period_start.to_julian_day());
    let coupons_per_year = f64::from(12 / period_months);
    Ok(actual_days / (coupons_per_year * period_days))
}

/// Check ACT/ACT (ICMA) context: both an ICMA coupon frequency in
/// `{1M, 2M, 3M, 4M, 6M, 12M, 1Y}` and a single unadjusted nominal
/// `coupon_period` of that frequency are required.
pub(super) fn validate_act_act_isma_context(ctx: DayCountContext<'_>) -> crate::Result<()> {
    validated_act_act_isma(ctx).map(|_| ())
}

#[inline]
fn afb_year_anchor(y: i32, m_e: Month, d_e: u8) -> Date {
    let d = if m_e == Month::February && d_e >= 28 {
        Month::February.length(y)
    } else {
        d_e
    };
    // `y` is always within `[start.year(), end.year()]` and `d <= m_e.length(y)`.
    Date::from_calendar_date(y, m_e, d).unwrap_or(Date::MIN)
}

/// True when 29 February lies in `[start, residual_end)` where `residual_end.year() <= start.year() + 1`.
#[inline]
fn feb29_in_half_open_short(start: Date, residual_end: Date) -> bool {
    let y_s = start.year();
    let y_r = residual_end.year();
    if time::util::is_leap_year(y_s) {
        start.ordinal() <= 60 && (y_r > y_s || residual_end.ordinal() > 60)
    } else {
        y_r > y_s && time::util::is_leap_year(y_r) && residual_end.ordinal() > 60
    }
}

/// ACT/ACT AFB (Association Française des Banques / Actual/Actual Euro).
///
/// QuantLib `ActualActual::AFB`: compute whole years backwards from `end` in
/// O(1) time (preserving leap-day alignment where a backward step landing on
/// 28 February of a leap year bumps to 29 February), then divide the residual
/// actual days by 366 if 29 February lies in `[start, residual_end)`, else 365.
/// Precondition: `start < end`.
pub(super) fn year_fraction_act_act_afb(start: Date, end: Date) -> f64 {
    let y_s = start.year();
    let (y_e, m_e, d_e) = end.to_calendar_date();
    let k_max = y_e - y_s;
    let (whole_years, residual_end) = if k_max == 0 {
        (0_u32, end)
    } else {
        let cand = afb_year_anchor(y_s, m_e, d_e);
        if cand >= start {
            (k_max as u32, cand)
        } else if k_max == 1 {
            (0_u32, end)
        } else {
            ((k_max - 1) as u32, afb_year_anchor(y_s + 1, m_e, d_e))
        }
    };

    let days = (residual_end - start).whole_days() as f64;
    let den = if feb29_in_half_open_short(start, residual_end) {
        366.0
    } else {
        365.0
    };
    f64::from(whole_years) + days / den
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::date_extensions::DateExt;

    fn reference_act_act_afb(start: Date, end: Date) -> f64 {
        let mut residual_end = end;
        let mut whole_years: u32 = 0;

        while let Ok(mut candidate) = residual_end.add_months(-12) {
            if candidate.month() == Month::February
                && candidate.day() == 28
                && time::util::is_leap_year(candidate.year())
            {
                candidate += time::Duration::days(1);
            }
            if candidate >= start {
                whole_years += 1;
                residual_end = candidate;
            } else {
                break;
            }
        }

        let mut has_feb29 = false;
        for year in start.year()..=residual_end.year() {
            if time::util::is_leap_year(year)
                && let Ok(feb_29) = Date::from_calendar_date(year, Month::February, 29)
                && feb_29 >= start
                && feb_29 < residual_end
            {
                has_feb29 = true;
                break;
            }
        }
        let days = (residual_end - start).whole_days() as f64;
        f64::from(whole_years) + days / if has_feb29 { 366.0 } else { 365.0 }
    }

    #[test]
    fn o1_act_act_afb_matches_reference_across_leap_and_century_boundaries() {
        let years = [
            1996, 1999, 2000, 2001, 2020, 2023, 2024, 2025, 2099, 2100, 2101, 2104, 2105,
        ];
        let mut dates = Vec::new();
        for y in years {
            for &(m, d) in &[
                (Month::January, 1),
                (Month::February, 27),
                (Month::February, 28),
                (Month::February, 29),
                (Month::March, 1),
                (Month::December, 31),
            ] {
                if let Ok(dt) = Date::from_calendar_date(y, m, d) {
                    dates.push(dt);
                }
            }
        }
        for (i, &start) in dates.iter().enumerate() {
            for &end in &dates[i + 1..] {
                let fast = year_fraction_act_act_afb(start, end);
                let slow = reference_act_act_afb(start, end);
                assert_eq!(
                    fast.to_bits(),
                    slow.to_bits(),
                    "AFB mismatch for {start}..{end}: fast={fast}, slow={slow}"
                );
            }
        }
    }
}
