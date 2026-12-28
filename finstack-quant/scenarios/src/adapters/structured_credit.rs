//! Structured-credit correlation and collateral-assumption shocks.

use super::instruments::InstrumentShockOutcome;
use crate::error::{Error, Result};
use crate::warning::Warning;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_models::credit::pool::CorrelationStructure;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    StructuredCredit, StructuredCreditTranche,
};

/// The correlation structure of a structured-credit deal, or of a note's deal.
fn correlation_structure(inst: &dyn Instrument) -> Option<&CorrelationStructure> {
    let inst = inst.as_any();
    inst.downcast_ref::<StructuredCredit>()
        .or_else(|| {
            inst.downcast_ref::<StructuredCreditTranche>()
                .map(StructuredCreditTranche::deal)
        })?
        .credit_model
        .correlation_structure
        .as_ref()
}

/// Shift the asset correlation of every structured-credit deal and note.
pub(crate) fn apply_asset_correlation_shock(
    delta_pts: f64,
    instruments: &mut [Box<dyn Instrument>],
) -> Result<InstrumentShockOutcome> {
    let mut matched = false;
    let mut changed_indices = Vec::new();
    let mut warnings = Vec::new();

    for (index, inst) in instruments.iter_mut().enumerate() {
        let Some(corr) = correlation_structure(inst.as_ref()) else {
            continue;
        };
        matched = true;
        let new_corr = corr.bump_asset(delta_pts)?;
        if new_corr == *corr {
            continue;
        }
        match inst.as_any_mut().downcast_mut::<StructuredCreditTranche>() {
            Some(note) => note.set_correlation(new_corr),
            None => {
                if let Some(deal) = inst.as_any_mut().downcast_mut::<StructuredCredit>() {
                    deal.credit_model.correlation_structure = Some(new_corr);
                }
            }
        }
        changed_indices.push(index);
    }

    if !matched {
        warnings.push(Warning::CorrelationShockNoMatch);
    }

    Ok(InstrumentShockOutcome {
        count: changed_indices.len(),
        changed_indices,
        warnings,
    })
}

/// Replacement collateral assumptions carried by
/// [`OperationSpec::StructuredCreditAssumptions`](crate::OperationSpec::StructuredCreditAssumptions).
pub(crate) struct CreditAssumptions<'a> {
    pub(crate) prepayment_spec: Option<&'a PrepaymentModelSpec>,
    pub(crate) default_spec: Option<&'a DefaultModelSpec>,
    pub(crate) recovery_spec: Option<&'a RecoveryModelSpec>,
}

impl CreditAssumptions<'_> {
    /// Copy `deal` with every supplied assumption replaced.
    fn applied_to(&self, deal: &StructuredCredit) -> StructuredCredit {
        let mut deal = deal.clone();
        if let Some(spec) = self.prepayment_spec {
            deal.credit_model.prepayment_spec = spec.clone();
        }
        if let Some(spec) = self.default_spec {
            deal.credit_model.default_spec = spec.clone();
        }
        if let Some(spec) = self.recovery_spec {
            deal.credit_model.recovery_spec = spec.clone();
        }
        deal
    }
}

/// Replace the collateral assumptions of every structured-credit deal and note.
///
/// A note is rebuilt on its re-assumed deal, keeping its identifier and
/// tranche. Instruments of other types are left untouched; a scenario that
/// reaches none warns.
pub(crate) fn apply_credit_assumptions(
    assumptions: CreditAssumptions<'_>,
    instruments: &mut [Box<dyn Instrument>],
) -> Result<InstrumentShockOutcome> {
    let mut changed_indices = Vec::new();
    for (index, inst) in instruments.iter_mut().enumerate() {
        if let Some(deal) = inst.as_any_mut().downcast_mut::<StructuredCredit>() {
            *deal = assumptions.applied_to(deal);
        } else if let Some(note) = inst.as_any_mut().downcast_mut::<StructuredCreditTranche>() {
            *note = note
                .with_deal(assumptions.applied_to(note.deal()))
                .map_err(|error| Error::Validation(error.to_string()))?;
        } else {
            continue;
        }
        changed_indices.push(index);
    }
    let warnings = if changed_indices.is_empty() {
        vec![Warning::StructuredCreditAssumptionsNoMatch]
    } else {
        Vec::new()
    };
    Ok(InstrumentShockOutcome {
        count: changed_indices.len(),
        changed_indices,
        warnings,
    })
}
