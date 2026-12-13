//! Asian option metrics module.
//!
//! Provides full greek coverage for Asian options using finite difference methods.
//! Delta and Gamma use generic FD calculators, with a batched CRN fast path
//! for `ModelKey::MonteCarloGBM`.

use crate::exotics::asian_option::types::AsianOption;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricRegistry};
use finstack_quant_valuations_core::pricer::ModelKey;

#[derive(Clone, Copy)]
struct AsianFdGreeks {
    spot_bump_bits: u64,
    vol_bump_bits: u64,
    values: [f64; 5],
}

enum AsianFdKind {
    Delta,
    Gamma,
    Vega,
    Vanna,
    Volga,
}

impl AsianFdKind {
    fn index(&self) -> usize {
        match self {
            Self::Delta => 0,
            Self::Gamma => 1,
            Self::Vega => 2,
            Self::Vanna => 3,
            Self::Volga => 4,
        }
    }
}

impl MetricCalculator for AsianFdKind {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        use finstack_quant_valuations_core::metrics::sensitivities::fd_greeks::{
            GenericFdDelta, GenericFdGamma, GenericFdVanna, GenericFdVega, GenericFdVolga,
        };

        if context.pricing_model() == Some(ModelKey::MonteCarloGBM) {
            let bumps = bump_config::resolve_greek_bumps(context)?;
            let spot_bits = bumps.spot_bump_decimal.to_bits();
            let vol_bits = bumps.vol_bump_decimal.to_bits();
            if let Some(cached) = context.ext::<AsianFdGreeks>()
                && cached.spot_bump_bits == spot_bits
                && cached.vol_bump_bits == vol_bits
            {
                return Ok(cached.values[self.index()]);
            }
            let seed = context
                .ext::<crate::exotics::asian_option::pricer::AsianMcSeed>()
                .cloned();
            let asian: &AsianOption = context.instrument_as()?;
            if let Some(values) = crate::exotics::asian_option::pricer::compute_mc_fd_greeks(
                asian,
                &context.curves,
                context.as_of,
                bumps,
                seed.as_ref(),
            )? {
                context.set_ext(AsianFdGreeks {
                    spot_bump_bits: spot_bits,
                    vol_bump_bits: vol_bits,
                    values,
                });
                return Ok(values[self.index()]);
            }
        }

        match self {
            Self::Delta => GenericFdDelta.calculate(context),
            Self::Gamma => GenericFdGamma.calculate(context),
            Self::Vega => GenericFdVega.calculate(context),
            Self::Vanna => GenericFdVanna.calculate(context),
            Self::Volga => GenericFdVolga.calculate(context),
        }
    }
}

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
                (Vega, AsianFdKind::Vega),
                (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
                (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
                (Delta, AsianFdKind::Delta),
                (Gamma, AsianFdKind::Gamma),
                (Vanna, AsianFdKind::Vanna),
                (Volga, AsianFdKind::Volga),
            ]
        }
    }
    Ok(())
}
