//! Dated clean CDS legs shared by single-name and index calibration, spot valuation and option exercise.
//! See CREDIT-12 (default cells) and CREDIT-15 (clean exercise cash).

use crate::cds::CreditDefaultSwap;
use crate::cds::pricing::{coupon_periods, validate_hazard_terms};
use finstack_quant_core::dates::{
    Date, DateExt, DayCountContext, HolidayCalendar, calendar_by_id_strict,
};
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::{Error, Result};

/// Cash amounts at exercise settlement, per unit surviving notional.
pub(crate) struct Delivered {
    /// Protection payment including loss given default.
    pub(crate) protection: f64,
    /// Clean premium per unit decimal running coupon.
    pub(crate) annuity: f64,
}

/// Valuation-date amounts per unit of surviving notional. The running
/// annuities exclude already-earned coupons, which belong to the holder.
pub(crate) struct SpotLegs {
    pub protection: f64,
    pub clean_annuity: f64,
    pub full_annuity: f64,
    pub scheduled_annuity: f64,
    pub earned_annuity: f64,
}

impl SpotLegs {
    pub(crate) fn npv(&self, cds: &CreditDefaultSwap, spread: f64, upfront_pv: f64) -> f64 {
        let premium = spread * (self.clean_annuity + self.earned_annuity);
        cds.side.sign() * ((premium - self.protection) * cds.notional.amount() + upfront_pv)
    }
}

fn next(date: Date) -> Result<Date> {
    date.next_day()
        .ok_or_else(|| Error::Validation("CDS accrual exceeds the date range".into()))
}

/// Integrals of `1` and `u` against `exp(-b u)` on `[0, 1]`. Direct evaluation
/// of the first moment loses precision for ordinary daily intensities.
fn moments(b: f64) -> (f64, f64) {
    if b == 0.0 {
        return (1.0, 0.5);
    }
    let mass = -(-b).exp_m1() / b;
    let first = if b < 1e-3 {
        0.5 + b * (-1.0 / 3.0 + b * (0.125 + b * (-1.0 / 30.0 + b / 144.0)))
    } else {
        (mass - (-b).exp()) / b
    };
    (mass, first)
}

/// Derivatives of `m0(b) = ∫₀¹ exp(-b u) du` and `m1(b) = ∫₀¹ u exp(-b u) du`
/// with respect to `b`.
fn moments_deriv(b: f64) -> (f64, f64) {
    if b < 1e-3 {
        let dm0 = -0.5 + b * (1.0 / 3.0 + b * (-0.125 + b * (1.0 / 30.0 - b / 144.0)));
        let dm1 = -1.0 / 3.0 + b * (0.25 + b * (-0.1 + b * (1.0 / 36.0 - b / 168.0)));
        (dm0, dm1)
    } else {
        let (_m0, m1) = moments(b);
        let dm0 = -m1;
        let e = (-b).exp();
        let m2 = (2.0 * m1 - e) / b;
        (dm0, -m2)
    }
}

#[derive(Default)]
struct DefaultLegs {
    hazard: NeumaierAccumulator,
    mass: NeumaierAccumulator,
    accrued: NeumaierAccumulator,
}

