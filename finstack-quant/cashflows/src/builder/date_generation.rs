//! Date and schedule generation utilities.
//!
//! This module provides functions for generating payment date schedules based on
//! frequency, stub rules, and business day conventions.
//!
//! ## Responsibilities
//!
//! - Generate skeletal periods for the canonical `build_periods` API
//! - Classify compiler periods using contractual stub metadata
//! - Apply business day adjustments using calendars

use super::periods::{BuildPeriodsParams, SchedulePeriod};
use super::specs::{RollRule, ScheduleParams};
#[cfg(test)]
use finstack_quant_core::dates::calendar_by_id_strict;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, GridMode, HolidayCalendar, Schedule, StubKind,
    Tenor, TenorUnit, adjust, is_imm_date, third_wednesday,
};

/// Reject convention combinations that cannot supply an unambiguous ICMA grid.
///
/// # Arguments
///
/// * `start` - Unadjusted contractual start, also the anchor for back stubs.
/// * `end` - Unadjusted contractual end, also the anchor for front stubs.
/// * `stub` - Effective stub convention after resolving an explicit roll grid.
/// * `end_of_month` - Whether intermediate nominal dates roll to month-end.
/// * `day_count` - Coupon accrual convention whose reference-grid requirements are checked.
/// * `roll_rule` - Plain month grid or third-Wednesday IMM grid.
pub(crate) fn validate_accrual_grid(
    start: Date,
    end: Date,
    stub: StubKind,
    end_of_month: bool,
    day_count: DayCount,
    roll_rule: RollRule,
) -> finstack_quant_core::Result<()> {
    if end_of_month && !matches!(roll_rule, RollRule::None) {
        return Err(finstack_quant_core::Error::Validation(
            "end_of_month cannot be combined with an IMM roll grid".into(),
        ));
    }
    if day_count == DayCount::ActActIsma {
        if matches!(roll_rule, RollRule::Imm) {
            return Err(finstack_quant_core::Error::Validation(
                "ACT/ACT ICMA requires a nominal month grid; third-Wednesday IMM accrual is not supported".into(),
            ));
        }
        let anchor = match stub {
            StubKind::ShortFront | StubKind::LongFront => end,
            _ => start,
        };
        if end_of_month && anchor != anchor.end_of_month() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ACT/ACT ICMA end-of-month schedules require the regular grid anchor {anchor} \
                 to be month-end; use a front stub for a month-end maturity or a back stub \
                 for a month-end start"
            )));
        }
    }
    Ok(())
}

/// Step `date` by `sign * tenor` using calendar-clamped month arithmetic.
///
/// Mirrors the stepping used by schedule generation (`add_months` clamps the
/// day-of-month into short months) so regularity checks agree with the
/// generated anchor grid.
fn step_tenor(date: Date, tenor: Tenor, sign: i32) -> Option<Date> {
    match tenor.unit() {
        TenorUnit::Days => {
            let days = i64::from(tenor.count()).checked_mul(i64::from(sign))?;
            date.add_days(days).ok()
        }
        TenorUnit::Weeks => {
            let days = i64::from(tenor.count())
                .checked_mul(7)?
                .checked_mul(i64::from(sign))?;
            date.add_days(days).ok()
        }
        TenorUnit::Months => {
            let months = i32::try_from(tenor.count()).ok()?.checked_mul(sign)?;
            date.add_months(months).ok()
        }
        TenorUnit::Years => {
            let months = i32::try_from(tenor.count())
                .ok()?
                .checked_mul(12)?
                .checked_mul(sign)?;
            date.add_months(months).ok()
        }
    }
}

/// Returns `true` when the accrual span `[accrual_start, accrual_end)` is a
/// regular period of length `frequency`.
///
/// A period is regular when stepping one tenor forward from `accrual_start`
/// lands exactly on `accrual_end`, or stepping one tenor backward from
/// `accrual_end` lands exactly on `accrual_start` (the backward check covers
/// backward-generated schedules whose month-end anchors clamp on the forward
/// step). Used to label genuine stub coupons (`CFKind::Stub`) and to decide
/// whether the period itself can serve as the ACT/ACT ICMA reference period.
pub(crate) fn is_regular_period(accrual_start: Date, accrual_end: Date, frequency: Tenor) -> bool {
    if accrual_start >= accrual_end {
        return false;
    }
    step_tenor(accrual_start, frequency, 1) == Some(accrual_end)
        || step_tenor(accrual_end, frequency, -1) == Some(accrual_start)
}

const MAX_ICMA_GRID_STEPS: i32 = 2_400;

/// Exact zero-based calendar month index (`year * 12 + (month - 1)`).
///
/// Day-of-month clamping (e.g. Jan 31 -> Feb 28/29) and `end_of_month` snapping
/// never change the calendar month index, so `month_index(g(k)) == month_index(anchor) + k * pm`.
#[inline]
const fn month_index(date: Date) -> i64 {
    (date.year() as i64) * 12 + (date.month() as u8 as i64) - 1
}

