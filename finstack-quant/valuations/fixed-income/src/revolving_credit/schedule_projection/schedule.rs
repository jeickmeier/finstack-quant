//! Revolving-credit payment/reset schedule construction and floating-rate projection.

use super::super::types::RevolvingCredit;
use finstack_quant_cashflows::builder::{
    FloatingLegCompounding, FloatingRateSpec, OvernightIndexConstraintApplication,
    OvernightObservationSchedule, OvernightRateAccumulator, OvernightRateConstraints, RateControls,
    RateSpec, SchedulePeriod, calculate_floating_rate, overnight_day_count_basis,
    overnight_index_day_count,
};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DateExt, DayCount, DayCountContext, Tenor};
use finstack_quant_core::decimal::decimal_to_f64_nearest;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_valuations_core::instruments::pricing::overnight::{
    OvernightCouponProjectionInput, OvernightProjectionCurve, project_overnight_coupon,
};
use std::collections::{BTreeMap, BTreeSet};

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
        calendar_id: Some(schedule_calendar_id(facility)),
        grid: finstack_quant_core::dates::GridMode::Natural,
        day_count: facility.day_count,
        payment_lag_days: facility.payment_lag_days as i32,
        end_is_termination_date: Some(true),
        fixing_calendar_id: None,
        reset_lag_days: None,
        adjust_accrual_dates: false,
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
#[cfg(test)]
pub(crate) fn build_payment_dates(facility: &RevolvingCredit) -> Result<Vec<Date>> {
    let periods = build_payment_periods(facility)?;
    let payment_dates: Vec<Date> = std::iter::once(facility.issue_date)
        .chain(periods.into_iter().map(|period| period.get_payment_date()))
        .collect();

    if payment_dates.len() < 2 {
        return Err(finstack_quant_core::InputError::TooFewPoints.into());
    }

    Ok(payment_dates)
}

/// Observe accrual boundaries, in-period resets and steps, then extend
/// spread observations through any payments following legal maturity.
/// Payment adjustments never split utilization or coupon accrual periods.
pub(crate) fn build_observation_dates(facility: &RevolvingCredit) -> Result<Vec<Date>> {
    let mut dates = vec![facility.issue_date];
    for period in build_payment_periods(facility)? {
        dates.push(period.get_accrual_end());
        if period.get_payment_date() > facility.maturity {
            dates.push(period.get_payment_date());
        }
    }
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

/// Maximum calendar spacing in days between retained weekly Monte Carlo
/// observation nodes after the simulation anchor (Record 10 §8, Record 11 §3).
pub(crate) const MAX_REFINED_STEP_DAYS: i64 = 7;

/// Refine the contractual observation dates onto exact civil dates spaced at
/// most [`MAX_REFINED_STEP_DAYS`] calendar days apart after `simulation_anchor`.
///
/// Preserves every accrual boundary, reset date, contractual step, delayed
/// payment date, and (when `include_term_fixings` is true) every live term
/// fixing observation date so no intermediate simulation step is discarded
/// (Record 11 §3).
pub(crate) fn build_refined_observation_dates(
    facility: &RevolvingCredit,
    as_of: Date,
    include_term_fixings: bool,
) -> Result<Vec<Date>> {
    let anchor = as_of.max(facility.issue_date);
    let mut base = build_observation_dates(facility)?;
    if as_of > facility.issue_date {
        base.push(as_of);
    }
    if include_term_fixings
        && let RateSpec::Floating(spec) = &facility.rate
        && resolved_overnight_compounding(spec)?.is_none()
        && let Some(resets) = build_reset_dates(facility)?
    {
        for reset in resets {
            let fixing = floating_fixing_date(spec, reset, facility)?;
            if fixing >= as_of && fixing > facility.issue_date {
                base.push(fixing);
            }
        }
    }
    base.sort_unstable();
    base.dedup();

    let mut refined = Vec::with_capacity(base.len() * 4);
    if let Some(&first) = base.first() {
        refined.push(first);
    }
    for window in base.windows(2) {
        let d0 = window[0];
        let d1 = window[1];
        if d1 > anchor {
            let start = d0.max(anchor);
            let span = (d1 - start).whole_days();
            if span > MAX_REFINED_STEP_DAYS {
                let steps = (span + MAX_REFINED_STEP_DAYS - 1) / MAX_REFINED_STEP_DAYS;
                for j in 1..steps {
                    let offset = (j * span) / steps;
                    let mid = start + time::Duration::days(offset);
                    if mid > d0 && mid < d1 && refined.last().copied() != Some(mid) {
                        refined.push(mid);
                    }
                }
            }
        }
        if refined.last().copied() != Some(d1) {
            refined.push(d1);
        }
    }
    Ok(refined)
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
) -> Result<finstack_quant_cashflows::builder::RateControls> {
    let mut params = finstack_quant_cashflows::builder::RateControls::try_from(spec)?;
    params.spread_bp = params
        .spread_bp
        .checked_add(finstack_quant_core::decimal::f64_to_decimal(
            facility.margin_delta_bp_at(date),
        )?)
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation("margin step overflows Decimal".into())
        })?;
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

