//! Premium schedules, coupon accruals, par spread, risky annuity and PV01, and
//! full NPV for single-name CDS pricing.

use super::conventions::settlement_date;
use super::engine::{
    AodInputs, CouponPeriod, act360_inclusive_year_fraction, add_premium_period, calendar_for,
    clean_accrued_amount, pv_protection_leg_raw, signed_npv, spread_decimal, upfront_pv,
};
use crate::CdsDateRegime;
use crate::cds::isda_schedule::SpotLegs;
use crate::cds::{CreditDefaultSwap, IsdaCdsSchedule};
use finstack_quant_core::dates::{Date, DayCount, DayCountContext, Schedule, StubKind, Tenor};
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_core::{Error, Result};

/// Undiscounted protection cash, conditional on survival at valuation close.
/// Use the pricing convention’s effective close, including its forward-start rule.
pub(crate) fn covered_loss(
    cds: &CreditDefaultSwap,
    hazard: &HazardCurve,
    as_of: Date,
) -> Result<f64> {
    let maturity = cds.premium_leg.end;
    if as_of >= maturity {
        return Ok(0.0);
    }
    super::validate_hazard_terms(
        cds.notional.currency(),
        cds.protection_leg.recovery_rate,
        hazard,
    )?;
    let left = cds
        .valuation_convention
        .protection_leg_start(as_of, cds.protection_start());
    if left >= maturity {
        return Ok(0.0);
    }
    let prior = hazard.integrated_hazard_between_dates(as_of, left)?;
    let probability = hazard.conditional_default_prob_on_dates(left, maturity)?;
    if probability == 0.0 {
        return Ok(0.0);
    }
    let exposure = cds.notional.amount() * (1.0 - cds.protection_leg.recovery_rate);
    // Scale in log space if survival alone would be subnormal.
    let loss = if prior > -f64::MIN_POSITIVE.ln() {
        (exposure.ln() + probability.ln() - prior).exp()
    } else {
        exposure * (-prior).exp() * probability
    };
    if !loss.is_finite() || loss <= 0.0 {
        return Err(Error::Validation(
            "CDS expected loss outside the representable positive range".into(),
        ));
    }
    Ok(loss)
}

/// Generate contractual accrual and payment dates from the premium terms.
fn premium_schedule(cds: &CreditDefaultSwap) -> Result<Schedule> {
    let builder = match cds.premium_leg.date_regime {
        CdsDateRegime::Standard => {
            if cds.premium_leg.frequency != Tenor::quarterly() {
                return Err(Error::Validation(
                    "premium.date_regime = standard requires quarterly frequency; set \
                     premium.date_regime = bespoke for bespoke premium terms"
                        .into(),
                ));
            }
            // The standard regime runs quarterly on CDS roll dates from the
            // roll on or before the premium start, with a short final period
            // for an off-grid maturity; it owns that stub (record
            // CALIBRATION-FRAMEWORK-007, O7).
            let anchor = if finstack_quant_core::dates::is_cds_date(cds.premium_leg.start) {
                cds.premium_leg.start
            } else {
                finstack_quant_core::dates::prev_cds_date(cds.premium_leg.start)?
            };
            Schedule::builder(anchor, cds.premium_leg.end)?
                .frequency(Tenor::quarterly())
                .stub_rule(StubKind::ShortBack)
        }
        CdsDateRegime::Bespoke => Schedule::builder(cds.premium_leg.start, cds.premium_leg.end)?
            .frequency(cds.premium_leg.frequency)
            .stub_rule(cds.premium_leg.stub),
    };
    let mut builder = builder.grid(finstack_quant_core::dates::GridMode::Natural);
    builder = match cds.premium_leg.calendar_id.as_deref() {
        Some(calendar_id) => {
            builder.adjust_with(cds.premium_leg.business_day_convention, calendar_id)
        }
        None => builder.unadjusted(),
    };
    let schedule = builder.build()?;
    let mut dates = schedule.get_dates().to_vec();
    dates[0] = cds.premium_leg.start;
    Schedule::new(
        dates,
        schedule.get_payment_dates().to_vec(),
        schedule.get_fixing_dates().to_vec(),
    )
}

