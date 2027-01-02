//! Invariants that a report must satisfy even without its originating specification.

use super::actions::market_effects;
use crate::{
    ActionPhase, ActionReport, ApplicationReport, AppliedShock, AppliedShockTarget, CarryStatus,
    Error, Result, ScenarioMarketTarget, ShockMagnitude, StatementAction, StatementRequest,
};

fn invalid() -> Error {
    Error::Validation(
        "Scenario action evidence disagrees with report counts or delivery order".into(),
    )
}

/// An instrument action emits one effect for each changed root. Multiple
/// selected legs of the same root still represent one inventory replacement.
fn emitted(shock: &AppliedShock, warnings: &mut Vec<crate::Warning>) -> Result<usize> {
    use ScenarioMarketTarget as Target;
    use ShockMagnitude as Move;
    let target = match &shock.applies_to {
        AppliedShockTarget::Market { target } => target,
        AppliedShockTarget::Instruments { indices, overrides } => {
            let mut changed = std::collections::BTreeSet::new();
            match &shock.shock {
                Move::CollateralAssumptions { changes }
                    if !changes.is_empty() && overrides.is_empty() =>
                {
                    changed.extend(
                        changes
                            .iter()
                            .filter(|c| c.changed_effects() != 0)
                            .map(|c| c.root_index),
                    );
                }
                Move::Uniform { .. } if !overrides.is_empty() => {
                    changed.extend(
                        overrides
                            .iter()
                            .filter(|row| row.before != row.after)
                            .map(|row| row.root_index),
                    );
                }
                _ => return Err(invalid()),
            }
            if shock.level_change.is_some() || !changed.iter().eq(indices) {
                return Err(invalid());
            }
            return Ok(indices.len());
        }
    };
    let id = match target {
        Target::Curve { .. } | Target::VolatilityIndex { .. } => return Err(invalid()),
        Target::BaseCorrelation { surface_id } => Some(surface_id.as_str()),
        Target::VolSurface { vol_surface_id } => Some(vol_surface_id.as_str()),
        Target::EquityPrice { spot_id } => Some(spot_id.as_str()),
        Target::Fx { .. } => None,
    };
    if let Some(id) = id {
        crate::spec::validation::check_id(id, "reported market target")?;
    }
    match (target, &shock.shock) {
        (Target::BaseCorrelation { .. }, Move::BaseCorrelation { levels, .. })
            if shock.level_change.is_none() =>
        {
            Ok(usize::from(
                levels
                    .iter()
                    .any(|c| c.before.to_bits() != c.after.to_bits()),
            ))
        }
        (Target::EquityPrice { .. }, Move::Equity(quote))
            if shock.level_change == Some(quote.levels()) =>
        {
            Ok(1)
        }
        (Target::Fx { .. }, Move::Fx(_)) if shock.level_change.is_none() => Ok(1),
        (Target::VolSurface { vol_surface_id }, Move::VolBucket { cells, .. })
            if shock.level_change.is_none() =>
        {
            if cells.is_empty() {
                warnings.push(crate::Warning::VolSurfaceBucketEmptySelection {
                    vol_surface_id: vol_surface_id.to_string(),
                });
            }
            Ok(1)
        }
        _ => Err(invalid()),
    }
}

impl crate::RollForwardReport {
    pub(super) fn validate_evidence(&self) -> Result<()> {
        if self.days < 0 || self.days != (self.new_date - self.old_date).whole_days() {
            return Err(Error::Validation("inconsistent scenario roll dates".into()));
        }
        self.validate_roll_rows()?;
        self.validate_carry(matches!(
            self.coverage.status,
            CarryStatus::Complete | CarryStatus::Incomplete
        ))
    }
}