/// Step `anchor` by `k * period_months`, optionally snapping to month-end.
fn step_nominal_grid(
    anchor: Date,
    period_months: i32,
    k: i32,
    preserve_eom: bool,
) -> finstack_quant_core::Result<Date> {
    if k.abs() > MAX_ICMA_GRID_STEPS {
        return Err(finstack_quant_core::Error::Validation(
            "ACT/ACT ICMA nominal grid traversal exceeded supported range".into(),
        ));
    }
    let months = k.checked_mul(period_months).ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "ACT/ACT ICMA nominal grid month offset overflows".into(),
        )
    })?;
    let shifted = anchor.add_months(months)?;
    Ok(if preserve_eom {
        shifted.end_of_month()
    } else {
        shifted
    })
}

/// Nominal ACT/ACT (ICMA) coupon grid, extended both ways from one coupon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IcmaGrid {
    /// Nominal `(start, end)` of one regular coupon on the grid.
    pub coupon_period: (Date, Date),
    /// Grid date carrying the roll day. Every other grid date is a whole number
    /// of coupons from it, clamped to the length of its own month.
    pub anchor: Date,
}

/// Recover the nominal ACT/ACT (ICMA) coupon grid from unadjusted coupon dates.
///
/// The grid runs through the first date after `as_of`. That date may be a
/// clamped roll: June 30 belongs to both a December 30 and a December 31
/// schedule. The roll day is therefore the latest day of the month among the
/// coupon dates that step back onto the first one. A single remaining date rolls
/// on its own day. Use the contractual schedule instead when it is available.
///
/// # Arguments
///
/// * `day_count` - Bond coupon day-count convention; only
///   [`DayCount::ActActIsma`] yields a grid.
/// * `frequency` - Contractual coupon frequency defining the quasi-coupon grid;
///   week/day frequencies are unsupported by ICMA and yield `None`.
/// * `coupon_dates` - Unadjusted coupon dates in ascending order.
/// * `as_of` - Settlement/valuation date the first coupon must surround.
///
/// # Returns
///
/// `None` for non-ICMA day counts, week/day frequencies, or when no date falls
/// strictly after `as_of`.
pub fn icma_grid_from_dates(
    day_count: DayCount,
    frequency: Tenor,
    coupon_dates: impl IntoIterator<Item = Date>,
    as_of: Date,
) -> Option<IcmaGrid> {
    if day_count != DayCount::ActActIsma {
        return None;
    }
    let months = i32::try_from(frequency.months()?)
        .ok()
        .filter(|&months| months > 0)?;
    let mut dates = coupon_dates.into_iter().filter(|date| *date > as_of);
    let next = dates.next()?;
    let anchor = dates.fold(next, |anchor, date| {
        let steps = month_index(date) - month_index(next);
        let on_grid = steps % i64::from(months) == 0
            && i32::try_from(-steps).is_ok_and(|back| date.add_months(back) == Ok(next));
        if on_grid && date.day() > anchor.day() {
            date
        } else {
            anchor
        }
    });
    let back = i32::try_from(month_index(next) - month_index(anchor)).ok()? - months;
    let previous = anchor.add_months(back).ok()?;
    Some(IcmaGrid {
        coupon_period: (previous, next),
        anchor,
    })
}

/// Compute a year fraction over `[start, end)`, slicing ACT/ACT (ICMA) across
/// multi-period intervals along the quasi-coupon grid.
///
/// For non-ICMA day counts, delegates directly to [`DayCount::year_fraction`].
/// For [`DayCount::ActActIsma`], decomposes `[start, end)` across the
/// consecutive coupons of `grid`.
///
/// # Arguments
///
/// * `day_count` - Day-count convention applied to `[start, end)`.
/// * `frequency` - Optional contractual coupon frequency (required for ACT/ACT ICMA).
/// * `grid` - Nominal coupon grid, required for ACT/ACT ICMA and ignored otherwise.
/// * `start` - Start date (inclusive) of the accrual or discounting interval.
/// * `end` - End date (exclusive) of the accrual or discounting interval (`end >= start`).
pub fn icma_year_fraction(
    day_count: DayCount,
    frequency: Option<Tenor>,
    grid: Option<IcmaGrid>,
    start: Date,
    end: Date,
) -> finstack_quant_core::Result<f64> {
    let context = finstack_quant_core::dates::DayCountContext {
        frequency,
        coupon_period: grid.map(|grid| grid.coupon_period),
        ..finstack_quant_core::dates::DayCountContext::default()
    };
    if day_count == DayCount::ActActIsma {
        let anchor = grid.map(|grid| grid.anchor);
        icma_sliced_year_fraction(start, end, context, Some(false), anchor)
    } else {
        day_count.year_fraction(start, end, context)
    }
}

