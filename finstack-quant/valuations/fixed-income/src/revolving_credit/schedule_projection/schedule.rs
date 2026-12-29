//! Revolving-credit payment/reset schedule construction and floating-rate projection.

use super::super::types::RevolvingCredit;
use finstack_quant_cashflows::builder::{
    FloatingLegCompounding, FloatingRateSpec, RateSpec, SchedulePeriod,
};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DateExt, DayCount, DayCountContext, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_valuations_core::instruments::pricing::overnight::{
    OvernightCouponProjectionInput, OvernightProjectionCurve, project_overnight_coupon,
};
use finstack_quant_valuations_core::instruments::pricing::overnight_conventions;

/// Historical fixing series of a floating-rate facility's index, when the
/// market carries one; `Ok(None)` for fixed-rate facilities or a missing series.
pub(crate) fn resolve_fixings<'a>(
    facility: &RevolvingCredit,
    market: &'a MarketContext,
) -> Result<Option<&'a ScalarTimeSeries>> {
    match &facility.rate {
        RateSpec::Floating(spec) => {
            let index_id = finstack_quant_core::market_data::fixings::validate_fixing_index_id(
                spec.index_id.as_ref(),
            )?;
            let series_id = finstack_quant_core::market_data::fixings::fixing_series_id(index_id);
            match market.get_series(&series_id) {
                Ok(series) => Ok(Some(series)),
                Err(err) if err.kind() == finstack_quant_core::ErrorKind::NotFound => Ok(None),
                Err(err) => Err(err),
            }
        }
        RateSpec::Fixed { .. } => Ok(None),
    }
}

/// Build the canonical accrual/payment periods for a revolving credit facility.
///
/// Accrual boundaries remain unadjusted while payment dates follow the
/// facility's `business_day_convention`, `calendar_id` and
/// `payment_lag_days`. Keeping the complete period objects prevents
/// payment-date adjustment from changing contractual accrual.
pub(crate) fn build_payment_periods(
    facility: &RevolvingCredit,
) -> Result<Vec<finstack_quant_cashflows::builder::SchedulePeriod>> {
    build_payment_periods_to(facility, facility.maturity, facility.maturity)
}

/// Build the canonical accrual/payment periods for a revolving credit facility
/// that ends on `effective_maturity`. The periods are those of the grid that
/// runs to `grid_end`, so an early end does not move the dates before it.
pub(crate) fn build_payment_periods_to(
    facility: &RevolvingCredit,
    grid_end: Date,
    effective_maturity: Date,
) -> Result<Vec<finstack_quant_cashflows::builder::SchedulePeriod>> {
    use finstack_quant_cashflows::builder::{BuildPeriodsParams, build_periods_until};

    if effective_maturity <= facility.issue_date {
        return Err(finstack_quant_core::Error::Validation(format!(
            "RevolvingCredit '{}': effective maturity {effective_maturity} must be after issue_date {}",
            facility.id, facility.issue_date
        )));
    }

    let params = BuildPeriodsParams {
        start: facility.issue_date,
        end: grid_end,
        frequency: facility.frequency,
        stub: facility.stub,
        business_day_convention: facility.business_day_convention,
        calendar_id: schedule_calendar_id(facility),
        end_of_month: false,
        day_count: facility.day_count,
        payment_lag_days: facility.payment_lag_days as i32,
        reset_lag_days: None,
        adjust_accrual_dates: false,
        roll_rule: finstack_quant_cashflows::builder::RollRule::None,
    };
    let periods = build_periods_until(params, effective_maturity)?;

    if periods.is_empty() {
        return Err(finstack_quant_core::InputError::TooFewPoints.into());
    }
    Ok(periods)
}

