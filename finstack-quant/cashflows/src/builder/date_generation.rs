//! Date and schedule generation utilities.
//!
//! This module provides functions for generating payment date schedules based on
//! frequency, stub rules, and business day conventions.
//!
//! ## Responsibilities
//!
//! - Generate validated periods for the canonical `build_periods` API
//! - Classify compiler periods using contractual stub metadata
//! - Apply business day adjustments using calendars

use super::periods::{BuildPeriodsParams, SchedulePeriod};
use super::specs::ScheduleParams;
use finstack_quant_core::dates::{
    Date, DateExt, DayCount, GridMode, Schedule, StubKind, Tenor, adjust, calendar_by_id_strict,
    is_imm_date, third_wednesday,
};
use finstack_quant_core::{Error, Result};

/// Exact zero-based calendar month index (`year * 12 + (month - 1)`).
///
/// Day-of-month clamping (e.g. Jan 31 -> Feb 28/29) and `end_of_month` snapping
/// never change the calendar month index, so `month_index(g(k)) == month_index(anchor) + k * pm`.
#[inline]
const fn month_index(date: Date) -> i64 {
    (date.year() as i64) * 12 + (date.month() as u8 as i64) - 1
}

/// Resolve any nominal date directly from the defining anchor, including
/// boundaries merged into a long stub or needed for adjusted spillover.
fn step_nominal_grid(anchor: Date, period_months: i32, k: i32, grid: GridMode) -> Result<Date> {
    let offset = k
        .checked_mul(period_months)
        .ok_or_else(|| Error::Validation("ICMA month offset overflow".into()))?;
    let date = anchor.add_months(offset)?;
    match grid {
        GridMode::Natural => Ok(date),
        GridMode::EndOfMonth => Ok(date.end_of_month()),
        GridMode::QuarterlyImm => third_wednesday(date.month(), date.year()),
    }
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
        icma_sliced_year_fraction(start, end, context, Some(GridMode::Natural), anchor)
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
/// * `grid` - Explicit contractual grid mode.
/// * `grid_anchor` - Original nominal anchor, the maturity for front stubs and start otherwise.
pub fn icma_coupon_period(
    accrual_start: Date,
    accrual_end: Date,
    frequency: Tenor,
    stub: StubKind,
    grid: GridMode,
    grid_anchor: Date,
) -> Result<(Date, Date)> {
    if accrual_start >= accrual_end {
        return Err(finstack_quant_core::InputError::InvalidDateRange.into());
    }
    let months = frequency
        .months()
        .filter(|m| matches!(m, 1 | 2 | 3 | 4 | 6 | 12))
        .ok_or_else(
            || finstack_quant_core::InputError::ActActIsmaUnsupportedFrequency {
                frequency: frequency.to_string(),
            },
        )? as i32;
    match grid {
        GridMode::EndOfMonth if grid_anchor != grid_anchor.end_of_month() => {
            return Err(Error::Validation(
                "ICMA requires the contractual month-end anchor".into(),
            ));
        }
        GridMode::QuarterlyImm if months % 3 != 0 || !is_imm_date(grid_anchor) => {
            return Err(Error::Validation(
                "ICMA requires a quarterly IMM anchor and frequency".into(),
            ));
        }
        _ => {}
    }
    let front = matches!(stub, StubKind::ShortFront | StubKind::LongFront);
    let shared = if front { accrual_end } else { accrual_start };
    let delta = month_index(shared) - month_index(grid_anchor);
    let k = i32::try_from(delta / i64::from(months))
        .map_err(|_| Error::Validation("ICMA grid index overflow".into()))?;
    if delta % i64::from(months) != 0 || step_nominal_grid(grid_anchor, months, k, grid)? != shared
    {
        return Err(Error::Validation(
            "ICMA coupon does not share its original nominal grid anchor".into(),
        ));
    }
    if front {
        Ok((step_nominal_grid(grid_anchor, months, k - 1, grid)?, shared))
    } else {
        Ok((shared, step_nominal_grid(grid_anchor, months, k + 1, grid)?))
    }
}

/// Evaluate `DayCount::ActActIsma` across one or more nominal ICMA periods by
/// slicing `[start, end)` on the schedule's nominal quasi-coupon grid so every
/// kernel call receives a single contained nominal `coupon_period`.
pub(crate) fn icma_sliced_year_fraction(
    start: Date,
    end: Date,
    context: finstack_quant_core::dates::DayCountContext<'_>,
    grid_override: Option<GridMode>,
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
        grid_override,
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
    grid_override: Option<GridMode>,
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

    let grid = grid_override.ok_or_else(|| {
        Error::Validation("ICMA accrual outside one coupon requires its original grid".into())
    })?;
    let anchor = grid_anchor_override.ok_or_else(|| {
        Error::Validation("ICMA accrual requires its original grid anchor".into())
    })?;
    let q = (month_index(start) - month_index(anchor)).div_euclid(i64::from(period_months));
    let mut k =
        i32::try_from(q).map_err(|_| Error::Validation("ICMA grid index overflow".into()))?;
    let mut p_start = step_nominal_grid(anchor, period_months, k, grid)?;
    while p_start > start {
        k -= 1;
        p_start = step_nominal_grid(anchor, period_months, k, grid)?;
    }
    let mut p_end = step_nominal_grid(anchor, period_months, k + 1, grid)?;
    while p_end <= start {
        k += 1;
        p_start = p_end;
        p_end = step_nominal_grid(anchor, period_months, k + 1, grid)?;
    }

    loop {
        visit(p_start, p_end)?;
        if end <= p_end {
            return Ok(());
        }
        k += 1;
        p_start = p_end;
        p_end = step_nominal_grid(anchor, period_months, k + 1, grid)?;
    }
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
            || matches!(
                schedule.get_stub(),
                StubKind::ShortFront | StubKind::LongFront
            );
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
    let frequency = schedule.get_frequency();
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
        match schedule.get_grid() {
            GridMode::QuarterlyImm => third_wednesday(rolled.month(), rolled.year()),
            GridMode::EndOfMonth => Ok(rolled.end_of_month()),
            GridMode::Natural => Ok(rolled),
        }
    };
    let mut dates = Vec::new();
    dates
        .try_reserve_exact(
            count
                .checked_add(1)
                .ok_or_else(|| Error::Validation("grid size overflow".into()))?,
        )
        .map_err(|_| Error::Validation("cannot allocate grid continuation".into()))?;
    dates.push(start);
    for k in 1..=count {
        dates.push(step(k)?);
    }
    Ok(dates)
}

