//! Barrier option metrics module.
//!
//! Provides full greek coverage for barrier options using finite difference methods.
//! Delta and Gamma use generic FD calculators, with a batched fast path for
//! continuous analytical barrier options.
//! Note: Barrier options exhibit discontinuous greeks near the barrier level.

use crate::exotics::barrier_option::types::BarrierOption;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricRegistry};
use finstack_quant_valuations_core::pricer::ModelKey;

#[derive(Clone, Copy)]
struct BarrierFdGreeks {
    spot_bump_bits: u64,
    vol_bump_bits: u64,
    values: [f64; 5],
}

enum BarrierFdKind {
    Delta,
    Gamma,
    Vega,
    Vanna,
    Volga,
}

impl BarrierFdKind {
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

impl MetricCalculator for BarrierFdKind {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        use finstack_quant_valuations_core::metrics::sensitivities::fd_greeks::{
            GenericFdDelta, GenericFdGamma, GenericFdVanna, GenericFdVega, GenericFdVolga,
        };

        if context
            .pricing_model()
            .is_none_or(|model| model == ModelKey::BarrierBSContinuous)
        {
            let bumps = bump_config::resolve_greek_bumps(context)?;
            let spot_bits = bumps.spot_bump_decimal.to_bits();
            let vol_bits = bumps.vol_bump_decimal.to_bits();
            if let Some(cached) = context.ext::<BarrierFdGreeks>()
                && cached.spot_bump_bits == spot_bits
                && cached.vol_bump_bits == vol_bits
            {
                return Ok(cached.values[self.index()]);
            }
            let seed = context
                .ext::<crate::exotics::barrier_option::pricer::BarrierContinuousSeed>()
                .cloned();
            let barrier: &BarrierOption = context.instrument_as()?;
            if let Some(values) =
                crate::exotics::barrier_option::pricer::compute_continuous_fd_greeks(
                    barrier,
                    &context.curves,
                    context.as_of,
                    bumps,
                    seed.as_ref(),
                )?
            {
                context.set_ext(BarrierFdGreeks {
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

/// Register barrier option metrics with the registry.
pub(crate) fn register_barrier_option_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;

    {
        finstack_quant_valuations_core::register_metrics! {
            registry: registry,
            instrument: InstrumentType::BarrierOption,
            metrics: [
                (Vega, BarrierFdKind::Vega),
                (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
                (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
                (Delta, BarrierFdKind::Delta),
                (Gamma, BarrierFdKind::Gamma),
                (Vanna, BarrierFdKind::Vanna),
                (Volga, BarrierFdKind::Volga),
            ]
        }
    }
    Ok(())
}
