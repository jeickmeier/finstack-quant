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

pub(crate) struct RateDv01 {
    pub(crate) bucketed: bool,
}

struct ReplayCurves<'a> {
    discount_id: &'a CurveId,
    discount_recipe: &'a RateCalibrationRecipe,
    forward: Option<(&'a CurveId, &'a RateCalibrationRecipe)>,
}

/// The same recipe selection governs pricing and the basis reported to holders.
fn replay_curves<'a>(
    market: &'a MarketContext,
    curves: &'a [(CurveId, RatesCurveKind)],
) -> Option<ReplayCurves<'a>> {
    let [(discount_id, RatesCurveKind::Discount), remaining @ ..] = curves else {
        return None;
    };
    // Discovery already validated both roles. Parametric discounting has no
    // nodal calibration recipe and takes the direct zero-rate shock.
    let discount_recipe = market.curve(discount_id)?.discount()?.rate_calibration()?;
    let forward = match remaining {
        [(id, RatesCurveKind::Forward)] => {
            Some((id, market.curve(id)?.forward()?.rate_calibration()?))
        }
        [] => None,
        _ => return None,
    };
    Some(ReplayCurves {
        discount_id,
        discount_recipe,
        forward,
    })
}

impl RateDv01 {
    pub(crate) const fn direct_parallel() -> Self {
        Self { bucketed: false }
    }

    pub(crate) const fn direct_bucketed() -> Self {
        Self { bucketed: true }
    }

    fn use_quote_replay(
        overrides: Option<
            &finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides,
        >,
    ) -> bool {
        overrides
            .and_then(|o| o.bump_config.use_rate_quote_replay)
            .unwrap_or(false)
    }

    fn direct(&self, is_irs: bool) -> UnifiedDv01Calculator {
        let calc = UnifiedDv01Calculator::new(if self.bucketed {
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
        _market: &MarketContext,
    ) -> Option<ShockBasis> {
        // Rec 09 Cl. 7-8: never auto-switch shock basis based on calibration
        // recipe presence; report the explicitly configured experiment.
        Some(
            if Self::use_quote_replay(instrument.get_metric_pricing_overrides()) {
                ShockBasis::RateQuote
            } else {
                ShockBasis::DirectRate
            },
        )
    }

    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let is_irs =
            context.instrument.key() == finstack_quant_valuations_core::pricer::InstrumentType::Irs;
        let direct = self.direct(is_irs);
        if !Self::use_quote_replay(
            context
                .get_metric_pricing_overrides()
                .or_else(|| context.instrument.get_metric_pricing_overrides()),
        ) {
            if is_irs
                && let Some(total) =
                    crate::irs::pricer::try_analytical_rate_dv01(context, self.bucketed)?
            {
                return Ok(total);
            }
            return direct.calculate(context);
        }
        let curves = direct.collect_curves(context.instrument.as_ref(), &context.curves)?;
        let Some(ReplayCurves {
            discount_id,
            discount_recipe,
            forward,
        }) = replay_curves(&context.curves, &curves)
        else {
            return Err(finstack_quant_core::Error::Validation(
                "Rate quote replay was explicitly requested, but the active rate curves lack complete calibration recipes"
                    .into(),
            ));
        };
        let metric_name = if self.bucketed {
            "bucketed_dv01"
        } else {
            "dv01"
        };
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
        if !self.bucketed {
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
            )?;
        }
        Ok(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::irs::InterestRateSwap;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use time::macros::date;

    #[test]
    fn rate_dv01_requires_explicit_quote_replay_opt_in() {
        let as_of = date!(2025 - 01 - 02);
        let irs = InterestRateSwap::example().expect("example IRS");
        let curve = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("curve");
        let fwd = finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
            "USD-SOFR-3M",
            as_of,
            0.04,
            DayCount::Act365F,
        )
        .expect("fwd");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert disc")
            .insert(fwd)
            .expect("insert fwd");

        let direct = RateDv01::direct_parallel();
        assert_eq!(
            direct.rate_shock_basis(&irs, &market),
            Some(ShockBasis::DirectRate)
        );
        let mut opt_in_irs = irs;
        opt_in_irs
            .metric_pricing_overrides
            .bump_config
            .use_rate_quote_replay = Some(true);
        assert_eq!(
            direct.rate_shock_basis(&opt_in_irs, &market),
            Some(ShockBasis::RateQuote)
        );
        let overrides = opt_in_irs.metric_pricing_overrides.clone();
        let mut ctx = MetricContext::new(
            Arc::new(opt_in_irs),
            Arc::new(market),
            as_of,
            Money::zero(Currency::USD),
            MetricContext::default_config(),
        );
        ctx.set_metric_pricing_overrides(Some(overrides));
        let err = direct
            .calculate(&mut ctx)
            .expect_err("explicit quote replay without calibration recipes must error");
        assert!(err.to_string().contains("calibration recipes"));
    }
}
