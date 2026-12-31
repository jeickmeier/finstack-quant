//! Variance swap metric registration and the vega calculator.

use super::pricer;
use crate::variance_swap::types::VarianceSwap;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricRegistry;
use finstack_quant_valuations_core::metrics::sensitivities::dv01::{
    Dv01CalculatorConfig, UnifiedDv01Calculator,
};
use finstack_quant_valuations_core::metrics::sensitivities::fd_greeks::GenericFdVega;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Register variance swap metrics with the registry.
pub(crate) fn register_variance_swap_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::VarianceSwap,
        metrics: [
            (Vega, VegaCalculator),
            (Dv01, UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_combined())),
            (BucketedDv01, UnifiedDv01Calculator::new(Dv01CalculatorConfig::triangular_key_rate())),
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
        let swap = context.instrument_as::<VarianceSwap>()?;
        swap.seasoned_expected_variance(&context.curves, context.as_of)
    }
}

/// Calculate variance notional.
pub(crate) struct VarianceNotionalCalculator;

impl MetricCalculator for VarianceNotionalCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let swap = context.instrument_as::<VarianceSwap>()?;
        Ok(swap.notional.amount())
    }
}

/// Calculate the current realized variance to date.
pub(crate) struct RealizedVarianceCalculator;

impl MetricCalculator for RealizedVarianceCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let swap = context.instrument_as::<VarianceSwap>()?;
        swap.partial_realized_variance(&context.curves, context.as_of)?
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "VarianceSwap '{}' realized variance is unavailable before the {} estimator minimum",
                    swap.id, swap.realized_var_method
                ))
            })
    }
}

/// Calculate strike in volatility terms.
pub(crate) struct StrikeVolCalculator;

impl MetricCalculator for StrikeVolCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let swap = context.instrument_as::<VarianceSwap>()?;
        Ok(swap.strike_variance.sqrt())
    }
}

/// Calculate time to maturity in years.
pub(crate) struct TimeToMaturityCalculator;

impl MetricCalculator for TimeToMaturityCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let swap = context.instrument_as::<VarianceSwap>()?;
        let as_of = context.as_of;

        let schedule = pricer::prepare_schedule(swap, as_of)?;
        pricer::validate_history(swap, &context.curves, &schedule)?;
        if schedule.is_complete() {
            return Ok(0.0);
        }
        let final_observation = schedule.dates().last().copied().ok_or_else(|| {
            finstack_quant_core::Error::Validation("missing variance observation schedule".into())
        })?;
        swap.day_count
            .year_fraction(as_of, final_observation, Default::default())
    }
}

// Both measures use the same eligible sample set. A fixed or paid claim
// has no exposure to either quote, even with no curves in the snapshot.
fn pending_exposure(
    swap: &VarianceSwap,
    context: &MetricContext,
) -> Result<Option<(finstack_quant_core::dates::Date, f64)>> {
    let schedule = pricer::prepare_schedule(swap, context.as_of)?;
    let Some((due, residual)) = swap.payment.resolve(context.as_of, swap.settlement_date)? else {
        return Ok(None);
    };
    if !schedule.is_complete() && residual.is_some() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "VarianceSwap '{}' payoff is contingent on unpublished observations",
            swap.id
        )));
    }
    pricer::validate_history(swap, &context.curves, &schedule)?;
    if schedule.is_complete() {
        return Ok(None);
    }
    let remaining = schedule.projection_intervals()?.len();
    Ok(Some((
        due,
        remaining as f64 / schedule.total_samples() as f64,
    )))
}

/// Signed PV sensitivity per +1.0 of remaining annualized forward variance
/// in squared decimal units. Divide by 10,000 for one squared percentage point.
///
/// `variance_vega = DF · variance_notional · remaining_fraction · side`.
pub(crate) struct VarianceVegaCalculator;

impl MetricCalculator for VarianceVegaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let swap = context.instrument_as::<VarianceSwap>()?;
        let Some((due, remaining_fraction)) = pending_exposure(swap, context)? else {
            return Ok(0.0);
        };
        let df = pricer::payment_factor(swap, &context.curves, context.as_of, due)?;
        Ok(df * swap.notional.amount() * remaining_fraction * swap.side.sign())
    }
}

/// Signed PV sensitivity per 0.01 increase in volatility.
///
/// Uses full finite-difference reprices of the active `implied_volatility` override
/// or surface-wide `GenericFdVega` per `+0.01` annual volatility.
pub(crate) struct VegaCalculator;

impl MetricCalculator for VegaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let swap = context.instrument_as::<VarianceSwap>()?;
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
                    "VarianceSwap '{}' implied-volatility override must be finite and non-negative, got {vol}",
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

