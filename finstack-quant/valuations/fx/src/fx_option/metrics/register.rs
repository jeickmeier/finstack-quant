//! Metric registration and calculators.

use crate::fx_option::FxOption;
use finstack_quant_valuations_core::metrics::MetricRegistry;

/// Register FX option metrics with the registry.
pub(crate) fn register_fx_option_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::metrics::sensitivities::cross_factor::{
        CrossFactorCalculator, make_fx_bumper, make_rates_bumper, make_vol_bumper,
    };
    use finstack_quant_valuations_core::pricer::InstrumentType;

    // Standard metrics using macro
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::FxOption,
        metrics: [
            (Delta, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::fx_option::FxOption>::delta(), PositionOnly),
            (Gamma, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::fx_option::FxOption>::gamma(), PositionOnly),
            (Vega, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::fx_option::FxOption>::vega(), PositionOnly),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined()), NativeMoney),
            (Theta, FxOptionThetaCalculator, ThetaPeriodMoney),
            (ImpliedVol, ImpliedVolCalculator),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate()), NativeMoney),
            (Vanna, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::fx_option::FxOption>::vanna(), PositionOnly),
            (Volga, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::fx_option::FxOption>::volga(), PositionOnly),
            // Standard metrics for rho split by domestic/foreign.
            (Rho, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::fx_option::FxOption>::rho(), NativeMoney),
            (ForeignRho, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::fx_option::FxOption>::foreign_rho(), NativeMoney),
            (DeltaForward, super::delta_conventions::DeltaForwardCalculator),
            (DeltaPremiumAdjustedSpot, super::delta_conventions::DeltaPremiumAdjustedSpotCalculator),
            (DeltaPremiumAdjustedForward, super::delta_conventions::DeltaPremiumAdjustedForwardCalculator),
            (CrossGammaFxVol, CrossFactorCalculator::new(make_fx_bumper, make_vol_bumper), PositionOnly),
            (CrossGammaFxRates, CrossFactorCalculator::new(make_fx_bumper, make_rates_bumper), PositionOnly),
        ]
    }
    Ok(())
}

/// Once exercise is known, roll the exchange to the earlier of the requested
/// horizon and delivery. On delivery both legs remain in the closing mark.
struct FxOptionThetaCalculator;

impl finstack_quant_valuations_core::metrics::MetricCalculator for FxOptionThetaCalculator {
    fn calculate(
        &self,
        context: &mut finstack_quant_valuations_core::metrics::MetricContext,
    ) -> finstack_quant_core::Result<f64> {
        use finstack_quant_valuations_core::metrics::sensitivities::{
            option_greeks::OptionGreekCalculator, theta::GenericThetaAny,
        };
        let option: &FxOption = context.instrument_as()?;
        if context.as_of >= option.expiry
            && matches!(
                option.delivery,
                crate::fx_option::FxOptionDelivery::Physical { .. }
            )
        {
            GenericThetaAny.calculate(context)
        } else {
            OptionGreekCalculator::<FxOption>::theta().calculate(context)
        }
    }
}

/// Implied volatility metric for FX options.
///
/// Solves for σ such that model PV(σ) equals the observed option premium in
/// `instrument_pricing_overrides.market_quotes.quoted_premium`, using the
/// configured pricer (Hybrid solver under the hood) with log-σ
/// parameterization.
pub(crate) struct ImpliedVolCalculator;

impl finstack_quant_valuations_core::metrics::MetricCalculator for ImpliedVolCalculator {
    fn calculate(
        &self,
        context: &mut finstack_quant_valuations_core::metrics::MetricContext,
    ) -> finstack_quant_core::Result<f64> {
        let option: &FxOption = context.instrument_as()?;
        let target_price = option
            .instrument_pricing_overrides
            .market_quotes
            .required_quoted_premium()?;
        option.implied_vol(&context.curves, context.as_of, target_price)
    }
}
