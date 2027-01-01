//! Hazard-rate (intensity) bond pricer with fractional recovery of par (FRP).
//!
//! This engine prices non-callable defaultable bonds using a reduced-form
//! hazard-rate model with piecewise-constant hazard curve and **fractional
//! recovery of par**. Embedded exercise rights belong to the explicit
//! rates-credit model.
//!
//! Let:
//! - `D(as_of, t)` be the risk-free discount factor from valuation date to t.
//! - `S(t)` be the survival probability from the hazard curve.
//! - `R` be the recovery rate (fraction of outstanding notional).
//! - `CF_i` be signed canonical schedule cashflows (coupons + principal) at dates `T_i`.
//! - `N(t)` be the outstanding notional process (including amortization).
//!
//! Under deterministic rates and credit and FRP, the price at `as_of` is:
//! ```text
//! PV = Σ_i CF_i · D(as_of, T_i) · S(T_i)
//!    + R · Σ_k D(as_of, t_k) · S(t_k) · N(t_k) · W_k
//! ```
//! where:
//! - `W_k = λ_k · (1 - exp(-(r_k + s + λ_k)Δt_k)) /
//!   (r_k + s + λ_k)` is the exact within-step discounted default weight,
//! - `N(t_k)` is the canonical after-event balance at the start of the step,
//! - the ACT/365F grid contains every calendar date through the final adjusted
//!   payment date.
//!
//! Recovery is taken as a fraction of **outstanding notional** (par) during
//! each interval, which matches the fractional recovery of par convention used
//! in the two-factor rates+credit tree (`BondValuator`).
//!
//! # Settlement Convention
//!
//! Settlement days affect quote interpretation (accrued interest at settlement),
//! but the PV is always anchored at `as_of`. The quote engine handles
//! settlement-date accrued interest separately.

use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve, HazardCurve};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use std::sync::{Arc, Mutex};

use crate::rates_credit::{build_daily_bond_rates_credit_targets, recovery_pv};
use finstack_quant_cashflows::builder::CashFlowSchedule;

use crate::bond::Bond;

/// Resolve the hazard curve for the bond from its explicit
/// `credit_curve_id` opt-in.
///
/// Credit-risky pricing requires the instrument to name its hazard curve.
/// The previous implicit discovery (`discount_curve_id` /
/// `<discount_curve_id>-CREDIT` naming magic) could silently switch a
/// bond to credit-risky pricing just because a similarly-named hazard
/// curve existed in the market context.
pub(crate) fn require_hazard_curve(
    bond: &Bond,
    market: &MarketContext,
) -> Result<std::sync::Arc<HazardCurve>> {
    let credit_id = bond.credit_curve_id.as_ref().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "credit-consuming bond pricing for '{}' requires an explicit credit_curve_id",
            bond.id.as_str()
        ))
    })?;
    market.get_hazard(credit_id.as_str())
}

/// Reject option-bearing bonds at the deterministic straight-bond leaf.
fn reject_embedded_options(bond: &Bond) -> Result<()> {
    if bond.has_exercise_rights() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "HazardBondEngine is a straight-bond leaf and cannot price embedded options \
             for bond '{}'; use the 'rates_credit' model for joint rates-credit optional pricing",
            bond.id.as_str()
        )));
    }
    Ok(())
}

/// Build pricing cashflows and the full internal schedule.
fn build_schedules(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
) -> Result<(Vec<(Date, Money)>, CashFlowSchedule)> {
    let schedule = bond.full_cashflow_schedule(market, as_of)?;
    if schedule.get_flows().iter().any(|flow| {
        matches!(
            flow.get_kind(),
            finstack_quant_core::cashflow::CFKind::Recovery
                | finstack_quant_core::cashflow::CFKind::DefaultedNotional
                | finstack_quant_core::cashflow::CFKind::AccruedOnDefault
                | finstack_quant_core::cashflow::CFKind::ProtectionPayment
        )
    }) {
        return Err(finstack_quant_core::Error::Validation(
            "the straight-bond hazard model requires promised performing cash and cannot combine explicit credit-event claims with fractional recovery of par".into()
        ));
    }
    let flows = bond.pricing_dated_cashflows_from_schedule(&schedule, as_of, as_of)?;
    Ok((flows, schedule))
}

#[cfg(test)]
fn price(bond: &Bond, market: &MarketContext, as_of: Date) -> Result<Money> {
    Ok(
        Money::new(price_raw(bond, market, as_of)?, bond.notional.currency())
            .expect("valid money fixture"),
    )
}

/// Price a bond using a hazard curve and return the unrounded PV.
#[cfg(test)]
pub(crate) fn price_raw(bond: &Bond, market: &MarketContext, as_of: Date) -> Result<f64> {
    price_raw_with_spread(bond, market, as_of, 0.0)
}

/// Price a non-callable hazard-rate bond with a constant spread on top of the
/// hazard curve's default losses.
///
/// `spread` is a continuously compounded decimal rate, applied consistently to
/// promised cash and within-step recovery. It is not an OAS: a quoted OAS is the
/// whole spread and prices promised cash through the discounting kernel.
pub(crate) fn price_raw_with_spread(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    spread: f64,
) -> Result<f64> {
    price_raw_with_spread_cutoff(bond, market, as_of, as_of, spread)
}

pub(crate) fn price_raw_with_spread_cutoff(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    cutoff: Date,
    spread: f64,
) -> Result<f64> {
    price_with_components_cutoff(bond, market, as_of, cutoff, spread, |_, _, _, _| Ok(()))
}

/// Maximum active civil-date cells permitted in straight-bond FRP integration
/// (VALUATIONS-BONDS-03 §7).
const MAX_ACTIVE_CIVIL_CELLS: usize = 100_000;

/// Maximum split integration windows permitted in straight-bond FRP integration
/// (VALUATIONS-BONDS-03 §7).
const MAX_SPLIT_WINDOWS: usize = 1_000_000;

