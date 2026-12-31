//! Metric registration and calculators.

use crate::quanto_option::QuantoOption;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricCalculator;
use finstack_quant_valuations_core::metrics::MetricContext;
use finstack_quant_valuations_core::metrics::MetricRegistry;
use finstack_quant_valuations_core::metrics::bump_scalar_price;

/// Register quanto option metrics with the registry.
pub(crate) fn register_quanto_option_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;

    // Theta is one of the universal metrics every family registry carries.
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::QuantoOption,
        metrics: [
            (Delta, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::quanto_option::QuantoOption>::delta()),
            (Gamma, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::quanto_option::QuantoOption>::gamma()),
            (Vega, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::quanto_option::QuantoOption>::vega()),
            (Rho, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::quanto_option::QuantoOption>::rho()),
            (ForeignRho, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::quanto_option::QuantoOption>::foreign_rho()),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
            (Vanna, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::quanto_option::QuantoOption>::vanna()),
            (Volga, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::quanto_option::QuantoOption>::volga()),
            // FX-specific and correlation metrics.
            (Fx01, Fx01Calculator),
            (FxVega, super::fx_vega::FxVegaCalculator),
            (Correlation01, super::correlation01::Correlation01Calculator),
        ]
    }
    Ok(())
}

/// FX01 calculator for quanto options.
///
/// Computes FX01 as a fixed ±1% relative FX scenario on unrounded raw prices:
/// `(PV(+1%) - PV(-1%)) / 2`.
pub struct Fx01Calculator;

impl Fx01Calculator {
    /// Fixed relative FX01 shock (1% = 0.01).
    const FX01_BUMP: f64 = 0.01;
}

impl MetricCalculator for Fx01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option: &QuantoOption = context.instrument_as()?;
        let as_of = context.as_of;

        if crate::market_inputs::greeks_expired(option.day_count, as_of, option.expiry)? {
            return Ok(0.0);
        }

        let (market_up, market_down) = match option.fx_spot_id.as_ref() {
            Some(fx_spot_id) => (
                bump_scalar_price(context.curves.as_ref(), fx_spot_id, Self::FX01_BUMP)?,
                bump_scalar_price(context.curves.as_ref(), fx_spot_id, -Self::FX01_BUMP)?,
            ),
            None => (
                crate::market_inputs::fx_matrix_bumped_market(
                    context.curves.as_ref(),
                    option.base_currency,
                    option.quote_currency,
                    as_of,
                    Self::FX01_BUMP,
                )?,
                crate::market_inputs::fx_matrix_bumped_market(
                    context.curves.as_ref(),
                    option.base_currency,
                    option.quote_currency,
                    as_of,
                    -Self::FX01_BUMP,
                )?,
            ),
        };
        let pv_up = option.value_raw(&market_up, as_of)?;
        let pv_down = option.value_raw(&market_down, as_of)?;

        let result = (pv_up - pv_down) / 2.0;
        if !result.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "QuantoOption Fx01 produced non-finite result: {result}"
            )));
        }
        Ok(result)
    }
}
