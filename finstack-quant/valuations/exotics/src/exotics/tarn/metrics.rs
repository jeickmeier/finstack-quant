//! TARN metrics module.
//!
//! Provides DV01 and bucketed DV01 for TARN instruments.
//! Full MC-based Greeks will be added when MC pricers are implemented.

use finstack_quant_valuations_core::metrics::MetricRegistry;

/// Register TARN metrics with the registry.
pub(crate) fn register_tarn_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::metrics::sensitivities::dv01::{
        Dv01CalculatorConfig, UnifiedDv01Calculator,
    };
    use finstack_quant_valuations_core::pricer::InstrumentType;

    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::Tarn,
        metrics: [
            (BucketedDv01, UnifiedDv01Calculator::new(
                Dv01CalculatorConfig::triangular_key_rate(),
            ), NativeMoney),
            (Dv01, UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_combined()), NativeMoney),
        ]
    }
    Ok(())
}