/// ACT/ACT ICMA quasi-coupon reference anchored on the contractual stub side.
///
/// # Arguments
///
/// * `accrual_start` - Unadjusted coupon start, including any interior program cut.
/// * `accrual_end` - Unadjusted coupon end before payment-date adjustment.
/// * `frequency` - Nominal coupon tenor.
/// * `stub` - Selects the adjacent reference coupon for a plain-grid stub.
/// * `end_of_month` - Whether a plain-grid reference date must retain month-end rolling.
/// * `grid_anchor` - Optional regular schedule anchor (end for front stubs, start otherwise)
///   preserving unclamped roll-day phase across February clamps.
///
/// # Errors
///
/// Returns an error when the reference coupon lies outside the date range.
pub fn icma_coupon_period(
    accrual_start: Date,
    accrual_end: Date,
    frequency: Tenor,
    stub: StubKind,
    end_of_month: bool,
    grid_anchor: Option<Date>,
) -> finstack_quant_core::Result<(Date, Date)> {
    if let (Some(anchor), Some(months_u32)) = (grid_anchor, frequency.months())
        && let Ok(period_months) = i32::try_from(months_u32)
        && period_months > 0
    {
        let anchor_month = month_index(anchor);
        let pm = i64::from(period_months);
        let max_steps = i64::from(MAX_ICMA_GRID_STEPS);
        match stub {
            StubKind::ShortFront | StubKind::LongFront => {
                // Solve `g(k + 1) == accrual_end` for `k in -MAX_ICMA_GRID_STEPS..=-1`
                // (i.e. `j = k + 1` in `-(MAX_ICMA_GRID_STEPS - 1)..=0`) in O(1).
                let delta = month_index(accrual_end) - anchor_month;
                if delta <= 0 {
                    let neg_delta = -delta;
                    let q = neg_delta / pm;
                    let rem = neg_delta % pm;
                    if rem == 0 && q < max_steps {
                        let j = -(q as i32);
                        let g_end = step_nominal_grid(anchor, period_months, j, end_of_month)?;
                        if g_end == accrual_end {
                            let g_start =
                                step_nominal_grid(anchor, period_months, j - 1, end_of_month)?;
                            return Ok((g_start, g_end));
                        }
                        if g_end > accrual_end && q + 1 < max_steps {
                            let _ = step_nominal_grid(anchor, period_months, j - 1, end_of_month)?;
                        }
                    } else if rem != 0 && q + 1 < max_steps {
                        let _ = step_nominal_grid(
                            anchor,
                            period_months,
                            -((q + 1) as i32),
                            end_of_month,
                        )?;
                    }
                }
            }
            _ => {
                // Solve `g(k) == accrual_start` for `k in 0..=MAX_ICMA_GRID_STEPS` in O(1).
                let delta = month_index(accrual_start) - anchor_month;
                if delta >= 0 {
                    let q = delta / pm;
                    let rem = delta % pm;
                    if rem == 0 && q <= max_steps {
                        let k = q as i32;
                        let g_start = step_nominal_grid(anchor, period_months, k, end_of_month)?;
                        if g_start == accrual_start {
                            let g_end =
                                step_nominal_grid(anchor, period_months, k + 1, end_of_month)?;
                            return Ok((g_start, g_end));
                        }
                        if g_start < accrual_start && q < max_steps {
                            let _ = step_nominal_grid(anchor, period_months, k + 1, end_of_month)?;
                        }
                    } else if rem != 0 && q < max_steps {
                        let _ =
                            step_nominal_grid(anchor, period_months, (q + 1) as i32, end_of_month)?;
                    }
                }
            }
        }
    }

    if is_regular_period(accrual_start, accrual_end, frequency) {
        return Ok((accrual_start, accrual_end));
    }
    let roll = |date: Date| {
        if end_of_month {
            date.end_of_month()
        } else {
            date
        }
    };
    let out_of_range = || {
        finstack_quant_core::Error::Validation(format!(
            "the reference coupon of {accrual_start}..{accrual_end} at {frequency} lies outside \
             the date range"
        ))
    };
    match stub {
        StubKind::ShortBack | StubKind::LongBack => Ok((
            accrual_start,
            roll(step_tenor(accrual_start, frequency, 1).ok_or_else(out_of_range)?),
        )),
        _ => Ok((
            roll(step_tenor(accrual_end, frequency, -1).ok_or_else(out_of_range)?),
            accrual_end,
        )),
    }
}

/// Evaluate `DayCount::ActActIsma` across one or more nominal ICMA periods by
/// slicing `[start, end)` on the schedule's nominal quasi-coupon grid so every
/// kernel call receives a single contained nominal `coupon_period`.
pub(crate) fn icma_sliced_year_fraction(
    start: Date,
    end: Date,
    context: finstack_quant_core::dates::DayCountContext<'_>,
    end_of_month_override: Option<bool>,
    grid_anchor_override: Option<Date>,
) -> finstack_quant_core::Result<f64> {
    if start <= end
        && let Some((ref_start, ref_end)) = context.coupon_period
        && ref_start <= start
        && end <= ref_end
    {
        return DayCount::ActActIsma.year_fraction(start, end, context);
    }
    let mut total = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    visit_icma_periods(
        start,
        end,
        context,
        end_of_month_override,
        grid_anchor_override,
        |lo, hi| {
            total.add(DayCount::ActActIsma.year_fraction(
                start.max(lo),
                end.min(hi),
                finstack_quant_core::dates::DayCountContext {
                    coupon_period: Some((lo, hi)),
                    ..context
                },
            )?)
        },
    )?;
    total.get_total()
}

