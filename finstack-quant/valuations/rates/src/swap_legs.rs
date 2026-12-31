//! Fixed and floating swap leg specifications shared across rate derivatives.

use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule, CashflowRepresentation};
use finstack_quant_core::cashflow::CashFlowParams;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DateExt, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{ErrorKind, Result};
use finstack_quant_valuations_core::instruments::pricing::overnight::{
    OvernightCouponProjection, OvernightCouponProjectionInput, OvernightProjectionCurve,
    adjust_overnight_accrual_boundaries, project_overnight_coupon,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use std::sync::Arc;

/// Express the leg's settlements from the swap payer's perspective.
///
/// # Arguments
///
/// * `leg` - Receive-oriented leg with its contractual notional, economic
///   principal changes, and signed cash in the settlement currency.
pub(crate) fn pay_leg_schedule(leg: CashFlowSchedule) -> Result<CashFlowSchedule> {
    let (flows, opening, mut meta) = leg.into_parts();
    meta.coupon_calculations = meta
        .coupon_calculations
        .into_iter()
        .map(finstack_quant_cashflows::builder::CouponCalculation::negate_cash)
        .collect::<Result<_>>()?;
    let flows = flows
        .iter()
        .map(|flow| {
            let mut row = CashFlowParams::from(flow);
            row.amount = row.amount.checked_neg();
            row.build()
        })
        .collect::<Result<_>>()?;
    CashFlowSchedule::from_flows(flows, opening, meta)
}

/// Publish a projected swap as its component cash and original coupon contexts.
/// Each leg owns its stock. There is no scalar swap balance across legs.
pub(crate) fn projected_swap_schedule<const N: usize>(
    legs: [CashFlowSchedule; N],
) -> Result<CashFlowSchedule> {
    let mut flows = Vec::new();
    let mut meta = CashFlowMeta::new(CashflowRepresentation::Projected);
    for leg in legs {
        let (rows, _, context) = leg.into_parts();
        if context.retained_fixings.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "swap composition cannot combine specialized fixing histories".into(),
            ));
        }
        flows.extend(rows);
        meta.calendar_ids.extend(context.calendar_ids);
        meta.projected_fixings.extend(context.projected_fixings);
        meta.overnight_coupons.extend(context.overnight_coupons);
        meta.coupon_calculations.extend(context.coupon_calculations);
    }
    finstack_quant_cashflows::fixings::normalize_projected_fixings(&mut meta.projected_fixings);
    CashFlowSchedule::from_flows(flows, None, meta)
}

/// Projection curve resolved from [`MarketContext`]: either an explicit
/// forward curve or a single-curve OIS discount curve fallback.
#[derive(Clone)]
pub(crate) enum ResolvedProjectionCurve {
    /// Explicit forward curve.
    Forward(Arc<ForwardCurve>),
    /// Single-curve OIS discount curve used for projection.
    Discount(Arc<dyn Discounting>),
}

impl ResolvedProjectionCurve {
    /// Resolve `forward_curve_id` from `market`, falling back to a discount
    /// curve under `forward_curve_id` (or `discount_curve_id` when identical)
    /// if no separate forward curve is registered.
    pub(crate) fn resolve(
        market: &MarketContext,
        forward_curve_id: &CurveId,
        discount_curve_id: &CurveId,
    ) -> Result<Self> {
        match market.get_forward(forward_curve_id) {
            Ok(fwd) => Ok(Self::Forward(fwd)),
            Err(err)
                if err.kind() == ErrorKind::NotFound
                    || matches!(
                        err,
                        finstack_quant_core::Error::Input(
                            finstack_quant_core::InputError::WrongCurveType { .. }
                        )
                    ) =>
            {
                if let Ok(disc) = market.get_discounting(forward_curve_id) {
                    Ok(Self::Discount(disc))
                } else if forward_curve_id == discount_curve_id {
                    Ok(Self::Discount(market.get_discounting(discount_curve_id)?))
                } else {
                    Err(err)
                }
            }
            Err(err) => Err(err),
        }
    }

