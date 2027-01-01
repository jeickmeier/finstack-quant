//! Metric registration and calculators.

use super::{DepositParRateCalculator, DfEndFromQuoteCalculator};
use crate::deposit::Deposit;
use finstack_quant_valuations_core::metrics::MetricCalculator;
use finstack_quant_valuations_core::metrics::MetricContext;
use finstack_quant_valuations_core::metrics::MetricRegistry;
use rust_decimal::prelude::ToPrimitive;

/// Registers all deposit metrics to a registry.
///
/// Each metric is registered with the "Deposit" instrument type to ensure
/// proper applicability filtering.
pub(crate) fn register_deposit_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::Deposit,
        metrics: [
            (Yf, YearFractionCalculator),
            (DfStart, super::df::DfCalculator::START),
            (DfEnd, super::df::DfCalculator::END),
            (ParRate, DepositParRateCalculator),
            (DfEndFromQuote, DfEndFromQuoteCalculator),
            (QuoteRate, QuoteRateCalculator),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
        ]
    };
    Ok(())
}

/// Quoted rate passthrough for deposits.
///
/// Returns the quoted simple rate from the instrument.
///
/// # Errors
/// Returns an error if the deposit does not have a quoted rate set.
pub(crate) struct QuoteRateCalculator;

impl MetricCalculator for QuoteRateCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let deposit: &Deposit = context.instrument_as()?;
        deposit
            .fixed_rate
            .ok_or_else(|| {
                finstack_quant_core::Error::from(finstack_quant_core::InputError::NotFound {
                    id: "fixed_rate (deposit has no fixed_rate set)".to_string(),
                })
            })?
            .to_f64()
            .ok_or(finstack_quant_core::InputError::ConversionOverflow.into())
    }
}

/// Calculates year fraction for deposits.
///
/// Computes the time period between effective start and end dates using the deposit's
/// day count convention.
pub(crate) struct YearFractionCalculator;

impl MetricCalculator for YearFractionCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let deposit: &Deposit = context.instrument_as()?;
        let effective_start = deposit.effective_start_date()?;
        let effective_end = deposit.effective_end_date()?;

        if effective_end <= effective_start {
            return Err(finstack_quant_core::Error::Validation(format!(
                "YearFraction: effective end date ({}) must be after effective start date ({})",
                effective_end, effective_start
            )));
        }

        let calendar = deposit
            .calendar_id
            .as_deref()
            .map(finstack_quant_core::dates::calendar_by_id_strict)
            .transpose()?;
        deposit.day_count.year_fraction(
            effective_start,
            effective_end,
            finstack_quant_core::dates::DayCountContext {
                calendar,
                ..Default::default()
            },
        )
    }
}
