//! Structured-credit correlation and collateral-assumption shocks.

use super::instruments::InstrumentShockOutcome;
use crate::error::{Error, Result};
use crate::warning::Warning;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_models::credit::pool::{CorrelationStructure, StochasticDefaultSpec};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    StructuredCredit, StructuredCreditTranche,
};

/// Shift the selected copula coefficient. For pools without a copula, the
/// explicit asset dependence structure owns the parallel shock.
fn shifted_deal(deal: &StructuredCredit, delta: f64) -> Result<Option<StructuredCredit>> {
    let mut shifted = deal.clone();
    if let Some(StochasticDefaultSpec::Copula { correlation, .. }) =
        &mut shifted.credit_model.stochastic_default_spec
    {
        *correlation = CorrelationStructure::flat(*correlation)?
            .bump_asset(delta)?
            .asset_correlation()?;
    } else if let Some(corr) = &mut shifted.credit_model.correlation_structure {
        *corr = corr.bump_asset(delta)?;
    } else {
        return Ok(None);
    }
    Ok(Some(shifted))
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
        let Some(deal) = inst
            .as_any()
            .downcast_ref::<StructuredCredit>()
            .or_else(|| {
                inst.as_any()
                    .downcast_ref::<StructuredCreditTranche>()
                    .map(StructuredCreditTranche::deal)
            })
        else {
            continue;
        };
        let Some(shifted) = shifted_deal(deal, delta_pts)? else {
            continue;
        };
        matched = true;
        if shifted.credit_model.correlation_structure == deal.credit_model.correlation_structure
            && shifted.credit_model.stochastic_default_spec
                == deal.credit_model.stochastic_default_spec
        {
            continue;
        }
        if let Some(note) = inst.as_any().downcast_ref::<StructuredCreditTranche>() {
            *inst = Box::new(note.with_deal(shifted)?);
        } else {
            *inst = Box::new(shifted);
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
