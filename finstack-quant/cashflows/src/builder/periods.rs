//! Period schedule utilities for rates pricing.
//!
//! Provides canonical accrual/payment periods built on top of the cashflow
//! builder's date generation and calendar policy.

use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, DayCountContext, HolidayCalendar, StubKind,
    Tenor, adjust,
};

use super::date_generation::{
    build_schedule_period, generate_periods, icma_coupon_period, icma_sliced_year_fraction,
    validate_accrual_grid,
};
use super::specs::{RollRule, ScheduleParams};
use finstack_quant_core::dates::calendar_by_id_strict;

/// Reset (fixing) date of a coupon that accrues from `accrual_start`.
///
/// Market standard: reset dates are computed as `accrual_start - reset_lag_days`
/// **business days** using the fixing calendar (or accrual calendar), then adjusted
/// to a business day using the specified business-day convention.
///
/// With a zero lag the supplied convention still adjusts the date. An
/// explicitly unadjusted date retains the contractual accrual start.
///
/// # Arguments
///
/// * `accrual_start` - Contractual accrual start of the coupon.
/// * `reset_lag_days` - Non-negative fixing lag in business days.
/// * `business_day_convention` - Adjustment applied to the lagged date.
/// * `cal` - Fixing calendar for the business-day lag and adjustment.
///
/// # Errors
///
/// Returns `Error::Validation` for a negative lag; calendar errors propagate.
pub fn compute_reset_date(
    accrual_start: Date,
    reset_lag_days: i32,
    business_day_convention: BusinessDayConvention,
    cal: &dyn HolidayCalendar,
) -> finstack_quant_core::Result<Date> {
    if reset_lag_days < 0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "reset_lag_days must be non-negative; got {reset_lag_days}"
        )));
    }

    if reset_lag_days == 0 {
        return adjust(accrual_start, business_day_convention, cal);
    }

    // Business-day subtraction avoids weekend/holiday traps where calendar-day subtraction
    // plus ModifiedFollowing could accidentally roll past the accrual start/end, and
    // `add_business_days(-lag, cal)` already lands on a business day of `cal`.
    accrual_start.add_business_days(-reset_lag_days, cal)
}

/// Accrual period with payment timing.
///
/// Fields not relevant in a given context remain at their defaults (`None` / `0.0`).
#[derive(Debug, Clone, Copy)]
pub struct SchedulePeriod {
    /// Accrual start date (inclusive).
    pub accrual_start: Date,
    /// Accrual end date (exclusive boundary).
    pub accrual_end: Date,
    /// Payment date after applying payment lag.
    pub payment_date: Date,
    /// Optional reset/fixing date for floating legs.
    pub reset_date: Option<Date>,
    /// Accrual year fraction for the period (0.0 when not computed).
    pub accrual_year_fraction: f64,
    /// Unadjusted (scheduled) accrual start — the raw roll-grid anchor before
    /// any business-day adjustment. Equals `accrual_start` for unadjusted
    /// schedules. Period regularity (stub vs regular, ISDA 2006 §4.16(c)) is
    /// judged on these dates, never on the adjusted boundaries.
    pub unadjusted_start: Date,
    /// Unadjusted (scheduled) accrual end — see [`Self::unadjusted_start`].
    pub unadjusted_end: Date,
}

/// Parameters for building schedule periods.
///
/// This struct captures the canonical schedule conventions used to derive
/// accrual periods, payment dates, and optional reset dates.
#[derive(Clone, Copy)]
pub struct BuildPeriodsParams<'a> {
    /// Start date of the schedule.
    pub start: Date,
    /// End date (maturity) of the schedule.
    pub end: Date,
    /// Coupon/payment frequency.
    pub frequency: Tenor,
    /// Stub handling convention.
    pub stub: StubKind,
    /// Business day convention for date adjustments.
    pub business_day_convention: BusinessDayConvention,
    /// Holiday calendar identifier (use "weekends_only" for weekends-only adjustments).
    pub calendar_id: &'a str,
    /// Whether to enforce end-of-month rolling. Incompatible with IMM roll rules.
    /// ACT/ACT ICMA requires the regular anchor (end for front stubs, start
    /// otherwise) to be month-end when this flag is set.
    pub end_of_month: bool,
    /// Day count convention for accrual fractions.
    pub day_count: DayCount,
    /// Non-negative payment lag in business days after the adjusted accrual end.
    pub payment_lag_days: i32,
    /// Optional non-negative reset lag in business days before accrual start,
    /// counted on `calendar_id`. There is no separate fixing calendar here, so
    /// callers whose index fixes on another calendar (the cashflow builder
    /// uses `FloatingRateSpec::fixing_calendar_id`) must compute those resets
    /// themselves.
    pub reset_lag_days: Option<i32>,
    /// Adjust accrual start/end boundaries with the business-day convention.
    pub adjust_accrual_dates: bool,
    /// Roll-date rule for schedule anchors (plain or standard IMM grid).
    ///
    /// [`RollRule::Imm`] rolls on IMM dates at `frequency` with `stub`;
    /// Third-Wednesday IMM with ACT/ACT ICMA is unsupported
    /// because that day count requires nominal month-grid reference coupons.
    pub roll_rule: RollRule,
}

