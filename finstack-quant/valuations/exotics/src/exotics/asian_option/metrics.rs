//! Reprice the selected Asian model, including the same pilot and pricing
//! stream assignments on each finite-difference leg.

use finstack_quant_valuations_core::metrics::{
    MetricRegistry,
    sensitivities::fd_greeks::{
        GenericFdDelta, GenericFdGamma, GenericFdVanna, GenericFdVega, GenericFdVolga,
    },
};

/// Register Asian option metrics with the registry.
pub(crate) fn register_asian_option_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;

    {
        finstack_quant_valuations_core::register_metrics! {
            registry: registry,
            instrument: InstrumentType::AsianOption,
            metrics: [
                (Vega, GenericFdVega),
                (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
                (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
                (Delta, GenericFdDelta),
                (Gamma, GenericFdGamma),
                (Vanna, GenericFdVanna),
                (Volga, GenericFdVolga),
            ]
        }
    }
    Ok(())
}