impl DefaultLegs {
    /// Split the day's default mass wherever the source intensity changes.
    /// Accrued fractions use the original coupon start even for the first
    /// partial period. A delayed payment has the same DF throughout the day.
    fn add_day(
        &mut self,
        surv: &HazardCurve,
        times: (f64, f64),
        log_dfs: (f64, f64),
        accruals: (f64, f64),
        covered: bool,
        knot_cursor: &mut usize,
    ) -> Result<()> {
        let (start, end) = times;
        if end < start || accruals.1 < accruals.0 {
            return Err(Error::Validation(
                "CDS hazard or accrual clock reversed".into(),
            ));
        }
        if end - start == 0.0 {
            return Ok(());
        }
        let knots = surv.knots();
        while *knot_cursor < knots.len() && knots[*knot_cursor] <= start {
            *knot_cursor += 1;
        }
        let first = *knot_cursor;
        let mut last = first;
        while last < knots.len() && knots[last] < end {
            last += 1;
        }
        let mut left = start;
        let mut a = accruals.0;
        let (left_log_df, log_change) = log_dfs;
        let mut d = left_log_df;
        for right in knots[first..last].iter().copied().chain([end]) {
            let u = (right - start) / (end - start);
            let next_a = accruals.0 + u * (accruals.1 - accruals.0);
            let next_d = left_log_df + u * log_change;
            let hazard = surv.integrated_hazard(left, right)?;
            if hazard > 0.0 {
                let log_weight = d - self.hazard.get_total()?;
                let dz = next_d - d - hazard;
                let (m0, m1) = moments(dz.abs());
                // Integrate from the larger endpoint, including for negative rates.
                let (tau0, tau1) = if dz > 0.0 { (next_a, a) } else { (a, next_a) };
                let factor = hazard * (log_weight + dz.max(0.0)).exp();
                if covered {
                    self.mass.add(factor * m0)?;
                }
                self.accrued.add(factor * (tau0 * (m0 - m1) + tau1 * m1))?;
                self.hazard.add(hazard)?;
            }
            left = right;
            a = next_a;
            d = next_d;
        }
        *knot_cursor = last;
        Ok(())
    }
}

/// Undiscounted expected cash by settlement day. The same daily default
/// moments as the dated legs are evaluated at unit discount. Contemporaneous
/// cash carries the civil day label, so date-only rediscounting is approximate.
pub(crate) fn projected_flows(
    cds: &CreditDefaultSwap,
    surv: &HazardCurve,
    as_of: Date,
) -> Result<Vec<finstack_quant_core::cashflow::CashFlow>> {
    use super::pricing::{
        aod_accrual_bias, aod_tau_remaining, calendar_for, coupon_accrual, settlement_date,
        spread_decimal,
    };
    use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
    use finstack_quant_core::money::Money;

    validate_hazard_terms(
        cds.notional.currency(),
        cds.protection_leg.recovery_rate,
        surv,
    )?;
    let mut flows = Vec::new();
    let notional = cds.side.sign() * cds.notional.amount();
    let money = |v| Money::from_model_value(v, cds.notional.currency());
    let coupon = spread_decimal(cds)?;
    let spot = IsdaCdsSchedule::applies_to(cds, as_of);
    let protection_start = cds
        .valuation_convention
        .protection_leg_start(as_of, cds.protection_start());
    let lag = cds.protection_leg.settlement_delay;
    let calendar = calendar_for(cds)?;
    let mut cursor = 0;
    for period in coupon_periods(cds)? {
        if !super::cash_is_eligible(
            period.payment_date,
            as_of,
            cds.include_valuation_date_cashflows,
        ) {
            continue;
        }
        let start = period.accrual_start;
        let end = period.accrual_end;
        let observation = if spot && !period.is_final {
            end.previous_day()
                .ok_or_else(|| Error::Validation("CDS coupon date underflow".into()))?
        } else {
            end
        };
        // Earned coupons belong to the index-level entitlement state.
        if observation <= as_of {
            continue;
        }
        let accrual = coupon_accrual(cds, &period)?;
        let survival = (-surv.integrated_hazard_between_dates(as_of, observation)?).exp();
        flows.push(
            CashFlowParams::new(
                period.payment_date,
                None,
                money(notional * coupon * accrual * survival)?,
                CFKind::Fixed,
                accrual,
                Some(coupon),
            )
            .build()?,
        );
        let mut close = if spot {
            start
                .previous_day()
                .ok_or_else(|| Error::Validation("CDS accrual date underflow".into()))?
                .max(as_of)
        } else {
            start.max(as_of)
        };
        let mut time = hazard_time(surv, close)?;
        let mut defaults = DefaultLegs::default();
        defaults
            .hazard
            .add(surv.integrated_hazard_between_dates(as_of, close)?)?;
        // Dated clean legs measure actual coupon accrual on the named day.
        // Grid legs interpolate their contractual accrual along the hazard clock.
        let grid_accrual = if spot {
            None
        } else {
            let origin = if start < surv.base_date() {
                -surv.day_count().year_fraction(
                    start,
                    surv.base_date(),
                    surv.day_count_context(),
                )?
            } else {
                hazard_time(surv, start)?
            };
            let span = hazard_time(surv, end)? - origin;
            let slope = if span > 0.0 {
                aod_tau_remaining(cds, start, end)? / span
            } else {
                0.0
            };
            Some((origin, slope))
        };
        let accrued = |date: Date, t: f64| -> Result<f64> {
            if let Some((origin, slope)) = grid_accrual {
                Ok((t - origin) * slope + aod_accrual_bias(cds))
            } else {
                let bias =
                    if cds.premium_leg.day_count == finstack_quant_core::dates::DayCount::Act360 {
                        0.5 / 360.0
                    } else {
                        0.0
                    };
                Ok(cds.premium_leg.day_count.year_fraction(
                    start,
                    next(date)?,
                    DayCountContext::default(),
                )? + bias)
            }
        };
        while close < observation {
            let day = next(close)?;
            let right = hazard_time(surv, day)?;
            defaults.mass = NeumaierAccumulator::new();
            defaults.accrued = NeumaierAccumulator::new();
            defaults.add_day(
                surv,
                (time, right),
                (0.0, 0.0),
                (accrued(close, time)?, accrued(day, right)?),
                close >= protection_start && close < cds.premium_leg.end,
                &mut cursor,
            )?;
            let protection =
                -notional * (1.0 - cds.protection_leg.recovery_rate) * defaults.mass.get_total()?;
            let premium = notional * coupon * defaults.accrued.get_total()?;
            if protection != 0.0 || premium != 0.0 {
                let settlement = settlement_date(day, lag, calendar)?;
                for (kind, cash) in [
                    (CFKind::ProtectionPayment, protection),
                    (CFKind::AccruedOnDefault, premium),
                ] {
                    if cash != 0.0 {
                        flows.push(
                            CashFlowParams::new(settlement, None, money(cash)?, kind, 0.0, None)
                                .build()?,
                        );
                    }
                }
            }
            close = day;
            time = right;
        }
    }
    Ok(flows)
}

