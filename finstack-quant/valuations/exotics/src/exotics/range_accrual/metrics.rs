//! Range accrual metrics module.
//!
//! Spot and volatility bumps preserve the base contract's range. Parallel
//! and bucketed rate bumps continue to include any payment lag.

use super::{BoundsType, RangeAccrual, pricer::asset_spot};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricRegistry};
use std::sync::Arc;

/// Run the generic spot/volatility stencil against one fixed corridor.
struct RangeGreek<C>(C);

impl<C: MetricCalculator> MetricCalculator for RangeGreek<C> {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let range: &RangeAccrual = context.instrument_as()?;
        if range.expiry().is_some_and(|date| context.as_of >= date) {
            return Ok(0.0);
        }
        if range.terms.bounds_type == BoundsType::Absolute {
            return self.0.calculate(context);
        }

        // Re-resolving the bounds at each bumped spot would move both strikes
        // with the underlying and suppress delta, gamma and vanna.
        let spot = asset_spot(range, &context.curves)?;
        let mut pinned = range.clone();
        pinned.terms.lower_bound = range.terms.effective_lower_bound(spot);
        pinned.terms.upper_bound = range.terms.effective_upper_bound(spot);
        pinned.terms.bounds_type = BoundsType::Absolute;
        context.with_instrument(Arc::new(pinned), |ctx| self.0.calculate(ctx))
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
