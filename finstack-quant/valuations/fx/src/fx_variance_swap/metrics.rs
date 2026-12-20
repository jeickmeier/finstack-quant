//! FX variance swap metrics module.
//!
//! Calculators for FX variance swaps, mirroring the equity variance swap
//! metrics, and their registry hook.

use super::pricer;
use super::types::FxVarianceSwap;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricCalculator;
use finstack_quant_valuations_core::metrics::MetricContext;
use finstack_quant_valuations_core::metrics::MetricRegistry;
use finstack_quant_valuations_core::metrics::sensitivities::fd_greeks::GenericFdVega;

/// Register FX variance swap metrics with the registry.
pub(crate) fn register_fx_variance_swap_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::FxVarianceSwap,
        metrics: [
            (Vega, VegaCalculator),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
            (VarianceVega, VarianceVegaCalculator),
            (ExpectedVariance, ExpectedVarianceCalculator),
            (RealizedVariance, RealizedVarianceCalculator),
            (VarianceNotional, VarianceNotionalCalculator),
            (VarianceStrikeVol, StrikeVolCalculator),
            (VarianceTimeToMaturity, TimeToMaturityCalculator),
        ]
    };
    Ok(())
}

/// Calculate the expected variance (blend of realized and forward).
pub(crate) struct ExpectedVarianceCalculator;

impl MetricCalculator for ExpectedVarianceCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let swap = context.instrument_as::<FxVarianceSwap>()?;
        crate::fx_variance_swap::pricer::expected_variance(swap, &context.curves, context.as_of)
    }
}

/// Calculate variance notional.
pub(crate) struct VarianceNotionalCalculator;

impl MetricCalculator for VarianceNotionalCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let swap = context.instrument_as::<FxVarianceSwap>()?;
        Ok(swap.notional.amount())
    }
}

/// Calculate the current realized variance to date.
pub(crate) struct RealizedVarianceCalculator;

impl MetricCalculator for RealizedVarianceCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let swap = context.instrument_as::<FxVarianceSwap>()?;
        swap.partial_realized_variance(&context.curves, context.as_of)?
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "FxVarianceSwap '{}' realized variance is unavailable before the {} estimator minimum",
                    swap.id, swap.realized_var_method
                ))
            })
    }
}

/// Calculate strike in volatility terms.
pub(crate) struct StrikeVolCalculator;

impl MetricCalculator for StrikeVolCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let swap = context.instrument_as::<FxVarianceSwap>()?;
        Ok(swap.strike_variance.sqrt())
    }
}

/// Calculate time to maturity in years.
pub(crate) struct TimeToMaturityCalculator;

impl MetricCalculator for TimeToMaturityCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let swap = context.instrument_as::<FxVarianceSwap>()?;
        let as_of = context.as_of;
        let schedule = pricer::prepare_schedule(swap, as_of)?;
        pricer::validate_history(swap, &context.curves, &schedule)?;

        let final_observation = swap.final_observation_date()?;
        if as_of >= final_observation {
            return Ok(0.0);
        }

        swap.day_count
            .year_fraction(as_of, final_observation, Default::default())
    }
}

/// Signed PV sensitivity per +1.0 of remaining annualized forward variance
/// in squared decimal units. Divide by 10,000 for one squared percentage point.
pub(crate) struct VarianceVegaCalculator;

impl MetricCalculator for VarianceVegaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let swap = context.instrument_as::<FxVarianceSwap>()?;
        let Some((due, remaining_fraction)) = pending_exposure(swap, context)? else {
            return Ok(0.0);
        };
        let df = pricer::payment_factor(swap, &context.curves, context.as_of, due)?;
        Ok(df * swap.notional.amount() * remaining_fraction * swap.side.sign())
    }
}

/// Cash sensitivity per 0.01 absolute implied-volatility move.
pub(crate) struct VegaCalculator;

