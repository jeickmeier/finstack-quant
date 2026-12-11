//! Metric registration and calculators.

use crate::quanto_option::QuantoOption;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricCalculator;
use finstack_quant_valuations_core::metrics::MetricContext;
use finstack_quant_valuations_core::metrics::MetricRegistry;
use finstack_quant_valuations_core::metrics::bump_scalar_price;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;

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
            (Delta, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::quanto_option::QuantoOption>::delta(), PositionOnly),
            (Gamma, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::quanto_option::QuantoOption>::gamma(), PositionOnly),
            (Vega, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::quanto_option::QuantoOption>::vega(), PositionOnly),
            (Rho, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::quanto_option::QuantoOption>::rho(), NativeMoney),
            (ForeignRho, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::quanto_option::QuantoOption>::foreign_rho(), NativeMoney),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined()), NativeMoney),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate()), NativeMoney),
            (Vanna, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::quanto_option::QuantoOption>::vanna(), PositionOnly),
            (Volga, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::quanto_option::QuantoOption>::volga(), PositionOnly),
            // FX-specific and correlation metrics.
            (Fx01, Fx01Calculator, NativeMoney),
            (FxVega, super::fx_vega::FxVegaCalculator),
            (Correlation01, super::correlation01::Correlation01Calculator),
        ]
    }
    Ok(())
}

/// FX01 calculator for quanto options.
///
/// Computes FX delta (FX rate sensitivity) using a central finite difference
/// against a relative SPOT bump. Quanto options have payoffs dependent on an
/// equity in one currency but settled in another; FX delta measures sensitivity
/// to changes in the FX exchange rate between those currencies.
pub struct Fx01Calculator;

impl MetricCalculator for Fx01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let spot_bump = bump_config::resolve(context)?.spot_bump_decimal;
        let option: &QuantoOption = context.instrument_as()?;
        let as_of = context.as_of;

        if crate::market_inputs::greeks_expired(option.day_count, as_of, option.expiry)? {
            return Ok(0.0);
        }

        let (market_up, market_down) = match option.fx_spot_id.as_ref() {
            Some(fx_spot_id) => (
                bump_scalar_price(context.curves.as_ref(), fx_spot_id, spot_bump)?,
                bump_scalar_price(context.curves.as_ref(), fx_spot_id, -spot_bump)?,
            ),
            None => (
                crate::market_inputs::fx_matrix_bumped_market(
                    context.curves.as_ref(),
                    option.base_currency,
                    option.quote_currency,
                    as_of,
                    spot_bump,
                )?,
                crate::market_inputs::fx_matrix_bumped_market(
                    context.curves.as_ref(),
                    option.base_currency,
                    option.quote_currency,
                    as_of,
                    -spot_bump,
                )?,
            ),
        };
        let pv_up = option.value(&market_up, as_of)?.amount();
        let pv_down = option.value(&market_down, as_of)?.amount();

        // Fx01 is the cash P&L for a 1% relative FX move, not a derivative
        // per one unit of spot: normalise the ±`spot_bump` central difference
        // by the bump width expressed in 1% units (2.0 at the 1% default).
        Ok((pv_up - pv_down) / (2.0 * spot_bump * 100.0))
    }
}
