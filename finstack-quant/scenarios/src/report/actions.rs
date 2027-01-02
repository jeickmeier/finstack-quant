//! Authored operation identity and observed changes in execution order.

use crate::{
    ApplicationReport, AppliedShock, AppliedShockTarget, CurveDelivery, Error, OperationSpec,
    Result, ScenarioSpec, ShockMagnitude, StatementAction,
};

/// Execution phases in their required publication order.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Deserialize,
    serde::Serialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ActionPhase {
    /// Date conditioning, elected replay and optional carry.
    Roll,
    /// Market or inventory action, after hierarchy selection.
    Market,
    /// Inline statement edit, after configured bindings.
    Statement,
}

/// Evidence for one active operation. Configured bindings have a separate
/// ordered ledger in the statement report.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ActionReport {
    /// Zero-based position in the original specification, shared by expansions.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub operation_index: usize,
    /// Stage in which this action ran.
    pub phase: ActionPhase,
    /// First entry in the application's ordered shock list.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub shock_start: usize,
    /// Contiguous shock entries emitted for this action, including identities.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub shock_count: usize,
    /// Changed parameters, quotes, inventory occurrences, dates or input cells.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub changed_effects: usize,
    /// Full native delivery for a curve action, including zero requests.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub curve: Option<CurveDelivery>,
}

fn invalid() -> Error {
    Error::Validation("Scenario report conflicts with its action or effect evidence".into())
}

pub(super) fn market_effects(
    shocks: &[AppliedShock],
    curve: Option<&CurveDelivery>,
) -> Result<usize> {
    if let Some(curve) = curve {
        if curve.before.id() != curve.after.id() || shocks.iter().any(|s| {
            !matches!(&s.applies_to, AppliedShockTarget::Market { target } if target.id_label() == curve.before.id().as_str())
        }) {
            return Err(invalid());
        }
        return curve.changed_effects();
    }
    // A non-curve action emits a single row, except an equity instruction
    // that applies one percentage to multiple distinct prices. Inventory
    // occurrences and surface cells are grouped inside the single row.
    if shocks.len() > 1
        && !shocks
            .iter()
            .all(|row| matches!(row.shock, ShockMagnitude::Equity(_)))
    {
        return Err(invalid());
    }
    let mut count = 0;
    for shock in shocks {
        shock.validate_vol_shock()?;
        count += match (&shock.applies_to, &shock.shock) {
            (
                AppliedShockTarget::Instruments { .. },
                ShockMagnitude::CollateralAssumptions { changes },
            ) => changes
                .iter()
                .map(crate::CollateralChange::changed_effects)
                .sum::<usize>(),
            (AppliedShockTarget::Instruments { overrides, .. }, _) => {
                overrides.iter().filter(|o| o.before != o.after).count()
            }
            (_, ShockMagnitude::Equity(quote)) => quote.changed_effects(),
            (_, ShockMagnitude::Fx(pair)) => pair.changed_effects(),
            (_, ShockMagnitude::VolBucket { cells, .. }) => cells
                .iter()
                .filter(|c| c.before.partial_cmp(&c.after) != Some(std::cmp::Ordering::Equal))
                .count(),
            (_, ShockMagnitude::BaseCorrelation { levels, .. }) => levels
                .iter()
                .filter(|c| c.before.to_bits() != c.after.to_bits())
                .count(),
            _ => return Err(invalid()),
        };
    }
    Ok(count)
}

impl ActionReport {
    pub(crate) fn market(
        operation_index: usize,
        shock_start: usize,
        shocks: &[AppliedShock],
        curve: Option<CurveDelivery>,
    ) -> Result<Self> {
        Ok(Self {
            operation_index,
            phase: ActionPhase::Market,
            shock_start,
            shock_count: shocks.len(),
            changed_effects: market_effects(shocks, curve.as_ref())?,
            curve,
        })
    }

    pub(crate) fn statement(action: &StatementAction, shock_start: usize) -> Self {
        Self {
            operation_index: action.position,
            phase: ActionPhase::Statement,
            shock_start,
            shock_count: 0,
            changed_effects: action
                .effects
                .iter()
                .filter(|e| e.before != e.after)
                .count(),
            curve: None,
        }
    }
}

impl ApplicationReport {
    pub(crate) fn validate(&self, spec: &ScenarioSpec) -> Result<()> {
        self.validate_evidence()?;
        if let Some(statements) = &self.statements {
            statements.validate_requests(spec)?;
        }
        if self.scenario_id != spec.id
            || self.template_lineage != spec.template_lineage
            || self.user_operations != spec.operations.len()
        {
            return Err(invalid());
        }
        crate::templates::registry::validate_lineage(spec)?;
        let mut retained = self.hierarchy_selections.iter().filter(|row| row.retained);
        let mut selectors = vec![false; spec.operations.len()];
        for row in &self.hierarchy_selections {
            selectors[row.operation_index] = true;
        }
        for (op, selected) in spec.operations.iter().zip(selectors) {
            if op.is_hierarchy() != selected {
                return Err(invalid());
            }
        }
        for action in &self.actions {
            // Standalone admission already established every index and span.
            let index = action.operation_index;
            let op = &spec.operations[index];
            let shocks =
                &self.applied_shocks[action.shock_start..action.shock_start + action.shock_count];
            super::prices::check_request(op, shocks)?;
            super::credit::check(op, shocks)?;
            if op.is_hierarchy() {
                let row = retained.next().ok_or_else(invalid)?;
                if row.operation_index != index || !row.matches_request(op, shocks) {
                    return Err(invalid());
                }
            }
            let phase = if let OperationSpec::TimeRollForward {
                period,
                roll_mode,
                policy,
                ..
            } = op
            {
                let roll = self.time_roll.as_ref().ok_or_else(invalid)?;
                roll.validate_roll(period, *roll_mode, policy)?;
                roll.validate_carry(policy.carry)?;
                ActionPhase::Roll
            } else if op.is_statement() {
                ActionPhase::Statement
            } else {
                ActionPhase::Market
            };
            if phase != action.phase {
                return Err(invalid());
            }
        }
        Ok(())
    }
}