/// Overflow- and cancellation-safe local-window recovery integral
/// `R * N * H * exp(max(G_a, G_b)) * phi(|G_b - G_a|)` where
/// `phi(x) = -expm1(-x) / x` and `phi(0) = 1` (VALUATIONS-BONDS-03 §7).
#[inline]
fn exact_window_recovery_pv(
    g_a: f64,
    g_b: f64,
    h_window: f64,
    outstanding: f64,
    recovery: f64,
) -> Result<f64> {
    if h_window <= 0.0 || recovery <= 0.0 || outstanding == 0.0 {
        return Ok(0.0);
    }
    let abs_z = (g_b - g_a).abs();
    let phi = if abs_z <= 1e-15 {
        1.0 - 0.5 * abs_z
    } else {
        -(-abs_z).exp_m1() / abs_z
    };
    let val = recovery * outstanding * h_window * g_a.max(g_b).exp() * phi;
    if !val.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "hazard-rate window recovery PV is non-finite: g_a={g_a}, g_b={g_b}, H={h_window}"
        )));
    }
    Ok(val)
}

/// Whether `disc` or `hazard` has any curve knot falling strictly inside a
/// civil-date cell over `[as_of, as_of + span_days]`.
fn has_interior_curve_breakpoints(
    disc: &DiscountCurve,
    hazard: &HazardCurve,
    as_of: Date,
    span_days: usize,
) -> Result<bool> {
    use finstack_quant_core::dates::DayCountContext;
    if disc.base_date() > as_of
        || hazard.source_base_date() != hazard.base_date()
        || hazard.base_date() > as_of
    {
        return Ok(false);
    }
    let end_date = as_of + time::Duration::days(span_days as i64);
    let td_start = disc.time_between_dates(disc.base_date(), as_of)?;
    let td_end = disc.time_between_dates(disc.base_date(), end_date)?;
    let disc_knots = disc.knots();
    let has_disc_interior = disc_knots.iter().any(|&k| {
        if k <= td_start + 1e-13 || k >= td_end - 1e-13 {
            return false;
        }
        // Check if `k` falls on an exact integer-day grid point.
        let est_days = ((k - td_start) * 365.0).round().max(0.0) as i64;
        let d_est = as_of + time::Duration::days(est_days);
        disc.time_between_dates(disc.base_date(), d_est)
            .is_ok_and(|t_day| (k - t_day).abs() > 1e-12)
    });
    if has_disc_interior {
        return Ok(true);
    }
    let th_start =
        hazard
            .day_count()
            .year_fraction(hazard.base_date(), as_of, DayCountContext::default())?;
    let th_end = hazard.day_count().year_fraction(
        hazard.base_date(),
        end_date,
        DayCountContext::default(),
    )?;
    let has_haz_interior = hazard.knots().iter().any(|&k| {
        if k <= th_start + 1e-13 || k >= th_end - 1e-13 {
            return false;
        }
        let est_days = ((k - th_start) * 365.0).round().max(0.0) as i64;
        let d_est = as_of + time::Duration::days(est_days);
        hazard
            .day_count()
            .year_fraction(hazard.base_date(), d_est, DayCountContext::default())
            .is_ok_and(|t_day| (k - t_day).abs() > 1e-12)
    });
    Ok(has_haz_interior)
}

// The observer receives each day's cash factor and survival plus the recovery
// attributed to defaults during the interval ending on that day.
pub(crate) fn price_with_components(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    spread: f64,
    observe: impl FnMut(Date, f64, f64, f64) -> Result<()>,
) -> Result<f64> {
    price_with_components_cutoff(bond, market, as_of, as_of, spread, observe)
}

