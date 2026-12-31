//! Recovery01 calculator for CDS Option.
//!
//! Computes Recovery01 (recovery rate sensitivity) using finite differences.
//! Recovery01 measures the change in PV for a 1% (100bp) change in recovery rate.
//!
//! Recovery01 holds the quoted par spreads constant and re-bootstraps the
//! hazard curve under the bumped recovery. A curve without par quotes is an
//! error.
//! The finite-difference scheme and the bump bounds are the shared ones
//! ([`finstack_quant_valuations_core::metrics::sensitivities::recovery01`]).

use crate::cds::metrics::market_doc_clause;
use crate::cds_option::CdsOption;
use crate::cds_option::pricer::synthetic_underlying_cds;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::sensitivities::recovery01::{
    RecoveryReplayTerms, market_with_recovery,
};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Recovery01 calculator for CDS Option.
pub(crate) struct Recovery01Calculator;

impl MetricCalculator for Recovery01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option: &CdsOption = context.instrument_as()?;
        if let Some(outcome) = option.outcome.clone() {
            return outcome.delivered_metric(
                context,
                finstack_quant_valuations_core::metrics::MetricId::Recovery01,
            );
        }
        if option.depleted() {
            return Ok(0.0);
        }
        let as_of = context.as_of;
        let synthetic = synthetic_underlying_cds(option, as_of)?;
        let exercise = crate::cds_option::spread_quadrature::Exercise::for_risk(
            option,
            &synthetic,
            &context.curves,
            as_of,
        )?;
        let terms = RecoveryReplayTerms {
            discount_curve_id: option.discount_curve_id.clone(),
            doc_clause: Some(market_doc_clause(&synthetic)),
            cds_valuation_convention: Some(synthetic.valuation_convention),
            deal_quote_override: None,
        };
        let Some((up, down, width)) =
            crate::cds::metrics::recovery01::recovery_stencil([option.recovery_rate])?
        else {
            return Err(finstack_quant_core::Error::Internal(
                "Missing CDS option recovery source".into(),
            ));
        };
        let endpoint = |delta: f64| {
            if delta == 0.0 {
                return exercise.reprice(option, &synthetic, &context.curves, as_of);
            }
            let recovery = option.recovery_rate + delta;
            let mut bumped_option = option.clone();
            bumped_option.recovery_rate = recovery;
            let market = market_with_recovery(
                context,
                &context.curves,
                option.credit_curve_id.as_str(),
                recovery,
                &terms,
                "CDS option Recovery01",
            )?;
            let bumped_cds = synthetic_underlying_cds(&bumped_option, as_of)?;
            exercise.reprice(&bumped_option, &bumped_cds, &market, as_of)
        };
        let risk = endpoint(up)?.difference(endpoint(down)?, width)?;
        Ok(risk.publish(
            context,
            &finstack_quant_valuations_core::metrics::MetricId::Recovery01,
        ))
    }
}
