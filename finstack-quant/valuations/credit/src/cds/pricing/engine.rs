//! CDS pricing kernel: premium and protection legs, protection-leg integration over the
//! ISDA Standard Model knot grid, NPV and the prepared CDS workspace.

use super::conventions::{
    date_from_hazard_time, haz_t, isda_standard_model_boundaries, settlement_date, sp_cond_to,
    validate_recovery_consistency,
};
use super::grid_cache::IsdaWindowCache;
use crate::cds::{CreditDefaultSwap, IsdaCdsSchedule};
use crate::constants::credit;
use finstack_quant_core::dates::{Date, DayCountContext, HolidayCalendar};
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::ZERO_TOLERANCE;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use rust_decimal::prelude::ToPrimitive;

#[derive(Clone, Copy)]
pub(super) struct AodInputs<'a> {
    pub(super) cds: &'a CreditDefaultSwap,
    pub(super) spread: f64,
    /// Date from which premium accrual is measured for the AoD integral.
    /// Premium accrues from the contractual coupon start, including when
    /// protection begins later. Protection effective dates do not alter the
    /// premium obligation represented by `premium_leg`. Clean presentation
    /// subtracts accrued separately; it never resets this cashflow origin.
    pub(super) accrual_start_date: Date,
    /// Lower bound of the default-time integration interval. Always
    /// `>= as_of` (defaults strictly before `as_of` are not integrated).
    pub(super) start_date: Date,
    pub(super) end_date: Date,
    pub(super) settlement_delay: u16,
    pub(super) calendar: Option<&'a dyn HolidayCalendar>,
    pub(super) as_of: Date,
    pub(super) disc: &'a dyn Discounting,
    pub(super) surv: &'a HazardCurve,
    pub(super) grid_cache: Option<&'a IsdaWindowCache>,
}

#[derive(Clone, Copy)]
pub(crate) struct CouponPeriod {
    pub(crate) accrual_start: Date,
    pub(crate) accrual_end: Date,
    pub(crate) payment_date: Date,
    pub(crate) is_final: bool,
}

#[inline]
pub(super) fn spread_decimal(cds: &CreditDefaultSwap) -> Result<f64> {
    let bp = cds.premium_leg.coupon_bp.to_f64().ok_or_else(|| {
        Error::Validation("premium.coupon_bp cannot be represented as f64".into())
    })?;
    Ok(bp / BASIS_POINTS_PER_UNIT)
}

#[inline]
pub(super) fn calendar_for(
    cds: &CreditDefaultSwap,
) -> Result<Option<&'static dyn HolidayCalendar>> {
    cds.premium_leg
        .calendar_id
        .as_deref()
        .map(finstack_quant_core::dates::calendar_by_id_strict)
        .transpose()
}

#[inline]
pub(super) fn act360_inclusive_year_fraction(start: Date, end: Date) -> f64 {
    let days = (end - start).whole_days() + 1;
    (days.max(0) as f64) / 360.0
}

pub(super) fn upfront_pv(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    as_of: Date,
) -> Result<f64> {
    match cds.upfront {
        Some((dt, amount))
            if crate::cds::cash_is_eligible(dt, as_of, cds.include_valuation_date_cashflows) =>
        {
            Ok(amount.amount() * disc.df_between_dates(as_of, dt)?)
        }
        _ => Ok(0.0),
    }
}

pub(super) fn clean_accrued_amount(
    cds: &CreditDefaultSwap,
    spread: f64,
    as_of: Date,
) -> Result<f64> {
    if cds.uses_clean_price() {
        let accrual_fraction = super::metrics::clean_quote_accrual_fraction(cds, as_of)?;
        Ok(cds.notional.amount() * spread * accrual_fraction)
    } else {
        Ok(0.0)
    }
}

pub(super) fn add_premium_period(
    total: &mut NeumaierAccumulator,
    inputs: AodInputs<'_>,
    accrual: f64,
    df: f64,
    include_aod: bool,
) -> Result<()> {
    let sp = sp_cond_to(inputs.surv, inputs.as_of, inputs.end_date)?;
    total.add(inputs.spread * accrual * sp * df)?;
    if include_aod {
        total.add(accrual_on_default_isda_standard_model_cond(inputs)?)?;
    }
    Ok(())
}

/// Calculate PV of protection leg using ISDA Standard Model integration (Money).
///
/// The protection leg represents the contingent payment made by the
/// protection seller upon a credit event. Its present value is:
///
/// ```text
/// PV_prot = (1 - R) × ∫ DF(t + delay) × (-dS(t)) dt
/// ```
///
/// where R is the recovery rate, DF is the discount factor, S is the
/// survival probability, and delay is the settlement delay in years.
pub(crate) fn pv_protection_leg(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
) -> Result<Money> {
    let pv = pv_protection_leg_raw(cds, disc, surv, as_of)?;
    Money::from_model_value(pv, cds.notional.currency())
}

/// Calculate PV of protection leg (raw f64)
///
/// Uses proper time-axis conventions:
/// - Times are computed using the hazard curve's day-count convention
/// - Survival probabilities are conditional on no default before `as_of`
/// - Discounting uses the discount curve (times mapped from hazard curve axis)
pub(crate) fn pv_protection_leg_raw(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
) -> Result<f64> {
    if let Some(legs) = super::metrics::spot_legs(cds, disc, surv, as_of)? {
        return Ok(legs.protection * cds.notional.amount());
    }
    pv_protection_leg_prepared(cds, disc, surv, as_of, calendar_for(cds)?, None)
}

fn pv_protection_leg_prepared(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
    calendar: Option<&dyn HolidayCalendar>,
    grid_cache: Option<&IsdaWindowCache>,
) -> Result<f64> {
    // Enforce that the trade-spec recovery agrees with the recovery used to
    // bootstrap the hazard curve. The ISDA Standard Model requires the same R
    // in both legs; mismatched recoveries silently mis-scale (1 − R).
    validate_recovery_consistency(cds.protection_leg.recovery_rate, surv)?;

    let protection_start = cds
        .valuation_convention
        .protection_leg_start(as_of, cds.protection_start());
    let protection_end = cds.premium_leg.end;

    if protection_end <= as_of || protection_start >= protection_end {
        return Ok(0.0);
    }

    let t_asof = haz_t(surv, as_of)?;
    let t_start = haz_t(surv, protection_start)?;
    let t_end = haz_t(surv, protection_end)?;
    let recovery = cds.protection_leg.recovery_rate;
    let sp_asof = surv.sp(t_asof)?;

    let grid = IsdaGrid {
        t_start,
        t_end,
        settlement_delay: cds.protection_leg.settlement_delay,
        calendar,
        sp_asof,
        as_of,
        disc,
        surv,
        grid_cache,
    };
    let protection_pv = protection_leg_isda_standard_model_cond(&grid, recovery)?;

    Ok(protection_pv * cds.notional.amount())
}

/// Calculate PV of premium leg with accrual-on-default (Money).
pub(crate) fn pv_premium_leg(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
) -> Result<Money> {
    let pv = pv_premium_leg_raw(cds, disc, surv, as_of)?;
    Money::from_model_value(pv, cds.notional.currency())
}

/// Calculate PV of premium leg with accrual-on-default (raw f64).
///
/// Uses proper time-axis conventions:
/// - Discounting: relative DF from `as_of` using discount curve's day-count
/// - Survival: conditional survival given no default before `as_of` using hazard curve's day-count
/// - Accrual: instrument's premium leg day-count convention (Act/360 for NA, etc.)
/// - Accrual-on-default: analytical piecewise-constant integration over hazard/disc knots
pub(crate) fn pv_premium_leg_raw(
    cds: &CreditDefaultSwap,
    disc: &dyn Discounting,
    surv: &HazardCurve,
    as_of: Date,
) -> Result<f64> {
    let spread = spread_decimal(cds)?;
    Ok(cds.notional.amount()
        * super::metrics::premium_leg_annuity(cds, disc, surv, as_of, spread, true)?)
}

// ─── Accrual-on-default integration ───────────────────────────────────

/// ISDA Standard Model AoD: analytical integration over piecewise-constant
/// hazard and interest rate intervals (knot-aligned), using conditional
/// survival and relative discount factors from `as_of`.
pub(super) fn accrual_on_default_isda_standard_model_cond(inp: AodInputs<'_>) -> Result<f64> {
    if inp.end_date <= inp.start_date {
        return Ok(0.0);
    }
    // `accrual_start_date` may pre-date the hazard curve base for the
    // in-progress coupon period of an ISDA-dirty CDS valued mid-period.
    // Compute a signed year fraction so the accrual origin extends back
    // across the base date instead of clamping to zero.
    let t_accrual_start = if inp.accrual_start_date < inp.surv.base_date() {
        -inp.surv.day_count().year_fraction(
            inp.accrual_start_date,
            inp.surv.base_date(),
            finstack_quant_core::dates::DayCountContext::default(),
        )?
    } else {
        haz_t(inp.surv, inp.accrual_start_date)?
    };
    let t_start = haz_t(inp.surv, inp.start_date)?;
    let t_end = haz_t(inp.surv, inp.end_date)?;
    let t_asof = haz_t(inp.surv, inp.as_of)?;
    let sp_asof = inp.surv.sp(t_asof)?;
    if sp_asof <= credit::SURVIVAL_PROBABILITY_FLOOR {
        return Ok(0.0);
    }

    // QuantLib parity: with `Actual360(true)` the within-period
    // accrual fraction is inclusive of the upper boundary.
    let tau_remaining = if inp.cds.valuation_convention.act360_includes_last_day()
        && inp.cds.premium_leg.day_count == finstack_quant_core::dates::DayCount::Act360
        && inp.end_date > inp.accrual_start_date
    {
        act360_inclusive_year_fraction(inp.accrual_start_date, inp.end_date)
    } else {
        inp.cds.premium_leg.day_count.year_fraction(
            inp.accrual_start_date,
            inp.end_date,
            DayCountContext::default(),
        )?
    };
    let accrual_period_length_haz = t_end - t_accrual_start;
    if accrual_period_length_haz <= 0.0 || tau_remaining <= 0.0 {
        return Ok(0.0);
    }
    // Linear scale from hazard-time position to instrument-day-count accrual.
    let tau_per_haz = tau_remaining / accrual_period_length_haz;

    // Accrued fraction at interval start, expressed in instrument-DC units.
    let mut bias_days = 0.0;
    if inp.cds.premium_leg.day_count == finstack_quant_core::dates::DayCount::Act360 {
        if inp.cds.valuation_convention.act360_includes_last_day() {
            bias_days += 0.5;
        }
        if inp.cds.valuation_convention.aod_half_day_bias() {
            bias_days += 0.5;
        }
    }
    let accrual_bias = bias_days / 360.0;

    let grid = IsdaGrid {
        t_start,
        t_end,
        settlement_delay: inp.settlement_delay,
        calendar: inp.calendar,
        sp_asof,
        as_of: inp.as_of,
        disc: inp.disc,
        surv: inp.surv,
        grid_cache: inp.grid_cache,
    };
    let mut accrual_pv = NeumaierAccumulator::new();
    let mut accum_err = None;
    grid.for_each_window(|w| {
        if accum_err.is_some() {
            return;
        }
        let tau_at_t1 = (w.t1 - t_accrual_start) * tau_per_haz + accrual_bias;

        // Analytical integration for
        //   ∫ spread * (τ_at_t1 + (t - t1) * tau_per_haz) * λ * S(t1) * D(t1)
        //     * exp(-(λ + r)(t - t1)) dt
        let k = w.hazard_rate + w.interest_rate;
        let contribution = if k.abs() > ZERO_TOLERANCE {
            let exp_term = w.exp_term;
            let i0 = (1.0 - exp_term) / k;
            let i1 = (1.0 - exp_term * (1.0 + k * w.dt)) / (k * k);
            inp.spread * w.df1 * w.sp1 * w.hazard_rate * (tau_at_t1 * i0 + tau_per_haz * i1)
        } else {
            let t_mid = (w.t1 + w.t2) * 0.5;
            let position = ((t_mid - t_accrual_start) / accrual_period_length_haz).clamp(0.0, 1.0);
            let accrued_tau = tau_remaining * position + accrual_bias;
            inp.spread * accrued_tau * (w.sp1 - w.sp2) * w.df1
        };
        if let Err(err) = accrual_pv.add(contribution) {
            accum_err = Some(err);
        }
    })?;
    if let Some(err) = accum_err {
        return Err(err);
    }
    accrual_pv.get_total()
}

