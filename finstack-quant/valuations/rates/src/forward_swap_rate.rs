//! Pricing and metric helpers for interest-rate instruments.
//!
use finstack_quant_core::Result;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::types::CurveId;

/// Inputs for forward swap rate calculation.
pub struct ForwardSwapRateInputs<'a> {
    /// Market context containing the referenced curves.
    pub market: &'a MarketContext,
    /// Discount curve used for annuity and discount-factor calculations.
    pub discount_curve_id: &'a CurveId,
    /// Forward/projection curve used for floating-leg forward rates.
    pub forward_curve_id: &'a CurveId,
    /// Valuation date.
    pub as_of: Date,
    /// Swap effective/start date.
    pub start: Date,
    /// Swap maturity/end date.
    pub end: Date,
    /// Fixed leg payment frequency.
    pub fixed_frequency: Tenor,
    /// Fixed leg day-count convention.
    pub fixed_day_count: DayCount,
    /// Floating leg payment/reset frequency.
    pub float_frequency: Tenor,
    /// Floating leg day-count convention.
    pub float_day_count: DayCount,
    /// Calendar used to adjust reference-swap schedules.
    pub calendar_id: &'a str,
    /// Business-day convention for both legs.
    pub business_day_convention: BusinessDayConvention,
    /// Stub rule for irregular reference swaps.
    pub stub: StubKind,
    /// Preserve end-of-month rolls.
    pub end_of_month: bool,
    /// Payment lag in business days.
    pub payment_lag_days: i32,
    /// Require a term projection curve whose tenor matches `float_frequency`.
    /// Disable for overnight-compounded reference swaps.
    pub enforce_forward_tenor: bool,
}