impl ApplicationReport {
    /// Check phase, slot and effect evidence that travels with this report.
    ///
    /// The complete application envelope additionally binds these rows to
    /// the original specification and delivered market, model and inventory.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent authored indices, action order, delivery spans,
    /// counters, statement bindings or roll observations.
    pub fn validate_evidence(&self) -> Result<()> {
        if let Some(roll) = &self.time_roll {
            roll.validate_evidence()?;
        }
        // Bound allocations by actual delivered rows, never by an unchecked wire count.
        if self.expanded_operations != self.actions.len()
            || self.user_operations
                > self
                    .actions
                    .len()
                    .saturating_add(self.hierarchy_selections.len())
        {
            return Err(invalid());
        }
        self.validate_roll_context()?;
        crate::adapters::instruments::verify_effects(&self.applied_shocks)?;
        crate::HierarchySelection::validate_candidates(&self.hierarchy_selections)?;
        let mut active = self.hierarchy_selections.iter().filter(|row| row.retained);
        let mut retained = vec![None; self.user_operations];
        for row in &self.hierarchy_selections {
            let slot = retained.get_mut(row.operation_index).ok_or_else(invalid)?;
            *slot.get_or_insert(0usize) += usize::from(row.retained);
        }
        let mut seen = vec![0usize; self.user_operations];
        let mut inline = self.inline_actions()?.iter();
        let mut roll = self.time_roll.as_ref();
        let mut next = 0usize;
        let mut applied = 0usize;
        let mut changed = 0usize;
        let mut effects = 0usize;
        let mut prices = super::prices::PriceHistory::default();
        let mut expected_warnings = Vec::new();
        let mut previous = None;
        for action in &self.actions {
            let index = action.operation_index;
            *seen.get_mut(index).ok_or_else(invalid)? += 1;
            let key = (action.phase, index);
            if previous.is_some_and(|p| p > key)
                || action.shock_start != next
                || (action.phase != ActionPhase::Market
                    && (action.shock_count != 0
                        || action.curve.is_some()
                        || retained[index].is_some()))
            {
                return Err(invalid());
            }
            previous = Some(key);
            let end = next.checked_add(action.shock_count).ok_or_else(invalid)?;
            let shocks = self.applied_shocks.get(next..end).ok_or_else(invalid)?;
            let count = match action.phase {
                ActionPhase::Roll => {
                    let row = roll.take().ok_or_else(invalid)?;
                    expected_warnings.extend(row.failed_instruments.iter().map(|(id, reason)| {
                        crate::Warning::TimeRollInstrumentFailed {
                            instrument_id: id.clone(),
                            reason: reason.clone(),
                        }
                    }));
                    applied += 1;
                    usize::from(row.old_date != row.new_date)
                }
                ActionPhase::Market => {
                    if retained[index].is_some() {
                        let row = active.next().ok_or_else(invalid)?;
                        if row.operation_index != index || !row.matches_source(shocks) {
                            return Err(Error::Validation(
                                "hierarchy selection disagrees with its delivered source".into(),
                            ));
                        }
                    }
                    prices.check(shocks, &mut expected_warnings)?;
                    super::credit::check_standalone(shocks)?;
                    let count = market_effects(shocks, action.curve.as_ref())?;
                    if shocks.is_empty() && (action.curve.is_none() || count != 0) {
                        return Err(invalid());
                    }
                    if let Some(curve) = &action.curve {
                        curve.verify_transition(shocks, &mut expected_warnings)?;
                        applied = applied.checked_add(shocks.len()).ok_or_else(invalid)?;
                    } else {
                        for shock in shocks {
                            applied = applied
                                .checked_add(emitted(shock, &mut expected_warnings)?)
                                .ok_or_else(invalid)?;
                        }
                    }
                    count
                }
                ActionPhase::Statement => {
                    let entry = inline.next().ok_or_else(invalid)?;
                    if entry.position != index {
                        return Err(invalid());
                    }
                    applied += 1;
                    ActionReport::statement(entry, next).changed_effects
                }
            };
            if count != action.changed_effects {
                return Err(invalid());
            }
            next = end;
            changed += usize::from(count != 0);
            effects = effects.checked_add(count).ok_or_else(invalid)?;
        }
        let advanced = self
            .time_roll
            .as_ref()
            .is_some_and(|r| r.old_date != r.new_date);
        if roll.is_some()
            || inline.next().is_some()
            || next != self.applied_shocks.len()
            || advanced != self.changes.as_of_changed
            || (advanced && !self.changes.all_dirty)
            || !seen.into_iter().eq(retained.iter().map(|r| r.unwrap_or(1)))
            || self.operations_applied != applied
            || self.changed_actions != changed
            || self.unchanged_actions != self.actions.len() - changed
            || self.changed_effects != effects
        {
            return Err(invalid());
        }
        if self.warnings != expected_warnings {
            return Err(invalid());
        }
        self.validate_vol_evidence()?;
        self.validate_template_actions(&retained)?;
        self.validate_manifest()
    }