/// Immutable CDS contract and discount snapshot for repeated hazard-curve pricing.
///
/// Coupon dates, accruals, and payment discount factors do not change when
/// only the hazard curve is shocked. Protection and accrual-on-default still
/// re-integrate against the bumped survival curve. Discount windows are cached
/// for the last hazard knot topology; changing bases, day count or knot times
/// replaces that cache. Storage is bounded by this contract’s integration windows.
pub struct PreparedCds {
    cds: CreditDefaultSwap,
    spread: f64,
    upfront_pv: f64,
    schedule: PreparedSchedule,
}

enum PreparedSchedule {
    Spot(IsdaCdsSchedule),
    Grid(Box<PreparedGrid>),
}

struct PreparedGrid {
    disc: std::sync::Arc<dyn Discounting>,
    calendar: Option<&'static dyn HolidayCalendar>,
    as_of: Date,
    periods: std::sync::Arc<Vec<(CouponPeriod, f64, f64)>>,
    disc_knot_dates: std::sync::Arc<Vec<Date>>,
    clean_accrued: f64,
    grids: IsdaWindowCache,
}

impl PreparedCds {
    /// Build the cache from the live discount curve and CDS schedule.
    ///
    /// # Arguments
    ///
    /// * `cds` - Valid CDS contract cloned into the workspace, including notional
    ///   currency, premium coupon in basis points, upfront cash, recovery,
    ///   settlement/calendar rules and clean/dirty valuation convention.
    /// * `market` - Supplies the discount curve named by the premium leg. Its
    ///   immutable Arc snapshot is retained; subsequent market changes do not
    ///   affect this workspace. No hazard curve is required at preparation.
    /// * `as_of` - Valuation date used to drop expired coupons and upfronts,
    ///   condition survival, calculate accrued premium and rebase discounting.
    ///
    /// # Errors
    /// Returns validation, missing-market-data or date/schedule errors for an
    /// invalid contract, unavailable discount curve or invalid discount/accrual
    /// inputs. Hazard/recovery compatibility is checked by [`Self::price`].
    pub fn new(
        cds: &CreditDefaultSwap,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
    ) -> Result<Self> {
        cds.validate()?;
        let disc = market.get_discounting(&cds.premium_leg.discount_curve_id)?;
        let spread = spread_decimal(cds)?;
        let upfront_pv = upfront_pv(cds, disc.as_ref(), as_of)?;
        let schedule = if let Some(spot) = IsdaCdsSchedule::spot(cds, disc.as_ref(), as_of)? {
            PreparedSchedule::Spot(spot)
        } else {
            let schedule_data = super::grid_cache::build_schedule_data(cds, &disc, as_of)?;
            let clean_accrued = if cds.uses_clean_price() {
                cds.notional.amount() * spread * schedule_data.clean_accrual_fraction
            } else {
                0.0
            };
            PreparedSchedule::Grid(Box::new(PreparedGrid {
                disc,
                calendar: calendar_for(cds)?,
                as_of,
                periods: std::sync::Arc::clone(&schedule_data.periods),
                disc_knot_dates: std::sync::Arc::clone(&schedule_data.disc_knot_dates),
                clean_accrued,
                grids: IsdaWindowCache::default(),
            }))
        };
        Ok(Self {
            cds: cds.clone(),
            spread,
            upfront_pv,
            schedule,
        })
    }

