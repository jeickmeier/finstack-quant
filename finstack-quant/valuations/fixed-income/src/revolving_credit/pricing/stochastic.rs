//! Stochastic Monte Carlo revolving-credit pricing.

use super::path_generator::{ThreeFactorRun, visit_three_factor_paths};
use super::unified::{
    DEFAULT_CREDIT_SPREAD_IMPLIED_VOL, DEFAULT_UTIL_CREDIT_CORR, RevolvingCreditPricer,
};
use crate::revolving_credit::cashflow_engine::{CashflowEngine, PathAwareCashflowSchedule};
use crate::revolving_credit::schedule_projection::resolve_fixings;
use crate::revolving_credit::types::{DrawRepaySpec, RevolvingCredit, RevolvingCreditMcRun};
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule, CashflowRepresentation};

use finstack_quant_core::cashflow::{CFKind, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::{FxHashMap, Result};
use finstack_quant_models::capture::{
    CapturedPath, PathRecorder, PricingEvent, path_request, publish,
};
use finstack_quant_models::monte_carlo::estimate::{Estimate, IndependentEstimatorAccumulator};
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_valuations_core::results::RevolvingCreditValuationDetails;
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
    totals: &BTreeMap<Date, Money>,
    num_paths: f64,
    opening: Money,
) -> Result<()> {
    let mut by_date: BTreeMap<Date, Vec<usize>> = BTreeMap::new();
    for (index, flow) in flows.iter().enumerate() {
        if let Some(date) = flow.principal_date {
            by_date.entry(date).or_default().push(index);
        }
    }
    let mut previous = opening;
    for (date, indices) in by_date {
        let total = totals.get(&date).ok_or_else(|| {
            finstack_quant_core::Error::Internal(
                "missing revolving-credit closing principal".into(),
            )
        })?;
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

/// Reduce legs in physical order. Only the first leg of the current pair
/// must survive across visits, including across a batch boundary.
struct PathEstimates {
    pv: IndependentEstimatorAccumulator,
    cost: IndependentEstimatorAccumulator,
}

impl PathEstimates {
    fn new(antithetic: bool) -> Self {
        Self {
            pv: IndependentEstimatorAccumulator::new(antithetic),
            cost: IndependentEstimatorAccumulator::new(antithetic),
        }
    }

    fn update(&mut self, pv: f64, cost: f64) -> Result<()> {
        self.pv.observe(pv)?;
        self.cost.observe(cost)
    }

    fn finish(self) -> Result<(Estimate, Estimate)> {
        let finish = |stats: IndependentEstimatorAccumulator, component: &str| {
            stats.finish_estimate().map_err(|error| match error {
                finstack_quant_core::Error::Validation(reason) => {
                    finstack_quant_core::Error::Validation(format!(
                        "revolving credit {component}: {reason}"
                    ))
                }
                other => other,
            })
        };
        Ok((
            finish(self.pv, "PV")?,
            finish(self.cost, "draw option cost")?,
        ))
    }
}

/// Accumulate closing balances without holding the individual schedules.
/// Dates first seen on a later path inherit the preceding total of the
/// earlier paths, whose balances were unchanged on that date.
fn add_closing_balances(
    totals: &mut BTreeMap<Date, Money>,
    opening_sum: &mut Money,
    schedule: &CashFlowSchedule,
) -> Result<()> {
    for date in schedule
        .get_flows()
        .iter()
        .filter_map(|flow| flow.get_balance_date())
    {
        if !totals.contains_key(&date) {
            let prior = totals
                .range(..date)
                .next_back()
                .map_or(*opening_sum, |(_, &sum)| sum);
            totals.insert(date, prior);
        }
    }
    *opening_sum = opening_sum.checked_add(
        schedule
            .get_opening()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("tracked principal required".into())
            })?
            .balance,
    )?;
    let dates: Vec<_> = totals.keys().copied().collect();
    for (total, stock) in totals
        .values_mut()
        .zip(schedule.outstanding_at_dates(&dates)?)
    {
        *total = total.checked_add(stock)?;
    }
    Ok(())
}

