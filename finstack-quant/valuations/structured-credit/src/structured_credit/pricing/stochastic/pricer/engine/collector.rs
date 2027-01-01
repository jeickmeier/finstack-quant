//! Scenario result aggregation, tranche statistics, and tail-risk metrics.

use crate::structured_credit::types::{StructuredCredit, Tranche, TrancheSeniority};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::stats::OnlineStats;
use finstack_quant_core::money::Money;
use finstack_quant_models::monte_carlo::estimate::independent_estimator_stats;
use finstack_quant_valuations_core::results::structured_credit::{
    StochasticPricingResult, StructuredCreditPricingMode, TranchePricingResult,
};

/// Confidence level of the reported expected shortfall (95% ES) of the deal
/// and per-tranche path losses.
const ES_CONFIDENCE: f64 = 0.95;

pub(super) struct PathScenarioOutput {
    /// Present only for selected physical IDs, merged on the pricing thread.
    pub(super) captured: Option<Box<finstack_quant_models::capture::CapturedPath>>,
    pub(super) deal_pv: f64,
    pub(super) deal_loss: f64,
    pub(super) tranches: Vec<(usize, PathTrancheMetrics)>,
    /// A collateral draw could not be funded somewhere on the path.
    pub(super) unfunded_draws: bool,
    /// Collateral draws funded on the path.
    pub(super) collateral_draws: f64,
    /// Draw spread attribution of the path (sum of the tranche shares).
    pub(super) draw_spread_attribution: f64,
}

#[derive(Clone, Copy, Default)]
pub(super) struct PathTrancheMetrics {
    pub(super) pv: f64,
    pub(super) loss: f64,
    /// Payment-date life in years when this path receives future principal.
    pub(super) wal: Option<f64>,
    /// Present value less the counterfactual (fair draw interest) present value.
    pub(super) option_cost: f64,
}

impl PathTrancheMetrics {
    #[cfg(test)]
    pub(super) fn from_cashflows(
        cashflows: &crate::structured_credit::TrancheCashflows,
        as_of: Date,
        discount_curve: &finstack_quant_core::market_data::term_structures::DiscountCurve,
        selected: Option<&mut super::capture::SelectedScenario<'_>>,
    ) -> Result<Self> {
        Self::from_cashflows_and_draws(cashflows, as_of, discount_curve, selected, None, false)
    }

    pub(super) fn from_cashflows_and_draws(
        cashflows: &crate::structured_credit::TrancheCashflows,
        as_of: Date,
        discount_curve: &finstack_quant_core::market_data::term_structures::DiscountCurve,
        mut selected: Option<&mut super::capture::SelectedScenario<'_>>,
        tranche_draws: Option<&[(String, Date, Money)]>,
        include_same_day: bool,
    ) -> Result<Self> {
        let eligible = |date: Date| {
            if include_same_day {
                date >= as_of
            } else {
                date > as_of
            }
        };
        let mut pv = 0.0;
        for (index, (date, amount)) in cashflows.cashflows.iter().enumerate() {
            if !eligible(*date) {
                continue;
            }
            let df = if *date == as_of {
                1.0
            } else {
                discount_curve.df_between_dates(as_of, *date)?
            };
            if let Some(scenario) = &mut selected {
                scenario.record_payment(&cashflows.tranche_id, Some(index), *date, *amount, df);
            }
            pv += amount.amount() * df;
        }
        if let Some(draws) = tranche_draws {
            for (draw_tranche_id, date, amount) in draws {
                if draw_tranche_id == &cashflows.tranche_id
                    && amount.amount_decimal() > rust_decimal::Decimal::ZERO
                    && eligible(*date)
                {
                    let df = if *date == as_of {
                        1.0
                    } else {
                        discount_curve.df_between_dates(as_of, *date)?
                    };
                    pv -= amount.amount() * df;
                }
            }
        } else {
            for flow in &cashflows.detailed_flows {
                if flow.get_kind() == finstack_quant_core::cashflow::CFKind::Notional
                    && flow.get_amount().amount() < 0.0
                    && eligible(flow.get_date())
                {
                    let df = if flow.get_date() == as_of {
                        1.0
                    } else {
                        discount_curve.df_between_dates(as_of, flow.get_date())?
                    };
                    if let Some(scenario) = &mut selected {
                        scenario.record_payment(
                            &cashflows.tranche_id,
                            None,
                            flow.get_date(),
                            flow.get_amount(),
                            df,
                        );
                    }
                    pv += flow.get_amount().amount() * df;
                }
            }
        }

        // Repayment life matches the explicit same-day entitlement cut.
        let wal = crate::structured_credit::metrics::pricing::wal::tranche_repayment_life(
            cashflows,
            as_of,
            include_same_day,
        )?;

        Ok(Self {
            pv,
            loss: cashflows.total_writedown.amount(),
            wal,
            option_cost: 0.0,
        })
    }
}