/// Only the endpoint opposite the generation anchor can deviate. Compare its
/// exact phase and day with the original grid, including across a February clamp.
fn is_stub(params: &BuildPeriodsParams<'_>, start: Date, end: Date) -> Result<bool> {
    let front = matches!(params.stub, StubKind::ShortFront | StubKind::LongFront);
    if params.stub == StubKind::None
        || (front && start != params.start)
        || (!front && end != params.end)
    {
        return Ok(false);
    }
    if let Some(days) = params.frequency.days() {
        return Ok((end - start).whole_days() != i64::from(days));
    }
    let months = params
        .frequency
        .months()
        .ok_or_else(|| Error::Validation("invalid nominal grid frequency".into()))?;
    if month_index(end) - month_index(start) != i64::from(months) {
        return Ok(true);
    }
    let endpoint = if front { start } else { end };
    let delta = i32::try_from(month_index(endpoint) - month_index(params.anchor()))
        .map_err(|_| Error::Validation("grid month index overflow".into()))?;
    Ok(step_nominal_grid(params.anchor(), 1, delta, params.grid)? != endpoint)
}

/// Generate the raw core grid once, retaining each shared adjusted boundary.
pub(super) fn generate_periods<T>(
    params: &BuildPeriodsParams<'_>,
    mut map: impl FnMut(SchedulePeriod) -> T,
) -> Result<Vec<T>> {
    params.validate()?;
    let calendar = params.calendar_id.map(calendar_by_id_strict).transpose()?;
    let fixing = params
        .fixing_calendar_id
        .map(calendar_by_id_strict)
        .transpose()?;
    let schedule = Schedule::builder(params.start, params.end)?
        .frequency(params.frequency)
        .stub_rule(params.stub)
        .grid(params.grid)
        .unadjusted()
        .build()?;
    let dates = schedule.get_dates();
    let roll = |date| match calendar {
        Some(cal) => adjust(date, params.business_day_convention, cal),
        None => Ok(date),
    };
    let mut prev = if params.adjust_accrual_dates {
        roll(dates[0])?
    } else {
        dates[0]
    };
    let mut out = Vec::new();
    out.try_reserve_exact(dates.len() - 1)
        .map_err(|_| Error::Validation("cannot allocate coupon periods".into()))?;
    for pair in dates.windows(2) {
        let adjusted = roll(pair[1])?;
        let next = if params.adjust_accrual_dates {
            adjusted
        } else {
            pair[1]
        };
        let payment =
            super::periods::payment_after_lag(adjusted, params.payment_lag_days, calendar)?;
        let period = SchedulePeriod::compile(
            params,
            (pair[0], pair[1]),
            (prev, next),
            payment,
            calendar,
            fixing,
            is_stub(params, pair[0], pair[1])?,
        )?;
        out.push(map(period));
        prev = next;
    }
    Ok(out)
}