    /// Reprice after a hazard bump, reusing cached discount/premium structure.
    ///
    /// # Arguments
    ///
    /// * `surv` - Trial hazard curve, with decimal annual hazard rates and its
    ///   own base date/day-count clock. Its recovery must match the CDS; its ID
    ///   need not match the contract's original credit curve ID. Protection,
    ///   premium survival and accrual-on-default use this curve. Discounting
    ///   remains fixed at the snapshot captured by [`Self::new`].
    ///
    /// # Returns
    /// Unrounded signed present value in the CDS notional currency, including
    /// dated upfront and the contract's clean/dirty accrued treatment.
    ///
    /// # Errors
    /// Returns recovery-validation, survival, discounting or integration/date
    /// errors from the shared CDS pricing kernel.
    pub fn price(&self, surv: &HazardCurve) -> Result<f64> {
        let grid = match &self.schedule {
            PreparedSchedule::Spot(schedule) => {
                return Ok(schedule
                    .spot_legs(surv)?
                    .npv(&self.cds, self.spread, self.upfront_pv));
            }
            PreparedSchedule::Grid(grid) => grid,
        };
        validate_recovery_consistency(self.cds.protection_leg.recovery_rate, surv)?;
        let (topo, cached_checkpoints) = grid.grids.get_topology_and_prefix(
            super::grid_cache::TopologySpec {
                cds: &self.cds,
                disc: &grid.disc,
                disc_knot_dates: &grid.disc_knot_dates,
                calendar: grid.calendar,
                as_of: grid.as_of,
                periods: &grid.periods,
            },
            surv,
        )?;
        let sp_asof = if topo.t_asof == 0.0 {
            1.0
        } else {
            surv.sp(topo.t_asof)?
        };
        let mut exp_cache = [(u64::MAX, 1.0_f64); 32];
        let plain = try_plain_hazard(surv, topo.max_t)?;

        let rates = surv.hazard_rates();
        let knots = surv.knots();
        let sp_asof_bits = sp_asof.to_bits();
        let active_prefix = if plain.is_some() && surv.len() >= 2 {
            cached_checkpoints.as_deref().and_then(|ckpts| {
                ckpts.iter().rev().find(|p| {
                    let m = p.prefix_rates.as_slice().len();
                    m < surv.len()
                        && p.sp_asof_bits == sp_asof_bits
                        && p.prefix_rates
                            .as_slice()
                            .iter()
                            .zip(&rates[..m])
                            .all(|(&a, &b)| a == b.to_bits())
                })
            })
        } else {
            None
        };

        let m_start = active_prefix.map_or(0, |p| p.prefix_rates.as_slice().len());
        let record_from_m = if plain.is_some()
            && surv.len() >= 2
            && m_start < surv.len() - 1
            && sp_asof > credit::SURVIVAL_PROBABILITY_FLOOR
        {
            Some(m_start)
        } else {
            None
        };
        let num_ckpts = surv.len().saturating_sub(1);
        let mut prot_ckpts: Vec<(usize, NeumaierAccumulator, f64)> = if record_from_m.is_some() {
            vec![(0, NeumaierAccumulator::new(), 1.0); num_ckpts]
        } else {
            Vec::new()
        };
        let mut prem_ckpts: Vec<(usize, NeumaierAccumulator)> = if record_from_m.is_some() {
            vec![(0, NeumaierAccumulator::new()); num_ckpts]
        } else {
            Vec::new()
        };

        let protection_pv = if let Some(prot_wins) = topo.prot_windows_ok.as_deref()
            && let Some(p) = plain.as_ref()
        {
            if sp_asof <= credit::SURVIVAL_PROBABILITY_FLOOR || prot_wins.is_empty() {
                0.0
            } else {
                let lgd = 1.0 - self.cds.protection_leg.recovery_rate;
                let (start_idx, mut integral, mut sp1) = match active_prefix {
                    Some(pref) => (
                        pref.prot_window_start,
                        pref.prot_integral,
                        pref.prot_sp_start,
                    ),
                    None => (
                        0,
                        NeumaierAccumulator::new(),
                        p.sp_cond(prot_wins[0].t1, sp_asof)?,
                    ),
                };
                let mut k_prot = record_from_m.unwrap_or(num_ckpts);
                if start_idx < prot_wins.len() {
                    let mut seg = p.knots.partition_point(|&k| k <= prot_wins[start_idx].t1);
                    for (rel_idx, w) in prot_wins[start_idx..].iter().enumerate() {
                        let idx = start_idx + rel_idx;
                        while k_prot < num_ckpts && w.t2 > knots[k_prot] {
                            prot_ckpts[k_prot] = (idx, integral, sp1);
                            k_prot += 1;
                        }
                        let dt = w.dt;
                        if dt <= ZERO_TOLERANCE {
                            sp1 = p.sp_cond(w.t2, sp_asof)?;
                            continue;
                        }
                        let h = if let Some(lam) = p.segment_rate(&mut seg, w.t1, w.t2) {
                            lam * dt
                        } else {
                            surv.integrated_hazard(w.t1, w.t2)?
                        };
                        if h == 0.0 || sp1 <= 0.0 {
                            continue;
                        }
                        let h_bits = h.to_bits();
                        let slot = ((h_bits ^ (h_bits >> 32)) as usize) & 31;
                        let exp_neg_h = if exp_cache[slot].0 == h_bits {
                            exp_cache[slot].1
                        } else {
                            let v = (-h).exp();
                            exp_cache[slot] = (h_bits, v);
                            v
                        };
                        let sp2 = sp1 * exp_neg_h;
                        if sp1 > sp2 {
                            let hazard_rate = h / dt;
                            let lambda_plus_r = hazard_rate + w.interest_rate;
                            if lambda_plus_r.abs() > ZERO_TOLERANCE {
                                let exp_term = if w.has_pos_dfs {
                                    exp_neg_h * w.df_ratio
                                } else {
                                    exp_neg_h
                                };
                                integral.add(
                                    w.df1 * sp1 * (hazard_rate / lambda_plus_r) * (1.0 - exp_term),
                                )?;
                            } else {
                                integral.add(w.df1 * sp1 * hazard_rate * dt)?;
                            }
                        }
                        sp1 = sp2;
                    }
                }
                while k_prot < num_ckpts {
                    prot_ckpts[k_prot] = (prot_wins.len(), integral, sp1);
                    k_prot += 1;
                }
                integral.get_total()? * lgd * self.cds.notional.amount()
            }
        } else if let Some(prot_grid) = &topo.prot_grid {
            if sp_asof <= credit::SURVIVAL_PROBABILITY_FLOOR {
                0.0
            } else {
                let lgd = 1.0 - self.cds.protection_leg.recovery_rate;
                let (start_idx, mut integral, init_sp) = match active_prefix {
                    Some(p) => (p.prot_window_start, p.prot_integral, Some(p.prot_sp_start)),
                    None => (0, NeumaierAccumulator::new(), None),
                };
                let mut k_prot = record_from_m.unwrap_or(num_ckpts);
                let mut last_sp_next = init_sp.unwrap_or(1.0);
                let mut accum_err = None;
                for_each_grid_window_range(
                    WindowEvalCtx {
                        boundaries: &prot_grid.boundaries,
                        discounts: Some(&prot_grid.discounts),
                        surv,
                        plain: plain.as_ref(),
                        sp_asof,
                        start_idx,
                        init_sp,
                        exp_cache: &mut exp_cache,
                    },
                    |idx, w, sp_next| {
                        if accum_err.is_some() {
                            return;
                        }
                        while k_prot < num_ckpts && w.t2 > knots[k_prot] {
                            prot_ckpts[k_prot] = (idx, integral, w.sp1);
                            k_prot += 1;
                        }
                        let lambda_plus_r = w.hazard_rate + w.interest_rate;
                        let term = if lambda_plus_r.abs() > ZERO_TOLERANCE {
                            w.df1 * w.sp1 * (w.hazard_rate / lambda_plus_r) * (1.0 - w.exp_term)
                        } else {
                            w.df1 * w.sp1 * w.hazard_rate * w.dt
                        };
                        if let Err(err) = integral.add(term) {
                            accum_err = Some(err);
                            return;
                        }
                        last_sp_next = sp_next;
                    },
                )?;
                if let Some(err) = accum_err {
                    return Err(err);
                }
                while k_prot < num_ckpts {
                    prot_ckpts[k_prot] = (
                        prot_grid.boundaries.len().saturating_sub(1),
                        integral,
                        last_sp_next,
                    );
                    k_prot += 1;
                }
                integral.get_total()? * lgd * self.cds.notional.amount()
            }
        } else {
            0.0
        };

        let mut sp_asof_date: Option<f64> = None;
        let (start_period_idx, mut premium_pv) = match active_prefix {
            Some(p) => (p.period_start, p.premium_pv),
            None => (0, NeumaierAccumulator::new()),
        };
        let mut k_prem = record_from_m.unwrap_or(num_ckpts);

        if let Some(p) = plain.as_ref()
            && topo.all_aod_ok
            && topo.t_asof == 0.0
            && sp_asof > credit::SURVIVAL_PROBABILITY_FLOOR
        {
            let mut end_seg = 0_usize;
            let mut aod_sp_seg = 0_usize;
            let mut aod_rate_seg = 0_usize;
            let flat_wins = topo.flat_aod_windows.as_slice();
            for (idx, fp) in topo.flat_periods.iter().enumerate().skip(start_period_idx) {
                while k_prem < num_ckpts
                    && !if fp.has_aod {
                        fp.end_t <= knots[k_prem]
                    } else {
                        fp.settled_or_before_asof
                    }
                {
                    prem_ckpts[k_prem] = (idx, premium_pv);
                    k_prem += 1;
                }
                let sp = if fp.settled_or_before_asof {
                    1.0
                } else if let Some(sp) = p.cond_surv_from_zero_seq(&mut end_seg, fp.end_t)? {
                    sp
                } else {
                    let asof_sp = match sp_asof_date {
                        Some(v) => v,
                        None => {
                            let v = surv.sp_on_date(grid.as_of)?;
                            sp_asof_date = Some(v);
                            v
                        }
                    };
                    super::conventions::sp_cond_to_with_asof(
                        surv,
                        grid.as_of,
                        grid.periods[idx].0.accrual_end,
                        asof_sp,
                    )?
                };
                if fp.has_aod {
                    let wins = &flat_wins[fp.aod_win_start as usize..fp.aod_win_end as usize];
                    let mut accrual_pv = NeumaierAccumulator::new();
                    if !wins.is_empty() {
                        let mut sp1 = p.sp_cond_one_seq(&mut aod_sp_seg, wins[0].t1)?;
                        for w in wins {
                            let dt = w.dt;
                            if dt <= ZERO_TOLERANCE {
                                sp1 = p.sp_cond_one_seq(&mut aod_sp_seg, w.t2)?;
                                continue;
                            }
                            if aod_rate_seg > 0 && w.t1 < p.knots[aod_rate_seg - 1] {
                                aod_rate_seg = 0;
                            }
                            let h = if let Some(lam) = p.segment_rate(&mut aod_rate_seg, w.t1, w.t2)
                            {
                                lam * dt
                            } else {
                                surv.integrated_hazard(w.t1, w.t2)?
                            };
                            if h == 0.0 || sp1 <= 0.0 {
                                continue;
                            }
                            let h_bits = h.to_bits();
                            let slot = ((h_bits ^ (h_bits >> 32)) as usize) & 31;
                            let exp_neg_h = if exp_cache[slot].0 == h_bits {
                                exp_cache[slot].1
                            } else {
                                let v = (-h).exp();
                                exp_cache[slot] = (h_bits, v);
                                v
                            };
                            let sp2 = sp1 * exp_neg_h;
                            if sp1 > sp2 {
                                let hazard_rate = h / dt;
                                let tau_at_t1 =
                                    (w.t1 - fp.t_accrual_start) * fp.tau_per_haz + fp.accrual_bias;
                                let k = hazard_rate + w.interest_rate;
                                let contribution = if k.abs() > ZERO_TOLERANCE {
                                    let exp_term = if w.has_pos_dfs {
                                        exp_neg_h * w.df_ratio
                                    } else {
                                        exp_neg_h
                                    };
                                    let i0 = (1.0 - exp_term) / k;
                                    let i1 = (1.0 - exp_term * (1.0 + k * dt)) / (k * k);
                                    self.spread
                                        * w.df1
                                        * sp1
                                        * hazard_rate
                                        * (tau_at_t1 * i0 + fp.tau_per_haz * i1)
                                } else {
                                    let t_mid = (w.t1 + w.t2) * 0.5;
                                    let position = ((t_mid - fp.t_accrual_start)
                                        / fp.accrual_period_length_haz)
                                        .clamp(0.0, 1.0);
                                    let accrued_tau = fp.tau_remaining * position + fp.accrual_bias;
                                    self.spread * accrued_tau * (sp1 - sp2) * w.df1
                                };
                                accrual_pv.add(contribution)?;
                            }
                            sp1 = sp2;
                        }
                    }
                    premium_pv.add(self.spread * fp.accrual * sp * fp.df)?;
                    premium_pv.add(accrual_pv.get_total()?)?;
                } else {
                    premium_pv.add(self.spread * fp.accrual * sp * fp.df)?;
                }
            }
            while k_prem < num_ckpts {
                prem_ckpts[k_prem] = (grid.periods.len(), premium_pv);
                k_prem += 1;
            }
        } else {
            for (idx, &(period, accrual, df)) in
                grid.periods.iter().enumerate().skip(start_period_idx)
            {
                while k_prem < num_ckpts
                    && !topo.period_aod[idx]
                        .as_ref()
                        .map_or(period.accrual_end <= grid.as_of, |a| {
                            a.t_end <= knots[k_prem]
                        })
                {
                    prem_ckpts[k_prem] = (idx, premium_pv);
                    k_prem += 1;
                }
                if sp_asof > credit::SURVIVAL_PROBABILITY_FLOOR
                    && let Some(aod) = &topo.period_aod[idx]
                {
                    let sp = if period.accrual_end <= grid.as_of {
                        1.0
                    } else if let Some(p) = plain.as_ref()
                        && let Some(sp) =
                            p.cond_surv_from_asof(topo.t_asof, topo.period_end_t[idx])?
                    {
                        sp
                    } else {
                        let asof_sp = match sp_asof_date {
                            Some(v) => v,
                            None => {
                                let v = surv.sp_on_date(grid.as_of)?;
                                sp_asof_date = Some(v);
                                v
                            }
                        };
                        super::conventions::sp_cond_to_with_asof(
                            surv,
                            grid.as_of,
                            period.accrual_end,
                            asof_sp,
                        )?
                    };
                    let mut accrual_pv = NeumaierAccumulator::new();
                    let mut accum_err = None;
                    for_each_grid_window_range(
                        WindowEvalCtx {
                            boundaries: &aod.grid.boundaries,
                            discounts: Some(&aod.grid.discounts),
                            surv,
                            plain: plain.as_ref(),
                            sp_asof,
                            start_idx: 0,
                            init_sp: None,
                            exp_cache: &mut exp_cache,
                        },
                        |_idx, w, _sp_next| {
                            if accum_err.is_some() {
                                return;
                            }
                            let tau_at_t1 =
                                (w.t1 - aod.t_accrual_start) * aod.tau_per_haz + aod.accrual_bias;
                            let k = w.hazard_rate + w.interest_rate;
                            let contribution = if k.abs() > ZERO_TOLERANCE {
                                let exp_term = w.exp_term;
                                let i0 = (1.0 - exp_term) / k;
                                let i1 = (1.0 - exp_term * (1.0 + k * w.dt)) / (k * k);
                                self.spread
                                    * w.df1
                                    * w.sp1
                                    * w.hazard_rate
                                    * (tau_at_t1 * i0 + aod.tau_per_haz * i1)
                            } else {
                                let t_mid = (w.t1 + w.t2) * 0.5;
                                let position = ((t_mid - aod.t_accrual_start)
                                    / aod.accrual_period_length_haz)
                                    .clamp(0.0, 1.0);
                                let accrued_tau = aod.tau_remaining * position + aod.accrual_bias;
                                self.spread * accrued_tau * (w.sp1 - w.sp2) * w.df1
                            };
                            if let Err(err) = accrual_pv.add(contribution) {
                                accum_err = Some(err);
                            }
                        },
                    )?;
                    if let Some(err) = accum_err {
                        return Err(err);
                    }
                    premium_pv.add(self.spread * accrual * sp * df)?;
                    premium_pv.add(accrual_pv.get_total()?)?;
                } else {
                    let sp = if period.accrual_end <= grid.as_of {
                        1.0
                    } else if sp_asof <= credit::SURVIVAL_PROBABILITY_FLOOR {
                        0.0
                    } else if let Some(p) = plain.as_ref()
                        && let Some(sp) =
                            p.cond_surv_from_asof(topo.t_asof, topo.period_end_t[idx])?
                    {
                        sp
                    } else {
                        let asof_sp = match sp_asof_date {
                            Some(v) => v,
                            None => {
                                let v = surv.sp_on_date(grid.as_of)?;
                                sp_asof_date = Some(v);
                                v
                            }
                        };
                        super::conventions::sp_cond_to_with_asof(
                            surv,
                            grid.as_of,
                            period.accrual_end,
                            asof_sp,
                        )?
                    };
                    premium_pv.add(self.spread * accrual * sp * df)?;
                }
            }
            while k_prem < num_ckpts {
                prem_ckpts[k_prem] = (grid.periods.len(), premium_pv);
                k_prem += 1;
            }
        }

        if let Some(from_m) = record_from_m {
            let mut next_ckpts = Vec::with_capacity(num_ckpts);
            if let Some(prev) = cached_checkpoints.as_deref() {
                for p in prev.iter().take(from_m) {
                    next_ckpts.push(super::grid_cache::CachedPrefixEval {
                        prefix_rates: p.prefix_rates.clone(),
                        sp_asof_bits: p.sp_asof_bits,
                        prot_window_start: p.prot_window_start,
                        prot_integral: p.prot_integral,
                        prot_sp_start: p.prot_sp_start,
                        period_start: p.period_start,
                        premium_pv: p.premium_pv,
                    });
                }
            }
            for k in from_m..num_ckpts {
                let m = k + 1;
                let (prot_window_start, prot_integral, prot_sp_start) = prot_ckpts[k];
                let (period_start, prem_pv) = prem_ckpts[k];
                next_ckpts.push(super::grid_cache::CachedPrefixEval {
                    prefix_rates: super::grid_cache::SmallU64List::from_iter(
                        rates[..m].iter().map(|r| r.to_bits()),
                    ),
                    sp_asof_bits,
                    prot_window_start,
                    prot_integral,
                    prot_sp_start,
                    period_start,
                    premium_pv: prem_pv,
                });
            }
            grid.grids
                .set_prefix_checkpoints(surv, std::sync::Arc::new(next_ckpts));
        }

        let premium_pv = premium_pv.get_total()? * self.cds.notional.amount();

        Ok(signed_npv(
            &self.cds,
            protection_pv,
            premium_pv,
            self.upfront_pv,
            grid.clean_accrued,
        ))
    }
}