    /// Adapt to an [`OvernightProjectionCurve`] for overnight compounding or averaging.
    pub(crate) fn as_overnight(&self) -> OvernightProjectionCurve<'_> {
        match self {
            Self::Forward(fwd) => OvernightProjectionCurve::Forward(fwd.as_ref()),
            Self::Discount(disc) => OvernightProjectionCurve::Discount(disc.as_ref()),
        }
    }

    /// Compute the simple annualized forward rate over `[start, end)` with accrual `tau`.
    pub(crate) fn rate_between_dates(&self, start: Date, end: Date, tau: f64) -> Result<f64> {
        match self {
            Self::Forward(fwd) => fwd.rate_between_dates(start, end, tau),
            Self::Discount(disc) => {
                if !tau.is_finite() || tau <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Forward rate projection requires positive accrual tau for {start} -> {end}, got {tau}"
                    )));
                }
                let df = disc.df_between_dates(start, end)?;
                Ok((1.0 / df - 1.0) / tau)
            }
        }
    }

    /// Project a term quote using its value dates and published annualization.
    pub(crate) fn term_rate(
        &self,
        index_id: &str,
        fixing: Date,
        period: &finstack_quant_cashflows::builder::SchedulePeriod,
        calendar_id: &str,
    ) -> Result<f64> {
        if let Self::Forward(curve) = self {
            finstack_quant_cashflows::builder::validate_projection_tenor(index_id, None, curve)?;
        }
        let (start, end, alpha) = term_index_interval(index_id, fixing, period, calendar_id)?;
        self.rate_between_dates(start, end, alpha)
    }
}

/// Look up an optional historical fixing series for `index_id`.
///
/// Returns `Ok(None)` only when the series is absent (`ErrorKind::NotFound`);
/// propagates validation or corrupt-series errors instead of swallowing them.
pub(crate) fn optional_fixing_series<'a>(
    market: &'a MarketContext,
    index_id: &str,
) -> Result<Option<&'a ScalarTimeSeries>> {
    let series_id = finstack_quant_core::market_data::fixings::fixing_series_id(index_id);
    match market.get_series(&series_id) {
        Ok(series) => Ok(Some(series)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

/// Spot value dates and annualization of a leg's quoted term benchmark.
pub(crate) fn term_index_interval(
    index_id: &str,
    fixing: Date,
    period: &finstack_quant_cashflows::builder::SchedulePeriod,
    calendar_id: &str,
) -> Result<(Date, Date, f64)> {
    finstack_quant_cashflows::builder::term_index_interval(
        index_id,
        None,
        None,
        fixing,
        (
            period.get_accrual_start(),
            period.get_accrual_end(),
            period.get_accrual_year_fraction(),
        ),
        finstack_quant_core::dates::calendar_by_id_strict(calendar_id)?,
    )
}

/// Options controlling a single overnight floating-leg period projection.
#[derive(Clone, Copy)]
pub(crate) struct OvernightPeriodParams<'a> {
    /// Whether the benchmark release scheduled for the valuation date is available.
    pub(crate) published_today: bool,
    /// Calendar the leg's coupon dates roll on, which sets the accrual dates.
    pub(crate) accrual_calendar: &'a dyn finstack_quant_core::dates::HolidayCalendar,
    /// Holiday calendar used to step overnight fixing observations.
    pub(crate) fixing_calendar: &'a dyn finstack_quant_core::dates::HolidayCalendar,
    /// Whether `period.get_accrual_end()` coincides with the leg's termination date.
    pub(crate) end_is_termination_date: bool,
    /// Whether per-observation forward sensitivities/fixings must be emitted.
    pub(crate) need_observation_exposures: bool,
}

/// Shared overnight-leg period projector for `BasisSwap` and `XccySwap`.
///
/// Rolls the accrual window on the leg's coupon calendar, passes contractual
/// `end_is_termination_date` and unadjusted `Act365L` coupon periods, and
/// returns `Ok(None)` when the adjusted window collapses to empty.
pub(crate) fn project_float_leg_overnight(
    leg: &FloatLegSpec,
    period: &finstack_quant_cashflows::builder::SchedulePeriod,
    projection_curve: &ResolvedProjectionCurve,
    fixings: Option<&ScalarTimeSeries>,
    as_of: Date,
    params: OvernightPeriodParams<'_>,
) -> Result<Option<OvernightCouponProjection>> {
    let (accrual_start, accrual_end) = adjust_overnight_accrual_boundaries(
        period.get_accrual_start(),
        period.get_accrual_end(),
        leg.business_day_convention,
        params.accrual_calendar,
    )?;
    if accrual_end <= accrual_start {
        return Ok(None);
    }
    let coupon_period = if leg.day_count == DayCount::Act365L {
        (period.get_unadjusted_start(), period.get_unadjusted_end())
    } else {
        (accrual_start, accrual_end)
    };
    project_overnight_coupon(OvernightCouponProjectionInput {
        published_today: params.published_today,
        curve: projection_curve.as_overnight(),
        fixings,
        fixing_id: leg.index_id.as_str(),
        as_of,
        accrual_start,
        accrual_end,
        end_is_termination_date: Some(params.end_is_termination_date),
        day_count: leg.day_count,
        coupon_frequency: Some(leg.frequency),
        coupon_period,
        compounding: &leg.compounding,
        fixing_calendar: params.fixing_calendar,
        compounded_spread: 0.0,
        need_observation_exposures: params.need_observation_exposures,
    })
    .map(Some)
}

/// Add a non-negative business-day payment delay to `date`, using
/// `calendar_id` or `weekends_only`.
///
/// Zero leaves `date` unchanged. Positive delays step forward by business days
/// on the resolved calendar. Negative delays are rejected.
///
/// # Arguments
///
/// * `date` - Base date before payment lag adjustment.
/// * `delay_days` - Non-negative number of business days to add (`0` is identity).
/// * `calendar_id` - Optional holiday calendar identifier (`"weekends_only"` when `None`).
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] if `delay_days < 0`, or a
/// calendar lookup error if `calendar_id` is unknown.
pub fn add_payment_delay(
    date: Date,
    delay_days: i32,
    calendar_id: Option<&str>,
) -> finstack_quant_core::Result<Date> {
    if delay_days < 0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "payment delay_days must be non-negative, got {delay_days}"
        )));
    }
    if delay_days == 0 {
        return Ok(date);
    }
    let cal_id = calendar_id.unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID);
    let calendar = finstack_quant_core::dates::calendar_by_id_strict(cal_id)?;
    date.add_business_days(delay_days, calendar)
}

