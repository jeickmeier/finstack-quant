//! Common TRS types shared between equity and fixed income TRS.
//!
//! This module provides shared types used by both `EquityTotalReturnSwap`
//! and `FiIndexTotalReturnSwap` instruments.

use finstack_quant_cashflows::builder::ScheduleParams;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, HolidayCalendar, Schedule, adjust, calendar_by_id_strict,
};

/// Schedule specification for TRS payment periods.
///
/// Defines the payment schedule and frequency for both legs of the TRS.
/// This is shared between equity and fixed income TRS instruments.
///
/// # Reset dates
///
/// The underlying is observed on *reset dates*: each accrual boundary moved to
/// the next business day of `params.calendar_id` when it falls on a weekend or
/// holiday, whether or not `params.adjust_accrual_dates` moves the financing
/// accruals. Both legs of a period pay `params.payment_lag_days` business days
/// after its closing reset. The schedule calendar is therefore the
/// underlying's trading calendar. It is a required field and has no fallback:
/// name the exchange (`"nyse"`), or join it to the payment calendar
/// (`"nyse+usny"`) when resets must be good days in both.
///
/// # Examples
///
/// ```
/// use finstack_quant_valuations_core::instruments::TrsScheduleSpec;
/// use finstack_quant_cashflows::builder::ScheduleParams;
/// use finstack_quant_core::dates::{Date, Tenor, DayCount, BusinessDayConvention, StubKind};
///
/// let schedule = TrsScheduleSpec::from_params(
///     Date::from_calendar_date(2024, time::Month::January, 1).unwrap(),
///     Date::from_calendar_date(2025, time::Month::January, 1).unwrap(),
///     ScheduleParams {
///         frequency: Tenor::quarterly(),
///         day_count: DayCount::Act360,
///         business_day_convention: BusinessDayConvention::Following,
///         calendar_id: "weekends_only".into(),
///         stub: StubKind::None,
///         end_of_month: false,
///         payment_lag_days: 0,
///         adjust_accrual_dates: false,
///         roll_rule: finstack_quant_cashflows::builder::RollRule::None,
///     },
/// );
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrsScheduleSpec {
    /// Start date for the TRS leg.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start: Date,
    /// End date for the TRS leg.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub end: Date,
    /// Schedule parameters (frequency, day count, business_day_convention, calendar, stub).
    ///
    /// `calendar_id` is also the underlying's trading calendar: a reset on a
    /// non-business day moves to the next business day, even when
    /// `adjust_accrual_dates` is false. `business_day_convention` moves the
    /// accrual boundaries when `adjust_accrual_dates` is true, and term
    /// financing resets.
    pub params: ScheduleParams,
}

impl TrsScheduleSpec {
    /// Creates a schedule specification from start/end dates and schedule parameters.
    pub fn from_params(start: Date, end: Date, schedule: ScheduleParams) -> Self {
        Self {
            start,
            end,
            params: schedule,
        }
    }