pub(super) fn signed_npv(
    cds: &CreditDefaultSwap,
    protection_pv: f64,
    premium_pv: f64,
    upfront_pv: f64,
    clean_accrued: f64,
) -> f64 {
    use finstack_quant_valuations_core::instruments::PayReceive;
    let mut value = match cds.side {
        PayReceive::Pay => protection_pv - premium_pv - upfront_pv,
        PayReceive::Receive => premium_pv - protection_pv + upfront_pv,
    };
    if cds.uses_clean_price() {
        value = match cds.side {
            PayReceive::Pay => value + clean_accrued,
            PayReceive::Receive => value - clean_accrued,
        };
    }
    value
}

// Protection-leg and accrual-on-default integration over the ISDA Standard
// Model knot grid.

/// Per-integral constants of the ISDA Standard Model knot grid shared by the
/// protection-leg and accrual-on-default integrators.
#[derive(Clone, Copy)]
pub(super) struct IsdaGrid<'a> {
    /// Hazard-curve time (years) of the integration window start.
    pub(super) t_start: f64,
    /// Hazard-curve time (years) of the integration window end.
    pub(super) t_end: f64,
    /// Settlement delay in business days applied to the default date.
    pub(super) settlement_delay: u16,
    /// Optional business-day calendar for the settlement-date shift.
    pub(super) calendar: Option<&'a dyn HolidayCalendar>,
    /// Survival probability at `as_of` used to condition later hazard times.
    pub(super) sp_asof: f64,
    /// Pricing valuation date (discount factors are relative to it).
    pub(super) as_of: Date,
    /// Discount curve valuing the default-settlement cashflows.
    pub(super) disc: &'a dyn Discounting,
    /// Hazard / survival curve producing default densities.
    pub(super) surv: &'a HazardCurve,
    pub(super) grid_cache: Option<&'a IsdaWindowCache>,
}

/// One grid window with piecewise-constant hazard and interest rates.
#[derive(Clone, Copy)]
pub(super) struct IsdaWindow {
    /// Window start (hazard-curve years).
    pub(super) t1: f64,
    /// Window end (hazard-curve years).
    pub(super) t2: f64,
    /// Window length `t2 - t1`.
    pub(super) dt: f64,
    /// Conditional survival at `t1`.
    pub(super) sp1: f64,
    /// Conditional survival at `t2`.
    pub(super) sp2: f64,
    /// Piecewise-constant hazard rate `λ` over the window.
    pub(super) hazard_rate: f64,
    /// Relative discount factor from `as_of` to the settlement of a default at `t1`.
    pub(super) df1: f64,
    /// Piecewise-constant interest rate `r` over the window (may be negative).
    pub(super) interest_rate: f64,
    /// Precomputed `exp(-(λ + r) * dt)`.
    pub(super) exp_term: f64,
}

#[derive(Clone, Copy)]
pub(super) struct DiscountWindow {
    pub(super) df1: f64,
    pub(super) interest_rate: f64,
    pub(super) df_ratio: f64,
    pub(super) has_pos_dfs: bool,
}

impl IsdaGrid<'_> {
    pub(super) fn discount_window(&self, t1: f64, t2: f64, dt: f64) -> Result<DiscountWindow> {
        // Relative DF anchored at as_of, via settled default date per knot.
        let settle1 = settlement_date(
            date_from_hazard_time(self.surv, t1)?,
            self.settlement_delay,
            self.calendar,
        )?;
        let settle2 = settlement_date(
            date_from_hazard_time(self.surv, t2)?,
            self.settlement_delay,
            self.calendar,
        )?;
        let df1 = self.disc.df_between_dates(self.as_of, settle1)?;
        let df2 = self.disc.df_between_dates(self.as_of, settle2)?;

        // Piecewise-constant interest rate (may be negative if df2 > df1).
        let (interest_rate, df_ratio, has_pos_dfs) = if df1 > 0.0 && df2 > 0.0 {
            let ratio = df2 / df1;
            (-ratio.ln() / dt, ratio, true)
        } else {
            (0.0, 1.0, false)
        };

        Ok(DiscountWindow {
            df1,
            interest_rate,
            df_ratio,
            has_pos_dfs,
        })
    }

    /// Visit every window of the knot grid that carries default probability
    /// (`sp1 > sp2` and `sp1 > 0`).
    pub(super) fn for_each_window(&self, mut visit: impl FnMut(IsdaWindow)) -> Result<()> {
        let prepared = self.grid_cache.map(|cache| cache.get(self)).transpose()?;
        let owned;
        let (boundaries, discounts) = if let Some(grid) = &prepared {
            (grid.boundaries.as_slice(), Some(&grid.discounts))
        } else {
            owned = isda_standard_model_boundaries(self.t_start, self.t_end, self.surv, self.disc)?;
            (owned.as_slice(), None)
        };
        if let Some(discounts) = discounts {
            let plain = boundaries
                .last()
                .copied()
                .and_then(|max_t| try_plain_hazard(self.surv, max_t).ok().flatten());
            let mut exp_cache = [(u64::MAX, 1.0_f64); 32];
            return for_each_grid_window_range(
                WindowEvalCtx {
                    boundaries,
                    discounts: Some(discounts),
                    surv: self.surv,
                    plain: plain.as_ref(),
                    sp_asof: self.sp_asof,
                    start_idx: 0,
                    init_sp: None,
                    exp_cache: &mut exp_cache,
                },
                |_idx, w, _sp_next| visit(w),
            );
        }
        if boundaries.len() < 2 {
            return Ok(());
        }
        let plain = boundaries
            .last()
            .copied()
            .map(|max_t| try_plain_hazard(self.surv, max_t))
            .transpose()?
            .flatten();
        let mut seg = plain
            .as_ref()
            .map_or(0, |p| p.knots.partition_point(|&k| k <= boundaries[0]));
        let mut last_h_bits = u64::MAX;
        let mut last_exp = 1.0_f64;
        let mut sp1 = match plain.as_ref() {
            Some(p) => p.sp_cond(boundaries[0], self.sp_asof)?,
            None => self.surv.sp(boundaries[0])? / self.sp_asof,
        };
        for window in boundaries.windows(2) {
            let t1 = window[0];
            let t2 = window[1];
            let dt = t2 - t1;
            if dt <= ZERO_TOLERANCE {
                sp1 = match plain.as_ref() {
                    Some(p) => p.sp_cond(t2, self.sp_asof)?,
                    None => self.surv.sp(t2)? / self.sp_asof,
                };
                continue;
            }
            let h = if let Some(p) = plain.as_ref()
                && let Some(lam) = p.segment_rate(&mut seg, t1, t2)
            {
                lam * dt
            } else {
                self.surv.integrated_hazard(t1, t2)?
            };
            if h == 0.0 || sp1 <= 0.0 {
                continue;
            }
            let h_bits = h.to_bits();
            let exp_neg_h = if h_bits == last_h_bits {
                last_exp
            } else {
                let v = (-h).exp();
                last_h_bits = h_bits;
                last_exp = v;
                v
            };
            let sp2 = sp1 * exp_neg_h;
            if sp1 > sp2 {
                let hazard_rate = h / dt;
                let DiscountWindow {
                    df1,
                    interest_rate,
                    df_ratio,
                    has_pos_dfs,
                } = self.discount_window(t1, t2, dt)?;
                let exp_term = if has_pos_dfs {
                    exp_neg_h * df_ratio
                } else {
                    exp_neg_h
                };
                visit(IsdaWindow {
                    t1,
                    t2,
                    dt,
                    sp1,
                    sp2,
                    hazard_rate,
                    df1,
                    interest_rate,
                    exp_term,
                });
            }
            sp1 = sp2;
        }
        Ok(())
    }
}

struct PlainHazard<'a> {
    knots: &'a [f64],
    lambdas: &'a [f64],
    cum_inline: [finstack_quant_core::math::summation::NeumaierAccumulator; 32],
    cum_overflow: Option<Vec<finstack_quant_core::math::summation::NeumaierAccumulator>>,
}

impl<'a> PlainHazard<'a> {
    #[inline]
    fn segment_rate(&self, seg: &mut usize, t1: f64, t2: f64) -> Option<f64> {
        while *seg < self.knots.len() && self.knots[*seg] <= t1 {
            *seg += 1;
        }
        if *seg >= self.knots.len() {
            Some(self.lambdas[self.lambdas.len() - 1])
        } else if t2 <= self.knots[*seg] {
            Some(self.lambdas[*seg])
        } else {
            None
        }
    }

    #[inline]
    fn cum_at(&self, idx: usize) -> finstack_quant_core::math::summation::NeumaierAccumulator {
        match &self.cum_overflow {
            Some(v) => v[idx],
            None => self.cum_inline[idx],
        }
    }