#[cfg(test)]
mod expected_variance_tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::instruments::PayReceive;
    use finstack_quant_valuations_core::instruments::pricing::variance_observations::{
        VariancePayment, VariancePublication,
    };
    use std::sync::Arc;
    use time::macros::date;

    /// W-33. Thursday and Friday close at 100. Friday's live level is 100.
    /// The pending Friday-to-Monday interval has three ACT/365 days but
    /// only one of two return samples. Independent decimal references use
    /// zero carry, Q = .04 × 3 / 365, and a second moment of Q + Q² / 4.
    #[test]
    fn expected_variance_metric_for_weekend_skipping_schedule() {
        let start = date!(2025 - 01 - 09);
        let maturity = date!(2025 - 01 - 13);
        let as_of = date!(2025 - 01 - 10);

        let mut swap = VarianceSwap::builder()
            .id(InstrumentId::new("VARSPX-EV"))
            .underlying_ticker("SPX".to_string())
            .spot_id(finstack_quant_core::types::PriceId::new("SPX"))
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(None)
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .strike_variance(0.04)
            .start_date(start)
            .maturity(maturity)
            .settlement_date(maturity)
            .payment(VariancePayment::Unpaid)
            .publication(VariancePublication::released(as_of))
            .observation_frequency(Tenor::daily())
            .observation_calendar_id("USNY".into())
            .realized_var_method(finstack_quant_core::math::stats::RealizedVarMethod::CloseToClose)
            .trading_days_per_year(252.0)
            .side(PayReceive::Receive)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
            .expect("expected-variance swap");
        swap.instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.20);

        let obs = vec![(start, 100.0), (as_of, 100.0)];
        let series = ScalarTimeSeries::new(
            "SPX",
            obs,
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("series")
        .with_authority(swap.publication.authority())
        .expect("authority");
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 1.0)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let market = MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert_price(
                "SPX",
                finstack_quant_core::market_data::scalars::MarketScalar::unitless(100.0)
                    .expect("spot"),
            )
            .insert_series(series);

        let base_value = swap.value(&market, as_of).expect("base value");
        let instrument: Arc<dyn Instrument> = Arc::new(swap);
        let mut ctx = MetricContext::new(
            instrument,
            Arc::new(market),
            as_of,
            base_value,
            MetricContext::default_config(),
        );
        let metric = ExpectedVarianceCalculator
            .calculate(&mut ctx)
            .expect("expected variance");

        assert!((metric - 0.041_428_062_300_619_25).abs() < 1e-15);
        assert!((base_value.amount() - 1_428.062_300_619_252_5).abs() < 1e-8);
        assert_eq!(
            VarianceVegaCalculator
                .calculate(&mut ctx)
                .expect("variance vega"),
            500_000.0
        );
    }

    #[test]
    fn pending_exposure_rejects_residual_before_completion() {
        let start = date!(2025 - 01 - 09);
        let maturity = date!(2025 - 01 - 13);
        let as_of = date!(2025 - 01 - 10);
        let swap = VarianceSwap::builder()
            .id(InstrumentId::new("VARSPX-RES"))
            .underlying_ticker("SPX".to_string())
            .spot_id(finstack_quant_core::types::PriceId::new("SPX"))
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(None)
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .strike_variance(0.04)
            .start_date(start)
            .maturity(maturity)
            .settlement_date(maturity)
            .payment(VariancePayment::Residual {
                amount: Money::from((100_i64, Currency::USD)),
                due: maturity,
            })
            .publication(VariancePublication::released(as_of))
            .observation_frequency(Tenor::daily())
            .observation_calendar_id("USNY".into())
            .realized_var_method(finstack_quant_core::math::stats::RealizedVarMethod::CloseToClose)
            .trading_days_per_year(252.0)
            .side(PayReceive::Receive)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
            .expect("swap");
        let market = MarketContext::new();
        let mut ctx = MetricContext::new(
            Arc::new(swap),
            Arc::new(market),
            as_of,
            Money::from((0_i64, Currency::USD)),
            MetricContext::default_config(),
        );
        assert!(VarianceVegaCalculator.calculate(&mut ctx).is_err());
        assert!(VegaCalculator.calculate(&mut ctx).is_err());
    }

    #[test]
    fn period_cash_override_projects_same_day_due_before_close() {
        let start = date!(2025 - 01 - 09);
        let due = date!(2025 - 01 - 10);
        let mut pub_before = VariancePublication::released(due);
        pub_before.phase = finstack_quant_valuations_core::instruments::pricing::variance_observations::VariancePhase::BeforeClose;
        let mut swap = VarianceSwap::builder()
            .id(InstrumentId::new("VARSPX-PC"))
            .underlying_ticker("SPX".to_string())
            .spot_id(finstack_quant_core::types::PriceId::new("SPX"))
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(None)
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .strike_variance(0.04)
            .start_date(start)
            .maturity(due)
            .settlement_date(due)
            .payment(VariancePayment::Unpaid)
            .publication(pub_before)
            .observation_frequency(Tenor::daily())
            .observation_calendar_id("USNY".into())
            .realized_var_method(finstack_quant_core::math::stats::RealizedVarMethod::CloseToClose)
            .trading_days_per_year(252.0)
            .side(PayReceive::Receive)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(DayCount::Act365F)
            .attributes(Attributes::new())
            .build()
            .expect("swap");
        swap.instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.20);
        let series = ScalarTimeSeries::new(
            "SPX",
            vec![(start, 100.0)],
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("series")
        .with_authority(swap.publication.authority())
        .expect("authority");
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(due)
            .knots([(0.0, 1.0), (1.0, 1.0)])
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new()
            .insert(disc)
            .expect("insert")
            .insert_price(
                "SPX",
                finstack_quant_core::market_data::scalars::MarketScalar::unitless(100.0)
                    .expect("spot"),
            )
            .insert_series(series);
        let cash = swap
            .period_cash_override(&market, due, date!(2025 - 01 - 13), Currency::USD)
            .expect("period cash")
            .expect("some cash");
        assert!((cash.total.amount() + 40_000.0).abs() < 1e-8, "{cash:?}");
    }
}