impl<'a> BuildPeriodsParams<'a> {
    /// Reject lags, dates and grid combinations that define no schedule.
    pub(crate) fn validate(&self) -> finstack_quant_core::Result<()> {
        if self.start >= self.end {
            return Err(finstack_quant_core::Error::Validation(
                "a period schedule requires start strictly before end".into(),
            ));
        }
        if self.payment_lag_days < 0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "payment_lag_days must be non-negative; got {}",
                self.payment_lag_days
            )));
        }
        if self.reset_lag_days.is_some_and(|lag| lag < 0) {
            return Err(finstack_quant_core::Error::Validation(
                "reset_lag_days must be non-negative".into(),
            ));
        }
        validate_accrual_grid(
            self.start,
            self.end,
            self.stub,
            self.end_of_month,
            self.day_count,
            self.roll_rule,
        )
    }

    /// Public period builders also reject an IMM grid without a quarterly frequency.
    fn validate_with_frequency(&self) -> finstack_quant_core::Result<()> {
        self.validate()?;
        if matches!(self.roll_rule, RollRule::Imm)
            && !self
                .frequency
                .months()
                .is_some_and(|months| months > 0 && months % 3 == 0)
        {
            return Err(finstack_quant_core::Error::Validation(
                "IMM roll grids require a quarterly-multiple coupon frequency".into(),
            ));
        }
        Ok(())
    }

    /// Create period-generation parameters from canonical schedule conventions.
    ///
    /// The conversion keeps start/end boundaries and reset lag explicit while
    /// reusing every date, calendar, stub, and day-count convention from the
    /// schedule specification.
    ///
    /// # Arguments
    ///
    /// * `schedule` - Coupon date conventions; explicit IMM rules resolve to a quarterly grid when built.
    /// * `start` - Inclusive contractual schedule start before adjustment.
    /// * `end` - Contractual maturity before adjustment, strictly after `start`.
    /// * `reset_lag_days` - Optional non-negative fixing lag in business days before accrual starts.
    #[must_use]
    pub fn from_schedule(
        schedule: &'a ScheduleParams,
        start: Date,
        end: Date,
        reset_lag_days: Option<i32>,
    ) -> Self {
        Self {
            start,
            end,
            frequency: schedule.frequency,
            stub: schedule.stub,
            business_day_convention: schedule.business_day_convention,
            calendar_id: &schedule.calendar_id,
            end_of_month: schedule.end_of_month,
            day_count: schedule.day_count,
            payment_lag_days: schedule.payment_lag_days,
            reset_lag_days,
            adjust_accrual_dates: schedule.adjust_accrual_dates,
            roll_rule: schedule.roll_rule,
        }
    }
}

/// Build a coupon or fee accrual slice, recording the contractual nominal dates
/// when an ICMA slice crosses its reference interval.
///
/// # Arguments
///
/// * `start` - Inclusive actual accrual start.
/// * `end` - Exclusive actual accrual end, after `start`.
/// * `day_count` - Contractual accrual convention.
/// * `projected_index_rate` - Projected decimal index rate before spread, when applicable.
/// * `context` - Day-count metadata including the adjacent nominal reference coupon and frequency for ICMA.
/// * `grid_anchor` - Original contractual roll date for ICMA, before business-day adjustments.
/// * `end_of_month` - Whether the contractual ICMA schedule rolls to month end.
///
/// # Errors
///
/// Returns an error if the reference grid or accrual metadata is invalid.
pub fn schedule_cashflow_accrual(
    start: Date,
    end: Date,
    day_count: DayCount,
    projected_index_rate: Option<f64>,
    context: finstack_quant_core::dates::DayCountContextState,
    grid_anchor: Date,
    end_of_month: bool,
) -> finstack_quant_core::Result<finstack_quant_core::cashflow::CashFlowAccrual> {
    use finstack_quant_core::cashflow::CashFlowAccrual;
    use finstack_quant_core::dates::DayCountContextState;

    if day_count != DayCount::ActActIsma
        || context
            .get_coupon_period()
            .is_none_or(|(lo, hi)| lo <= start && end <= hi)
    {
        return CashFlowAccrual::new(start, end, day_count, projected_index_rate, context);
    }
    let mut dates = Vec::new();
    super::date_generation::visit_icma_periods(
        start,
        end,
        context.to_ctx()?,
        Some(end_of_month),
        Some(grid_anchor),
        |lo, hi| {
            if dates.is_empty() {
                dates.push(lo);
            }
            dates.push(hi);
            Ok(())
        },
    )?;
    let reference = match dates.as_slice() {
        [lo, hi] => Some((*lo, *hi)),
        _ => None,
    };
    let context = DayCountContextState::new(
        context.get_calendar_id().map(str::to_owned),
        context.get_frequency(),
        context.get_bus_basis(),
        reference,
        context.get_end_is_termination_date(),
    )?;
    if dates.len() > 2 {
        CashFlowAccrual::from_nominal_dates(
            start,
            end,
            day_count,
            projected_index_rate,
            context,
            dates,
        )
    } else {
        CashFlowAccrual::new(start, end, day_count, projected_index_rate, context)
    }
}