struct TrancheScenarioStats {
    tranche_id: String,
    seniority: TrancheSeniority,
    attach_pct: f64,
    detach_pct: f64,
    /// Current note balance at the valuation date: the face the tranche
    /// price is quoted on.
    current_balance: f64,
    pv_stats: OnlineStats,
    loss_stats: OnlineStats,
    losses: Vec<f64>,
    /// Sum of path WALs over the paths that returned principal.
    wal_sum: f64,
    /// Paths on which the tranche received any principal: a wiped-out path
    /// has no WAL and must not pull the average toward zero.
    paths_with_principal: usize,
    option_cost_stats: OnlineStats,
}

impl TrancheScenarioStats {
    fn new(tranche: &Tranche, num_paths: usize) -> Self {
        Self {
            tranche_id: tranche.id.to_string(),
            seniority: tranche.seniority,
            attach_pct: tranche.effective_attach_pct(),
            detach_pct: tranche.effective_detach_pct(),
            current_balance: tranche.current_balance.amount(),
            pv_stats: OnlineStats::new(),
            loss_stats: OnlineStats::new(),
            losses: Vec::with_capacity(num_paths),
            wal_sum: 0.0,
            paths_with_principal: 0,
            option_cost_stats: OnlineStats::new(),
        }
    }

    fn record(&mut self, metrics: PathTrancheMetrics) -> Result<()> {
        self.pv_stats.update(metrics.pv)?;
        self.loss_stats.update(metrics.loss)?;
        self.losses.push(metrics.loss);
        if let Some(wal) = metrics.wal {
            self.wal_sum += wal;
            self.paths_with_principal += 1;
        }
        self.option_cost_stats.update(metrics.option_cost)?;
        Ok(())
    }

    fn finalize(
        mut self,
        currency: finstack_quant_core::currency::Currency,
        num_paths: usize,
        track_option_cost: bool,
    ) -> Result<TranchePricingResult> {
        let mean_pv = self.pv_stats.get_mean()?.unwrap_or(0.0);
        let mean_loss = self.loss_stats.get_mean()?.unwrap_or(0.0);
        // Use population variance (n denominator), the established convention
        // for these Monte Carlo loss estimators.
        let loss_std = self
            .loss_stats
            .get_population_variance()?
            .unwrap_or(0.0)
            .sqrt();
        let es = expected_shortfall(&mut self.losses, ES_CONFIDENCE);

        let wal = (self.paths_with_principal > 0)
            .then(|| self.wal_sum / self.paths_with_principal as f64);
        build_tranche_pricing_result(TranchePricingBuildArgs {
            tranche_id: self.tranche_id,
            seniority: self.seniority,
            currency,
            current_balance: self.current_balance,
            mean_pv,
            attach_pct: self.attach_pct,
            detach_pct: self.detach_pct,
            mean_loss,
            loss_std,
            es,
            wal,
            paths_with_principal: self.paths_with_principal,
            total_paths: num_paths,
            draw_spread_attribution: track_option_cost.then(|| {
                self.option_cost_stats
                    .get_mean()
                    .ok()
                    .flatten()
                    .unwrap_or(0.0)
            }),
        })
    }
}

pub(super) struct ScenarioCollector {
    currency: finstack_quant_core::currency::Currency,
    num_paths: usize,
    /// `true` when paths were generated as antithetic pairs `(2k, 2k+1)`.
    /// Each pair is one negatively-correlated draw, *not* two i.i.d. samples,
    /// so the deal-PV std-error must be computed over the `n/2` pair means.
    antithetic: bool,
    deal_loss_stats: OnlineStats,
    deal_losses: Vec<f64>,
    /// Per-path deal PVs, recorded in path order. Retained so sampling
    /// statistics can use independent antithetic pair means; the order matches
    /// the antithetic pairing `(2k, 2k+1)` because `record_output` is fed in
    /// path order (see `price_monte_carlo`).
    deal_pvs: Vec<f64>,
    tranche_stats: Vec<TrancheScenarioStats>,
    /// Paths on which a collateral draw could not be funded.
    unfunded_paths: usize,
    /// Collateral draws funded per path.
    draw_stats: OnlineStats,
    /// Sum actual minus fair-interest PV in physical path order. The path
    /// data itself belongs exclusively to the optional capture recorder.
    option_cost_sum: Option<f64>,
    /// Per-path draw option costs in physical path order, kept only when the
    /// cost is tracked, for its estimator standard error.
    option_costs: Vec<f64>,
}