pub(crate) fn coupon_periods(cds: &CreditDefaultSwap) -> Result<Vec<CouponPeriod>> {
    if cds.premium_leg.start >= cds.premium_leg.end {
        return Ok(Vec::new());
    }
    let schedule = premium_schedule(cds)?;
    let adjusted = cds.uses_adjusted_premium_accrual_dates();
    Ok(schedule
        .get_dates()
        .windows(2)
        .enumerate()
        .map(|(idx, dates)| {
            let payment_date = schedule.get_payment_dates()[idx];
            CouponPeriod {
                accrual_start: if adjusted && idx > 0 {
                    schedule.get_payment_dates()[idx - 1]
                } else {
                    dates[0]
                },
                accrual_end: if adjusted
                    && (idx + 1 < schedule.get_payment_dates().len()
                        || cds.valuation_convention.act360_includes_last_day())
                {
                    payment_date
                } else {
                    dates[1]
                },
                payment_date,
                is_final: idx + 1 == schedule.get_payment_dates().len(),
            }
        })
        .collect())
}

pub(crate) fn coupon_accrual(cds: &CreditDefaultSwap, period: &CouponPeriod) -> Result<f64> {
    if period.accrual_end > period.accrual_start
        && cds.premium_leg.day_count == DayCount::Act360
        && (cds.valuation_convention.act360_includes_last_day()
            || (cds.uses_adjusted_premium_accrual_dates() && period.is_final))
    {
        return Ok(act360_inclusive_year_fraction(
            period.accrual_start,
            period.accrual_end,
        ));
    }

    let end = if period.is_final
        && cds.uses_clean_price()
        && cds.premium_leg.date_regime == CdsDateRegime::Standard
    {
        period
            .accrual_end
            .next_day()
            .ok_or_else(|| Error::Validation("CDS maturity exceeds the date range".into()))?
    } else {
        period.accrual_end
    };
    cds.premium_leg
        .day_count
        .year_fraction(period.accrual_start, end, DayCountContext::default())
}

pub(crate) fn premium_cashflow_accruals(cds: &CreditDefaultSwap) -> Result<Vec<(Date, f64)>> {
    coupon_periods(cds)?
        .into_iter()
        .map(|period| Ok((period.payment_date, coupon_accrual(cds, &period)?)))
        .collect()
}

/// Accrual through the close before step-in. At an intermediate roll the
/// expiring coupon is earned. Only the final period includes its end date.
pub(in crate::cds) fn step_in_accrual(
    cds: &CreditDefaultSwap,
    step_in: Date,
    periods: &[CouponPeriod],
) -> Result<f64> {
    let Some(period) = periods.iter().find(|period| {
        period.accrual_start < step_in
            && (step_in < period.accrual_end || (period.is_final && step_in == period.accrual_end))
    }) else {
        return Ok(0.0);
    };
    cds.premium_leg.day_count.year_fraction(
        period.accrual_start,
        step_in,
        DayCountContext::default(),
    )
}

pub(crate) fn clean_quote_accrual_fraction_from_periods(
    cds: &CreditDefaultSwap,
    as_of: Date,
    periods: &[CouponPeriod],
) -> Result<f64> {
    if as_of < cds.premium_leg.start || as_of >= cds.premium_leg.end {
        return Ok(0.0);
    }
    let close = as_of.next_day().ok_or_else(|| {
        Error::Validation("CDS quote valuation close is outside the date range".into())
    })?;
    if IsdaCdsSchedule::applies_to(cds, as_of) {
        return step_in_accrual(cds, close, periods);
    }
    let Some(period) = periods
        .iter()
        .find(|period| period.accrual_start < as_of && as_of < period.accrual_end)
    else {
        return Ok(0.0);
    };
    cds.premium_leg
        .day_count
        .year_fraction(period.accrual_start, close, DayCountContext::default())
}

pub(crate) fn clean_quote_accrual_fraction(cds: &CreditDefaultSwap, as_of: Date) -> Result<f64> {
    if as_of < cds.premium_leg.start || as_of >= cds.premium_leg.end {
        return Ok(0.0);
    }
    let periods = coupon_periods(cds)?;
    clean_quote_accrual_fraction_from_periods(cds, as_of, &periods)
}

pub(super) fn spot_legs(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
) -> Result<Option<SpotLegs>> {
    IsdaCdsSchedule::spot(cds, disc, as_of)?
        .map(|schedule| schedule.spot_legs(surv))
        .transpose()
}

fn clean_par_spread_denominator(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
) -> Result<f64> {
    if let Some(legs) = spot_legs(cds, disc, surv, as_of)? {
        return Ok(legs.clean_annuity);
    }
    let full_annuity = premium_leg_annuity(cds, disc, surv, as_of, 1.0, true)?;
    let accrued_per_unit_spread = clean_quote_accrual_fraction(cds, as_of)?;
    Ok(full_annuity - accrued_per_unit_spread)
}