pub(crate) fn price_with_components_cutoff(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    cutoff: Date,
    spread: f64,
    mut observe: impl FnMut(Date, f64, f64, f64) -> Result<()>,
) -> Result<f64> {
    let cutoff = cutoff.max(as_of);
    reject_embedded_options(bond)?;
    if !spread.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "hazard-rate spread must be finite, got {spread}"
        )));
    }
    let disc = market.get_discount(&bond.discount_curve_id)?;

    // Explicit hazard-rate pricing must fail loudly when credit market data
    // is missing; risk-free pricing belongs on the discounting model path.
    let hazard = require_hazard_curve(bond, market)?;
    let (_, schedule) = build_schedules(bond, market, as_of)?;
    let flows: Vec<(Date, Money)> = bond
        .pricing_dated_cashflows_from_schedule(&schedule, as_of, cutoff)?
        .into_iter()
        .filter(|(d, _)| *d > cutoff)
        .collect();
    let Some(final_payment_date) = schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_date() > cutoff && flow.get_kind().is_cash_settlement())
        .map(|flow| flow.get_date())
        .max()
    else {
        return Ok(0.0);
    };
    let recovery_start = bond.issue_date.max(cutoff);
    let span_days = usize::try_from((final_payment_date - as_of).whole_days()).map_err(|_| {
        finstack_quant_core::Error::Validation(
            "hazard bond payment horizon exceeds supported grid size".to_string(),
        )
    })?;
    if span_days > MAX_ACTIVE_CIVIL_CELLS {
        return Err(finstack_quant_core::Error::Validation(format!(
            "hazard bond active civil cells ({span_days}) exceed limit ({MAX_ACTIVE_CIVIL_CELLS})"
        )));
    }
    let substeps_per_day = bond
        .instrument_pricing_overrides
        .model_config
        .substeps_per_day
        .unwrap_or(1)
        .max(1);

    let mut remaining_cash = flows.into_iter().peekable();

    // `recovery_principal_path` replays principal on cash settlement dates,
    // retaining economic dates for PIK/capitalization (Rec 03 §6 & Rec 06).
    let outstanding_path = crate::bond::pricing::settlement::recovery_principal_path(&schedule)?;
    let mut outstanding = schedule
        .get_opening()
        .ok_or_else(|| finstack_quant_core::Error::Validation("tracked principal required".into()))?
        .balance
        .amount();
    let mut balance_cursor = 0;
    while balance_cursor < outstanding_path.len() && outstanding_path[balance_cursor].0 <= as_of {
        outstanding = outstanding_path[balance_cursor].1.amount();
        balance_cursor += 1;
    }

    let recovery = hazard.recovery_rate();
    if !recovery.is_finite() || !(0.0..=1.0).contains(&recovery) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "hazard recovery rate must be finite in [0, 1], got {recovery}"
        )));
    }

    // Exact curve/hazard breakpoint window integration on native source clocks
    // (VALUATIONS-BONDS-03 §7) whenever both curves cover `as_of` directly.
    if disc.base_date() <= as_of
        && hazard.source_base_date() == hazard.base_date()
        && hazard.base_date() <= as_of
    {
        use finstack_quant_core::dates::DayCountContext;
        let td_origin = disc.time_between_dates(disc.base_date(), as_of)?;
        let df_origin = disc.df(td_origin)?;
        if !df_origin.is_finite() || df_origin <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "hazard bond origin discount factor must be positive and finite, got {df_origin}"
            )));
        }
        let log_df_origin = df_origin.ln();
        let disc_knots = disc.knots();
        let haz_knots = hazard.knots();
        let haz_dc = hazard.day_count();
        let haz_base = hazard.base_date();
        let disc_base = disc.base_date();

        let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::default();
        let mut cumulative_hazard =
            finstack_quant_core::math::summation::NeumaierAccumulator::default();
        let mut split_windows_used: usize = 0;
        let mut breaks = Vec::<f64>::with_capacity(substeps_per_day + 8);

        let mut prev_day_recovery = 0.0_f64;
        for day in 0..=span_days {
            let date = as_of + time::Duration::days(day as i64);
            let tau0 = day as f64 / 365.0;
            let td0 = disc.time_between_dates(disc_base, date)?;
            let df0 = disc.df(td0)?;
            if !df0.is_finite() || df0 <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "hazard bond discount factor on {date} must be positive and finite, got {df0}"
                )));
            }
            let log_df0 = df0.ln() - log_df_origin;
            let cum_h0 = cumulative_hazard.get_total()?;
            let survival = (-cum_h0).exp();
            let cash_factor = (log_df0 - spread * tau0 - cum_h0).exp();

            while let Some((_, amount)) = remaining_cash.next_if(|(payment, _)| *payment == date) {
                pv.add(amount.amount() * cash_factor)?;
            }
            observe(date, cash_factor, survival, prev_day_recovery)?;
            if day == span_days {
                break;
            }
            while balance_cursor < outstanding_path.len()
                && outstanding_path[balance_cursor].0 <= date
            {
                outstanding = outstanding_path[balance_cursor].1.amount();
                balance_cursor += 1;
            }

            let next_date = date + time::Duration::DAY;
            let tau1 = (day + 1) as f64 / 365.0;
            let td1 = disc.time_between_dates(disc_base, next_date)?;
            let th0 = haz_dc.year_fraction(haz_base, date, DayCountContext::default())?;
            let th1 = haz_dc.year_fraction(haz_base, next_date, DayCountContext::default())?;
            let d_td = td1 - td0;
            let d_th = th1 - th0;

            breaks.clear();
            breaks.push(0.0);
            breaks.push(1.0);
            for sub in 1..substeps_per_day {
                breaks.push(sub as f64 / substeps_per_day as f64);
            }
            if d_th > 0.0 {
                let start_idx = haz_knots.partition_point(|&k| k <= th0);
                for &k in &haz_knots[start_idx..] {
                    if k >= th1 {
                        break;
                    }
                    breaks.push((k - th0) / d_th);
                }
            }
            if d_td > 0.0 {
                let start_idx = disc_knots.partition_point(|&k| k <= td0);
                for &k in &disc_knots[start_idx..] {
                    if k >= td1 {
                        break;
                    }
                    breaks.push((k - td0) / d_td);
                }
            }
            breaks.sort_by(f64::total_cmp);
            // Deduplicate interior breakpoints within 1e-13 while preserving exact 0.0 and 1.0.
            let mut dedup_len = 1_usize;
            for idx in 1..breaks.len() {
                if breaks[idx] - breaks[dedup_len - 1] > 1e-13 {
                    breaks[dedup_len] = breaks[idx];
                    dedup_len += 1;
                }
            }
            breaks.truncate(dedup_len);
            if *breaks.last().unwrap_or(&0.0) < 1.0 {
                *breaks.last_mut().unwrap_or(&mut 0.0) = 1.0;
            }

            let cell_windows = breaks.len().saturating_sub(1);
            split_windows_used = split_windows_used.saturating_add(cell_windows);
            if split_windows_used > MAX_SPLIT_WINDOWS {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "hazard bond split integration windows ({split_windows_used}) exceed limit ({MAX_SPLIT_WINDOWS})"
                )));
            }

            let mut daily_recovery =
                finstack_quant_core::math::summation::NeumaierAccumulator::default();
            let mut log_df_a = log_df0;
            for win in breaks.windows(2) {
                let (u_a, u_b) = (win[0], win[1]);
                let t_haz_a = th0 + u_a * d_th;
                let t_haz_b = th0 + u_b * d_th;
                let h_win = hazard.integrated_hazard(t_haz_a, t_haz_b)?;
                let t_disc_b = td0 + u_b * d_td;
                let df_b = disc.df(t_disc_b)?;
                if !df_b.is_finite() || df_b <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "hazard bond discount factor at t={t_disc_b} must be positive and finite, got {df_b}"
                    )));
                }
                let log_df_b = df_b.ln() - log_df_origin;
                let cum_h_a = cumulative_hazard.get_total()?;
                if date >= recovery_start && recovery > 0.0 && outstanding != 0.0 && h_win > 0.0 {
                    let tau_a = tau0 + u_a * (tau1 - tau0);
                    let tau_b = tau0 + u_b * (tau1 - tau0);
                    let g_a = log_df_a - spread * tau_a - cum_h_a;
                    let g_b = log_df_b - spread * tau_b - (cum_h_a + h_win);
                    let rec_pv = exact_window_recovery_pv(g_a, g_b, h_win, outstanding, recovery)?;
                    pv.add(rec_pv)?;
                    daily_recovery.add(rec_pv)?;
                }
                cumulative_hazard.add(h_win)?;
                log_df_a = log_df_b;
            }
            prev_day_recovery = daily_recovery.get_total()?;
        }

        if remaining_cash.next().is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "bond payment dates could not be aligned to the hazard valuation grid".into(),
            ));
        }
        return pv.get_total();
    }

    // Fallback when a curve's base_date is after `as_of` or uses a shifted
    // source_base_date: use daily dated targets.
    let targets = build_daily_bond_rates_credit_targets(
        disc.as_ref(),
        hazard.as_ref(),
        as_of,
        final_payment_date,
        substeps_per_day,
    )?;
    let steps = targets.times.len() - 1;
    let substeps_per_day = steps / span_days;

    let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::default();
    let mut daily_recovery = finstack_quant_core::math::summation::NeumaierAccumulator::default();
    let mut cumulative_hazard =
        finstack_quant_core::math::summation::NeumaierAccumulator::default();
    for step in 0..=steps {
        let spread_discount = (-spread * targets.times[step]).exp();
        let survival = (-cumulative_hazard.get_total()?).exp();
        let cash_factor = targets.discount_factors[step] * survival * spread_discount;
        let day = step / substeps_per_day;
        let date = as_of + time::Duration::days(day as i64);
        if step % substeps_per_day == 0 {
            while let Some((_, amount)) = remaining_cash.next_if(|(payment, _)| *payment == date) {
                pv.add(amount.amount() * cash_factor)?;
            }
            observe(date, cash_factor, survival, daily_recovery.get_total()?)?;
            daily_recovery = Default::default();
            if step == steps {
                break;
            }
            while balance_cursor < outstanding_path.len()
                && outstanding_path[balance_cursor].0 <= date
            {
                outstanding = outstanding_path[balance_cursor].1.amount();
                balance_cursor += 1;
            }
        }

        let step_intensity = targets.integrated_hazards[step];
        if date >= recovery_start && recovery > 0.0 && outstanding != 0.0 {
            let log_interval_discount = targets.discount_factors[step + 1].ln()
                - targets.discount_factors[step].ln()
                - spread * (targets.times[step + 1] - targets.times[step]);
            let recovery_pv = cash_factor
                * recovery_pv(log_interval_discount, step_intensity, outstanding, recovery)?;
            pv.add(recovery_pv)?;
            daily_recovery.add(recovery_pv)?;
        }
        cumulative_hazard.add(step_intensity)?;
    }

    if remaining_cash.next().is_some() {
        return Err(finstack_quant_core::Error::Validation(
            "bond payment dates could not be aligned to the hazard valuation grid".into(),
        ));
    }
    pv.get_total()
}

