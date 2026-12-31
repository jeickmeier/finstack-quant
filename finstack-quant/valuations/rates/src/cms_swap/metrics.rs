//! CMS swap metrics module.
//!
//! Provides risk metrics for CMS swaps:
//! - **DV01**: Combined parallel rate sensitivity (signed per positive bp)
//! - **Pv01**: Per-curve parallel rate sensitivities (`pv01::{curve}`)
//! - **BucketedDv01**: Triangular key-rate sensitivities
//! - **ConvexityAdjustmentRisk**: `PV(full) - PV(linear)` on `Black76` only

use finstack_quant_valuations_core::metrics::MetricRegistry;

/// Register CMS swap metrics with the registry.
pub(crate) fn register_cms_swap_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::metrics::sensitivities::dv01::{
        Dv01CalculatorConfig, UnifiedDv01Calculator,
    };
    use finstack_quant_valuations_core::pricer::InstrumentType;

    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::CmsSwap,
        metrics: [
            (Dv01, UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_combined())),
            (Pv01, UnifiedDv01Calculator::new(
                Dv01CalculatorConfig::parallel_per_curve()
                    .with_series_id(MetricId::Pv01),
            )),
            (BucketedDv01, UnifiedDv01Calculator::new(Dv01CalculatorConfig::triangular_key_rate())),
            (ConvexityAdjustmentRisk, crate::cms_common::ConvexityAdjustmentRiskCalculator::<crate::cms_swap::CmsSwap>(std::marker::PhantomData)),
        ]
    }

    Ok(())
}