/// Build payment schedule dates for a revolving credit facility.
///
/// Generates a payment schedule from commitment to maturity with the facility's
/// payment frequency, applying calendar adjustments if configured.
///
/// # Arguments
///
/// * `facility` - The revolving credit facility
///
/// # Returns
///
/// The commitment date followed by each period's payment date.
///
/// # Errors
///
/// Returns an error if the schedule builder fails or produces fewer than 2 dates.
pub(crate) fn build_payment_dates(facility: &RevolvingCredit) -> Result<Vec<Date>> {
    let periods = build_payment_periods(facility)?;
    let payment_dates: Vec<Date> = std::iter::once(facility.issue_date)
        .chain(periods.into_iter().map(|period| period.payment_date))
        .collect();

    if payment_dates.len() < 2 {
        return Err(finstack_quant_core::InputError::TooFewPoints.into());
    }

    Ok(payment_dates)
}

/// Build contractual accrual-boundary dates used for MC state observations.
///
/// The first date is the commitment date and each subsequent date is an
/// unadjusted accrual end. Payment adjustment is applied only when emitting the
/// corresponding cashflow.
pub(crate) fn build_accrual_boundary_dates(facility: &RevolvingCredit) -> Result<Vec<Date>> {
    let periods = build_payment_periods(facility)?;
    Ok(std::iter::once(facility.issue_date)
        .chain(periods.into_iter().map(|period| period.accrual_end))
        .collect())
}

/// Build the Monte Carlo observation dates: contractual accrual boundaries
/// plus every floating-rate reset date strictly inside the facility life,
/// sorted and deduplicated.
///
/// The path generator records factor state on these dates, so a reset
/// frequency shorter than the payment frequency sees a fresh short-rate
/// observation at each reset rather than at the accrual-period start only.
pub(crate) fn build_observation_dates(facility: &RevolvingCredit) -> Result<Vec<Date>> {
    let mut dates = build_accrual_boundary_dates(facility)?;
    if let Some(resets) = build_reset_dates(facility)? {
        dates.extend(
            resets
                .into_iter()
                .filter(|&reset| reset > facility.issue_date && reset < facility.maturity),
        );
    }
    // Commitment, margin and fee steps slice accrual in both engines, so the
    // path is observed on them too.
    dates.extend(
        facility
            .step_dates()
            .into_iter()
            .filter(|&step| step > facility.issue_date && step < facility.maturity),
    );
    dates.sort_unstable();
    dates.dedup();
    Ok(dates)
}

/// Settlement midpoint for utilization changes over a live constant-commitment interval.
///
/// # Arguments
///
/// * `start` - Later of valuation and the start of the constant-commitment interval.
/// * `end` - Next commitment change or accrual end, strictly after `start`.
pub(crate) fn principal_date(start: Date, end: Date) -> Date {
    start + time::Duration::days(((end - start).whole_days() / 2).max(1))
}

/// Floating-rate parameters in force on `date`: the facility spec with the
/// cumulative margin step delta applied to the spread.
///
/// # Arguments
///
/// * `facility` - Facility carrying `margin_steps`.
/// * `spec` - The facility's floating-rate specification.
/// * `date` - Accrual date the margin is evaluated on.
pub(crate) fn floating_params_at(
    facility: &RevolvingCredit,
    spec: &finstack_quant_cashflows::builder::FloatingRateSpec,
    date: Date,
) -> Result<finstack_quant_cashflows::builder::FloatingRateParams> {
    let mut params = finstack_quant_cashflows::builder::FloatingRateParams::try_from(spec)?;
    params.spread_bp += facility.margin_delta_bp_at(date);
    Ok(params)
}

/// Fixed all-in rate in force on `date`: the contractual rate plus the
/// cumulative margin step delta.
///
/// # Arguments
///
/// * `facility` - Facility carrying `margin_steps`.
/// * `rate` - Contractual fixed rate, decimal.
/// * `date` - Accrual date the margin is evaluated on.
pub(crate) fn fixed_rate_at(facility: &RevolvingCredit, rate: f64, date: Date) -> f64 {
    rate + facility.margin_delta_bp_at(date) * 1e-4
}

