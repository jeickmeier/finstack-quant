//! Registry adapter and request-local tranche cashflows for discount risk.

use super::CdsTranchePricer;
use super::pricer::ProjectedDiscountedRow;
use crate::cds_tranche::CdsTranche;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::{
    Instrument, lifecycle::apply_scenario_raw_value,
};
use finstack_quant_valuations_core::metrics::{MetricContext, MetricId, MetricSeed};
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;
use std::sync::Arc;

/// Only this adapter can seed the projection. A replacement model therefore
/// retains control over all its shocked marks, even under the same model key.
pub(crate) struct TrancheHazardPricer;

impl Pricer for TrancheHazardPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::CdsTranche, ModelKey::HazardRate)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<ValuationResult, PricingError> {
        self.price_for_metrics_dyn(instrument, market, as_of, &[])
    }

    fn price_for_metrics_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
        metrics: &[MetricId],
    ) -> Result<ValuationResult, PricingError> {
        let tranche = expect_inst::<CdsTranche>(instrument, InstrumentType::CdsTranche)?;
        let (pv, rows) = CdsTranchePricer::for_tranche(tranche, market)
            .and_then(|pricer| pricer.price_with_rows(tranche, market, as_of))
            .map_err(|e| {
                PricingError::from_core(
                    e,
                    PricingErrorContext::from_instrument(tranche).model(ModelKey::HazardRate),
                )
            })?;
        let mut result = ValuationResult::stamped(tranche.id(), as_of, pv);
        if let Some(details) = tranche.valuation_details(market, as_of) {
            result = result.with_details(details);
        }
        if metrics.contains(&MetricId::Dv01) || metrics.contains(&MetricId::BucketedDv01) {
            result = result.with_metric_seed(Arc::new(BaseProjection(rows.into())));
        }
        Ok(result)
    }
}

#[derive(Debug, Clone)]
pub(in crate::cds_tranche) struct BaseProjection(pub(super) Arc<[ProjectedDiscountedRow]>);

impl MetricSeed for BaseProjection {
    fn seed(&self, context: &mut MetricContext) {
        context.set_ext(self.clone());
    }
}

impl BaseProjection {
    pub(in crate::cds_tranche) fn reprice(
        &self,
        pricer: &CdsTranchePricer,
        tranche: &CdsTranche,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        let discount = market.get_discounting(tranche.discount_curve_id.as_ref())?;
        let pv = pricer.discount_projected_rows(&self.0, discount.as_ref(), as_of)?;
        // Match the selected pricer's raw path, including the Money conversion
        // before the registry applies the contract's scenario price shock.
        let amount = Money::from_model_value(pv, tranche.notional.currency())?.amount();
        Ok(apply_scenario_raw_value(tranche, amount))
    }
}
