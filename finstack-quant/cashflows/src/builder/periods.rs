//! Contractual coupon periods, including the original grid and full accrual context.

use super::date_generation::{generate_periods, icma_coupon_period, icma_sliced_year_fraction};
use super::specs::ScheduleParams;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, DayCountContext, DayCountContextState,
    GridMode, HolidayCalendar, StubKind, Tenor, adjust,
};
use finstack_quant_core::{Error, Result};

/// Subtract business days directly from the actual accrual start.
///
/// # Arguments
///
/// * `accrual_start` - Actual accrual boundary, preserved even on closed days at zero lag.
/// * `reset_lag_days` - Nonnegative number of business days before the start.
/// * `cal` - Explicit fixing calendar for the backward shift.
pub fn compute_reset_date(
    accrual_start: Date,
    reset_lag_days: i32,
    cal: &dyn HolidayCalendar,
) -> Result<Date> {
    match reset_lag_days {
        ..0 => Err(Error::Validation(
            "reset_lag_days must be non-negative".into(),
        )),
        0 => Ok(accrual_start),
        lag => accrual_start.add_business_days(-lag, cal),
    }
}

/// One priced contractual interval with its raw grid and actual accrual dates.
#[derive(Debug, Clone, Copy)]
pub struct SchedulePeriod {
    pub(super) accrual_start: Date,
    pub(super) accrual_end: Date,
    pub(super) payment_date: Date,
    pub(super) reset_date: Option<Date>,
    pub(super) accrual_year_fraction: f64,
    pub(super) unadjusted_start: Date,
    pub(super) unadjusted_end: Date,
    full_period: (Date, Date),
    is_stub: bool,
    day_count: DayCount,
    context: DayCountContext<'static>,
    anchor: Date,
    grid: GridMode,
}

impl SchedulePeriod {
    /// Resolve a single explicitly authored coupon with its original day-count context.
    ///
    /// # Arguments
    ///
    /// * `start` - Inclusive first day of the contractual calculation period.
    /// * `end` - Exclusive boundary strictly after the first accrual day.
    /// * `payment_date` - Contractual settlement on or after the last accrual day.
    /// * `day_count` - Coupon convention for full and cumulative partial fractions.
    /// * `context` - Original reference period, frequency, calendar and termination election as required by the convention.
    pub fn from_authored(
        start: Date,
        end: Date,
        payment_date: Date,
        day_count: DayCount,
        context: &DayCountContextState,
    ) -> Result<Self> {
        if start >= end || end.previous_day().is_none_or(|last| payment_date < last) {
            return Err(Error::Validation(
                "authored coupon needs positive accrual and payment on or after its last day"
                    .into(),
            ));
        }
        let context = context.to_ctx()?;
        if (day_count == DayCount::Act365L && context.coupon_period != Some((start, end)))
            || (day_count == DayCount::ActActIsma && context.coupon_period.is_none())
        {
            return Err(Error::Validation(
                "authored coupon requires its original day-count reference period".into(),
            ));
        }
        let mut period = Self {
            accrual_start: start,
            accrual_end: end,
            payment_date,
            reset_date: None,
            unadjusted_start: start,
            unadjusted_end: end,
            accrual_year_fraction: 0.0,
            full_period: (start, end),
            is_stub: context
                .coupon_period
                .is_some_and(|dates| dates != (start, end)),
            day_count,
            context,
            anchor: context.coupon_period.map_or(start, |p| p.0),
            grid: GridMode::Natural,
        };
        period.accrual_year_fraction = period_accrual(&period, start, end)?;
        Ok(period)
    }

    /// Actual start of interest accrual.
    pub fn get_accrual_start(&self) -> Date {
        self.accrual_start
    }
    /// Actual end of interest accrual.
    pub fn get_accrual_end(&self) -> Date {
        self.accrual_end
    }
    /// Payment date after adjustment and positive lag.
    pub fn get_payment_date(&self) -> Date {
        self.payment_date
    }
    /// Fixing date if a reset was requested.
    pub fn get_reset_date(&self) -> Option<Date> {
        self.reset_date
    }
    /// Computed accrual in years, including legitimate zero fractions.
    pub fn get_accrual_year_fraction(&self) -> f64 {
        self.accrual_year_fraction
    }
    /// Start of the raw contractual period before adjustment.
    pub fn get_unadjusted_start(&self) -> Date {
        self.unadjusted_start
    }
    /// End of the raw contractual period before adjustment.
    pub fn get_unadjusted_end(&self) -> Date {
        self.unadjusted_end
    }
    /// Day-count convention used for the stored accrual and all partial queries.
    pub fn get_day_count(&self) -> DayCount {
        self.day_count
    }