/// Day-count context of a coupon or reset period. Only Act/365L reads it.
///
/// # Arguments
///
/// * `day_count` - Facility accrual day count.
/// * `frequency` - Contractual frequency of the period.
/// * `period` - Full contractual period whose end selects the denominator.
pub(crate) fn accrual_context(
    day_count: DayCount,
    frequency: Tenor,
    period: (Date, Date),
) -> DayCountContext<'static> {
    if day_count == DayCount::Act365L {
        DayCountContext {
            frequency: Some(frequency),
            coupon_period: Some(period),
            ..Default::default()
        }
    } else {
        DayCountContext::default()
    }
}

/// Project the term fixing that takes effect on `reset_effective`.
///
/// The fixing is a deposit rate over the index's own tenor, so its interval comes
/// from the shared benchmark conventions and depends on the reset alone. Every
/// coupon that reads the fixing gets the same rate, and so does any other
/// instrument on the index. A custom index with no tenor is a deposit over the
/// time its fixing is in force: to the next reset or the end of `periods`.
///
/// # Arguments
///
/// * `facility` - Facility supplying the day count and business-day rules.
/// * `spec` - Floating terms: index, tenor, reset lag and fixing calendar.
/// * `fwd` - Projection curve of the index.
/// * `periods` - Contractual coupons from commitment to the end of the floating leg.
/// * `reset_dates` - Reset-effective dates, ascending.
/// * `reset_effective` - Reset-effective date of the fixing to project.
pub(crate) fn project_term_index(
    facility: &RevolvingCredit,
    spec: &FloatingRateSpec,
    fwd: &ForwardCurve,
    periods: &[SchedulePeriod],
    reset_dates: &[Date],
    reset_effective: Date,
) -> Result<f64> {
    let (Some(coupon), Some(last)) = (
        periods.iter().find(|period| {
            period.accrual_start <= reset_effective && reset_effective < period.accrual_end
        }),
        periods.last(),
    ) else {
        return Err(finstack_quant_core::Error::Validation(format!(
            "RevolvingCredit '{}' has no coupon period on reset date {reset_effective}",
            facility.id.as_str()
        )));
    };
    let reset_end = reset_dates
        .iter()
        .copied()
        .find(|&date| date > reset_effective)
        .map_or(last.accrual_end, |date| date.min(last.accrual_end));
    // A reset inside one coupon keeps that coupon's denominator; one that spans
    // several coupons has its own.
    let (frequency, parent) = if reset_end <= coupon.accrual_end {
        (
            facility.frequency,
            (coupon.accrual_start, coupon.accrual_end),
        )
    } else {
        (spec.reset_frequency, (reset_effective, reset_end))
    };
    let reset_accrual = facility.day_count.year_fraction(
        reset_effective,
        reset_end,
        accrual_context(facility.day_count, frequency, parent),
    )?;

    finstack_quant_cashflows::builder::validate_projection_tenor(
        spec.index_id.as_str(),
        spec.index_tenor,
        fwd,
    )?;
    let calendar =
        finstack_quant_core::dates::calendar_by_id_strict(spec.get_fixing_calendar_id()?)?;
    let (start, end, accrual) = finstack_quant_cashflows::builder::term_index_interval(
        spec.index_id.as_str(),
        spec.index_tenor,
        spec.index_day_count,
        floating_fixing_date(spec, reset_effective, facility)?,
        (reset_effective, reset_end, reset_accrual),
        calendar,
    )?;
    finstack_quant_cashflows::builder::project_index_rate(fwd, start, end, accrual)
}

