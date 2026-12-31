//! CDS option discount risk with replay of calibrated underlying hazards.

use crate::cds::metrics::dv01::{
    DiscountShock, HazardReplay, calculate_credit_dv01, rate_bumped_market_with_hazard_replay,
};
use crate::cds_option::{CdsOption, estimate::Estimate};
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
use finstack_quant_valuations_core::metrics::{MetricId, format_key_rate_label};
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
        if let Some(outcome) = &option.outcome {
            let mut cash_risk = 0.0;
            let due = option.exercise_settlement_date.unwrap_or(option.expiry);
            if let Some(amount) = outcome.cash()
                && due > context.as_of
                && amount.amount() != 0.0
            {
                use finstack_quant_core::market_data::traits::Discounting;
                cash_risk =
                    calculate_credit_dv01(context, &discount_id, self.0, |context, shock| {
                        let market = rate_bumped_market_with_hazard_replay(
                            context,
                            &discount_id,
                            shock,
                            [],
                        )?;
                        Ok(amount.amount()
                            * market
                                .get_discount(&discount_id)?
                                .df_between_dates(context.as_of, due)?)
                    })?;
            }
            let metric = if self.0 {
                MetricId::BucketedDv01
            } else {
                MetricId::Dv01
            };
            return Ok(cash_risk + outcome.delivered_metric(context, metric)?);
        }
        let cds = crate::cds_option::pricer::synthetic_underlying_cds(&option, context.as_of)?;
        let exercise = crate::cds_option::spread_quadrature::Exercise::for_risk(
            &option,
            &cds,
            &context.curves,
            context.as_of,
        )?;
        let settings = bump_config::resolve(context)?;
        let bp = settings.rate_bump_bp;
        finstack_quant_core::validation::validate_f64_positive(bp, "CDS option rate shock in bp")?;
        let hazard = if option.depleted() {
            None
        } else {
            Some(context.curves.get_hazard(&option.credit_curve_id)?)
        };
        let doc_clause = Some(crate::cds::metrics::market_doc_clause(&cds));
        let cds_valuation_convention = Some(cds.valuation_convention);
        // For CDX the rate move holds equivalent running par quotes fixed.
        // Re-express an upfront calibration once on the original rates, so
        // ordinary dependency replay carries those quotes to each shocked curve.
        let hazard = if let Some(hazard) = hazard.as_ref()
            && option.is_cdx_market()
            && hazard
                .hazard_calibration()
                .is_some_and(|recipe| recipe.calibration_inputs() != recipe.spread_risk_inputs())
        {
            Some(context.rebuild_hazard_curve(
                HazardRecalibrationRequest {
                    hazard: Arc::clone(hazard),
                    source_market: Arc::clone(&context.curves),
                    target_market: Arc::clone(&context.curves),
                    discount_curve_id: discount_id.clone(),
                    doc_clause,
                    cds_valuation_convention,
                    deal_quote_override: None,
                    action: HazardRecalibrationAction::SpreadRiskCenterReplay,
                },
                "dv01",
            )?)
        } else {
            hazard
        };
        let reprice = |context: &MetricContext, shock: DiscountShock<'_>| -> Result<Estimate> {
            let replays = hazard.iter().map(|h| HazardReplay {
                hazard: Arc::clone(h),
                doc_clause,
                cds_valuation_convention,
                deal_quote_override: None,
            });
            let market =
                rate_bumped_market_with_hazard_replay(context, &discount_id, shock, replays)?;
            exercise.reprice(&option, &cds, &market, context.as_of)
        };
        if !self.0 && option.is_cdx_market() {
            let up = reprice(context, DiscountShock::ParallelBp(bp))?;
            let base = if let Some(hazard) = hazard {
                let center = context.curves.as_ref().clone().insert(hazard)?;
                exercise.reprice(&option, &cds, &center, context.as_of)?
            } else {
                exercise.reprice(&option, &cds, &context.curves, context.as_of)?
            };
            return Ok(up.difference(base, bp)?.publish(context, &MetricId::Dv01));
        }
        let mut endpoints = Vec::new();
        let total = calculate_credit_dv01(context, &discount_id, self.0, |ctx, shock| {
            let mark = reprice(ctx, shock)?;
            endpoints.push(mark);
            Ok(mark.value)
        })?;
        if self.0 {
            use finstack_quant_valuations_core::metrics::sensitivities::dv01::rate_quote_bucket_labels;
            let curve = context.curves.get_discount(&discount_id)?;
            let labels = if let Some(recipe) = curve.rate_calibration() {
                let fit = recipe.execution.fit().ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "missing CDS option rate quote bindings".into(),
                    )
                })?;
                rate_quote_bucket_labels(&discount_id, &fit.bindings)?
            } else {
                settings
                    .dv01_buckets_years
                    .iter()
                    .map(|&t| format_key_rate_label(t))
                    .collect()
            };
            let id = MetricId::composite(&MetricId::BucketedDv01, &[discount_id.as_str()]);
            return Ok(
                Estimate::buckets(context, &id, &labels, &endpoints, bp, total)?
                    .publish(context, &MetricId::BucketedDv01),
            );
        }
        let [up, down] = endpoints.as_slice() else {
            return Err(finstack_quant_core::Error::Internal(
                "Missing CDS option DV01 repricings".into(),
            ));
        };
        Ok(up
            .difference(*down, 2.0 * bp)?
            .publish(context, &MetricId::Dv01))
    }
}
