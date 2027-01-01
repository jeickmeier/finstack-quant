//! Metric registration for exchange-listed commodity futures.

use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricRegistry};

struct FuturesPrice;

impl MetricCalculator for FuturesPrice {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let future: &crate::commodity::commodity_future::CommodityFuture =
            context.instrument_as()?;
        future.mark_price(&context.curves, context.as_of)
    }
}

struct Delta;

impl MetricCalculator for Delta {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let future: &crate::commodity::commodity_future::CommodityFuture =
            context.instrument_as()?;
        future.point_delta(context.as_of)
    }
}

struct PriceCurveDelta;

impl MetricCalculator for PriceCurveDelta {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let future: &crate::commodity::commodity_future::CommodityFuture =
            context.instrument_as()?;
        future.price_curve_delta(&context.curves, context.as_of)
    }
}

/// Register price, live point delta, and projected-curve delta for listed commodity futures.
pub(crate) fn register_commodity_future_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: finstack_quant_valuations_core::pricer::InstrumentType::CommodityFuture,
        metrics: [
            (FuturesPrice, FuturesPrice),
            (Delta, Delta),
        ],
        custom: [
            ("price_curve_delta", PriceCurveDelta),
        ]
    }
    Ok(())
}