    #[inline]
    fn sp_cond(&self, t: f64, sp_asof: f64) -> Result<f64> {
        if t <= 0.0 {
            return Ok(1.0 / sp_asof);
        }
        let n = self.knots.len();
        let idx = self.knots.partition_point(|&k| k < t);
        if idx < n && (t - self.knots[idx]).abs() == 0.0 {
            let total = self.cum_at(idx).get_total()?;
            return Ok((-total).exp() / sp_asof);
        }
        let (mut acc, prev_t, lam) = if idx == 0 {
            (NeumaierAccumulator::new(), 0.0, self.lambdas[0])
        } else if idx < n {
            (self.cum_at(idx - 1), self.knots[idx - 1], self.lambdas[idx])
        } else {
            (self.cum_at(n - 1), self.knots[n - 1], self.lambdas[n - 1])
        };
        if lam != 0.0 {
            let inc = lam * (t - prev_t);
            if inc == f64::INFINITY {
                return Ok(0.0);
            }
            if inc != 0.0 {
                acc.add(inc)?;
            }
        }
        Ok((-acc.get_total()?).exp() / sp_asof)
    }

    #[inline]
    fn sp_cond_one_seq(&self, seg: &mut usize, t: f64) -> Result<f64> {
        if t <= 0.0 {
            return Ok(1.0);
        }
        let n = self.knots.len();
        if *seg > 0 && t <= self.knots[*seg - 1] {
            *seg = 0;
        }
        while *seg < n && self.knots[*seg] < t {
            *seg += 1;
        }
        let idx = *seg;
        if idx < n && (t - self.knots[idx]).abs() == 0.0 {
            let total = self.cum_at(idx).get_total()?;
            return Ok((-total).exp());
        }
        let (mut acc, prev_t, lam) = if idx == 0 {
            (NeumaierAccumulator::new(), 0.0, self.lambdas[0])
        } else if idx < n {
            (self.cum_at(idx - 1), self.knots[idx - 1], self.lambdas[idx])
        } else {
            (self.cum_at(n - 1), self.knots[n - 1], self.lambdas[n - 1])
        };
        if lam != 0.0 {
            let inc = lam * (t - prev_t);
            if inc == f64::INFINITY {
                return Ok(0.0);
            }
            if inc != 0.0 {
                acc.add(inc)?;
            }
        }
        Ok((-acc.get_total()?).exp())
    }

    #[inline]
    fn cond_surv_from_zero_seq(&self, seg: &mut usize, end_t: f64) -> Result<Option<f64>> {
        if !end_t.is_finite() {
            return Ok(None);
        }
        if end_t <= 0.0 {
            return Ok(Some(1.0));
        }
        let n = self.knots.len();
        let integral = if end_t <= self.knots[0] {
            let lam = self.lambdas[0];
            if lam == 0.0 {
                0.0
            } else {
                let inc = lam * end_t;
                if !inc.is_finite() || inc == 0.0 {
                    return Ok(None);
                }
                inc
            }
        } else {
            if *seg > 0 && end_t <= self.knots[*seg - 1] {
                *seg = 0;
            }
            while *seg < n && self.knots[*seg] < end_t {
                *seg += 1;
            }
            let idx = *seg;
            let mut acc = self.cum_at(idx - 1);
            let prev_t = self.knots[idx - 1];
            let lam = self.lambdas[idx.min(n - 1)];
            if end_t > prev_t && lam != 0.0 {
                let inc = lam * (end_t - prev_t);
                if !inc.is_finite() || inc == 0.0 {
                    return Ok(None);
                }
                if acc.add(inc).is_err() {
                    return Ok(None);
                }
            }
            let Ok(total) = acc.get_total() else {
                return Ok(None);
            };
            if !total.is_finite() {
                return Ok(None);
            }
            total.max(0.0)
        };
        let cond_pd = (-(-integral).exp_m1()).clamp(0.0, 1.0);
        Ok(Some(1.0 - cond_pd))
    }

    #[inline]
    fn cond_surv_from_asof(&self, t_asof: f64, end_t: f64) -> Result<Option<f64>> {
        use finstack_quant_core::math::summation::NeumaierAccumulator;

        if t_asof < 0.0 || !t_asof.is_finite() || !end_t.is_finite() {
            return Ok(None);
        }
        if end_t <= t_asof {
            return Ok(Some(1.0));
        }
        let n = self.knots.len();
        let start = self.knots.partition_point(|&k| k <= t_asof);
        let integral = if start >= n {
            let lam = self.lambdas[n - 1];
            if lam == 0.0 {
                0.0
            } else {
                let inc = lam * (end_t - t_asof);
                if !inc.is_finite() || inc == 0.0 {
                    return Ok(None);
                }
                inc
            }
        } else if end_t <= self.knots[start] {
            let lam = self.lambdas[start];
            if lam == 0.0 {
                0.0
            } else {
                let inc = lam * (end_t - t_asof);
                if !inc.is_finite() || inc == 0.0 {
                    return Ok(None);
                }
                inc
            }
        } else if t_asof == 0.0 {
            let idx = self.knots.partition_point(|&k| k < end_t);
            let mut acc = self.cum_at(idx - 1);
            let prev_t = self.knots[idx - 1];
            let lam = self.lambdas[idx.min(n - 1)];
            if end_t > prev_t && lam != 0.0 {
                let inc = lam * (end_t - prev_t);
                if !inc.is_finite() || inc == 0.0 {
                    return Ok(None);
                }
                if acc.add(inc).is_err() {
                    return Ok(None);
                }
            }
            let Ok(total) = acc.get_total() else {
                return Ok(None);
            };
            if !total.is_finite() {
                return Ok(None);
            }
            total.max(0.0)
        } else {
            let mut acc = NeumaierAccumulator::new();
            let mut prev_t = t_asof;
            let mut done = false;
            for (&time, &lam) in self.knots[start..].iter().zip(&self.lambdas[start..]) {
                let hi = end_t.min(time);
                if hi > prev_t && lam != 0.0 {
                    let inc = lam * (hi - prev_t);
                    if !inc.is_finite() || inc == 0.0 || acc.add(inc).is_err() {
                        return Ok(None);
                    }
                }
                if time >= end_t {
                    done = true;
                    break;
                }
                prev_t = time;
            }
            if !done {
                let tail_lam = self.lambdas[n - 1];
                if end_t > prev_t && tail_lam != 0.0 {
                    let inc = tail_lam * (end_t - prev_t);
                    if !inc.is_finite() || inc == 0.0 || acc.add(inc).is_err() {
                        return Ok(None);
                    }
                }
            }
            let Ok(total) = acc.get_total() else {
                return Ok(None);
            };
            if !total.is_finite() {
                return Ok(None);
            }
            total.max(0.0)
        };
        let cond_pd = (-(-integral).exp_m1()).clamp(0.0, 1.0);
        Ok(Some(1.0 - cond_pd))
    }
}

fn try_plain_hazard<'a>(surv: &'a HazardCurve, max_t: f64) -> Result<Option<PlainHazard<'a>>> {
    use finstack_quant_core::math::summation::NeumaierAccumulator;

    if surv.source_base_date() != surv.base_date() || surv.is_empty() {
        return Ok(None);
    }
    let knots = surv.knots();
    let lambdas = surv.hazard_rates();
    if knots.len() != lambdas.len() {
        return Ok(None);
    }
    let mut cum_acc = NeumaierAccumulator::default();
    let mut cum_inline = [NeumaierAccumulator::default(); 32];
    let mut cum_overflow = (knots.len() > 32).then(|| Vec::with_capacity(knots.len()));
    let mut prev = 0.0_f64;
    for (i, (&k, &lam)) in knots.iter().zip(lambdas.iter()).enumerate() {
        let width = k - prev;
        if width <= 0.0 {
            return Ok(None);
        }
        if surv.hazard_rate(prev + 0.37 * width)?.to_bits() != lam.to_bits() {
            return Ok(None);
        }
        if lam != 0.0 {
            let inc = lam * width;
            if !inc.is_finite() || inc == 0.0 {
                return Ok(None);
            }
            cum_acc.add(inc)?;
        }
        if let Some(ov) = cum_overflow.as_mut() {
            ov.push(cum_acc);
        } else {
            cum_inline[i] = cum_acc;
        }
        prev = k;
    }
    let tail_end = max_t.max(prev + 1.0);
    let tail_width = tail_end - prev;
    let tail_lam = lambdas[lambdas.len() - 1];
    if surv.hazard_rate(prev + 0.37 * tail_width)?.to_bits() != tail_lam.to_bits() {
        return Ok(None);
    }
    let mut expected_acc = cum_acc;
    if tail_lam != 0.0 {
        let tail_inc = tail_lam * tail_width;
        if !tail_inc.is_finite() || tail_inc == 0.0 {
            return Ok(None);
        }
        expected_acc.add(tail_inc)?;
    }
    let expected_total = expected_acc.get_total()?;
    let actual_total = surv.integrated_hazard(0.0, tail_end)?;
    if (actual_total - expected_total).abs() > 1.0e-13 * (1.0 + actual_total) {
        return Ok(None);
    }
    Ok(Some(PlainHazard {
        knots,
        lambdas,
        cum_inline,
        cum_overflow,
    }))
}

struct WindowEvalCtx<'a> {
    boundaries: &'a [f64],
    discounts: Option<&'a super::grid_cache::GridDiscounts>,
    surv: &'a HazardCurve,
    plain: Option<&'a PlainHazard<'a>>,
    sp_asof: f64,
    start_idx: usize,
    init_sp: Option<f64>,
    exp_cache: &'a mut [(u64, f64); 32],
}