/// Visit the nominal reference periods intersecting an actual coupon interval in date order.
pub(crate) fn visit_icma_periods(
    start: Date,
    end: Date,
    context: finstack_quant_core::dates::DayCountContext<'_>,
    end_of_month_override: Option<bool>,
    grid_anchor_override: Option<Date>,
    mut visit: impl FnMut(Date, Date) -> finstack_quant_core::Result<()>,
) -> finstack_quant_core::Result<()> {
    if start > end {
        return Err(finstack_quant_core::InputError::InvalidDateRange.into());
    }
    DayCount::ActActIsma.validate_context(context)?;
    let (ref_start, ref_end) = context
        .coupon_period
        .ok_or(finstack_quant_core::InputError::MissingCouponPeriodForActActIsma)?;
    if ref_start <= start && end <= ref_end {
        return visit(ref_start, ref_end);
    }
    if start == end {
        return Ok(());
    }

    let frequency = context
        .frequency
        .ok_or(finstack_quant_core::InputError::MissingFrequencyForActActIsma)?;
    let period_months = frequency
        .months()
        .and_then(|m| i32::try_from(m).ok())
        .filter(|&m| m > 0)
        .ok_or_else(
            || finstack_quant_core::InputError::ActActIsmaUnsupportedFrequency {
                frequency: frequency.to_string(),
            },
        )?;

    let preserve_eom = end_of_month_override.unwrap_or_else(|| {
        ref_start == ref_start.end_of_month() && ref_end == ref_end.end_of_month()
    });
    let anchor = grid_anchor_override.unwrap_or(if ref_start.day() >= ref_end.day() {
        ref_start
    } else {
        ref_end
    });

    let q = (month_index(start) - month_index(anchor)).div_euclid(i64::from(period_months));
    let mut k = q.clamp(
        -i64::from(MAX_ICMA_GRID_STEPS) - 1,
        i64::from(MAX_ICMA_GRID_STEPS),
    ) as i32;
    let mut p_start = step_nominal_grid(anchor, period_months, k, preserve_eom)?;
    while p_start > start {
        k -= 1;
        p_start = step_nominal_grid(anchor, period_months, k, preserve_eom)?;
    }
    let mut p_end = step_nominal_grid(anchor, period_months, k + 1, preserve_eom)?;
    while p_end <= start {
        k += 1;
        p_start = p_end;
        p_end = step_nominal_grid(anchor, period_months, k + 1, preserve_eom)?;
    }

    loop {
        visit(p_start, p_end)?;
        if end <= p_end {
            return Ok(());
        }
        k += 1;
        p_start = p_end;
        p_end = step_nominal_grid(anchor, period_months, k + 1, preserve_eom)?;
    }
}

/// Build one skeletal schedule period from raw accrual bounds and payment lag.
///
/// When `adjust_accrual_dates` is set, both accrual boundaries are
/// business-day adjusted (ISDA 2006 §4.10 adjusted Calculation Periods),
/// mirroring [`crate::builder::build_periods`]; the raw bounds are retained
/// as the period's unadjusted anchors either way.
pub(crate) fn build_schedule_period(
    accrual_start: Date,
    accrual_end: Date,
    business_day_convention: BusinessDayConvention,
    payment_lag_days: i32,
    cal: &dyn HolidayCalendar,
    adjust_accrual_dates: bool,
) -> finstack_quant_core::Result<SchedulePeriod> {
    if accrual_start >= accrual_end {
        return Err(finstack_quant_core::Error::Validation(
            "a schedule period requires start strictly before end".into(),
        ));
    }
    let adjusted_end = adjust(accrual_end, business_day_convention, cal)?;
    let adjusted_start = if adjust_accrual_dates {
        adjust(accrual_start, business_day_convention, cal)?
    } else {
        accrual_start
    };
    assemble_period(
        (accrual_start, accrual_end),
        (adjusted_start, adjusted_end),
        payment_lag_days,
        adjust_accrual_dates,
        cal,
    )
}