/// Calculate accrual over a subinterval using the original period's reference grid.
///
/// # Arguments
///
/// * `period` - Original contractual period, retaining unadjusted stub anchors.
/// * `start` - Inclusive accrual start within the original period.
/// * `end` - Exclusive accrual end within the original period.
/// * `params` - Original schedule conventions, including ICMA frequency and calendar.
///
/// # Errors
///
/// Returns a validation error for an interval outside the period or invalid conventions.
pub fn period_accrual(
    period: &SchedulePeriod,
    start: Date,
    end: Date,
    params: &BuildPeriodsParams<'_>,
) -> finstack_quant_core::Result<f64> {
    params.validate_with_frequency()?;
    let cal = calendar_by_id_strict(params.calendar_id)?;
    period_accrual_with_cal(period, start, end, params, cal)
}

fn period_accrual_with_cal(
    period: &SchedulePeriod,
    start: Date,
    end: Date,
    params: &BuildPeriodsParams<'_>,
    cal: &dyn finstack_quant_core::dates::HolidayCalendar,
) -> finstack_quant_core::Result<f64> {
    if start < period.accrual_start || end > period.accrual_end || end < start {
        return Err(finstack_quant_core::Error::Validation(
            "accrual subinterval lies outside its contractual period".into(),
        ));
    }
    let grid_anchor = match params.stub {
        StubKind::ShortFront | StubKind::LongFront => params.end,
        _ => params.start,
    };
    // No other convention reads the reference coupon.
    let coupon_period = match params.day_count {
        DayCount::ActActIsma => Some(icma_coupon_period(
            period.unadjusted_start,
            period.unadjusted_end,
            params.frequency,
            params.stub,
            params.end_of_month,
            Some(grid_anchor),
        )?),
        DayCount::Act365L => Some((period.accrual_start, period.accrual_end)),
        _ => None,
    };
    let context = DayCountContext {
        calendar: Some(cal),
        frequency: Some(params.frequency),
        bus_basis: None,
        coupon_period,
        end_is_termination_date: Some(period.unadjusted_end == params.end),
    };
    if params.day_count == DayCount::ActActIsma {
        return icma_sliced_year_fraction(
            start,
            end,
            context,
            Some(params.end_of_month),
            Some(grid_anchor),
        );
    }
    contractual_accrual(
        params.day_count,
        (period.accrual_start, period.accrual_end),
        start,
        end,
        context,
    )
}

/// Prorate a validated actual-day coupon fraction without changing its denominator.
///
/// # Arguments
///
/// * `full_period` - Contractual start/end dates whose actual days determined the supplied fraction.
/// * `start` - Inclusive accrual cutoff within `full_period`.
/// * `end` - Exclusive accrual cutoff within `full_period`, on or after `start`.
/// * `full_accrual` - Finite non-negative fraction in years for the entire contractual period.
pub(crate) fn prorated_actual_accrual(
    full_period: (Date, Date),
    start: Date,
    end: Date,
    full_accrual: f64,
) -> finstack_quant_core::Result<f64> {
    let (full_start, full_end) = full_period;
    if full_end <= full_start
        || start < full_start
        || end > full_end
        || end < start
        || !full_accrual.is_finite()
        || full_accrual < 0.0
    {
        return Err(finstack_quant_core::Error::Validation(
            "invalid contractual actual-day accrual interval or fraction".into(),
        ));
    }
    Ok(full_accrual * (end - start).whole_days() as f64
        / (full_end - full_start).whole_days() as f64)
}