    pub(super) fn compile(
        params: &BuildPeriodsParams<'_>,
        raw: (Date, Date),
        actual: (Date, Date),
        payment_date: Date,
        calendar: Option<&'static dyn HolidayCalendar>,
        fixing: Option<&dyn HolidayCalendar>,
        is_stub: bool,
    ) -> Result<Self> {
        let (accrual_start, accrual_end) = actual;
        if accrual_start >= accrual_end {
            return Err(Error::Validation(format!(
                "business-day adjustment collapsed period {:?} to {actual:?}",
                raw
            )));
        }
        let reset_date = match params.reset_lag_days {
            None => None,
            Some(0) => Some(accrual_start),
            Some(lag) => Some(compute_reset_date(
                accrual_start,
                lag,
                fixing.ok_or_else(|| {
                    Error::Validation("positive reset lag requires fixing_calendar_id".into())
                })?,
            )?),
        };
        let anchor = params.anchor();
        let coupon_period = match params.day_count {
            DayCount::ActActIsma => icma_coupon_period(
                raw.0,
                raw.1,
                params.frequency,
                params.stub,
                params.grid,
                anchor,
            )?,
            DayCount::Act365L => actual,
            _ => raw,
        };
        let context = DayCountContext {
            calendar,
            frequency: Some(params.frequency),
            bus_basis: None,
            coupon_period: Some(coupon_period),
            end_is_termination_date: if raw.1 == params.end {
                params.end_is_termination_date
            } else {
                Some(false)
            },
        };
        let mut period = Self {
            accrual_start,
            accrual_end,
            payment_date,
            reset_date: None,
            unadjusted_start: raw.0,
            unadjusted_end: raw.1,
            accrual_year_fraction: 0.0,
            full_period: actual,
            is_stub,
            day_count: params.day_count,
            context,
            anchor,
            grid: params.grid,
        };
        period.accrual_year_fraction = period_accrual(&period, accrual_start, accrual_end)?;
        period.with_events(payment_date, reset_date)
    }

    /// Apply the product's payment and observation dates without changing accrual.
    ///
    /// # Arguments
    ///
    /// * `payment_date` - Contractual cash settlement date after product-specific adjustments.
    /// * `reset_date` - Single observation date on or before payment, or absent for no single reset.
    pub fn with_events(self, payment_date: Date, reset_date: Option<Date>) -> Result<Self> {
        if reset_date.is_some_and(|date| date > payment_date) {
            return Err(Error::Validation(
                "reset date must not follow payment date".into(),
            ));
        }
        Ok(Self {
            payment_date,
            reset_date,
            ..self
        })
    }

    /// Whether the original grid identified this coupon as an irregular interval.
    pub fn is_stub(&self) -> bool {
        self.is_stub
    }

    /// Whether this view covers the whole original calculation period.
    pub fn is_full_parent(&self) -> bool {
        (self.accrual_start, self.accrual_end) == self.full_period
    }

    /// Compute an immutable subperiod while retaining the parent calculation context.
    ///
    /// # Arguments
    ///
    /// * `start` - Inclusive actual date inside this interval.
    /// * `end` - Exclusive upper boundary after `start` within the same interval.
    pub fn slice(&self, start: Date, end: Date) -> Result<Self> {
        if start >= end {
            return Err(Error::Validation(
                "a calculation slice must have increasing boundaries".into(),
            ));
        }
        Ok(Self {
            accrual_start: start,
            accrual_end: end,
            accrual_year_fraction: period_accrual(self, start, end)?,
            ..*self
        })
    }

