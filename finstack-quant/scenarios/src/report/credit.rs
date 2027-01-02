//! Reconcile credit selections and native changes against the authored request.

use crate::{
    AppliedShock, AppliedShockTarget, CollateralModels, Error, InstrumentParameter, OperationSpec,
    Result, ScenarioMarketTarget, ShockMagnitude, ShockUnit,
};
use finstack_quant_core::types::{CurveId, TrancheStrike};
use finstack_quant_models::credit::pool::CorrelationStructure;

fn invalid() -> Error {
    Error::Validation("Credit delivery conflicts with the authored request".into())
}

/// Validate the transitions in an isolated report. The enclosing application
/// separately binds their targets and amounts to the original request.
pub(super) fn check_standalone(shocks: &[AppliedShock]) -> Result<()> {
    for shock in shocks {
        let selected = match (&shock.applies_to, &shock.shock) {
            (
                AppliedShockTarget::Market {
                    target: ScenarioMarketTarget::BaseCorrelation { surface_id },
                },
                ShockMagnitude::BaseCorrelation {
                    value,
                    detachments_bp,
                    bindings,
                    fit_fingerprint,
                    ..
                },
            ) => {
                if bindings.iter().any(|binding| {
                    &binding.curve_id != surface_id
                        || binding.market_origin >= binding.maturity
                        || binding.index_version == 0
                        || binding.quote_ids.is_empty() == fit_fingerprint.is_some()
                }) {
                    return Err(invalid());
                }
                OperationSpec::BaseCorrBucketPts {
                    surface_id: surface_id.clone(),
                    detachment_bp: detachments_bp.clone(),
                    points: *value,
                }
            }
            (_, ShockMagnitude::CollateralAssumptions { changes }) => {
                let models = &changes.first().ok_or_else(invalid)?.after;
                OperationSpec::StructuredCreditAssumptions {
                    prepayment_spec: models.prepayment.clone(),
                    default_spec: models.default.clone(),
                    recovery_spec: models.recovery.clone(),
                }
            }
            (
                AppliedShockTarget::Instruments { overrides, .. },
                ShockMagnitude::Uniform { value, unit },
            ) if matches!(unit, ShockUnit::Absolute)
                || overrides
                    .iter()
                    .any(|row| row.parameter == InstrumentParameter::DefaultCopula) =>
            {
                let mut instrument_ids = overrides
                    .iter()
                    .map(|row| row.root_id.clone())
                    .collect::<Vec<_>>();
                instrument_ids.dedup();
                OperationSpec::AssetCorrelationPts {
                    instrument_ids,
                    delta_pts: *value,
                }
            }
            _ => continue,
        };
        selected.validate()?;
        check(&selected, shocks)?;
    }
    Ok(())
}

pub(super) fn check(op: &OperationSpec, shocks: &[AppliedShock]) -> Result<()> {
    match op {
        OperationSpec::BaseCorrBucketPts {
            surface_id,
            detachment_bp,
            points,
        } => base(shocks, Some(surface_id), detachment_bp.as_deref(), *points),
        OperationSpec::BaseCorrParallelPts { surface_id, points } => {
            base(shocks, Some(surface_id), None, *points)
        }
        OperationSpec::HierarchyBaseCorrParallelPts { points, .. } => {
            base(shocks, None, None, *points)
        }
        OperationSpec::AssetCorrelationPts {
            instrument_ids,
            delta_pts,
        } => copula(shocks, instrument_ids, *delta_pts),
        OperationSpec::StructuredCreditAssumptions {
            prepayment_spec,
            default_spec,
            recovery_spec,
        } => collateral(
            shocks,
            &CollateralModels {
                prepayment: prepayment_spec.clone(),
                default: default_spec.clone(),
                recovery: recovery_spec.clone(),
            },
        ),
        _ if shocks.iter().any(|s| {
            matches!(
                s.shock,
                ShockMagnitude::BaseCorrelation { .. }
                    | ShockMagnitude::CollateralAssumptions { .. }
            ) || matches!(&s.applies_to, AppliedShockTarget::Instruments { overrides, .. }
            if overrides.iter().any(|o| o.parameter == InstrumentParameter::DefaultCopula))
        }) =>
        {
            Err(invalid())
        }
        _ => Ok(()),
    }
}

