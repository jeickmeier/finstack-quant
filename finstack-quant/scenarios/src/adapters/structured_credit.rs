//! Structured-credit correlation and collateral-assumption shocks.

use super::instruments::InstrumentShockOutcome;
use crate::error::{Error, Result};
use crate::{CollateralChange, CollateralModels};
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_models::credit::pool::{CorrelationStructure, StochasticDefaultSpec};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    StructuredCredit, StructuredCreditTranche,
};

/// Resolve the authored stochastic default parameter against live collateral.
/// Only the valuation owner can prepare the complete waterfall schedule.
pub(crate) fn active_copula(
    deal: &StructuredCredit,
    as_of: finstack_quant_core::dates::Date,
) -> Result<Option<f64>> {
    deal.validate_for_pricing()?;
    let model = &deal.credit_model;
    let Some(default @ StochasticDefaultSpec::Copula { .. }) = &model.stochastic_default_spec
    else {
        return Ok(None);
    };
    // The scalar copula cannot stand in for a sector pair or labelled matrix.
    if let Some(structure) = &model.correlation_structure {
        structure.asset_correlation()?;
    }
    if deal
        .instrument_pricing_overrides
        .model_config
        .structured_credit_pool_granularity
        .is_none()
    {
        return Err(Error::Validation(
            "asset correlation requires structured_credit_pool_granularity".into(),
        ));
    }
    default.build()?;
    let pool = deal.pool.normalized(deal.closing_date)?;
    if as_of >= deal.maturity
        || deal.frequency.months().is_none()
        || model.card.is_some()
        || model.default_spec.is_target()
        || matches!(
            model.recovery_spec.curve(),
            finstack_quant_cashflows::builder::RecoveryCurve::Vector { .. }
        )
        || pool.assets.iter().any(|asset| asset.liquidation.is_some())
    {
        return Ok(None);
    }
    let mut names = finstack_quant_core::FxHashSet::default();
    let mut active = false;
    for asset in &pool.assets {
        if pool.instruments.is_none()
            && (asset.id.as_str().trim().is_empty() || !names.insert(asset.id.as_str()))
        {
            return Err(Error::Validation(
                "copula pool requires unique nonempty asset IDs".into(),
            ));
        }
        // A contractual monthly default override bypasses the pool copula.
        // Instrument collateral supplies its own hazards to the copula.
        active |= !asset.defaulted
            && asset.maturity > as_of
            && asset.balance.amount() > 0.0
            && (pool.instruments.is_some() || asset.mdr_override.is_none());
    }
    Ok(default.correlation().filter(|_| active))
}

/// Apply an ordered list of exact deal IDs to the engine's private inventory.
/// Independent holdings of the same deal each retain their inventory position.
pub(crate) fn apply_asset_correlation_shock(
    instrument_ids: &[String],
    delta_pts: f64,
    instruments: &mut [Box<dyn Instrument>],
    as_of: finstack_quant_core::dates::Date,
) -> Result<InstrumentShockOutcome> {
    let mut outcome = InstrumentShockOutcome::default();
    for id in instrument_ids {
        let mut matched = false;
        for (index, instrument) in instruments
            .iter_mut()
            .enumerate()
            .filter(|(_, item)| item.id() == id)
        {
            matched = true;
            let inst_type = instrument.key();
            let unsupported = || Error::UnsupportedInstrumentShock {
                inst_type,
                instrument_id: id.clone(),
                shock_kind: "asset correlation".into(),
            };
            let deal = instrument
                .as_any_mut()
                .downcast_mut::<StructuredCredit>()
                .ok_or_else(unsupported)?;
            let before = active_copula(deal, as_of)?.ok_or_else(unsupported)?;
            let shifted = CorrelationStructure::flat(before)?
                .bump_asset(delta_pts)?
                .asset_correlation()?;
            let Some(StochasticDefaultSpec::Copula { correlation, .. }) =
                &mut deal.credit_model.stochastic_default_spec
            else {
                return Err(unsupported());
            };
            *correlation = shifted;
            let after = active_copula(deal, as_of)?.ok_or_else(unsupported)?;
            if before.to_bits() != after.to_bits() {
                outcome.changed_indices.push(index);
            }
            outcome.overrides.push(crate::InstrumentOverrideEffect {
                root_index: index,
                root_id: id.clone(),
                leg_path: Vec::new(),
                parameter: crate::InstrumentParameter::DefaultCopula,
                before: Some(before),
                after: Some(after),
            });
        }
        if !matched {
            return Err(Error::NoInstrumentMatch {
                selector: format!("top-level instrument '{id}'"),
            });
        }
    }
    outcome.count = outcome.changed_indices.len();
    Ok(outcome)
}

