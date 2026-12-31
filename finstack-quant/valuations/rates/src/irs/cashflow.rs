//! Cashflow construction helpers for interest rate swaps.
//!
//! This module centralizes cashflow schedule generation for `InterestRateSwap`:
//! - Fixed-leg and floating-leg `CashFlowSchedule` builders
//! - Combined signed schedules with `CFKind` metadata used by `CashflowProvider`
//!
//! Pricing logic (discounting, forwards, PV) lives in `pricer.rs` and consumes
//! these schedules where appropriate.
//!
//! # Payment Dates
//!
//! Fixed and floating schedules emit payment dates in `CashFlow::date`,
//! including business-day adjustment and payment lag. The pricer discounts
//! those dates directly without applying another payment delay.

use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

use crate::FloatLegSpec;
use crate::irs::InterestRateSwap;
use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CouponType, FloatingCouponSpec, FloatingLegCompounding, FloatingRateSpec,
    PrincipalExchange, ScheduleParams, build_periods,
};
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::instruments::pricing::overnight::{
    OvernightCouponProjectionInput, OvernightProjectionCurve, adjust_overnight_accrual_boundaries,
    project_overnight_coupon_daily, resolve_overnight_fixing_calendar,
};

#[cfg(test)]
thread_local! {
    pub(super) static FIXED_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static FLOAT_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Coupon spec for one floating leg with the requested schedule calendar and accrual adjustment.
pub(crate) fn float_leg_coupon_spec(
    leg: &FloatLegSpec,
    calendar_id: &str,
    adjust_accrual_dates: bool,
) -> Result<FloatingCouponSpec> {
    let mut rate_spec = FloatingRateSpec {
        index_id: leg.index_id.clone(),
        forward_curve_id: Some(leg.forward_curve_id.clone()),
        spread_bp: leg.spread_bp,
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_cap_bp: None,
        all_in_floor_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: leg.compounding.is_overnight().then_some(
            finstack_quant_cashflows::builder::OvernightIndexConstraintApplication::Daily,
        ),
        reset_lag_days: leg.reset_lag_days,
        fixing_calendar_id: leg
            .fixing_calendar_id
            .clone()
            .or_else(|| Some(calendar_id.into())),
        compounding: leg.compounding,
        overnight_basis: None,
        index_day_count: None,
    };
    // An unregistered swap index quotes the leg's own accrual interval
    // on its explicit day count. Registered deposits have their own clock.
    if !leg.compounding.is_overnight() && rate_spec.get_term_market_convention()?.is_none() {
        rate_spec.index_day_count = Some(leg.day_count);
    }
    Ok(FloatingCouponSpec {
        rate_spec,
        coupon_type: CouponType::Cash,
        schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: leg.frequency,
            day_count: leg.day_count,
            business_day_convention: leg.business_day_convention,
            calendar_id: Some(calendar_id.into()),
            stub: leg.stub,
            grid: if leg.end_of_month {
                finstack_quant_core::dates::GridMode::EndOfMonth
            } else {
                finstack_quant_core::dates::GridMode::Natural
            },
            payment_lag_days: leg.payment_lag_days,
            adjust_accrual_dates,
        })?,
    })
}

fn resolve_compounded_fixing_calendar(
    irs: &InterestRateSwap,
) -> Result<&'static dyn finstack_quant_core::dates::HolidayCalendar> {
    let float = irs.resolved_float_leg()?;
    let calendar_id = float
        .fixing_calendar_id
        .as_deref()
        .or(float.calendar_id.as_deref());
    resolve_overnight_fixing_calendar(
        calendar_id,
        irs.notional.currency(),
        &format!("compounded RFR swap '{}'", irs.id),
    )
}

