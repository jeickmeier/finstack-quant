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
//!   payment date and treats `tree_steps` as a minimum resolution.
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

use crate::rates_credit::{build_daily_bond_rates_credit_targets, frp_from_integrated_hazard};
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
    price_with_components(bond, market, as_of, spread, |_, _, _, _| Ok(()))
}

// The observer receives each day's cash factor and survival plus the recovery
// attributed to defaults during the interval ending on that day.
pub(crate) fn price_with_components(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    spread: f64,
    mut observe: impl FnMut(Date, f64, f64, f64) -> Result<()>,
) -> Result<f64> {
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
    let (flows, schedule) = build_schedules(bond, market, as_of)?;
    let Some(final_payment_date) = schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_date() > as_of && flow.get_kind().is_cash_settlement())
        .map(|flow| flow.get_date())
        .max()
    else {
        return Ok(0.0);
    };
    let minimum_steps = bond
        .instrument_pricing_overrides
        .model_config
        .tree_steps
        .unwrap_or(1);
    let targets = build_daily_bond_rates_credit_targets(
        disc.as_ref(),
        hazard.as_ref(),
        as_of,
        final_payment_date,
        minimum_steps,
    )?;
    let steps = targets.times.len() - 1;
    let span_days = usize::try_from((final_payment_date - as_of).whole_days()).map_err(|_| {
        finstack_quant_core::Error::Validation(
            "hazard bond payment horizon exceeds supported grid size".to_string(),
        )
    })?;
    let substeps_per_day = steps / span_days;

    let mut remaining_cash = flows.into_iter().peekable();

    // `outstanding_by_date` is the canonical after-event balance replay;
    // it includes historical and future amortization, PIK, draws, and
    // repayments in schedule order.
    let outstanding_path = crate::bond::pricing::settlement::recovery_principal_path(&schedule)?;
    let mut outstanding = schedule.get_notional().initial.amount();
    let mut balance_cursor = 0;
    while balance_cursor < outstanding_path.len() && outstanding_path[balance_cursor].0 <= as_of {
        outstanding = outstanding_path[balance_cursor].1.amount();
        balance_cursor += 1;
    }

    let recovery = targets.recovery_rate;
    let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::default();
    let mut daily_recovery = finstack_quant_core::math::summation::NeumaierAccumulator::default();
    let mut step_intensity = 0.0;
    for step in 0..=steps {
        let spread_discount = (-spread * targets.times[step]).exp();
        let survival = targets.survival_probabilities[step];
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
            step_intensity = hazard
                .integrated_hazard_between_dates(date, date + time::Duration::DAY)?
                / substeps_per_day as f64;
        }

        // Opening face on the schedule is funded only at issuance. Position
        // direction is applied to the complete claim by the portfolio owner.
        if date >= bond.issue_date && recovery > 0.0 && outstanding != 0.0 {
            let log_interval_discount = targets.discount_factors[step + 1].ln()
                - targets.discount_factors[step].ln()
                - spread * (targets.times[step + 1] - targets.times[step]);
            let recovery_pv = cash_factor
                * recovery
                * outstanding
                * frp_from_integrated_hazard(log_interval_discount, step_intensity);
            pv.add(recovery_pv)?;
            daily_recovery.add(recovery_pv)?;
        }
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
    base_recovery_factors: Vec<f64>,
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
        reject_embedded_options(bond)?;
        let _ = market.get_discount(&bond.discount_curve_id)?;
        let _ = require_hazard_curve(bond, market)?;
        let floating_forward_snapshot = if let Some(spec) = bond.cashflow_spec.floating_rate_spec()
        {
            let fwd = market.get_forward(&spec.forward_curve_id)?;
            Some((spec.forward_curve_id.clone(), fwd))
        } else {
            None
        };

        let (flows, schedule) = build_schedules(bond, market, as_of)?;
        let Some(final_payment_date) = schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_date() > as_of && flow.get_kind().is_cash_settlement())
            .map(|flow| flow.get_date())
            .max()
        else {
            return Ok(Self {
                bond: bond.clone(),
                as_of,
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

        let minimum_steps = bond
            .instrument_pricing_overrides
            .model_config
            .tree_steps
            .unwrap_or(1);
        if minimum_steps == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "rates-credit calibration requires at least one requested step".to_string(),
            ));
        }
        let span_days_raw = (final_payment_date - as_of).whole_days();
        if span_days_raw <= 0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "rates-credit bond horizon date {final_payment_date} must be after origin {as_of}"
            )));
        }
        let span_days = usize::try_from(span_days_raw).map_err(|_| {
            finstack_quant_core::Error::Validation(
                "hazard bond payment horizon exceeds supported grid size".to_string(),
            )
        })?;
        let substeps_per_day = minimum_steps.div_ceil(span_days).max(1);
        let steps = span_days.checked_mul(substeps_per_day).ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "rates-credit bond grid step count overflow".to_string(),
            )
        })?;
        let horizon = span_days_raw as f64 / 365.0;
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
        let mut outstanding = schedule.get_notional().initial.amount();
        let mut balance_cursor = 0;
        while balance_cursor < outstanding_path.len() && outstanding_path[balance_cursor].0 <= as_of
        {
            outstanding = outstanding_path[balance_cursor].1.amount();
            balance_cursor += 1;
        }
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
                let active = if date >= bond.issue_date {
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

        let dfs = if self.substeps_per_day == 1 {
            daily_dfs
        } else {
            let mut out = Vec::with_capacity(self.steps + 1);
            let daily_logs: Vec<f64> = daily_dfs.iter().map(|v| v.ln()).collect();
            for step in 0..=self.steps {
                let position = step as f64 / self.substeps_per_day as f64;
                let lower = position.floor() as usize;
                let upper = position.ceil() as usize;
                if lower == upper {
                    out.push(daily_dfs[lower]);
                } else {
                    let w = position - lower as f64;
                    out.push(((1.0 - w) * daily_logs[lower] + w * daily_logs[upper]).exp());
                }
            }
            out
        };

        let mut log_df_diffs = Vec::with_capacity(self.steps);
        let mut prev_log = dfs[0].ln();
        for &df in &dfs[1..] {
            let next_log = df.ln();
            log_df_diffs.push(next_log - prev_log);
            prev_log = next_log;
        }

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
                let mut cur_surv = 1.0_f64;
                let mut last_dh_bits = u64::MAX;
                let mut last_exp = 1.0_f64;
                for day in 0..span {
                    let t1 = (base_days + day as f64) / denom;
                    let t2 = (base_days + (day + 1) as f64) / denom;
                    while seg < knots.len() && knots[seg] <= t1 {
                        seg += 1;
                    }
                    let in_single = seg >= knots.len() || t2 <= knots[seg];
                    if in_single {
                        let lam = lambdas[seg.min(lambdas.len() - 1)];
                        let dh = lam * (t2 - t1);
                        cum_h.add(dh)?;
                        daily_hazards.push(dh);
                        let dh_bits = dh.to_bits();
                        let exp_neg_dh = if dh_bits == last_dh_bits {
                            last_exp
                        } else {
                            let v = (-dh).exp();
                            last_dh_bits = dh_bits;
                            last_exp = v;
                            v
                        };
                        cur_surv *= exp_neg_dh;
                        daily_surv.push(cur_surv);
                    } else {
                        let dh = hazard.integrated_hazard(t1, t2)?;
                        cum_h.add(dh)?;
                        daily_hazards.push(dh);
                        cur_surv = (-cum_h.get_total()?).exp();
                        daily_surv.push(cur_surv);
                    }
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
                let mut acc = 0.0;
                let mut out = Vec::with_capacity(span + 1);
                out.push(0.0);
                for &dh in &daily_hazards {
                    acc += dh;
                    out.push(acc);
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

    fn get_discount_grid(&self, disc: Arc<DiscountCurve>) -> Result<Arc<PreparedDiscountGrid>> {
        {
            let guard = match self.cache.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            if let Some(cached) = &guard.discount
                && Arc::ptr_eq(&cached.disc, &disc)
            {
                return Ok(Arc::clone(cached));
            }
        }
        let built = self.build_discount_grid(disc)?;
        let mut guard = match self.cache.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        guard.discount = Some(Arc::clone(&built));
        Ok(built)
    }

    fn get_hazard_grid(&self, hazard: Arc<HazardCurve>) -> Result<Arc<PreparedHazardGrid>> {
        {
            let guard = match self.cache.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            if let Some(cached) = &guard.hazard
                && Arc::ptr_eq(&cached.hazard, &hazard)
            {
                return Ok(Arc::clone(cached));
            }
        }
        let built = self.build_hazard_grid(hazard)?;
        let mut guard = match self.cache.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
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
            return price_raw_with_spread(&self.bond, market, self.as_of, spread);
        }

        let disc = market.get_discount(&self.bond.discount_curve_id)?;
        let hazard = require_hazard_curve(&self.bond, market)?;

        // Check fast fixed-(disc, hazard) spread-solving cache, fixed-(disc, spread) CS01 cache,
        // or fixed-(hazard, spread) DV01 cache.
        let spread_bits = spread.to_bits();
        let (cached_disc, cached_haz, cached_disc_spread, cached_haz_spread, cached_spread_pair) = {
            let guard = match self.cache.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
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
            let mut guard = match self.cache.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            guard.spread_pair = Some(Arc::clone(&pair));
            drop(guard);
            return self.eval_fixed_pair_varying_spread(&pair, spread);
        }
        if disc_hit {
            let disc_spread = Arc::new(self.build_disc_spread_grid(&disc_grid, spread));
            let mut guard = match self.cache.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            guard.disc_spread = Some(Arc::clone(&disc_spread));
            drop(guard);
            return self.eval_fixed_disc_spread(&disc_spread, &haz_grid);
        }
        if haz_hit {
            let haz_spread = Arc::new(self.build_haz_spread_grid(&haz_grid, spread));
            let mut guard = match self.cache.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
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
        let base_recovery_factors: Vec<f64> = (0..self.steps)
            .map(|step| {
                if self.has_active_recovery && recovery > 0.0 {
                    base_cash_factors[step] * recovery * self.step_outstanding[step]
                } else {
                    0.0
                }
            })
            .collect();
        PreparedSpreadPairGrid {
            disc: Arc::clone(&disc_grid.disc),
            hazard: Arc::clone(&haz_grid.hazard),
            base_cash_factors,
            base_recovery_factors,
            base_log_df_diffs: disc_grid.log_df_diffs.clone(),
            step_intensities: haz_grid.step_intensities.clone(),
        }
    }

    fn eval_fixed_disc_spread(
        &self,
        disc_spread: &PreparedDiscountSpreadGrid,
        haz_grid: &PreparedHazardGrid,
    ) -> Result<f64> {
        let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::default();
        let mut flow_idx = 0_usize;
        let mut next_flow_step = self
            .flow_step_amounts
            .first()
            .map_or(usize::MAX, |&(s, _)| s);
        let recovery = haz_grid.recovery_rate;
        let do_recovery = self.has_active_recovery && recovery > 0.0;
        for step in 0..=self.steps {
            let cash_factor = disc_spread.disc_spread_factors[step] * haz_grid.survivals[step];
            if step == next_flow_step {
                while flow_idx < self.flow_step_amounts.len()
                    && self.flow_step_amounts[flow_idx].0 == step
                {
                    pv.add(self.flow_step_amounts[flow_idx].1 * cash_factor)?;
                    flow_idx += 1;
                }
                next_flow_step = self
                    .flow_step_amounts
                    .get(flow_idx)
                    .map_or(usize::MAX, |&(s, _)| s);
            }
            if step == self.steps {
                break;
            }
            if do_recovery {
                let outstanding = self.step_outstanding[step];
                if outstanding != 0.0 {
                    let recovery_pv = cash_factor
                        * recovery
                        * outstanding
                        * frp_from_integrated_hazard(
                            disc_spread.log_interval_discounts[step],
                            haz_grid.step_intensities[step],
                        );
                    pv.add(recovery_pv)?;
                }
            }
        }
        pv.get_total()
    }

    fn eval_fixed_haz_spread(
        &self,
        haz_spread: &PreparedHazardSpreadGrid,
        disc_grid: &PreparedDiscountGrid,
    ) -> Result<f64> {
        let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::default();
        let mut flow_idx = 0_usize;
        let mut next_flow_step = self
            .flow_step_amounts
            .first()
            .map_or(usize::MAX, |&(s, _)| s);
        let recovery = haz_spread.recovery_rate;
        let do_recovery = self.has_active_recovery && recovery > 0.0;
        for step in 0..=self.steps {
            let cash_factor = disc_grid.dfs[step] * haz_spread.haz_spread_factors[step];
            if step == next_flow_step {
                while flow_idx < self.flow_step_amounts.len()
                    && self.flow_step_amounts[flow_idx].0 == step
                {
                    pv.add(self.flow_step_amounts[flow_idx].1 * cash_factor)?;
                    flow_idx += 1;
                }
                next_flow_step = self
                    .flow_step_amounts
                    .get(flow_idx)
                    .map_or(usize::MAX, |&(s, _)| s);
            }
            if step == self.steps {
                break;
            }
            if do_recovery {
                let outstanding = self.step_outstanding[step];
                if outstanding != 0.0 {
                    let recovery_pv = cash_factor
                        * recovery
                        * outstanding
                        * frp_from_integrated_hazard(
                            disc_grid.log_df_diffs[step] - haz_spread.spread_dt_steps[step],
                            haz_spread.step_intensities[step],
                        );
                    pv.add(recovery_pv)?;
                }
            }
        }
        pv.get_total()
    }

    fn eval_fixed_pair_varying_spread(
        &self,
        pair: &PreparedSpreadPairGrid,
        spread: f64,
    ) -> Result<f64> {
        let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::default();
        let mut flow_idx = 0_usize;
        let mut next_flow_step = self
            .flow_step_amounts
            .first()
            .map_or(usize::MAX, |&(s, _)| s);
        let do_recovery = self.has_active_recovery && !pair.base_recovery_factors.is_empty();
        for step in 0..=self.steps {
            let spread_discount = (-spread * self.times[step]).exp();
            if step == next_flow_step {
                while flow_idx < self.flow_step_amounts.len()
                    && self.flow_step_amounts[flow_idx].0 == step
                {
                    let cash_factor = pair.base_cash_factors[step] * spread_discount;
                    pv.add(self.flow_step_amounts[flow_idx].1 * cash_factor)?;
                    flow_idx += 1;
                }
                next_flow_step = self
                    .flow_step_amounts
                    .get(flow_idx)
                    .map_or(usize::MAX, |&(s, _)| s);
            }
            if step == self.steps {
                break;
            }
            if do_recovery {
                let base_rec = pair.base_recovery_factors[step];
                if base_rec != 0.0 {
                    let log_interval_discount =
                        pair.base_log_df_diffs[step] - spread * self.dt_steps[step];
                    let recovery_pv = base_rec
                        * spread_discount
                        * frp_from_integrated_hazard(
                            log_interval_discount,
                            pair.step_intensities[step],
                        );
                    pv.add(recovery_pv)?;
                }
            }
        }
        pv.get_total()
    }

    fn eval_direct(
        &self,
        disc_grid: &PreparedDiscountGrid,
        haz_grid: &PreparedHazardGrid,
        spread: f64,
    ) -> Result<f64> {
        let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::default();
        let mut flow_idx = 0_usize;
        let recovery = haz_grid.recovery_rate;
        let do_recovery = self.has_active_recovery && recovery > 0.0;
        for step in 0..=self.steps {
            let spread_discount = (-spread * self.times[step]).exp();
            let cash_factor = disc_grid.dfs[step] * haz_grid.survivals[step] * spread_discount;
            while flow_idx < self.flow_step_amounts.len()
                && self.flow_step_amounts[flow_idx].0 == step
            {
                pv.add(self.flow_step_amounts[flow_idx].1 * cash_factor)?;
                flow_idx += 1;
            }
            if step == self.steps {
                break;
            }
            if do_recovery {
                let outstanding = self.step_outstanding[step];
                if outstanding != 0.0 {
                    let log_interval_discount =
                        disc_grid.log_df_diffs[step] - spread * self.dt_steps[step];
                    let recovery_pv = cash_factor
                        * recovery
                        * outstanding
                        * frp_from_integrated_hazard(
                            log_interval_discount,
                            haz_grid.step_intensities[step],
                        );
                    pv.add(recovery_pv)?;
                }
            }
        }
        pv.get_total()
    }
}

#[cfg(test)]
#[path = "tests/hazard.rs"]
mod tests;