impl ScenarioCollector {
    pub(super) fn new(
        instrument: &StructuredCredit,
        num_paths: usize,
        antithetic: bool,
        track_option_cost: bool,
    ) -> Result<Self> {
        if num_paths == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "stochastic scenario collector requires at least one path".to_string(),
            ));
        }
        Ok(Self {
            currency: instrument.pool.get_currency(),
            num_paths,
            antithetic,
            deal_loss_stats: OnlineStats::new(),
            deal_losses: Vec::with_capacity(num_paths),
            deal_pvs: Vec::with_capacity(num_paths),
            tranche_stats: instrument
                .tranches
                .tranches
                .iter()
                .map(|tranche| TrancheScenarioStats::new(tranche, num_paths))
                .collect(),
            unfunded_paths: 0,
            draw_stats: OnlineStats::new(),
            option_cost_sum: track_option_cost.then_some(0.0),
            option_costs: Vec::with_capacity(if track_option_cost { num_paths } else { 0 }),
        })
    }

    pub(super) fn record_tranche(&mut self, idx: usize, metrics: PathTrancheMetrics) -> Result<()> {
        if let Some(stats) = self.tranche_stats.get_mut(idx) {
            stats.record(metrics)?;
        }
        Ok(())
    }

    pub(super) fn record_deal(&mut self, pv: f64, loss: f64) -> Result<()> {
        self.deal_loss_stats.update(loss)?;
        self.deal_losses.push(loss);
        self.deal_pvs.push(pv);
        Ok(())
    }

    pub(super) fn record_output(&mut self, output: PathScenarioOutput) -> Result<()> {
        for (idx, metrics) in output.tranches {
            self.record_tranche(idx, metrics)?;
        }
        self.record_deal(output.deal_pv, output.deal_loss)?;
        if output.unfunded_draws {
            self.unfunded_paths += 1;
        }
        self.draw_stats.update(output.collateral_draws)?;
        if let Some(sum) = self.option_cost_sum.as_mut() {
            *sum += output.draw_spread_attribution;
            self.option_costs.push(output.draw_spread_attribution);
        }
        Ok(())
    }

    /// Finalize only the unrounded deal mean PV and currency without `Money::new` rounding.
    pub(super) fn finalize_raw(self) -> Result<(f64, finstack_quant_core::currency::Currency)> {
        let pv_stats = independent_estimator_stats(&self.deal_pvs, self.antithetic)?;
        let mean_pv = pv_stats.get_mean()?.unwrap_or(0.0);
        if !mean_pv.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "Stochastic pricing produced non-finite mean PV".into(),
            ));
        }
        Ok((mean_pv, self.currency))
    }

    /// Exact O(1) raw finalization when every path produces the identical output.
    pub(super) fn finalize_constant_raw(
        instrument: &StructuredCredit,
        output: PathScenarioOutput,
    ) -> Result<(f64, finstack_quant_core::currency::Currency)> {
        let currency = instrument.pool.get_currency();
        let pv = output.deal_pv;
        if !pv.is_finite() || !output.deal_loss.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "Deterministic stochastic path produced non-finite PV or loss".into(),
            ));
        }
        Ok((pv, currency))
    }

    pub(super) fn finalize(
        mut self,
        pricing_mode: StructuredCreditPricingMode,
    ) -> Result<StochasticPricingResult> {
        let pv_stats = independent_estimator_stats(&self.deal_pvs, self.antithetic)?;
        let mean_pv = pv_stats.get_mean()?.unwrap_or(0.0);
        let mean_loss = self.deal_loss_stats.get_mean()?.unwrap_or(0.0);
        // Welford population variance avoids catastrophic cancellation when
        // tranche PVs are large (≥ 1e7) and relative dispersion is small.
        let loss_pop_var = self
            .deal_loss_stats
            .get_population_variance()?
            .unwrap_or(0.0);
        let es = expected_shortfall(&mut self.deal_losses, ES_CONFIDENCE);

        let mut result = StochasticPricingResult::new(
            Money::new(mean_pv, self.currency)?,
            Money::new(mean_loss, self.currency)?,
            self.num_paths,
            pricing_mode,
        )
        .with_unexpected_loss(Money::new(loss_pop_var.sqrt(), self.currency)?)
        .with_expected_shortfall(Money::new(es, self.currency)?, ES_CONFIDENCE);

        // Prices are quoted per CURRENT note balance, the same face the
        // deterministic `dirty_price` metric uses, not per pool balance: a
        // deal whose notes total 60M against a 100M pool prices at 100, not 60.
        let notional: f64 = self
            .tranche_stats
            .iter()
            .map(|stats| stats.current_balance)
            .sum();
        set_headline_prices(&mut result, mean_pv, notional);
        result.pv_std_error = pv_stats.get_stderr()?.ok_or_else(|| {
            finstack_quant_core::Error::Internal(
                "PV standard error unavailable for stochastic run".into(),
            )
        })?;
        result.pv_confidence_interval =
            match (pv_stats.get_mean()?, pv_stats.get_ci_half_width(0.05)?) {
                (Some(m), Some(h)) => {
                    let lo = m - h;
                    let hi = m + h;
                    if !lo.is_finite() || !hi.is_finite() {
                        return Err(finstack_quant_core::Error::Internal(
                            "PV 95% confidence interval bounds overflowed".into(),
                        ));
                    }
                    (lo, hi)
                }
                _ => {
                    return Err(finstack_quant_core::Error::Internal(
                        "PV 95% confidence interval unavailable for stochastic run".into(),
                    ));
                }
            };
        result.unfunded_draw_path_fraction =
            self.unfunded_paths as f64 / self.num_paths.max(1) as f64;
        result.expected_collateral_draws =
            Money::new(self.draw_stats.get_mean()?.unwrap_or(0.0), self.currency)?;
        let track_option_cost = self.option_cost_sum.is_some();
        if let Some(sum) = self.option_cost_sum {
            result.draw_spread_attribution = Some(Money::from_model_value(
                sum / self.num_paths as f64,
                self.currency,
            )?);
            result.draw_spread_attribution_std_error = Some(
                independent_estimator_stats(&self.option_costs, self.antithetic)?
                    .get_stderr()?
                    .ok_or_else(|| {
                        finstack_quant_core::Error::Internal(
                            "draw_spread_attribution standard error unavailable for stochastic run"
                                .into(),
                        )
                    })?,
            );
        }
        result.tranche_results = self
            .tranche_stats
            .into_iter()
            .map(|stats| stats.finalize(self.currency, self.num_paths, track_option_cost))
            .collect::<Result<Vec<_>>>()?;

        Ok(result)
    }

    /// Exact O(1) finalization when every path produces the identical output.
    pub(super) fn finalize_constant(
        instrument: &StructuredCredit,
        output: PathScenarioOutput,
        total_paths: usize,
        track_option_cost: bool,
        pricing_mode: StructuredCreditPricingMode,
    ) -> Result<StochasticPricingResult> {
        let currency = instrument.pool.get_currency();
        let pv = output.deal_pv;
        let loss = output.deal_loss;
        if !pv.is_finite() || !loss.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "Deterministic stochastic path produced non-finite PV or loss".into(),
            ));
        }
        let mut result = StochasticPricingResult::new(
            Money::new(pv, currency)?,
            Money::new(loss, currency)?,
            total_paths,
            pricing_mode,
        )
        .with_unexpected_loss(Money::new(0.0, currency)?)
        .with_expected_shortfall(Money::new(loss, currency)?, ES_CONFIDENCE);

        let notional: f64 = instrument
            .tranches
            .tranches
            .iter()
            .map(|t| t.current_balance.amount())
            .sum();
        set_headline_prices(&mut result, pv, notional);
        result.pv_std_error = 0.0;
        result.pv_confidence_interval = (pv, pv);
        result.unfunded_draw_path_fraction = if output.unfunded_draws { 1.0 } else { 0.0 };
        result.expected_collateral_draws = Money::new(output.collateral_draws, currency)?;
        if track_option_cost {
            result.draw_spread_attribution = Some(Money::from_model_value(
                output.draw_spread_attribution,
                currency,
            )?);
            result.draw_spread_attribution_std_error = Some(0.0);
        }

        let mut by_idx = vec![PathTrancheMetrics::default(); instrument.tranches.tranches.len()];
        for (idx, metrics) in output.tranches {
            if let Some(slot) = by_idx.get_mut(idx) {
                *slot = metrics;
            }
        }
        result.tranche_results = instrument
            .tranches
            .tranches
            .iter()
            .zip(by_idx)
            .map(|(tranche, metrics)| {
                let wal = metrics.wal;
                let paths_with_principal = if wal.is_some() { total_paths } else { 0 };
                build_tranche_pricing_result(TranchePricingBuildArgs {
                    tranche_id: tranche.id.to_string(),
                    seniority: tranche.seniority,
                    currency,
                    current_balance: tranche.current_balance.amount(),
                    mean_pv: metrics.pv,
                    attach_pct: tranche.effective_attach_pct(),
                    detach_pct: tranche.effective_detach_pct(),
                    mean_loss: metrics.loss,
                    loss_std: 0.0,
                    es: metrics.loss,
                    wal,
                    paths_with_principal,
                    total_paths,
                    draw_spread_attribution: track_option_cost.then_some(metrics.option_cost),
                })
            })
            .collect::<Result<Vec<_>>>()?;

        Ok(result)
    }
}

