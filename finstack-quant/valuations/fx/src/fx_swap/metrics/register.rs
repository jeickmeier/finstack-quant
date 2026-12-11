//! Metric registration and calculators.

use crate::fx_swap::FxSwap;
use crate::fx_swap::pricing_helper::FxSwapPricingContext;
use finstack_quant_valuations_core::metrics::MetricCalculator;
use finstack_quant_valuations_core::metrics::MetricContext;
use finstack_quant_valuations_core::metrics::MetricRegistry;

/// Register all FX Swap metrics with the registry
pub(crate) fn register_fx_swap_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::metrics::sensitivities::fx01::GenericFx01Calculator;
    use finstack_quant_valuations_core::pricer::InstrumentType;

    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::FxSwap,
        metrics: [
            (Fx01, GenericFx01Calculator, NativeMoney),
            (Dv01Domestic, super::ir01::FxSwapIr01(super::ir01::Ir01Curve::Domestic)),
            (Dv01Foreign, super::ir01::FxSwapIr01(super::ir01::Ir01Curve::Foreign)),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined()), NativeMoney),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate()), NativeMoney),
        ],
        custom: [
            ("base_leg_pv", BaseLegPv, NativeMoney),
            ("forward_points", ForwardPoints),
        ]
    }
    Ok(())
}

/// Base-leg PV calculator for FX swaps.
///
/// The signed PV of the outstanding base-currency cash (receive base at the
/// near date, pay base at the far date, each discounted on the foreign curve),
/// translated to the quote currency at the model spot rate. A settled near
/// leg drops out, and the metric is zero once the far date has passed.
pub(crate) struct BaseLegPv;

impl MetricCalculator for BaseLegPv {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let fx_swap: &FxSwap = context.instrument_as()?;
        if crate::market_inputs::event_has_occurred(fx_swap.far_date, context.as_of) {
            return Ok(0.0);
        }
        let curves = std::sync::Arc::clone(&context.curves);
        let as_of = context.as_of;

        // Use shared pricing context for consistent calculations
        let ctx = FxSwapPricingContext::build(fx_swap, &curves, as_of)?;

        // Since model_forward * df_dom_far == model_spot * df_for_far,
        // base-leg PV = model_spot * notional * (df_for_near - df_for_far)
        //             = pv_foreign_leg_base * model_spot.
        Ok(ctx.pv_foreign_leg_base() * ctx.model_spot)
    }
}

/// Forward points (far rate - near rate).
///
/// Forward points represent the interest rate differential between the two
/// currencies expressed in FX terms. When domestic rates exceed foreign rates,
/// forward points are positive (forward at premium).
///
/// Computes forward points as `far_rate - near_rate`, where the near rate is
/// either provided on the instrument or sourced from the FX matrix, and the far
/// rate is either provided or derived from covered interest parity using the
/// discount curves.
pub(crate) struct ForwardPoints;

impl MetricCalculator for ForwardPoints {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let fx_swap: &FxSwap = context.instrument_as()?;
        if crate::market_inputs::event_has_occurred(fx_swap.far_date, context.as_of) {
            return Ok(0.0);
        }
        let curves = std::sync::Arc::clone(&context.curves);
        let as_of = context.as_of;

        // Use shared pricing context for consistent calculations
        let ctx = FxSwapPricingContext::build(fx_swap, &curves, as_of)?;

        Ok(ctx.forward_points())
    }
}