// Both callers validate raw bounds and lag before adjusting anchors. Schedule
// generation shares each adjusted anchor between its adjacent periods.
fn assemble_period(
    raw_bounds: (Date, Date),
    adjusted_bounds: (Date, Date),
    payment_lag_days: i32,
    adjust_accrual_dates: bool,
    cal: &dyn HolidayCalendar,
) -> finstack_quant_core::Result<SchedulePeriod> {
    let (raw_start, raw_end) = raw_bounds;
    let (adjusted_start, adjusted_end) = adjusted_bounds;
    let payment_date = if payment_lag_days == 0 {
        adjusted_end
    } else {
        adjusted_end.add_business_days(payment_lag_days, cal)?
    };
    let (accrual_start, accrual_end) = if adjust_accrual_dates {
        if adjusted_start >= adjusted_end {
            return Err(finstack_quant_core::Error::Validation(format!(
                "accrual adjustment collapsed period [{raw_start}, {raw_end}) to zero length \
                 (adjusted to [{adjusted_start}, {adjusted_end}))"
            )));
        }
        adjusted_bounds
    } else {
        raw_bounds
    };
    Ok(SchedulePeriod {
        accrual_start,
        accrual_end,
        payment_date,
        reset_date: None,
        accrual_year_fraction: 0.0,
        unadjusted_start: raw_start,
        unadjusted_end: raw_end,
    })
}

/// One contractual period and its original-grid stub classification.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CompiledPeriod {
    pub(crate) period: SchedulePeriod,
    pub(crate) is_stub: bool,
}

impl CompiledPeriod {
    /// Grid date from which full periods continue once this, the last period of
    /// its leg, has ended, and whether the period was cut short of a full one.
    pub(crate) fn grid_resume(&self, schedule: &ScheduleParams) -> (Date, bool) {
        let (start, end) = (self.period.unadjusted_start, self.period.unadjusted_end);
        // A front stub ends on the grid. Every other stub starts on it.
        let ends_on_grid = !self.is_stub
            || match schedule.roll_rule {
                RollRule::Imm => is_imm_date(end),
                RollRule::None => {
                    matches!(schedule.stub, StubKind::ShortFront | StubKind::LongFront)
                }
            };
        if ends_on_grid {
            (end, false)
        } else {
            (start, true)
        }
    }
}

/// Continue a regular coupon grid, returning `start` and `count` later dates.
///
/// Dates are unadjusted: these periods only size a payment and are never paid.
///
/// # Arguments
///
/// * `anchor` - Contractual grid anchor, which keeps the roll day through short months.
/// * `start` - Grid date to continue from.
/// * `schedule` - Frequency, month-end rule and roll rule of the coupon leg.
/// * `count` - Number of periods to generate.
///
/// # Errors
///
/// Returns a validation error when the grid leaves the supported date range.
pub(crate) fn continue_grid(
    anchor: Date,
    start: Date,
    schedule: &ScheduleParams,
    count: usize,
) -> finstack_quant_core::Result<Vec<Date>> {
    let frequency = schedule.frequency;
    let step = |k: usize| -> finstack_quant_core::Result<Date> {
        let out_of_range = || {
            finstack_quant_core::Error::Validation(format!(
                "{count} periods of {frequency} after {start} leave the supported date range"
            ))
        };
        let k = i64::try_from(k).map_err(|_| out_of_range())?;
        let Some(months) = frequency.months() else {
            let days = frequency.days().ok_or_else(out_of_range)?;
            return start.add_days(i64::from(days).checked_mul(k).ok_or_else(out_of_range)?);
        };
        let elapsed = month_index(start) - month_index(anchor);
        let shift = i64::from(months)
            .checked_mul(k)
            .and_then(|offset| offset.checked_add(elapsed))
            .and_then(|total| i32::try_from(total).ok())
            .ok_or_else(out_of_range)?;
        let rolled = anchor.add_months(shift)?;
        match schedule.roll_rule {
            RollRule::Imm => third_wednesday(rolled.month(), rolled.year()),
            RollRule::None if schedule.end_of_month => Ok(rolled.end_of_month()),
            RollRule::None => Ok(rolled),
        }
    };
    let mut dates = vec![start];
    for k in 1..=count {
        dates.push(step(k)?);
    }
    Ok(dates)
}

/// Classify one skeletal period by its unadjusted regularity (ISDA 2006 §4.16(c)).
#[inline]
fn classify_compiled_period(
    period: SchedulePeriod,
    frequency: Tenor,
    roll_rule: RollRule,
) -> CompiledPeriod {
    let start = period.unadjusted_start;
    let end = period.unadjusted_end;
    let is_stub = match roll_rule {
        RollRule::Imm => !is_regular_imm_period(start, end, frequency),
        RollRule::None => !is_regular_period(start, end, frequency),
    };
    CompiledPeriod { period, is_stub }
}

/// An IMM-rolled period is regular when it runs between IMM dates exactly one
/// `frequency` of months apart.
fn is_regular_imm_period(start: Date, end: Date, frequency: Tenor) -> bool {
    is_imm_date(start)
        && is_imm_date(end)
        && frequency
            .months()
            .is_some_and(|months| month_index(end) - month_index(start) == i64::from(months))
}

