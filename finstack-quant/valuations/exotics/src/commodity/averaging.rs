//! Shared business-day averaging for commodity floating legs.
//!
//! Both the `commodity_swap` floating leg and the
//! `commodity_swaption` forward swap rate
//! average daily business-day prices over each contractual observation period.
//! Payment adjustments leave these observation dates unchanged. The
//! averaging windows are **half-open** `[start, end)` so a shared boundary is
//! never observed by two adjacent periods; the final period sets
//! `include_end = true` so the swap maturity date is observed exactly once.

use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DateExt, calendar_by_id_strict};

/// Observation-date filter shared by the swap floating leg and the swaption
/// forward swap rate: weekends are excluded, plus the holidays of `calendar_id`
/// when one is configured.
///
/// # Arguments
/// * `calendar_id` - Registered holiday calendar; `None` filters weekends only.
///
/// # Errors
///
/// Returns an error when `calendar_id` names an unregistered calendar.
pub(crate) fn business_day_filter(
    calendar_id: Option<&str>,
) -> Result<impl Fn(Date) -> Result<bool> + use<>> {
    let calendar = calendar_id.map(calendar_by_id_strict).transpose()?;
    Ok(move |date: Date| {
        if date.is_weekend() {
            return Ok(false);
        }
        match calendar {
            Some(cal) => cal.is_business_day(date),
            None => Ok(true),
        }
    })
}

/// Build contractual commodity observation periods and separately adjusted payments.
///
/// # Arguments
/// * `start` - Inclusive contractual observation start before payment adjustments.
/// * `maturity` - Final contractual observation date; must follow `start`.
/// * `frequency` - Positive interval between commodity settlement periods.
/// * `calendar_id` - Registered payment and observation calendar; absent calendars leave payments unadjusted.
/// * `business_day_convention` - Payment adjustment applied only when a calendar is supplied.
pub(crate) fn commodity_periods(
    start: Date,
    maturity: Date,
    frequency: finstack_quant_core::dates::Tenor,
    calendar_id: Option<&str>,
    business_day_convention: finstack_quant_core::dates::BusinessDayConvention,
) -> Result<Vec<finstack_quant_cashflows::builder::SchedulePeriod>> {
    use finstack_quant_cashflows::builder::{BuildPeriodsParams, build_periods};
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind};
    build_periods(BuildPeriodsParams {
        start,
        end: maturity,
        frequency,
        stub: StubKind::ShortBack,
        business_day_convention: if calendar_id.is_some() {
            business_day_convention
        } else {
            BusinessDayConvention::Unadjusted
        },
        calendar_id: Some(calendar_id.unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID)),
        grid: finstack_quant_core::dates::GridMode::Natural,
        day_count: DayCount::Act365F,
        payment_lag_days: 0,
        end_is_termination_date: Some(true),
        fixing_calendar_id: None,
        reset_lag_days: None,
        adjust_accrual_dates: false,
    })
}

/// Average `get_price` over the business days of the half-open window
/// `[obs_start, obs_end)`, optionally including `obs_end` itself (used by
/// the final period of a schedule so the maturity date is observed exactly
/// once across the whole swap).
///
/// `is_business_day` filters observation dates (weekends/holidays).
/// `get_price` failures (missing fixings, curve coverage) are propagated —
/// never silently substituted (W-11 policy).
///
/// Degenerate windows with no business-day observations fall back to a
/// single mid-window observation.
pub(crate) fn business_day_average_price(
    get_price: impl Fn(Date) -> Result<f64>,
    is_business_day: impl Fn(Date) -> Result<bool>,
    obs_start: Date,
    obs_end: Date,
    include_end: bool,
) -> Result<f64> {
    // Compensated (Neumaier) summation keeps the average accurate over a
    // long observation window — a multi-month period can sum many hundreds
    // of daily observations.
    let mut sum = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    let mut count = 0u64;
    let mut current = obs_start;

    while current < obs_end {
        if is_business_day(current)? {
            sum.add(get_price(current)?)?;
            count += 1;
        }
        current += time::Duration::days(1);
    }
    if include_end && obs_end >= obs_start && is_business_day(obs_end)? {
        sum.add(get_price(obs_end)?)?;
        count += 1;
    }

    if count == 0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Commodity observation window [{obs_start}, {obs_end}{}] contains no business days",
            if include_end { "]" } else { ")" }
        )));
    }

    Ok(sum.get_total()? / count as f64)
}