/// Replacement collateral assumptions carried by
/// [`OperationSpec::StructuredCreditAssumptions`](crate::OperationSpec::StructuredCreditAssumptions).
pub(crate) struct CreditAssumptions<'a> {
    pub(crate) prepayment_spec: Option<&'a PrepaymentModelSpec>,
    pub(crate) default_spec: Option<&'a DefaultModelSpec>,
    pub(crate) recovery_spec: Option<&'a RecoveryModelSpec>,
}

impl CreditAssumptions<'_> {
    fn selected(&self, deal: &StructuredCredit) -> CollateralModels {
        CollateralModels {
            prepayment: self
                .prepayment_spec
                .map(|_| deal.credit_model.prepayment_spec.clone()),
            default: self
                .default_spec
                .map(|_| deal.credit_model.default_spec.clone()),
            recovery: self
                .recovery_spec
                .map(|_| deal.credit_model.recovery_spec.clone()),
        }
    }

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
/// reaches none fails before the staged inventory can be published.
pub(crate) fn apply_credit_assumptions(
    assumptions: CreditAssumptions<'_>,
    instruments: &mut [Box<dyn Instrument>],
) -> Result<InstrumentShockOutcome> {
    let mut outcome = InstrumentShockOutcome::default();
    for (root_index, inst) in instruments.iter_mut().enumerate() {
        let note = inst.as_any().downcast_ref::<StructuredCreditTranche>();
        let Some(deal) = inst
            .as_any()
            .downcast_ref::<StructuredCredit>()
            .or_else(|| note.map(StructuredCreditTranche::deal))
        else {
            continue;
        };
        deal.validate_for_pricing()?;
        let updated = assumptions.applied_to(deal);
        updated.validate_for_pricing()?;
        let change = CollateralChange {
            root_index,
            root_id: inst.id().to_owned(),
            deal_id: deal.id().to_owned(),
            before: assumptions.selected(deal),
            after: assumptions.selected(&updated),
        };
        if change.changed_effects() != 0 {
            *inst = if let Some(note) = note {
                Box::new(
                    note.with_deal(updated)
                        .map_err(|error| Error::Validation(error.to_string()))?,
                )
            } else {
                Box::new(updated)
            };
            outcome.changed_indices.push(root_index);
        }
        outcome.collateral.push(change);
    }
    if outcome.collateral.is_empty() {
        return Err(Error::NoInstrumentMatch {
            selector: "structured-credit deal or note".into(),
        });
    }
    outcome.count = outcome.changed_indices.len();
    Ok(outcome)
}

/// Verify each affected inventory slot against the latest replacement of each
/// selected model. Unselected models can have a different last action.
pub(crate) fn verify_collateral(
    instruments: &[Box<dyn Instrument>],
    report: &crate::ApplicationReport,
) -> Result<()> {
    let mut prior = std::collections::HashMap::<usize, CollateralModels>::new();
    let invalid =
        || Error::Replay("Collateral evidence conflicts with the restored inventory".into());
    for shock in report.applied_shocks.iter().rev() {
        let crate::ShockMagnitude::CollateralAssumptions { changes } = &shock.shock else {
            continue;
        };
        let mut rows = changes.iter();
        for (index, inst) in instruments.iter().enumerate() {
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
            let change = rows.next().ok_or_else(invalid)?;
            if change.root_index != index
                || change.root_id != inst.id()
                || change.deal_id != deal.id()
            {
                return Err(invalid());
            }
            let expected = prior.entry(index).or_insert_with(|| CollateralModels {
                prepayment: Some(deal.credit_model.prepayment_spec.clone()),
                default: Some(deal.credit_model.default_spec.clone()),
                recovery: Some(deal.credit_model.recovery_spec.clone()),
            });
            if change.after.prepayment.is_some() {
                if change.after.prepayment != expected.prepayment {
                    return Err(invalid());
                }
                expected.prepayment.clone_from(&change.before.prepayment);
            }
            if change.after.default.is_some() {
                if change.after.default != expected.default {
                    return Err(invalid());
                }
                expected.default.clone_from(&change.before.default);
            }
            if change.after.recovery.is_some() {
                if change.after.recovery != expected.recovery {
                    return Err(invalid());
                }
                expected.recovery.clone_from(&change.before.recovery);
            }
        }
        if rows.next().is_some() {
            return Err(invalid());
        }
    }
    Ok(())
}
