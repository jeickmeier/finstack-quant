use finstack_quant_core::Result;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::RateCalibrationRecipe;
use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::{Instrument, RatesCurveKind};
use finstack_quant_valuations_core::metrics::ShockBasis;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::sensitivities::dv01::{
    Dv01CalculatorConfig, UnifiedDv01Calculator, rate_quote_dv01_series,
};
use finstack_quant_valuations_core::metrics::{
    MetricCalculator, MetricContext, MetricId, sensitivity_central_diff,
};
use finstack_quant_valuations_core::recalibration::{QuoteBump, RateMarketRecalibrationRequest};
use std::sync::Arc;

pub(crate) struct RateDv01(pub(crate) bool);

struct ReplayCurves<'a> {
    discount_id: &'a CurveId,
    discount_recipe: &'a RateCalibrationRecipe,
    forward: Option<(&'a CurveId, &'a RateCalibrationRecipe)>,
}

/// The same recipe selection governs pricing and the basis reported to holders.
fn replay_curves<'a>(
    instrument: &dyn Instrument,
    market: &'a MarketContext,
    curves: &'a [(CurveId, RatesCurveKind)],
) -> Option<ReplayCurves<'a>> {
    let [(discount_id, RatesCurveKind::Discount), remaining @ ..] = curves else {
        return None;
    };
    // Discovery already validated both roles. Parametric discounting has no
    // nodal calibration recipe and takes the direct zero-rate shock.
    let discount_recipe = market.curve(discount_id)?.discount()?.rate_calibration()?;
    let fra = instrument.key() == finstack_quant_valuations_core::pricer::InstrumentType::Fra;
    let forward = match remaining {
        [(id, RatesCurveKind::Forward)] => {
            let recipe = market.curve(id)?.forward()?.rate_calibration()?;
            if fra && crate::fra::metrics::uses_basis_quotes(recipe) {
                return None;
            }
            Some((id, recipe))
        }
        [] if !fra => None,
        _ => return None,
    };
    Some(ReplayCurves {
        discount_id,
        discount_recipe,
        forward,
    })
}

impl RateDv01 {
    fn direct(&self, is_irs: bool) -> UnifiedDv01Calculator {
        let calc = UnifiedDv01Calculator::new(if self.0 {
            Dv01CalculatorConfig::triangular_key_rate()
        } else {
            Dv01CalculatorConfig::parallel_combined()
        });
        if is_irs {
            calc.with_reprice(crate::irs::pricer::reprice_irs_rate_risk)
        } else {
            calc
        }
    }
}

impl MetricCalculator for RateDv01 {
    fn rate_shock_basis(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
    ) -> Option<ShockBasis> {
        let is_irs =
            instrument.key() == finstack_quant_valuations_core::pricer::InstrumentType::Irs;
        let curves = self
            .direct(is_irs)
            .collect_curves(instrument, market)
            .ok()?;
        Some(if replay_curves(instrument, market, &curves).is_some() {
            ShockBasis::RateQuote
        } else {
            ShockBasis::DirectRate
        })
    }

    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let is_irs =
            context.instrument.key() == finstack_quant_valuations_core::pricer::InstrumentType::Irs;
        let direct = self.direct(is_irs);
        let curves = direct.collect_curves(context.instrument.as_ref(), &context.curves)?;
        let Some(ReplayCurves {
            discount_id,
            discount_recipe,
            forward,
        }) = replay_curves(context.instrument.as_ref(), &context.curves, &curves)
        else {
            if is_irs
                && let Some(total) = crate::irs::pricer::try_analytical_rate_dv01(context, self.0)?
            {
                return Ok(total);
            }
            return direct.calculate(context);
        };
        let metric_name = if self.0 { "bucketed_dv01" } else { "dv01" };
        let reprice = |bump| {
            let request = match &forward {
                Some((forward_id, _)) => RateMarketRecalibrationRequest::LinkedDiscountForward {
                    market: Arc::clone(&context.curves),
                    discount_curve_id: discount_id.clone(),
                    forward_curve_id: (*forward_id).clone(),
                    bump,
                },
                None => RateMarketRecalibrationRequest::SingleOis {
                    market: Arc::clone(&context.curves),
                    curve_id: discount_id.clone(),
                    bump,
                },
            };
            let bumped =
                crate::rate_recalibration::rebuild_rate_market(context, request, metric_name)?;
            context.reprice_raw(&bumped, context.as_of)
        };
        let bump_bp = bump_config::resolve(context)?.rate_bump_bp;
        if !self.0 {
            return sensitivity_central_diff(
                reprice(QuoteBump::ParallelBp(bump_bp))?,
                reprice(QuoteBump::ParallelBp(-bump_bp))?,
                bump_bp,
            );
        }
        let discount_series =
            rate_quote_dv01_series(discount_id, discount_recipe, bump_bp, reprice)?;
        let mut result = vec![(discount_id.clone(), discount_series)];
        if let Some((id, recipe)) = &forward {
            result.push((
                (*id).clone(),
                rate_quote_dv01_series(id, recipe, bump_bp, reprice)?,
            ));
        }
        let total = neumaier_sum(
            result
                .iter()
                .flat_map(|(_, series)| series.iter().map(|(_, value)| *value)),
        )?;
        for (id, series) in result {
            context.store_bucketed_series(
                MetricId::composite(&MetricId::BucketedDv01, &[id.as_str()]),
                series,
            );
        }
        Ok(total)
    }
}