/// Error for a swap float leg set to `simple_average`, which the swap
/// projectors do not implement (they compound or take one term forward).
pub(crate) fn simple_average_unsupported() -> finstack_quant_core::Error {
    finstack_quant_core::Error::Validation(
        "float_leg.compounding = simple_average is not supported on swap legs; \
         use simple or a compounded_* variant"
            .to_string(),
    )
}

/// Specification for fixed rate legs in interest rate swaps.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FixedLegSpec {
    /// Discount curve identifier for pricing.
    pub discount_curve_id: CurveId,
    /// Fixed rate (e.g., 0.05 for 5%).
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub rate: Decimal,
    /// Payment frequency.
    pub frequency: Tenor,
    /// Day count convention for accrual.
    pub day_count: DayCount,
    /// Business day convention for payment dates.
    #[serde(default = "finstack_quant_valuations_core::serde_defaults::bdc_modified_following")]
    pub business_day_convention: BusinessDayConvention,
    /// Optional calendar for business day adjustments.
    pub calendar_id: Option<finstack_quant_core::types::CalendarId>,
    /// Stub period handling rule.
    #[serde(default = "finstack_quant_core::wire::stub_short_front")]
    pub stub: StubKind,
    /// Start date of the fixed leg.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start: Date,
    /// End date of the fixed leg.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub end: Date,
    /// Payment lag in business days after period end (default: 0).
    #[serde(default)]
    pub payment_lag_days: i32,
    /// End-of-month roll convention (default: false).
    #[serde(default)]
    pub end_of_month: bool,
}

impl FixedLegSpec {
    /// Period-generation parameters for this leg's accrual schedule.
    ///
    /// Copies the leg's dates, frequency, stub, business-day convention,
    /// end-of-month flag, day count and payment lag. The calendar is the leg's
    /// own `calendar_id`, else the weekends-only calendar. Fixed legs have no
    /// resets (`reset_lag_days: None`) and no roll rule.
    ///
    /// # Arguments
    ///
    /// * `adjust_accrual_dates` - When `true`, accrual boundaries are moved
    ///   to business days with the leg's business-day convention; when
    ///   `false`, accrual uses the unadjusted roll dates and only payment
    ///   dates are adjusted.
    pub fn schedule_params(
        &self,
        adjust_accrual_dates: bool,
    ) -> finstack_quant_cashflows::builder::BuildPeriodsParams<'_> {
        finstack_quant_cashflows::builder::BuildPeriodsParams {
            start: self.start,
            end: self.end,
            frequency: self.frequency,
            stub: self.stub,
            business_day_convention: self.business_day_convention,
            calendar_id: Some(
                self.calendar_id
                    .as_deref()
                    .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID),
            ),
            grid: if self.end_of_month {
                finstack_quant_core::dates::GridMode::EndOfMonth
            } else {
                finstack_quant_core::dates::GridMode::Natural
            },
            day_count: self.day_count,
            payment_lag_days: self.payment_lag_days,
            end_is_termination_date: Some(true),
            fixing_calendar_id: None,
            reset_lag_days: None,
            adjust_accrual_dates,
        }
    }

    /// Validate the structural invariants of this fixed-leg specification.
    ///
    /// # Errors
    /// Returns an error stating both dates when `start >= end`.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_core::validation::validate_date_range_strict(
            self.start,
            self.end,
            "FixedLegSpec",
        )
    }
}

