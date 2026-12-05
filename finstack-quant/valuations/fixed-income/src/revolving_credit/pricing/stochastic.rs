//! Stochastic Monte Carlo revolving-credit pricing.

use super::path_generator::generate_three_factor_paths;
use super::results::EnhancedMonteCarloResult;
use super::unified::{
    DEFAULT_CREDIT_SPREAD_IMPLIED_VOL, DEFAULT_UTIL_CREDIT_CORR, RevolvingCreditPricer,
};
use crate::revolving_credit::cashflow_engine::{CashflowEngine, PathAwareCashflowSchedule};
use crate::revolving_credit::schedule_projection::resolve_fixings;
use crate::revolving_credit::types::{DrawRepaySpec, RevolvingCredit, RevolvingCreditMcRun};
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule, CashflowRepresentation};
use finstack_quant_cashflows::{ScheduleBuildOpts, schedule_from_classified_flows};
use finstack_quant_core::cashflow::{CFKind, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::{FxHashMap, Result};
use finstack_quant_models::monte_carlo::estimate::{Estimate, independent_estimator_stats};
use finstack_quant_models::monte_carlo::results::{MoneyEstimate, MonteCarloResult};
use std::collections::BTreeMap;

/// Accumulator for one expected flow across Monte Carlo paths.
struct ExpectedFlow {
    amount: Money,
    /// Summed explicit principal deltas of the bucket's principal rows.
    principal_delta: Option<Money>,
    rate_sum: f64,
    rate_count: usize,
    accrual_factor: f64,
    accrual: Option<CashFlowAccrual>,
}

/// Average each economic day's closing drawn stock. Independent rounding of
/// mean movements can leave a residual at maturity even when every path closes
/// exactly. The final same-day principal row carries the rounding residual.
fn reconcile_expected_principal(
    flows: &mut [CashFlowParams],
    schedules: &[CashFlowSchedule],
    opening: Money,
) -> Result<()> {
    let mut by_date: BTreeMap<Date, Vec<usize>> = BTreeMap::new();
    for (index, flow) in flows.iter().enumerate() {
        if let Some(date) = flow.principal_date {
            by_date.entry(date).or_default().push(index);
        }
    }
    let dates: Vec<_> = by_date.keys().copied().collect();
    let mut totals = vec![Money::zero(opening.currency()); dates.len()];
    for schedule in schedules {
        for (total, stock) in totals
            .iter_mut()
            .zip(schedule.outstanding_at_dates(&dates)?)
        {
            *total = total.checked_add(stock)?;
        }
    }
    let num_paths = schedules.len() as f64;
    let mut previous = opening;
    for (indices, total) in by_date.into_values().zip(totals) {
        let Some((&last, others)) = indices.split_last() else {
            continue;
        };
        let closing = total.checked_div_f64(num_paths)?;
        // Subtract the opening and the day's other admitted movements together.
        let delta = closing.checked_sum_exact(
            std::iter::once(previous.checked_neg()).chain(
                others
                    .iter()
                    .filter_map(|&index| flows[index].principal_delta.map(Money::checked_neg)),
            ),
        )?;
        // A par cash repayment follows the corrected principal; a cashless
        // retirement after preceding settlement must stay cashless.
        if flows[last].principal_delta == Some(flows[last].amount.checked_neg()) {
            flows[last].amount = delta.checked_neg();
        }
        flows[last].principal_delta = Some(delta);
        previous = closing;
    }
    Ok(())
}

/// Monte Carlo estimate of per-path values with Bessel-corrected variance.
///
/// Antithetic paths are NOT i.i.d. — each `(z, −z)` pair is negatively
/// correlated by construction. Treating the `2N` pathwise values as
/// independent overstates the effective sample size and misstates the
/// standard error, so each adjacent antithetic pair is averaged into ONE
/// i.i.d. sample first. At least two complete estimators are required; the
/// 95% mean interval uses Student-t critical values with `n - 1` degrees of
/// freedom and assumes approximately Gaussian estimator means.
fn path_estimate(values: &[f64], antithetic: bool) -> Result<Estimate> {
    let stats = independent_estimator_stats(values, antithetic)?;
    Ok(Estimate::from_stats(&stats)?.with_num_simulated_paths(values.len()))
}

impl RevolvingCredit {
    /// Price a stochastic facility and retain each Monte Carlo path.
    ///
    /// # Arguments
    ///
    /// * `market` - Discount and projection curves, any floating-rate fixings,
    ///   and a credit curve when the spread process is market-anchored.
    /// * `as_of` - Valuation date that anchors the simulation and present values.
    ///
    /// # Errors
    ///
    /// Returns a validation error unless the facility has a stochastic spec
    /// with at least two independent pseudorandom estimators.
    pub fn price_with_paths(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<EnhancedMonteCarloResult> {
        self.validate()?;
        RevolvingCreditPricer::require_default_model_for_contingent_exposure(self)?;
        match &self.draw_repay_spec {
            DrawRepaySpec::Stochastic(_) => {
                RevolvingCreditPricer::price_monte_carlo(self, market, as_of)
            }
            DrawRepaySpec::Deterministic(_) => Err(finstack_quant_core::Error::Validation(
                "Path capture requires stochastic spec".into(),
            )),
        }
    }
}

impl RevolvingCreditPricer {
    /// Expected cashflow schedule of a stochastic facility.
    ///
    /// Generates Monte Carlo cashflows and averages the per-path schedules flow
    /// by flow, without computing unused path PVs or risk statistics.
    /// Every path books its flows on the same dates (the adjusted
    /// payment dates of the accrual periods and the midpoint funding dates of
    /// the observation grid), so averaging amounts and coupon rates per
    /// `(date, reset date, kind, balance date)` is a well-defined expectation.
    /// A flow absent on some paths (a commitment fee on a fully drawn path, for example)
    /// contributes zero on those paths. This backs `CashflowScheduleSource`
    /// for stochastic facilities, i.e. theta carry and the JSON cashflow
    /// exporters, and is deterministic under the fixed simulation seed.
    ///
    /// # Arguments
    ///
    /// * `facility` - Revolving credit facility; must carry a stochastic
    ///   draw/repay spec.
    /// * `market` - Curves used to generate and project each path.
    /// * `as_of` - Valuation date; flows paid on or before it are excluded.
    ///
    /// # Errors
    ///
    /// Returns a validation error for fewer than two independent estimators.
    pub(crate) fn expected_cashflows(
        facility: &RevolvingCredit,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<CashFlowSchedule> {
        facility.validate()?;
        let run = RevolvingCreditMcRun::resolve(
            &facility.id,
            &facility.instrument_pricing_overrides.model_config,
        )?;
        let schedules =
            Self::map_monte_carlo_paths(facility, market, as_of, &run, |path| Ok(path.schedule))?;
        let num_paths = schedules.len() as f64;
        let ccy = facility.commitment.currency();

        // Insertion order of the first appearance keeps the schedule stable
        // (paths share dates and emission order).
        // A principal row's balance date is part of its identity, so rows
        // sharing a payment but not a balance date stay apart. Keep cashless
        // retirements separate from same-day cash draw or repayment rows.
        type Key = (
            Date,
            Option<Date>,
            CFKind,
            Option<Date>,
            Option<(Date, Date)>,
            bool,
        );
        let mut order: Vec<Key> = Vec::new();
        let mut buckets: FxHashMap<Key, ExpectedFlow> = FxHashMap::default();
        for schedule in &schedules {
            for cf in schedule.get_flows() {
                let key = (
                    cf.get_date(),
                    cf.get_reset_date(),
                    cf.get_kind(),
                    cf.get_balance_date(),
                    cf.get_accrual()
                        .as_ref()
                        .map(|a| (a.get_start(), a.get_end())),
                    cf.get_amount().amount_decimal().is_zero()
                        && cf
                            .get_principal_delta()
                            .is_some_and(|delta| !delta.amount_decimal().is_zero()),
                );
                let entry = buckets.entry(key).or_insert_with(|| {
                    order.push(key);
                    ExpectedFlow {
                        amount: Money::from((0_i64, ccy)),
                        principal_delta: None,
                        rate_sum: 0.0,
                        rate_count: 0,
                        accrual_factor: cf.get_accrual_factor(),
                        accrual: cf.get_accrual().clone(),
                    }
                });
                entry.amount = entry.amount.checked_add(cf.get_amount())?;
                // The expected principal effect is the mean of the explicit
                // path deltas (record CORE-CONVENTIONS-015 #4).
                if let Some(delta) = cf.get_principal_delta() {
                    entry.principal_delta = Some(match entry.principal_delta {
                        Some(sum) => sum.checked_add(delta)?,
                        None => delta,
                    });
                }
                if let Some(rate) = cf.get_rate() {
                    entry.rate_sum += rate;
                    entry.rate_count += 1;
                }
            }
        }

        let mut flows = order
            .into_iter()
            .map(|key| {
                let flow = &buckets[&key];
                let rate = (flow.rate_count > 0).then(|| flow.rate_sum / flow.rate_count as f64);
                Ok(CashFlowParams {
                    principal_delta: flow
                        .principal_delta
                        .map(|sum| sum.checked_div_f64(num_paths))
                        .transpose()?,
                    principal_date: key.3,
                    accrual: flow.accrual.clone(),
                    ..CashFlowParams::new(
                        key.0,
                        key.1,
                        flow.amount.checked_div_f64(num_paths)?,
                        key.2,
                        flow.accrual_factor,
                        rate,
                    )
                })
            })
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
        let opening = schedules
            .first()
            .ok_or(finstack_quant_core::InputError::TooFewPoints)?
            .get_notional()
            .initial;
        reconcile_expected_principal(&mut flows, &schedules, opening)?;
        let flows = flows
            .into_iter()
            .map(CashFlowParams::build)
            .collect::<Result<_>>()?;

        schedule_from_classified_flows(
            flows,
            facility.day_count,
            ScheduleBuildOpts {
                notional_hint: Some(opening),
                meta: CashFlowMeta {
                    overnight_coupons: Vec::new(),
                    untracked_principal: false,
                    projected_fixings: Vec::new(),
                    representation: CashflowRepresentation::Projected,
                    calendar_ids: Vec::new(),
                    commitment: Some(facility.commitment),
                    issue_date: Some(facility.issue_date),
                    maturity: None,
                },
            },
        )
    }

    /// Internal MC pricing with 3-factor path generation and aggregation.
    ///
    /// This method:
    /// 1. Generates 3-factor MC paths (utilization, rate, spread)
    /// 2. Generates cashflows for each path
    /// 3. Prices each path deterministically
    /// 4. Computes MC statistics across all paths
    pub(crate) fn price_monte_carlo(
        facility: &RevolvingCredit,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<EnhancedMonteCarloResult> {
        let run = RevolvingCreditMcRun::resolve(
            &facility.id,
            &facility.instrument_pricing_overrides.model_config,
        )?;
        Self::price_monte_carlo_with_run(facility, market, as_of, &run)
    }

    /// Generate the same ordered cashflow paths for valuation and export.
    ///
    /// # Arguments
    ///
    /// * `facility` - Revolving credit facility with a stochastic draw/repay spec.
    /// * `market` - Curves used to generate and discount each path.
    /// * `as_of` - Valuation date for the simulation.
    /// * `run` - At least two independent estimators, a deterministic seed and
    ///   the antithetic flag; each complete pair counts as one estimator.
    /// * `map_schedule` - Converts each generated schedule into its retained
    ///   output, without changing the simulation's draw or collection order.
    fn map_monte_carlo_paths<T: Send>(
        facility: &RevolvingCredit,
        market: &MarketContext,
        as_of: Date,
        run: &RevolvingCreditMcRun,
        map_schedule: impl Fn(PathAwareCashflowSchedule) -> Result<T> + Send + Sync,
    ) -> Result<Vec<T>> {
        let stoch_spec = match &facility.draw_repay_spec {
            DrawRepaySpec::Stochastic(spec) => spec.as_ref(),
            DrawRepaySpec::Deterministic(_) => {
                return Err(finstack_quant_core::Error::Validation(
                    "Stochastic spec required for MC pricing".to_string(),
                ));
            }
        };
        if run.num_paths < 2 {
            return Err(finstack_quant_core::Error::Validation(
                "stochastic revolving-credit pricing requires at least 2 independent estimators"
                    .into(),
            ));
        }

        use crate::revolving_credit::types::{CreditSpreadProcessSpec, McConfig};
        let mc_config_to_use;
        let mc_config = if let Some(ref mc_config) = stoch_spec.mc_config {
            mc_config.validate()?;
            mc_config
        } else {
            // Synthesize minimal McConfig
            // If facility has hazard curve, use market-anchored process; otherwise constant zero
            //
            // NOTE: when the facility carries a hazard curve, the synthesized
            // config defaults to a moderate positive utilization–credit
            // correlation (`DEFAULT_UTIL_CREDIT_CORR`) and a genuinely
            // stochastic credit spread (`DEFAULT_CREDIT_SPREAD_IMPLIED_VOL`),
            // so the default stochastic valuation embeds adverse selection:
            // spread up ⇒ utilization up ⇒ higher exposure-at-default. Without
            // a hazard curve there is no credit factor, so no correlation is
            // applied. Supply an explicit `McConfig` to override either
            // default (e.g. `util_credit_corr: Some(0.0)` to disable adverse
            // selection).
            let (credit_process, util_credit_corr) =
                if let Some(ref hazard_id) = facility.credit_curve_id {
                    (
                        CreditSpreadProcessSpec::MarketAnchored {
                            credit_curve_id: hazard_id.clone(),
                            kappa: 0.1,
                            implied_vol: DEFAULT_CREDIT_SPREAD_IMPLIED_VOL,
                            tenor_years: None,
                        },
                        Some(DEFAULT_UTIL_CREDIT_CORR),
                    )
                } else {
                    // No credit factor → a utilization–credit correlation
                    // would be inert; leave it unset.
                    (CreditSpreadProcessSpec::Constant(0.0), None)
                };

            mc_config_to_use = McConfig {
                correlation_matrix: None,
                credit_spread_process: credit_process,
                interest_rate_process: None,
                util_credit_corr,
            };
            mc_config_to_use.validate()?;
            tracing::debug!(
                facility_id = facility.id.as_str(),
                util_credit_corr = ?mc_config_to_use.util_credit_corr,
                "auto-synthesized revolver McConfig: default utilization/credit \
                 correlation embeds adverse selection when a hazard curve is \
                 present; supply an explicit McConfig (e.g. util_credit_corr: \
                 Some(0.0)) to override"
            );
            &mc_config_to_use
        };

        // Historical fixings remain contractual in stochastic valuation. The
        // short-rate process drives only reset dates that have not fixed yet.
        let fixings = resolve_fixings(facility, market)?;
        let engine = CashflowEngine::new(facility, Some(market), as_of, fixings)?;
        // Factor state is observed on accrual boundaries plus term-index
        // reset dates so intra-period resets re-fix the coupon.
        let observation_dates =
            crate::revolving_credit::schedule_projection::build_observation_dates(facility)?;

        // Generate 3-factor paths (simulation starts at as_of for seasoned facilities)
        let paths = generate_three_factor_paths(
            stoch_spec,
            run,
            mc_config,
            facility,
            market,
            &observation_dates,
            as_of,
        )?;

        // Keep path order stable for antithetic pairing and exact accumulation.
        finstack_quant_core::parallel::try_map_ordered(paths, |path_data| {
            let schedule = engine.generate_stochastic_path(path_data)?;
            map_schedule(schedule)
        })
    }

    /// Monte Carlo pricing with explicit sampling settings.
    ///
    /// # Arguments
    ///
    /// * `facility` - Revolving credit facility with a stochastic draw/repay spec.
    /// * `market` - Curves used to generate and discount each path.
    /// * `as_of` - Valuation date for the simulation.
    /// * `run` - At least two independent estimators, a deterministic seed and
    ///   the antithetic flag; each complete pair counts as one estimator.
    pub(crate) fn price_monte_carlo_with_run(
        facility: &RevolvingCredit,
        market: &MarketContext,
        as_of: Date,
        run: &RevolvingCreditMcRun,
    ) -> Result<EnhancedMonteCarloResult> {
        let path_results = Self::map_monte_carlo_paths(facility, market, as_of, run, |schedule| {
            Self::price_single_path(facility, market, as_of, schedule)
        })?;
        // Compute MC statistics using Bessel-corrected variance (N-1 denominator)
        // for unbiased standard error estimation.
        //
        // Antithetic paths are NOT i.i.d. — each (z, −z) pair is negatively
        // correlated by construction. Treating the 2N pathwise PVs as
        // independent overstates the effective sample size and misstates the
        // standard error. The correct estimator averages each antithetic
        // pair into ONE i.i.d. sample first (pairs are adjacent in path
        // order), then applies the usual sample statistics.
        let pvs: Vec<f64> = path_results.iter().map(|r| r.pv.amount()).collect();
        let costs: Vec<f64> = path_results
            .iter()
            .map(|r| r.draw_option_cost.amount())
            .collect();
        let use_antithetic = run.antithetic;
        let currency = facility.commitment.currency();
        let estimate =
            MoneyEstimate::from_estimate(path_estimate(&pvs, use_antithetic)?, currency)?;
        let draw_option_cost =
            MoneyEstimate::from_estimate(path_estimate(&costs, use_antithetic)?, currency)?;

        Ok(EnhancedMonteCarloResult {
            mc_result: MonteCarloResult {
                estimate,
                paths: None,
                run: None,
            },
            path_results,
            draw_option_cost,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_estimate_requires_two_complete_independent_estimators() {
        for (values, antithetic) in [
            (vec![], false),
            (vec![1.0], false),
            (vec![0.0, 2.0], true),
            (vec![0.0, 2.0, 3.0], true),
        ] {
            assert!(path_estimate(&values, antithetic).is_err());
        }
    }

    #[test]
    fn path_estimate_uses_sample_stderr_and_student_t_interval() {
        // Scalar samples and paired path values both produce observations 1,3.
        for (values, antithetic) in [(vec![1.0, 3.0], false), (vec![0.0, 2.0, 2.0, 4.0], true)] {
            let estimate = path_estimate(&values, antithetic).expect("two independent estimators");
            assert!((estimate.mean - 2.0).abs() < 1e-12);
            assert!((estimate.stderr - 1.0).abs() < 1e-12);
            let margin = 12.706_204_736_174_7; // t(1) 97.5th percentile
            assert!((estimate.ci_95.0 - (2.0 - margin)).abs() < 1e-7);
            assert!((estimate.ci_95.1 - (2.0 + margin)).abs() < 1e-7);
            assert_eq!(estimate.num_paths, 2);
            assert_eq!(estimate.num_simulated_paths, values.len());
        }
    }
}
