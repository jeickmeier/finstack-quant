//! Recovery01 calculator for CDS Index.
//!
//! Computes Recovery01 (recovery rate sensitivity) using finite differences.
//! Recovery01 measures the change in PV for a 1% (100bp) absolute change in recovery rate.
//!
//! ## Hazard Curve Recalibration
//!
//! Refit the index hazard curve at fixed quoted or implied spreads under
//! each recovery shock. In constituent mode each surviving curve keeps
//! its own calibration quotes. A curve without a recipe has no quotes
//! to hold, so the request is an error.

use crate::cds::metrics::market_doc_clause;
use crate::cds_index::{CdsIndex, IndexPricing};
use finstack_quant_core::Result;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::sensitivities::recovery01::{
    RecoveryReplayTerms, market_with_recovery,
};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Recovery01 calculator for CDS Index.
pub(crate) struct Recovery01Calculator;

impl MetricCalculator for Recovery01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let index: &CdsIndex = context.instrument_as()?;
        let as_of = context.as_of;

        // Recovery the bumped index prices with: the index leg in
        // `SingleCurve` mode, the surviving constituents otherwise. Defaulted
        // names are settled and outside both PV and market dependencies.
        let by_constituent = index.pricing == IndexPricing::Constituents;
        if index.index_factor == 0.0 || as_of >= index.premium_leg.end {
            return Ok(0.0);
        }
        let mut sources = BTreeMap::new();
        if by_constituent {
            for member in index
                .constituents
                .iter()
                .filter(|c| !c.defaulted && c.weight > 0.0)
            {
                let id = member.credit.credit_curve_id.as_str();
                let recovery = member.credit.recovery_rate;
                if let Some(previous) = sources.insert(id, recovery)
                    && previous.to_bits() != recovery.to_bits()
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Conflicting live recoveries for shared hazard curve '{id}'"
                    )));
                }
            }
        } else {
            sources.insert(
                index.protection_leg.credit_curve_id.as_str(),
                index.protection_leg.recovery_rate,
            );
        }
        let synthetic = index.to_synthetic_cds()?;
        let risk_market =
            super::replay::spread_risk_market(context, index, &synthetic, "recovery01")?;
        let terms = RecoveryReplayTerms {
            discount_curve_id: index.premium_leg.discount_curve_id.clone(),
            doc_clause: Some(market_doc_clause(&synthetic)),
            cds_valuation_convention: Some(synthetic.valuation_convention),
            deal_quote_override: None,
        };
        crate::cds::metrics::recovery01::recovery_scenarios(
            sources.values().copied(),
            context.base_value.amount(),
            |delta| {
                let mut bumped = index.clone();
                if by_constituent {
                    for member in bumped
                        .constituents
                        .iter_mut()
                        .filter(|c| !c.defaulted && c.weight > 0.0)
                    {
                        member.credit.recovery_rate += delta;
                    }
                } else {
                    bumped.protection_leg.recovery_rate += delta;
                }
                let mut market = Arc::clone(&risk_market);
                for (&id, &recovery) in &sources {
                    market = Arc::new(market_with_recovery(
                        context,
                        &market,
                        id,
                        recovery + delta,
                        &terms,
                        "CDS index Recovery01",
                    )?);
                }
                bumped.value_raw(&market, as_of)
            },
        )
    }
}