/// Project compounded overnight coupons with optional fixing metadata.
///
/// # Arguments
///
/// * `irs` - Swap supplying the floating-leg dates, calendar, notional and
///   arithmetic spread conventions.
/// * `disc` - Discount curve used as the overnight projection source when
///   `proj` is absent.
/// * `proj` - Explicit overnight forward curve, when the resolved market
///   supplies one; its source role is preserved even if derived from `disc`.
/// * `as_of` - Valuation date; earlier observations require exact historical
///   fixings and coupons paid on or before this date are excluded.
/// * `fixings` - Exact historical index observations in decimal rate units.
/// * `published_today` - Whether observations due for publication on `as_of`
///   must already be present in the fixing series.
/// * `include_projected_fixings` - When true, retain every raw overnight
///   observation for export and fixing materialization. When false, omit that
///   metadata while preserving the same canonical daily coupon calculation.
///
/// # Errors
///
/// Propagates invalid schedules, calendars, projection inputs, missing exact
/// fixings and invalid monetary cashflows.
pub(crate) fn projected_compounded_float_leg_schedule(
    irs: &InterestRateSwap,
    disc: &dyn finstack_quant_core::market_data::traits::Discounting,
    proj: Option<&ForwardCurve>,
    as_of: Date,
    fixings: Option<&ScalarTimeSeries>,
    published_today: bool,
    include_projected_fixings: bool,
) -> Result<CashFlowSchedule> {
    use finstack_quant_core::cashflow::{CFKind, CashFlowParams};

    let float = irs.resolved_float_leg()?;
    let periods = build_periods(float.schedule_params(
        float.calendar_or_weekends(),
        None,
        irs.adjust_float_accrual_dates,
    ))?;
    if periods.is_empty() {
        return finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            Vec::new(),
            None,
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            ),
        );
    }

    let cal = resolve_compounded_fixing_calendar(irs)?;
    let accrual_calendar =
        finstack_quant_core::dates::calendar_by_id_strict(float.calendar_or_weekends())?;
    let projection_curve = proj.map_or(
        OvernightProjectionCurve::Discount(disc),
        OvernightProjectionCurve::Forward,
    );
    let spread = float.spread_bp.as_f64() * finstack_quant_core::math::units::ONE_BASIS_POINT;
    let mut flows = Vec::with_capacity(periods.len());
    let mut projected_fixings = Vec::new();
    // The final period ends on the leg's termination date (30E/360 ISDA).
    let final_period_end = periods.last().map(|period| period.get_accrual_end());
    for period in periods {
        if period.get_payment_date() <= as_of {
            continue;
        }

        // The schedule may hold unadjusted roll dates. Accrue between the leg's own
        // coupon dates, as the fixed leg does; fixings keep their own calendar.
        let (accrual_start, accrual_end) = adjust_overnight_accrual_boundaries(
            period.get_accrual_start(),
            period.get_accrual_end(),
            float.business_day_convention,
            accrual_calendar,
        )?;
        if accrual_end <= accrual_start {
            continue;
        }
        let projection = project_overnight_coupon_daily(
            OvernightCouponProjectionInput {
                published_today,
                curve: projection_curve,
                fixings,
                fixing_id: float.index_id.as_str(),
                as_of,
                accrual_start,
                accrual_end,
                end_is_termination_date: Some(Some(period.get_accrual_end()) == final_period_end),
                day_count: float.day_count,
                coupon_frequency: Some(float.frequency),
                coupon_period: if float.day_count == DayCount::Act365L {
                    (period.get_accrual_start(), period.get_accrual_end())
                } else {
                    (accrual_start, accrual_end)
                },
                compounding: &float.compounding,
                fixing_calendar: cal,
                compounded_spread: 0.0,
                need_observation_exposures: false,
            },
            include_projected_fixings.then_some(&mut projected_fixings),
        )?;
        let accrual_year_fraction = projection.accrual_year_fraction;
        let coupon_amount = projection.coupon_amount(irs.notional.amount(), spread);
        let all_in_rate = if accrual_year_fraction.abs() > f64::EPSILON {
            projection.rate + spread
        } else {
            spread
        };
        flows.push(
            CashFlowParams::new(
                period.get_payment_date(),
                None,
                Money::new(coupon_amount, irs.notional.currency())?,
                CFKind::Floating,
                accrual_year_fraction,
                Some(all_in_rate),
            )
            .build()?,
        );
    }

    finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
        flows,
        None,
        finstack_quant_cashflows::builder::CashFlowMeta {
            projected_fixings,
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
}

/// Build an unsigned fixed-leg cashflow schedule for an IRS.
///
/// The resulting schedule has positive notionals and coupon amounts; caller is
/// responsible for applying `PayReceive` sign conventions.
///
/// # Arguments
///
/// * `irs` - The interest rate swap for which to build the schedule
///
/// # Returns
///
/// A `CashFlowSchedule` containing all fixed leg cashflows with `CFKind::Fixed`
/// or `CFKind::Stub` classifications. Amounts are unsigned (positive).
///
/// # Errors
///
/// Returns an error if the cashflow schedule cannot be built (e.g., invalid
/// date ranges or calendar lookups fail).
pub(crate) fn fixed_leg_schedule(irs: &InterestRateSwap) -> Result<CashFlowSchedule> {
    use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};

    #[cfg(test)]
    FIXED_BUILDS.set(FIXED_BUILDS.get() + 1);
    let fixed = irs.resolved_fixed_leg()?;
    let periods = build_periods(fixed.schedule_params(irs.adjust_fixed_accrual_dates))?;
    let rate = fixed.rate.as_f64();
    let flows = periods
        .into_iter()
        .map(|period| -> Result<CashFlow> {
            let kind = if period.is_stub() {
                CFKind::Stub
            } else {
                CFKind::Fixed
            };
            CashFlowParams::new(
                period.get_payment_date(),
                None,
                Money::new(
                    irs.notional.amount() * rate * period.get_accrual_year_fraction(),
                    irs.notional.currency(),
                )?,
                kind,
                period.get_accrual_year_fraction(),
                Some(rate),
            )
            .with_accrual(period.accrual(
                period.get_accrual_start(),
                period.get_accrual_end(),
                None,
            )?)
            .build()
        })
        .collect::<Result<Vec<_>>>()?;
    finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
        flows,
        None,
        finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ),
    )
}

