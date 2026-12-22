//! Observations from held-out pricing replays. Training replays never enter here.

use super::engine::BondLsmcConfig;
use super::policy::ResolvedDecision;
use super::state::{ReplayBuffers, ReplayTemplate, ReplayTerms};
use crate::rates_credit::CreditFactor;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_models::capture::{
    CapturedCashflow, CapturedPath, PathRecorder, PathRequest, PricingEvent, path_request,
};
use finstack_quant_models::monte_carlo::results::RunMetadata;
use finstack_quant_models::trees::two_factor_rates_credit::{
    RatesCreditPathState, RatesCreditTree,
};

pub(super) fn recorder(
    config: &BondLsmcConfig,
    tree: &RatesCreditTree,
    currency: Currency,
    physical_paths: usize,
    pricing_seed: u64,
    batch: usize,
) -> Result<Option<PathRecorder>> {
    let Some(request) = path_request() else {
        return Ok(None);
    };
    let is_spread = config.credit_factor == CreditFactor::Spread;
    let (rate, node, factor_to_next, vol, mean_reversion) = if is_spread {
        (
            "spread",
            "spread_node",
            "spread_factor_to_next",
            "spread_vol",
            "spread_mean_reversion",
        )
    } else {
        (
            "hazard_rate",
            "hazard_node",
            "survival_to_next",
            "hazard_vol",
            "hazard_mean_reversion",
        )
    };
    let factors = [
        "short_rate",
        rate,
        "rate_node",
        node,
        "discount_to_next",
        factor_to_next,
        "outstanding",
    ];
    let model = tree.get_config();
    let parallel = cfg!(not(target_arch = "wasm32"));
    request.storage_bytes(physical_paths, model.steps, factors.len(), parallel)?;
    let mut recorder = PathRecorder::new(
        request,
        physical_paths,
        currency,
        "rates_credit_lsmc",
        &factors,
    )?;
    let data = recorder.dataset_mut();
    data.run = Some(RunMetadata {
        seed: Some(pricing_seed),
        antithetic: config.antithetic,
        use_parallel: parallel,
        chunk_size: batch,
        num_steps: model.steps,
    });
    data.parameters.extend([
        ("rate_vol".into(), model.rate_vol),
        (vol.into(), model.hazard_vol),
        ("rate_mean_reversion".into(), model.rate_mean_reversion),
        (mean_reversion.into(), model.hazard_mean_reversion),
        ("correlation".into(), model.correlation),
        ("oas_bp".into(), config.oas.bp),
    ]);
    if !is_spread {
        data.parameters
            .insert("recovery_rate".into(), tree.recovery_rate());
    }
    for (factor, unit) in data.factors.iter_mut().zip([
        "decimal",
        "decimal",
        "index",
        "index",
        "factor",
        if is_spread { "factor" } else { "probability" },
        "currency",
    ]) {
        factor.unit = unit.into();
    }
    Ok(Some(recorder))
}

pub(super) struct PricingPath<'a> {
    pub request: &'a PathRequest,
    pub template: &'a ReplayTemplate,
    pub terms: &'a ReplayTerms,
    pub config: &'a BondLsmcConfig,
    pub states: &'a [RatesCreditPathState],
    pub buffers: &'a ReplayBuffers,
    pub currency: Currency,
}

impl ResolvedDecision {
    /// Keep both sides of a simultaneous exercise date. The holder compares
    /// the put against hold before the issuer compares against the threshold.
    /// Call proceeds exclude friction, and redemption is never an exercise right.
    pub(super) fn record_events(&self, path: &mut CapturedPath, time: f64, payment: f64) {
        let step = self.step;
        if let Some(put) = self.put {
            path.events.push(PricingEvent {
                step,
                time,
                kind: "put_alternative".into(),
                value: None,
                continuation: Some(self.projected),
                exercise: Some(put),
            });
        }
        if let Some(call) = &self.call {
            path.events.push(PricingEvent {
                step,
                time,
                kind: "call_threshold".into(),
                value: Some(call.threshold),
                continuation: Some(call.after_put),
                exercise: Some(call.price),
            });
        }
        let exercise = match self.kind {
            "call" | "put" => Some(self.amount),
            _ => self.call.as_ref().map(|call| call.price).xor(self.put),
        };
        path.events.push(PricingEvent {
            step,
            time,
            kind: self.kind.into(),
            value: Some(payment),
            continuation: Some(self.projected),
            exercise,
        });
    }
}

