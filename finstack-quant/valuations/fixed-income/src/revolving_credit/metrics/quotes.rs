//! Quote metrics for revolving credit facilities: discount margin, yield to
//! maturity, price from a quoted discount margin, accrued interest and the
//! running all-in rate.
//!
//! All five run on the facility's contractual schedule (the expected,
//! path-averaged schedule for a stochastic facility) anchored at the
//! settlement date `facility.settlement_date(as_of)`. Quotes follow LSTA
//! practice: a clean price applies to the drawn balance at settlement plus
//! accrued cash interest; the undrawn commitment and letters of credit are
//! not in the quote, though their fees are in the flows being repriced.
//! Without a quote the target is the model value, less the flows paid before
//! settlement, carried from the valuation date to settlement on the discount
//! curve, so with the default `settlement_days = 0` the model discount margin
//! of a par facility on a flat consistent curve is exactly its contractual
//! margin.

use finstack_quant_core::market_data::traits::Discounting;
use std::sync::Arc;

use finstack_quant_core::Result;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::{Date, DayCountContext};

use crate::loan_quotes::{
    DEFAULT_DM_PRICE_TOLERANCE, DiscountMarginSolveControls, all_in_rate_from_schedule,
    discount_margin_bracket, pv_with_discount_margin, solve_discount_margin,
};
use crate::revolving_credit::RevolvingCredit;
use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// The facility's settlement schedule, built once per metric context.
fn cached_schedule(context: &mut MetricContext) -> Result<Arc<CashFlowSchedule>> {
    crate::loan_quotes::cached_schedule(context, |facility: &RevolvingCredit, market, as_of| {
        facility.raw_cashflow_schedule(market, as_of)
    })
}

/// Cash interest accrued from the start of the accrual period containing
/// `settlement` up to `settlement`, pro rata on the facility day count from
/// that period's scheduled interest flow. Zero when no interest flow exists
/// for the period (nothing drawn) or settlement lies past the last period.
pub(crate) fn accrued_interest(
    facility: &RevolvingCredit,
    schedule: &CashFlowSchedule,
    settlement: Date,
) -> Result<f64> {
    let periods = crate::revolving_credit::schedule_projection::build_payment_periods(facility)?;
    let Some(period) = periods
        .iter()
        .find(|p| p.get_accrual_start() <= settlement && settlement < p.get_accrual_end())
    else {
        return Ok(0.0);
    };
    let interest: f64 = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_date() == period.get_payment_date() && cf.get_kind().is_coupon())
        .map(|cf| cf.get_amount().amount())
        .sum();
    if interest == 0.0 {
        return Ok(0.0);
    }
    let ctx = match facility.day_count {
        finstack_quant_core::dates::DayCount::Act365L
        | finstack_quant_core::dates::DayCount::ActActIsma => DayCountContext {
            frequency: Some(facility.frequency),
            coupon_period: Some((period.get_accrual_start(), period.get_accrual_end())),
            ..Default::default()
        },
        _ => DayCountContext::default(),
    };
    let elapsed = facility
        .day_count
        .year_fraction(period.get_accrual_start(), settlement, ctx)?;
    let full = facility.day_count.year_fraction(
        period.get_accrual_start(),
        period.get_accrual_end(),
        ctx,
    )?;
    if full <= 0.0 {
        return Ok(0.0);
    }
    Ok(interest * elapsed / full)
}

/// Holder-view cash flows strictly after `settlement`: coupons, fees,
/// principal repayments and funding legs (negative draws). PIK is excluded.
fn holder_flows(schedule: &CashFlowSchedule, settlement: Date) -> Vec<(Date, f64)> {
    schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_date() > settlement && cf.get_kind().is_cash_settlement())
        .map(|cf| (cf.get_date(), cf.get_amount().amount()))
        .collect()
}

