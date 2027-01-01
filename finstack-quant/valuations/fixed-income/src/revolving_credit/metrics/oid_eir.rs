//! Effective-interest-rate (EIR) amortization reporting for revolving credit
//! facilities (Record 10 §7, Record 12 §4).

use crate::loan_quotes::{
    DEFAULT_EIR_TERMINAL_TOLERANCE, OidEirSchedule, oid_eir_schedule_from_flows,
};
use crate::revolving_credit::RevolvingCredit;
use crate::revolving_credit::cashflow_engine::CashflowEngine;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Solve the origination EIR schedule of the facility in `context`.
///
/// Requires an origination valuation cut (`as_of <= issue_date`) and a
/// deterministic schedule so current `drawn` on a seasoned facility is never
/// treated as historical issue funding (Record 12 §4). The canonical
/// origination schedule emits the opening draw and upfront fee once (Record 10 §7).
fn origination_schedule(context: &MetricContext) -> finstack_quant_core::Result<OidEirSchedule> {
    let facility: &RevolvingCredit = context.instrument_as()?;
    if !facility.is_deterministic() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "RevolvingCredit '{}': origination OID/EIR requires a deterministic schedule",
            facility.id
        )));
    }
    if context.as_of > facility.issue_date {
        return Err(finstack_quant_core::Error::Validation(format!(
            "RevolvingCredit '{}': origination OID/EIR is unavailable on seasoned valuation \
             date {} after issue_date {} (a seasoned drawn balance does not establish original \
             issue funding)",
            facility.id, context.as_of, facility.issue_date
        )));
    }
    let schedule = CashflowEngine::origination_deterministic(facility, &context.curves)?;
    let spec = facility.oid_eir.clone().unwrap_or_default();
    oid_eir_schedule_from_flows(
        &schedule,
        &[],
        None,
        facility.yield_basis,
        facility.commitment.currency(),
        &spec,
        DEFAULT_EIR_TERMINAL_TOLERANCE,
    )
}

/// Computes the EIR amortization series from the origination date and
/// returns the total effective interest adjustment; stores `oid_eir_rate` and
/// the dated `effective_interest_adjustment` / `oid_eir_carrying_value` series
/// on the context.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct EffectiveInterestAdjustmentCalculator;

impl MetricCalculator for EffectiveInterestAdjustmentCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let eir = origination_schedule(context)?;
        eir.record(
            context,
            finstack_quant_valuations_core::metrics::MetricId::EffectiveInterestAdjustment,
        )?;
        Ok(eir.total_amortization())
    }
}

/// Computes the origination effective interest rate (decimal XIRR).
///
/// Shares one solve with [`EffectiveInterestAdjustmentCalculator`]: whichever of the two
/// runs first stores both results, and the registry then skips the other.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct OidEirRateCalculator;

impl MetricCalculator for OidEirRateCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let eir = origination_schedule(context)?;
        eir.record(
            context,
            finstack_quant_valuations_core::metrics::MetricId::OidEirRate,
        )?;
        Ok(eir.effective_rate)
    }
}