impl PricingPath<'_> {
    /// Consume only decisions that survived earlier exercise. The simulation
    /// always uses the entire grid when evaluating the frozen policy.
    pub(super) fn record(
        &self,
        mut path: CapturedPath,
        decisions: Vec<ResolvedDecision>,
    ) -> Result<CapturedPath> {
        let mut decisions = decisions.into_iter().rev().peekable();
        let mut floating_cash = self.buffers.floating_cash.iter().flatten();
        let is_spread = self.config.credit_factor == CreditFactor::Spread;
        let mut risky_df = 1.0;
        let mut recovery_pv = 0.0;
        for factor in self.states {
            let step = factor.step;
            let time = factor.time;
            // The spread is the factor plus the part of the OAS on the short rate.
            let spread_on_factor = if is_spread {
                self.config.oas.shift(factor.short_rate)?
            } else {
                0.0
            };
            let step_years = self
                .states
                .get(step + 1)
                .map_or(0.0, |next| next.time - time);
            let decision = decisions.next_if(|entry| entry.step == step);
            let current = self.buffers.step_cash[step];
            let payment_date = self.template.step_dates[step];
            let payoff = decision.as_ref().map(|entry| current + entry.amount);
            if self.request.states || self.request.payoffs {
                path.point(
                    time,
                    &[
                        factor.short_rate,
                        factor.hazard_rate + spread_on_factor,
                        factor.rate_node as f64,
                        factor.hazard_node as f64,
                        factor.discount_to_next,
                        factor.survival_to_next * (-spread_on_factor * step_years).exp(),
                        self.buffers.outstanding_after_events[step],
                    ],
                    if self.request.payoffs { payoff } else { None },
                );
                path.dates.push(payment_date);
            }
            let mut emit = |amount, kind: String, payment_time, discount_factor| -> Result<()> {
                path.cashflows.push(CapturedCashflow {
                    step,
                    time,
                    payment_time: Some(payment_time),
                    payment_date,
                    discount_factor: Some(discount_factor),
                    amount: Money::from_model_value(amount, self.currency)?,
                    component: kind,
                });
                Ok(())
            };
            if self.request.cashflows {
                for flow in &self.template.static_cash[step] {
                    emit(
                        flow.amount_at_step,
                        flow.kind.to_string(),
                        time + flow.event_minus_step,
                        risky_df,
                    )?;
                }
                for _ in &self.template.floating_payment_ids[step] {
                    let amount = floating_cash.next().ok_or_else(|| {
                        finstack_quant_core::Error::Internal(
                            "bond pricing replay omitted a floating payment".into(),
                        )
                    })?;
                    emit(*amount, "floating".into(), time, risky_df)?;
                }
            }
            if let Some(entry) = decision {
                if self.request.cashflows && entry.kind != "hold" {
                    emit(entry.amount, entry.kind.into(), time, risky_df)?;
                }
                if self.request.events {
                    entry.record_events(&mut path, time, current + entry.amount);
                }
                if entry.kind != "hold" || step + 1 == self.states.len() {
                    path.settlement = payoff;
                    path.termination_step = (step + 1 < self.states.len()).then_some(step);
                    break;
                }
            }
            if step + 1 < self.states.len() {
                // Default is integrated over the interval, not sampled on a
                // payment date. Use the same conditional weight as rollback.
                let interval = self.terms.interval(factor)?;
                let recovery =
                    self.template.recovery_rate * self.buffers.outstanding_after_events[step];
                let recovery_weight = risky_df * interval.frp_weight;
                recovery_pv += recovery_weight * recovery;
                if self.request.cashflows && recovery != 0.0 && recovery_weight != 0.0 {
                    path.cashflows.push(CapturedCashflow {
                        step,
                        time,
                        payment_date: None,
                        payment_time: None,
                        discount_factor: Some(recovery_weight),
                        amount: Money::from_model_value(recovery, self.currency)?,
                        component: "expected_recovery".into(),
                    });
                }
                risky_df *= interval.risky_df;
            }
        }
        path.outcomes.insert("recovery_pv".into(), recovery_pv);
        Ok(path)
    }
}
