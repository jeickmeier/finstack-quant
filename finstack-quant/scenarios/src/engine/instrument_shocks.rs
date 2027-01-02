//! Dispatch of instrument-scoped operations to their adapters.

use crate::adapters::instruments::{
    InstrumentShockOutcome, apply_instrument_shock, override_request,
};
use crate::adapters::structured_credit::{
    CreditAssumptions, apply_asset_correlation_shock, apply_credit_assumptions,
};
use crate::error::Result;
use crate::spec::OperationSpec;
use finstack_quant_valuations::instruments::Instrument;

/// Apply an instrument-scoped operation to the inventory.
///
/// Returns `None` for every operation that does not mutate instruments.
pub(super) fn apply_instrument_operation(
    op: &OperationSpec,
    instruments: &mut Option<&mut Vec<Box<dyn Instrument>>>,
    as_of: finstack_quant_core::dates::Date,
) -> Result<Option<InstrumentShockOutcome>> {
    if let Some((filter, kind, value)) = override_request(op) {
        return apply_instrument_shock(inventory(instruments)?, as_of, filter, kind, value)
            .map(Some);
    }
    let outcome = match op {
        OperationSpec::AssetCorrelationPts {
            instrument_ids,
            delta_pts,
        } => apply_asset_correlation_shock(
            instrument_ids,
            *delta_pts,
            inventory(instruments)?,
            as_of,
        )?,
        OperationSpec::StructuredCreditAssumptions {
            prepayment_spec,
            default_spec,
            recovery_spec,
        } => apply_credit_assumptions(
            CreditAssumptions {
                prepayment_spec: prepayment_spec.as_ref(),
                default_spec: default_spec.as_ref(),
                recovery_spec: recovery_spec.as_ref(),
            },
            inventory(instruments)?,
        )?,
        _ => return Ok(None),
    };
    Ok(Some(outcome))
}

/// The instrument inventory an instrument-scoped operation mutates.
///
/// [`ScenarioEngine::apply`](crate::ScenarioEngine::apply) rejects instrument-scoped operations
/// without an inventory before any operation runs, so a missing inventory here
/// is an engine invariant violation.
fn inventory<'a>(
    instruments: &'a mut Option<&mut Vec<Box<dyn Instrument>>>,
) -> Result<&'a mut Vec<Box<dyn Instrument>>> {
    instruments.as_deref_mut().ok_or_else(|| {
        crate::error::Error::Internal(
            "instrument-scoped operation reached the engine without an instrument inventory"
                .to_string(),
        )
    })
}