    /// Validate the accrual interval, calendar, and generated period schedule.
    ///
    /// # Arguments
    ///
    /// * `context` - Instrument name included in validation diagnostics.
    pub fn validate(&self, context: &str) -> finstack_quant_core::Result<()> {
        if self.start >= self.end {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{context} schedule start must precede end"
            )));
        }
        // A schedule holds at least one accrual period by construction.
        self.accrual_dates()?;
        Ok(())
    }

    fn calendar(&self) -> finstack_quant_core::Result<&'static dyn HolidayCalendar> {
        calendar_by_id_strict(&self.params.calendar_id)
    }

    /// Builds the accrual boundaries of the financing leg, with the payment
    /// date of each period.
    ///
    /// The boundaries are the financing accrual dates; the dates on which the
    /// underlying is observed are [`Self::reset_dates`].
    pub fn period_schedule(&self) -> finstack_quant_core::Result<Schedule> {
        let calendar = self.calendar()?;
        let dates = self.accrual_dates()?;
        let payment_dates = dates
            .iter()
            .skip(1)
            .map(|&end| {
                self.reset_on(end, calendar)?
                    .add_business_days(self.params.payment_lag_days, calendar)
            })
            .collect::<finstack_quant_core::Result<_>>()?;
        Schedule::new(dates, payment_dates, Vec::new())
    }

    /// Financing accrual boundaries: the first start, then each period's end.
    pub(crate) fn accrual_dates(&self) -> finstack_quant_core::Result<Vec<Date>> {
        use finstack_quant_cashflows::builder::{BuildPeriodsParams, build_periods};

        let periods = build_periods(BuildPeriodsParams::from_schedule(
            &self.params,
            self.start,
            self.end,
            None,
        ))?;
        let mut dates = Vec::with_capacity(periods.len() + 1);
        if let Some(first) = periods.first() {
            dates.push(first.accrual_start);
            dates.extend(periods.iter().map(|period| period.accrual_end));
        }
        Ok(dates)
    }

    /// Dates on which the underlying is observed: the first period's start,
    /// then each period's end.
    ///
    /// Two boundaries that fall in the same closed interval of the calendar
    /// (a daily schedule over a weekend) share one reset date.
    ///
    /// # Errors
    ///
    /// Returns an error when the schedule or its calendar cannot be built.
    pub fn reset_dates(&self) -> finstack_quant_core::Result<Vec<Date>> {
        let calendar = self.calendar()?;
        self.accrual_dates()?
            .into_iter()
            .map(|date| self.reset_on(date, calendar))
            .collect()
    }

    /// Reset date of an accrual boundary: the boundary itself on a business
    /// day of `params.calendar_id`, otherwise the next business day.
    ///
    /// When `params.adjust_accrual_dates` is true the boundary is first moved
    /// under `params.business_day_convention`, as the financing accrual is, so
    /// both legs share the adjusted date.
    ///
    /// # Arguments
    ///
    /// * `accrual_date` - Start or end of a period, as scheduled or already
    ///   adjusted. A date that is already a reset date is returned unchanged.
    ///
    /// # Errors
    ///
    /// Returns an error when `params.calendar_id` is not a known calendar.
    pub fn reset_date_for(&self, accrual_date: Date) -> finstack_quant_core::Result<Date> {
        self.reset_on(accrual_date, self.calendar()?)
    }

    fn reset_on(
        &self,
        accrual_date: Date,
        calendar: &dyn HolidayCalendar,
    ) -> finstack_quant_core::Result<Date> {
        let boundary = if self.params.adjust_accrual_dates {
            adjust(accrual_date, self.params.business_day_convention, calendar)?
        } else {
            accrual_date
        };
        adjust(boundary, BusinessDayConvention::Following, calendar)
    }

    /// Payment date of both legs for the period ending on `accrual_end`.
    ///
    /// The period's closing reset date ([`Self::reset_date_for`]) plus
    /// `params.payment_lag_days` business days, so a period is never paid
    /// before the level that fixes it.
    ///
    /// # Arguments
    ///
    /// * `accrual_end` - End of the period, as scheduled, adjusted, or as its
    ///   reset date.
    ///
    /// # Errors
    ///
    /// Returns an error when `params.calendar_id` is not a known calendar.
    pub fn payment_date_for(&self, accrual_end: Date) -> finstack_quant_core::Result<Date> {
        let calendar = self.calendar()?;
        self.reset_on(accrual_end, calendar)?
            .add_business_days(self.params.payment_lag_days, calendar)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_cashflows::builder::RollRule;
    use finstack_quant_core::dates::{DayCount, StubKind, Tenor};
    use time::macros::date;

    fn quarterly_act360() -> ScheduleParams {
        ScheduleParams {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "weekends_only".into(),
            stub: StubKind::ShortFront,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: RollRule::None,
        }
    }

    /// Saturday 2025-02-15 is followed by Presidents' Day, Monday the 17th,
    /// which New York and NYSE observe: the next trading day is Tuesday the
    /// 18th. The other 15ths are weekdays except Saturday 2025-11-15, whose
    /// next trading day is Monday the 17th.
    #[test]
    fn resets_move_to_the_next_trading_day_and_accruals_stay() {
        let mut params = quarterly_act360();
        params.calendar_id = "nyse".into();
        params.adjust_accrual_dates = false;
        let spec =
            TrsScheduleSpec::from_params(date!(2024 - 11 - 15), date!(2025 - 11 - 15), params);
        assert_eq!(
            spec.reset_dates().expect("resets"),
            [
                date!(2024 - 11 - 15),
                date!(2025 - 02 - 18),
                date!(2025 - 05 - 15),
                date!(2025 - 08 - 15),
                date!(2025 - 11 - 17),
            ]
        );
        assert_eq!(
            spec.period_schedule().expect("schedule").get_dates(),
            [
                date!(2024 - 11 - 15),
                date!(2025 - 02 - 15),
                date!(2025 - 05 - 15),
                date!(2025 - 08 - 15),
                date!(2025 - 11 - 15),
            ]
        );
    }

    /// Sunday 2024-06-30 under Modified Following. Unadjusted, the reset is
    /// Monday 1 July and payment follows it. With `adjust_accrual_dates` the
    /// boundary itself is Friday 28 June, a business day, and is the reset.
    #[test]
    fn payment_follows_the_closing_reset() {
        for (adjusted, lag, reset, payment) in [
            (false, 0, date!(2024 - 07 - 01), date!(2024 - 07 - 01)),
            (false, 2, date!(2024 - 07 - 01), date!(2024 - 07 - 03)),
            (true, 0, date!(2024 - 06 - 28), date!(2024 - 06 - 28)),
            (true, 2, date!(2024 - 06 - 28), date!(2024 - 07 - 02)),
        ] {
            let mut params = quarterly_act360();
            params.calendar_id = "weekends_only".into();
            params.business_day_convention = BusinessDayConvention::ModifiedFollowing;
            params.adjust_accrual_dates = adjusted;
            params.payment_lag_days = lag;
            let spec =
                TrsScheduleSpec::from_params(date!(2024 - 03 - 30), date!(2024 - 06 - 30), params);
            assert_eq!(spec.reset_dates().expect("resets").last(), Some(&reset));
            assert_eq!(
                spec.period_schedule()
                    .expect("schedule")
                    .get_payment_dates(),
                vec![payment]
            );
            assert_eq!(
                spec.payment_date_for(date!(2024 - 06 - 30))
                    .expect("payment"),
                payment
            );
            assert_eq!(spec.payment_date_for(reset).expect("payment"), payment);
        }
    }
}