struct PreparedDiscountGrid {
    disc: Arc<DiscountCurve>,
    dfs: Vec<f64>,
    log_df_diffs: Vec<f64>,
}

struct PreparedHazardGrid {
    hazard: Arc<HazardCurve>,
    recovery_rate: f64,
    survivals: Vec<f64>,
    step_intensities: Vec<f64>,
}

struct PreparedDiscountSpreadGrid {
    disc: Arc<DiscountCurve>,
    spread_bits: u64,
    disc_spread_factors: Vec<f64>,
    log_interval_discounts: Vec<f64>,
}

struct PreparedHazardSpreadGrid {
    hazard: Arc<HazardCurve>,
    spread_bits: u64,
    recovery_rate: f64,
    haz_spread_factors: Vec<f64>,
    step_intensities: Vec<f64>,
    spread_dt_steps: Vec<f64>,
}

struct PreparedSpreadPairGrid {
    disc: Arc<DiscountCurve>,
    hazard: Arc<HazardCurve>,
    base_cash_factors: Vec<f64>,
    recovery_rate: f64,
    base_log_df_diffs: Vec<f64>,
    step_intensities: Vec<f64>,
}

#[derive(Default)]
struct HazardBondCache {
    discount: Option<Arc<PreparedDiscountGrid>>,
    hazard: Option<Arc<PreparedHazardGrid>>,
    disc_spread: Option<Arc<PreparedDiscountSpreadGrid>>,
    haz_spread: Option<Arc<PreparedHazardSpreadGrid>>,
    spread_pair: Option<Arc<PreparedSpreadPairGrid>>,
}

/// Prepared straight-bond hazard engine state for repeated spread and bump repricing.
///
/// Retains the validated schedule, recovery-principal step weights, and grid
/// layout for a single `(bond, as_of)`, while caching curve-dependent daily
/// targets across unchanged discount/hazard `Arc` instances.
pub(crate) struct PreparedHazardBond {
    bond: Bond,
    as_of: Date,
    cutoff: Date,
    floating_forward_snapshot: Option<(finstack_quant_core::types::CurveId, Arc<ForwardCurve>)>,
    empty: bool,
    span_days: usize,
    substeps_per_day: usize,
    steps: usize,
    times: Vec<f64>,
    dt_steps: Vec<f64>,
    /// `(step_index, amount)` pairs in canonical schedule order.
    flow_step_amounts: Vec<(usize, f64)>,
    /// Outstanding notional eligible for recovery on each step (`0.0` before `issue_date`).
    step_outstanding: Vec<f64>,
    has_active_recovery: bool,
    cache: Mutex<HazardBondCache>,
}

fn verify_plain_hazard(hazard: &HazardCurve, max_t: f64) -> Result<Option<(&[f64], &[f64])>> {
    if hazard.source_base_date() != hazard.base_date() || hazard.is_empty() {
        return Ok(None);
    }
    let knots = hazard.knots();
    let lambdas = hazard.hazard_rates();
    if knots.len() != lambdas.len() {
        return Ok(None);
    }
    let mut prev = 0.0_f64;
    let mut expected_total = 0.0_f64;
    for (&k, &lam) in knots.iter().zip(lambdas.iter()) {
        let width = k - prev;
        if width <= 0.0 {
            return Ok(None);
        }
        if hazard.hazard_rate(prev + 0.5 * width)?.to_bits() != lam.to_bits() {
            return Ok(None);
        }
        expected_total += lam * width;
        prev = k;
    }
    let tail_end = max_t.max(prev + 1.0);
    let tail_width = tail_end - prev;
    let tail_lam = lambdas[lambdas.len() - 1];
    if hazard.hazard_rate(prev + 0.5 * tail_width)?.to_bits() != tail_lam.to_bits() {
        return Ok(None);
    }
    expected_total += tail_lam * tail_width;
    let total_h = hazard.integrated_hazard(0.0, tail_end)?;
    if (total_h - expected_total).abs() > 1.0e-13 * (1.0 + total_h) {
        return Ok(None);
    }
    Ok(Some((knots, lambdas)))
}

impl PreparedHazardBond {
    /// Prepare the bond schedule, grid layout, and initial curve snapshot.
    ///
    /// # Errors
    ///
    /// Returns validation, missing-curve, or schedule errors matching [`price_with_components`].
    pub(crate) fn prepare(bond: &Bond, market: &MarketContext, as_of: Date) -> Result<Self> {
        Self::prepare_with_cutoff(bond, market, as_of, as_of)
    }