/// Per-unit-notional, per-unit-spread denominator used by [`par_spread`].
#[must_use = "denominator computation is pure"]
pub(crate) fn par_spread_denominator(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
) -> Result<f64> {
    if !cds.uses_full_premium_par_spread_denominator() {
        clean_par_spread_denominator(cds, disc, surv, as_of)
    } else {
        premium_leg_annuity(cds, disc, surv, as_of, 1.0, true)
    }
}

/// Protection PV in currency and running annuity per unit of notional.
pub(crate) fn par_legs(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
) -> Result<(f64, f64)> {
    if let Some(legs) = spot_legs(cds, disc, surv, as_of)? {
        let denom = if cds.uses_full_premium_par_spread_denominator() {
            legs.full_annuity
        } else {
            legs.clean_annuity
        };
        return Ok((legs.protection * cds.notional.amount(), denom));
    }
    Ok((
        pv_protection_leg_raw(cds, disc, surv, as_of)?,
        par_spread_denominator(cds, disc, surv, as_of)?,
    ))
}

/// Calculate the displayed par spread in basis points using the elected convention denominator.
#[must_use = "par spread calculation is pure computation"]
pub(crate) fn par_spread(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
) -> Result<f64> {
    let (protection_pv, denom) = par_legs(cds, disc, surv, as_of)?;
    spread_from_annuity(protection_pv, cds.notional.amount(), denom)
}

/// Coupon of a no-upfront CDS that zeroes the selected clean or dirty PV.
pub(crate) fn zero_upfront_spread(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
) -> Result<f64> {
    if let Some(legs) = spot_legs(cds, disc, surv, as_of)? {
        return spread_from_annuity(
            legs.protection,
            1.0,
            legs.clean_annuity + legs.earned_annuity,
        );
    }
    let protection_pv = pv_protection_leg_raw(cds, disc, surv, as_of)?;
    let annuity = if cds.uses_clean_price() {
        clean_par_spread_denominator(cds, disc, surv, as_of)?
    } else {
        premium_leg_annuity(cds, disc, surv, as_of, 1.0, true)?
    };
    spread_from_annuity(protection_pv, cds.notional.amount(), annuity)
}

fn spread_from_annuity(protection_pv: f64, notional: f64, denom: f64) -> Result<f64> {
    if !denom.is_finite() || denom <= 0.0 || !notional.is_finite() || notional <= 0.0 {
        return Err(Error::Validation(
            "Par spread denominator is non-positive or too small to represent, or exposure is invalid".into(),
        ));
    }
    let bp = (protection_pv / notional) / denom * BASIS_POINTS_PER_UNIT;
    if !bp.is_finite() {
        return Err(Error::Validation("Non-finite CDS par spread".into()));
    }
    Ok(bp)
}

/// Risky annuity: survival-weighted duration of premium payments (without AoD).
#[must_use = "risky annuity calculation is pure computation"]
pub(crate) fn risky_annuity(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
) -> Result<f64> {
    premium_leg_annuity(cds, disc, surv, as_of, 1.0, false)
}

/// Premium leg PV per unit notional at a running `spread` (decimal),
/// `Σ spread · τ · DF · SP` over unsettled coupons, plus the
/// accrual-on-default integral when `include_aod` is set.
pub(crate) fn premium_leg_annuity(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
    spread: f64,
    include_aod: bool,
) -> Result<f64> {
    if let Some(legs) = spot_legs(cds, disc, surv, as_of)? {
        let annuity = if include_aod {
            legs.full_annuity
        } else {
            legs.scheduled_annuity
        };
        return Ok(spread * (annuity + legs.earned_annuity));
    }
    grid_annuity(
        cds,
        disc,
        surv,
        as_of,
        spread,
        include_aod,
        &coupon_periods(cds)?,
    )
}

/// Premium PV per unit notional of the unsettled coupons in `periods`.
fn grid_annuity(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
    spread: f64,
    include_aod: bool,
    periods: &[CouponPeriod],
) -> Result<f64> {
    let calendar = if include_aod {
        calendar_for(cds)?
    } else {
        None
    };

    let mut annuity = NeumaierAccumulator::new();
    for period in periods {
        if !crate::cds::cash_is_eligible(
            period.payment_date,
            as_of,
            cds.include_valuation_date_cashflows,
        ) {
            continue;
        }
        let accrual = coupon_accrual(cds, period)?;
        let df = disc.df_between_dates(as_of, period.payment_date)?;
        add_premium_period(
            &mut annuity,
            AodInputs {
                cds,
                spread,
                accrual_start_date: period.accrual_start,
                start_date: period.accrual_start.max(as_of),
                end_date: period.accrual_end,
                settlement_delay: cds.protection_leg.settlement_delay,
                calendar,
                as_of,
                disc,
                surv,
                grid_cache: None,
            },
            accrual,
            df,
            include_aod,
        )?;
    }
    annuity.get_total()
}

