//! Deterministic single-path revolving-credit pricing.

use super::unified::RevolvingCreditPricer;
use crate::revolving_credit::cashflow_engine::{
    CashflowEngine, PathAwareCashflowSchedule, ThreeFactorPathData,
};
use crate::revolving_credit::types::{DrawRepaySpec, RevolvingCredit};
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::CFKind;
#[cfg(test)]
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::dates::{Date, DateExt, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;

/// Evaluate `φ(z) = -expm1(-z) / z` with `φ(0) = 1` for `z >= 0` (Record 11 §8).
#[inline]
fn phi_expm1(z: f64) -> f64 {
    if z == 0.0 { 1.0 } else { -(-z).exp_m1() / z }
}

/// Evaluate piecewise-linear spread intensity `λ(t) = s(t) / (1 - R)` at `t`.
fn linear_spread_at(spreads: &[f64], times: &[f64], t: f64) -> Result<f64> {
    if times.len() < 2 || spreads.len() != times.len() {
        return Err(finstack_quant_core::Error::Validation(
            "revolving-credit spread path requires at least 2 aligned points".into(),
        ));
    }
    if t <= times[0] {
        return Ok(spreads[0]);
    }
    let last = times.len() - 1;
    if t > times[last] + crate::revolving_credit::INTERPOLATION_TOLERANCE {
        return Err(finstack_quant_core::Error::Validation(format!(
            "revolving-credit spread path does not cover time {t}"
        )));
    }
    if t >= times[last] {
        return Ok(spreads[last]);
    }
    let idx = times.partition_point(|&tp| tp <= t);
    let i = idx.saturating_sub(1);
    let t0 = times[i];
    let t1 = times[i + 1];
    let w = (t - t0) / (t1 - t0);
    Ok(spreads[i] + w * (spreads[i + 1] - spreads[i]))
}

/// Exact integral of the piecewise-linear hazard intensity `λ(u) = s(u) / (1 - R)`
/// over `[t_a, t_b]` (Record 11 §7). Never linearly interpolates cumulative hazard.
pub(crate) fn integrated_spread_hazard_between(
    credit_spreads: &[f64],
    time_points: &[f64],
    recovery_rate: f64,
    t_a: f64,
    t_b: f64,
) -> Result<f64> {
    if !(0.0..1.0).contains(&recovery_rate) {
        return Err(finstack_quant_core::Error::Validation(
            "revolving-credit spread conversion requires recovery_rate in [0, 1)".into(),
        ));
    }
    if time_points.len() < 2 || credit_spreads.len() != time_points.len() {
        return Err(finstack_quant_core::Error::Validation(
            "revolving-credit spread path requires at least 2 aligned points".into(),
        ));
    }
    if t_b <= t_a {
        return Ok(0.0);
    }
    let t_max = *time_points
        .last()
        .ok_or(finstack_quant_core::InputError::TooFewPoints)?;
    if t_b > t_max + crate::revolving_credit::INTERPOLATION_TOLERANCE {
        return Err(finstack_quant_core::Error::Validation(format!(
            "revolving-credit spread path does not cover time {t_b}"
        )));
    }
    let lgd = 1.0 - recovery_rate;
    let a = t_a.max(time_points[0]);
    let b = t_b.min(t_max);
    if b <= a {
        return Ok(0.0);
    }
    let mut integral = 0.0;
    for i in 0..(time_points.len() - 1) {
        let seg_start = time_points[i].max(a);
        let seg_end = time_points[i + 1].min(b);
        if seg_end <= seg_start {
            continue;
        }
        let s_start = linear_spread_at(credit_spreads, time_points, seg_start)?;
        let s_end = linear_spread_at(credit_spreads, time_points, seg_end)?;
        integral += 0.5 * (s_start + s_end) / lgd * (seg_end - seg_start);
    }
    Ok(integral)
}

/// Rec 12 §10 tagged-exposure pool `B` accumulator for draw spread attribution.
///
/// Tracks funded balance `D` and tagged spread-dollar pool `B` across right-endpoint
/// funding phases: each discretionary draw `d` at widening `Δs = s_draw - s_anchor`
/// adds `d * Δs` to `B`, and each repayment `r` scales `B *= (D - r) / D`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TaggedExposurePool {
    drawn: f64,
    tagged_b: f64,
}

