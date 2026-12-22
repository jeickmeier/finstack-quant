//! Instrument, structured-credit correlation and structured-credit assumption shock application.

use crate::adapters::instruments::{
    InstrumentFilter, InstrumentShockOutcome, ShockKind, apply_instrument_shock,
};
use crate::error::Result;
use crate::spec::OperationSpec;
use crate::warning::Warning;
use finstack_quant_models::credit::pool::CorrelationStructure;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    StructuredCredit, StructuredCreditTranche,
};

/// Fail when a prepay-default correlation shock would reach a deal or note.
///
/// The structured-credit pricer drives prepayments and defaults with one
/// shared factor and never reads `prepay_default_correlation`, so the shock
/// could not change a value. Callers run this before the first mutation.
pub(super) fn check_prepay_default_shock(
    operations: &[OperationSpec],
    instruments: &[Box<dyn Instrument>],
) -> Result<()> {
    let shocks_coupling = operations
        .iter()
        .any(|op| matches!(op, OperationSpec::PrepayDefaultCorrelationPts { .. }));
    if !shocks_coupling {
        return Ok(());
    }
    match instruments
        .iter()
        .find(|inst| correlation_structure(inst.as_ref()).is_some())
    {
        Some(inst) => Err(crate::error::Error::Validation(format!(
            "prepay_default_correlation_pts cannot shock '{}': the structured-credit pricer \
             drives prepayments and defaults with one shared factor and does not read a \
             prepay-default correlation, so the value would not change",
            inst.id()
        ))),
        None => Ok(()),
    }
}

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

/// Apply an instrument-scoped operation to the inventory.
///
/// Returns `None` for every operation that does not mutate instruments.
pub(super) fn apply_instrument_operation(
    op: &OperationSpec,
    instruments: &mut Option<&mut Vec<Box<dyn Instrument>>>,
) -> Result<Option<InstrumentShockOutcome>> {
    let outcome = match op {
        OperationSpec::InstrumentPricePctByType {
            instrument_types,
            pct,
        } => apply_instrument_shock(
            inventory(instruments)?,
            InstrumentFilter::Types(instrument_types),
            ShockKind::Price,
            *pct,
        ),
        OperationSpec::InstrumentPricePctByAttr { attrs, pct } => apply_instrument_shock(
            inventory(instruments)?,
            InstrumentFilter::Attrs(attrs),
            ShockKind::Price,
            *pct,
        ),
        OperationSpec::InstrumentSpreadBpByType {
            instrument_types,
            bp,
        } => apply_instrument_shock(
            inventory(instruments)?,
            InstrumentFilter::Types(instrument_types),
            ShockKind::Spread,
            *bp,
        ),
        OperationSpec::InstrumentSpreadBpByAttr { attrs, bp } => apply_instrument_shock(
            inventory(instruments)?,
            InstrumentFilter::Attrs(attrs),
            ShockKind::Spread,
            *bp,
        ),
        OperationSpec::AssetCorrelationPts { delta_pts } => {
            apply_asset_correlation_shock(*delta_pts, inventory(instruments)?)
        }
        // `check_prepay_default_shock` has already failed if there is a target.
        OperationSpec::PrepayDefaultCorrelationPts { .. } => InstrumentShockOutcome {
            count: 0,
            changed_indices: Vec::new(),
            warnings: vec![Warning::CorrelationShockNoMatch],
        },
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
        crate::error::Error::internal(
            "instrument-scoped operation reached the engine without an instrument inventory",
        )
    })
}

/// Shift the asset correlation of every structured-credit deal and note,
/// clamped to `[0, 0.99]`.
fn apply_asset_correlation_shock(
    delta_pts: f64,
    instruments: &mut [Box<dyn Instrument>],
) -> InstrumentShockOutcome {
    let mut changed_indices = Vec::new();
    let mut warnings = Vec::new();

    for (index, inst) in instruments.iter_mut().enumerate() {
        let Some(corr) = correlation_structure(inst.as_ref()) else {
            continue;
        };
        let (new_corr, clamp_info) = corr.bump_asset(delta_pts);
        if let Some(detail) = clamp_info {
            warnings.push(Warning::CorrelationClamped {
                instrument_id: inst.id().to_owned(),
                detail,
            });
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

    if changed_indices.is_empty() {
        warnings.push(Warning::CorrelationShockNoMatch);
    }

    InstrumentShockOutcome {
        count: changed_indices.len(),
        changed_indices,
        warnings,
    }
}

/// Replacement collateral assumptions carried by
/// [`OperationSpec::StructuredCreditAssumptions`].
struct CreditAssumptions<'a> {
    prepayment_spec: Option<&'a finstack_quant_cashflows::builder::PrepaymentModelSpec>,
    default_spec: Option<&'a finstack_quant_cashflows::builder::DefaultModelSpec>,
    recovery_spec: Option<&'a finstack_quant_cashflows::builder::RecoveryModelSpec>,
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
fn apply_credit_assumptions(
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
                .map_err(|error| crate::error::Error::Validation(error.to_string()))?;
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
