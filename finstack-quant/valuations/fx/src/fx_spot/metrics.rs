//! FX Spot metrics module.
//!
//! Provides metric calculators specific to `FxSpot`.
//!
//! Exposed metrics under the instrument type "FxSpot":
//! - `spot_rate`
//! - `base_amount`
//! - `inverse_rate`
//!
//! Note: Quote amount (PV in quote currency) is available in `ValuationResult.value`.

use crate::fx_spot::FxSpot;
use finstack_quant_valuations_core::metrics::MetricCalculator;
use finstack_quant_valuations_core::metrics::MetricContext;
use finstack_quant_valuations_core::metrics::MetricRegistry;

/// Register all FX Spot metrics with the registry
pub(crate) fn register_fx_spot_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::metrics::sensitivities::fx01::GenericFx01Calculator;
    use finstack_quant_valuations_core::pricer::InstrumentType;

    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::FxSpot,
        metrics: [
            (Fx01, GenericFx01Calculator),
            (SpotRate, SpotRateCalculator),
            (BaseAmount, BaseAmountCalculator),
            (InverseRate, InverseRateCalculator),
        ]
    };
    Ok(())
}

/// Base amount metric for `FxSpot`.
///
/// Returns the base notional amount in base currency units.
fn base_amount(fx: &FxSpot) -> f64 {
    fx.notional.amount()
}

/// Returns the base amount (notional) in base currency units.
///
/// Returns the base notional amount in base currency units.
pub struct BaseAmountCalculator;

impl MetricCalculator for BaseAmountCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let fx: &FxSpot = context.instrument_as()?;
        Ok(base_amount(fx))
    }
}

/// Resolve the market outright FX spot rate (quote per base) without
/// settlement discounting.
fn resolve_spot_rate(context: &MetricContext) -> finstack_quant_core::Result<f64> {
    let fx: &FxSpot = context.instrument_as()?;
    let rate = crate::market_inputs::resolve_fx_matrix_spot(
        &context.curves,
        fx.base_currency,
        fx.quote_currency,
        context.as_of,
        fx.quoted_spot,
        None,
    )?;
    finstack_quant_core::validation::validate_f64_positive(rate, "FxSpot spot_rate")?;
    Ok(rate)
}

/// Calculates the inverse of the market FX spot rate (base per quote).
///
/// # Errors
///
/// Returns a `Validation` error when the market spot rate is missing,
/// non-finite, non-positive, or its reciprocal overflows to a non-finite value.
pub struct InverseRateCalculator;

impl MetricCalculator for InverseRateCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let spot = resolve_spot_rate(context)?;
        let inv = spot.recip();
        finstack_quant_core::validation::validate_f64_positive(inv, "FxSpot inverse_rate")?;
        Ok(inv)
    }
}

/// Calculates the market FX spot rate (quote per base).
///
/// Returns the active outright spot rate (from `quoted_spot` when set, else
/// from `FxMatrix`), free of settlement discounting and independent of base
/// notional size.
pub struct SpotRateCalculator;

impl MetricCalculator for SpotRateCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        resolve_spot_rate(context)
    }
}

#[cfg(test)]
mod tests {
    use super::BaseAmountCalculator;
    use crate::fx_spot::FxSpot;
    use finstack_quant_core::{
        currency::Currency, dates::Date, market_data::context::MarketContext, money::Money,
        types::InstrumentId,
    };
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
    use std::sync::Arc;
    use time::Month;

    fn d(year: i32, month: u8, day: u8) -> Date {
        Date::from_calendar_date(year, Month::try_from(month).expect("should succeed"), day)
            .expect("should succeed")
    }

    fn sample_fx() -> FxSpot {
        FxSpot::builder()
            .id(InstrumentId::new("EURUSD"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .settlement_date(d(2025, 1, 17))
            .notional(Money::from((5_000_000_i64, Currency::EUR)))
            .contract_rate(1.20)
            .quoted_spot_opt(Some(1.24))
            .base_calendar_id_opt(Some("weekends_only".into()))
            .quote_calendar_id_opt(Some("weekends_only".into()))
            .build()
            .expect("valid FX spot")
    }

    fn context_for(inst: FxSpot, as_of: Date) -> MetricContext {
        let base_value = inst
            .value(&MarketContext::new(), as_of)
            .expect("should succeed");
        let instrument_arc: Arc<dyn Instrument> = Arc::new(inst);
        MetricContext::new(
            instrument_arc,
            Arc::new(MarketContext::new()),
            as_of,
            base_value,
            MetricContext::default_config(),
        )
    }

    #[test]
    fn base_amount_matches_notional() {
        let fx = sample_fx();
        let mut ctx = context_for(fx, d(2025, 1, 15));
        let calc = BaseAmountCalculator;
        let value = calc.calculate(&mut ctx).expect("should succeed");
        assert!((value - 5_000_000.0).abs() < 1e-6);
    }

    #[test]
    fn quote_amount_is_result_value() {
        let fx = sample_fx();
        let as_of = d(2025, 1, 15);
        let base_value = fx
            .value(&MarketContext::new(), as_of)
            .expect("should succeed");
        let result = fx
            .price_with_metrics(
                &MarketContext::new(),
                as_of,
                &[],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("should succeed");
        // Quote amount is just the result.value (PV in quote currency)
        assert!((result.value.amount() - base_value.amount()).abs() < 1e-6);
    }

    // FxSpot intentionally does not register DV01/BucketedDv01: it has no
    // discount or forward curve dependency. FX risk is exposed through
    // Fx01.
}

#[cfg(test)]
mod base_amount_tests {
    use super::{BaseAmountCalculator, base_amount};
    use crate::fx_spot::FxSpot;
    use finstack_quant_core::{
        currency::Currency, dates::Date, market_data::context::MarketContext, money::Money,
        types::InstrumentId,
    };
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
    use std::sync::Arc;
    use time::Month;

    fn d(year: i32, month: u8, day: u8) -> Date {
        Date::from_calendar_date(year, Month::try_from(month).expect("should succeed"), day)
            .expect("should succeed")
    }

    fn sample_fx() -> FxSpot {
        FxSpot::builder()
            .id(InstrumentId::new("EURUSD"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .settlement_date(d(2025, 2, 12))
            .notional(Money::from((1_250_000_i64, Currency::EUR)))
            .contract_rate(1.15)
            .quoted_spot_opt(Some(1.18))
            .base_calendar_id_opt(Some("weekends_only".into()))
            .quote_calendar_id_opt(Some("weekends_only".into()))
            .build()
            .expect("valid FX spot")
    }

    #[test]
    fn helper_returns_base_notional() {
        let fx = sample_fx();
        assert!((base_amount(&fx) - 1_250_000.0).abs() < 1e-6);
    }

    #[test]
    fn calculator_matches_helper() {
        let fx = sample_fx();
        let as_of = d(2025, 2, 10);
        let base_value = fx
            .value(&MarketContext::new(), as_of)
            .expect("should succeed");
        let instrument: Arc<dyn finstack_quant_valuations_core::instruments::Instrument> =
            Arc::new(fx);
        let mut ctx = MetricContext::new(
            instrument,
            Arc::new(MarketContext::new()),
            as_of,
            base_value,
            MetricContext::default_config(),
        );
        let calc = BaseAmountCalculator;
        let amount = calc.calculate(&mut ctx).expect("should succeed");
        assert!((amount - 1_250_000.0).abs() < 1e-6);
    }
}