/// Specification for floating rate legs in interest rate swaps.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FloatLegSpec {
    /// Contractual observed index identifying historical rate publications.
    pub index_id: finstack_quant_core::types::IndexId,
    /// Discount curve identifier for pricing.
    pub discount_curve_id: CurveId,
    /// Forward curve identifier for rate projections.
    pub forward_curve_id: CurveId,
    /// Spread in basis points added to the forward rate.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub spread_bp: Decimal,
    /// Payment frequency.
    pub frequency: Tenor,
    /// Coupon accrual basis. For a custom term index this also defines
    /// the quote basis over the leg's own dates. Registered indices retain
    /// their published deposit conventions.
    pub day_count: DayCount,
    /// Adjustment for payments and for term fixings after the reset lag.
    /// A fixing uses the joint fixing and publication calendar.
    #[serde(default = "finstack_quant_valuations_core::serde_defaults::bdc_modified_following")]
    pub business_day_convention: BusinessDayConvention,
    /// Optional calendar for business day adjustments.
    pub calendar_id: Option<finstack_quant_core::types::CalendarId>,
    /// Stub period handling rule.
    #[serde(default = "finstack_quant_core::wire::stub_short_front")]
    pub stub: StubKind,
    /// Reset lag in business days for floating rate fixing (default: 0).
    #[serde(default)]
    pub reset_lag_days: i32,
    /// Optional calendar for rate fixing (reset lag).
    #[serde(default)]
    pub fixing_calendar_id: Option<finstack_quant_core::types::CalendarId>,
    /// Start date of the floating leg.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start: Date,
    /// End date of the floating leg.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub end: Date,
    /// Compounding method for floating coupons.
    #[serde(default)]
    pub compounding: finstack_quant_cashflows::builder::FloatingLegCompounding,
    /// Payment lag in business days after period end (default: 0).
    #[serde(default)]
    pub payment_lag_days: i32,
    /// End-of-month roll convention (default: false).
    #[serde(default)]
    pub end_of_month: bool,
}

impl FloatLegSpec {
    /// Observation date on the leg's fixing and registered publication calendars.
    pub(crate) fn term_reset_date(&self, accrual_start: Date, _calendar_id: &str) -> Result<Date> {
        let fixing_cal = finstack_quant_cashflows::builder::index_fixing_calendar_id(
            self.index_id.as_str(),
            self.fixing_calendar_id.as_deref(),
        )?;
        finstack_quant_cashflows::builder::term_reset_date(
            self.index_id.as_str(),
            accrual_start,
            self.reset_lag_days,
            Some(self.business_day_convention),
            Some(fixing_cal),
        )
    }

    /// Period-generation parameters for this leg's accrual schedule.
    ///
    /// Copies the leg's dates, frequency, stub, business-day convention,
    /// end-of-month flag, day count and payment lag, with no roll rule.
    ///
    /// # Arguments
    ///
    /// * `calendar_id` - Holiday calendar id used for payment-date and (when
    ///   `adjust_accrual_dates` is `true`) accrual-date adjustment. Pass
    ///   [`Self::calendar_or_weekends`] for the leg's own calendar with the
    ///   weekends-only fallback.
    /// * `reset_lag_days` - Business days between reset and accrual start
    ///   emitted on each period (`Some(n)`), or `None` when the caller
    ///   computes resets itself and the periods carry no reset date. The
    ///   leg's named fixing calendar takes precedence over `calendar_id`.
    /// * `adjust_accrual_dates` - When `true`, accrual boundaries are moved
    ///   to business days with the leg's business-day convention; when
    ///   `false`, accrual uses the unadjusted roll dates.
    ///
    /// # Errors
    /// Returns an error if the explicit `fixing_calendar_id` (or index default
    /// fixing calendar) is invalid.
    pub fn schedule_params<'a>(
        &'a self,
        calendar_id: &'a str,
        reset_lag_days: Option<i32>,
        adjust_accrual_dates: bool,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::BuildPeriodsParams<'a>>
    {
        let fixing_calendar_id = finstack_quant_cashflows::builder::index_fixing_calendar_id(
            self.index_id.as_str(),
            self.fixing_calendar_id.as_deref(),
        )?;
        Ok(finstack_quant_cashflows::builder::BuildPeriodsParams {
            start: self.start,
            end: self.end,
            frequency: self.frequency,
            stub: self.stub,
            business_day_convention: self.business_day_convention,
            calendar_id: Some(calendar_id),
            grid: if self.end_of_month {
                finstack_quant_core::dates::GridMode::EndOfMonth
            } else {
                finstack_quant_core::dates::GridMode::Natural
            },
            day_count: self.day_count,
            payment_lag_days: self.payment_lag_days,
            end_is_termination_date: Some(true),
            fixing_calendar_id: Some(fixing_calendar_id),
            reset_lag_days,
            adjust_accrual_dates,
        })
    }