/// Build an unsigned floating-leg cashflow schedule for an IRS.
///
/// # Arguments
///
/// * `irs` - The interest rate swap for which to build the schedule
/// * `market` - Projection curves and historical fixings
/// * `as_of` - Valuation date that separates observed fixings from projections
/// * `include_projected_fixings` - Retain raw overnight observation metadata
///   for compounded coupons when true; false omits the metadata without changing
///   coupon economics. Term-rate schedules are unchanged.
///
/// # Returns
///
/// A `CashFlowSchedule` containing all floating leg cashflows with `CFKind::Floating`
/// classifications.
///
/// # Errors
///
/// Propagates invalid schedules, missing market curves or historical fixings,
/// invalid projection inputs and invalid monetary cashflows.
pub(crate) fn float_leg_schedule_with_curves_as_of(
    irs: &InterestRateSwap,
    market: &MarketContext,
    as_of: Date,
    include_projected_fixings: bool,
) -> Result<CashFlowSchedule> {
    #[cfg(test)]
    FLOAT_BUILDS.set(FLOAT_BUILDS.get() + 1);
    let float = irs.resolved_float_leg()?;
    market.validate_projection_index(&float.forward_curve_id, &float.index_id)?;
    if matches!(
        float.compounding,
        FloatingLegCompounding::CompoundedInArrears { .. }
            | FloatingLegCompounding::CompoundedWithObservationShift { .. }
            | FloatingLegCompounding::CompoundedWithRateCutoff { .. }
    ) {
        // A published overnight projection can share its source's key even
        // when collateral discounting uses a different curve. This schedule
        // needs the projection source. The pricer discounts the payments.
        let discount_backed = irs.is_single_curve_ois()
            || market.get_overnight_projection_source(&float.forward_curve_id)
                == Some(&float.forward_curve_id);
        let disc = if discount_backed {
            market.get_discounting(float.forward_curve_id.as_ref())?
        } else {
            market.get_discounting(irs.fixed_leg.discount_curve_id.as_ref())?
        };
        let proj = if discount_backed {
            None
        } else {
            Some(market.get_forward(float.forward_curve_id.as_str())?)
        };
        let index_id = finstack_quant_core::market_data::fixings::validate_fixing_index_id(
            float.index_id.as_str(),
        )?;
        let fixings = crate::swap_legs::optional_fixing_series(market, index_id)?;
        return projected_compounded_float_leg_schedule(
            irs,
            disc.as_ref(),
            proj.as_deref(),
            as_of,
            fixings,
            market.get_fixing_published(index_id, as_of),
            include_projected_fixings,
        );
    }

    let mut float_b = CashFlowSchedule::builder();
    let _ = float_b
        .principal(irs.notional, float.start, float.start, float.end)?
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)?
        .principal_exchange(PrincipalExchange::None)?
        .floating_cf(float_leg_coupon_spec(
            &float,
            float.calendar_id.as_deref().unwrap_or("weekends_only"),
            irs.adjust_float_accrual_dates,
        )?)?;
    float_b
        .compile_plan()?
        .with_term_fixing_convention(float.business_day_convention)?
        .project_as_of(market, as_of)
}

pub(crate) fn full_signed_schedule_with_curves_as_of(
    irs: &InterestRateSwap,
    market: &MarketContext,
    as_of: Date,
) -> Result<CashFlowSchedule> {
    let fixed_sched = fixed_leg_schedule(irs)?;
    let float_sched = float_leg_schedule_with_curves_as_of(irs, market, as_of, true)?;

    let legs = match irs.side {
        PayReceive::Receive => [
            fixed_sched,
            crate::swap_legs::pay_leg_schedule(float_sched)?,
        ],
        PayReceive::Pay => [
            crate::swap_legs::pay_leg_schedule(fixed_sched)?,
            float_sched,
        ],
    };
    crate::swap_legs::projected_swap_schedule(legs)
}

/// Fixed-leg annuity `Σ τᵢ · DF(as_of, payᵢ)` over the periods paid strictly
/// after `paid_after`, using curve-consistent relative discount factors and
/// Neumaier-compensated summation.
///
/// # Arguments
///
/// * `periods` - Fixed-leg accrual periods.
/// * `disc` - Discount curve providing `DF(as_of, payment_date)`.
/// * `as_of` - Valuation date the discount factors are relative to.
/// * `paid_after` - Only periods with `payment_date > paid_after` contribute
///   (the valuation date for a spot annuity, the exercise date for a forward one).
pub(crate) fn fixed_leg_annuity(
    periods: &[finstack_quant_cashflows::builder::SchedulePeriod],
    disc: &dyn finstack_quant_core::market_data::traits::Discounting,
    as_of: finstack_quant_core::dates::Date,
    paid_after: finstack_quant_core::dates::Date,
) -> Result<f64> {
    let mut annuity = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    for period in periods {
        if period.get_payment_date() <= paid_after {
            continue;
        }
        let df = finstack_quant_core::market_data::traits::Discounting::df_between_dates(
            disc,
            as_of,
            period.get_payment_date(),
        )?;
        annuity.add(period.get_accrual_year_fraction() * df)?;
    }
    annuity.get_total()
}

#[cfg(test)]
#[path = "tests/cashflow.rs"]
mod tests;
