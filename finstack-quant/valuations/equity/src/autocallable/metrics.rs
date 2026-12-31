//! Autocallable metrics module.
//!
//! Provides full greek coverage for autocallable structured products using
//! finite difference methods. Delta, Gamma and Vanna run against the
//! spot-pinned instrument (see [`crate::spot_pinned`]).
//! Note: Autocallables exhibit discontinuities near autocall barrier levels.

use crate::autocallable::Autocallable;
use crate::spot_pinned::{SpotPinnable, SpotPinnedFd};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::types::PriceId;
use finstack_quant_valuations_core::metrics::MetricRegistry;

impl SpotPinnable for Autocallable {
    fn unpinned_spot(&self) -> Option<(&PriceId, Currency)> {
        self.initial_level
            .is_none()
            .then(|| (&self.spot_id, self.notional.currency()))
    }

    fn pinned_at(&self, spot: f64, as_of: Date) -> Self {
        let mut pinned = self.clone();
        if self.strike_setting_date == Some(as_of) && self.initial_level.is_none() {
            pinned.initial_level = Some(spot);
        }
        pinned
    }
}

/// Register autocallable metrics with the registry.
pub(crate) fn register_autocallable_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::metrics::sensitivities::fd_greeks::{
        GenericFdDelta, GenericFdGamma, GenericFdVanna, GenericFdVolga,
    };
    use finstack_quant_valuations_core::pricer::InstrumentType;

    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::Autocallable,
        metrics: [
            (Vega, finstack_quant_valuations_core::metrics::sensitivities::fd_greeks::GenericFdVega),
            (Rho, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_discount_only())),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
            (Delta, SpotPinnedFd::<Autocallable, _>::new(GenericFdDelta)),
            (Gamma, SpotPinnedFd::<Autocallable, _>::new(GenericFdGamma)),
            (Vanna, SpotPinnedFd::<Autocallable, _>::new(GenericFdVanna)),
            (Volga, GenericFdVolga),
        ]
    }
    Ok(())
}