    /// The leg's own `calendar_id`, else the weekends-only calendar id.
    pub fn calendar_or_weekends(&self) -> &str {
        self.calendar_id
            .as_deref()
            .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID)
    }

    /// Validate the structural invariants of this floating-leg specification.
    ///
    /// # Errors
    /// Returns an error stating both dates when `start >= end`, and when
    /// `compounding` is `simple_average`, which swap legs do not implement.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        finstack_quant_core::market_data::fixings::validate_fixing_index_id(
            self.index_id.as_str(),
        )?;
        if self.compounding
            == finstack_quant_cashflows::builder::FloatingLegCompounding::SimpleAverage
        {
            return Err(simple_average_unsupported());
        }
        finstack_quant_core::validation::validate_date_range_strict(
            self.start,
            self.end,
            "FloatLegSpec",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn paying_cash_keeps_the_contractual_redemption_and_outstanding() {
        use finstack_quant_cashflows::builder::{
            CouponType, FixedCouponSpec, ScheduleParams, ScheduleParamsInput,
        };
        use finstack_quant_core::{currency::Currency, money::Money};

        let issue = date!(2025 - 01 - 15);
        let maturity = date!(2026 - 01 - 15);
        let principal = Money::from((100_000_000_i64, Currency::USD));
        let receive = CashFlowSchedule::builder()
            .principal(principal, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
            .expect("valid amortization")
            .fixed_cf(FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate: Decimal::new(5, 2),
                schedule: ScheduleParams::new(ScheduleParamsInput {
                    frequency: Tenor::annual(),
                    day_count: DayCount::Act365F,
                    grid: finstack_quant_core::dates::GridMode::Natural,
                    business_day_convention: BusinessDayConvention::Unadjusted,
                    calendar_id: None,
                    stub: StubKind::None,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                })
                .expect("annual ACT/365F"),
            })
            .expect("fixed coupon")
            .build(None, None)
            .expect("funded bullet");
        let pay = pay_leg_schedule(receive.clone()).expect("pay the leg");
        assert_eq!(pay.get_opening(), receive.get_opening());
        assert_eq!(
            pay.outstanding_by_date().unwrap(),
            receive.outstanding_by_date().unwrap()
        );
        let coupon = Money::from((-5_000_000_i64, Currency::USD));
        let repayment = Money::from((-100_000_000_i64, Currency::USD));
        assert_eq!(
            pay.get_settlements(issue, true).unwrap(),
            [
                (issue, principal),
                (maturity, coupon),
                (maturity, repayment)
            ]
        );
        let parents = &pay.get_meta().coupon_calculations;
        assert_eq!(parents.len(), 1);
        assert_eq!(parents[0].cash, coupon);
        assert_eq!(parents[0].total, coupon);
        assert_eq!(pay.get_flows()[2].get_principal_delta(), Some(repayment));
        assert_eq!(
            pay.outstanding_at_dates(&[maturity]).unwrap(),
            vec![Money::zero(Currency::USD)]
        );
    }

    fn fixed_leg(start: Date, end: Date) -> FixedLegSpec {
        FixedLegSpec {
            discount_curve_id: CurveId::new("USD-OIS"),
            rate: Decimal::new(5, 2),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::ShortFront,
            start,
            end,
            payment_lag_days: 0,
            end_of_month: false,
        }
    }

    fn float_leg(start: Date, end: Date) -> FloatLegSpec {
        FloatLegSpec {
            discount_curve_id: CurveId::new("USD-OIS"),
            index_id: "USD-SOFR".into(),
            forward_curve_id: CurveId::new("USD-SOFR"),
            spread_bp: Decimal::ZERO,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::ShortFront,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            start,
            end,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::default(),
            payment_lag_days: 0,
            end_of_month: false,
        }
    }

    #[test]
    fn fixed_leg_validate_rejects_non_increasing_dates() {
        let start = date!(2025 - 03 - 15);
        let end = date!(2030 - 03 - 15);

        let equal = fixed_leg(start, start)
            .validate()
            .expect_err("start == end must be rejected");
        assert!(
            equal.to_string().contains("FixedLegSpec"),
            "error should name the leg: {equal}"
        );

        assert!(fixed_leg(end, start).validate().is_err());
        assert!(fixed_leg(start, end).validate().is_ok());
    }

    #[test]
    fn float_leg_validate_rejects_non_increasing_dates() {
        let start = date!(2025 - 03 - 15);
        let end = date!(2030 - 03 - 15);

        let equal = float_leg(start, start)
            .validate()
            .expect_err("start == end must be rejected");
        assert!(
            equal.to_string().contains("FloatLegSpec"),
            "error should name the leg: {equal}"
        );

        assert!(float_leg(end, start).validate().is_err());
        assert!(float_leg(start, end).validate().is_ok());
    }

    #[test]
    fn floating_period_uses_the_explicit_fixing_calendar() {
        let mut leg = float_leg(date!(2025 - 01 - 02), date!(2025 - 04 - 02));
        leg.fixing_calendar_id = Some("usny".into());
        let period = finstack_quant_cashflows::builder::build_single_period(
            leg.schedule_params("weekends_only", Some(1), false)
                .expect("schedule params"),
        )
        .expect("quarterly period with separate calendars");
        // The New York fixing calendar closes on Wednesday 1 January.
        assert_eq!(period.get_reset_date(), Some(date!(2024 - 12 - 31)));
        assert_eq!(period.get_payment_date(), date!(2025 - 04 - 02));
    }

    #[test]
    fn float_leg_reset_lag_days_defaults_to_zero_on_the_wire() {
        let json = r#"{
            "discount_curve_id": "USD-OIS",
            "index_id": "USD-SOFR-3M",
            "forward_curve_id": "USD-SOFR-3M",
            "spread_bp": "0",
            "frequency": {"count": 3, "unit": "months"},
            "day_count": "act_360",
            "calendar_id": null,
            "start": "2025-01-15",
            "end": "2030-01-15"
        }"#;
        let leg: FloatLegSpec = serde_json::from_str(json).expect("float leg without reset lag");
        assert_eq!(leg.reset_lag_days, 0);
        assert_eq!(leg.payment_lag_days, 0);
        assert!(!leg.end_of_month);
    }

    #[test]
    fn float_leg_validate_rejects_simple_average() {
        let mut leg = float_leg(date!(2025 - 03 - 15), date!(2030 - 03 - 15));
        leg.compounding = finstack_quant_cashflows::builder::FloatingLegCompounding::SimpleAverage;
        assert!(
            leg.validate()
                .expect_err("simple_average must be rejected")
                .to_string()
                .contains("simple_average")
        );
    }

    #[test]
    fn test_add_payment_delay_zero_days() {
        let d = date!(2025 - 01 - 15);
        let result = add_payment_delay(d, 0, None).expect("should succeed");
        assert_eq!(result, d);
    }

    #[test]
    fn test_add_payment_delay_negative_days_errors() {
        let d = date!(2025 - 01 - 15);
        let result = add_payment_delay(d, -1, None);
        assert!(
            matches!(result, Err(finstack_quant_core::Error::Validation(_))),
            "add_payment_delay with negative delay must return Validation error, got {result:?}"
        );
    }

    #[test]
    fn test_add_payment_delay_positive_days() {
        let d = date!(2025 - 01 - 17); // Friday
        let result = add_payment_delay(d, 2, None).expect("should succeed");
        // Friday + 2 business days = Tuesday (skipping Sat/Sun)
        assert_eq!(result, date!(2025 - 01 - 21));
    }

    #[test]
    fn test_add_payment_delay_invalid_calendar_errors() {
        let d = date!(2025 - 01 - 15);
        let result = add_payment_delay(d, 2, Some("nonexistent_calendar"));
        assert!(
            result.is_err(),
            "add_payment_delay with nonexistent calendar must return Err"
        );
    }
}