impl TaggedExposurePool {
    pub(crate) fn new(initial_drawn: f64) -> Self {
        Self {
            drawn: initial_drawn,
            tagged_b: 0.0,
        }
    }

    pub(crate) fn tagged_exposure(&self) -> f64 {
        self.tagged_b
    }

    pub(crate) fn apply_draw(&mut self, draw_amt: f64, widening: f64) {
        if draw_amt > 0.0 {
            self.tagged_b += draw_amt * widening;
            self.drawn += draw_amt;
        }
    }

    pub(crate) fn apply_repay(&mut self, repay_amt: f64) {
        if repay_amt > 0.0 {
            if self.drawn <= 0.0 || repay_amt >= self.drawn {
                self.tagged_b = 0.0;
                self.drawn = 0.0;
            } else {
                self.tagged_b *= (self.drawn - repay_amt) / self.drawn;
                self.drawn -= repay_amt;
            }
        }
    }
}

/// Core Rec 12 §10 tagged-exposure pool `B` evaluator for draw spread attribution tests.
#[cfg(test)]
pub(crate) fn compute_tagged_draw_spread_attribution(
    initial_drawn: f64,
    slices: &[(f64, f64, f64, f64, f64)],
) -> f64 {
    // Each slice tuple is `(dt, weight, draw_amount, widening, repayment_amount)`
    // where `draw_amount` / `repayment_amount` apply at the START of the slice
    // (before accruing `B * dt` over the slice) and `weight = DF(pay) * SP(pay)`.
    let mut pool = TaggedExposurePool::new(initial_drawn);
    let mut incremental_pv = 0.0;
    for &(dt, weight, draw_amt, widening, repay_amt) in slices {
        pool.apply_draw(draw_amt, widening);
        pool.apply_repay(repay_amt);
        incremental_pv += pool.tagged_exposure() * dt * weight;
    }
    -incremental_pv
}

impl RevolvingCreditPricer {
    /// Price one deterministic or MC path.
    ///
    /// Discounts scheduled cashflows with survival weights (static hazard or
    /// pathwise credit) using direct local integrated hazard (Record 11 §7)
    /// and exact open-window default integration (Record 11 §8).
    ///
    /// # Arguments
    ///
    /// * `facility` - Revolving credit facility being valued.
    /// * `market` - Curves and optional hazard used for discounting and survival.
    /// * `as_of` - Valuation date; survival is conditioned on this date.
    /// * `path_schedule` - Contractual or path-generated cashflows plus optional
    ///   3-factor path data. The caller retains the full schedule and factor state.
    ///
    /// # Returns
    ///
    /// Present value and draw spread attribution, respectively, in commitment currency.
    pub fn price_single_path(
        facility: &RevolvingCredit,
        market: &MarketContext,
        as_of: Date,
        path_schedule: &PathAwareCashflowSchedule,
    ) -> Result<(Money, Money)> {
        Self::price_single_path_mode(facility, market, as_of, path_schedule, true)
    }

    /// Price one deterministic or MC path, optionally stripping default and
    /// survival discounting while keeping the simulated cashflow schedule and
    /// rate/bank-discount paths identical.
    pub(super) fn price_single_path_mode(
        facility: &RevolvingCredit,
        market: &MarketContext,
        as_of: Date,
        path_schedule: &PathAwareCashflowSchedule,
        include_credit: bool,
    ) -> Result<(Money, Money)> {
        let (pv, draw_spread_attribution) = Self::price_single_path_mode_raw(
            facility,
            market,
            as_of,
            path_schedule,
            include_credit,
        )?;
        let currency = facility.commitment.currency();
        Ok((
            Money::from_model_value(pv, currency)?,
            Money::from_model_value(draw_spread_attribution, currency)?,
        ))
    }

