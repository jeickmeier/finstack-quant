//! Metric registration and calculators for agency MBS passthroughs.

use super::{McOasConfig, calculate_mc_oas};
use crate::mbs_passthrough::AgencyMbsPassthrough;
use finstack_quant_valuations_core::metrics::{
    MetricCalculator, MetricContext, MetricId, MetricRegistry,
};

/// Compute effective duration and unscaled effective convexity in one
/// two-sided repricing pass and cache both in `context.computed`.
fn duration_and_convexity(
    context: &mut MetricContext,
    current: MetricId,
) -> finstack_quant_core::Result<(f64, f64)> {
    let mbs: &AgencyMbsPassthrough = context.instrument_as()?;
    let result =
        super::duration::duration_convexity(mbs, context.curves.as_ref(), context.as_of, None)?;
    if current != MetricId::EffectiveDuration {
        context.insert_computed(MetricId::EffectiveDuration, result.duration)?;
    }
    if current != MetricId::EffectiveConvexity {
        context.insert_computed(MetricId::EffectiveConvexity, result.convexity)?;
    }
    Ok((result.duration, result.convexity))
}

/// Average time to receipt of the remaining investor principal, SIFMA SF §G.1.
pub(super) struct MbsWalCalculator;

impl MetricCalculator for MbsWalCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        use finstack_quant_core::dates::{DayCount, DayCountContext};
        use finstack_quant_core::math::summation::NeumaierAccumulator;

        let mbs: &AgencyMbsPassthrough = context.instrument_as()?;
        let cash = super::super::pricer::build_projected_schedule(mbs, context.as_of, None)?;
        let mut weights = NeumaierAccumulator::new();
        let mut weighted_time = NeumaierAccumulator::new();
        for row in cash.get_flows() {
            if row.get_date() <= context.as_of
                || !matches!(
                    row.get_kind(),
                    finstack_quant_core::cashflow::CFKind::Amortization
                        | finstack_quant_core::cashflow::CFKind::PrePayment
                )
            {
                continue;
            }
            let principal = row.get_amount().amount();
            let time = DayCount::Thirty360.year_fraction(
                context.as_of,
                row.get_date(),
                DayCountContext::default(),
            )?;
            weights.add(principal)?;
            weighted_time.add(principal * time)?;
        }
        let total = weights.get_total()?;
        if total <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "agency MBS WAL requires remaining investor principal receipts".into(),
            ));
        }
        Ok(weighted_time.get_total()? / total)
    }
}

/// Calculator for effective duration.
pub(crate) struct EffectiveDurationCalculator;

impl MetricCalculator for EffectiveDurationCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        Ok(duration_and_convexity(context, MetricId::EffectiveDuration)?.0)
    }
}

/// Calculator for effective convexity.
pub(crate) struct EffectiveConvexityCalculator;

impl MetricCalculator for EffectiveConvexityCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        Ok(duration_and_convexity(context, MetricId::EffectiveConvexity)?.1)
    }
}

/// Calculator for option-adjusted spread (OAS).
///
/// Reports the Monte Carlo OAS from [`calculate_mc_oas`], requiring explicit
/// Hull-White parameters (`hw1f_mean_reversion` with `hw1f_sigma` or
/// `hw1f_sigma_schedule`, or a pre-fitted `SwaptionHullWhiteModel` in market),
/// explicit simulation controls (`mc_paths`, `mc_seed_scenario`,
/// `mc_antithetic`) for positive volatility, and explicit `prepayment_response`
/// when live interior prepayment is present. The OAS is semiannual by default
/// (Decision #17A) unless `model_config.oas_quote_compounding` is set.
pub(crate) struct OasCalculator;

impl MetricCalculator for OasCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let mbs: &AgencyMbsPassthrough = context.instrument_as()?;
        let market_price = mbs
            .instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct
            .ok_or_else(|| {
                finstack_quant_core::Error::from(finstack_quant_core::InputError::NotFound {
                    id: "mbs.instrument_pricing_overrides.market_quotes.quoted_clean_price_pct"
                        .to_string(),
                })
            })?;
        let config = McOasConfig::resolve(mbs, context.curves.as_ref())?;
        calculate_mc_oas(
            mbs,
            market_price,
            context.curves.as_ref(),
            context.as_of,
            &config,
        )
    }
}

/// Register agency MBS passthrough metrics with the registry.
pub(crate) fn register_mbs_passthrough_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::AgencyMbsPassthrough,
        metrics: [
            (EffectiveDuration, EffectiveDurationCalculator),
            (EffectiveConvexity, EffectiveConvexityCalculator),
            (Oas, OasCalculator),
            (WAL, MbsWalCalculator),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
        ]
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_valuations_core::instruments::Instrument;
    use time::macros::date;

    #[test]
    fn effective_duration_and_convexity_cache_without_leaking_duration_mod() {
        let as_of = date!(2024 - 01 - 15);
        let mbs = AgencyMbsPassthrough::example().expect("mbs");
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (40.0, 0.201_896_517_994_655_38)])
                    .day_count(DayCount::Act365F)
                    .interp(InterpStyle::MonotoneConvex)
                    .extrapolation(ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve"),
            )
            .expect("insert market curve");

        let result = mbs
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::EffectiveDuration, MetricId::EffectiveConvexity],
                Default::default(),
            )
            .expect("effective duration and convexity");
        let measures = result.get_measures();
        assert!(
            measures
                .get("effective_duration")
                .is_some_and(|v| v.is_finite())
        );
        assert!(
            measures
                .get("effective_convexity")
                .is_some_and(|v| v.is_finite())
        );
        assert!(!measures.contains_key("duration_mod"));
        assert!(!measures.contains_key("convexity"));

        let err = mbs
            .price_with_metrics(&market, as_of, &[MetricId::DurationMod], Default::default())
            .expect_err("MBS must not register DurationMod");
        assert!(err.to_string().contains("duration_mod"), "{err}");

        let err = mbs
            .price_with_metrics(&market, as_of, &[MetricId::Convexity], Default::default())
            .expect_err("MBS must not register Convexity");
        assert!(err.to_string().contains("convexity"), "{err}");
    }
}
