//! CMS swap metrics module.
//!
//! Provides risk metrics for CMS swaps:
//! - **DV01**: Combined parallel rate sensitivity (signed per positive bp)
//! - **Pv01**: Per-curve parallel rate sensitivities (`pv01::{curve}`)
//! - **BucketedDv01**: Triangular key-rate sensitivities
//! - **CrossGammaRatesVol**: Four-corner mixed projection-rate / volatility derivative
//! - **ConvexityAdjustmentRisk**: `PV(full) - PV(linear)` on `Black76` only

use crate::cms_common::{
    CmsCrossGammaTarget, ConvexityAdjustmentRiskCalculator, CrossGammaRatesVolCalculator,
};
use crate::cms_swap::CmsSwap;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::metrics::MetricRegistry;

impl CmsCrossGammaTarget for CmsSwap {
    fn projection_curve_id(&self) -> &CurveId {
        &self.forward_curve_id
    }

    fn vol_surface_id(&self) -> &CurveId {
        &self.vol_surface_id
    }

    fn has_live_option_period(&self, market: &MarketContext, as_of: Date) -> Result<bool> {
        self.validate()?;
        Ok(self
            .fixing_dates
            .iter()
            .zip(&self.payment_dates)
            .any(|(&fix, &pay)| {
                pay > as_of
                    && !crate::cms_common::cms_fixing_published(
                        market,
                        as_of,
                        fix,
                        self.cms_fixing_index_id.as_ref(),
                    )
            }))
    }
}

/// Register CMS swap metrics with the registry.
pub(crate) fn register_cms_swap_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::metrics::sensitivities::dv01::{
        Dv01CalculatorConfig, UnifiedDv01Calculator,
    };
    use finstack_quant_valuations_core::pricer::InstrumentType;

    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::CmsSwap,
        metrics: [
            (Dv01, UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_combined())),
            (Pv01, UnifiedDv01Calculator::new(
                Dv01CalculatorConfig::parallel_per_curve()
                    .with_series_id(MetricId::Pv01),
            )),
            (BucketedDv01, UnifiedDv01Calculator::new(Dv01CalculatorConfig::triangular_key_rate())),
            (CrossGammaRatesVol, CrossGammaRatesVolCalculator::<CmsSwap>(std::marker::PhantomData)),
            (ConvexityAdjustmentRisk, ConvexityAdjustmentRiskCalculator::<CmsSwap>(std::marker::PhantomData)),
        ]
    }

    Ok(())
}