/// Scheduled premium PV per running basis point, before default accrual
/// and any clean-price rebate.
pub(crate) fn scheduled_pv01(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
) -> Result<f64> {
    Ok(risky_annuity(cds, disc, surv, as_of)? * cds.notional.amount() / BASIS_POINTS_PER_UNIT)
}

/// Risky PV01: PV of 1bp of running premium on the notional, on the
/// instrument's valuation convention (`annuity × Notional / 10000`).
#[must_use = "risky PV01 calculation is pure computation"]
pub(crate) fn risky_pv01(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
) -> Result<f64> {
    let annuity = if cds.uses_clean_price() {
        clean_par_spread_denominator(cds, disc, surv, as_of)?
    } else {
        premium_leg_annuity(cds, disc, surv, as_of, 1.0, true)?
    };
    Ok(annuity * cds.notional.amount() / BASIS_POINTS_PER_UNIT)
}

/// Canonical CDS instrument NPV from the holder's side, including dated
/// upfront cash at its discount factor and Bloomberg CDSW clean accrued add-back.
pub(crate) fn npv_full(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
) -> Result<f64> {
    if let Some(legs) = spot_legs(cds, disc, surv, as_of)? {
        return Ok(legs.npv(cds, spread_decimal(cds)?, upfront_pv(cds, disc, as_of)?));
    }
    let protection_pv = pv_protection_leg_raw(cds, disc, surv, as_of)?;
    let spread = spread_decimal(cds)?;
    let premium_pv =
        cds.notional.amount() * premium_leg_annuity(cds, disc, surv, as_of, spread, true)?;
    let upfront_pv = upfront_pv(cds, disc, as_of)?;
    let clean_accrued = clean_accrued_amount(cds, spread, as_of)?;
    Ok(signed_npv(
        cds,
        protection_pv,
        premium_pv,
        upfront_pv,
        clean_accrued,
    ))
}

/// Signed gross protection payment on an immediate default, `(1 - R) × N`:
/// received by the protection buyer, paid by the seller.
///
/// The default is covered from `protection_start()` (inclusive) until
/// `premium_leg.end` (exclusive), as in the pricer; outside it the payment is
/// zero.
pub(crate) fn default_payout(cds: &CreditDefaultSwap, as_of: Date) -> f64 {
    if as_of < cds.protection_start() || as_of >= cds.premium_leg.end {
        return 0.0;
    }
    -cds.side.sign() * cds.notional.amount() * (1.0 - cds.protection_leg.recovery_rate)
}

/// Signed value of an immediate default less the dirty PV of the rights it ends.
///
/// The default happens at the close of `as_of`, before the next day opens.
/// The holder settles the gross payment less (buyer) or plus (seller) the
/// premium accrued through that close, discounted when the contract pays
/// protection with a lag. The protection leg and every coupon not yet earned
/// end. A booked upfront and a coupon earned but not yet paid survive the
/// default and cancel. Zero from `premium_leg.end` on, when nothing is left
/// to end.
pub(crate) fn jump_to_default(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
) -> Result<f64> {
    if as_of >= cds.premium_leg.end {
        return Ok(0.0);
    }
    let opening = as_of
        .next_day()
        .ok_or_else(|| Error::Validation("CDS default date is outside the date range".into()))?;
    let spread = spread_decimal(cds)?;
    let notional = cds.notional.amount();
    let mut periods = coupon_periods(cds)?;

    let accrued = notional * spread * step_in_accrual(cds, opening, &periods)?;
    let settlement_df = match cds.protection_leg.settlement_delay {
        0 => 1.0,
        lag => disc.df_between_dates(as_of, settlement_date(opening, lag, calendar_for(cds)?)?)?,
    };
    let settlement = (default_payout(cds, as_of) + cds.side.sign() * accrued) * settlement_df;

    let (protection, annuity) = match spot_legs(cds, disc, surv, as_of)? {
        Some(legs) => (legs.protection * notional, legs.full_annuity),
        None => {
            // An intermediate coupon whose last accrual day is `as_of` is earned.
            periods.retain(|period| period.is_final || period.accrual_end > opening);
            (
                pv_protection_leg_raw(cds, disc, surv, as_of)?,
                grid_annuity(cds, disc, surv, as_of, 1.0, true, &periods)?,
            )
        }
    };
    let terminated = cds.side.sign() * (notional * spread * annuity - protection);
    Ok(settlement - terminated)
}