impl MetricCalculator for VegaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let swap = context.instrument_as::<FxVarianceSwap>()?;
        if pending_exposure(swap, context)?.is_none() {
            return Ok(0.0);
        }
        if let Some(vol) = swap
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility
        {
            if !vol.is_finite() || vol < 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FxVarianceSwap '{}' implied-volatility override must be finite and non-negative, got {vol}",
                    swap.id
                )));
            }
            let bump_abs =
                finstack_quant_valuations_core::metrics::sensitivities::bump_config::resolve_greek_bumps(
                    context,
                )?
                .vol_bump_decimal;
            let pv_at = |new_vol: f64| -> Result<f64> {
                let mut bumped = swap.clone();
                bumped
                    .instrument_pricing_overrides
                    .market_quotes
                    .implied_volatility = Some(new_vol);
                Ok(bumped
                    .value(context.curves.as_ref(), context.as_of)?
                    .amount())
            };
            let pv_up = pv_at(vol + bump_abs)?;
            let scale = bump_abs * 100.0;
            if vol <= bump_abs {
                return Ok((pv_up - context.base_value.amount()) / scale);
            }
            let pv_down = pv_at(vol - bump_abs)?;
            return Ok((pv_up - pv_down) / (2.0 * scale));
        }
        GenericFdVega.calculate(context)
    }
}

fn pending_exposure(
    swap: &FxVarianceSwap,
    context: &MetricContext,
) -> Result<Option<(finstack_quant_core::dates::Date, f64)>> {
    let schedule = pricer::prepare_schedule(swap, context.as_of)?;
    let Some((due, residual)) = swap.payment.resolve(context.as_of, swap.settlement_date)? else {
        swap.validate()?;
        return Ok(None);
    };
    if !schedule.is_complete() && residual.is_some() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "FxVarianceSwap '{}' payoff is contingent on unpublished observations",
            swap.id
        )));
    }
    pricer::validate_history(swap, &context.curves, &schedule)?;
    if schedule.is_complete() {
        return Ok(None);
    }
    schedule.projection_intervals()?;
    let remaining = schedule.total_samples() - schedule.completed_samples();
    Ok(Some((
        due,
        remaining as f64 / schedule.total_samples() as f64,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::instruments::pricing::variance_observations::VariancePublication;
    use std::sync::Arc;
    use time::macros::date;

    #[test]
    fn fixed_claim_has_discount_exposure_but_no_volatility_exposure() {
        let start = date!(2025 - 01 - 06);
        let close = date!(2025 - 01 - 08);
        let mut swap = FxVarianceSwap::example().unwrap();
        swap.start_date = start;
        swap.maturity = close;
        swap.publication = VariancePublication::released(close);
        swap.settlement_date = date!(2026 - 01 - 03);
        let series = ScalarTimeSeries::new(
            "EURUSD",
            vec![(start, 1.10), (date!(2025 - 01 - 07), 1.11), (close, 1.12)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .unwrap()
        .with_authority(swap.publication.authority())
        .unwrap();
        let dom = DiscountCurve::builder("USD-OIS")
            .base_date(close)
            .knots([(0.0, 1.0), (1.0, 0.94)])
            .day_count(DayCount::Act360)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        let market = MarketContext::new()
            .insert(dom)
            .unwrap()
            .insert_series(series);
        // Two adjacent log squares, annualized at 126 per return. The payment
        // is exactly one ACT/360 year later under the domestic curve.
        assert_eq!(
            swap.market_dependencies_at(&market, close)
                .unwrap()
                .curves
                .discount_curves
                .len(),
            1
        );
        let pv = swap.value(&market, close).unwrap();
        assert!((pv.amount() + 18372.857336479746).abs() < 1e-7, "{pv:?}");
        let mut ctx = MetricContext::new(
            Arc::new(swap),
            Arc::new(market),
            close,
            pv,
            MetricContext::default_config(),
        );
        let expected = ExpectedVarianceCalculator.calculate(&mut ctx).unwrap();
        assert!((expected - 0.020454407088851337).abs() < 1e-14);
        let realized = RealizedVarianceCalculator.calculate(&mut ctx).unwrap();
        assert!((realized - 0.020454407088851337).abs() < 1e-14);
        assert_eq!(VegaCalculator.calculate(&mut ctx).unwrap(), 0.0);
        assert_eq!(VarianceVegaCalculator.calculate(&mut ctx).unwrap(), 0.0);
    }
}
