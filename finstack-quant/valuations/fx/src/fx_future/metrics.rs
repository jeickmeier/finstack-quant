//! Metric registration for exchange-listed FX futures.

use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricRegistry};

struct FuturesPrice;

impl MetricCalculator for FuturesPrice {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let future: &crate::fx_future::FxFuture = context.instrument_as()?;
        future.mark_price(&context.curves, context.as_of)
    }
}

struct Delta;

impl MetricCalculator for Delta {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let future: &crate::fx_future::FxFuture = context.instrument_as()?;
        if context.as_of > future.terms.last_trading_date || future.terms.settlement_price.is_some()
        {
            return Ok(0.0);
        }
        future.futures_price_delta()
    }
}

/// Register fair price, point delta, and curve DV01 for listed FX futures.
pub(crate) fn register_fx_future_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: finstack_quant_valuations_core::pricer::InstrumentType::FxFuture,
        metrics: [
            (FuturesPrice, FuturesPrice),
            (Delta, Delta),
            (Fx01, finstack_quant_valuations_core::metrics::sensitivities::fx01::GenericFx01Calculator),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
        ]
    }
    Ok(())
}