/// Deterministic index-over-OIS basis at `date`: the term index forward minus
/// the discount curve's instantaneous forward on the ACT/365F model clock.
///
/// The stochastic-rates path simulates the OIS numeraire short rate on the
/// valuation-date model clock, so a term-index fixing is rebuilt as
/// `F_index(t) + (r_t − f_OIS(t))`. Adding the basis keeps the σ → 0 limit
/// equal to the deterministic index forward and preserves the OIS/index basis
/// in expectation; using the bare short rate silently priced every index
/// coupon off the discount curve.
///
/// # Arguments
///
/// * `date` - Reset-effective date of the fixing being projected.
/// * `anchor` - Valuation date anchoring the curve-fitted short-rate model.
/// * `index_forward` - Projected term index for that fixing, annual decimal,
///   from [`project_term_index`].
/// * `disc` - Facility discount curve the Hull-White process was fitted to.
pub(crate) fn index_basis_at(
    date: Date,
    anchor: Date,
    index_forward: f64,
    disc: &dyn Discounting,
) -> Result<f64> {
    use finstack_quant_models::rates::clock::{ModelDiscountCurve, model_time};

    let model_curve = ModelDiscountCurve::new(disc, anchor)?;
    let ois_forward = model_curve.instantaneous_forward(model_time(anchor, date).max(0.0))?;
    Ok(index_forward - ois_forward)
}

/// Build reset schedule dates for floating rate facilities.
///
/// For floating rate facilities, generates a reset schedule from commitment to
/// maturity with the reset frequency, applying calendar adjustments if configured.
/// For fixed rate facilities, returns `None`.
///
/// # Arguments
///
/// * `facility` - The revolving credit facility
///
/// # Returns
///
/// - `Some(Vec<Date>)` for floating rate facilities with reset dates
/// - `None` for fixed rate facilities
///
/// # Errors
///
/// Returns an error if the schedule builder fails for floating rate facilities.
pub(crate) fn build_reset_dates(facility: &RevolvingCredit) -> Result<Option<Vec<Date>>> {
    build_reset_dates_to(facility, facility.maturity)
}

/// Build the facility's reset schedule dates before `effective_maturity`.
pub(crate) fn build_reset_dates_to(
    facility: &RevolvingCredit,
    effective_maturity: Date,
) -> Result<Option<Vec<Date>>> {
    match &facility.rate {
        RateSpec::Floating(spec) => {
            use finstack_quant_cashflows::builder::{BuildPeriodsParams, build_periods};

            let periods = build_periods(BuildPeriodsParams {
                start: facility.issue_date,
                end: facility.maturity,
                frequency: spec.reset_frequency,
                stub: facility.stub,
                business_day_convention: facility.business_day_convention,
                calendar_id: schedule_calendar_id(facility),
                end_of_month: false,
                day_count: facility.day_count,
                payment_lag_days: 0,
                reset_lag_days: None,
                adjust_accrual_dates: false,
                roll_rule: finstack_quant_cashflows::builder::RollRule::None,
            })?;
            Ok(Some(
                periods
                    .into_iter()
                    .map(|period| period.accrual_start)
                    .filter(|start| *start < effective_maturity)
                    .collect(),
            ))
        }
        RateSpec::Fixed { .. } => Ok(None),
    }
}

/// Calendar identifier the payment and reset schedules are built on: the
/// facility's `calendar_id`, or weekends only when unset.
pub(crate) fn schedule_calendar_id(facility: &RevolvingCredit) -> &str {
    facility
        .calendar_id
        .as_deref()
        .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID)
}

/// Convert a reset-effective date to its contractual fixing observation date.
///
/// # Arguments
///
/// * `spec` - Index, reset lag in business days, and optional fixing calendar.
/// * `reset_effective_date` - Unadjusted date the fixing takes effect.
/// * `facility` - Contractual roll convention.
pub(crate) fn floating_fixing_date(
    spec: &finstack_quant_cashflows::builder::FloatingRateSpec,
    reset_effective_date: Date,
    facility: &RevolvingCredit,
) -> Result<Date> {
    let fixing_calendar_id = spec.get_fixing_calendar_id()?;
    if resolved_overnight_compounding(spec)?.is_none() {
        return finstack_quant_cashflows::builder::term_reset_date(
            spec.index_id.as_str(),
            reset_effective_date,
            spec.reset_lag_days,
            Some(facility.business_day_convention),
            Some(fixing_calendar_id),
        );
    }
    if spec.reset_lag_days < 0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "RevolvingCredit reset_lag_days must be non-negative, got {}",
            spec.reset_lag_days
        )));
    }
    let calendar = finstack_quant_core::dates::calendar_by_id_strict(fixing_calendar_id)?;
    reset_effective_date.add_business_days(-spec.reset_lag_days, calendar)
}