struct TranchePricingBuildArgs {
    tranche_id: String,
    seniority: TrancheSeniority,
    currency: finstack_quant_core::currency::Currency,
    current_balance: f64,
    mean_pv: f64,
    attach_pct: f64,
    detach_pct: f64,
    mean_loss: f64,
    loss_std: f64,
    es: f64,
    wal: Option<f64>,
    paths_with_principal: usize,
    total_paths: usize,
    draw_spread_attribution: Option<f64>,
}

fn build_tranche_pricing_result(args: TranchePricingBuildArgs) -> Result<TranchePricingResult> {
    let price_pct =
        (args.current_balance > f64::EPSILON).then(|| args.mean_pv / args.current_balance * 100.0);
    let draw_spread_attribution = args
        .draw_spread_attribution
        .map(|amount| Money::from_model_value(amount, args.currency))
        .transpose()?;
    Ok(TranchePricingResult::new(
        args.tranche_id,
        args.seniority,
        Money::new(args.mean_pv, args.currency)?,
    )
    .with_price_pct(price_pct)
    .with_subordination(args.attach_pct, args.detach_pct)
    .with_risk_metrics(
        Money::new(args.mean_loss, args.currency)?,
        Money::new(args.loss_std, args.currency)?,
        Money::new(args.es, args.currency)?,
    )
    .with_wal(args.wal, args.paths_with_principal, args.total_paths)?
    .with_draw_spread_attribution(draw_spread_attribution))
}

