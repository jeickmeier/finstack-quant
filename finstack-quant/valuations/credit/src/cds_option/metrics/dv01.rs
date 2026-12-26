//! CDS option discount risk with replay of calibrated underlying hazards.

use crate::cds::metrics::dv01::{
    DiscountShock, HazardReplay, calculate_credit_dv01, rate_bumped_market_with_hazard_replay,
};
use crate::cds_option::CdsOption;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
use finstack_quant_valuations_core::recalibration::{
    HazardRecalibrationAction, HazardRecalibrationRequest,
};
use std::sync::Arc;

pub(crate) struct CdsOptionDv01Calculator(pub(crate) bool);

impl MetricCalculator for CdsOptionDv01Calculator {
    fn rate_shock_basis(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &finstack_quant_core::market_data::context::MarketContext,
    ) -> Option<finstack_quant_valuations_core::metrics::ShockBasis> {
        let product = instrument.as_any().downcast_ref::<CdsOption>()?;
        crate::cds::metrics::dv01::credit_rate_shock_basis(&product.discount_curve_id, market)
    }

    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option = context.instrument_as::<CdsOption>()?.clone();
        let discount_id = option.discount_curve_id.clone();
        let hazard = context.curves.get_hazard(&option.credit_curve_id)?;
        let cds = crate::cds_option::pricer::synthetic_underlying_cds(&option, context.as_of)?;
        let exercise = crate::cds_option::spread_quadrature::Exercise::for_risk(
            &option,
            &cds,
            &context.curves,
            context.as_of,
        )?;
        let doc_clause = Some(crate::cds::metrics::market_doc_clause(&cds));
        let cds_valuation_convention = Some(cds.valuation_convention);
        // For CDX the rate move holds equivalent running par quotes fixed.
        // Re-express an upfront calibration once on the original rates, so
        // ordinary dependency replay carries those quotes to each shocked curve.
        let hazard = if option.is_cdx_market()
            && hazard
                .hazard_calibration()
                .is_some_and(|recipe| recipe.calibration_inputs() != recipe.spread_risk_inputs())
        {
            context.rebuild_hazard_curve(
                HazardRecalibrationRequest {
                    hazard,
                    source_market: Arc::clone(&context.curves),
                    target_market: Arc::clone(&context.curves),
                    discount_curve_id: discount_id.clone(),
                    doc_clause,
                    cds_valuation_convention,
                    deal_quote_override: None,
                    action: HazardRecalibrationAction::SpreadRiskCenterReplay,
                },
                "dv01",
            )?
        } else {
            hazard
        };
        let reprice = |context: &MetricContext, shock: DiscountShock<'_>| -> Result<f64> {
            let replay = HazardReplay {
                hazard: Arc::clone(&hazard),
                doc_clause,
                cds_valuation_convention,
                deal_quote_override: None,
            };
            let market =
                rate_bumped_market_with_hazard_replay(context, &discount_id, shock, [replay])?;
            exercise.reprice(&option, &cds, &market, context.as_of)
        };
        // Bloomberg CDSO §2.5 defines parallel IR DV01 as the premium change
        // for an upward move. Like CS01, key-rate buckets remain central.
        if !self.0 && option.is_cdx_market() {
            let bp = bump_config::resolve_greek_bumps(context)?.rate_bump_bp;
            let up = reprice(context, DiscountShock::ParallelBp(bp))?;
            // Use the same equivalent par quotes and unrounded exercise
            // valuation at both endpoints, including for clean-price curves.
            let center = context.curves.as_ref().clone().insert(hazard)?;
            let base = exercise.reprice(&option, &cds, &center, context.as_of)?;
            if !bp.is_finite() || bp.abs() <= 1e-12 {
                return Err(finstack_quant_core::InputError::NonPositiveValue.into());
            }
            return Ok((up - base) / bp);
        }
        calculate_credit_dv01(context, &discount_id, self.0, reprice)
    }
}