/// Generate skeletal periods using a pre-resolved holiday calendar and map each
/// period in a single pass without an intermediate adjusted-dates buffer.
pub(crate) fn generate_periods_mapped_with_cal<T>(
    params: &BuildPeriodsParams<'_>,
    cal: &dyn HolidayCalendar,
    mut map: impl FnMut(SchedulePeriod) -> finstack_quant_core::Result<T>,
) -> finstack_quant_core::Result<Vec<T>> {
    let &BuildPeriodsParams {
        start,
        end,
        frequency,
        stub,
        business_day_convention,
        end_of_month,
        payment_lag_days,
        adjust_accrual_dates,
        roll_rule,
        ..
    } = params;
    if payment_lag_days < 0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "payment_lag_days must be non-negative; got {payment_lag_days}"
        )));
    }
    let grid = match (roll_rule, end_of_month) {
        (RollRule::Imm, true) => {
            return Err(finstack_quant_core::Error::Validation(
                "an IMM roll rule cannot also use the end-of-month grid".to_string(),
            ));
        }
        (RollRule::Imm, false) => GridMode::QuarterlyImm,
        (_, true) => GridMode::EndOfMonth,
        (_, false) => GridMode::Natural,
    };
    // Only the raw grid is taken from the core schedule; payment adjustment
    // and lags are applied below with this leg's own calendar, so the core
    // payment series is deliberately unadjusted.
    let schedule = Schedule::builder(start, end)?
        .frequency(frequency)
        .stub_rule(stub)
        .grid(grid)
        .unadjusted()
        .build()?;
    let dates = schedule.get_dates();

    // Share each BDC-adjusted anchor across adjacent periods via a rolling scalar;
    // `dates[0]` is not a payment date.
    let mut prev_adj = if adjust_accrual_dates {
        adjust(dates[0], business_day_convention, cal)?
    } else {
        dates[0]
    };

    let mut out = Vec::with_capacity(dates.len() - 1);
    for raw in dates.windows(2) {
        let next_adj = adjust(raw[1], business_day_convention, cal)?;
        let period = assemble_period(
            (raw[0], raw[1]),
            (prev_adj, next_adj),
            payment_lag_days,
            adjust_accrual_dates,
            cal,
        )?;
        out.push(map(period)?);
        prev_adj = next_adj;
    }

    Ok(out)
}