pub(crate) fn discounted_default_mass(
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
    expiry: Date,
) -> Result<f64> {
    let mut defaults = DefaultLegs::default();
    let mut day = as_of;
    let mut time = hazard_time(surv, day)?;
    let mut log_df = 0.0_f64;
    let mut knot_cursor = 0usize;
    while day < expiry {
        day = next(day)?;
        let end = hazard_time(surv, day)?;
        let next_df = disc.df_between_dates(as_of, day)?;
        let next_log_df = next_df.ln();
        defaults.add_day(
            surv,
            (time, end),
            (log_df, next_log_df - log_df),
            (0.0, 0.0),
            true,
            &mut knot_cursor,
        )?;
        time = end;
        log_df = next_log_df;
    }
    defaults.mass.get_total()
}

fn hazard_time(surv: &HazardCurve, date: Date) -> Result<f64> {
    let clock = |d| {
        surv.day_count()
            .year_fraction(surv.source_base_date(), d, surv.day_count_context())
    };
    Ok(clock(date)? - clock(surv.base_date())?)
}

struct CoverageDay {
    date: Date,
    covered: bool,
    discounts: (f64, f64),
    log_df0: f64,
    log_df_change: f64,
    accruals: (f64, f64),
    scheduled: f64,
}

/// Prepare dates and discount factors once for all trial intensities.
pub struct IsdaCdsSchedule {
    expiry: Date,
    days: Vec<CoverageDay>,
    currency: finstack_quant_core::currency::Currency,
    recovery: f64,
    pub(crate) settlement_df: f64,
    /// Valuation-date annuity of earned coupons still owed to the existing holder.
    /// These coupons stay outside the clean quote and a newly delivered contract.
    pub(crate) earned_annuity: f64,
    accrued: f64,
    delayed: bool,
    pub(crate) is_non_increasing_df: bool,
    pub(crate) no_default_annuity: f64,
    pub(crate) max_protection: f64,
}

