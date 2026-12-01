//! The FX family: spot, forwards, swaps, NDFs, futures and FX options.

use finstack_quant_valuations_core::metrics::{DuplicateMetricRegistration, MetricRegistry};
use finstack_quant_valuations_core::pricer::{
    Family, InstrumentType, ModelKey, PricerRegistry, PricingError,
};
use finstack_quant_valuations_core::register_generic;

/// Registration unit for the FX instruments.
pub static FX: Family = Family::new("fx", register_pricers, register_metrics);

fn register_pricers(registry: &mut PricerRegistry) -> Result<(), PricingError> {
    register_generic!(registry, InstrumentType::FxSpot, crate::fx_spot::FxSpot);
    register_generic!(
        registry,
        InstrumentType::FxForward,
        crate::fx_forward::FxForward
    );
    register_generic!(registry, InstrumentType::FxSwap, crate::fx_swap::FxSwap);
    register_generic!(registry, InstrumentType::Ndf, crate::ndf::Ndf);
    register_generic!(
        registry,
        InstrumentType::FxFuture,
        crate::fx_future::FxFuture
    );
    register_generic!(
        registry,
        InstrumentType::FxFutureOption,
        crate::fx_future_option::FxFutureOption
    );
    register_generic!(
        registry,
        InstrumentType::FxVarianceSwap,
        crate::fx_variance_swap::FxVarianceSwap
    );

    // FX option: registered under the lognormal `Black76` key; the pricer
    // itself is Garman-Kohlhagen spot-form (mathematically equivalent via
    // the CIP forward). See `FxOption::default_model`.
    register_generic!(
        registry,
        InstrumentType::FxOption,
        crate::fx_option::FxOption,
        ModelKey::Black76
    );
    register_generic!(
        registry,
        InstrumentType::FxDigitalOption,
        crate::fx_digital_option::FxDigitalOption,
        ModelKey::Black76
    );
    register_generic!(
        registry,
        InstrumentType::FxTouchOption,
        crate::fx_touch_option::FxTouchOption,
        ModelKey::Black76
    );
    registry.register(crate::fx_barrier_option::pricer::FxBarrierOptionMcPricer::default())?;
    registry.register(crate::fx_barrier_option::pricer::FxBarrierOptionAnalyticalPricer)?;
    register_generic!(
        registry,
        InstrumentType::QuantoOption,
        crate::quanto_option::QuantoOption,
        ModelKey::QuantoBS
    );
    Ok(())
}

fn register_metrics(registry: &mut MetricRegistry) -> Result<(), DuplicateMetricRegistration> {
    crate::fx_spot::metrics::register_fx_spot_metrics(registry)?;
    crate::fx_swap::metrics::register_fx_swap_metrics(registry)?;
    crate::fx_forward::metrics::register_fx_forward_metrics(registry)?;
    crate::fx_future::metrics::register_fx_future_metrics(registry)?;
    crate::fx_future_option::register_fx_future_option_metrics(registry)?;
    crate::ndf::metrics::register_ndf_metrics(registry)?;
    crate::fx_option::metrics::register_fx_option_metrics(registry)?;
    crate::fx_variance_swap::metrics::register_fx_variance_swap_metrics(registry)?;
    crate::fx_barrier_option::metrics::register_fx_barrier_option_metrics(registry)?;
    crate::fx_digital_option::metrics::register_fx_digital_option_metrics(registry)?;
    crate::fx_touch_option::metrics::register_fx_touch_option_metrics(registry)?;
    crate::quanto_option::metrics::register_quanto_option_metrics(registry)?;
    Ok(())
}