    // All admitted templates contain direct market or inventory instructions.
    // This runs after admission has established sorted actions and safe spans.
    fn validate_template_actions(&self, retained: &[Option<usize>]) -> Result<()> {
        use crate::OperationSpec as Op;
        crate::spec::validation::validate_scenario_id(&self.scenario_id)?;
        crate::templates::registry::validate_identity(
            &self.scenario_id,
            &self.template_lineage,
            self.user_operations,
        )?;
        crate::templates::registry::validate_blocks(
            &self.template_lineage,
            self.user_operations,
            |index, op, _| {
                if retained[index].is_some() {
                    return Err(invalid());
                }
                let position = self
                    .actions
                    .binary_search_by_key(&(ActionPhase::Market, index), |row| {
                        (row.phase, row.operation_index)
                    })
                    .map_err(|_| invalid())?;
                let action = &self.actions[position];
                let shocks = &self.applied_shocks[action.shock_start..][..action.shock_count];
                if let Some(curve) = &action.curve {
                    return if &curve.request == op {
                        Ok(())
                    } else {
                        Err(invalid())
                    };
                }
                let matched = match op {
                    Op::MarketFxPct { .. } | Op::EquityPricePct { .. } => {
                        return super::prices::check_request(op, shocks);
                    }
                    Op::VolSurfaceParallelPct {
                        vol_surface_id,
                        pct,
                    } => matches!(
                        shocks, [AppliedShock {
                            applies_to: AppliedShockTarget::Market {target: ScenarioMarketTarget::VolSurface {vol_surface_id: id}},
                            shock: ShockMagnitude::VolBucket {expiries_years: None, secondary: None, value, ..}, ..
                        }] if id == vol_surface_id && value.to_bits() == pct.to_bits()
                    ),
                    Op::InstrumentSpreadBpByAttr { bp, .. } => matches!(
                        shocks, [AppliedShock {
                            applies_to: AppliedShockTarget::Instruments {overrides, ..},
                            shock: ShockMagnitude::Uniform {value,unit: crate::ShockUnit::Bp}, ..
                        }] if value.to_bits() == bp.to_bits() && overrides.iter().all(|o| o.parameter == crate::InstrumentParameter::SpreadBp)
                    ),
                    _ => false,
                };
                if matched { Ok(()) } else { Err(invalid()) }
            },
        )
    }

    fn validate_roll_context(&self) -> Result<()> {
        let mut effective = self.time_roll.as_ref().map(|r| r.new_date);
        let statement_date = self
            .statements
            .as_ref()
            .and_then(|s| s.result.provenance.as_ref()?.valuation_date);
        let fx_dates = self
            .applied_shocks
            .iter()
            .filter_map(|row| match &row.shock {
                ShockMagnitude::Fx(delivery) => Some(delivery.on),
                _ => None,
            });
        for date in statement_date.into_iter().chain(fx_dates) {
            if *effective.get_or_insert(date) != date {
                return Err(invalid());
            }
        }
        Ok(())
    }

    fn inline_actions(&self) -> Result<&[StatementAction]> {
        let Some(report) = &self.statements else {
            return Ok(&[]);
        };
        report.validate_actions()?;
        let (configured, inline) = report
            .actions
            .split_at_checked(report.config.bindings.len())
            .ok_or_else(invalid)?;
        if report.actions.is_empty()
            || report.actions.iter().any(|a| a.effects.is_empty())
            || inline.iter().any(|a| a.configured)
        {
            return Err(invalid());
        }
        for (position, (entry, expected)) in
            configured.iter().zip(&report.config.bindings).enumerate()
        {
            if !entry.configured
                || entry.position != position
                || entry.node_id != expected.node_id
                || !matches!(&entry.request, StatementRequest::Rate { binding } if binding == expected)
            {
                return Err(invalid());
            }
        }
        Ok(inline)
    }
}