/// Generate periods marked as regular or stub using the original grid phase.
pub(crate) fn generate_compiled_periods(
    params: &BuildPeriodsParams<'_>,
) -> Result<Vec<CompiledPeriod>> {
    generate_periods(params, |period| CompiledPeriod {
        period,
        is_stub: period.is_stub(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::{build_periods, build_single_period};
    use finstack_quant_core::dates::BusinessDayConvention;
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
            calendar_id: Some("usny"),
            grid: finstack_quant_core::dates::GridMode::Natural,
            day_count: DayCount::Act360,
            payment_lag_days: 0,
            end_is_termination_date: Some(true),
            fixing_calendar_id: None,
            reset_lag_days: None,
            adjust_accrual_dates: true,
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
                grid: finstack_quant_core::dates::GridMode::EndOfMonth,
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
            grid: finstack_quant_core::dates::GridMode::EndOfMonth,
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
            calendar_id: Some("NOT_A_CAL"),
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
        // ISDA 2006 §4.16(c). Both regular grids span two half-years.
        // The short front adds a five-day initial coupon.
        let regular = BuildPeriodsParams {
            frequency: Tenor::semi_annual(),
            calendar_id: Some("weekends_only"),
            business_day_convention: BusinessDayConvention::Following,
            adjust_accrual_dates: false,
            ..window(d(2025, 1, 15), d(2026, 1, 15))
        };
        let adjusted = BuildPeriodsParams {
            frequency: Tenor::semi_annual(),
            calendar_id: Some("weekends_only"),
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
            let compiled = generate_compiled_periods(&params).expect("compiled periods");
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
                fixing_calendar_id: Some(case.calendar),
                reset_lag_days: Some(2),
                frequency: Tenor::monthly(),
                business_day_convention: case.convention,
                calendar_id: Some(case.calendar),
                grid: finstack_quant_core::dates::GridMode::EndOfMonth,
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
            calendar_id: Some("weekends_only"),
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
            calendar_id: Some("weekends_only"),
            business_day_convention: BusinessDayConvention::Following,
            adjust_accrual_dates: false,
            ..window(d(2025, 1, 1), d(2026, 1, 1))
        };
        let err = build_periods(params).expect_err("negative payment lag");
        assert!(
            err.to_string()
                .contains("payment_lag_days must be non-negative")
        );
        let err = generate_compiled_periods(&params).expect_err("invalid lag");
        assert!(
            err.to_string()
                .contains("payment_lag_days must be non-negative")
        );
    }

    #[test]
    fn imm_grid_rejects_monthly_frequency() {
        let err = build_periods(BuildPeriodsParams {
            grid: GridMode::QuarterlyImm,
            frequency: Tenor::monthly(),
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
            calendar_id: Some("weekends_only"),
            adjust_accrual_dates: false,
            ..window(d(2025, 1, 3), d(2025, 1, 6))
        };
        let compiled = generate_compiled_periods(&params).expect("compiled daily periods");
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

    #[test]
    fn reference_queries_reject_inconsistent_grid_anchors_and_frequencies() {
        for (grid, frequency, anchor, start) in [
            (
                GridMode::QuarterlyImm,
                Tenor::monthly(),
                d(2025, 3, 19),
                d(2025, 3, 19),
            ),
            (
                GridMode::QuarterlyImm,
                Tenor::quarterly(),
                d(2024, 12, 19),
                d(2025, 3, 19),
            ),
            (
                GridMode::EndOfMonth,
                Tenor::monthly(),
                d(2025, 1, 30),
                d(2025, 2, 28),
            ),
        ] {
            assert!(
                icma_coupon_period(
                    start,
                    d(2025, 3, 21),
                    frequency,
                    StubKind::ShortBack,
                    grid,
                    anchor
                )
                .is_err()
            );
        }
    }

    #[test]
    fn stub_classification_and_icma_references_keep_the_original_month_day() {
        // CASHFLOWS-001 worked examples. The short coupons span 15/30,
        // 30/31 and 28/29 of one twelfth respectively.
        for (start, end, stub, index, expected) in [
            (
                d(2025, 1, 30),
                d(2025, 3, 15),
                StubKind::ShortBack,
                1,
                0.041_666_666_666_666_664,
            ),
            (
                d(2025, 1, 31),
                d(2025, 3, 30),
                StubKind::ShortBack,
                1,
                0.080_645_161_290_322_58,
            ),
            (
                d(2025, 1, 31),
                d(2025, 4, 30),
                StubKind::ShortFront,
                0,
                0.080_459_770_114_942_53,
            ),
        ] {
            let periods = generate_compiled_periods(&BuildPeriodsParams {
                frequency: Tenor::monthly(),
                stub,
                day_count: DayCount::ActActIsma,
                adjust_accrual_dates: false,
                ..window(start, end)
            })
            .expect("monthly grid");
            assert!(periods[index].is_stub);
            assert!((periods[index].period.get_accrual_year_fraction() - expected).abs() < 1e-15);
        }
    }
}