    pub(super) fn cut(
        &self,
        end: Date,
        business_day_convention: BusinessDayConvention,
        lag: i32,
        adjust_accrual: bool,
    ) -> Result<Self> {
        let adjusted = match self.context.calendar {
            Some(cal) => adjust(end, business_day_convention, cal)?,
            None => end,
        };
        let payment_date = payment_after_lag(adjusted, lag, self.context.calendar)?;
        let actual_end = if adjust_accrual { adjusted } else { end };
        Self {
            unadjusted_end: end,
            is_stub: true,
            ..self.slice(self.accrual_start, actual_end)?
        }
        .with_events(payment_date, self.reset_date)
    }

    /// Measure ICMA quote time on the original nominal grid, including time
    /// beyond the final accrual date when a contractual payment lags maturity.
    ///
    /// # Arguments
    ///
    /// * `start` - Inclusive start of the unadjusted quote interval.
    /// * `end` - Exclusive end on or after `start`. All required nominal dates must be representable.
    pub fn nominal_accrual(&self, start: Date, end: Date) -> Result<f64> {
        if self.day_count != DayCount::ActActIsma {
            return Err(Error::Validation(
                "nominal accrual requires an ICMA period".into(),
            ));
        }
        icma_sliced_year_fraction(start, end, self.context, Some(self.grid), Some(self.anchor))
    }

    /// Retain all reference intervals touched by an actual coupon slice.
    ///
    /// # Arguments
    ///
    /// * `start` - First accrual date within this period.
    /// * `end` - Exclusive ending boundary after `start` within this period.
    /// * `projected_index_rate` - Optional projected decimal index rate before spread.
    pub fn accrual(
        &self,
        start: Date,
        end: Date,
        projected_index_rate: Option<f64>,
    ) -> Result<finstack_quant_core::cashflow::CashFlowAccrual> {
        self.check_interval(start, end)?;
        let mut context = self.context;
        context.end_is_termination_date = context
            .end_is_termination_date
            .map(|flag| flag && end == self.full_period.1);
        if !matches!(self.day_count, DayCount::Act365L | DayCount::ActActIsma) {
            context.frequency = None;
        }
        schedule_cashflow_accrual(
            start,
            end,
            self.day_count,
            projected_index_rate,
            DayCountContextState::try_from(context)?,
            self.anchor,
            self.grid,
        )
    }

    fn check_interval(&self, start: Date, end: Date) -> Result<()> {
        if start < self.accrual_start || end > self.accrual_end || end < start {
            return Err(Error::Validation(
                "accrual subinterval lies outside its contractual period".into(),
            ));
        }
        Ok(())
    }
}

pub(super) fn payment_after_lag(
    adjusted: Date,
    lag: i32,
    calendar: Option<&dyn HolidayCalendar>,
) -> Result<Date> {
    if lag < 0 {
        return Err(Error::Validation(format!(
            "payment lag must be non-negative, got {lag}"
        )));
    }
    if lag == 0 {
        return Ok(adjusted);
    }
    adjusted.add_business_days(
        lag,
        calendar.ok_or_else(|| Error::Validation("payment lag requires a calendar".into()))?,
    )
}

/// Explicit request for contractual periods and optional reset dates.
#[derive(Clone, Copy)]
pub struct BuildPeriodsParams<'a> {
    /// Contractual start before adjustment.
    pub start: Date,
    /// Contractual end before adjustment.
    pub end: Date,
    /// Nominal interval between consecutive coupons.
    pub frequency: Tenor,
    /// Stub side, length and grid direction.
    pub stub: StubKind,
    /// Natural, end-of-month or quarterly IMM roll.
    pub grid: GridMode,
    /// Adjustment for payments and optionally accrual boundaries.
    pub business_day_convention: BusinessDayConvention,
    /// Registered calendar for payment adjustment, lag and Bus/252 accrual.
    pub calendar_id: Option<&'a str>,
    /// Coupon accrual convention.
    pub day_count: DayCount,
    /// Extra business days after adjusting each payment date.
    pub payment_lag_days: i32,
    /// Optional business days before the actual start. Zero preserves the start.
    pub reset_lag_days: Option<i32>,
    /// Registered fixing calendar, required for a positive reset lag.
    pub fixing_calendar_id: Option<&'a str>,
    /// Whether to adjust shared accrual boundaries using the payment convention.
    pub adjust_accrual_dates: bool,
    /// Contractual termination status of the final actual end, required by 30E/360 ISDA.
    pub end_is_termination_date: Option<bool>,
}

