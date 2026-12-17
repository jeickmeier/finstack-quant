//! Shared par-spread replay for CDS index rate and recovery risk.

use crate::cds::{CreditDefaultSwap, metrics::market_doc_clause};
use crate::cds_index::{CdsIndex, IndexPricing};
use finstack_quant_core::Result;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::metrics::MetricContext;
use finstack_quant_valuations_core::recalibration::{
    HazardRecalibrationAction, HazardRecalibrationRequest,
};
use std::sync::Arc;

/// For a price-quoted index, fix each pillar's implied par spread on the
/// original rates and recovery before either side of a shock. The provider
/// verifies that the spread replay reproduces the price-calibrated curve.
pub(super) fn spread_risk_market(
    context: &MetricContext,
    index: &CdsIndex,
    cds: &CreditDefaultSwap,
    metric: &str,
) -> Result<Arc<MarketContext>> {
    let market = &context.curves;
    if index.pricing == IndexPricing::Constituents {
        return Ok(Arc::clone(market));
    }
    let hazard = market.get_hazard(&cds.protection_leg.credit_curve_id)?;
    if !hazard
        .hazard_calibration()
        .is_some_and(|recipe| recipe.has_upfront_quotes())
    {
        return Ok(Arc::clone(market));
    }
    let centered = context.rebuild_hazard_curve(
        HazardRecalibrationRequest {
            hazard,
            source_market: Arc::clone(market),
            target_market: Arc::clone(market),
            discount_curve_id: cds.premium_leg.discount_curve_id.clone(),
            doc_clause: Some(market_doc_clause(cds)),
            cds_valuation_convention: Some(cds.valuation_convention),
            deal_quote_override: None,
            action: HazardRecalibrationAction::SpreadRiskCenterReplay,
        },
        metric,
    )?;
    Ok(Arc::new(market.as_ref().clone().insert(centered)?))
}
