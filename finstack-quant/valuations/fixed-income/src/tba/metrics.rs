//! Agency TBA risk metrics.
//!
//! The forward's mark includes the value of the deliverable pool and the
//! settlement invoice. Neither changes hands until the effective settlement date.

use super::AgencyTba;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::metrics::sensitivities::theta::{
    calculate_theta_date, theta_period,
};
use finstack_quant_valuations_core::metrics::{
    MetricCalculator, MetricContext, MetricId, MetricRegistry,
};

/// Register TBA metrics with the registry.
pub(crate) fn register_tba_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::AgencyTba,
        metrics: [
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
            (Theta, ThetaCalculator),
            (CarryTotal, crate::pre_delivery::PreDeliveryCarry),
        ]
    }
    Ok(())
}

/// Reprice the unsettled forward without assigning pool receipts to its buyer.
struct ThetaCalculator;

impl MetricCalculator for ThetaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let tba: &AgencyTba = context.instrument_as()?;
        let settlement = tba.effective_settlement_date()?;
        let rolled = calculate_theta_date(context.as_of, theta_period(context), Some(settlement))?;
        let (change, days) = if rolled <= context.as_of {
            (0.0, 0)
        } else {
            if rolled >= settlement {
                return Err(Error::Validation(format!(
                    "AgencyTba '{}' theta horizon reaches physical settlement on {settlement}. Represent the delivered pool separately.",
                    tba.id
                )));
            }
            let held = context.curves.condition_from(context.as_of, rolled)?;
            let closing = context.reprice_money(&held, rolled)?;
            (
                closing.checked_sub(context.base_value)?.amount(),
                (rolled - context.as_of).whole_days(),
            )
        };
        context.computed.insert(MetricId::ThetaCarry, 0.0);
        context.computed.insert(MetricId::ThetaRollDown, change);
        context
            .computed
            .insert(MetricId::ThetaPeriodDays, days as f64);
        Ok(change)
    }
}