impl<'a> BuildPeriodsParams<'a> {
    pub(super) fn anchor(&self) -> Date {
        if matches!(self.stub, StubKind::ShortFront | StubKind::LongFront) {
            self.end
        } else {
            self.start
        }
    }

    pub(super) fn validate(&self) -> Result<()> {
        if self.start >= self.end {
            return Err(Error::Validation(
                "a period schedule requires start strictly before end".into(),
            ));
        }
        super::specs::schedule::validate_controls(
            self.frequency,
            self.day_count,
            self.grid,
            self.business_day_convention,
            self.calendar_id,
            self.payment_lag_days,
        )?;
        if self.reset_lag_days.is_some_and(|lag| lag < 0) {
            return Err(Error::Validation(
                "reset_lag_days must be non-negative".into(),
            ));
        }
        if self.reset_lag_days.is_some_and(|lag| lag > 0) && self.fixing_calendar_id.is_none() {
            return Err(Error::Validation(
                "positive reset lag requires fixing_calendar_id".into(),
            ));
        }
        if self.day_count == DayCount::ThirtyE360Isda && self.end_is_termination_date.is_none() {
            return Err(Error::Validation(
                "30E/360 ISDA requires end_is_termination_date".into(),
            ));
        }
        Ok(())
    }

    /// Combine checked conventions with an explicit contract window and reset recipe.
    ///
    /// # Arguments
    ///
    /// * `schedule` - Validated payment, grid and accrual conventions.
    /// * `start` - Inclusive unadjusted start.
    /// * `end` - Unadjusted final boundary after `start`.
    /// * `reset_lag_days` - Optional nonnegative business days before each actual start.
    /// * `fixing_calendar_id` - Explicit fixing calendar, required for positive lags.
    /// * `end_is_termination_date` - Whether this window ends at contractual termination, required for 30E/360 ISDA.
    pub fn from_schedule(
        schedule: &'a ScheduleParams,
        start: Date,
        end: Date,
        reset_lag_days: Option<i32>,
        fixing_calendar_id: Option<&'a str>,
        end_is_termination_date: Option<bool>,
    ) -> Self {
        Self {
            start,
            end,
            frequency: schedule.get_frequency(),
            stub: schedule.get_stub(),
            grid: schedule.get_grid(),
            business_day_convention: schedule.get_business_day_convention(),
            calendar_id: schedule.get_calendar_id().map(|id| id.as_str()),
            day_count: schedule.get_day_count(),
            payment_lag_days: schedule.get_payment_lag_days(),
            reset_lag_days,
            fixing_calendar_id,
            adjust_accrual_dates: schedule.get_adjust_accrual_dates(),
            end_is_termination_date,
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
/// * `grid` - Roll convention on the nominal coupon sequence.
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
    grid: GridMode,
) -> finstack_quant_core::Result<finstack_quant_core::cashflow::CashFlowAccrual> {
    use finstack_quant_core::cashflow::CashFlowAccrual;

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
        Some(grid),
        Some(grid_anchor),
        |lo, hi| {
            dates
                .try_reserve(2)
                .map_err(|_| Error::Validation("cannot allocate ICMA reference dates".into()))?;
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
pub fn period_accrual(period: &SchedulePeriod, start: Date, end: Date) -> Result<f64> {
    period.check_interval(start, end)?;
    let value = if period.day_count == DayCount::ActActIsma {
        icma_sliced_year_fraction(
            start,
            end,
            period.context,
            Some(period.grid),
            Some(period.anchor),
        )?
    } else {
        contractual_accrual(
            period.day_count,
            period.full_period,
            start,
            end,
            period.context,
        )?
    };
    if !value.is_finite() || value < 0.0 {
        return Err(Error::Validation(
            "invalid contractual accrual fraction".into(),
        ));
    }
    Ok(value)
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
            return prefix_at(end);
        }
        let prefix_start = prefix_at(start)?;
        if start == end {
            return Ok(0.0);
        }
        let prefix_end = prefix_at(end)?;
        if prefix_end < prefix_start {
            return Err(Error::Validation(
                "contractual accrual prefixes must not decrease".into(),
            ));
        }
        Ok(prefix_end - prefix_start)
    }
}

/// Accrual of one full, unadjusted period on a coupon leg's regular grid.
pub(crate) fn regular_accrual(
    schedule: &ScheduleParams,
    calendar: Option<&dyn HolidayCalendar>,
    start: Date,
    end: Date,
) -> finstack_quant_core::Result<f64> {
    let context = DayCountContext {
        calendar,
        frequency: Some(schedule.get_frequency()),
        bus_basis: None,
        coupon_period: Some((start, end)),
        end_is_termination_date: Some(false),
    };
    contractual_accrual(schedule.get_day_count(), (start, end), start, end, context)
}

/// Build exactly one coupon using the validated schedule grid.
///
/// # Arguments
///
/// * `params` - Contractual dates and conventions selecting a one-period grid.
pub fn build_single_period(params: BuildPeriodsParams<'_>) -> Result<SchedulePeriod> {
    let periods = build_periods(params)?;
    match periods.as_slice() {
        [period] => Ok(*period),
        _ => Err(Error::Validation(
            "build_single_period requires exactly one contractual period".into(),
        )),
    }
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
/// use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
/// use time::Month;
///
/// let periods = build_periods(BuildPeriodsParams {
///     start: Date::from_calendar_date(2025, Month::January, 15).expect("valid date"),
///     end: Date::from_calendar_date(2026, Month::January, 15).expect("valid date"),
///     frequency: Tenor::quarterly(),
///     stub: StubKind::None,
///     business_day_convention: BusinessDayConvention::ModifiedFollowing,
///     calendar_id: Some("weekends_only"),
///     grid: finstack_quant_core::dates::GridMode::Natural,
///     day_count: DayCount::Act360,
///     payment_lag_days: 2,
///     end_is_termination_date: Some(true),
///     fixing_calendar_id: Some("weekends_only"),
///     reset_lag_days: Some(2),
///     adjust_accrual_dates: false,
/// })
/// .expect("period build succeeds");
///
/// assert!(!periods.is_empty());
/// ```
pub fn build_periods(
    params: BuildPeriodsParams<'_>,
) -> finstack_quant_core::Result<Vec<SchedulePeriod>> {
    generate_periods(&params, |period| period)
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
        *last = last.cut(
            end,
            params.business_day_convention,
            params.payment_lag_days,
            params.adjust_accrual_dates,
        )?;
    }
    Ok(periods)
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
            calendar_id: Some("weekends_only"),
            grid: finstack_quant_core::dates::GridMode::Natural,
            day_count: DayCount::Act360,
            payment_lag_days: 2,
            end_is_termination_date: Some(true),
            fixing_calendar_id: Some("weekends_only"),
            reset_lag_days: Some(2),
            adjust_accrual_dates: false,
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

        // 90 days on ACT/360. Both Tuesday 15 April and Wednesday 15 January
        // are open under WeekendsOnly, so the two-day lags remain in-week.
        for period in [single, scheduled] {
            assert_eq!(period.accrual_start, date!(2025 - 01 - 15));
            assert_eq!(period.accrual_end, date!(2025 - 04 - 15));
            assert_eq!(period.payment_date, date!(2025 - 04 - 17));
            assert_eq!(period.reset_date, Some(date!(2025 - 01 - 13)));
            assert_eq!(period.accrual_year_fraction, 0.25);
        }
    }

    fn adjusted_params() -> BuildPeriodsParams<'static> {
        BuildPeriodsParams {
            // Sunday start, Saturday end: both boundaries need adjustment.
            start: Date::from_calendar_date(2025, Month::January, 5).expect("valid date"),
            end: Date::from_calendar_date(2025, Month::April, 5).expect("valid date"),
            frequency: Tenor::quarterly(),
            stub: StubKind::None,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("weekends_only"),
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
        // end is split into the next quasi-coupon period before calling core.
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
            calendar_id: Some("weekends_only"),
            grid: finstack_quant_core::dates::GridMode::Natural,
            day_count: DayCount::ActActIsma,
            payment_lag_days: 0,
            end_is_termination_date: Some(true),
            fixing_calendar_id: None,
            reset_lag_days: None,
            adjust_accrual_dates: true,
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
            calendar_id: Some("weekends_only"),
            grid: finstack_quant_core::dates::GridMode::Natural,
            day_count: DayCount::ActActIsma,
            payment_lag_days: 0,
            end_is_termination_date: Some(true),
            fixing_calendar_id: None,
            reset_lag_days: None,
            adjust_accrual_dates: false,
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
            calendar_id: Some("usny"),
            grid: finstack_quant_core::dates::GridMode::Natural,
            day_count: DayCount::Act360,
            payment_lag_days: 2,
            end_is_termination_date: Some(true),
            fixing_calendar_id: None,
            reset_lag_days: None,
            adjust_accrual_dates: true,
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
            calendar_id: Some("usny"),
            grid: finstack_quant_core::dates::GridMode::Natural,
            day_count: DayCount::Act360,
            payment_lag_days: 2,
            end_is_termination_date: Some(true),
            fixing_calendar_id: None,
            reset_lag_days: None,
            adjust_accrual_dates: false,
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
            calendar_id: Some("weekends_only"),
            grid: finstack_quant_core::dates::GridMode::Natural,
            day_count: DayCount::Act360,
            payment_lag_days: 0,
            end_is_termination_date: Some(true),
            fixing_calendar_id: None,
            reset_lag_days: None,
            adjust_accrual_dates: false,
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
            calendar_id: Some("weekends_only"),
            grid: finstack_quant_core::dates::GridMode::Natural,
            day_count: DayCount::ActActIsma,
            payment_lag_days: 0,
            end_is_termination_date: Some(true),
            fixing_calendar_id: None,
            reset_lag_days: None,
            adjust_accrual_dates: false,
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

    #[test]
    fn reset_roles_and_identity_are_explicit() {
        let request = BuildPeriodsParams {
            start: date!(2025 - 01 - 04),
            end: date!(2025 - 04 - 04),
            business_day_convention: BusinessDayConvention::Unadjusted,
            payment_lag_days: 0,
            calendar_id: None,
            fixing_calendar_id: None,
            reset_lag_days: None,
            ..params()
        };
        assert!(payment_after_lag(date!(2025 - 01 - 04), -1, None).is_err());
        assert!(
            build_single_period(BuildPeriodsParams {
                calendar_id: Some("unknown"),
                payment_lag_days: 0,
                ..request
            })
            .is_err()
        );
        let period = build_single_period(request).expect("no business-day roles");
        assert_eq!(period.get_reset_date(), None);
        let closed = build_single_period(BuildPeriodsParams {
            reset_lag_days: Some(0),
            ..request
        })
        .expect("Saturday identity");
        assert_eq!(closed.get_reset_date(), Some(date!(2025 - 01 - 04)));
        // Saturday reset would follow the Friday preceding Sunday's payment.
        assert!(
            build_single_period(BuildPeriodsParams {
                end: date!(2025 - 01 - 05),
                frequency: Tenor::daily(),
                business_day_convention: BusinessDayConvention::Preceding,
                calendar_id: Some("weekends_only"),
                reset_lag_days: Some(0),
                ..request
            })
            .is_err()
        );
        for invalid in [
            BuildPeriodsParams {
                reset_lag_days: Some(1),
                ..request
            },
            BuildPeriodsParams {
                fixing_calendar_id: Some("unknown"),
                reset_lag_days: Some(0),
                ..request
            },
            BuildPeriodsParams {
                day_count: DayCount::Bus252,
                ..request
            },
            BuildPeriodsParams {
                payment_lag_days: 1,
                ..request
            },
            BuildPeriodsParams {
                business_day_convention: BusinessDayConvention::Following,
                ..request
            },
            BuildPeriodsParams {
                day_count: DayCount::ThirtyE360Isda,
                end_is_termination_date: None,
                ..request
            },
            BuildPeriodsParams {
                frequency: Tenor::monthly(),
                ..request
            },
        ] {
            assert!(build_single_period(invalid).is_err());
        }
        // Friday Jan 3 and Thursday Jan 2 count. New Year's Day is closed
        // in New York even though the payment calendar only closes weekends.
        let lagged = build_single_period(BuildPeriodsParams {
            calendar_id: Some("weekends_only"),
            fixing_calendar_id: Some("usny"),
            reset_lag_days: Some(3),
            ..request
        })
        .expect("independent fixing calendar");
        assert_eq!(lagged.get_reset_date(), Some(date!(2024 - 12 - 31)));
    }

    #[test]
    fn partial_queries_preserve_calculation_period_and_zero_fractions() {
        // 184 days between calendar month-ends, all using the leap end year's 366 days.
        let request = BuildPeriodsParams {
            start: date!(2024 - 06 - 30),
            end: date!(2024 - 12 - 31),
            frequency: Tenor::semi_annual(),
            grid: GridMode::EndOfMonth,
            day_count: DayCount::Act365L,
            reset_lag_days: None,
            ..params()
        };
        let period = build_single_period(request).expect("end-of-month coupon");
        assert_eq!(period.get_payment_date(), date!(2025 - 01 - 02));
        assert!((period.get_accrual_year_fraction() - 0.502_732_240_437_158_5).abs() < 1e-15);
        let slice = period
            .slice(request.start, date!(2024 - 07 - 01))
            .expect("one day");
        assert!(!slice.is_full_parent());
        assert!((slice.get_accrual_year_fraction() - 0.002_732_240_437_158_47).abs() < 1e-15);
        let metadata = slice
            .accrual(request.start, date!(2024 - 07 - 01), None)
            .expect("slice");
        assert_eq!(
            metadata.get_context().get_coupon_period(),
            Some((request.start, request.end))
        );
        assert!(period_accrual(&period, date!(2025 - 01 - 01), date!(2025 - 01 - 01)).is_err());
        let zero = build_single_period(BuildPeriodsParams {
            start: date!(2025 - 01 - 30),
            end: date!(2025 - 01 - 31),
            day_count: DayCount::ThirtyE360,
            frequency: Tenor::daily(),
            ..params()
        })
        .expect("30E/360 daily");
        assert_eq!(zero.get_accrual_year_fraction(), 0.0);
    }

    #[test]
    fn icma_retains_nominal_dates_for_imm_and_long_coupons() {
        let request = BuildPeriodsParams {
            start: date!(2025 - 03 - 19),
            end: date!(2025 - 06 - 18),
            grid: GridMode::QuarterlyImm,
            day_count: DayCount::ActActIsma,
            reset_lag_days: None,
            ..params()
        };
        // Consecutive quarterly third Wednesdays contribute exactly one quarter.
        let imm = build_single_period(request).expect("IMM quarter");
        assert_eq!(imm.get_accrual_year_fraction(), 0.25);
        let long = build_single_period(BuildPeriodsParams {
            start: date!(2024 - 11 - 15),
            end: date!(2025 - 07 - 15),
            grid: GridMode::Natural,
            frequency: Tenor::semi_annual(),
            stub: StubKind::LongFront,
            ..request
        })
        .expect("long front");
        // CASHFLOWS-001, 61/368 followed by a full half-year.
        assert!((long.get_accrual_year_fraction() - 0.665_760_869_565_217_4).abs() < 1e-15);
        let metadata = long
            .accrual(date!(2024 - 11 - 15), date!(2025 - 07 - 15), None)
            .expect("grid");
        assert_eq!(
            metadata.get_nominal_dates(),
            &[
                date!(2024 - 07 - 15),
                date!(2025 - 01 - 15),
                date!(2025 - 07 - 15)
            ]
        );
        let beyond = BuildPeriodsParams {
            start: date!(9999 - 11 - 15),
            end: date!(9999 - 12 - 15),
            grid: GridMode::Natural,
            calendar_id: None,
            fixing_calendar_id: None,
            payment_lag_days: 0,
            business_day_convention: BusinessDayConvention::Unadjusted,
            stub: StubKind::ShortBack,
            ..request
        };
        assert!(build_periods(beyond).is_err());
    }
}