impl IsdaCdsSchedule {
    /// Standard spot upfront and accrued rebate lag in business days.
    /// Protection pays at default, independently of this cash date.
    pub const CASH_SETTLEMENT_DAYS: i32 = 3;

    /// Resolve the standard upfront and accrued rebate payment date.
    ///
    /// # Arguments
    ///
    /// - `as_of` - Trade date, excluded from the three-business-day count.
    /// - `calendar` - Holiday calendar for settlement in the trade currency.
    pub fn spot_settlement(as_of: Date, calendar: &dyn HolidayCalendar) -> Result<Date> {
        as_of.add_business_days(Self::CASH_SETTLEMENT_DAYS, calendar)
    }

    pub(crate) fn applies_to(cds: &CreditDefaultSwap, as_of: Date) -> bool {
        cds.uses_clean_price()
            && cds.premium_leg.date_regime == crate::CdsDateRegime::Standard
            && as_of < cds.premium_leg.end
            && as_of
                .next_day()
                .is_some_and(|step_in| cds.premium_leg.start <= step_in)
    }

    pub(crate) fn spot(
        cds: &CreditDefaultSwap,
        disc: &dyn Discounting,
        as_of: Date,
    ) -> Result<Option<Self>> {
        if !Self::applies_to(cds, as_of) {
            return Ok(None);
        }
        let settlement = Self::spot_settlement(as_of, Self::cash_calendar(cds)?)?;
        Self::new(cds, disc, as_of, settlement).map(Some)
    }