/// Count `(projected_observations, total_observations)` across the half-open window
/// `[obs_start, obs_end)` (optionally including `obs_end`), where an observation
/// is projected from the forward curve iff `date >= as_of`.
pub(crate) fn business_day_observation_weights(
    is_business_day: impl Fn(Date) -> Result<bool>,
    obs_start: Date,
    obs_end: Date,
    include_end: bool,
    as_of: Date,
) -> Result<(u64, u64)> {
    let mut projected = 0u64;
    let mut total = 0u64;
    let mut current = obs_start;

    while current < obs_end {
        if is_business_day(current)? {
            total += 1;
            if current >= as_of {
                projected += 1;
            }
        }
        current += time::Duration::days(1);
    }
    if include_end && obs_end >= obs_start && is_business_day(obs_end)? {
        total += 1;
        if obs_end >= as_of {
            projected += 1;
        }
    }

    if total == 0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Commodity observation window [{obs_start}, {obs_end}{}] contains no business days",
            if include_end { "]" } else { ")" }
        )));
    }

    Ok((projected, total))
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Month;

    fn d(year: i32, month: Month, day: u8) -> Date {
        Date::from_calendar_date(year, month, day).expect("valid date")
    }

    /// Adjacent half-open windows must partition the observation dates: the
    /// shared boundary date is observed exactly once (by the later window's
    /// start, not the earlier window's end).
    #[test]
    fn adjacent_windows_do_not_double_count_boundary() {
        // 2025-07-01 (Tue) .. 2025-07-31 (Thu) — boundary 2025-07-16 (Wed).
        let start = d(2025, Month::July, 1);
        let boundary = d(2025, Month::July, 16);
        let end = d(2025, Month::July, 31);

        // Price = 1.0 only on the boundary date; 0 elsewhere. The total
        // count of boundary observations across both windows must be 1.
        let price = |date: Date| -> Result<f64> { Ok(if date == boundary { 1.0 } else { 0.0 }) };

        // July 16–31 contains twelve weekdays. The first window excludes
        // July 16 and the final window includes it and July 31.
        let filter = business_day_filter(None).expect("weekdays");
        let left = business_day_average_price(price, &filter, start, boundary, false)
            .expect("left average");
        let right =
            business_day_average_price(price, &filter, boundary, end, true).expect("right average");
        assert_eq!(left, 0.0);
        assert!((right - 0.08333333333333333).abs() < 1e-12);
    }

    /// The final period includes the maturity date exactly once.
    #[test]
    fn include_end_observes_final_date() {
        let start = d(2025, Month::July, 28); // Mon
        let end = d(2025, Month::July, 31); // Thu

        let price = |date: Date| -> Result<f64> { Ok(if date == end { 1.0 } else { 0.0 }) };

        let filter = business_day_filter(None).expect("weekdays");
        let without =
            business_day_average_price(price, &filter, start, end, false).expect("avg without end");
        let with = business_day_average_price(price, &filter, start, end, true).expect("avg");

        assert!(without.abs() < 1e-12, "half-open window must exclude end");
        // With include_end: Mon, Tue, Wed, Thu = 4 observations, one hit.
        assert!(
            (with - 0.25).abs() < 1e-12,
            "final window must observe the end date once: got {with}"
        );
    }

    /// Errors from the price source propagate (no silent substitution).
    #[test]
    fn price_errors_propagate() {
        let start = d(2025, Month::July, 1);
        let end = d(2025, Month::July, 10);
        let price = |_d: Date| -> Result<f64> {
            Err(finstack_quant_core::Error::Validation("no coverage".into()))
        };
        let error = business_day_average_price(
            price,
            business_day_filter(None).expect("weekdays"),
            start,
            end,
            false,
        )
        .expect_err("missing prices");
        assert!(
            matches!(error, finstack_quant_core::Error::Validation(message) if message == "no coverage")
        );
    }

    #[test]
    fn empty_business_day_window_is_rejected() {
        // Weekend-only window: Sat 2025-07-05 .. Mon 2025-07-07 (half-open).
        let start = d(2025, Month::July, 5);
        let end = d(2025, Month::July, 7);
        let filter = business_day_filter(None).expect("weekdays");
        let avg_err = business_day_average_price(|_| Ok(100.0), &filter, start, end, false)
            .expect_err("empty average window must error");
        assert!(avg_err.to_string().contains("contains no business days"));
        let weight_err = business_day_observation_weights(&filter, start, end, false, start)
            .expect_err("empty weight window must error");
        assert!(weight_err.to_string().contains("contains no business days"));
    }
}
