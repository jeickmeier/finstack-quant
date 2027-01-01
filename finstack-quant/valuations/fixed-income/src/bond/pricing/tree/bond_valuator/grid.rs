//! Time-grid mapping, exercise-candidate generation, and conditional discount-factor helpers.

use super::BondValuator;
use crate::bond::Bond;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, DayCountContext, adjust, calendar_by_id_strict,
};

pub(crate) struct PreparedTreeScheduleData {
    pub(crate) flows: Vec<(Date, finstack_quant_core::money::Money)>,
    pub(crate) event_dates: Vec<Date>,
    pub(crate) exercise_dates: Vec<Date>,
}

impl BondValuator {
    /// Nearest grid step to a time (used ONLY under explicit
    /// `TreeGridPolicy::SnappedSteps` per Owner Decision #29).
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

    /// Continuous fractional grid position (used ONLY under explicit
    /// `TreeGridPolicy::SnappedSteps` per Owner Decision #29).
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

    /// Discount-factor timing compensation (used ONLY under explicit
    /// `TreeGridPolicy::SnappedSteps` per Owner Decision #29).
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

    /// Exact grid step matching event time `t` within numerical tolerance
    /// (VALUATIONS-BONDS-04 §4: no node snapping, cash splitting, or
    /// off-grid timing compensation).
    pub(super) fn exact_step(time_steps: &[f64], t: f64, event_date: Date) -> Result<usize> {
        const TOL: f64 = 1.0e-11;
        let idx = time_steps.partition_point(|&g| g < t);
        let candidate = if idx == 0 {
            0
        } else if idx >= time_steps.len() {
            time_steps.len() - 1
        } else if (time_steps[idx] - t).abs() <= (t - time_steps[idx - 1]).abs() {
            idx
        } else {
            idx - 1
        };
        let diff = (time_steps[candidate] - t).abs();
        if diff <= TOL {
            Ok(candidate)
        } else {
            Err(finstack_quant_core::Error::Validation(format!(
                "BondValuator event date {event_date} (t={t:.12}) does not lie on an exact lattice node \
                 (nearest node step {candidate} is at t={:.12}, diff={diff:.3e})",
                time_steps[candidate]
            )))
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
        let business_day_convention = bond
            .cashflow_spec
            .business_day_convention()
            .unwrap_or(BusinessDayConvention::Unadjusted);
        if business_day_convention == BusinessDayConvention::Unadjusted {
            return Ok(contract_date);
        }
        let calendar =
            calendar_by_id_strict(bond.cashflow_spec.calendar_id().ok_or_else(|| {
                finstack_quant_core::Error::Validation("a payment calendar is required".into())
            })?)?;
        adjust(contract_date, business_day_convention, calendar)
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
    /// Collect mandatory tree-grid times and schedule data with an optional
    /// settlement buyer-claim cutoff `buyer_cutoff > as_of` (VALUATIONS-BONDS-02 §5
    /// & -12 §7).
    pub(crate) fn mandatory_grid_times_and_data_with_cutoff(
        bond: &Bond,
        schedule: &CashFlowSchedule,
        as_of: Date,
        grid_day_count: DayCount,
        buyer_cutoff: Option<Date>,
    ) -> Result<(Vec<f64>, PreparedTreeScheduleData)> {
        let event_dates = Self::exercise_event_dates(schedule);
        let mut exercise_dates = Vec::new();
        let snapped = bond.tree_grid_policy == Some(crate::bond::TreeGridPolicy::SnappedSteps);
        if let Some(ref call_put) = bond.call_put {
            for opt in call_put.calls.iter().chain(call_put.puts.iter()) {
                for contract_date in Self::right_exercise_dates_for_policy(
                    opt,
                    as_of,
                    bond.maturity,
                    &event_dates,
                    snapped,
                ) {
                    let settle = Self::exercise_settlement(bond, contract_date)?;
                    if let Some(cutoff) = buyer_cutoff
                        && settle <= cutoff
                    {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "Bond '{}' has exercise settlement date {settle} on or before settlement_date {cutoff}; \
                             contingent settlement buyer-claim bridge is unavailable",
                            bond.id.as_str()
                        )));
                    }
                    exercise_dates.push(settle);
                }
            }
            exercise_dates.sort_unstable();
            exercise_dates.dedup();
        }
        let has_as_of_exercise = exercise_dates.binary_search(&as_of).is_ok();
        let flows = if let Some(cutoff) = buyer_cutoff {
            bond.pricing_dated_cashflows_from_schedule(schedule, as_of, cutoff)?
                .into_iter()
                .filter(|(d, _)| *d > cutoff)
                .collect()
        } else if has_as_of_exercise {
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

    pub(crate) fn mandatory_grid_times_and_data(
        bond: &Bond,
        schedule: &CashFlowSchedule,
        as_of: Date,
        grid_day_count: DayCount,
    ) -> Result<(Vec<f64>, PreparedTreeScheduleData)> {
        Self::mandatory_grid_times_and_data_with_cutoff(bond, schedule, as_of, grid_day_count, None)
    }

    /// Exact contractual exercise dates of a right clipped to `[first, last]`:
    /// the window boundaries and every contractual schedule event date strictly
    /// inside the window, with NO synthetic month-end injection
    /// (VALUATIONS-BONDS-04 §3 & VALUATIONS-BONDS-06).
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

    /// Exercise candidates honoring `TreeGridPolicy::SnappedSteps` (Owner
    /// Decision #29 Part 2) for legacy fixed-step continuous-window vendor screens.
    pub(crate) fn right_exercise_dates_for_policy(
        right: &crate::bond::CallPut,
        as_of: Date,
        maturity: Date,
        event_dates: &[Date],
        snapped_vendor_screen: bool,
    ) -> Vec<Date> {
        let first = right.start.max(as_of);
        let last = right.end.min(maturity);
        let mut dates = Self::exercise_candidates(first, last, event_dates);
        if !snapped_vendor_screen || first >= last {
            return dates;
        }
        let mut month_end = finstack_quant_core::dates::DateExt::end_of_month(first);
        while month_end < last {
            dates.push(month_end);
            month_end = finstack_quant_core::dates::DateExt::end_of_month(
                month_end + time::Duration::days(1),
            );
        }
        dates.sort_unstable();
        dates.dedup();
        dates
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
}