/// Move a selected path into the shared dataset, retaining the schedule
/// only once. Its dated flows are the authoritative cashflow projection.
fn record_path(
    recorder: &mut PathRecorder,
    mut captured: CapturedPath,
    paired: bool,
    path: PathAwareCashflowSchedule,
    pv: Money,
    cost: Money,
) {
    if paired {
        captured.pair(captured.path_id / 2, captured.path_id % 2 == 1);
    }
    captured.pv = pv.amount();
    captured.draw_option_cost = Some(cost.amount());
    let request = recorder.request();
    if let Some(data) = path.path_data {
        if request.states {
            captured.states = Vec::with_capacity(3 * data.time_points.len());
            for i in 0..data.time_points.len() {
                captured.states.extend_from_slice(&[
                    data.utilization_path[i],
                    data.short_rate_path[i],
                    data.credit_spread_path[i],
                ]);
            }
        }
        if request.events
            && let Some(&origin) = data.payment_dates.first()
        {
            // Draws can post at a midpoint. Keep that exact economic date
            // separate from the receiving observation and cash settlement.
            for flow in path.schedule.get_flows() {
                let (Some(date), Some(delta)) =
                    (flow.get_balance_date(), flow.get_principal_delta())
                else {
                    continue;
                };
                let amount = delta.amount();
                let kind = if amount > 0.0 {
                    "draw"
                } else if amount < 0.0 {
                    "principal_reduction"
                } else {
                    continue;
                };
                captured.events.push(PricingEvent {
                    step: data
                        .payment_dates
                        .partition_point(|&d| d < date)
                        .min(data.payment_dates.len() - 1),
                    time: finstack_quant_models::rates::clock::model_time(origin, date),
                    kind: kind.into(),
                    value: Some(amount),
                    ..Default::default()
                });
            }
        }
        if request.states || request.payoffs {
            captured.times = data.time_points;
            captured.dates = data.payment_dates.into_iter().map(Some).collect();
        }
        if request.states || request.cashflows {
            captured.bank_discounts = data.bank_discounts;
        }
    }
    if request.cashflows {
        captured.schedule = Some(Box::new(path.schedule));
    }
    recorder.push(captured);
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
        let ccy = facility.commitment.currency();
        let mut opening = None;
        let mut opening_sum = Money::zero(ccy);
        let mut totals = BTreeMap::new();
        let mut count = 0usize;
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
        let engine = Self::visit_monte_carlo_paths(
            facility,
            market,
            as_of,
            &run,
            None,
            |path| Ok(path.schedule),
            |schedule, _, _| {
                count += 1;
                opening.get_or_insert(
                    schedule
                        .get_opening()
                        .ok_or_else(|| {
                            finstack_quant_core::Error::Validation(
                                "tracked principal required".into(),
                            )
                        })?
                        .balance,
                );
                add_closing_balances(&mut totals, &mut opening_sum, &schedule)?;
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
                Ok(())
            },
        )?;
        let num_paths = count as f64;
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
        let opening = opening.ok_or(finstack_quant_core::InputError::TooFewPoints)?;
        reconcile_expected_principal(&mut flows, &totals, num_paths, opening)?;
        let flows = flows
            .into_iter()
            .map(CashFlowParams::build)
            .collect::<Result<_>>()?;

        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            flows,
            Some(finstack_quant_cashflows::builder::Opening {
                opening_date: as_of,
                balance: opening,
                through_date: facility.maturity.max(as_of),
            }),
            CashFlowMeta {
                coupon_calculations: Vec::new(),
                retained_fixings: None,
                overnight_coupons: Vec::new(),
                projected_fixings: engine.projected_term_fixings()?,
                representation: CashflowRepresentation::Projected,
                calendar_ids: Vec::new(),
                commitment: Some(facility.commitment),
                issue_date: Some(facility.issue_date),
                maturity: None,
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
    ) -> Result<RevolvingCreditValuationDetails> {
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
    /// * `recorder` - Optional capture sink, visited on the caller thread.
    /// * `visit` - Ordered reduction of each mapped result.
    /// * `map_schedule` - Converts each generated schedule into its retained
    ///   output, without changing the simulation's draw or collection order.
    fn visit_monte_carlo_paths<'a, T: Send>(
        facility: &'a RevolvingCredit,
        market: &'a MarketContext,
        as_of: Date,
        run: &RevolvingCreditMcRun,
        recorder: Option<&mut PathRecorder>,
        map_schedule: impl Fn(PathAwareCashflowSchedule) -> Result<T> + Send + Sync,
        mut visit: impl FnMut(T, Option<Box<CapturedPath>>, Option<&mut PathRecorder>) -> Result<()>,
    ) -> Result<CashflowEngine<'a>> {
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
        // The grid includes delayed settlement for survival, while the
        // accrual engine consumes only the dates within each period.
        let observation_dates =
            crate::revolving_credit::schedule_projection::build_observation_dates(facility)?;

        visit_three_factor_paths(
            ThreeFactorRun {
                stoch_spec,
                run,
                mc_config,
                facility,
                market,
                payment_dates: &observation_dates,
                as_of,
            },
            recorder,
            |batch, mut sink| {
                let outputs = finstack_quant_core::parallel::try_map_ordered(batch, |data| {
                    let schedule = engine.generate_stochastic_path(data.contractual)?;
                    map_schedule(schedule).map(|value| (value, data.selected))
                })?;
                for (output, selected) in outputs {
                    visit(output, selected, sink.as_deref_mut())?;
                }
                Ok(())
            },
        )?;
        Ok(engine)
    }

    /// Monte Carlo counterfactual PV with default/survival stripped on the
    /// exact same utilization, rate, and bank-discount paths as
    /// [`Self::price_monte_carlo`].
    pub(crate) fn price_monte_carlo_risk_free(
        facility: &RevolvingCredit,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Money> {
        let run = RevolvingCreditMcRun::resolve(
            &facility.id,
            &facility.instrument_pricing_overrides.model_config,
        )?;
        let currency = facility.commitment.currency();
        let mut stats = PathEstimates::new(run.antithetic);
        Self::visit_monte_carlo_paths(
            facility,
            market,
            as_of,
            &run,
            None,
            |schedule| {
                let (pv, _) =
                    Self::price_single_path_mode(facility, market, as_of, &schedule, false)?;
                Ok(pv)
            },
            |pv, _, _| {
                stats.update(pv.amount(), 0.0)?;
                Ok(())
            },
        )?;
        let (pv, _) = stats.finish()?;
        Money::from_model_value(pv.mean, currency)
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
    ) -> Result<RevolvingCreditValuationDetails> {
        let currency = facility.commitment.currency();
        let physical = run
            .num_paths
            .checked_mul(if run.antithetic { 2 } else { 1 })
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "revolver physical path count overflow".into(),
                )
            })?;
        let mut recorder = path_request()
            .map(|request| {
                PathRecorder::new(
                    request,
                    physical,
                    currency,
                    "RevolvingCredit",
                    &["utilization", "short_rate", "credit_spread"],
                )
            })
            .transpose()?;
        // Preserve the original estimator reduction, including adjacent
        // antithetic pair means, irrespective of diagnostic selection.
        let mut stats = PathEstimates::new(run.antithetic);
        let mut next_id = 0_usize;
        Self::visit_monte_carlo_paths(
            facility,
            market,
            as_of,
            run,
            recorder.as_mut(),
            |schedule| {
                let (pv, cost) = Self::price_single_path(facility, market, as_of, &schedule)?;
                Ok((pv, cost, schedule))
            },
            |(pv, cost, schedule), selected, sink| {
                let id = next_id;
                next_id += 1;
                stats.update(pv.amount(), cost.amount())?;
                if let Some(sink) = sink.filter(|s| s.includes(id)) {
                    let captured = selected.map_or_else(|| CapturedPath::new(id), |state| *state);
                    record_path(sink, captured, run.antithetic, schedule, pv, cost);
                }
                Ok(())
            },
        )?;
        let (pv, cost) = stats.finish()?;
        let details = RevolvingCreditValuationDetails {
            pv: MoneyEstimate::from_estimate(pv, currency)?,
            draw_spread_attribution: MoneyEstimate::from_estimate(cost, currency)?,
        };
        if let Some(recorder) = recorder {
            publish(recorder.finish());
        }
        Ok(details)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path_estimate(values: &[f64], antithetic: bool) -> Result<Estimate> {
        let mut stats = PathEstimates::new(antithetic);
        for &value in values {
            stats.update(value, value)?;
        }
        Ok(stats.finish()?.0)
    }

    #[test]
    fn streamed_pv_and_draw_cost_match_original_order_bit_for_bit() {
        use finstack_quant_models::monte_carlo::estimate::independent_estimator_stats;
        let pvs: Vec<_> = (0..1026).map(|i| 1e9 + f64::from(i % 17) / 3.0).collect();
        let costs: Vec<_> = (0..1026)
            .map(|i| (f64::from(i % 11) - 7.0) * 1e-5)
            .collect();
        for antithetic in [true, false] {
            let mut stats = PathEstimates::new(antithetic);
            for (&pv, &cost) in pvs.iter().zip(&costs) {
                stats.update(pv, cost).unwrap();
            }
            let (pv, cost) = stats.finish().unwrap();
            for (estimate, values) in [(pv, &pvs), (cost, &costs)] {
                let reference =
                    Estimate::from_stats(&independent_estimator_stats(values, antithetic).unwrap())
                        .unwrap();
                assert_eq!(estimate.mean.to_bits(), reference.mean.to_bits());
                assert_eq!(estimate.stderr.to_bits(), reference.stderr.to_bits());
                assert_eq!(
                    estimate.std_dev.map(f64::to_bits),
                    reference.std_dev.map(f64::to_bits)
                );
                assert_eq!(estimate.ci_95.0.to_bits(), reference.ci_95.0.to_bits());
                assert_eq!(estimate.ci_95.1.to_bits(), reference.ci_95.1.to_bits());
                assert_eq!(estimate.num_paths, reference.num_paths);
                assert_eq!(estimate.num_simulated_paths, values.len());
            }
        }
    }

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
