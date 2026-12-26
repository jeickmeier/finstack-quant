//! Range accrual metrics module.
//!
//! Spot and volatility exposure ends at the last observation. Parallel and
//! bucketed rate bumps continue to include any payment lag.

use super::RangeAccrual;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricRegistry};

/// Run the generic spot/volatility stencil while observations remain.
struct RangeGreek<C>(C);

impl<C: MetricCalculator> MetricCalculator for RangeGreek<C> {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let range: &RangeAccrual = context.instrument_as()?;
        if range.expiry().is_some_and(|date| context.as_of >= date) {
            return Ok(0.0);
        }
        self.0.calculate(context)
    }
}

/// Register range accrual metrics with the registry.
pub(crate) fn register_range_accrual_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::metrics::sensitivities::fd_greeks::{
        GenericFdDelta, GenericFdGamma, GenericFdVanna, GenericFdVega, GenericFdVolga,
    };
    use finstack_quant_valuations_core::pricer::InstrumentType;

    {
        finstack_quant_valuations_core::register_metrics! {
            registry: registry,
            instrument: InstrumentType::RangeAccrual,
            metrics: [
                (Vega, RangeGreek(GenericFdVega)),
                // Rho: discount-curve-only central bump, repriced with the requested model.
                (Rho, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_discount_only())),
                (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
                (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
                (Delta, RangeGreek(GenericFdDelta)),
                (Gamma, RangeGreek(GenericFdGamma)),
                (Vanna, RangeGreek(GenericFdVanna)),
                (Volga, RangeGreek(GenericFdVolga)),
            ]
        }
    }
    Ok(())
}