fn base(
    shocks: &[AppliedShock],
    id: Option<&CurveId>,
    filter: Option<&[i32]>,
    points: f64,
) -> Result<()> {
    let [
        AppliedShock {
            applies_to:
                AppliedShockTarget::Market {
                    target: ScenarioMarketTarget::BaseCorrelation { surface_id },
                },
            shock:
                ShockMagnitude::BaseCorrelation {
                    detachments_bp,
                    levels,
                    value,
                    unit: ShockUnit::Absolute,
                    bindings,
                    ..
                },
            level_change: None,
        },
    ] = shocks
    else {
        return Err(invalid());
    };
    if id.is_some_and(|id| id != surface_id)
        || bindings.is_empty()
        || value.to_bits() != points.to_bits()
        || filter != detachments_bp.as_deref()
    {
        return Err(invalid());
    }
    if let Some(selected) = filter {
        if selected.len() != levels.len() {
            return Err(invalid());
        }
        for (&bp, level) in selected.iter().zip(levels) {
            if TrancheStrike::from_bp(bp)?.as_percent().to_bits() != level.detachment_pct.to_bits()
            {
                return Err(invalid());
            }
        }
    } else if levels.is_empty()
        || !levels
            .windows(2)
            .all(|pair| pair[0].detachment_pct < pair[1].detachment_pct)
    {
        return Err(invalid());
    }
    for level in levels {
        TrancheStrike::from_percent(level.detachment_pct)?;
        if (level.before >= 1.0 && points > 0.0)
            || !(0.0..=1.0).contains(&level.before)
            || !(0.0..=1.0).contains(&level.after)
            || (level.before + points).to_bits() != level.after.to_bits()
        {
            return Err(invalid());
        }
    }
    Ok(())
}

fn copula(shocks: &[AppliedShock], ids: &[String], delta: f64) -> Result<()> {
    let [
        AppliedShock {
            applies_to: AppliedShockTarget::Instruments { indices, overrides },
            shock:
                ShockMagnitude::Uniform {
                    value,
                    unit: ShockUnit::Absolute,
                },
            level_change: None,
        },
    ] = shocks
    else {
        return Err(invalid());
    };
    if value.to_bits() != delta.to_bits() {
        return Err(invalid());
    }
    let mut rows = overrides.iter().peekable();
    let mut changed = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for id in ids {
        let mut last = None;
        while let Some(row) = rows.next_if(|row| &row.root_id == id) {
            let before = row.before.ok_or_else(invalid)?;
            let after = CorrelationStructure::flat(before)?
                .bump_asset(delta)?
                .asset_correlation()?;
            if row.parameter != InstrumentParameter::DefaultCopula
                || !row.leg_path.is_empty()
                || row.after != Some(after)
                || !seen.insert(row.root_index)
                || last.is_some_and(|prior| prior >= row.root_index)
            {
                return Err(invalid());
            }
            last = Some(row.root_index);
            if before.to_bits() != after.to_bits() {
                changed.push(row.root_index);
            }
        }
        if last.is_none() {
            return Err(invalid());
        }
    }
    changed.sort_unstable();
    if rows.next().is_some() || &changed != indices {
        return Err(invalid());
    }
    Ok(())
}

fn collateral(shocks: &[AppliedShock], requested: &CollateralModels) -> Result<()> {
    let [
        AppliedShock {
            applies_to: AppliedShockTarget::Instruments { indices, overrides },
            shock: ShockMagnitude::CollateralAssumptions { changes },
            level_change: None,
        },
    ] = shocks
    else {
        return Err(invalid());
    };
    if !overrides.is_empty() || changes.is_empty() {
        return Err(invalid());
    }
    let mut changed = Vec::new();
    let mut last = None;
    for row in changes {
        if let Some(model) = &row.before.prepayment {
            model.validate()?;
        }
        if let Some(model) = &row.before.default {
            model.validate()?;
        }
        if let Some(model) = &row.before.recovery {
            model.validate()?;
        }
        if row.root_id.trim().is_empty()
            || row.deal_id.trim().is_empty()
            || &row.after != requested
            || row.before.prepayment.is_some() != requested.prepayment.is_some()
            || row.before.default.is_some() != requested.default.is_some()
            || row.before.recovery.is_some() != requested.recovery.is_some()
            || last.is_some_and(|prior| prior >= row.root_index)
        {
            return Err(invalid());
        }
        last = Some(row.root_index);
        if row.changed_effects() != 0 {
            changed.push(row.root_index);
        }
    }
    if &changed != indices {
        return Err(invalid());
    }
    Ok(())
}