fn for_each_grid_window_range(
    ctx: WindowEvalCtx<'_>,
    mut visit: impl FnMut(usize, IsdaWindow, f64),
) -> Result<()> {
    if ctx.boundaries.len() < 2 || ctx.start_idx + 1 >= ctx.boundaries.len() {
        return Ok(());
    }
    let Some(discounts) = ctx.discounts else {
        return Ok(());
    };
    let mut sp1 = match ctx.init_sp {
        Some(sp) => sp,
        None => match ctx.plain {
            Some(p) => p.sp_cond(ctx.boundaries[ctx.start_idx], ctx.sp_asof)?,
            None => ctx.surv.sp(ctx.boundaries[ctx.start_idx])? / ctx.sp_asof,
        },
    };
    let mut seg = ctx.plain.map_or(0, |p| {
        p.knots
            .partition_point(|&k| k <= ctx.boundaries[ctx.start_idx])
    });

    match discounts {
        super::grid_cache::GridDiscounts::AllOk(ok_wins) => {
            for (rel_idx, window) in ctx.boundaries[ctx.start_idx..].windows(2).enumerate() {
                let index = ctx.start_idx + rel_idx;
                let t1 = window[0];
                let t2 = window[1];
                let dt = t2 - t1;
                if dt <= ZERO_TOLERANCE {
                    sp1 = match ctx.plain {
                        Some(p) => p.sp_cond(t2, ctx.sp_asof)?,
                        None => ctx.surv.sp(t2)? / ctx.sp_asof,
                    };
                    continue;
                }
                let h = if let Some(p) = ctx.plain
                    && let Some(lam) = p.segment_rate(&mut seg, t1, t2)
                {
                    lam * dt
                } else {
                    ctx.surv.integrated_hazard(t1, t2)?
                };
                if h == 0.0 || sp1 <= 0.0 {
                    continue;
                }
                let h_bits = h.to_bits();
                let slot = ((h_bits ^ (h_bits >> 32)) as usize) & 31;
                let exp_neg_h = if ctx.exp_cache[slot].0 == h_bits {
                    ctx.exp_cache[slot].1
                } else {
                    let v = (-h).exp();
                    ctx.exp_cache[slot] = (h_bits, v);
                    v
                };
                let sp2 = sp1 * exp_neg_h;
                if sp1 > sp2 {
                    let hazard_rate = h / dt;
                    let DiscountWindow {
                        df1,
                        interest_rate,
                        df_ratio,
                        has_pos_dfs,
                    } = ok_wins[index];
                    let exp_term = if has_pos_dfs {
                        exp_neg_h * df_ratio
                    } else {
                        exp_neg_h
                    };
                    visit(
                        index,
                        IsdaWindow {
                            t1,
                            t2,
                            dt,
                            sp1,
                            sp2,
                            hazard_rate,
                            df1,
                            interest_rate,
                            exp_term,
                        },
                        sp2,
                    );
                }
                sp1 = sp2;
            }
        }
        super::grid_cache::GridDiscounts::Mixed(mixed_wins) => {
            for (rel_idx, window) in ctx.boundaries[ctx.start_idx..].windows(2).enumerate() {
                let index = ctx.start_idx + rel_idx;
                let t1 = window[0];
                let t2 = window[1];
                let dt = t2 - t1;
                if dt <= ZERO_TOLERANCE {
                    sp1 = match ctx.plain {
                        Some(p) => p.sp_cond(t2, ctx.sp_asof)?,
                        None => ctx.surv.sp(t2)? / ctx.sp_asof,
                    };
                    continue;
                }
                let h = if let Some(p) = ctx.plain
                    && let Some(lam) = p.segment_rate(&mut seg, t1, t2)
                {
                    lam * dt
                } else {
                    ctx.surv.integrated_hazard(t1, t2)?
                };
                if h == 0.0 || sp1 <= 0.0 {
                    continue;
                }
                let h_bits = h.to_bits();
                let slot = ((h_bits ^ (h_bits >> 32)) as usize) & 31;
                let exp_neg_h = if ctx.exp_cache[slot].0 == h_bits {
                    ctx.exp_cache[slot].1
                } else {
                    let v = (-h).exp();
                    ctx.exp_cache[slot] = (h_bits, v);
                    v
                };
                let sp2 = sp1 * exp_neg_h;
                if sp1 > sp2 {
                    let hazard_rate = h / dt;
                    let DiscountWindow {
                        df1,
                        interest_rate,
                        df_ratio,
                        has_pos_dfs,
                    } = mixed_wins[index].clone()?;
                    let exp_term = if has_pos_dfs {
                        exp_neg_h * df_ratio
                    } else {
                        exp_neg_h
                    };
                    visit(
                        index,
                        IsdaWindow {
                            t1,
                            t2,
                            dt,
                            sp1,
                            sp2,
                            hazard_rate,
                            df1,
                            interest_rate,
                            exp_term,
                        },
                        sp2,
                    );
                }
                sp1 = sp2;
            }
        }
    }
    Ok(())
}

/// ISDA Standard Model protection leg per unit notional, with conditional
/// survival and relative discounting; `recovery` is the decimal recovery rate.
fn protection_leg_isda_standard_model_cond(grid: &IsdaGrid<'_>, recovery: f64) -> Result<f64> {
    if grid.t_start >= grid.t_end {
        return Err(Error::Validation(format!(
            "Protection leg start time ({}) must be before end time ({})",
            grid.t_start, grid.t_end
        )));
    }
    if grid.sp_asof <= credit::SURVIVAL_PROBABILITY_FLOOR {
        return Ok(0.0);
    }

    let lgd = 1.0 - recovery;
    let mut integral = NeumaierAccumulator::new();
    let mut accum_err = None;
    grid.for_each_window(|w| {
        if accum_err.is_some() {
            return;
        }
        // ISDA Standard Model analytical integration
        let lambda_plus_r = w.hazard_rate + w.interest_rate;
        let term = if lambda_plus_r.abs() > ZERO_TOLERANCE {
            w.df1 * w.sp1 * (w.hazard_rate / lambda_plus_r) * (1.0 - w.exp_term)
        } else {
            w.df1 * w.sp1 * w.hazard_rate * w.dt
        };
        if let Err(err) = integral.add(term) {
            accum_err = Some(err);
        }
    })?;
    if let Some(err) = accum_err {
        return Err(err);
    }

    Ok(integral.get_total()? * lgd)
}

#[cfg(test)]
mod prepared_cds_tests {
    use super::super::metrics::{npv_full, premium_leg_annuity};
    use super::PreparedCds;
    use crate::cds::CreditDefaultSwap;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::instruments::PayReceive;
    use finstack_quant_valuations_core::market::conventions::{
        CdsConvention, CdsValuationConvention,
    };
    use rust_decimal::Decimal;
    use time::macros::date;

    fn create_test_cds(
        valuation_convention: CdsValuationConvention,
    ) -> finstack_quant_core::Result<CreditDefaultSwap> {
        let mut cds = CreditDefaultSwap::from_convention(
            CdsConvention::IsdaNa,
            Decimal::new(10_000, 2),
            crate::cds::CdsTradeParams {
                id: InstrumentId::new("CACHE-TEST-CDS"),
                notional: Money::from((10_000_000_i64, Currency::USD)),
                side: PayReceive::Pay,
                include_valuation_date_cashflows: false,
                start: date!(2024 - 12 - 20),
                end: date!(2030 - 03 - 20),
                recovery_rate: 0.40,
                discount_curve_id: CurveId::new("USD-OIS"),
                credit_curve_id: CurveId::new("TEST-CREDIT"),
            },
        )?;
        cds.valuation_convention = valuation_convention;
        Ok(cds)
    }

