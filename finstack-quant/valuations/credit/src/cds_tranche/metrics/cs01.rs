//! Quote-space CS01 to the index or complete issuer pool actually consumed by pricing.

use super::risk::{Estimate, endpoint, publish_buckets};
use crate::cds_tranche::{CdsTranche, pricing::BaseProjection};
use finstack_quant_core::market_data::{
    context::MarketContext,
    term_structures::{CreditIndexData, HazardCurve},
};
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::sensitivities::cs01::{
    Cs01Request, compute_key_rate_cs01_series_for_hazard, require_hazard_replay,
};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_valuations_core::recalibration::{
    HazardRecalibrationAction, HazardRecalibrationRequest, QuoteBump, RecalibrationProvider,
};
use std::collections::BTreeMap;
use std::sync::Arc;

pub(crate) struct CdsTrancheCs01Calculator;

impl MetricCalculator for CdsTrancheCs01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let tranche = context.instrument_as::<CdsTranche>()?.clone();
        let bump = bump_config::resolve(context)?.credit_spread_bump_bp;
        if !bump.is_finite() || bump <= 0.0 {
            return Err(Error::Validation(
                "tranche CS01 bump must be finite and positive".into(),
            ));
        }
        if super::residual_ended(&tranche, context.as_of)? {
            return Ok(Estimate::bounded(0.0, 0.0, 0.0)?.publish(context, &MetricId::Cs01));
        }
        let index = crate::cds_tranche::CdsTranchePricer::for_tranche(&tranche, &context.curves)?
            .resolve_index(&tranche, &context.curves, context.as_of)?;
        let hazards = active_hazards(&index, &tranche);
        let provider = context.recalibration_provider("cs01")?;
        let dispatch = context.clone_pricer_dispatch();
        let revalue = |market: &finstack_quant_core::market_data::context::MarketContext| {
            endpoint(
                &tranche,
                market,
                context.as_of,
                &dispatch,
                context.ext::<BaseProjection>(),
            )
        };
        let total = parallel_cs01(provider.as_ref(), &context.curves, &hazards, bump, revalue)?;
        let components = hazards
            .iter()
            .map(|hazard| {
                let value = if hazards.len() == 1 {
                    total
                } else {
                    parallel_cs01(
                        provider.as_ref(),
                        &context.curves,
                        std::slice::from_ref(hazard),
                        bump,
                        revalue,
                    )?
                };
                Ok((
                    MetricId::composite(&MetricId::Cs01, &[hazard.id().as_str()]),
                    value,
                ))
            })
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
        for (id, risk) in components {
            let value = risk.publish(context, &id);
            context.computed.insert(id, value);
        }
        Ok(total.publish(context, &MetricId::Cs01))
    }
}

pub(crate) struct CdsTrancheBucketedCs01Calculator;

impl MetricCalculator for CdsTrancheBucketedCs01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let tranche = context.instrument_as::<CdsTranche>()?.clone();
        let bump = bump_config::resolve(context)?.credit_spread_bump_bp;
        if !bump.is_finite() || bump <= 0.0 {
            return Err(Error::Validation(
                "tranche CS01 bump must be finite and positive".into(),
            ));
        }
        if super::residual_ended(&tranche, context.as_of)? {
            return Ok(Estimate::bounded(0.0, 0.0, 0.0)?.publish(context, &MetricId::BucketedCs01));
        }
        let index = crate::cds_tranche::CdsTranchePricer::for_tranche(&tranche, &context.curves)?
            .resolve_index(&tranche, &context.curves, context.as_of)?;
        let hazards = active_hazards(&index, &tranche);
        let provider = context.recalibration_provider("bucketed_cs01")?;
        let seed = context.ext::<BaseProjection>().cloned();
        let dispatch = context.clone_pricer_dispatch();
        let as_of = context.as_of;
        let mut total = NeumaierAccumulator::new();
        let mut reports = Vec::new();
        for hazard in hazards {
            require_hazard_replay(&hazard, "tranche bucketed CS01")?;
            let request =
                Cs01Request::generic(bump, provider.get_hazard_discount_curve_id(&hazard)?);
            let hazard_id = hazard.id().clone();
            let series_id = MetricId::composite(&MetricId::BucketedCs01, &[hazard_id.as_str()]);
            let mut endpoints = Vec::new();
            let buckets = context.hazard_spread_risk_buckets(&hazard)?;
            let labels = buckets
                .iter()
                .map(|b| b.get_metric_label(&buckets))
                .collect::<Vec<_>>();
            total.add(compute_key_rate_cs01_series_for_hazard(
                context,
                hazard,
                series_id.clone(),
                &request,
                |market| {
                    let mark = endpoint(&tranche, market, as_of, &dispatch, seed.as_ref())?;
                    endpoints.push(mark);
                    Ok(mark.value)
                },
            )?)?;
            reports.push(publish_buckets(
                context, &series_id, &labels, &endpoints, bump,
            )?);
        }
        Estimate::sum(reports)?.publish(context, &MetricId::BucketedCs01);
        total.get_total()
    }
}

// Resolve and rebootstrap the credit curves consumed by tranche pricing.

pub(super) fn active_hazards(
    index: &CreditIndexData,
    tranche: &CdsTranche,
) -> Vec<Arc<HazardCurve>> {
    if let Some(issuers) = index.members() {
        // One quote shock per curve, even if several names share its recipe.
        let exited = tranche.exited_issuers();
        issuers
            .iter()
            .filter(|(id, member)| member.weight > 0.0 && !exited.contains(id.as_str()))
            .map(|(_, member)| &member.curve)
            .map(|curve| (curve.id().clone(), Arc::clone(curve)))
            .collect::<BTreeMap<_, _>>()
            .into_values()
            .collect()
    } else {
        vec![Arc::clone(index.index_credit_curve())]
    }
}

fn parallel_cs01(
    provider: &dyn RecalibrationProvider,
    market: &MarketContext,
    hazards: &[Arc<HazardCurve>],
    bump_bp: f64,
    revalue: impl Fn(&MarketContext) -> Result<Estimate>,
) -> Result<Estimate> {
    let source = Arc::new(market.clone());
    let reprice = |bp| {
        let mut bumped_market = market.clone();
        for hazard in hazards {
            require_hazard_replay(hazard, "tranche quote-space CS01")?;
            let bumped = provider.rebuild_hazard_curve(&HazardRecalibrationRequest {
                hazard: Arc::clone(hazard),
                source_market: Arc::clone(&source),
                target_market: Arc::clone(&source),
                discount_curve_id: provider.get_hazard_discount_curve_id(hazard)?,
                doc_clause: None,
                cds_valuation_convention: None,
                deal_quote_override: None,
                action: HazardRecalibrationAction::SpreadBump(QuoteBump::ParallelBp(bp)),
            })?;
            bumped_market.insert_mut(bumped)?;
        }
        revalue(&bumped_market)
    };
    reprice(bump_bp)?.difference(reprice(-bump_bp)?, 2.0 * bump_bp)
}