    fn cash_calendar(cds: &CreditDefaultSwap) -> Result<&'static dyn HolidayCalendar> {
        let id = match cds.premium_leg.calendar_id.as_deref() {
            Some(id) => id,
            None => CreditDefaultSwap::market_conventions(cds.convention, cds.notional.currency())?
                .calendar_id
                .as_str(),
        };
        calendar_by_id_strict(id)
    }

    /// Prepare a clean CDS with the ISDA half-day adjustment on ACT/360
    /// default accrual. A contractual delay shifts default-contingent cash only.
    ///
    /// # Arguments
    ///
    /// - `cds` - Underlying defining the dated coupons, recovery and legal maturity.
    /// - `disc` - Payment-currency discount curve covering all payment dates.
    /// - `as_of` - Close immediately before the first day of protection.
    /// - `settlement` - Cash date for the clean upfront and accrued rebate, at or after `as_of`.
    pub fn new(
        cds: &CreditDefaultSwap,
        disc: &dyn Discounting,
        as_of: Date,
        settlement: Date,
    ) -> Result<Self> {
        let bias = if cds.premium_leg.day_count == finstack_quant_core::dates::DayCount::Act360 {
            0.5 / 360.0
        } else {
            0.0
        };
        Self::prepare(cds, disc, as_of, settlement, bias)
    }

    /// Accrued rebate per unit annual coupon through the valuation close.
    pub fn accrued(&self) -> f64 {
        self.accrued
    }

    /// Return (protection, clean risky annuity) per surviving notional in settlement units.
    ///
    /// # Arguments
    ///
    /// - `surv` - Hazard term structure with the same recovery as the underlying CDS.
    pub fn legs(&self, surv: &HazardCurve) -> Result<(f64, f64)> {
        let legs = self.value(surv)?;
        Ok((legs.protection, legs.annuity))
    }

    /// Return settlement protection and clean annuity under a fitted flat intensity.
    ///
    /// # Arguments
    ///
    /// - `spread` - Nonnegative conventional running spread in decimal units.
    pub fn at_spread(&self, spread: f64) -> Result<(f64, f64)> {
        let legs = self.fit(spread)?;
        Ok((legs.protection, legs.annuity))
    }

    pub(crate) fn dated(
        cds: &CreditDefaultSwap,
        disc: &dyn Discounting,
        expiry: Date,
        settlement: Date,
    ) -> Result<Self> {
        Self::prepare(cds, disc, expiry, settlement, 0.0)
    }

    fn prepare(
        cds: &CreditDefaultSwap,
        disc: &dyn Discounting,
        expiry: Date,
        settlement: Date,
        accrual_bias: f64,
    ) -> Result<Self> {
        let first_day = next(expiry)?;
        if settlement < expiry || cds.premium_leg.start > first_day || cds.premium_leg.end <= expiry
        {
            return Err(Error::Validation(
                "CDS needs contiguous coverage from step-in through maturity".into(),
            ));
        }

        if (cds.premium_leg.end - expiry).whole_days() > 100_000 {
            return Err(Error::Validation(
                "CDS coverage exceeds 100,000 civil days".into(),
            ));
        }
        let lag = cds.protection_leg.settlement_delay;
        let calendar = (lag > 0).then(|| Self::cash_calendar(cds)).transpose()?;
        let settlement_df = disc.df_between_dates(expiry, settlement)?;
        let mut days = Vec::with_capacity((cds.premium_leg.end - expiry).whole_days() as usize);
        let periods = coupon_periods(cds)?;
        let accrued = crate::cds::pricing::step_in_accrual(cds, first_day, &periods)?;
        let mut earned_annuity = 0.0;
        let mut premiums = NeumaierAccumulator::new();
        let mut max_df = 0.0_f64;
        let mut close = expiry;

        let mut is_non_increasing_df = true;
        let mut prev_spot_df: Option<(Date, f64, f64)> = None;
        for period in periods {
            // Standard intermediate periods end exclusively on their adjusted
            // dates. The last coupon includes unadjusted maturity, even if paid later.
            let end = if period.is_final {
                next(cds.premium_leg.end)?
            } else {
                period.accrual_end
            };
            let start = period.accrual_start;
            let accrual = |to| {
                cds.premium_leg
                    .day_count
                    .year_fraction(start, to, DayCountContext::default())
            };
            if end <= first_day {
                if crate::cds::cash_is_eligible(
                    period.payment_date,
                    expiry,
                    cds.include_valuation_date_cashflows,
                ) {
                    earned_annuity +=
                        accrual(end)? * disc.df_between_dates(expiry, period.payment_date)?;
                }
                continue;
            }
            if start > next(close)? || start >= end || next(period.payment_date)? < end {
                return Err(Error::Validation(
                    "Invalid delivered CDS coupon dates".into(),
                ));
            }
            let full = accrual(end)?;
            let mut day = next(close)?;
            let mut tau = accrual(day)?;
            let payment = full * disc.df_between_dates(expiry, period.payment_date)?;
            premiums.add(payment)?;
            while day < end {
                let tomorrow = next(day)?;
                let next_tau = accrual(tomorrow)?;
                let (dfs, log_df0, log_df_change) = if let Some(cal) = calendar {
                    let pay = day.add_business_days(i32::from(lag), cal)?;
                    let df = disc.df_between_dates(expiry, pay)?;
                    let log_df = df.ln();
                    if let Some((_, prev_df, _)) = prev_spot_df
                        && df > prev_df
                    {
                        is_non_increasing_df = false;
                    }
                    prev_spot_df = Some((pay, df, log_df));
                    ((df, df), log_df, 0.0)
                } else {
                    let (df_close, log_close) = match prev_spot_df {
                        Some((d, df, l)) if d == close => (df, l),
                        _ => {
                            let df = disc.df_between_dates(expiry, close)?;
                            (df, df.ln())
                        }
                    };
                    let df_day = disc.df_between_dates(expiry, day)?;
                    let log_day = df_day.ln();
                    if df_day > df_close {
                        is_non_increasing_df = false;
                    }
                    prev_spot_df = Some((day, df_day, log_day));
                    ((df_close, df_day), log_close, log_day - log_close)
                };
                if next_tau < tau {
                    return Err(Error::Validation("CDS accrual clock reversed".into()));
                }
                max_df = max_df.max(dfs.0).max(dfs.1);
                days.push(CoverageDay {
                    date: day,
                    // An explicit forward effective date gates protection only.
                    // Premium accrual and survival still run from step-in.
                    covered: cds
                        .protection_effective_date
                        .is_none_or(|start| close >= start),
                    discounts: dfs,
                    log_df0,
                    log_df_change,
                    // The bias applies only to default accrual, never to
                    // surviving coupons or the settlement-date rebate.
                    accruals: (tau + accrual_bias, next_tau + accrual_bias),
                    scheduled: if tomorrow == end { payment } else { 0.0 },
                });
                close = day;
                day = tomorrow;
                tau = next_tau;
            }
        }
        let no_default_annuity = premiums.get_total()? / settlement_df - accrued;
        let max_protection = (1.0 - cds.protection_leg.recovery_rate) * max_df / settlement_df;
        if close != cds.premium_leg.end
            || !no_default_annuity.is_finite()
            || no_default_annuity <= 0.0
            || !max_protection.is_finite()
            || max_protection <= 0.0
            || cds.protection_leg.recovery_rate < 0.0
        {
            return Err(Error::Validation(
                "Invalid delivered CDS schedule, annuity or recovery".into(),
            ));
        }
        Ok(Self {
            expiry,
            days,
            currency: cds.notional.currency(),
            recovery: cds.protection_leg.recovery_rate,
            settlement_df,
            earned_annuity,
            accrued,
            delayed: lag > 0,
            is_non_increasing_df,
            no_default_annuity,
            max_protection,
        })
    }

    pub(crate) fn spot_legs(&self, surv: &HazardCurve) -> Result<SpotLegs> {
        if self.expiry < surv.base_date() {
            return Err(Error::Validation(
                "Delivered CDS starts before hazard curve".into(),
            ));
        }
        validate_hazard_terms(self.currency, self.recovery, surv)?;
        let day_count = surv.day_count();
        let src_base = surv.source_base_date();
        let dc_ctx = surv.day_count_context();
        let base_time = day_count.year_fraction(src_base, surv.base_date(), dc_ctx)?;
        let mut time = day_count.year_fraction(src_base, self.expiry, dc_ctx)? - base_time;
        let mut defaults = DefaultLegs::default();
        let mut scheduled = NeumaierAccumulator::new();
        let mut knot_cursor = 0usize;
        for day in &self.days {
            let t = day_count.year_fraction(src_base, day.date, dc_ctx)? - base_time;
            defaults.add_day(
                surv,
                (time, t),
                (day.log_df0, day.log_df_change),
                day.accruals,
                day.covered,
                &mut knot_cursor,
            )?;
            if day.scheduled > 0.0 {
                let survival = (-defaults.hazard.get_total()?).exp();
                scheduled.add(day.scheduled * survival)?;
            }
            time = t;
        }
        let scheduled_annuity = scheduled.get_total()?;
        let full_annuity = scheduled_annuity + defaults.accrued.get_total()?;
        Ok(SpotLegs {
            protection: (1.0 - self.recovery) * defaults.mass.get_total()?,
            clean_annuity: full_annuity - self.accrued * self.settlement_df,
            full_annuity,
            scheduled_annuity,
            earned_annuity: self.earned_annuity,
        })
    }

    pub(crate) fn value(&self, surv: &HazardCurve) -> Result<Delivered> {
        let legs = self.spot_legs(surv)?;
        let protection = legs.protection / self.settlement_df;
        let annuity = legs.full_annuity / self.settlement_df - self.accrued;
        if !protection.is_finite() || !annuity.is_finite() || annuity <= 0.0 {
            return Err(Error::Validation(
                "Invalid delivered CDS clean annuity or protection".into(),
            ));
        }
        Ok(Delivered {
            protection,
            annuity,
        })
    }

    /// Fit a flat ACT/365F intensity to a decimal par spread, returning both
    /// the fitted delivered legs and the flat daily hazard rate.
    pub(crate) fn fit_with_hazard(&self, spread: f64) -> Result<(Delivered, f64)> {
        if !spread.is_finite() || spread < 0.0 {
            return Err(Error::Validation("Invalid CDS exercise spread".into()));
        }
        if spread == 0.0 {
            return Ok((
                Delivered {
                    protection: 0.0,
                    annuity: self.no_default_annuity,
                },
                0.0,
            ));
        }
        let seed = spread / (365.0 * (1.0 - self.recovery));
        let mut x = 0.0_f64;
        let mut fitted = None;
        for _ in 0..20 {
            let h = seed * x.exp();
            if !h.is_finite() || h <= 0.0 {
                break;
            }
            let (legs, dp_dh, da_dh) = self.flat_legs_with_deriv(h);
            let f = legs.protection / spread - legs.annuity;
            let df_dx = (dp_dh / spread - da_dh) * h;
            if !f.is_finite() {
                break;
            }
            let scale = legs.protection.abs() / spread + legs.annuity.abs() + self.accrued;
            let tol_check =
                1e-10 * (legs.protection / spread).abs() + 16.0 * f64::EPSILON * self.accrued;
            if f.abs() <= tol_check.min(1e-13 * scale.max(1.0)) {
                fitted = Some((legs, h));
                break;
            }
            if !df_dx.is_finite() || df_dx.abs() <= 1e-18 * scale.max(1.0) {
                break;
            }
            let step = (f / df_dx).clamp(-10.0, 10.0);
            let next_x = (x - step).clamp(-700.0, 700.0);
            if (next_x - x).abs() <= 1e-13 {
                let next_h = seed * next_x.exp();
                let cand = self.flat_legs(next_h);
                let cand_ann = cand.protection / spread;
                let cand_tol = 1e-10 * cand_ann + 16.0 * f64::EPSILON * self.accrued;
                if cand_ann.is_finite()
                    && cand_ann > 0.0
                    && cand.annuity.is_finite()
                    && (cand_ann - cand.annuity).abs() <= cand_tol
                {
                    fitted = Some((cand, next_h));
                }
                break;
            }
            x = next_x;
        }
        let (fitted, hazard) = match fitted {
            Some(pair) => pair,
            None => {
                let legs = |x: f64| self.flat_legs(seed * x.exp());
                let root = BrentSolver::new(1e-13, 100)?.solve(
                    |x| {
                        let trial = legs(x);
                        Ok(trial.protection / spread - trial.annuity)
                    },
                    0.0,
                    -700.0,
                    700.0,
                    0.05,
                    6,
                )?;
                let h = seed * root.exp();
                (legs(root), h)
            }
        };
        let annuity = fitted.protection / spread;
        let tolerance = 1e-10 * annuity + 16.0 * f64::EPSILON * self.accrued;
        if !annuity.is_finite()
            || annuity <= 0.0
            || !fitted.annuity.is_finite()
            || (annuity - fitted.annuity).abs() > tolerance
        {
            return Err(Error::Validation(format!(
                "Dated CDS failed to reprice exercise spread {spread}"
            )));
        }
        Ok((Delivered { annuity, ..fitted }, hazard))
    }

    /// Fit a flat ACT/365F intensity to a decimal par spread. A trial clean
    /// annuity can cross zero when the first default pays after the rebate.
    /// Solve in cash, without dividing by that trial annuity.
    pub(crate) fn fit(&self, spread: f64) -> Result<Delivered> {
        self.fit_with_hazard(spread).map(|(legs, _)| legs)
    }

    /// Evaluate flat-intensity legs and their exact derivatives with respect to
    /// daily hazard intensity `h` (per civil day).
    pub(crate) fn flat_legs_with_deriv(&self, hazard: f64) -> (Delivered, f64, f64) {
        let q = (-hazard).exp();
        let dq = -q;
        let mut mass = 0.0;
        let mut dmass = 0.0;
        let mut premium = 0.0;
        let mut dpremium = 0.0;
        if self.delayed {
            let default = -(-hazard).exp_m1();
            let ddefault = q;
            let m1 = moments(hazard).1;
            let dm1 = moments_deriv(hazard).1;
            let first = hazard * m1;
            let dfirst = m1 + hazard * dm1;
            for day in self.days.iter().rev() {
                let (a, b) = day.accruals;
                let df = day.discounts.0;
                dmass = dq * mass + q * dmass;
                mass = if day.covered { df } else { 0.0 } + q * mass;
                let p_inc = df * (a * default + (b - a) * first);
                let dp_inc = df * (a * ddefault + (b - a) * dfirst);
                dpremium = dp_inc + dq * (day.scheduled + premium) + q * dpremium;
                premium = p_inc + q * (day.scheduled + premium);
            }
            let prot_raw = mass * default;
            let dprot_raw = dmass * default + mass * ddefault;
            mass = prot_raw;
            dmass = dprot_raw;
        } else {
            for day in self.days.iter().rev() {
                let dz = day.log_df_change - hazard;
                let (m0, m1) = moments(dz.abs());
                let (dm0_abs, dm1_abs) = moments_deriv(dz.abs());
                let sign = if dz > 0.0 { -1.0 } else { 1.0 };
                let dm0 = dm0_abs * sign;
                let dm1 = dm1_abs * sign;
                let (a, b) = day.accruals;
                let (df, ddf, start, end) = if dz > 0.0 {
                    let df = day.discounts.1 * q;
                    (df, -df, b, a)
                } else {
                    (day.discounts.0, 0.0, a, b)
                };
                let weight = hazard * df;
                let dweight = df + hazard * ddf;
                let m_inc = if day.covered { weight * m0 } else { 0.0 };
                let dm_inc = if day.covered {
                    dweight * m0 + weight * dm0
                } else {
                    0.0
                };
                dmass = dm_inc + dq * mass + q * dmass;
                mass = m_inc + q * mass;
                let mom = start * m0 + (end - start) * m1;
                let dmom = start * dm0 + (end - start) * dm1;
                let p_inc = weight * mom;
                let dp_inc = dweight * mom + weight * dmom;
                dpremium = dp_inc + dq * (day.scheduled + premium) + q * dpremium;
                premium = p_inc + q * (day.scheduled + premium);
            }
        }
        let inv_settle = (1.0 - self.recovery) / self.settlement_df;
        let inv_ann = 1.0 / self.settlement_df;
        (
            Delivered {
                protection: mass * inv_settle,
                annuity: premium * inv_ann - self.accrued,
            },
            dmass * inv_settle,
            dpremium * inv_ann,
        )
    }

    fn flat_legs(&self, hazard: f64) -> Delivered {
        let q = (-hazard).exp();
        let mut mass = 0.0;
        let mut premium = 0.0;
        if self.delayed {
            let default = -(-hazard).exp_m1();
            let first = hazard * moments(hazard).1;
            for day in self.days.iter().rev() {
                let (a, b) = day.accruals;
                let df = day.discounts.0;
                mass = if day.covered { df } else { 0.0 } + q * mass;
                premium = df * (a * default + (b - a) * first) + q * (day.scheduled + premium);
            }
            mass *= default;
        } else {
            for day in self.days.iter().rev() {
                let (left, right) = day.discounts;
                let dz = day.log_df_change - hazard;
                let (m0, m1) = moments(dz.abs());
                let (a, b) = day.accruals;
                let (df, start, end) = if dz > 0.0 {
                    (right * q, b, a)
                } else {
                    (left, a, b)
                };
                let weight = hazard * df;
                mass = if day.covered { weight * m0 } else { 0.0 } + q * mass;
                premium =
                    weight * (start * m0 + (end - start) * m1) + q * (day.scheduled + premium);
            }
        }
        Delivered {
            protection: (1.0 - self.recovery) * mass / self.settlement_df,
            annuity: premium / self.settlement_df - self.accrued,
        }
    }
}
