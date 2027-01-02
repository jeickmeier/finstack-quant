//! Stored forecast inputs and their separate checked evaluation.

use crate::{RateBindingSpec, StatementConfig};
use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_statements::types::{AmountOrScalar, NodeId};
use serde::{Deserialize, Serialize};

/// Outcome of an active statement phase on a candidate model.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StatementReport {
    /// Immutable configured bindings, snapshot election and check policy.
    pub config: StatementConfig,
    /// Configured actions followed by inline actions in execution order.
    pub actions: Vec<StatementAction>,
    /// Evaluated cells, provenance and completed checks after all input edits.
    pub result: StatementResult,
}

/// Input transformation as requested, including the quote basis of a binding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum StatementRequest {
    /// Scale a signed series in its native units.
    Percent {
        /// Percentage change. Minus one hundred sets the value to zero.
        pct: f64,
    },
    /// Replace each stored forecast input.
    Assign {
        /// Exact input in the series units.
        value: AmountOrScalar,
    },
    /// Replace each scalar forecast input with a common annual rate.
    Rate {
        /// Typed factor source, accrual dates and annual decimal convention.
        binding: RateBindingSpec,
    },
}

/// One ordered input action, including identities.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StatementAction {
    /// True for the initial configured list, false for inline scenario operations.
    pub configured: bool,
    /// Zero-based position within that list or the original scenario.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub position: usize,
    /// Exact node that supplied the stored inputs.
    pub node_id: NodeId,
    /// Requested edit before dispatch to the input type.
    pub request: StatementRequest,
    /// Every eligible stored input, in canonical timeline order.
    pub effects: Vec<StatementEffect>,
}

/// A single stored observation before and after the action. Equal values
/// indicate an admitted identity, regardless of evaluation visibility.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StatementEffect {
    /// Nonactual period containing this observation.
    #[schemars(with = "String")]
    pub period: PeriodId,
    /// Stored input as left by the preceding action.
    pub before: AmountOrScalar,
    /// Stored input seen by the next action.
    pub after: AmountOrScalar,
}

fn inconsistent() -> crate::Error {
    crate::Error::Validation(
        "Statement action evidence disagrees with the requested or delivered inputs".into(),
    )
}

impl StatementAction {
    fn matches(&self, op: &crate::OperationSpec) -> bool {
        use crate::OperationSpec;
        match (&self.request, op) {
            (
                StatementRequest::Rate { binding },
                OperationSpec::RateBinding { binding: original },
            ) => binding == original,
            (
                StatementRequest::Assign { value },
                OperationSpec::StmtForecastAssign {
                    node_id,
                    value: original,
                },
            ) => node_id == &self.node_id && value == original,
            (
                StatementRequest::Percent { pct },
                OperationSpec::StmtForecastPercent {
                    node_id,
                    pct: original,
                },
            ) => node_id == &self.node_id && pct.to_bits() == original.to_bits(),
            _ => false,
        }
    }

    /// Resolve an input edit from the delivered evidence alone. A binding
    /// quotes the same annual decimal rate across every stored forecast.
    /// Full restoration also checks the quote against its actual source.
    fn delivered_edit(&self) -> crate::Result<crate::adapters::statements::ForecastEdit> {
        use crate::adapters::statements::ForecastEdit;
        Ok(match &self.request {
            StatementRequest::Assign { value } => ForecastEdit::Assign(*value),
            StatementRequest::Percent { pct } => ForecastEdit::Scale(*pct),
            StatementRequest::Rate { binding } => {
                binding.validate()?;
                if binding.node_id != self.node_id {
                    return Err(inconsistent());
                }
                let AmountOrScalar::Scalar(rate) =
                    self.effects.first().ok_or_else(inconsistent)?.after
                else {
                    return Err(inconsistent());
                };
                binding
                    .compounding
                    .convert_rate(rate, binding.accrual()?, &binding.compounding)?;
                ForecastEdit::Assign(AmountOrScalar::Scalar(rate))
            }
        })
    }
}

impl StatementReport {
    pub(super) fn validate_requests(&self, spec: &crate::ScenarioSpec) -> crate::Result<()> {
        if self
            .actions
            .iter()
            .filter(|action| !action.configured)
            .any(|action| {
                !spec
                    .operations
                    .get(action.position)
                    .is_some_and(|op| action.matches(op))
            })
        {
            return Err(inconsistent());
        }
        Ok(())
    }

    /// Check standalone evidence against the delivered timeline, typed
    /// values and evaluation metadata, without evaluating a second time.
    /// Manifest validation separately reconciles chained before/after edits.
    pub(super) fn validate_actions(&self) -> crate::Result<()> {
        use finstack_quant_statements::{
            evaluator::{CellSource, CellStatus, ObservationCutoff},
            types::NodeValueType,
        };
        use std::collections::{HashMap, HashSet};
        let run = self.result.provenance.as_ref().ok_or_else(inconsistent)?;
        if run.observation_cutoff != self.config.cutoff || run.valuation_date.is_none() {
            return Err(inconsistent());
        }
        match (&self.config.checks, &self.result.check_report) {
            (Some(suite), Some(checks)) => {
                if !suite
                    .resolve()?
                    .check_ids()
                    .into_iter()
                    .eq(checks.results.iter().map(|check| check.check_id.as_str()))
                {
                    return Err(inconsistent());
                }
            }
            (None, None) => {}
            _ => return Err(inconsistent()),
        }
        let mut configured = HashSet::new();
        let periods = self.result.periods.as_ref().ok_or_else(inconsistent)?;
        let forecasts: HashMap<_, _> = periods
            .iter()
            .filter(|p| !p.is_actual())
            .enumerate()
            .map(|(i, period)| (period.get_id(), i))
            .collect();
        let mut last = HashMap::new();
        for action in &self.actions {
            let node = action.node_id.as_str();
            if action.configured && !configured.insert(node) {
                return Err(inconsistent());
            }
            if let Some(prior) = last.insert(node, action)
                && !prior
                    .effects
                    .iter()
                    .map(|e| e.period)
                    .eq(action.effects.iter().map(|e| e.period))
            {
                return Err(inconsistent());
            }
            let currency = match self
                .result
                .node_value_types
                .get(node)
                .ok_or_else(inconsistent)?
            {
                NodeValueType::Monetary { currency } => Some(*currency),
                NodeValueType::Scalar => None,
            };
            let edit = action.delivered_edit()?;
            let mut previous = None;
            for effect in &action.effects {
                let index = forecasts.get(&effect.period).ok_or_else(inconsistent)?;
                if previous.is_some_and(|prior| prior >= index)
                    || effect.before.currency() != currency
                    || !effect.before.value().is_finite()
                    || !effect.after.value().is_finite()
                    || edit.apply(effect.before)? != effect.after
                {
                    return Err(inconsistent());
                }
                previous = Some(index);
            }
        }
        for (node, action) in last {
            for effect in &action.effects {
                let cell = self
                    .result
                    .get_cell(node, &effect.period)
                    .ok_or_else(inconsistent)?;
                // A dated, hidden observation may be superseded by a
                // forecast or formula. Compare the published value directly
                // only when the evaluator selected the edited input.
                if cell.status == CellStatus::Missing
                    || (cell.source == Some(CellSource::Value) && cell.value != Some(effect.after))
                    || (cell.status == CellStatus::Value
                        && (cell.source.is_none()
                            || (run.observation_cutoff == ObservationCutoff::FullSnapshot
                                && cell.source != Some(CellSource::Value))))
                {
                    return Err(inconsistent());
                }
            }
        }
        Ok(())
    }
}