    /// Unrounded `f64` single-path valuation and draw spread attribution.
    pub(super) fn price_single_path_mode_raw(
        facility: &RevolvingCredit,
        market: &MarketContext,
        as_of: Date,
        path_schedule: &PathAwareCashflowSchedule,
        include_credit: bool,
    ) -> Result<(f64, f64)> {
        let disc_curve = market.get_discount(&facility.discount_curve_id)?;

        // Credit authority resolution (Record 11 §5):
        // - Spread Driven: stochastic facility with explicit `mc_config`
        //   (uses pathwise credit_spread_path).
        // - Frozen Hazard: deterministic facility with `credit_curve_id`, OR
        //   stochastic facility with `mc_config: None` and `credit_curve_id: Some`.
        // - No Default: `!include_credit`, OR no `credit_curve_id` and no `mc_config`.
        let uses_spread_driven = include_credit
            && path_schedule.path_data.is_some()
            && match &facility.draw_repay_spec {
                DrawRepaySpec::Stochastic(spec) => spec.mc_config.is_some(),
                DrawRepaySpec::Deterministic(_) => true,
            };
        let spread_path = uses_spread_driven
            .then_some(path_schedule.path_data.as_ref())
            .flatten();
        let active_hazard = if include_credit && spread_path.is_none() {
            facility
                .credit_curve_id
                .as_ref()
                .map(|id| market.get_hazard(id.as_str()))
                .transpose()?
        } else {
            None
        };

        let simulation_anchor = as_of.max(facility.issue_date);
        let spread_anchor_time = crate::revolving_credit::MC_CLOCK_DAY_COUNT.year_fraction(
            facility.issue_date,
            simulation_anchor,
            DayCountContext::default(),
        )?;

        // Direct local integrated hazard J(d_a, d_b) with zero division by S(as_of) (Record 11 §7).
        let local_hazard = |d_a: Date, d_b: Date| -> Result<f64> {
            if d_b <= d_a {
                return Ok(0.0);
            }
            if let Some(path_data) = spread_path {
                let t_a = if d_a <= simulation_anchor {
                    spread_anchor_time
                } else {
                    crate::revolving_credit::MC_CLOCK_DAY_COUNT.year_fraction(
                        facility.issue_date,
                        d_a,
                        DayCountContext::default(),
                    )?
                };
                let t_b = if d_b <= simulation_anchor {
                    spread_anchor_time
                } else {
                    crate::revolving_credit::MC_CLOCK_DAY_COUNT.year_fraction(
                        facility.issue_date,
                        d_b,
                        DayCountContext::default(),
                    )?
                };
                if t_b <= t_a {
                    return Ok(0.0);
                }
                let t_max = *path_data
                    .time_points
                    .last()
                    .ok_or(finstack_quant_core::InputError::TooFewPoints)?;
                if t_b > t_max + crate::revolving_credit::INTERPOLATION_TOLERANCE {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "revolving-credit spread path does not cover cashflow date {d_b}"
                    )));
                }
                integrated_spread_hazard_between(
                    &path_data.credit_spread_path,
                    &path_data.time_points,
                    facility.recovery_rate,
                    t_a,
                    t_b,
                )
            } else if let Some(hazard) = active_hazard.as_ref() {
                hazard.integrated_hazard_between_dates(d_a, d_b)
            } else {
                Ok(0.0)
            }
        };

        let path_discounts = path_schedule
            .path_data
            .as_ref()
            .and_then(|p| p.bank_discounts.as_deref());
        let df_asof_to = |date: Date| -> Result<f64> {
            if let Some(points) = path_discounts {
                let index = points
                    .binary_search_by_key(&date, |point| point.0)
                    .map_err(|_| {
                        finstack_quant_core::Error::Validation(format!(
                            "missing fitted bank discount at {date}"
                        ))
                    })?;
                Ok(points[index].1)
            } else {
                disc_curve.df_between_dates(as_of, date)
            }
        };

        // Discount every scheduled cashflow (including single-source-of-truth upfront fee
        // emitted by CashflowEngine; Record 10 §7) using `DF(as_of, t) * exp(-J(as_of, t))`.
        let mut total_pv = finstack_quant_core::math::summation::NeumaierAccumulator::default();
        for cf in path_schedule.schedule.get_flows() {
            let cf_date = cf.get_date();
            if cf_date < as_of {
                continue;
            }
            let df = df_asof_to(cf_date)?;
            let j_t = local_hazard(as_of, cf_date)?;
            let survival = (-j_t).exp();
            total_pv.add(cf.get_amount().amount() * df * survival)?;
        }

        // Default leg PV — exact analytic constant-equivalent hazard and log-linear
        // discount bridge on exposure-constant open windows (Record 11 §8):
        //
        //   PV_def(a, b) = K * H * exp(max(G_a, G_b)) * φ(|Δlog D - H|)
        //
        // where `K = R * N + (R - 1) * (q_U * U + q_L * L)`, `H = J(a, b)`,
        // `G_i = log D(V, i) - J(V, i)`, and `φ(z) = -expm1(-z) / z` (`φ(0) = 1`).
        // Extends past legal maturity through any pending principal payment date
        // with `N = N_pending`, `U = 0`, `L = 0`.
        let lc_leq = facility.lc.as_ref().map_or(0.0, |lc| lc.leq);
        let integration_start = as_of.max(facility.issue_date);
        if (spread_path.is_some() || active_hazard.is_some())
            && (facility.recovery_rate > 0.0 || facility.leq > 0.0 || lc_leq > 0.0)
        {
            let future_grid = Self::build_recovery_grid(
                facility,
                integration_start,
                path_schedule
                    .path_data
                    .as_ref()
                    .map(|p| p.payment_dates.as_slice()),
            )?;

            if !future_grid.is_empty() {
                let balances = path_schedule.schedule.outstanding_by_date()?;
                let opening_balance = path_schedule
                    .schedule
                    .get_opening()
                    .map_or(facility.drawn, |o| o.balance);
                let pending_principal_at = |date: Date| -> f64 {
                    path_schedule
                        .schedule
                        .get_flows()
                        .iter()
                        .filter(|cf| {
                            cf.get_kind() == CFKind::Notional
                                && cf.get_amount().amount() > 0.0
                                && cf.get_date() > date
                                && cf.get_balance_date().is_some_and(|bd| bd <= date)
                        })
                        .map(|cf| cf.get_amount().amount())
                        .sum()
                };

                let mut prev_date = integration_start;
                let mut j_prev = local_hazard(as_of, prev_date)?;
                let mut log_df_prev = df_asof_to(prev_date)?.ln();

                for &curr_date in &future_grid {
                    let h = local_hazard(prev_date, curr_date)?;
                    let j_curr = j_prev + h;
                    let log_df_curr = df_asof_to(curr_date)?.ln();

                    if h > 0.0 {
                        // Open-window stock is after the left phase `prev_date`
                        // and before the right event `curr_date`.
                        let k_default = if prev_date < facility.maturity {
                            let drawn = if prev_date == facility.issue_date
                                && facility.issue_date > as_of
                            {
                                facility.drawn.amount()
                            } else {
                                crate::balance_path::balance_on(
                                    &balances,
                                    prev_date,
                                    opening_balance,
                                )
                                .amount()
                            };
                            let pending = pending_principal_at(prev_date);
                            let n_exposed = drawn + pending;
                            let lc_amt = facility.lc_outstanding_at(prev_date)?.amount();
                            let undrawn =
                                (facility.effective_limit_at(prev_date).amount() - drawn - lc_amt)
                                    .max(0.0);
                            let lc_draw = lc_leq * lc_amt;
                            facility.recovery_rate * n_exposed
                                + (facility.recovery_rate - 1.0)
                                    * (facility.leq * undrawn + lc_draw)
                        } else {
                            // Post-maturity pending clean principal awaiting settlement.
                            let n_pending = pending_principal_at(prev_date);
                            facility.recovery_rate * n_pending
                        };

                        if k_default != 0.0 {
                            let g_a = log_df_prev - j_prev;
                            let g_b = log_df_curr - j_curr;
                            let d_log_d = log_df_curr - log_df_prev;
                            let z = (d_log_d - h).abs();
                            let contribution = k_default * h * g_a.max(g_b).exp() * phi_expm1(z);
                            total_pv.add(contribution)?;
                        }
                    }

                    prev_date = curr_date;
                    j_prev = j_curr;
                    log_df_prev = log_df_curr;
                }
            }
        }

        let draw_spread_attribution = match path_schedule.path_data.as_ref() {
            Some(path_data) if facility.is_stochastic() && include_credit => {
                Self::path_draw_spread_attribution(
                    facility,
                    as_of,
                    path_schedule,
                    path_data,
                    &df_asof_to,
                    &local_hazard,
                )?
            }
            _ => 0.0,
        };

        Ok((total_pv.get_total()?, draw_spread_attribution))
    }

    /// Tagged-exposure draw spread attribution on one simulated path (Record 12 §10).
    ///
    /// Maintains a tagged spread exposure pool `B` starting at zero:
    /// - Each qualifying discretionary modeled draw `d` adds `d * (s_draw - s_anchor)` to `B`.
    /// - Each repayment `r` from pre-phase funded stock `D > 0` scales `B *= (D - r) / D`
    ///   (clearing `B` exactly upon full retirement).
    /// - Each original coupon slice accrues `B * dt`, discounted and survival-weighted
    ///   once at the period's actual payable date.
    /// - Returns the negative of the incremental PV (negative when spreads widen).
    fn path_draw_spread_attribution(
        facility: &RevolvingCredit,
        as_of: Date,
        path_schedule: &PathAwareCashflowSchedule,
        path_data: &ThreeFactorPathData,
        df_asof_to: &dyn Fn(Date) -> Result<f64>,
        local_hazard: &dyn Fn(Date, Date) -> Result<f64>,
    ) -> Result<f64> {
        let dates = &path_data.payment_dates;
        let n = dates.len();
        if n < 2 || path_data.utilization_path.len() != n || path_data.credit_spread_path.len() != n
        {
            return Ok(0.0);
        }
        let simulation_anchor = as_of.max(facility.issue_date);
        let anchor_index = dates
            .iter()
            .rposition(|&d| d <= simulation_anchor)
            .unwrap_or(0);
        let spread_0 = path_data.credit_spread_path[anchor_index];

        // If every spread observation equals the anchor spread, no spread
        // widening or narrowing occurred along this path.
        if path_data
            .credit_spread_path
            .iter()
            .all(|&s| (s - spread_0).abs() == 0.0)
        {
            return Ok(0.0);
        }

        // Index dated principal movements strictly after `simulation_anchor` and
        // strictly before `facility.maturity` from the canonical path schedule.
        // Discretionary draws are `CFKind::Notional` with positive principal delta;
        // repayments are `CFKind::Notional` or `CFKind::PrePayment` with negative delta.
        let mut draws_by_date: std::collections::BTreeMap<Date, f64> =
            std::collections::BTreeMap::new();
        let mut repays_by_date: std::collections::BTreeMap<Date, f64> =
            std::collections::BTreeMap::new();
        for cf in path_schedule.schedule.get_flows() {
            let Some(bdate) = cf.get_balance_date() else {
                continue;
            };
            if bdate <= simulation_anchor || bdate >= facility.maturity {
                continue;
            }
            let Some(delta) = cf.get_principal_delta() else {
                continue;
            };
            let amt = delta.amount();
            if amt > 0.0 && cf.get_kind() == CFKind::Notional {
                *draws_by_date.entry(bdate).or_default() += amt;
            } else if amt < 0.0 && matches!(cf.get_kind(), CFKind::Notional | CFKind::PrePayment) {
                *repays_by_date.entry(bdate).or_default() += -amt;
            }
        }
        if draws_by_date.is_empty() {
            return Ok(0.0);
        }

        let periods =
            crate::revolving_credit::schedule_projection::build_payment_periods(facility)?;
        let spread_at = |date: Date| -> f64 {
            match dates.binary_search(&date) {
                Ok(idx) => path_data.credit_spread_path[idx],
                Err(idx) => path_data.credit_spread_path[idx.saturating_sub(1)],
            }
        };

        let initial_drawn = path_schedule
            .schedule
            .get_opening()
            .map_or(facility.drawn.amount(), |o| o.balance.amount());
        let mut pool = TaggedExposurePool::new(initial_drawn);
        let mut incremental_pv = 0.0;

        for period in &periods {
            let period_start = period.get_accrual_start();
            let period_end = period.get_accrual_end();
            let payment_date = period.get_payment_date();
            let ctx = crate::revolving_credit::schedule_projection::accrual_context(
                facility.day_count,
                facility.frequency,
                (period_start, period_end),
            );
            let Ok(idx_start) = dates.binary_search(&period_start) else {
                continue;
            };
            let Ok(idx_end) = dates.binary_search(&period_end) else {
                continue;
            };

            let mut period_cash = 0.0;
            for k in idx_start..idx_end {
                let sub_start = dates[k];
                let sub_end = dates[k + 1];
                let sub_dt = facility.day_count.year_fraction(sub_start, sub_end, ctx)?;
                // Held tagged exposure `B` accrues over `[sub_start, sub_end)`.
                period_cash += pool.tagged_exposure() * sub_dt;

                // Apply any right-endpoint draw then repayment on `sub_end`.
                if let Some(&d_amt) = draws_by_date.get(&sub_end) {
                    let widening = spread_at(sub_end) - spread_0;
                    pool.apply_draw(d_amt, widening);
                }
                if let Some(&r_amt) = repays_by_date.get(&sub_end) {
                    pool.apply_repay(r_amt);
                }
            }

            if payment_date > as_of && period_cash != 0.0 {
                let df = df_asof_to(payment_date)?;
                let sp = (-local_hazard(as_of, payment_date)?).exp();
                incremental_pv += period_cash * df * sp;
            }
        }

        Ok(-incremental_pv)
    }

    /// Price a deterministic facility by generating its contractual schedule.
    pub(crate) fn price_deterministic(
        facility: &RevolvingCredit,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Money> {
        let pv = Self::price_deterministic_raw(facility, market, as_of)?;
        Money::from_model_value(pv, facility.commitment.currency())
    }

    /// Unrounded `f64` deterministic facility PV without intermediate `Money` rounding.
    pub(crate) fn price_deterministic_raw(
        facility: &RevolvingCredit,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        let schedule = CashflowEngine::deterministic(
            facility,
            market,
            as_of,
            &crate::loan_terms::LoanScheduleAdjustments::default(),
        )?;
        let (pv, _) = Self::price_single_path_mode_raw(facility, market, as_of, &schedule, true)?;
        Ok(pv)
    }

    /// Exact dynamic survival probabilities from `issue_date` to `cashflow_dates`
    /// by integrating the piecewise-linear spread intensity `s(t) / (1 - R)`
    /// (Record 11 §7). Never linearly interpolates cumulative hazard.
    #[cfg(test)]
    pub(crate) fn compute_dynamic_survival_at_dates(
        credit_spreads: &[f64],
        time_points: &[f64],
        cashflow_dates: &[Date],
        recovery_rate: f64,
        issue_date: Date,
        day_count: DayCount,
    ) -> Result<Vec<f64>> {
        if !(0.0..1.0).contains(&recovery_rate) {
            return Err(finstack_quant_core::Error::Validation(
                "revolving-credit spread conversion requires recovery_rate in [0, 1)".into(),
            ));
        }
        let t_max = *time_points
            .last()
            .ok_or(finstack_quant_core::InputError::TooFewPoints)?;
        let mut survival_probs = Vec::with_capacity(cashflow_dates.len());
        for &cf_date in cashflow_dates {
            if cf_date <= issue_date {
                survival_probs.push(1.0);
                continue;
            }
            let t_cf = day_count.year_fraction(issue_date, cf_date, DayCountContext::default())?;
            if t_cf > t_max + crate::revolving_credit::INTERPOLATION_TOLERANCE {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "revolving-credit spread path does not cover cashflow date {cf_date}"
                )));
            }
            let hazard_at_cf = integrated_spread_hazard_between(
                credit_spreads,
                time_points,
                recovery_rate,
                time_points[0],
                t_cf,
            )?;
            survival_probs.push((-hazard_at_cf).exp());
        }
        Ok(survival_probs)
    }

    /// Build a monthly-or-finer grid for recovery leg integration.
    ///
    /// Merges monthly dates with payment dates, observation dates, and
    /// deterministic draw/repay/step event dates, extending past legal maturity
    /// through the final adjusted payment date for pending post-maturity cash
    /// recovery (Record 11 §8).
    ///
    /// # Arguments
    ///
    /// * `facility` - Facility whose maturity, payments, and events bound recovery integration.
    /// * `as_of` - Starting date of the live recovery integration interval.
    /// * `observation_dates` - Optional path observation dates to include in the recovery grid.
    pub(super) fn build_recovery_grid(
        facility: &RevolvingCredit,
        as_of: Date,
        observation_dates: Option<&[Date]>,
    ) -> Result<Vec<Date>> {
        use std::collections::BTreeSet;
        let mut dates = BTreeSet::new();

        let periods =
            crate::revolving_credit::schedule_projection::build_payment_periods(facility)?;
        let terminal_payment = periods
            .last()
            .map_or(facility.maturity, |p| p.get_payment_date());
        let end_date = facility.maturity.max(terminal_payment);

        // Seed with observation / payment dates
        if let Some(observations) = observation_dates {
            dates.extend(observations.iter().copied());
        } else {
            dates.extend(periods.iter().map(|p| p.get_accrual_end()));
            dates.extend(periods.iter().map(|p| p.get_payment_date()));
        }

        // Seed with deterministic draw/repay event dates (exposure jumps)
        if let DrawRepaySpec::Deterministic(ref events) = facility.draw_repay_spec {
            dates.extend(events.iter().map(|e| e.date));
        }

        dates.extend(facility.commitment_steps.iter().map(|event| event.date));
        if let Some(bb) = &facility.borrowing_base {
            dates.extend(bb.step_dates(facility.issue_date));
        }
        if let Some(lc) = &facility.lc {
            dates.extend(lc.events.iter().map(|event| event.date));
        }
        let mut d = as_of.add_months(1)?;
        while d < end_date {
            dates.insert(d);
            d = d.add_months(1)?;
        }
        dates.insert(facility.maturity);
        dates.insert(end_date);

        Ok(dates
            .into_iter()
            .filter(|&d| d > as_of && d <= end_date)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::{compute_tagged_draw_spread_attribution, integrated_spread_hazard_between};

    /// Record 12 §10: opening 60, draw 40 at +200bp, Q1 dt=0.25 w=0.96, repay 30,
    /// Q2 dt=0.25 w=0.90 => tagged-pool attribution is `-0.318` (not `-0.372`).
    #[test]
    fn tagged_exposure_pool_scales_proportionally_on_repayment() {
        let attribution = compute_tagged_draw_spread_attribution(
            60.0,
            &[(0.25, 0.96, 40.0, 0.02, 0.0), (0.25, 0.90, 0.0, 0.0, 30.0)],
        );
        let expected = -318.0 / 1_000.0;
        assert!(
            (attribution - expected).abs() < 1e-12,
            "expected {expected}, got {attribution}"
        );
    }

    /// Record 11 §7: piecewise-linear intensity `0 -> 0.08` over `[0, 1]` integrates
    /// to `0.01` on `[0, 0.5]`, `0.03` on `[0.5, 1]`, and `0.04` on `[0, 1]`.
    #[test]
    fn integrated_spread_hazard_uses_exact_trapezoid_not_cumulative_lerp() {
        // recovery = 0.4 => 1 - R = 0.6 => s(t) = 0.6 * lambda(t)
        let spreads = [0.0, 0.048];
        let times = [0.0, 1.0];
        let h_half =
            integrated_spread_hazard_between(&spreads, &times, 0.4, 0.0, 0.5).expect("half");
        let h_full =
            integrated_spread_hazard_between(&spreads, &times, 0.4, 0.0, 1.0).expect("full");
        let h_second =
            integrated_spread_hazard_between(&spreads, &times, 0.4, 0.5, 1.0).expect("second");
        assert!((h_half - 0.01).abs() < 1e-12, "expected 0.01, got {h_half}");
        assert!((h_full - 0.04).abs() < 1e-12, "expected 0.04, got {h_full}");
        assert!(
            (h_second - 0.03).abs() < 1e-12,
            "expected 0.03, got {h_second}"
        );
    }
}