/// Calculate a subperiod fraction while preserving contractual ACT/365L rules.
///
/// # Arguments
///
/// * `day_count` - Contractual coupon convention; ACT/365L retains its full-period denominator.
/// * `full_period` - Actual contractual boundaries, separate from an ICMA reference coupon.
/// * `start` - Inclusive start of the subperiod being accrued.
/// * `end` - Exclusive end of the subperiod being accrued.
/// * `context` - Original calendar, frequency, ICMA reference dates, and termination status.
pub fn contractual_accrual(
    day_count: DayCount,
    full_period: (Date, Date),
    start: Date,
    end: Date,
    mut context: DayCountContext<'_>,
) -> finstack_quant_core::Result<f64> {
    if full_period.0 >= full_period.1 || start < full_period.0 || end < start || end > full_period.1
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "subinterval [{start}, {end}) must lie within coupon period [{}, {})",
            full_period.0, full_period.1
        )));
    }
    if day_count == DayCount::Act365L {
        context.coupon_period = Some(full_period);
        day_count.year_fraction(start, end, context)
    } else if day_count == DayCount::ActActIsma {
        icma_sliced_year_fraction(start, end, context, None, None)
    } else if day_count == DayCount::OneOne {
        prorated_actual_accrual(full_period, start, end, 1.0)
    } else {
        let prefix_at = |endpoint: Date| -> finstack_quant_core::Result<f64> {
            let ctx = DayCountContext {
                end_is_termination_date: context
                    .end_is_termination_date
                    .map(|terminal| terminal && endpoint == full_period.1),
                ..context
            };
            day_count.year_fraction(full_period.0, endpoint, ctx)
        };
        if start == full_period.0 {
            return Ok(prefix_at(end)?.max(0.0));
        }
        let prefix_start = prefix_at(start)?;
        if start == end {
            return Ok(0.0);
        }
        let prefix_end = prefix_at(end)?;
        Ok((prefix_end - prefix_start).max(0.0))
    }
}

/// Accrual of one full, unadjusted period on a coupon leg's regular grid.
pub(crate) fn regular_accrual(
    schedule: &ScheduleParams,
    calendar: &dyn HolidayCalendar,
    start: Date,
    end: Date,
) -> finstack_quant_core::Result<f64> {
    let context = DayCountContext {
        calendar: Some(calendar),
        frequency: Some(schedule.frequency),
        bus_basis: None,
        coupon_period: Some((start, end)),
        end_is_termination_date: Some(false),
    };
    contractual_accrual(schedule.day_count, (start, end), start, end, context)
}

fn enrich_period(
    mut period: SchedulePeriod,
    params: &BuildPeriodsParams<'_>,
    cal: &dyn finstack_quant_core::dates::HolidayCalendar,
) -> finstack_quant_core::Result<SchedulePeriod> {
    period.accrual_year_fraction = period_accrual_with_cal(
        &period,
        period.accrual_start,
        period.accrual_end,
        params,
        cal,
    )?;
    period.reset_date = params
        .reset_lag_days
        .map(|lag| {
            compute_reset_date(
                period.accrual_start,
                lag,
                params.business_day_convention,
                cal,
            )
        })
        .transpose()?;
    Ok(period)
}

/// Build one canonical schedule period from explicit start and end dates.
///
/// This helper applies the same date adjustment, payment-lag handling and
/// accrual-factor calculation as the full schedule builder. Its reset date
/// lags on `params.calendar_id`; the builder lags on the coupon's fixing
/// calendar, so the two differ when that calendar is set separately.
///
/// # Arguments
///
/// * `params` - Start/end dates and schedule conventions for the single period.
///
/// # Returns
///
/// A fully populated [`SchedulePeriod`] containing adjusted accrual boundaries,
/// payment date, optional reset date, and accrual year fraction.
///
/// # Errors
///
/// Returns an error if:
///
/// - `params.calendar_id` cannot be resolved
/// - date adjustment fails for the supplied calendar and business-day
///   convention
/// - day-count calculation fails for the supplied convention
/// - reset-date computation fails when `reset_lag_days` is provided
/// - either lag is negative, the dates are not strictly increasing, or the
///   day count cannot represent the selected roll grid
///
/// # Examples
///
/// ```rust
/// use finstack_quant_cashflows::builder::{build_single_period, BuildPeriodsParams};
/// use finstack_quant_cashflows::builder::RollRule;
/// use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
/// use time::Month;
///
/// let period = build_single_period(BuildPeriodsParams {
///     start: Date::from_calendar_date(2025, Month::January, 15).expect("valid date"),
///     end: Date::from_calendar_date(2025, Month::April, 15).expect("valid date"),
///     frequency: Tenor::quarterly(),
///     stub: StubKind::None,
///     business_day_convention: BusinessDayConvention::ModifiedFollowing,
///     calendar_id: "weekends_only",
///     end_of_month: false,
///     day_count: DayCount::Act360,
///     payment_lag_days: 2,
///     reset_lag_days: Some(2),
///     adjust_accrual_dates: false,
///     roll_rule: RollRule::None,
/// })
/// .expect("single-period build succeeds");
///
/// assert!(period.accrual_start <= period.accrual_end);
/// assert!(period.payment_date >= period.accrual_end);
/// ```
pub fn build_single_period(
    params: BuildPeriodsParams<'_>,
) -> finstack_quant_core::Result<SchedulePeriod> {
    params.validate_with_frequency()?;
    let cal = calendar_by_id_strict(params.calendar_id)?;
    let period = build_schedule_period(
        params.start,
        params.end,
        params.business_day_convention,
        params.payment_lag_days,
        cal,
        params.adjust_accrual_dates,
    )?;
    enrich_period(period, &params, cal)
}