/// Dirty target price at settlement: the quoted clean price on the drawn
/// balance plus accrued, else the model value carried to settlement net of
/// the flows paid in `(as_of, settlement]`, which go to the seller.
fn target_price(
    facility: &RevolvingCredit,
    schedule: &CashFlowSchedule,
    context: &MetricContext,
    settlement: Date,
) -> Result<f64> {
    let as_of = context.as_of;
    if let Some(px) = facility
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct
    {
        let drawn = super::drawn_at(facility, as_of, settlement)?.amount();
        return Ok(px / 100.0 * drawn + accrued_interest(facility, schedule, settlement)?);
    }
    let disc = context
        .curves
        .get_discount(facility.discount_curve_id.as_str())?;
    let df_settle = disc.df_between_dates(as_of, settlement)?;
    if df_settle <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "discount factor from {as_of} to settlement {settlement} must be positive"
        )));
    }
    let hazard = match &facility.credit_curve_id {
        Some(id) if facility.is_deterministic() => Some(context.curves.get_hazard(id.as_str())?),
        _ => None,
    };
    let survival_between = |date: Date| -> Result<f64> {
        let Some(ref h) = hazard else {
            return Ok(1.0);
        };
        let t0 = h
            .day_count()
            .year_fraction(h.base_date(), as_of, h.day_count_context())?;
        let t1 = h
            .day_count()
            .year_fraction(h.base_date(), date, h.day_count_context())?;
        let sp0 = h.sp(t0)?;
        let sp1 = h.sp(t1)?;
        if !sp0.is_finite() || sp0 <= 0.0 || !sp1.is_finite() || sp1 <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "survival probability from {as_of} to {date} must be finite and positive"
            )));
        }
        Ok(sp1 / sp0)
    };
    let carry = df_settle * survival_between(settlement)?;
    // Remove interim flows paid in (as_of, settlement] on the same DF * survival basis.
    let mut pre_settlement = 0.0;
    for cf in schedule.get_flows().iter().filter(|cf| {
        cf.get_date() > as_of && cf.get_date() <= settlement && cf.get_kind().is_cash_settlement()
    }) {
        let d = cf.get_date();
        pre_settlement +=
            cf.get_amount().amount() * disc.df_between_dates(as_of, d)? * survival_between(d)?;
    }
    Ok((context.base_value.amount() - pre_settlement) / carry)
}

/// Contractual margin at `as_of` for the discount-margin guess and the
/// floating-only guard.
fn contractual_margin(facility: &RevolvingCredit, as_of: Date) -> Result<f64> {
    match &facility.rate {
        RateSpec::Floating(spec) => {
            Ok(crate::loan_quotes::floating_margin(spec)?
                + facility.margin_delta_bp_at(as_of) * 1e-4)
        }
        RateSpec::Fixed { .. } => Err(finstack_quant_core::Error::Validation(format!(
            "RevolvingCredit {}: discount margin is defined for floating-rate facilities only",
            facility.id
        ))),
    }
}

/// Discount margin of a floating-rate facility: the constant spread over the
/// discount curve at which the contractual flows after settlement reprice to
/// the target (quoted clean price on the drawn balance plus accrued, else the
/// model value). Decimal, comparable with the contractual margin.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct DiscountMarginCalculator;

impl MetricCalculator for DiscountMarginCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let schedule = cached_schedule(context)?;
        let facility: &RevolvingCredit = context.instrument_as()?;
        let as_of = context.as_of;
        let _margin = contractual_margin(facility, as_of)?;
        let settlement = facility.settlement_date(as_of)?;
        let target = target_price(facility, &schedule, context, settlement)?;
        let flows = holder_flows(&schedule, settlement);
        let disc = context
            .curves
            .get_discount(facility.discount_curve_id.as_str())?;
        let compounds = facility.quote_compounding;
        let (lower, upper) = discount_margin_bracket(&flows, settlement, disc.as_ref(), compounds)?;
        solve_discount_margin(
            &flows,
            settlement,
            disc.as_ref(),
            compounds,
            target,
            DiscountMarginSolveControls {
                lower,
                upper,
                spread_tolerance: 1e-12,
                max_iterations: 100,
                price_tolerance: DEFAULT_DM_PRICE_TOLERANCE,
            },
        )
    }
}