/// Set deal-level dirty price percent per current note balance.
///
/// `mean_pv` is the present value of all future cashflows from the valuation
/// date (dirty price). When the current note balance is not positive,
/// `dirty_price` remains `None`. Because deal-level stochastic output carries
/// no per-tranche interest flows, `clean_price` remains `None` (use
/// `tranche_metrics` for accrued-adjusted clean prices).
fn set_headline_prices(result: &mut StochasticPricingResult, mean_pv: f64, notional: f64) {
    result.dirty_price = (notional > f64::EPSILON).then(|| mean_pv / notional * 100.0);
    result.clean_price = None;
}

pub(super) fn expected_shortfall(losses: &mut [f64], confidence: f64) -> f64 {
    if losses.is_empty() {
        return 0.0;
    }
    // `total_cmp` gives a genuine total order over all f64 including NaN.
    // A corrupted path (NaN or infinity) must sort into the worst tail and
    // surface NaN rather than being silently averaged into the distribution.
    if losses.iter().any(|loss| !loss.is_finite()) {
        losses.sort_by(|a, b| b.total_cmp(a));
        return f64::NAN;
    }
    losses.sort_unstable_by(f64::total_cmp);
    let tail = (1.0 - confidence).clamp(0.0, 1.0);
    if tail == 0.0 {
        return losses[losses.len() - 1];
    }
    finstack_quant_core::math::stats::empirical_upper_tail_mean(losses, tail).unwrap_or(f64::NAN)
}
