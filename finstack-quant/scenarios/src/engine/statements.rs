//! Ordered actions against the private final market and statement model.

use crate::adapters::statements::{
    apply_forecast_assign, apply_forecast_percent, update_rate_from_binding,
};
use crate::context::ExecutionContext;
use crate::error::{Error, Result};
use crate::spec::{OperationSpec, ScenarioSpec};
use crate::{StatementAction, StatementConfig, StatementReport, StatementRequest};
use finstack_quant_core::{dates::Date, market_data::context::MarketContext};
use finstack_quant_statements::evaluator::{Evaluator, StatementResult};
use finstack_quant_statements::types::FinancialModelSpec;
use std::collections::HashSet;

fn missing_model() -> Error {
    Error::MissingStatementModel {
        operation: "statement operation or rate binding".to_string(),
    }
}

pub(crate) fn active(ops: &[OperationSpec], config: Option<&StatementConfig>) -> bool {
    !matches!(
        ops,
        [OperationSpec::TimeRollForward {
            apply_shocks: false,
            ..
        }]
    ) && (ops.iter().any(OperationSpec::is_statement)
        || config.is_some_and(|c| !c.bindings.is_empty()))
}

fn required_config(config: Option<&StatementConfig>) -> Result<&StatementConfig> {
    config.ok_or_else(|| {
        Error::Validation("Statement operations require an explicit observation cutoff".into())
    })
}

/// Validate and stage the opening model before market changes. Resolve
/// active targets only when their action runs. An assignment cannot repair
/// an invalid opening observation, even when it overwrites every value.
pub(super) fn prepare_statement_model(
    spec: &ScenarioSpec,
    ctx: &ExecutionContext,
    config: Option<&StatementConfig>,
) -> Result<Option<FinancialModelSpec>> {
    if !active(&spec.operations, config) {
        return Ok(None);
    }
    let mut model = ctx.model.as_deref().ok_or_else(missing_model)?.clone();
    let config = required_config(config)?;
    validate_bindings(config)?;
    if let Err(error) = model.validate_semantics() {
        // An empty draft has no executable statement node. Name the first
        // unsatisfiable request when reporting this prerequisite failure.
        if model.nodes.is_empty()
            && let Some(id) = config.bindings.first().map(|b| &b.node_id).or_else(|| {
                spec.operations.iter().find_map(|op| match op {
                    OperationSpec::RateBinding { binding } => Some(&binding.node_id),
                    OperationSpec::StmtForecastPercent { node_id, .. }
                    | OperationSpec::StmtForecastAssign { node_id, .. } => Some(node_id),
                    _ => None,
                })
            })
        {
            return Err(Error::NodeNotFound {
                node_id: id.to_string(),
            });
        }
        return Err(error.into());
    }
    Ok(Some(model))
}

fn validate_bindings(config: &StatementConfig) -> Result<()> {
    let mut nodes = HashSet::new();
    for binding in &config.bindings {
        binding.validate()?;
        if !nodes.insert(&binding.node_id) {
            return Err(Error::Validation(format!(
                "Duplicate configured binding for '{}'",
                binding.node_id
            )));
        }
    }
    Ok(())
}

/// The caller owns the candidate and publishes it only after success here.
pub(super) fn apply_statement_operations(
    ops: &[OperationSpec],
    ctx: &mut ExecutionContext,
    config: Option<&StatementConfig>,
) -> Result<Option<StatementReport>> {
    if !active(ops, config) {
        return Ok(None);
    }
    let _span = tracing::info_span!("phase_2_statements").entered();
    let config = required_config(config)?;
    let model = ctx.model.as_deref_mut().ok_or_else(missing_model)?;
    let actions = apply_inputs(ops, model, ctx.market, config)?;
    let result = evaluate(model, ctx.market, ctx.as_of, config)?;
    Ok(Some(StatementReport {
        config: config.clone(),
        actions,
        result,
    }))
}