    /// Prepare the valuation-origin settlement buyer-claim `J(s)` for a straight
    /// hazard-rate bond settling on `quote_date` (VALUATIONS-BONDS-02 §5 & -12 §7).
    ///
    /// Excludes cashflows on or before `quote_date`, coupons detached ex-coupon
    /// at `quote_date`, and pre-settlement recovery exposure (`date < quote_date`),
    /// while discounting and integrating survival from the valuation origin `as_of`.
    pub(crate) fn prepare_buyer_claim(
        bond: &Bond,
        market: &MarketContext,
        as_of: Date,
        quote_date: Date,
    ) -> Result<Self> {
        Self::prepare_with_cutoff(bond, market, as_of, quote_date.max(as_of))
    }

    fn prepare_with_cutoff(
        bond: &Bond,
        market: &MarketContext,
        as_of: Date,
        cutoff: Date,
    ) -> Result<Self> {
        reject_embedded_options(bond)?;
        let _ = market.get_discount(&bond.discount_curve_id)?;
        let _ = require_hazard_curve(bond, market)?;
        let floating_forward_snapshot = if let Some(spec) = bond.cashflow_spec.floating_rate_spec()
        {
            let fwd = market.get_forward(spec.get_forward_curve_id()?)?;
            Some((fwd.id().clone(), fwd))
        } else {
            None
        };

        let (_, schedule) = build_schedules(bond, market, as_of)?;
        let flows: Vec<(Date, Money)> = bond
            .pricing_dated_cashflows_from_schedule(&schedule, as_of, cutoff)?
            .into_iter()
            .filter(|(d, _)| *d > cutoff)
            .collect();
        let Some(final_payment_date) = schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_date() > cutoff && flow.get_kind().is_cash_settlement())
            .map(|flow| flow.get_date())
            .max()
        else {
            return Ok(Self {
                bond: bond.clone(),
                as_of,
                cutoff,
                floating_forward_snapshot,
                empty: true,
                span_days: 0,
                substeps_per_day: 1,
                steps: 0,
                times: Vec::new(),
                dt_steps: Vec::new(),
                flow_step_amounts: Vec::new(),
                step_outstanding: Vec::new(),
                has_active_recovery: false,
                cache: Mutex::new(HazardBondCache::default()),
            });
        };

        let substeps_per_day = bond
            .instrument_pricing_overrides
            .model_config
            .substeps_per_day
            .unwrap_or(1);
        let layout = crate::rates_credit::daily_grid_layout_with_substeps(
            as_of,
            final_payment_date,
            substeps_per_day,
        )?;
        let span_days = layout.span_days;
        let substeps_per_day = layout.substeps_per_day;
        let steps = layout.steps;
        let horizon = layout.horizon;
        let times: Vec<f64> = (0..=steps)
            .map(|step| step as f64 * horizon / steps as f64)
            .collect();
        let dt_steps: Vec<f64> = times.windows(2).map(|w| w[1] - w[0]).collect();

        let mut flow_step_amounts = Vec::with_capacity(flows.len());
        let mut prev_day = 0_usize;
        for (payment, amount) in flows {
            let day_raw = (payment - as_of).whole_days();
            let day = usize::try_from(day_raw)
                .ok()
                .filter(|&d| d <= span_days && d >= prev_day);
            let Some(day) = day else {
                return Err(finstack_quant_core::Error::Validation(
                    "bond payment dates could not be aligned to the hazard valuation grid".into(),
                ));
            };
            prev_day = day;
            flow_step_amounts.push((day * substeps_per_day, amount.amount()));
        }

