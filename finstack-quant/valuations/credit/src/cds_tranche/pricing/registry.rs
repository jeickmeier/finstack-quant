//! Registry adapter and request-local tranche cashflows for discount risk.

use super::CdsTranchePricer;
use crate::cds_tranche::CdsTranche;
use crate::cds_tranche::TrancheProjection;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::Instrument;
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

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let tranche = expect_inst::<CdsTranche>(instrument, InstrumentType::CdsTranche)?;
        let pv = CdsTranchePricer::for_tranche(tranche, market)
            .and_then(|pricer| pricer.price_tranche_raw(tranche, market, as_of))
            .map_err(|error| {
                PricingError::from_core(
                    error,
                    PricingErrorContext::from_instrument(tranche).model(ModelKey::HazardRate),
                )
            })?;
        Ok((pv, tranche.notional.currency()))
    }

    fn price_for_metrics_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
        metrics: &[MetricId],
    ) -> Result<ValuationResult, PricingError> {
        let tranche = expect_inst::<CdsTranche>(instrument, InstrumentType::CdsTranche)?;
        let report = CdsTranchePricer::for_tranche(tranche, market)
            .and_then(|pricer| pricer.project(tranche, market, as_of))
            .map_err(|e| {
                PricingError::from_core(
                    e,
                    PricingErrorContext::from_instrument(tranche).model(ModelKey::HazardRate),
                )
            })?;
        let mut result = ValuationResult::stamped(tranche.id(), as_of, report.pv);
        if let Some(details) = tranche.valuation_details(market, as_of) {
            result = result.with_details(details);
        }
        if !metrics.is_empty() {
            result = result.with_metric_seed(Arc::new(BaseProjection(Arc::new(report))));
        }
        Ok(result)
    }
}

#[derive(Debug, Clone)]
pub(in crate::cds_tranche) struct BaseProjection(pub(in crate::cds_tranche) Arc<TrancheProjection>);

impl MetricSeed for BaseProjection {
    fn seed(&self, context: &mut MetricContext) {
        context.set_ext(self.clone());
    }
}
