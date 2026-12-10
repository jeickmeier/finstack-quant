//! Metric registration and calculators.

use finstack_quant_valuations_core::metrics::MetricRegistry;
use finstack_quant_valuations_core::pricer::InstrumentType;

/// Register commodity option metrics with the registry.
pub(crate) fn register_commodity_spot_option_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::CommoditySpotOption,
        metrics: [
            // Forward-based greeks implemented via provider traits on CommoditySpotOption.
            (Delta, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::commodity::commodity_spot_option::CommoditySpotOption>::delta(), PositionOnly),
            (Gamma, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::commodity::commodity_spot_option::CommoditySpotOption>::gamma(), PositionOnly),
            (Vega, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::commodity::commodity_spot_option::CommoditySpotOption>::vega(), PositionOnly),
            (Vanna, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::commodity::commodity_spot_option::CommoditySpotOption>::vanna(), PositionOnly),
            (Volga, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::commodity::commodity_spot_option::CommoditySpotOption>::volga(), PositionOnly),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_discount_only()), NativeMoney),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_discount_only()), NativeMoney),
        ]
    }

    Ok(())
}
