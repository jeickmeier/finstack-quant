//! Time-grid mapping, exercise-candidate generation, and conditional discount-factor helpers.

use super::BondValuator;
use crate::bond::Bond;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, DayCountContext, adjust, calendar_by_id_strict,
};
use time::Duration;

pub(crate) struct PreparedTreeScheduleData {
    pub(crate) flows: Vec<(Date, finstack_quant_core::money::Money)>,
    pub(crate) event_dates: Vec<Date>,
    pub(crate) exercise_dates: Vec<Date>,
}

impl BondValuator {
    /// Nearest grid step to a time (year fraction), clamped to the grid.
    pub(super) fn nearest_step(time_steps: &[f64], t: f64) -> usize {
        let n = time_steps.len() - 1;
        if t <= time_steps[0] {
            return 0;
        }
        if t >= time_steps[n] {
            return n;
        }
        let upper = time_steps.partition_point(|&g| g <= t);
        let lower = upper - 1;
        if (t - time_steps[lower]) <= (time_steps[upper] - t) {
            lower
        } else {
            upper
        }
    }

    /// Continuous (fractional) grid position of a time, clamped to
    /// `[0, n]`. The integer part is the lower bracketing step; the
    /// fractional part is the position within that interval.
    pub(super) fn fractional_step(time_steps: &[f64], t: f64) -> f64 {
        let n = time_steps.len() - 1;
        if t <= time_steps[0] {
            return 0.0;
        }
        if t >= time_steps[n] {
            return n as f64;
        }
        let upper = time_steps.partition_point(|&g| g <= t);
        let lower = upper - 1;
        let segment = time_steps[upper] - time_steps[lower];
        lower as f64
            + if segment > 0.0 {
                (t - time_steps[lower]) / segment
            } else {
                0.0
            }
    }

    /// Date on which an exercise with contractual date `contract_date` settles:
    /// the next business day under the bond's calendar when the contractual
    /// date is a holiday, otherwise the date itself.
    ///
    /// A call or put that falls on a holiday is paid on the next business day
    /// with no further interest, so the tree discounts its payoff from that day
    /// and places it on the node of the coupon paid the same day. Accrued
    /// interest and outstanding principal stay on the contractual date.
    ///
    /// # Arguments
    ///
    /// * `bond` - Contract whose schedule names the holiday calendar.
    /// * `contract_date` - Exercise date written in the call or put schedule.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the bond's calendar ID is not registered.
    pub(crate) fn exercise_settlement(bond: &Bond, contract_date: Date) -> Result<Date> {
        let schedule = bond.cashflow_spec.schedule();
        let business_day_convention = schedule.get_business_day_convention();
        if business_day_convention == BusinessDayConvention::Unadjusted {
            return Ok(contract_date);
        }
        let calendar = calendar_by_id_strict(
            schedule
                .get_calendar_id()
                .ok_or_else(|| {
                    finstack_quant_core::Error::Validation("a payment calendar is required".into())
                })?
                .as_str(),
        )?;
        adjust(contract_date, BusinessDayConvention::Following, calendar)
    }

    /// Collect the bond's mandatory tree-grid times (year fractions from
    /// `as_of`): all future cashflow dates plus every call/put exercise
    /// date. Used to calibrate a Hull-White tree whose grid passes exactly
    /// through coupon and exercise events.
    ///
    /// # Arguments
    ///
    /// * `bond` - Contract providing settlement terms and exercise rights.
    /// * `schedule` - Full scenario schedule used again for rollback.
    /// * `as_of` - Root date for entitlement and grid year fractions.
    /// * `grid_day_count` - Day count of the tree discount curve.
    ///
    /// # Errors
    ///
    /// Returns `Err` if entitlement or day-count computation fails.
    pub(crate) fn mandatory_grid_times_and_data(
        bond: &Bond,
        schedule: &CashFlowSchedule,
        as_of: Date,
        grid_day_count: DayCount,
    ) -> Result<(Vec<f64>, PreparedTreeScheduleData)> {
        let event_dates = Self::exercise_event_dates(schedule);
        let mut exercise_dates = Vec::new();
        if let Some(ref call_put) = bond.call_put {
            for opt in call_put.calls.iter().chain(call_put.puts.iter()) {
                for contract_date in
                    Self::right_exercise_dates(opt, as_of, bond.maturity, &event_dates)
                {
                    exercise_dates.push(Self::exercise_settlement(bond, contract_date)?);
                }
            }
            exercise_dates.sort_unstable();
            exercise_dates.dedup();
        }
        let has_as_of_exercise = exercise_dates.binary_search(&as_of).is_ok();
        let flows = if has_as_of_exercise {
            bond.pricing_dated_cashflows_from_schedule_inclusive(schedule, as_of, as_of)?
        } else {
            bond.pricing_dated_cashflows_from_schedule(schedule, as_of, as_of)?
        };
        let mut dates: Vec<Date> = Vec::with_capacity(flows.len() + exercise_dates.len());
        for &(d, _) in &flows {
            if d > as_of {
                dates.push(d);
            }
        }
        for &d in &exercise_dates {
            if d > as_of {
                dates.push(d);
            }
        }
        dates.sort_unstable();
        dates.dedup();

        let ctx = DayCountContext::default();
        let mut times = Vec::with_capacity(dates.len());
        for d in dates {
            times.push(grid_day_count.year_fraction(as_of, d, ctx)?);
        }
        Ok((
            times,
            PreparedTreeScheduleData {
                flows,
                event_dates,
                exercise_dates,
            },
        ))
    }