/// Calculate forward swap rate and annuity for a swap running from `start` to `end`.
///
/// Uses curve-consistent time mapping:
/// - Discount factors use the discount curve's own day-count basis
/// - Forward rates use the forward curve's own time basis
/// - Accruals use the supplied fixed and floating leg day-count conventions
///   between the business-day-adjusted schedule dates, as a standard swap does
///
/// # Arguments
///
/// * `inputs` - Complete reference-swap definition: market context, curve IDs,
///   valuation/start/end dates, leg frequencies/day counts, calendar,
///   business-day/stub/EOM rules, payment lag, and tenor-enforcement policy.
pub fn calculate_forward_swap_rate(inputs: ForwardSwapRateInputs<'_>) -> Result<(f64, f64)> {
    let disc = inputs
        .market
        .get_discount(inputs.discount_curve_id.as_ref())?;

    let sched_fixed = finstack_quant_cashflows::builder::build_periods(
        finstack_quant_cashflows::builder::BuildPeriodsParams {
            start: inputs.start,
            end: inputs.end,
            frequency: inputs.fixed_frequency,
            stub: inputs.stub,
            business_day_convention: inputs.business_day_convention,
            calendar_id: inputs.calendar_id,
            end_of_month: inputs.end_of_month,
            day_count: inputs.fixed_day_count,
            payment_lag_days: inputs.payment_lag_days,
            reset_lag_days: None,
            // Standard (ISDA) swaps accrue on the adjusted schedule dates.
            adjust_accrual_dates: true,
            roll_rule: finstack_quant_cashflows::builder::RollRule::None,
        },
    )?;

    let annuity = crate::irs::cashflow::fixed_leg_annuity(
        &sched_fixed,
        disc.as_ref(),
        inputs.as_of,
        inputs.as_of,
    )?;

    if annuity.abs() < 1e-10 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Annuity is near-zero ({}) for swap from {} to {}; check curve or schedule configuration",
            annuity, inputs.start, inputs.end
        )));
    }

    let fwd_curve = if inputs.forward_curve_id == inputs.discount_curve_id {
        None
    } else {
        let curve = inputs
            .market
            .get_forward(inputs.forward_curve_id.as_ref())?;
        if inputs.enforce_forward_tenor {
            finstack_quant_valuations_core::instruments::pricing::term_fixings::validate_term_curve_tenor(
                curve.as_ref(),
                inputs.float_frequency,
                "CMS reference swap",
            )?;
        }
        Some(curve)
    };
    let sched_float = finstack_quant_cashflows::builder::build_periods(
        finstack_quant_cashflows::builder::BuildPeriodsParams {
            start: inputs.start,
            end: inputs.end,
            frequency: inputs.float_frequency,
            stub: inputs.stub,
            business_day_convention: inputs.business_day_convention,
            calendar_id: inputs.calendar_id,
            end_of_month: inputs.end_of_month,
            day_count: inputs.float_day_count,
            payment_lag_days: inputs.payment_lag_days,
            reset_lag_days: None,
            // Standard (ISDA) swaps accrue on the adjusted schedule dates.
            adjust_accrual_dates: true,
            roll_rule: finstack_quant_cashflows::builder::RollRule::None,
        },
    )?;

    let mut pv_float = 0.0;
    for period in &sched_float {
        let accrual = period.accrual_year_fraction;
        let coupon = if let Some(curve) = &fwd_curve {
            curve
                .as_ref()
                .rate_between_dates(period.accrual_start, period.accrual_end, accrual)?
                * accrual
        } else {
            disc.df_on_date(period.accrual_start)? / disc.df_on_date(period.accrual_end)? - 1.0
        };
        let df = disc
            .as_ref()
            .df_between_dates(inputs.as_of, period.payment_date)?;
        pv_float += coupon * df;
    }

    let rate = pv_float / annuity;
    Ok((rate, annuity))
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::types::CurveId;
    use time::Month;

    #[test]
    fn shared_forward_swap_rate_matches_flat_single_curve_formula() {
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let discount_curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (1.0, (-0.05_f64).exp()),
                (10.0, (-0.5_f64).exp()),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let market = MarketContext::new()
            .insert(discount_curve)
            .expect("insert market curve");
        let start = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");
        let end = Date::from_calendar_date(2031, Month::January, 1).expect("valid date");

        let (rate, annuity) = calculate_forward_swap_rate(ForwardSwapRateInputs {
            market: &market,
            discount_curve_id: &CurveId::from("USD-OIS"),
            forward_curve_id: &CurveId::from("USD-OIS"),
            as_of,
            start,
            end,
            fixed_frequency: "1Y".parse().expect("tenor"),
            fixed_day_count: DayCount::Act365F,
            float_frequency: "1Y".parse().expect("tenor"),
            float_day_count: DayCount::Act365F,
            calendar_id: finstack_quant_core::dates::WEEKENDS_ONLY_ID,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            stub: StubKind::None,
            end_of_month: false,
            payment_lag_days: 0,
            enforce_forward_tenor: false,
        })
        .expect("forward swap rate");

        assert!(annuity > 0.0);
        assert!((rate - 0.051271096).abs() < 1e-3, "rate={rate}");
    }
    #[test]
    fn single_curve_forward_accrues_on_adjusted_dates_and_pays_lagged() {
        use finstack_quant_core::dates::{DateExt, adjust, calendar_by_id_strict};
        let as_of = Date::from_calendar_date(2025, Month::January, 2).expect("date");
        let start = Date::from_calendar_date(2025, Month::January, 31).expect("date");
        let end = Date::from_calendar_date(2027, Month::January, 31).expect("date");
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.97), (2.0, 0.89), (3.0, 0.83)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");
        let disc = market.get_discount("USD-OIS").expect("curve");
        let calendar_id = finstack_quant_core::dates::WEEKENDS_ONLY_ID;
        let calendar = calendar_by_id_strict(calendar_id).expect("calendar");
        for business_day_convention in [
            BusinessDayConvention::Unadjusted,
            BusinessDayConvention::Following,
            BusinessDayConvention::ModifiedFollowing,
        ] {
            for lag in [0, 2, 20] {
                let (rate, annuity) = calculate_forward_swap_rate(ForwardSwapRateInputs {
                    market: &market,
                    discount_curve_id: &CurveId::from("USD-OIS"),
                    forward_curve_id: &CurveId::from("USD-OIS"),
                    as_of,
                    start,
                    end,
                    fixed_frequency: Tenor::quarterly(),
                    fixed_day_count: DayCount::Thirty360,
                    float_frequency: Tenor::semi_annual(),
                    float_day_count: DayCount::Act360,
                    calendar_id,
                    business_day_convention,
                    stub: StubKind::None,
                    end_of_month: true,
                    payment_lag_days: lag,
                    enforce_forward_tenor: false,
                })
                .expect("forward swap rate");
                let mut expected = 0.0;
                for month in [0, 6, 12, 18] {
                    // Accrual runs between the adjusted schedule dates.
                    let a = adjust(
                        start.add_months(month).expect("start"),
                        business_day_convention,
                        calendar,
                    )
                    .expect("adjusted start");
                    let b = adjust(
                        start.add_months(month + 6).expect("end"),
                        business_day_convention,
                        calendar,
                    )
                    .expect("adjusted end");
                    let payment = b.add_business_days(lag, calendar).expect("lagged payment");
                    expected += (disc.df_on_date(a).expect("df") / disc.df_on_date(b).expect("df")
                        - 1.0)
                        * disc
                            .as_ref()
                            .df_between_dates(as_of, payment)
                            .expect("payment df");
                }
                assert!(
                    (rate * annuity - expected).abs() < 1e-12,
                    "business_day_convention={business_day_convention:?}, lag={lag}"
                );
                // Contiguous adjusted periods paid at their ends telescope.
                if lag == 0 {
                    let first = adjust(start, business_day_convention, calendar).expect("start");
                    let last = adjust(end, business_day_convention, calendar).expect("end");
                    let telescope = disc.as_ref().df_between_dates(as_of, first).expect("df")
                        - disc.as_ref().df_between_dates(as_of, last).expect("df");
                    assert!((expected - telescope).abs() < 1e-12);
                }
            }
        }
    }
}