/// Build canonical schedule periods with consistent market conventions.
///
/// # Arguments
///
/// * `params` - Schedule boundaries and conventions used to generate the full
///   period set.
///
/// # Returns
///
/// Ordered schedule periods ending at `params.end`, including an off-IMM
/// terminal stub; the first period starts at `params.start`.
///
/// # Errors
///
/// Returns an error if:
///
/// - `params.calendar_id` cannot be resolved
/// - date generation fails for the supplied frequency, stub rule, or business
///   day convention
/// - day-count calculation fails for any generated period
/// - reset-date computation fails when `reset_lag_days` is provided
/// - either lag is negative, the dates are not strictly increasing, or the
///   day count cannot represent the selected roll grid
///
/// # Examples
///
/// ```rust
/// use finstack_quant_cashflows::builder::{build_periods, BuildPeriodsParams};
/// use finstack_quant_cashflows::builder::RollRule;
/// use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
/// use time::Month;
///
/// let periods = build_periods(BuildPeriodsParams {
///     start: Date::from_calendar_date(2025, Month::January, 15).expect("valid date"),
///     end: Date::from_calendar_date(2026, Month::January, 15).expect("valid date"),
///     frequency: Tenor::quarterly(),
///     stub: StubKind::None,
///     business_day_convention: BusinessDayConvention::ModifiedFollowing,
///     calendar_id: "weekends_only",
///     end_of_month: false,
///     day_count: DayCount::Act360,
///     payment_lag_days: 2,
///     reset_lag_days: Some(2),
///     adjust_accrual_dates: false,
///     roll_rule: RollRule::None,
/// })
/// .expect("period build succeeds");
///
/// assert!(!periods.is_empty());
/// ```
pub fn build_periods(
    params: BuildPeriodsParams<'_>,
) -> finstack_quant_core::Result<Vec<SchedulePeriod>> {
    params.validate_with_frequency()?;
    generate_periods(&params, |period, cal| enrich_period(period, &params, cal))
}

/// Build the periods of a full schedule that ends early.
///
/// The dates before `end` are those of the full schedule. The period that
/// contains `end` stops there.
///
/// # Arguments
///
/// * `params` - Boundaries and conventions of the full schedule.
/// * `end` - Date on which the schedule stops, after `params.start`. A date on
///   or after `params.end` returns the full schedule.
///
/// # Errors
///
/// Returns the errors of [`build_periods`], and a validation error when `end`
/// is not after `params.start`.
pub fn build_periods_until(
    params: BuildPeriodsParams<'_>,
    end: Date,
) -> finstack_quant_core::Result<Vec<SchedulePeriod>> {
    if end <= params.start {
        return Err(finstack_quant_core::Error::Validation(format!(
            "schedule end {end} must be after its start {}",
            params.start
        )));
    }
    let mut periods = build_periods(params)?;
    periods.retain(|period| period.unadjusted_start < end);
    if let Some(last) = periods.last_mut()
        && last.unadjusted_end > end
    {
        let cal = calendar_by_id_strict(params.calendar_id)?;
        let cut = build_schedule_period(
            last.unadjusted_start,
            end,
            params.business_day_convention,
            params.payment_lag_days,
            cal,
            params.adjust_accrual_dates,
        )?;
        *last = SchedulePeriod {
            accrual_year_fraction: period_accrual_with_cal(
                last,
                cut.accrual_start,
                cut.accrual_end,
                &params,
                cal,
            )?,
            reset_date: last.reset_date,
            ..cut
        };
    }
    Ok(periods)
}