    /// Exercise dates of a right whose window is clipped to `[first, last]`:
    /// the window ends, every event date strictly inside it and every
    /// month-end inside it.
    ///
    /// Callers pass the bond's schedule dates (coupons, amortization) and, for
    /// return floors, the protection and contractual-call breakpoints. This
    /// replaces exercise on every calendar day, which put one tree node per
    /// day of a window. Measured on six callable, puttable and return-floor
    /// fixtures (`fixed-income/tests/bond/exercise_grid.rs`) the candidate set
    /// prices within 0.005 per 100 of daily exercise; window ends and coupon
    /// dates alone moved them by up to 0.094 per 100, so the month-end
    /// anchors stay. A 5-year window drops from ~1,830 exercise dates to ~70.
    ///
    /// Returns an empty set when `first > last`.
    pub(crate) fn exercise_candidates(first: Date, last: Date, event_dates: &[Date]) -> Vec<Date> {
        if first > last {
            return Vec::new();
        }
        let mut dates = Vec::with_capacity(event_dates.len() + 2);
        dates.push(first);
        dates.extend(
            event_dates
                .iter()
                .copied()
                .filter(|date| *date > first && *date < last),
        );
        let mut month_end = first.end_of_month();
        while month_end < last {
            dates.push(month_end);
            month_end = (month_end + Duration::days(1)).end_of_month();
        }
        dates.push(last);
        dates.sort_unstable();
        dates.dedup();
        dates
    }

    /// Sorted, distinct dates of every flow in `schedule`: the event dates
    /// that split an exercise window into candidate decisions.
    pub(crate) fn exercise_event_dates(
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
    ) -> Vec<Date> {
        let mut dates: Vec<Date> = schedule
            .get_flows()
            .iter()
            .map(|flow| flow.get_date())
            .collect();
        dates.sort_unstable();
        dates.dedup();
        dates
    }

    /// Exercise candidates of one call/put right, clipped to `[as_of, maturity]`.
    pub(super) fn right_exercise_dates(
        right: &crate::bond::CallPut,
        as_of: Date,
        maturity: Date,
        event_dates: &[Date],
    ) -> Vec<Date> {
        Self::exercise_candidates(right.start.max(as_of), right.end.min(maturity), event_dates)
    }

    pub(crate) fn make_whole_call_price(
        spec: &crate::bond::MakeWholeSpec,
        reference_curve: &dyn finstack_quant_core::market_data::traits::Discounting,
        exercise_date: Date,
        flows: &[(Date, finstack_quant_core::money::Money)],
        floor_price: f64,
        accrued_cash: f64,
    ) -> Result<f64> {
        let spread = spec.spread_bp / 10_000.0;

        let mut pv_remaining = 0.0;
        for (payment_date, amount) in flows {
            if *payment_date <= exercise_date {
                continue;
            }
            let amount = amount.amount();
            if amount.abs() <= f64::EPSILON {
                continue;
            }
            let tau = reference_curve.day_count().year_fraction(
                exercise_date,
                *payment_date,
                DayCountContext::default(),
            )?;
            let df_ratio = reference_curve.df_between_dates(exercise_date, *payment_date)?;
            pv_remaining += amount * df_ratio * (-spread * tau).exp();
        }

        // `pv_remaining` is the dirty reference value at the exercise date:
        // the next full coupon includes interest accrued through that date.
        // Compare like with like by removing accrued before applying the clean
        // contractual floor. The caller adds accrued exactly once afterward.
        Ok(floor_price.max(pv_remaining - accrued_cash))
    }

    pub(super) fn value_at_step_time(
        cash_value_at_event_time: f64,
        event_date: Date,
        step: usize,
        step_discount_factors: &[f64],
        discount_curve: &dyn finstack_quant_core::market_data::traits::Discounting,
        as_of: Date,
    ) -> Result<f64> {
        let step_df = step_discount_factors.get(step).copied().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "BondValuator step {step} is outside its discount-factor grid"
            ))
        })?;
        if !step_df.is_finite() || step_df <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "BondValuator conditional discount factor at step {step} must be positive, got {step_df}"
            )));
        }
        let event_df = discount_curve.df_between_dates(as_of, event_date)?;
        if !event_df.is_finite() || event_df <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "BondValuator conditional discount factor for event date {event_date} must be positive and finite, got {event_df}"
            )));
        }
        Ok(cash_value_at_event_time * event_df / step_df)
    }
}
