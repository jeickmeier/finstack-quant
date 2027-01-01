//! Pricing and metric helpers for interest-rate instruments.
//!
use crate::deposit::Deposit;
use finstack_quant_core::validation;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};

/// Calculates par rate for deposits.
///
/// Computes the simple rate that makes the deposit worth par (face value) at
/// inception using: (DF(start) / DF(end) - 1) / year_fraction.
///
/// # Dependencies
/// Requires `DfStart`, `DfEnd`, and `Yf` metrics to be computed first.
///
/// # Errors
/// Returns an error if:
/// - Valuation date is after the deposit's effective start date
/// - Any required metric is missing
/// - Year fraction or either discount factor is non-positive or non-finite
/// - Repricing at the represented par rate exceeds the native-currency residual budget
pub(crate) struct DepositParRateCalculator;

impl MetricCalculator for DepositParRateCalculator {
    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::DfStart, MetricId::DfEnd, MetricId::Yf]
    }

    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let deposit: &Deposit = context.instrument_as()?;
        let effective_start = deposit.effective_start_date()?;
        validation::require_with(context.as_of <= effective_start, || {
            format!(
                "ParRate is undefined after deposit start date: as_of={} > effective_start={}",
                context.as_of, effective_start
            )
        })?;

        let df_s = context
            .computed
            .get(&MetricId::DfStart)
            .copied()
            .ok_or_else(|| {
                finstack_quant_core::Error::from(finstack_quant_core::InputError::NotFound {
                    id: "DfStart (required for par rate calculation)".to_string(),
                })
            })?;
        let df_e = context
            .computed
            .get(&MetricId::DfEnd)
            .copied()
            .ok_or_else(|| {
                finstack_quant_core::Error::from(finstack_quant_core::InputError::NotFound {
                    id: "DfEnd (required for par rate calculation)".to_string(),
                })
            })?;
        let yf = context
            .computed
            .get(&MetricId::Yf)
            .copied()
            .ok_or_else(|| {
                finstack_quant_core::Error::from(finstack_quant_core::InputError::NotFound {
                    id: "Yf (required for par rate calculation)".to_string(),
                })
            })?;

        validation::validate_f64_positive(yf, "deposit year fraction")?;
        validation::validate_f64_positive(df_s, "deposit start discount factor")?;
        validation::validate_f64_positive(df_e, "deposit end discount factor")?;

        let par = (df_s / df_e - 1.0) / yf;
        let par = validation::require_finite_f64(par, "deposit par rate")?;

        let mut repriced = deposit.clone();
        repriced.fixed_rate = Some(finstack_quant_core::decimal::f64_to_decimal(par)?);
        let residual = repriced.npv_raw(&context.curves, context.as_of)?;
        let scale = deposit.notional.amount().abs().max(1.0);
        if !residual.is_finite() || residual.abs() > 1e-8 * scale {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Deposit '{}' par_rate {par} failed repricing residual check: {residual}",
                deposit.id
            )));
        }

        Ok(par)
    }
}