        let outstanding_path =
            crate::bond::pricing::settlement::recovery_principal_path(&schedule)?;
        let mut outstanding = schedule
            .get_opening()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("tracked principal required".into())
            })?
            .balance
            .amount();
        let mut balance_cursor = 0;
        while balance_cursor < outstanding_path.len() && outstanding_path[balance_cursor].0 <= as_of
        {
            outstanding = outstanding_path[balance_cursor].1.amount();
            balance_cursor += 1;
        }
        let recovery_start = bond.issue_date.max(cutoff);
        let mut step_outstanding = Vec::with_capacity(steps);
        let mut has_active_recovery = false;
        for step in 0..steps {
            if step % substeps_per_day == 0 {
                let day = step / substeps_per_day;
                let date = as_of + time::Duration::days(day as i64);
                while balance_cursor < outstanding_path.len()
                    && outstanding_path[balance_cursor].0 <= date
                {
                    outstanding = outstanding_path[balance_cursor].1.amount();
                    balance_cursor += 1;
                }
                let active = if date >= recovery_start {
                    outstanding
                } else {
                    0.0
                };
                if active != 0.0 {
                    has_active_recovery = true;
                }
                step_outstanding.push(active);
            } else {
                let prev = *step_outstanding.last().unwrap_or(&0.0);
                if prev != 0.0 {
                    has_active_recovery = true;
                }
                step_outstanding.push(prev);
            }
        }

        Ok(Self {
            bond: bond.clone(),
            as_of,
            cutoff,
            floating_forward_snapshot,
            empty: false,
            span_days,
            substeps_per_day,
            steps,
            times,
            dt_steps,
            flow_step_amounts,
            step_outstanding,
            has_active_recovery,
            cache: Mutex::new(HazardBondCache::default()),
        })
    }

    fn forward_matches(&self, market: &MarketContext) -> Result<bool> {
        let Some((fwd_id, snap)) = &self.floating_forward_snapshot else {
            return Ok(true);
        };
        let cur = market.get_forward(fwd_id)?;
        Ok(Arc::ptr_eq(&cur, snap))
    }

    fn build_discount_grid(&self, disc: Arc<DiscountCurve>) -> Result<Arc<PreparedDiscountGrid>> {
        let span = self.span_days;
        let mut daily_dfs = Vec::with_capacity(span + 1);
        let fast_denom = if disc.base_date() == self.as_of {
            match disc.day_count() {
                DayCount::Act365F => Some(365.0),
                DayCount::Act360 => Some(360.0),
                _ => None,
            }
        } else {
            None
        };
        if let Some(denom) = fast_denom {
            daily_dfs.push(1.0);
            for day in 1..=span {
                let val = disc.df(day as f64 / denom)?;
                if !val.is_finite() || val <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "rates-credit discount factor must be positive and finite, got {val}"
                    )));
                }
                daily_dfs.push(val);
            }
        } else {
            for day in 0..=span {
                let date = self.as_of + time::Duration::days(day as i64);
                let df = if day == 0 {
                    1.0
                } else {
                    let val = disc.df_between_dates(self.as_of, date)?;
                    if !val.is_finite() || val <= 0.0 {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "rates-credit discount factor must be positive and finite, got {val}"
                        )));
                    }
                    val
                };
                daily_dfs.push(df);
            }
        }

        let (dfs, log_df_diffs) = if self.substeps_per_day == 1 {
            let mut log_df_diffs = Vec::with_capacity(self.steps);
            let mut prev_log = daily_dfs[0].ln();
            for &df in &daily_dfs[1..] {
                let next_log = df.ln();
                log_df_diffs.push(next_log - prev_log);
                prev_log = next_log;
            }
            (daily_dfs, log_df_diffs)
        } else {
            let mut out = Vec::with_capacity(self.steps + 1);
            let mut log_dfs = Vec::with_capacity(self.steps + 1);
            let daily_logs: Vec<f64> = daily_dfs.iter().map(|v| v.ln()).collect();
            for step in 0..=self.steps {
                let position = step as f64 / self.substeps_per_day as f64;
                let lower = position.floor() as usize;
                let upper = position.ceil() as usize;
                if lower == upper {
                    out.push(daily_dfs[lower]);
                    log_dfs.push(daily_logs[lower]);
                } else {
                    let w = position - lower as f64;
                    let log_df = (1.0 - w) * daily_logs[lower] + w * daily_logs[upper];
                    out.push(log_df.exp());
                    log_dfs.push(log_df);
                }
            }
            let log_df_diffs = log_dfs.windows(2).map(|pair| pair[1] - pair[0]).collect();
            (out, log_df_diffs)
        };

        Ok(Arc::new(PreparedDiscountGrid {
            disc,
            dfs,
            log_df_diffs,
        }))
    }

    fn build_hazard_grid(&self, hazard: Arc<HazardCurve>) -> Result<Arc<PreparedHazardGrid>> {
        let span = self.span_days;
        let mut daily_hazards = Vec::with_capacity(span);
        let mut daily_surv = Vec::with_capacity(span + 1);
        daily_surv.push(1.0);
        let mut cum_h = finstack_quant_core::math::summation::NeumaierAccumulator::default();

        let act_denom = if hazard.source_base_date() == hazard.base_date()
            && self.as_of >= hazard.base_date()
        {
            match hazard.day_count() {
                DayCount::Act365F => Some(365.0),
                DayCount::Act360 => Some(360.0),
                _ => None,
            }
        } else {
            None
        };

        if let Some(denom) = act_denom {
            let base_days = (self.as_of - hazard.base_date()).whole_days() as f64;
            let max_t = (base_days + span as f64) / denom;
            if let Some((knots, lambdas)) = verify_plain_hazard(&hazard, max_t)? {
                let mut seg = knots.partition_point(|&k| k <= base_days / denom);
                for day in 0..span {
                    let t1 = (base_days + day as f64) / denom;
                    let t2 = (base_days + (day + 1) as f64) / denom;
                    while seg < knots.len() && knots[seg] <= t1 {
                        seg += 1;
                    }
                    let in_single = seg >= knots.len() || t2 <= knots[seg];
                    let dh = if in_single {
                        let lam = lambdas[seg.min(lambdas.len() - 1)];
                        lam * (t2 - t1)
                    } else {
                        hazard.integrated_hazard(t1, t2)?
                    };
                    cum_h.add(dh)?;
                    daily_hazards.push(dh);
                    daily_surv.push((-cum_h.get_total()?).exp());
                }
            } else {
                for day in 0..span {
                    let t1 = (base_days + day as f64) / denom;
                    let t2 = (base_days + (day + 1) as f64) / denom;
                    let dh = hazard.integrated_hazard(t1, t2)?;
                    cum_h.add(dh)?;
                    daily_hazards.push(dh);
                    daily_surv.push((-cum_h.get_total()?).exp());
                }
            }
        } else {
            for day in 0..span {
                let date = self.as_of + time::Duration::days(day as i64);
                let dh =
                    hazard.integrated_hazard_between_dates(date, date + time::Duration::DAY)?;
                cum_h.add(dh)?;
                daily_hazards.push(dh);
                daily_surv.push((-cum_h.get_total()?).exp());
            }
        }

        let (survivals, step_intensities) = if self.substeps_per_day == 1 {
            (daily_surv, daily_hazards)
        } else {
            let mut survs = Vec::with_capacity(self.steps + 1);
            let mut intensities = Vec::with_capacity(self.steps);
            let daily_cum: Vec<f64> = {
                let mut acc = finstack_quant_core::math::summation::NeumaierAccumulator::default();
                let mut out = Vec::with_capacity(span + 1);
                out.push(0.0);
                for &dh in &daily_hazards {
                    acc.add(dh)?;
                    out.push(acc.get_total()?);
                }
                out
            };
            let inv_sub = 1.0 / self.substeps_per_day as f64;
            for step in 0..=self.steps {
                if step == 0 {
                    survs.push(1.0);
                } else {
                    let position = step as f64 * inv_sub;
                    let lower = position.floor() as usize;
                    let upper = position.ceil() as usize;
                    if lower == upper {
                        survs.push(daily_surv[lower]);
                    } else {
                        let w = position - lower as f64;
                        survs.push((-(daily_cum[lower] + w * daily_hazards[lower])).exp());
                    }
                }
                if step < self.steps {
                    intensities.push(daily_hazards[step / self.substeps_per_day] * inv_sub);
                }
            }
            (survs, intensities)
        };

        Ok(Arc::new(PreparedHazardGrid {
            recovery_rate: hazard.recovery_rate(),
            hazard,
            survivals,
            step_intensities,
        }))
    }

    #[inline]
    fn lock_cache(&self) -> std::sync::MutexGuard<'_, HazardBondCache> {
        self.cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn get_discount_grid(&self, disc: Arc<DiscountCurve>) -> Result<Arc<PreparedDiscountGrid>> {
        {
            let guard = self.lock_cache();
            if let Some(cached) = &guard.discount
                && Arc::ptr_eq(&cached.disc, &disc)
            {
                return Ok(Arc::clone(cached));
            }
        }
        let built = self.build_discount_grid(disc)?;
        let mut guard = self.lock_cache();
        guard.discount = Some(Arc::clone(&built));
        Ok(built)
    }

    fn get_hazard_grid(&self, hazard: Arc<HazardCurve>) -> Result<Arc<PreparedHazardGrid>> {
        {
            let guard = self.lock_cache();
            if let Some(cached) = &guard.hazard
                && Arc::ptr_eq(&cached.hazard, &hazard)
            {
                return Ok(Arc::clone(cached));
            }
        }
        let built = self.build_hazard_grid(hazard)?;
        let mut guard = self.lock_cache();
        guard.hazard = Some(Arc::clone(&built));
        Ok(built)
    }

    /// Price the prepared bond with an explicit `spread` against `market`.
    ///
    /// # Errors
    ///
    /// Returns validation or market-lookup errors if curves fail or the spread is non-finite.
    pub(crate) fn price_with_spread(&self, market: &MarketContext, spread: f64) -> Result<f64> {
        if !spread.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "hazard-rate spread must be finite, got {spread}"
            )));
        }
        if self.empty {
            let _ = market.get_discount(&self.bond.discount_curve_id)?;
            let _ = require_hazard_curve(&self.bond, market)?;
            return Ok(0.0);
        }
        if !self.forward_matches(market)? {
            return price_raw_with_spread_cutoff(
                &self.bond,
                market,
                self.as_of,
                self.cutoff,
                spread,
            );
        }

        let disc = market.get_discount(&self.bond.discount_curve_id)?;
        let hazard = require_hazard_curve(&self.bond, market)?;
        if has_interior_curve_breakpoints(
            disc.as_ref(),
            hazard.as_ref(),
            self.as_of,
            self.span_days,
        )? {
            return price_raw_with_spread_cutoff(
                &self.bond,
                market,
                self.as_of,
                self.cutoff,
                spread,
            );
        }

        // Check fast fixed-(disc, hazard) spread-solving cache, fixed-(disc, spread) CS01 cache,
        // or fixed-(hazard, spread) DV01 cache.
        let spread_bits = spread.to_bits();
        let (cached_disc, cached_haz, cached_disc_spread, cached_haz_spread, cached_spread_pair) = {
            let guard = self.lock_cache();
            let disc_spread = guard
                .disc_spread
                .as_ref()
                .filter(|g| g.spread_bits == spread_bits && Arc::ptr_eq(&g.disc, &disc))
                .cloned();
            let haz_spread = guard
                .haz_spread
                .as_ref()
                .filter(|g| g.spread_bits == spread_bits && Arc::ptr_eq(&g.hazard, &hazard))
                .cloned();
            let spread_pair = guard
                .spread_pair
                .as_ref()
                .filter(|g| Arc::ptr_eq(&g.hazard, &hazard) && Arc::ptr_eq(&g.disc, &disc))
                .cloned();
            (
                guard
                    .discount
                    .as_ref()
                    .filter(|g| Arc::ptr_eq(&g.disc, &disc))
                    .cloned(),
                guard
                    .hazard
                    .as_ref()
                    .filter(|g| Arc::ptr_eq(&g.hazard, &hazard))
                    .cloned(),
                disc_spread,
                haz_spread,
                spread_pair,
            )
        };

        // Case 1: fixed (disc, spread) with varying hazard (Cs01 / BucketedCs01).
        if let Some(disc_spread) = cached_disc_spread {
            let haz_grid = match cached_haz {
                Some(h) => h,
                None => self.get_hazard_grid(hazard)?,
            };
            return self.eval_fixed_disc_spread(&disc_spread, &haz_grid);
        }

        // Case 2: fixed (hazard, spread) with varying disc (Dv01 / BucketedDv01).
        if let Some(haz_spread) = cached_haz_spread {
            let disc_grid = match cached_disc {
                Some(d) => d,
                None => self.get_discount_grid(disc)?,
            };
            return self.eval_fixed_haz_spread(&haz_spread, &disc_grid);
        }

        // Case 3: fixed (disc, hazard) with varying spread (spread-solve trials).
        if let Some(spread_pair) = cached_spread_pair {
            return self.eval_fixed_pair_varying_spread(&spread_pair, spread);
        }

        let disc_hit = cached_disc.is_some();
        let haz_hit = cached_haz.is_some();

        let disc_grid = match cached_disc {
            Some(d) => d,
            None => self.get_discount_grid(Arc::clone(&disc))?,
        };
        let haz_grid = match cached_haz {
            Some(h) => h,
            None => self.get_hazard_grid(Arc::clone(&hazard))?,
        };

        // Promote to a combined cache table on repeat calls along any two fixed axes.
        if disc_hit && haz_hit {
            let pair = Arc::new(self.build_spread_pair_grid(&disc_grid, &haz_grid));
            let mut guard = self.lock_cache();
            guard.spread_pair = Some(Arc::clone(&pair));
            drop(guard);
            return self.eval_fixed_pair_varying_spread(&pair, spread);
        }
        if disc_hit {
            let disc_spread = Arc::new(self.build_disc_spread_grid(&disc_grid, spread));
            let mut guard = self.lock_cache();
            guard.disc_spread = Some(Arc::clone(&disc_spread));
            drop(guard);
            return self.eval_fixed_disc_spread(&disc_spread, &haz_grid);
        }
        if haz_hit {
            let haz_spread = Arc::new(self.build_haz_spread_grid(&haz_grid, spread));
            let mut guard = self.lock_cache();
            guard.haz_spread = Some(Arc::clone(&haz_spread));
            drop(guard);
            return self.eval_fixed_haz_spread(&haz_spread, &disc_grid);
        }

        self.eval_direct(&disc_grid, &haz_grid, spread)
    }

    fn build_disc_spread_grid(
        &self,
        disc_grid: &PreparedDiscountGrid,
        spread: f64,
    ) -> PreparedDiscountSpreadGrid {
        let disc_spread_factors: Vec<f64> = disc_grid
            .dfs
            .iter()
            .zip(self.times.iter())
            .map(|(&df, &t)| df * (-spread * t).exp())
            .collect();
        let log_interval_discounts: Vec<f64> = disc_grid
            .log_df_diffs
            .iter()
            .zip(self.dt_steps.iter())
            .map(|(&ld, &dt)| ld - spread * dt)
            .collect();
        PreparedDiscountSpreadGrid {
            disc: Arc::clone(&disc_grid.disc),
            spread_bits: spread.to_bits(),
            disc_spread_factors,
            log_interval_discounts,
        }
    }

    fn build_haz_spread_grid(
        &self,
        haz_grid: &PreparedHazardGrid,
        spread: f64,
    ) -> PreparedHazardSpreadGrid {
        let haz_spread_factors: Vec<f64> = haz_grid
            .survivals
            .iter()
            .zip(self.times.iter())
            .map(|(&surv, &t)| surv * (-spread * t).exp())
            .collect();
        let spread_dt_steps: Vec<f64> = self.dt_steps.iter().map(|&dt| spread * dt).collect();
        PreparedHazardSpreadGrid {
            hazard: Arc::clone(&haz_grid.hazard),
            spread_bits: spread.to_bits(),
            recovery_rate: haz_grid.recovery_rate,
            haz_spread_factors,
            step_intensities: haz_grid.step_intensities.clone(),
            spread_dt_steps,
        }
    }

    fn build_spread_pair_grid(
        &self,
        disc_grid: &PreparedDiscountGrid,
        haz_grid: &PreparedHazardGrid,
    ) -> PreparedSpreadPairGrid {
        let base_cash_factors: Vec<f64> = disc_grid
            .dfs
            .iter()
            .zip(haz_grid.survivals.iter())
            .map(|(&df, &s)| df * s)
            .collect();
        let recovery = haz_grid.recovery_rate;
        PreparedSpreadPairGrid {
            disc: Arc::clone(&disc_grid.disc),
            hazard: Arc::clone(&haz_grid.hazard),
            base_cash_factors,
            recovery_rate: recovery,
            base_log_df_diffs: disc_grid.log_df_diffs.clone(),
            step_intensities: haz_grid.step_intensities.clone(),
        }
    }

    fn eval_step_loop(
        &self,
        do_recovery: bool,
        mut cash_factor_at: impl FnMut(usize) -> f64,
        mut flow_factor_at: impl FnMut(usize, f64) -> f64,
        mut recovery_pv_at: impl FnMut(usize, f64) -> Result<f64>,
    ) -> Result<f64> {
        let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::default();
        let mut flow_idx = 0_usize;
        let mut next_flow_step = self
            .flow_step_amounts
            .first()
            .map_or(usize::MAX, |&(s, _)| s);
        for step in 0..=self.steps {
            let is_flow = step == next_flow_step;
            let rec_eligible = do_recovery && step < self.steps;
            if is_flow || rec_eligible {
                let cash_factor = cash_factor_at(step);
                if is_flow {
                    let flow_factor = flow_factor_at(step, cash_factor);
                    while flow_idx < self.flow_step_amounts.len()
                        && self.flow_step_amounts[flow_idx].0 == step
                    {
                        pv.add(self.flow_step_amounts[flow_idx].1 * flow_factor)?;
                        flow_idx += 1;
                    }
                    next_flow_step = self
                        .flow_step_amounts
                        .get(flow_idx)
                        .map_or(usize::MAX, |&(s, _)| s);
                }
                if rec_eligible {
                    let recovery_pv = recovery_pv_at(step, cash_factor)?;
                    if recovery_pv != 0.0 {
                        pv.add(recovery_pv)?;
                    }
                }
            }
        }
        pv.get_total()
    }

    fn eval_fixed_disc_spread(
        &self,
        disc_spread: &PreparedDiscountSpreadGrid,
        haz_grid: &PreparedHazardGrid,
    ) -> Result<f64> {
        let recovery = haz_grid.recovery_rate;
        let do_recovery = self.has_active_recovery && recovery > 0.0;
        self.eval_step_loop(
            do_recovery,
            |step| disc_spread.disc_spread_factors[step] * haz_grid.survivals[step],
            |_, cash_factor| cash_factor,
            |step, cash_factor| {
                Ok(cash_factor
                    * recovery_pv(
                        disc_spread.log_interval_discounts[step],
                        haz_grid.step_intensities[step],
                        self.step_outstanding[step],
                        recovery,
                    )?)
            },
        )
    }

    fn eval_fixed_haz_spread(
        &self,
        haz_spread: &PreparedHazardSpreadGrid,
        disc_grid: &PreparedDiscountGrid,
    ) -> Result<f64> {
        let recovery = haz_spread.recovery_rate;
        let do_recovery = self.has_active_recovery && recovery > 0.0;
        self.eval_step_loop(
            do_recovery,
            |step| disc_grid.dfs[step] * haz_spread.haz_spread_factors[step],
            |_, cash_factor| cash_factor,
            |step, cash_factor| {
                Ok(cash_factor
                    * recovery_pv(
                        disc_grid.log_df_diffs[step] - haz_spread.spread_dt_steps[step],
                        haz_spread.step_intensities[step],
                        self.step_outstanding[step],
                        recovery,
                    )?)
            },
        )
    }

    fn eval_fixed_pair_varying_spread(
        &self,
        pair: &PreparedSpreadPairGrid,
        spread: f64,
    ) -> Result<f64> {
        let do_recovery = self.has_active_recovery && pair.recovery_rate > 0.0;
        self.eval_step_loop(
            do_recovery,
            |step| (-spread * self.times[step]).exp(),
            |step, spread_discount| pair.base_cash_factors[step] * spread_discount,
            |step, spread_discount| {
                Ok(pair.base_cash_factors[step]
                    * spread_discount
                    * recovery_pv(
                        pair.base_log_df_diffs[step] - spread * self.dt_steps[step],
                        pair.step_intensities[step],
                        self.step_outstanding[step],
                        pair.recovery_rate,
                    )?)
            },
        )
    }

    fn eval_direct(
        &self,
        disc_grid: &PreparedDiscountGrid,
        haz_grid: &PreparedHazardGrid,
        spread: f64,
    ) -> Result<f64> {
        let recovery = haz_grid.recovery_rate;
        let do_recovery = self.has_active_recovery && recovery > 0.0;
        self.eval_step_loop(
            do_recovery,
            |step| {
                disc_grid.dfs[step] * haz_grid.survivals[step] * (-spread * self.times[step]).exp()
            },
            |_, cash_factor| cash_factor,
            |step, cash_factor| {
                Ok(cash_factor
                    * recovery_pv(
                        disc_grid.log_df_diffs[step] - spread * self.dt_steps[step],
                        haz_grid.step_intensities[step],
                        self.step_outstanding[step],
                        recovery,
                    )?)
            },
        )
    }
}

#[cfg(test)]
#[path = "tests/hazard.rs"]
mod tests;