/// Resolve the contractual index value interval `(start, end, accrual)` and
/// deterministic projected term index rate for `reset_effective`.
pub(crate) fn project_term_index_interval(
    facility: &RevolvingCredit,
    spec: &FloatingRateSpec,
    fwd: &ForwardCurve,
    periods: &[SchedulePeriod],
    reset_dates: &[Date],
    reset_effective: Date,
) -> Result<(Date, Date, f64, f64)> {
    let (Some(coupon), Some(last)) = (
        periods.iter().find(|period| {
            period.get_accrual_start() <= reset_effective
                && reset_effective < period.get_accrual_end()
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
        .map_or(last.get_accrual_end(), |date| {
            date.min(last.get_accrual_end())
        });
    // A reset inside one coupon keeps that coupon's denominator; one that spans
    // several coupons has its own.
    let (frequency, parent) = if reset_end <= coupon.get_accrual_end() {
        (
            facility.frequency,
            (coupon.get_accrual_start(), coupon.get_accrual_end()),
        )
    } else {
        (
            facility.reset_frequency.unwrap_or(facility.frequency),
            (reset_effective, reset_end),
        )
    };
    let reset_accrual = facility.day_count.year_fraction(
        reset_effective,
        reset_end,
        accrual_context(facility.day_count, frequency, parent),
    )?;

    finstack_quant_cashflows::builder::validate_projection_tenor(
        spec.index_id.as_str(),
        None,
        fwd,
    )?;
    let calendar =
        finstack_quant_core::dates::calendar_by_id_strict(spec.get_fixing_calendar_id()?)?;
    let (start, end, accrual) = finstack_quant_cashflows::builder::term_index_interval(
        spec.index_id.as_str(),
        None,
        spec.index_day_count,
        floating_fixing_date(spec, reset_effective, facility)?,
        (reset_effective, reset_end, reset_accrual),
        calendar,
    )?;
    let rate = finstack_quant_cashflows::builder::project_index_rate(fwd, start, end, accrual)?;
    Ok((start, end, accrual, rate))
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
    let (_, _, _, rate) =
        project_term_index_interval(facility, spec, fwd, periods, reset_dates, reset_effective)?;
    Ok(rate)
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
    match &facility.rate {
        RateSpec::Floating(_) => {
            use finstack_quant_cashflows::builder::{BuildPeriodsParams, build_periods};

            let periods = build_periods(BuildPeriodsParams {
                start: facility.issue_date,
                end: facility.maturity,
                frequency: facility.reset_frequency.unwrap_or(facility.frequency),
                stub: facility.stub,
                business_day_convention: facility.business_day_convention,
                calendar_id: Some(schedule_calendar_id(facility)),
                grid: finstack_quant_core::dates::GridMode::Natural,
                day_count: facility.day_count,
                payment_lag_days: 0,
                end_is_termination_date: Some(true),
                fixing_calendar_id: None,
                reset_lag_days: None,
                adjust_accrual_dates: false,
            })?;
            Ok(Some(
                periods
                    .into_iter()
                    .map(|period| period.get_accrual_start())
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

/// Use the explicit coupon method. The revolver projector does not support arithmetic averaging.
pub(crate) fn resolved_overnight_compounding(
    spec: &FloatingRateSpec,
) -> Result<Option<FloatingLegCompounding>> {
    spec.validate()?;
    match spec.compounding {
        FloatingLegCompounding::SimpleAverage => Err(finstack_quant_core::Error::Validation(
            "SimpleAverage is unsupported by revolving credit".into(),
        )),
        FloatingLegCompounding::Simple => Ok(None),
        overnight => Ok(Some(overnight)),
    }
}

/// Shared full-parent overnight growth accumulator used by both the
/// deterministic and stochastic cashflow engines (Record 10 §5).
///
/// Compiles and observes the full original coupon period once, then allocates
/// differences of the original parent's cumulative growth measure across
/// intra-period balance or margin slices without restarting compounding or
/// smearing a single annualized rate across varying balances.
pub(crate) struct OvernightParentAccrual {
    observations: OvernightObservationSchedule,
    accumulator: OvernightRateAccumulator,
    rates: BTreeMap<Date, f64>,
    application: OvernightIndexConstraintApplication,
    period_dt: f64,
    index_years: f64,
    prev_growth: f64,
    full_base_rate: f64,
    base_params: RateControls,
}

impl OvernightParentAccrual {
    /// Prepare one original coupon parent `[period_start, period_end)`.
    pub(crate) fn prepare(
        input: RevolverOvernightProjection<'_>,
        period_dt: f64,
        observations_sink: Option<(
            &mut Vec<finstack_quant_cashflows::fixings::ProjectedFixing>,
            &mut BTreeSet<Date>,
        )>,
    ) -> Result<Self> {
        let base_params = RateControls::try_from(input.spec)?;
        let calendar = finstack_quant_core::dates::calendar_by_id_strict(
            input.spec.get_fixing_calendar_id()?,
        )?;
        let basis =
            overnight_index_day_count(input.spec.index_id.as_str(), input.spec.overnight_basis)?;
        let basis_days = overnight_day_count_basis(basis)?;
        let application = input.spec.overnight_index_constraints.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "overnight revolver requires index constraint placement".into(),
            )
        })?;
        let projection = project_overnight_coupon(OvernightCouponProjectionInput {
            published_today: input.published_today,
            curve: OvernightProjectionCurve::Forward(input.fwd),
            fixings: input.fixings,
            fixing_id: input.spec.index_id.as_str(),
            as_of: input.as_of,
            accrual_start: input.accrual_start,
            accrual_end: input.accrual_end,
            end_is_termination_date: None,
            day_count: basis,
            coupon_frequency: None,
            coupon_period: (input.accrual_start, input.accrual_end),
            compounding: &input.compounding,
            fixing_calendar: calendar,
            compounded_spread: 0.0,
            need_observation_exposures: true,
        })?;
        if let Some((out, retained)) = observations_sink {
            retained.extend(
                projection
                    .observation_exposures
                    .iter()
                    .filter(|row| !row.projected)
                    .map(|row| row.observation_start),
            );
            out.extend(projection.projected_fixings(
                input.spec.index_id.as_str(),
                input.as_of,
                input.spec.get_forward_curve_id()?.as_str(),
            )?);
        }
        let mut rates = BTreeMap::new();
        for row in &projection.observation_exposures {
            rates.insert(row.observation_start, row.projected_rate);
        }
        let observations = OvernightObservationSchedule::compile(
            input.accrual_start,
            input.accrual_end,
            input.compounding,
            calendar,
        )?;
        let window_days: u32 = observations
            .get_observations()
            .iter()
            .map(|slice| slice.weight_days)
            .sum();
        let index_years = f64::from(window_days) / basis_days;
        let constraints = OvernightRateConstraints {
            application,
            index_floor_bp: base_params.index_floor_bp,
            index_cap_bp: base_params.index_cap_bp,
        };
        let accumulator = observations.accumulator(basis_days, constraints)?;
        // Evaluate full-period base rate (with daily constraints applied if Daily).
        let mut full_acc = accumulator.clone();
        let full_replay = observations.advance(&mut full_acc, input.accrual_end, |slice| {
            rates.get(&slice.observation_date).copied().ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "missing overnight observation rate for {} on {}",
                    input.spec.index_id, slice.observation_date
                ))
            })
        })?;
        let full_base_rate = full_replay.get_base_rate().ok_or_else(|| {
            finstack_quant_core::Error::Validation("missing full-period overnight base rate".into())
        })?;
        Ok(Self {
            observations,
            accumulator,
            rates,
            application,
            period_dt,
            index_years,
            prev_growth: 0.0,
            full_base_rate,
            base_params,
        })
    }

    /// Whether whole-period nonlinear controls (all-in bounds or period-level
    /// index bounds) are active on this parent.
    pub(crate) fn has_period_nonlinear_bounds(&self) -> bool {
        self.base_params.all_in_floor_bp.is_some()
            || self.base_params.all_in_cap_bp.is_some()
            || (self.application == OvernightIndexConstraintApplication::Period
                && (self.base_params.index_floor_bp.is_some()
                    || self.base_params.index_cap_bp.is_some()))
    }

    /// Full-period all-in annual rate when balance and margin are uniform across
    /// the entire original parent.
    pub(crate) fn full_period_all_in_rate(&self, margin_delta_bp: f64) -> Result<f64> {
        let mut params = self.base_params;
        params.spread_bp = params
            .spread_bp
            .checked_add(finstack_quant_core::decimal::f64_to_decimal(
                margin_delta_bp,
            )?)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("margin step overflows Decimal".into())
            })?;
        if self.application == OvernightIndexConstraintApplication::Daily {
            params.index_floor_bp = None;
            params.index_cap_bp = None;
        }
        Ok(calculate_floating_rate(self.full_base_rate, &params)?.as_f64())
    }

    /// Advance the parent cumulative growth to `sub_end` and return
    /// `(per_unit_interest, annualized_rate)` for the slice `[sub_start, sub_end)`.
    pub(crate) fn advance_slice(
        &mut self,
        sub_end: Date,
        sub_dt: f64,
        margin_delta_bp: f64,
    ) -> Result<(f64, f64)> {
        let rates = &self.rates;
        let prefix = self
            .observations
            .advance(&mut self.accumulator, sub_end, |slice| {
                rates.get(&slice.observation_date).copied().ok_or_else(|| {
                    finstack_quant_core::Error::Validation(format!(
                        "missing overnight observation rate on {}",
                        slice.observation_date
                    ))
                })
            })?;
        let growth = decimal_to_f64_nearest(prefix.get_monetary_growth()?);
        let delta_g = growth - self.prev_growth;
        self.prev_growth = growth;

        let mut params = self.base_params;
        params.spread_bp = params
            .spread_bp
            .checked_add(finstack_quant_core::decimal::f64_to_decimal(
                margin_delta_bp,
            )?)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("margin step overflows Decimal".into())
            })?;
        let gearing = decimal_to_f64_nearest(params.gearing);
        let spread = decimal_to_f64_nearest(params.spread_bp) * 1e-4;
        let effective_spread = if params.gearing_includes_spread {
            gearing * spread
        } else {
            spread
        };
        let per_unit =
            gearing * delta_g * (self.period_dt / self.index_years) + effective_spread * sub_dt;
        let annualized = if sub_dt > 0.0 { per_unit / sub_dt } else { 0.0 };
        Ok((per_unit, annualized))
    }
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
/// * `observations` - Optional schedule sinks for opening projections and exact
///   history dates. The latter are needed for exercise during a seasoned coupon.
pub(crate) fn project_revolver_overnight_rate(
    input: RevolverOvernightProjection<'_>,
    observations: Option<(
        &mut Vec<finstack_quant_cashflows::fixings::ProjectedFixing>,
        &mut std::collections::BTreeSet<Date>,
    )>,
) -> Result<f64> {
    let mut params = finstack_quant_cashflows::builder::RateControls::try_from(input.spec)?;
    params.spread_bp = params
        .spread_bp
        .checked_add(finstack_quant_core::decimal::f64_to_decimal(
            input.margin_delta_bp,
        )?)
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation("margin step overflows Decimal".into())
        })?;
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
        == Some(finstack_quant_cashflows::builder::OvernightIndexConstraintApplication::Daily)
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
        need_observation_exposures: observations.is_some() || daily_constraints,
    })?;
    if let Some((out, retained)) = observations {
        retained.extend(
            projection
                .observation_exposures
                .iter()
                .filter(|row| !row.projected)
                .map(|row| row.observation_start),
        );
        out.extend(projection.projected_fixings(
            input.spec.index_id.as_str(),
            input.as_of,
            input.spec.get_forward_curve_id()?.as_str(),
        )?);
    }
    let index_rate = if daily_constraints {
        let daily = finstack_quant_cashflows::builder::RateControls {
            spread_bp: rust_decimal::Decimal::ZERO,
            gearing: rust_decimal::Decimal::ONE,
            gearing_includes_spread: false,
            index_floor_bp: params.index_floor_bp.take(),
            index_cap_bp: params.index_cap_bp.take(),
            all_in_floor_bp: None,
            all_in_cap_bp: None,
        };
        let mut factor = 1.0;
        for observation in &projection.observation_exposures {
            let bounded = finstack_quant_cashflows::builder::calculate_floating_rate(
                observation.projected_rate,
                &daily,
            )?;
            factor *= 1.0 + bounded.as_f64() * observation.factor_accrual_year_fraction;
        }
        (factor - 1.0) / projection.observation_year_fraction
    } else {
        projection.rate
    };
    Ok(finstack_quant_cashflows::builder::calculate_floating_rate(index_rate, &params)?.as_f64())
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
        let new_balance = current_balance.checked_sum_exact([event.amount])?;
        let total_usage = new_balance.checked_sum_exact([lc_outstanding])?;
        // Validate draw plus letters of credit does not exceed effective limit
        if total_usage.amount_decimal() > effective_limit.amount_decimal() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Draw on {} would exceed commitment limit: {} drawn + {} LC > {}",
                event.date, new_balance, lc_outstanding, effective_limit
            )));
        }
        Ok(new_balance)
    } else {
        if event.amount.amount_decimal() > current_balance.amount_decimal() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Repayment on {} of {} exceeds current balance of {}",
                event.date, event.amount, current_balance
            )));
        }
        current_balance.checked_sum_exact([event.amount.checked_neg()])
    }
}