/// Resolve a floating coupon's term-rate reset grid within its payment periods.
///
/// Returns every reset date on the coupon's own roll day and every coupon
/// start, or `None` for an overnight coupon or one that resets once a period.
///
/// # Errors
///
/// Returns an error for invalid schedule conventions or for a term reset
/// cadence longer than its contractual payment cadence.
pub(super) fn term_reset_starts(
    spec: &super::FloatingRateSpec,
    schedule: &ScheduleParams,
    start: Date,
    end: Date,
) -> finstack_quant_core::Result<Option<std::sync::Arc<[Date]>>> {
    use super::FloatingLegCompounding;
    use BusinessDayConvention::Unadjusted;

    if spec.compounding.unwrap_or_default() != FloatingLegCompounding::Simple
        || spec.reset_frequency == schedule.frequency
    {
        return Ok(None);
    }
    let coupons = build_periods(BuildPeriodsParams::from_schedule(
        schedule, start, end, None,
    ))?;
    for coupon in &coupons {
        let start = coupon.accrual_start;
        if spec.reset_frequency.add_to_date(start, None, Unadjusted)?
            > schedule.frequency.add_to_date(start, None, Unadjusted)?
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "term reset cadence {} is longer than payment cadence {}",
                spec.reset_frequency, schedule.frequency
            )));
        }
    }
    // One grid across the whole coupon keeps the contractual roll day. A grid
    // per coupon would take it from a coupon end that February has shortened.
    let mut reset_schedule = schedule.clone();
    reset_schedule.frequency = spec.reset_frequency;
    let resets = build_periods(BuildPeriodsParams::from_schedule(
        &reset_schedule,
        start,
        end,
        None,
    ))?;
    let mut starts: Vec<Date> = coupons
        .iter()
        .chain(&resets)
        .map(|period| period.accrual_start)
        .collect();
    starts.sort_unstable();
    starts.dedup();
    Ok(Some(starts.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Month;
    use time::macros::date;

    fn params() -> BuildPeriodsParams<'static> {
        BuildPeriodsParams {
            start: Date::from_calendar_date(2025, Month::January, 15).expect("valid date"),
            end: Date::from_calendar_date(2025, Month::April, 15).expect("valid date"),
            frequency: Tenor::quarterly(),
            stub: StubKind::None,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "weekends_only",
            end_of_month: false,
            day_count: DayCount::Act360,
            payment_lag_days: 2,
            reset_lag_days: Some(2),
            adjust_accrual_dates: false,
            roll_rule: crate::builder::specs::RollRule::None,
        }
    }

    #[test]
    fn single_period_matches_one_period_schedule() {
        let single = build_single_period(params()).expect("single period");
        let mut schedule = build_periods(params())
            .expect("period schedule")
            .into_iter();
        let scheduled = schedule.next().expect("one period");
        assert!(schedule.next().is_none());

        assert_eq!(single.accrual_start, scheduled.accrual_start);
        assert_eq!(single.accrual_end, scheduled.accrual_end);
        assert_eq!(single.payment_date, scheduled.payment_date);
        assert_eq!(single.reset_date, scheduled.reset_date);
        assert_eq!(
            single.accrual_year_fraction,
            scheduled.accrual_year_fraction
        );
    }

    fn adjusted_params() -> BuildPeriodsParams<'static> {
        BuildPeriodsParams {
            // Sunday start, Saturday end: both boundaries need adjustment.
            start: Date::from_calendar_date(2025, Month::January, 5).expect("valid date"),
            end: Date::from_calendar_date(2025, Month::April, 5).expect("valid date"),
            frequency: Tenor::quarterly(),
            stub: StubKind::None,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "weekends_only",
            end_of_month: false,
            day_count: DayCount::Act360,
            payment_lag_days: 0,
            reset_lag_days: None,
            adjust_accrual_dates: true,
            roll_rule: RollRule::None,
        }
    }

    #[test]
    fn single_period_honors_adjust_accrual_dates() {
        // ISDA 2006 §4.10: when the adjusted-period convention applies, it
        // applies to every Calculation Period — including one-period schedules.
        let single = build_single_period(adjusted_params()).expect("single period");
        assert_eq!(
            single.accrual_start,
            Date::from_calendar_date(2025, Month::January, 6).expect("valid date"),
            "accrual start must be business-day adjusted"
        );
        assert_eq!(
            single.accrual_end,
            Date::from_calendar_date(2025, Month::April, 7).expect("valid date"),
            "accrual end must be business-day adjusted"
        );

        // Parity with the full-schedule path for the same params.
        let mut schedule = build_periods(adjusted_params())
            .expect("period schedule")
            .into_iter();
        let scheduled = schedule.next().expect("one period");
        assert!(schedule.next().is_none());
        assert_eq!(single.accrual_start, scheduled.accrual_start);
        assert_eq!(single.accrual_end, scheduled.accrual_end);
        assert_eq!(single.payment_date, scheduled.payment_date);
        assert_eq!(
            single.accrual_year_fraction,
            scheduled.accrual_year_fraction
        );
    }

    #[test]
    fn adjusted_regular_icma_period_uses_unadjusted_reference_period() {
        // Regularity is a property of the UNADJUSTED scheduled dates (ISDA 2006
        // §4.16(c); QuantLib Schedule::isRegular), and the ICMA reference
        // period is the unadjusted scheduled period. Adjusted accrual days are
        // measured against that reference; accrual spilling past the scheduled
        // end is split into the next quasi-coupon period by core.
        //
        // Schedule: semiannual, anchors 2025-01-04 (Sat) → 2025-07-04 (Fri) →
        // 2026-01-04 (Sun); ModifiedFollowing weekends-only adjustment gives
        // accrual periods [2025-01-06, 2025-07-04) and [2025-07-04, 2026-01-05).
        let params = BuildPeriodsParams {
            start: Date::from_calendar_date(2025, Month::January, 4).expect("valid date"),
            end: Date::from_calendar_date(2026, Month::January, 4).expect("valid date"),
            frequency: Tenor::semi_annual(),
            stub: StubKind::None,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "weekends_only",
            end_of_month: false,
            day_count: DayCount::ActActIsma,
            payment_lag_days: 0,
            reset_lag_days: None,
            adjust_accrual_dates: true,
            roll_rule: RollRule::None,
        };
        let periods = build_periods(params).expect("periods");
        assert_eq!(periods.len(), 2);

        // Period 1: 179 adjusted days over the 181-day scheduled half-year.
        // Decimal ICMA reference fractions, rounded to f64. Tolerances
        // cover binary division and summation of quasi-coupon slices.
        let expected_first = 0.494475138121547;
        // Period 2: full 184-day scheduled half-year plus one day spilling
        // into the next 181-day quasi-coupon period.
        let expected_second = 0.5027624309392266;
        assert!(
            (periods[0].accrual_year_fraction - expected_first).abs() < 1e-12,
            "first adjusted ICMA period: got {}, expected {expected_first}",
            periods[0].accrual_year_fraction
        );
        assert!(
            (periods[1].accrual_year_fraction - expected_second).abs() < 1e-12,
            "second adjusted ICMA period: got {}, expected {expected_second}",
            periods[1].accrual_year_fraction
        );
    }

    #[test]
    fn short_front_icma_stub_uses_ending_regular_coupon() {
        let params = BuildPeriodsParams {
            start: Date::from_calendar_date(2025, Month::March, 15).expect("valid date"),
            end: Date::from_calendar_date(2025, Month::July, 15).expect("valid date"),
            frequency: Tenor::semi_annual(),
            stub: StubKind::ShortFront,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only",
            end_of_month: false,
            day_count: DayCount::ActActIsma,
            payment_lag_days: 0,
            reset_lag_days: None,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        };
        let periods = build_periods(params).expect("short front stub period");
        assert_eq!(periods.len(), 1);
        // Decimal ICMA short front, 122 days in the Jan 15 to Jul 15 half-year.
        let expected = 0.3370165745856354;
        assert!(
            (periods[0].accrual_year_fraction - expected).abs() < 1e-12,
            "short-front ICMA stub: got {}, expected {expected}",
            periods[0].accrual_year_fraction
        );
    }

    #[test]
    fn build_periods_can_adjust_accrual_boundaries() {
        let params = BuildPeriodsParams {
            start: Date::from_calendar_date(2029, Month::May, 4).expect("valid date"),
            end: Date::from_calendar_date(2030, Month::May, 4).expect("valid date"),
            frequency: Tenor::annual(),
            stub: StubKind::None,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "usny",
            end_of_month: false,
            day_count: DayCount::Act360,
            payment_lag_days: 2,
            reset_lag_days: None,
            adjust_accrual_dates: true,
            roll_rule: crate::builder::specs::RollRule::None,
        };
        let periods = build_periods(params).expect("periods");
        assert_eq!(
            periods[0].accrual_end,
            Date::from_calendar_date(2030, Month::May, 6).expect("valid date")
        );

        let params = BuildPeriodsParams {
            start: Date::from_calendar_date(2029, Month::May, 4).expect("valid date"),
            end: Date::from_calendar_date(2030, Month::May, 4).expect("valid date"),
            frequency: Tenor::annual(),
            stub: StubKind::None,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "usny",
            end_of_month: false,
            day_count: DayCount::Act360,
            payment_lag_days: 2,
            reset_lag_days: None,
            adjust_accrual_dates: false,
            roll_rule: crate::builder::specs::RollRule::None,
        };
        let periods = build_periods(params).expect("periods");
        assert_eq!(
            periods[0].accrual_end,
            Date::from_calendar_date(2030, Month::May, 4).expect("valid date")
        );
    }

    #[test]
    fn build_periods_preserves_duplicate_adjusted_payment_dates_and_rejects_collapsed_accrual() {
        let params = BuildPeriodsParams {
            start: Date::from_calendar_date(2025, Month::January, 3).expect("valid date"),
            end: Date::from_calendar_date(2025, Month::January, 6).expect("valid date"),
            frequency: Tenor::daily(),
            stub: StubKind::None,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: "weekends_only",
            end_of_month: false,
            day_count: DayCount::Act360,
            payment_lag_days: 0,
            reset_lag_days: None,
            adjust_accrual_dates: false,
            roll_rule: crate::builder::specs::RollRule::None,
        };

        let unadjusted = build_periods(params).expect("unadjusted daily periods should succeed");
        assert_eq!(unadjusted.len(), 3);
        assert!(unadjusted.iter().all(|p| p.payment_date == params.end));

        let mut collapsed = params;
        collapsed.adjust_accrual_dates = true;
        let err = build_periods(collapsed).expect_err("collapsed adjusted accrual must error");
        assert!(err.to_string().contains("collapsed period"));
    }

    #[test]
    fn long_front_and_back_icma_stubs_decompose_across_nominal_periods() {
        // Long back stub: 2025-01-30 -> 2025-03-15 on a monthly day-30 grid
        // splits into [2025-01-30, 2025-02-28) (full 1/12) + [2025-02-28, 2025-03-15)
        // inside [2025-02-28, 2025-03-30) (15 / 30 * 1/12 = 1/24) -> 0.125.
        let long_back = BuildPeriodsParams {
            start: Date::from_calendar_date(2025, Month::January, 30).expect("valid date"),
            end: Date::from_calendar_date(2025, Month::March, 15).expect("valid date"),
            frequency: Tenor::monthly(),
            stub: StubKind::LongBack,
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only",
            end_of_month: false,
            day_count: DayCount::ActActIsma,
            payment_lag_days: 0,
            reset_lag_days: None,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        };
        let back_periods = build_periods(long_back).expect("long back ICMA stub");
        assert_eq!(back_periods.len(), 1);
        assert!((back_periods[0].accrual_year_fraction - 0.125).abs() < 1e-14);

        // Long front stub: 2025-01-15 -> 2025-03-30 on a monthly day-30 grid
        // produces a 1.5M long front stub [2025-01-15, 2025-02-28) decomposed
        // into [2025-01-15, 2025-01-30) inside [2024-12-30, 2025-01-30)
        // (15/31 * 1/12) + [2025-01-30, 2025-02-28) (1/12), followed by one
        // regular [2025-02-28, 2025-03-30) period (1/12).
        let long_front = BuildPeriodsParams {
            start: Date::from_calendar_date(2025, Month::January, 15).expect("valid date"),
            end: Date::from_calendar_date(2025, Month::March, 30).expect("valid date"),
            frequency: Tenor::monthly(),
            stub: StubKind::LongFront,
            ..long_back
        };
        let front_periods = build_periods(long_front).expect("long front ICMA stub");
        assert_eq!(front_periods.len(), 2);
        let expected_front = 0.12365591397849462;
        assert!((front_periods[0].accrual_year_fraction - expected_front).abs() < 1e-14);
        assert!((front_periods[1].accrual_year_fraction - 0.08333333333333333).abs() < 1e-14);
    }

    fn monthly_resets(start: Date, end: Date, stub: StubKind) -> Vec<Date> {
        let rate: crate::builder::FloatingRateSpec = serde_json::from_value(serde_json::json!({
            "index_id": "USD-SOFR-1M",
            "forward_curve_id": "USD-SOFR-1M",
            "spread_bp": "0",
            "reset_frequency": {"count": 1, "unit": "months"},
        }))
        .expect("rate spec");
        let schedule = ScheduleParams {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "weekends_only".into(),
            stub,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        };
        term_reset_starts(&rate, &schedule, start, end)
            .expect("reset grid")
            .expect("monthly resets differ from quarterly payments")
            .to_vec()
    }

    /// February shortens one coupon, and only that coupon's own dates.
    #[test]
    fn monthly_resets_keep_the_facility_roll_day() {
        for stub in [
            StubKind::None,
            StubKind::ShortFront,
            StubKind::LongFront,
            StubKind::ShortBack,
            StubKind::LongBack,
        ] {
            assert_eq!(
                monthly_resets(date!(2025 - 11 - 30), date!(2026 - 11 - 30), stub),
                [
                    date!(2025 - 11 - 30),
                    date!(2025 - 12 - 30),
                    date!(2026 - 01 - 30),
                    date!(2026 - 02 - 28),
                    date!(2026 - 03 - 30),
                    date!(2026 - 04 - 30),
                    date!(2026 - 05 - 30),
                    date!(2026 - 06 - 30),
                    date!(2026 - 07 - 30),
                    date!(2026 - 08 - 30),
                    date!(2026 - 09 - 30),
                    date!(2026 - 10 - 30),
                ],
                "{stub:?}"
            );
            assert_eq!(
                monthly_resets(date!(2025 - 08 - 31), date!(2026 - 08 - 31), stub),
                [
                    date!(2025 - 08 - 31),
                    date!(2025 - 09 - 30),
                    date!(2025 - 10 - 31),
                    date!(2025 - 11 - 30),
                    date!(2025 - 12 - 31),
                    date!(2026 - 01 - 31),
                    date!(2026 - 02 - 28),
                    date!(2026 - 03 - 31),
                    date!(2026 - 04 - 30),
                    date!(2026 - 05 - 31),
                    date!(2026 - 06 - 30),
                    date!(2026 - 07 - 31),
                ],
                "{stub:?}"
            );
        }
    }

    /// The front stub of the payment grid is one month and ten days shorter than a
    /// quarter. Its resets still fall on the 15th.
    #[test]
    fn monthly_resets_in_a_front_stub_follow_the_maturity_day() {
        assert_eq!(
            monthly_resets(
                date!(2025 - 02 - 25),
                date!(2025 - 10 - 15),
                StubKind::ShortFront
            ),
            [
                date!(2025 - 02 - 25),
                date!(2025 - 03 - 15),
                date!(2025 - 04 - 15),
                date!(2025 - 05 - 15),
                date!(2025 - 06 - 15),
                date!(2025 - 07 - 15),
                date!(2025 - 08 - 15),
                date!(2025 - 09 - 15),
            ]
        );
    }
}