fn evaluate(
    model: &FinancialModelSpec,
    market: &MarketContext,
    as_of: Date,
    config: &StatementConfig,
) -> Result<StatementResult> {
    let mut evaluator = Evaluator::new();
    if let Some(suite) = &config.checks {
        evaluator = evaluator.with_checks(suite.resolve()?);
    }
    Ok(evaluator.evaluate_with_market(model, market, as_of, config.cutoff)?)
}

fn apply_inputs(
    ops: &[OperationSpec],
    model: &mut FinancialModelSpec,
    market: &MarketContext,
    config: &StatementConfig,
) -> Result<Vec<StatementAction>> {
    let mut actions = Vec::new();
    for (position, binding) in config.bindings.iter().enumerate() {
        actions.push(StatementAction {
            configured: true,
            position,
            node_id: binding.node_id.clone(),
            request: StatementRequest::Rate {
                binding: binding.clone(),
            },
            effects: update_rate_from_binding(binding, model, market)?,
        });
    }
    for (position, op) in ops.iter().enumerate() {
        let (node_id, request, effects) = match op {
            OperationSpec::RateBinding { binding } => (
                &binding.node_id,
                StatementRequest::Rate {
                    binding: binding.clone(),
                },
                update_rate_from_binding(binding, model, market)?,
            ),
            OperationSpec::StmtForecastPercent { node_id, pct } => (
                node_id,
                StatementRequest::Percent { pct: *pct },
                apply_forecast_percent(model, node_id.as_str(), *pct)?,
            ),
            OperationSpec::StmtForecastAssign { node_id, value } => (
                node_id,
                StatementRequest::Assign { value: *value },
                apply_forecast_assign(model, node_id.as_str(), *value)?,
            ),
            _ => continue,
        };
        actions.push(StatementAction {
            configured: false,
            position,
            node_id: node_id.clone(),
            request,
            effects,
        });
    }

    Ok(actions)
}

impl StatementReport {
    /// External archives can carry internally consistent but substituted
    /// results. Reproduce the entire owner evaluation, including untouched
    /// observations, derived cells, checks, warnings and provenance. Elapsed
    /// time is host telemetry and never participates in financial identity.
    pub(crate) fn verify_evaluation(
        &self,
        model: &FinancialModelSpec,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<()> {
        use finstack_quant_core::canonical::content_hash;
        let mut delivered = self.result.clone();
        let mut evaluated = evaluate(model, market, as_of, &self.config)?;
        delivered.meta.eval_time_ms = None;
        evaluated.meta.eval_time_ms = None;
        if content_hash(&delivered)? != content_hash(&evaluated)? {
            return Err(Error::Validation(
                "Statement evaluation disagrees with the restored model, market or check suite"
                    .into(),
            ));
        }
        Ok(())
    }

    /// Reconcile each request and delivered input to the saved market and
    /// model without re-evaluating the model or inferring missing inputs.
    /// Return the recovered opening inputs for comparison with a replay request.
    pub(crate) fn verify_inputs(
        &self,
        spec: &ScenarioSpec,
        market: &MarketContext,
        model: &FinancialModelSpec,
    ) -> Result<FinancialModelSpec> {
        let invalid = || Error::Validation("Inconsistent statement input evidence".into());
        if self.actions.is_empty()
            || spec.operations.iter().any(|op| {
                matches!(
                    op,
                    OperationSpec::TimeRollForward {
                        apply_shocks: false,
                        ..
                    }
                )
            })
        {
            return Err(invalid());
        }
        validate_bindings(&self.config)?;
        // Restore prior values in reverse order. Each after value must be
        // present in the final model or the next action on that same cell.
        let mut opening = model.clone();
        for action in self.actions.iter().rev() {
            let values = opening
                .get_node_mut(action.node_id.as_str())
                .and_then(|node| node.values.as_mut())
                .ok_or_else(invalid)?;
            for effect in &action.effects {
                let cell = values.get_mut(&effect.period).ok_or_else(invalid)?;
                if *cell != effect.after {
                    return Err(invalid());
                }
                *cell = effect.before;
            }
        }
        opening.validate_semantics()?;
        let mut candidate = opening.clone();
        if apply_inputs(&spec.operations, &mut candidate, market, &self.config)? != self.actions {
            return Err(invalid());
        }
        Ok(opening)
    }
}