/// Inputs for one revolver overnight coupon.
pub(crate) struct RevolverOvernightProjection<'a> {
    /// Overnight compounding method of the index.
    pub compounding: FloatingLegCompounding,
    /// Whether the benchmark release scheduled for the valuation date is available.
    pub published_today: bool,
    /// Accrual start of the (sub)period being projected.
    pub accrual_start: Date,
    /// Accrual end of the (sub)period being projected.
    pub accrual_end: Date,
    /// Valuation date separating realized fixings from projected observations.
    pub as_of: Date,
    /// Floating-rate specification on the facility.
    pub spec: &'a finstack_quant_cashflows::builder::FloatingRateSpec,
    /// Forward curve for the index.
    pub fwd: &'a ForwardCurve,
    /// Cumulative margin step delta in force for the window, in basis points,
    /// added to the spec's spread.
    pub margin_delta_bp: f64,
    /// Optional historical overnight/term fixings.
    pub fixings: Option<&'a ScalarTimeSeries>,
}

/// Resolve overnight compounding from a floating index id and explicit override.
///
/// An explicit compounding setting wins: overnight variants return `Some`,
/// `Simple` returns `None`, and `SimpleAverage` returns a validation error.
/// When absent, looks up `index_id` via
/// [`overnight_conventions::compounding_from_index_id`].
pub(crate) fn resolved_overnight_compounding_for_index(
    index_id: &str,
    explicit: Option<&FloatingLegCompounding>,
) -> Result<Option<FloatingLegCompounding>> {
    if let Some(method) = explicit {
        return match method {
            FloatingLegCompounding::SimpleAverage => Err(finstack_quant_core::Error::Validation(
                "SimpleAverage overnight coupons are not supported by the shared \
                 compounded-in-arrears projector"
                    .to_string(),
            )),
            FloatingLegCompounding::Simple => Ok(None),
            other => Ok(Some(*other)),
        };
    }
    match overnight_conventions::compounding_from_index_id(index_id)? {
        Some(FloatingLegCompounding::Simple) | None => Ok(None),
        Some(compounding) => Ok(Some(compounding)),
    }
}

/// Resolve overnight compounding for a revolver floating spec.
///
/// Explicit `compounding` wins. Otherwise a registered overnight RFR
/// index (for example `USD-SOFR-OIS`) selects compounded-in-arrears. Term
/// indices such as `USD-SOFR-3M` stay on the simple term path.
pub(crate) fn resolved_overnight_compounding(
    spec: &finstack_quant_cashflows::builder::FloatingRateSpec,
) -> Result<Option<FloatingLegCompounding>> {
    resolved_overnight_compounding_for_index(
        spec.forward_curve_id.as_str(),
        spec.compounding.as_ref(),
    )
}