    fn create_test_market() -> finstack_quant_core::Result<(MarketContext, HazardCurve)> {
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(date!(2025 - 01 - 01))
            .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.80), (10.0, 0.65)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()?;
        let hazard = HazardCurve::builder("TEST-CREDIT")
            .base_date(date!(2025 - 01 - 01))
            .recovery_rate(0.40)
            .knots([(1.0, 0.02), (3.0, 0.03), (5.0, 0.04), (10.0, 0.05)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()?;
        let market = MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert(hazard.clone())
            .expect("insert market curve");
        Ok((market, hazard))
    }

    fn assert_npv_matches(cached: f64, full: f64, case: &str) {
        let tolerance = 1.0e-8_f64.max(full.abs() * 1.0e-12);
        assert!(
            (cached - full).abs() <= tolerance,
            "{case}: cached NPV {cached} differs from full value {full} by more than {tolerance}"
        );
    }

    fn assert_base_and_bumped_values_match(
        cds: &CreditDefaultSwap,
        market: &MarketContext,
        hazard: &HazardCurve,
        as_of: Date,
    ) -> finstack_quant_core::Result<PreparedCds> {
        let cache = PreparedCds::new(cds, market, as_of)?;

        let base_cached = cache.price(hazard)?;
        let base_full = cds.value(market, as_of)?.amount();
        assert_npv_matches(base_cached, base_full, "base hazard");

        let bumped_hazard = hazard.with_parallel_hazard_rate_bump_bp(1.0)?;
        let mut bumped_market = market.clone();
        bumped_market.insert_mut(bumped_hazard.clone())?;
        let bumped_cached = cache.price(&bumped_hazard)?;
        let bumped_full = cds.value(&bumped_market, as_of)?.amount();
        assert_npv_matches(bumped_cached, bumped_full, "bumped hazard");
        assert!(
            (bumped_full - base_full).abs() > 1.0e-8,
            "parallel hazard bump should change the full CDS value"
        );

        Ok(cache)
    }

    #[test]
    fn prepared_cds_matches_value_for_current_coupon_with_accrual_on_default()
    -> finstack_quant_core::Result<()> {
        let as_of = date!(2025 - 02 - 15);
        let cds = create_test_cds(CdsValuationConvention::IsdaDirty)?;
        let (market, hazard) = create_test_market()?;
        let cache = assert_base_and_bumped_values_match(&cds, &market, &hazard, as_of)?;

        let super::PreparedSchedule::Grid(grid) = &cache.schedule else {
            unreachable!("dirty CDS uses the grid")
        };
        assert!(
            grid.periods.iter().any(|(period, _, _)| {
                period.accrual_start < as_of && as_of < period.accrual_end
            }),
            "valuation date should fall inside a live coupon accrual period"
        );
        let discount = market.get_discounting(&cds.premium_leg.discount_curve_id)?;
        let with_aod = premium_leg_annuity(&cds, discount.as_ref(), &hazard, as_of, 1.0, true)?;
        let without_aod = premium_leg_annuity(&cds, discount.as_ref(), &hazard, as_of, 1.0, false)?;
        assert!(
            (with_aod - without_aod).abs() > 1.0e-8,
            "fixture should produce a non-zero accrual-on-default contribution"
        );
        Ok(())
    }

    #[test]
    fn prepared_cds_matches_value_for_bloomberg_clean_accrued() -> finstack_quant_core::Result<()> {
        let as_of = date!(2025 - 02 - 15);
        let cds = create_test_cds(CdsValuationConvention::BloombergCdswClean)?;
        let (market, hazard) = create_test_market()?;
        assert_base_and_bumped_values_match(&cds, &market, &hazard, as_of)?;

        assert!(
            cds.clean_quote_accrual(as_of)? > 1.0e-8,
            "current-coupon Bloomberg clean fixture should have non-zero accrued premium"
        );
        Ok(())
    }
    #[test]
    fn prepared_cds_matches_raw_pricing_bitwise_and_snapshots_discount()
    -> finstack_quant_core::Result<()> {
        let (market, hazard) = create_test_market()?;
        let discount = market.get_discount("USD-OIS")?;
        for convention in [
            CdsValuationConvention::IsdaDirty,
            CdsValuationConvention::BloombergCdswClean,
            CdsValuationConvention::BloombergCdswCleanFullPremium,
            CdsValuationConvention::QuantLibIsdaParity,
        ] {
            for as_of in [
                date!(2025 - 01 - 01),
                date!(2025 - 02 - 15),
                date!(2025 - 03 - 20),
            ] {
                let mut cds = create_test_cds(convention)?;
                cds.upfront = Some((
                    as_of + time::Duration::days(3),
                    Money::new(12345.67, Currency::USD)?,
                ));
                let prepared = PreparedCds::new(&cds, &market, as_of)?;
                for curve in [&hazard, &hazard.with_parallel_hazard_rate_bump_bp(1.0)?] {
                    let expected = npv_full(&cds, discount.as_ref(), curve, as_of)?;
                    assert_eq!(
                        prepared.price(curve)?.to_bits(),
                        expected.to_bits(),
                        "{convention:?} {as_of}"
                    );
                }
                let original = prepared.price(&hazard)?;
                let replacement = DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (10.0, 0.5)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()?;
                let changed = market
                    .clone()
                    .insert(replacement)
                    .expect("insert market curve");
                assert_eq!(prepared.price(&hazard)?.to_bits(), original.to_bits());
                assert!(
                    (PreparedCds::new(&cds, &changed, as_of)?.price(&hazard)? - original).abs()
                        > 1.0
                );
            }
        }
        Ok(())
    }

    #[test]
    fn prepared_cds_requires_valid_contract_and_discount_but_no_hazard()
    -> finstack_quant_core::Result<()> {
        let (market, hazard) = create_test_market()?;
        let cds = create_test_cds(CdsValuationConvention::IsdaDirty)?;
        let discount = market.get_discount("USD-OIS")?;
        let discount_only = MarketContext::new()
            .insert(discount.as_ref().clone())
            .expect("insert market curve");
        let prepared = PreparedCds::new(&cds, &discount_only, date!(2025 - 02 - 15))?;
        assert!(prepared.price(&hazard)?.is_finite());
        assert!(PreparedCds::new(&cds, &MarketContext::new(), date!(2025 - 02 - 15)).is_err());
        let mismatched = hazard
            .to_builder_with_id("other")
            .recovery_rate(0.2)
            .build()?;
        assert!(prepared.price(&mismatched).is_err());
        let mut invalid = cds;
        invalid.protection_leg.recovery_rate = f64::NAN;
        assert!(PreparedCds::new(&invalid, &discount_only, date!(2025 - 02 - 15)).is_err());
        Ok(())
    }
    #[test]
    fn prepared_cds_grids_reuse_rates_and_track_actual_topology() -> finstack_quant_core::Result<()>
    {
        use finstack_quant_core::dates::DayCount;
        let (market, hazard) = create_test_market()?;
        let cds = create_test_cds(CdsValuationConvention::IsdaDirty)?;
        let as_of = date!(2025 - 02 - 15);
        let discount = market.get_discount("USD-OIS")?;
        let prepared = PreparedCds::new(&cds, &market, as_of)?;
        let verify = |curve: &HazardCurve| -> finstack_quant_core::Result<()> {
            assert_eq!(
                prepared.price(curve)?.to_bits(),
                npv_full(&cds, discount.as_ref(), curve, as_of)?.to_bits()
            );
            Ok(())
        };
        verify(&hazard)?;
        let super::PreparedSchedule::Grid(grid) = &prepared.schedule else {
            unreachable!("dirty CDS uses the grid")
        };
        let initial = grid.grids.build_count();
        assert!(initial > 1);
        verify(&hazard)?;
        verify(&hazard.with_parallel_hazard_rate_bump_bp(1.0)?)?;
        assert_eq!(
            grid.grids.build_count(),
            initial,
            "rate changes must not rebuild grids"
        );
        let retained = grid.grids.retained_windows();
        for (base, day_count, knots) in [
            (date!(2025 - 01 - 01), DayCount::Act365F, vec![(1.0, 0.02)]),
            (
                date!(2025 - 01 - 01),
                DayCount::Act365F,
                vec![(1.0, 0.02), (3.0, 0.03)],
            ),
            (
                date!(2024 - 12 - 20),
                DayCount::Act365F,
                vec![(1.0, 0.02), (3.0, 0.03)],
            ),
            (
                date!(2024 - 12 - 20),
                DayCount::Act360,
                vec![(1.0, 0.02), (3.0, 0.03)],
            ),
            (
                date!(2024 - 12 - 20),
                DayCount::Act360,
                vec![(1.0, 0.02), (3.000000001, 0.03)],
            ),
        ] {
            let curve = HazardCurve::builder("trial")
                .base_date(base)
                .day_count(day_count)
                .recovery_rate(0.4)
                .knots(knots)
                .build()?;
            let before = grid.grids.build_count();
            verify(&curve)?;
            assert!(
                grid.grids.build_count() > before,
                "topology must invalidate"
            );
            let warm = grid.grids.build_count();
            verify(&curve)?;
            assert_eq!(grid.grids.build_count(), warm);
        }
        verify(&hazard)?;
        assert_eq!(
            grid.grids.retained_windows(),
            retained,
            "only the last topology remains"
        );
        eprintln!(
            "CDS grid builds for first trial: {initial}; warm rate-only trial: 0; retained windows: {retained}; bytes per window: {}",
            std::mem::size_of::<finstack_quant_core::Result<super::DiscountWindow>>()
                + std::mem::size_of::<f64>()
        );
        Ok(())
    }

    #[test]
    fn prepared_grid_defers_discount_errors_until_positive_default_mass()
    -> finstack_quant_core::Result<()> {
        use finstack_quant_core::math::interp::ExtrapolationPolicy;
        let base = date!(2025 - 01 - 01);
        let disc = DiscountCurve::builder("short")
            .base_date(base)
            .knots([(0.0, 1.0), (0.5, 0.98)])
            .extrapolation(ExtrapolationPolicy::Error)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .build()?;
        let zero = HazardCurve::builder("trial")
            .base_date(base)
            .recovery_rate(0.4)
            .knots([(1.0, 0.0), (3.0, 0.0)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()?;
        let positive = zero.with_parallel_hazard_rate_bump_bp(100.0)?;
        let cache = super::IsdaWindowCache::default();
        let grid = super::IsdaGrid {
            t_start: 1.0,
            t_end: 2.0,
            settlement_delay: 0,
            calendar: None,
            sp_asof: 1.0,
            as_of: base,
            disc: &disc,
            surv: &zero,
            grid_cache: Some(&cache),
        };
        grid.for_each_window(|_| panic!("zero hazard must skip all windows"))?;
        let builds = cache.build_count();
        let positive_grid = super::IsdaGrid {
            surv: &positive,
            ..grid
        };
        let cached_error = positive_grid
            .for_each_window(|_| {})
            .expect_err("discount range");
        let ordinary_error = super::IsdaGrid {
            grid_cache: None,
            ..positive_grid
        }
        .for_each_window(|_| {})
        .expect_err("same range");
        assert_eq!(cached_error.to_string(), ordinary_error.to_string());
        grid.for_each_window(|_| panic!("zero mass ignores retained errors"))?;
        assert_eq!(cache.build_count(), builds);
        let cold = super::IsdaWindowCache::default();
        let exhausted = super::IsdaGrid {
            sp_asof: 0.0,
            grid_cache: Some(&cold),
            ..positive_grid
        };
        assert_eq!(
            super::protection_leg_isda_standard_model_cond(&exhausted, 0.4)?.to_bits(),
            0.0_f64.to_bits()
        );
        assert_eq!(
            cold.build_count(),
            0,
            "survival floor precedes grid work/errors"
        );
        Ok(())
    }

    #[test]
    fn prepared_cds_grid_matches_negative_rates_and_settlement_clocks()
    -> finstack_quant_core::Result<()> {
        use finstack_quant_core::dates::DayCount;
        let (_, hazard) = create_test_market()?;
        for as_of in [date!(2025 - 01 - 01), date!(2025 - 02 - 15)] {
            let discount = DiscountCurve::builder("USD-OIS")
                .base_date(date!(2024 - 12 - 20))
                .day_count(DayCount::Act360)
                .knots([(0.0, 1.0), (0.7, 1.02), (4.1, 1.1), (10.0, 1.2)])
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()?;
            let market = MarketContext::new()
                .insert(discount.clone())
                .expect("insert market curve");
            for delay in [0, 3, 7] {
                let mut cds = create_test_cds(CdsValuationConvention::BloombergCdswClean)?;
                cds.protection_leg.settlement_delay = delay;
                let prepared = PreparedCds::new(&cds, &market, as_of)?;
                for curve in [&hazard, &hazard.with_parallel_hazard_rate_bump_bp(1.0)?] {
                    let expected = npv_full(&cds, &discount, curve, as_of)?;
                    assert_eq!(prepared.price(curve)?.to_bits(), expected.to_bits());
                    assert_eq!(prepared.price(curve)?.to_bits(), expected.to_bits());
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod cds_review_regression_tests {
    use super::super::metrics::{
        clean_quote_accrual_fraction, coupon_accrual, coupon_periods, npv_full,
        par_spread_denominator, premium_leg_annuity, risky_annuity,
    };
    use super::{PreparedCds, pv_premium_leg_raw, pv_protection_leg_raw};
    use crate::cds::CreditDefaultSwap;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use finstack_quant_core::math::units::ONE_BASIS_POINT;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations_core::instruments::PayReceive;
    use finstack_quant_valuations_core::market::conventions::{
        CdsConvention, CdsValuationConvention,
    };
    use rust_decimal::Decimal;
    use time::macros::date;

    fn contract(
        start: Date,
        end: Date,
        convention: CdsValuationConvention,
    ) -> finstack_quant_core::Result<CreditDefaultSwap> {
        let mut cds = CreditDefaultSwap::from_convention(
            CdsConvention::IsdaNa,
            Decimal::from(100),
            crate::cds::CdsTradeParams {
                id: InstrumentId::new("CDS-REVIEW"),
                notional: Money::from((10_000_000_i64, Currency::USD)),
                side: PayReceive::Pay,
                include_valuation_date_cashflows: false,
                start,
                end,
                recovery_rate: 0.4,
                discount_curve_id: CurveId::new("USD-OIS"),
                credit_curve_id: CurveId::new("CREDIT"),
            },
        )?;
        cds.valuation_convention = convention;
        cds.protection_leg.settlement_delay = 0;
        Ok(cds)
    }

    fn flat_market(
        as_of: Date,
        hazard_rate: f64,
    ) -> finstack_quant_core::Result<(DiscountCurve, HazardCurve)> {
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (10.0, 1.0)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()?;
        let hazard = HazardCurve::builder("CREDIT")
            .base_date(as_of)
            .recovery_rate(0.4)
            .knots([(10.0, hazard_rate)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()?;
        Ok((discount, hazard))
    }

    fn close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-7,
            "actual {actual}, expected {expected}, difference {}",
            actual - expected
        );
    }

    #[test]
    fn cds_final_coupon_uses_unadjusted_inclusive_maturity() -> finstack_quant_core::Result<()> {
        // Weekday, Sunday, Saturday and a holiday: payment may roll by
        // different amounts but contractual accrual always adds exactly one day.
        // Inclusive ACT/360 fractions for the final 93, 93, 93 and 92 days.
        for (start, end, expected) in [
            (
                date!(2025 - 03 - 20),
                date!(2025 - 06 - 20),
                0.258_333_333_333_333_36,
            ),
            (
                date!(2026 - 06 - 20),
                date!(2026 - 09 - 20),
                0.258_333_333_333_333_36,
            ),
            (
                date!(2025 - 06 - 20),
                date!(2025 - 09 - 20),
                0.258_333_333_333_333_36,
            ),
            (
                date!(2025 - 12 - 20),
                date!(2026 - 06 - 19),
                0.255_555_555_555_555_54,
            ),
        ] {
            let cds = contract(start, end, CdsValuationConvention::BloombergCdswClean)?;
            let periods = coupon_periods(&cds)?;
            let final_period = periods.last().expect("coupon period");
            assert_eq!(final_period.accrual_end, end);
            assert!(final_period.payment_date >= end);
            close(coupon_accrual(&cds, final_period)?, expected);
        }
        Ok(())
    }

    // USD 10m at 100 bp, ACT/360 and zero discounting. Dirty omits the
    // final day (92 days), clean includes it (93 days). Each row lists
    // premium USD, annuity per bp, annuity per unit spread and buyer PV.
    const DIRTY_COUPON: (f64, f64, f64, f64) = (
        25_555.555_555_555_555,
        2.555_555_555_555_555_4e-5,
        0.255_555_555_555_555_54,
        -25_555.555_555_555_555,
    );
    const CLEAN_COUPON: (f64, f64, f64, f64) = (
        25_833.333_333_333_332,
        2.583_333_333_333_333_2e-5,
        0.258_333_333_333_333_36,
        -25_833.333_333_333_332,
    );

    #[test]
    fn cds_unpaid_final_coupon_survives_protection_expiry_and_cache()
    -> finstack_quant_core::Result<()> {
        let start = date!(2025 - 06 - 20);
        let end = date!(2025 - 09 - 20); // Saturday. Payment is Monday September 22.
        for (convention, pending) in [
            (CdsValuationConvention::IsdaDirty, DIRTY_COUPON),
            (CdsValuationConvention::BloombergCdswClean, CLEAN_COUPON),
        ] {
            let cds = contract(start, end, convention)?;
            let settled = (0.0, 0.0, 0.0, 0.0);
            for (as_of, (expected, per_bp, annuity, signed)) in [
                (end, pending),
                (date!(2025 - 09 - 21), pending),
                (date!(2025 - 09 - 22), settled),
                (date!(2025 - 09 - 23), settled),
            ] {
                for hazard_rate in [0.0, 0.2] {
                    let (disc, surv) = flat_market(as_of, hazard_rate)?;
                    close(pv_protection_leg_raw(&cds, &disc, &surv, as_of)?, 0.0);
                    close(pv_premium_leg_raw(&cds, &disc, &surv, as_of)?, expected);
                    // Same USD 1e-7 limit expressed in each native annuity unit.
                    assert!(
                        (premium_leg_annuity(&cds, &disc, &surv, as_of, ONE_BASIS_POINT, true)?
                            - per_bp)
                            .abs()
                            < 1e-16
                    );
                    assert!((risky_annuity(&cds, &disc, &surv, as_of)? - annuity).abs() < 1e-12);
                    let market = MarketContext::new()
                        .insert(disc.clone())
                        .expect("insert market curve")
                        .insert(surv.clone())
                        .expect("insert market curve");
                    let cached = PreparedCds::new(&cds, &market, as_of)?.price(&surv)?;
                    close(cached, signed);
                    close(cached, npv_full(&cds, &disc, &surv, as_of)?);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn cds_completed_coupon_is_certain_below_historical_survival_floor()
    -> finstack_quant_core::Result<()> {
        let start = date!(2025 - 06 - 20);
        let end = date!(2025 - 09 - 20);
        let hazard_base = date!(2020 - 09 - 20);
        let surv = HazardCurve::builder("CREDIT")
            .base_date(hazard_base)
            .recovery_rate(0.4)
            .knots([(1.0, 10.0), (10.0, 10.0)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()?;
        assert!(surv.sp(5.0)? < crate::constants::credit::SURVIVAL_PROBABILITY_FLOOR);
        for (convention, pending) in [
            (CdsValuationConvention::IsdaDirty, DIRTY_COUPON),
            (CdsValuationConvention::BloombergCdswClean, CLEAN_COUPON),
            (
                CdsValuationConvention::BloombergCdswCleanFullPremium,
                CLEAN_COUPON,
            ),
        ] {
            let cds = contract(start, end, convention)?;
            for (as_of, (expected_premium, per_bp, expected_annuity, signed)) in [
                (end, pending),
                (date!(2025 - 09 - 21), pending),
                (date!(2025 - 09 - 22), (0.0, 0.0, 0.0, 0.0)),
            ] {
                let (disc, _) = flat_market(as_of, 0.0)?;
                close(
                    pv_premium_leg_raw(&cds, &disc, &surv, as_of)?,
                    expected_premium,
                );
                assert!(
                    (premium_leg_annuity(&cds, &disc, &surv, as_of, ONE_BASIS_POINT, true)?
                        - per_bp)
                        .abs()
                        < 1e-16
                );
                close(risky_annuity(&cds, &disc, &surv, as_of)?, expected_annuity);
                close(
                    par_spread_denominator(&cds, &disc, &surv, as_of)?,
                    expected_annuity,
                );
                close(npv_full(&cds, &disc, &surv, as_of)?, signed);
                let market = MarketContext::new()
                    .insert(disc)
                    .expect("insert market curve")
                    .insert(surv.clone())
                    .expect("insert market curve");
                close(
                    PreparedCds::new(&cds, &market, as_of)?.price(&surv)?,
                    signed,
                );
            }
        }
        Ok(())
    }

    #[test]
    fn cds_aod_cashflows_match_independent_integral_for_both_clean_denominators()
    -> finstack_quant_core::Result<()> {
        let as_of = date!(2025 - 01 - 15);
        let end = date!(2025 - 03 - 20);
        let lambda: f64 = 0.2;
        let (disc, surv) = flat_market(as_of, lambda)?;
        // Include a seasoned standard coupon, a front stub and a new coupon.
        // Closed-form integral of the ACT/360 default accrual with half-day
        // bias against ACT/365F exponential density, 20% intensity for 64
        // days, zero rates and USD 10m notional. Clean PV includes the
        // opening-day rebate. Cash comparisons allow USD 1e-7 for rounding.
        for (start, expected_premium, per_bp, accrued) in [
            (
                date!(2024 - 12 - 20),
                24_974.456_175_805_713,
                0.000_024_974_456_175_805_712,
                0.075,
            ),
            (
                date!(2025 - 01 - 01),
                21_641.122_842_472_38,
                0.000_021_641_122_842_472_38,
                0.041_666_666_666_666_664,
            ),
            (
                as_of,
                17_752.233_953_583_49,
                0.000_017_752_233_953_583_49,
                0.002_777_777_777_777_778,
            ),
        ] {
            let mut values = Vec::new();
            let mut denominators = Vec::new();
            for convention in [
                CdsValuationConvention::BloombergCdswClean,
                CdsValuationConvention::BloombergCdswCleanFullPremium,
            ] {
                let cds = contract(start, end, convention)?;
                let premium = pv_premium_leg_raw(&cds, &disc, &surv, as_of)?;
                close(premium, expected_premium);
                assert!(
                    (premium_leg_annuity(&cds, &disc, &surv, as_of, ONE_BASIS_POINT, true)?
                        - per_bp)
                        .abs()
                        < 1e-16
                );
                assert!((clean_quote_accrual_fraction(&cds, as_of)? - accrued).abs() < 1e-12);
                close(
                    pv_protection_leg_raw(&cds, &disc, &surv, as_of)?,
                    206_764.313_008_711,
                );
                let npv = npv_full(&cds, &disc, &surv, as_of)?;
                close(npv, 189_289.856_832_905_3);
                let market = MarketContext::new()
                    .insert(disc.clone())
                    .expect("insert market curve")
                    .insert(surv.clone())
                    .expect("insert market curve");
                close(PreparedCds::new(&cds, &market, as_of)?.price(&surv)?, npv);
                values.push(npv);
                denominators.push(par_spread_denominator(&cds, &disc, &surv, as_of)?);
            }
            close(values[0], values[1]);
            if start < as_of {
                assert!(denominators[1] > denominators[0]);
            }
        }
        Ok(())
    }

    #[test]
    fn plain_hazard_handles_underflow_and_non_finite_increments() -> finstack_quant_core::Result<()>
    {
        use finstack_quant_core::math::summation::NeumaierAccumulator;

        fn make_hazard<'a>(knots: &'a [f64], lambdas: &'a [f64]) -> super::PlainHazard<'a> {
            let mut acc = NeumaierAccumulator::default();
            acc.add(0.2).expect("finite prior hazard");
            let mut cum_inline = [NeumaierAccumulator::default(); 32];
            cum_inline[0] = acc;
            cum_inline[1] = acc;
            super::PlainHazard {
                knots,
                lambdas,
                cum_inline,
                cum_overflow: None,
            }
        }

        let knots = [1.0, 2.0];

        // Subnormal underflow: 5e-324 * 0.5 == 0.0, so survival stays exp(-0.2) = 0.8187307530779818.
        let underflow_lambdas = [0.2, 5e-324];
        assert_eq!(underflow_lambdas[1] * 0.5, 0.0);
        let underflow = make_hazard(&knots, &underflow_lambdas);
        assert!((underflow.sp_cond(1.5, 1.0)? - 0.818_730_753_077_981_8).abs() < 1e-15);
        assert!((underflow.sp_cond(1.5, 0.5)? - 1.637_461_506_155_963_6).abs() < 1e-15);
        let mut seg = 0;
        assert!(
            (underflow.sp_cond_one_seq(&mut seg, 1.5)? - 0.818_730_753_077_981_8).abs() < 1e-15
        );

        // Positive infinity overflow: at t=3.5 (prev_t=2.0, dt=1.5), f64::MAX * 1.5 == +inf.
        let pos_inf_lambdas = [0.2, f64::MAX];
        assert_eq!(pos_inf_lambdas[1] * 1.5, f64::INFINITY);
        let pos_inf = make_hazard(&knots, &pos_inf_lambdas);
        assert_eq!(pos_inf.sp_cond(3.5, 1.0)?, 0.0);
        let mut seg = 0;
        assert_eq!(pos_inf.sp_cond_one_seq(&mut seg, 3.5)?, 0.0);

        // Negative infinity and NaN must propagate errors rather than returning Ok(0.0).
        for bad_lam in [-f64::MAX, f64::NAN] {
            let bad_lambdas = [0.2, bad_lam];
            let bad = make_hazard(&knots, &bad_lambdas);
            assert!(bad.sp_cond(3.5, 1.0).is_err());
            let mut seg = 0;
            assert!(bad.sp_cond_one_seq(&mut seg, 3.5).is_err());
        }
        Ok(())
    }
}
