//! FX touch option metrics module.
//!
//! Provides risk metrics for FX touch options using finite difference methods.
//! Touch options exhibit discontinuous Greeks near the barrier, so finite
//! differences are preferred over analytical formulas.

use finstack_quant_valuations_core::metrics::MetricRegistry;

/// Register FX touch option metrics with the registry.
pub(crate) fn register_fx_touch_option_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;

    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::FxTouchOption,
        metrics: [
            (Delta, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::fx_touch_option::FxTouchOption>::delta(), PositionOnly),
            (Gamma, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::fx_touch_option::FxTouchOption>::gamma(), PositionOnly),
            (Vega, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::fx_touch_option::FxTouchOption>::vega(), PositionOnly),
            (Rho, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::fx_touch_option::FxTouchOption>::rho(), NativeMoney),
            (ForeignRho, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::fx_touch_option::FxTouchOption>::foreign_rho(), NativeMoney),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined()), NativeMoney),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate()), NativeMoney),
        ]
    }
    Ok(())
}
