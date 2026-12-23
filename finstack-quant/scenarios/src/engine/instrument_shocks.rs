//! Instrument, structured-credit correlation and structured-credit assumption shock application.

use crate::adapters::instruments::{
    InstrumentFilter, InstrumentShockOutcome, ShockKind, apply_instrument_shock,
};
use crate::error::Result;
use crate::spec::OperationSpec;
use crate::warning::Warning;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::StructuredCredit;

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
        )?,
        OperationSpec::InstrumentPricePctByAttr { attrs, pct } => apply_instrument_shock(
            inventory(instruments)?,
            InstrumentFilter::Attrs(attrs),
            ShockKind::Price,
            *pct,
        )?,
        OperationSpec::InstrumentSpreadBpByType {
            instrument_types,
            bp,
        } => apply_instrument_shock(
            inventory(instruments)?,
            InstrumentFilter::Types(instrument_types),
            ShockKind::Spread,
            *bp,
        )?,
        OperationSpec::InstrumentSpreadBpByAttr { attrs, bp } => apply_instrument_shock(
            inventory(instruments)?,
            InstrumentFilter::Attrs(attrs),
            ShockKind::Spread,
            *bp,
        )?,
        OperationSpec::AssetCorrelationPts { delta_pts } => {
            apply_correlation_shock(CorrelationKind::Asset, *delta_pts, inventory(instruments)?)
        }
        OperationSpec::PrepayDefaultCorrelationPts { delta_pts } => apply_correlation_shock(
            CorrelationKind::PrepayDefault,
            *delta_pts,
            inventory(instruments)?,
        ),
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

/// Which structured-credit correlation parameter a shock targets.
#[derive(Debug, Clone, Copy)]
enum CorrelationKind {
    /// Asset correlation (clamped to `[0, 0.99]`).
    Asset,
    /// Prepay-default correlation (clamped to `[-0.99, 0.99]`).
    PrepayDefault,
}

fn apply_correlation_shock(
    kind: CorrelationKind,
    delta_pts: f64,
    instruments: &mut [Box<dyn Instrument>],
) -> InstrumentShockOutcome {
    let mut changed_indices = Vec::new();
    let mut warnings = Vec::new();

    for (index, inst) in instruments.iter_mut().enumerate() {
        use finstack_quant_valuations::instruments::fixed_income::structured_credit::StructuredCreditTranche;
        let instrument_id = inst.id().to_owned();
        let deal = inst
            .as_any()
            .downcast_ref::<StructuredCredit>()
            .or_else(|| {
                inst.as_any()
                    .downcast_ref::<StructuredCreditTranche>()
                    .map(StructuredCreditTranche::deal)
            });
        let Some(corr) = deal.and_then(|deal| deal.credit_model.correlation_structure.as_ref())
        else {
            continue;
        };
        let (new_corr, clamp_info) = match kind {
            CorrelationKind::Asset => corr.bump_asset(delta_pts),
            CorrelationKind::PrepayDefault => corr.bump_prepay_default(delta_pts),
        };
        if let Some(info) = clamp_info {
            warnings.push(Warning::CorrelationClamped {
                instrument_id,
                detail: info,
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
    use finstack_quant_valuations::instruments::fixed_income::structured_credit::StructuredCreditTranche;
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