/// Clean price per 100 of the drawn balance at settlement implied by the
/// quoted discount margin (`market_quotes.quoted_discount_margin`, decimal):
/// `(PV of the flows after settlement at that margin − accrued) / drawn × 100`.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct PriceFromDmCalculator;

impl MetricCalculator for PriceFromDmCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let schedule = cached_schedule(context)?;
        let facility: &RevolvingCredit = context.instrument_as()?;
        let as_of = context.as_of;
        contractual_margin(facility, as_of)?;
        let dm = facility
            .instrument_pricing_overrides
            .market_quotes
            .quoted_discount_margin
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "RevolvingCredit {}: price_from_dm requires \
                     instrument_pricing_overrides.market_quotes.quoted_discount_margin (decimal)",
                    facility.id
                ))
            })?;
        let settlement = facility.settlement_date(as_of)?;
        let drawn = super::drawn_at(facility, as_of, settlement)?.amount();
        if drawn <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit {}: price_from_dm needs a positive drawn balance at settlement \
                 {settlement} (a quote applies to funded principal only)",
                facility.id
            )));
        }
        let flows = holder_flows(&schedule, settlement);
        let disc = context
            .curves
            .get_discount(facility.discount_curve_id.as_str())?;
        let pv = pv_with_discount_margin(
            &flows,
            settlement,
            disc.as_ref(),
            facility.quote_compounding,
            dm,
        )?;
        let accrued = accrued_interest(facility, &schedule, settlement)?;
        Ok((pv - accrued) / drawn * 100.0)
    }
}

/// Yield to maturity: the IRR on the facility day count of the holder-view
/// flows after settlement against the target price paid at settlement.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct YtmCalculator;

impl MetricCalculator for YtmCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let schedule = cached_schedule(context)?;
        let facility: &RevolvingCredit = context.instrument_as()?;
        let as_of = context.as_of;
        let settlement = facility.settlement_date(as_of)?;
        let target = target_price(facility, &schedule, context, settlement)?;
        crate::loan_quotes::ytm_from_schedule(&schedule, settlement, -target, facility.yield_basis)
    }
}

/// Running cash all-in rate: cash interest and every fee after the
/// valuation date over the time-weighted drawn balance to maturity.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct AllInRateCalculator;

impl MetricCalculator for AllInRateCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let schedule = cached_schedule(context)?;
        let facility: &RevolvingCredit = context.instrument_as()?;
        let mut with_opening = (*schedule).clone();
        // The outstanding path needs the opening funding leg; a seasoned
        // facility's schedule starts at the anchor balance without one.
        if facility.issue_date <= context.as_of && facility.drawn.amount() > 0.0 {
            let mut flows = with_opening.get_flows().to_vec();
            flows.push({
                // The par change equals the cash (record CORE-CONVENTIONS-015 #4).
                let cash = facility.drawn.checked_neg();
                finstack_quant_core::cashflow::CashFlowParams::new(
                    facility.issue_date,
                    None,
                    cash,
                    CFKind::Notional,
                    0.0,
                    None,
                )
                .with_principal(cash.checked_neg(), facility.issue_date)
                .build()?
            });
            with_opening = finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
                flows,
                Some(finstack_quant_cashflows::builder::Opening {
                    opening_date: facility.issue_date,
                    balance: finstack_quant_core::money::Money::zero(
                        facility.commitment.currency(),
                    ),
                    through_date: facility.maturity,
                }),
                with_opening.get_meta().clone(),
            )?;
        }
        all_in_rate_from_schedule(
            &with_opening,
            context.as_of,
            facility.day_count,
            facility.maturity,
        )
    }
}

/// Cash interest accrued to the settlement date on the drawn balance, in the
/// facility currency.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct AccruedInterestCalculator;

impl MetricCalculator for AccruedInterestCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let schedule = cached_schedule(context)?;
        let facility: &RevolvingCredit = context.instrument_as()?;
        let settlement = facility.settlement_date(context.as_of)?;
        accrued_interest(facility, &schedule, settlement)
    }
}