/// Project a revolver coupon on a compounded overnight index.
///
/// The rate averages over the days the window accrues. Balance, margin and
/// commitment changes can cut a window on a day the fixing calendar is closed;
/// the fixing that spans the cut then counts for each side's own days.
///
/// Term indices are projected per fixing by [`project_term_index`].
///
/// # Arguments
///
/// * `input` - Accrual window, market curves, and the facility floating spec.
/// * `projected_fixings` - Optional schedule sink for raw overnight observations;
///   deterministic schedules retain these for subsequent time-roll scenarios.
pub(crate) fn project_revolver_overnight_rate(
    input: RevolverOvernightProjection<'_>,
    projected_fixings: Option<&mut Vec<finstack_quant_cashflows::fixings::ProjectedFixing>>,
) -> Result<f64> {
    let mut params = finstack_quant_cashflows::builder::FloatingRateParams::try_from(input.spec)?;
    params.spread_bp += input.margin_delta_bp;
    let calendar =
        finstack_quant_core::dates::calendar_by_id_strict(input.spec.get_fixing_calendar_id()?)?;
    let day_count = finstack_quant_cashflows::builder::overnight_index_day_count(
        input.spec.index_id.as_str(),
        input.spec.overnight_basis,
    )?;
    // Index bounds applied per daily fixing (the default for floored SOFR
    // loans) act on each observation before compounding, as in the cashflows
    // builder's overnight replay; `Period` bounds act on the compounded rate.
    let daily_constraints = input.spec.overnight_index_constraints
        == finstack_quant_cashflows::builder::OvernightIndexConstraintApplication::Daily
        && (params.index_floor_bp.is_some() || params.index_cap_bp.is_some());
    let projection = project_overnight_coupon(OvernightCouponProjectionInput {
        published_today: input.published_today,
        curve: OvernightProjectionCurve::Forward(input.fwd),
        fixings: input.fixings,
        fixing_id: input.spec.index_id.as_str(),
        as_of: input.as_of,
        accrual_start: input.accrual_start,
        accrual_end: input.accrual_end,
        end_is_termination_date: None,
        day_count,
        coupon_frequency: None,
        coupon_period: (input.accrual_start, input.accrual_end),
        compounding: &input.compounding,
        fixing_calendar: calendar,
        compounded_spread: 0.0,
        need_observation_exposures: projected_fixings.is_some() || daily_constraints,
    })?;
    if let Some(out) = projected_fixings {
        out.extend(projection.projected_fixings(input.spec.index_id.as_str()));
    }
    let index_rate = if daily_constraints {
        let bound = |rate: f64| {
            finstack_quant_cashflows::builder::apply_bp_bounds(
                rate,
                params.index_floor_bp,
                params.index_cap_bp,
            )
        };
        let factor = projection
            .observation_exposures
            .iter()
            .fold(1.0, |product, observation| {
                product
                    * (1.0
                        + bound(observation.projected_rate)
                            * observation.factor_accrual_year_fraction)
            });
        params.index_floor_bp = None;
        params.index_cap_bp = None;
        (factor - 1.0) / projection.observation_year_fraction
    } else {
        projection.rate
    };
    Ok(finstack_quant_cashflows::builder::calculate_floating_rate(
        index_rate, &params,
    ))
}

/// Apply a draw/repay event to current balance with commitment limit validation.
///
/// Updates the balance by adding (draw) or subtracting (repayment) the event amount.
/// For draws, validates that the new balance does not exceed the commitment amount.
///
/// # Arguments
///
/// * `current_balance` - Current drawn balance
/// * `event` - Draw or repayment event to apply
/// * `commitment` - Total facility commitment (for draw validation)
///
/// # Returns
///
/// Updated balance after applying the event.
///
/// # Errors
///
/// Returns a validation error if:
/// - A draw would exceed the commitment amount
/// - Checked arithmetic fails (e.g., repayment exceeds balance)
pub(crate) fn apply_draw_repay_event(
    current_balance: finstack_quant_core::money::Money,
    event: &super::super::types::DrawRepayEvent,
    effective_limit: finstack_quant_core::money::Money,
    lc_outstanding: finstack_quant_core::money::Money,
) -> Result<finstack_quant_core::money::Money> {
    if event.is_draw {
        let new_balance = current_balance.checked_add(event.amount)?;
        let total_usage = new_balance.checked_add(lc_outstanding)?;
        // Validate draw plus letters of credit does not exceed effective limit
        if total_usage.amount() > effective_limit.amount() + 1e-9 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Draw on {} would exceed commitment limit: {} drawn + {} LC > {}",
                event.date, new_balance, lc_outstanding, effective_limit
            )));
        }
        Ok(new_balance)
    } else {
        let event_amount = event.amount.amount();
        if event_amount > current_balance.amount() + 1e-9 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Repayment on {} of {} exceeds current balance of {}",
                event.date, event.amount, current_balance
            )));
        }
        let clamped = event_amount.min(current_balance.amount());
        current_balance.checked_sub(finstack_quant_core::money::Money::new(
            clamped,
            event.amount.currency(),
        )?)
    }
}