/// Generate and stub-classify compiled periods in a single pass with a pre-resolved calendar.
pub(crate) fn generate_compiled_periods_with_cal(
    params: &BuildPeriodsParams<'_>,
    cal: &dyn HolidayCalendar,
) -> finstack_quant_core::Result<Vec<CompiledPeriod>> {
    let frequency = params.frequency;
    let roll_rule = params.roll_rule;
    generate_periods_mapped_with_cal(params, cal, |period| {
        Ok(classify_compiled_period(period, frequency, roll_rule))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::{build_periods, build_single_period};
    use time::Month;

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_calendar_date(y, Month::try_from(m).expect("Valid month (1-12)"), day)
            .expect("Valid test date")
    }

    /// Quarterly, unstubbed, Modified Following on `usny` with adjusted
    /// accruals and no lag; tests override the conventions they vary.
    fn window(start: Date, end: Date) -> BuildPeriodsParams<'static> {
        BuildPeriodsParams {
            start,
            end,
            frequency: Tenor::quarterly(),
            stub: StubKind::None,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "usny",
            end_of_month: false,
            day_count: DayCount::Act360,
            payment_lag_days: 0,
            reset_lag_days: None,
            adjust_accrual_dates: true,
            roll_rule: RollRule::None,
        }
    }

    #[test]
    fn adjust_is_idempotent_for_every_convention() {
        let cal = calendar_by_id_strict("usny").expect("usny calendar");
        let conventions = [
            BusinessDayConvention::Unadjusted,
            BusinessDayConvention::Following,
            BusinessDayConvention::ModifiedFollowing,
            BusinessDayConvention::Preceding,
            BusinessDayConvention::ModifiedPreceding,
            BusinessDayConvention::Nearest,
        ];

        let mut date = d(2025, 1, 1);
        let end = d(2026, 1, 1);
        while date < end {
            for business_day_convention in conventions {
                let once = adjust(date, business_day_convention, cal).expect("adjustment succeeds");
                let twice =
                    adjust(once, business_day_convention, cal).expect("adjustment succeeds");
                assert_eq!(
                    once, twice,
                    "adjust must be idempotent for {business_day_convention:?} at {date}"
                );
            }
            date += time::Duration::days(1);
        }
    }

    #[test]
    fn adjusted_accrual_boundaries_are_shared_between_consecutive_periods() {
        for (stub, start, end) in [
            (StubKind::None, d(2025, 1, 31), d(2027, 1, 31)),
            (StubKind::ShortFront, d(2025, 2, 14), d(2027, 1, 31)),
            (StubKind::ShortBack, d(2025, 1, 31), d(2026, 11, 15)),
        ] {
            let periods = build_periods(BuildPeriodsParams {
                stub,
                end_of_month: true,
                ..window(start, end)
            })
            .expect("schedule builds");

            assert!(periods.len() >= 2, "need multiple periods for {stub:?}");
            for pair in periods.windows(2) {
                assert_eq!(
                    pair[0].accrual_end, pair[1].accrual_start,
                    "adjusted boundaries must be shared ({stub:?})"
                );
            }
        }
    }

    #[test]
    fn payment_date_equals_adjusted_accrual_end_without_lag() {
        let periods = build_periods(BuildPeriodsParams {
            end_of_month: true,
            ..window(d(2025, 1, 31), d(2027, 1, 31))
        })
        .expect("schedule builds");

        assert!(!periods.is_empty());
        for period in &periods {
            assert_eq!(
                period.payment_date, period.accrual_end,
                "zero-lag payment date must equal the adjusted accrual end"
            );
        }
    }

    #[test]
    fn generate_periods_errors_on_unknown_calendar() {
        let error = build_periods(BuildPeriodsParams {
            calendar_id: "NOT_A_CAL",
            business_day_convention: BusinessDayConvention::Following,
            adjust_accrual_dates: false,
            ..window(d(2025, 1, 1), d(2025, 4, 1))
        })
        .expect_err("unknown calendar");
        assert!(
            error.to_string().to_ascii_uppercase().contains("NOT_A_CAL"),
            "{error}"
        );
    }

    #[test]
    fn compiler_classifies_scheduled_dates_before_business_day_adjustment() {
        let calendar = calendar_by_id_strict("weekends_only").expect("calendar");
        // ISDA 2006 §4.16(c). Both regular grids span two half-years.
        // The short front adds a five-day initial coupon.
        let regular = BuildPeriodsParams {
            frequency: Tenor::semi_annual(),
            calendar_id: "weekends_only",
            business_day_convention: BusinessDayConvention::Following,
            adjust_accrual_dates: false,
            ..window(d(2025, 1, 15), d(2026, 1, 15))
        };
        let adjusted = BuildPeriodsParams {
            frequency: Tenor::semi_annual(),
            calendar_id: "weekends_only",
            ..window(d(2025, 1, 4), d(2026, 1, 4))
        };
        let short_front = BuildPeriodsParams {
            start: d(2025, 1, 10),
            stub: StubKind::ShortFront,
            ..regular
        };
        for (params, expected) in [
            (
                regular,
                &[(d(2025, 7, 15), false), (d(2026, 1, 15), false)][..],
            ),
            (
                adjusted,
                &[(d(2025, 7, 4), false), (d(2026, 1, 5), false)][..],
            ),
            (
                short_front,
                &[
                    (d(2025, 1, 15), true),
                    (d(2025, 7, 15), false),
                    (d(2026, 1, 15), false),
                ][..],
            ),
        ] {
            let compiled =
                generate_compiled_periods_with_cal(&params, calendar).expect("compiled periods");
            assert_eq!(compiled.len(), expected.len());
            for (entry, &(payment, stub)) in compiled.iter().zip(expected) {
                assert_eq!((entry.period.payment_date, entry.is_stub), (payment, stub));
            }
        }
    }

    #[test]
    fn explicit_periods_match_generated_periods_across_adjustments_and_lags() {
        // QuantLib 1.43 month-end controls. WeekendsOnly and US Settlement
        // calendars, two-business-day resets and Actual360 fractions. The
        // 1e-15 bound allows binary conversion of the serialized fraction.
        #[derive(serde::Deserialize)]
        struct Case<'a> {
            calendar: &'a str,
            convention: BusinessDayConvention,
            adjust: bool,
            lag: i32,
            periods: Vec<(Date, Date, Date, Date, Date, Date, f64)>,
        }
        let cases: Vec<Case<'_>> =
            serde_json::from_str(include_str!("tests/adjusted_periods.json"))
                .expect("month-end controls");
        assert_eq!(cases.len(), 32);
        for case in cases {
            let params = BuildPeriodsParams {
                reset_lag_days: Some(2),
                frequency: Tenor::monthly(),
                business_day_convention: case.convention,
                calendar_id: case.calendar,
                end_of_month: true,
                payment_lag_days: case.lag,
                adjust_accrual_dates: case.adjust,
                ..window(d(2025, 1, 31), d(2025, 12, 31))
            };
            let periods = build_periods(params).expect("generated monthly periods");
            assert_eq!(periods.len(), 11);
            assert_eq!(case.periods.len(), 11);
            for (period, (start, end, from, to, payment, reset, fraction)) in
                periods.into_iter().zip(case.periods)
            {
                let explicit = build_single_period(BuildPeriodsParams {
                    start,
                    end,
                    ..params
                })
                .expect("explicit period");
                assert_eq!(explicit.accrual_year_fraction, period.accrual_year_fraction);
                for actual in [period, explicit] {
                    assert_eq!(
                        (actual.unadjusted_start, actual.unadjusted_end),
                        (start, end)
                    );
                    assert_eq!((actual.accrual_start, actual.accrual_end), (from, to));
                    assert_eq!(actual.payment_date, payment);
                    assert_eq!(actual.reset_date, Some(reset));
                    assert!((actual.accrual_year_fraction - fraction).abs() < 1e-15);
                }
            }
        }
    }

    #[test]
    fn explicit_and_generated_periods_reject_collapsed_accrual_bounds() {
        let start = d(2025, 1, 4);
        let end = d(2025, 1, 5);
        let params = BuildPeriodsParams {
            frequency: Tenor::daily(),
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: "weekends_only",
            payment_lag_days: 2,
            ..window(start, end)
        };
        let explicit = build_single_period(params).expect_err("weekend accrual bounds collapse");
        let generated = build_periods(params).expect_err("generated boundaries also collapse");
        assert_eq!(explicit.to_string(), generated.to_string());
        assert!(explicit.to_string().contains("collapsed period"));
    }

    #[test]
    fn negative_payment_lag_is_rejected() {
        let params = BuildPeriodsParams {
            payment_lag_days: -2,
            calendar_id: "weekends_only",
            business_day_convention: BusinessDayConvention::Following,
            adjust_accrual_dates: false,
            ..window(d(2025, 1, 1), d(2026, 1, 1))
        };
        let err = build_periods(params).expect_err("negative payment lag");
        assert!(
            err.to_string()
                .contains("payment_lag_days must be non-negative")
        );
        let calendar = calendar_by_id_strict(params.calendar_id).expect("calendar");
        let err = generate_compiled_periods_with_cal(&params, calendar).expect_err("invalid lag");
        assert!(
            err.to_string()
                .contains("payment_lag_days must be non-negative")
        );
    }

    #[test]
    fn imm_grid_rejects_end_of_month() {
        let err = build_periods(BuildPeriodsParams {
            roll_rule: RollRule::Imm,
            end_of_month: true,
            ..window(d(2025, 3, 19), d(2025, 6, 18))
        })
        .expect_err("incompatible grids");
        assert!(err.to_string().contains("IMM"), "{err}");
    }

    #[test]
    fn duplicate_adjusted_payment_dates_are_preserved_when_unadjusted() {
        let params = BuildPeriodsParams {
            frequency: Tenor::daily(),
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: "weekends_only",
            adjust_accrual_dates: false,
            ..window(d(2025, 1, 3), d(2025, 1, 6))
        };
        let calendar = calendar_by_id_strict(params.calendar_id).expect("calendar");
        let compiled =
            generate_compiled_periods_with_cal(&params, calendar).expect("compiled daily periods");
        assert_eq!(compiled.len(), 3);
        assert!(
            compiled
                .iter()
                .all(|entry| entry.period.payment_date == d(2025, 1, 6))
        );
    }

    #[test]
    fn payment_lag_applies_after_business_day_adjustment() {
        let periods = build_periods(BuildPeriodsParams {
            frequency: Tenor::annual(),
            payment_lag_days: 2,
            adjust_accrual_dates: false,
            ..window(d(2029, 5, 4), d(2030, 5, 4))
        })
        .expect("annual periods");
        assert_eq!(periods[0].payment_date, d(2030, 5, 8));
    }

    #[test]
    fn icma_grid_and_sliced_year_fraction() {
        let as_of = d(2025, 3, 1);
        let maturity = d(2027, 1, 15);
        assert!(
            icma_grid_from_dates(DayCount::Act365F, Tenor::semi_annual(), [maturity], as_of)
                .is_none()
        );
        assert!(
            icma_grid_from_dates(DayCount::ActActIsma, Tenor::weekly(), [maturity], as_of)
                .is_none()
        );
        let grid = icma_grid_from_dates(
            DayCount::ActActIsma,
            Tenor::semi_annual(),
            [maturity],
            as_of,
        );
        assert_eq!(
            grid.map(|grid| grid.coupon_period),
            Some((d(2026, 7, 15), d(2027, 1, 15)))
        );

        // August 31 identifies the roll day February 28 clamps.
        let clamped = icma_grid_from_dates(
            DayCount::ActActIsma,
            Tenor::semi_annual(),
            [d(2027, 2, 28), d(2027, 8, 31)],
            as_of,
        );
        assert_eq!(
            clamped.map(|grid| grid.coupon_period),
            Some((d(2026, 8, 31), d(2027, 2, 28)))
        );

        let yf = icma_year_fraction(
            DayCount::ActActIsma,
            Some(Tenor::semi_annual()),
            grid,
            as_of,
            maturity,
        )
        .expect("multi-period ICMA year fraction");
        // From 2025-03-01 to 2025-07-15 (136/181 of 0.5) + 3 regular semi-annual periods (1.5)
        // Independent Decimal ICMA grid, allowing binary summation rounding.
        assert!((yf - 1.8756906077348066).abs() < 1e-12);
        assert_eq!(
            icma_year_fraction(
                DayCount::ActActIsma,
                Some(Tenor::semi_annual()),
                grid,
                as_of,
                as_of,
            )
            .expect("zero span"),
            0.0
        );
    }
}
