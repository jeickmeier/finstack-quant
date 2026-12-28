//! Statement phase: forecast adjustments and rate bindings applied after the
//! market is committed.

use crate::adapters::curves::map_curve_lookup_err;
use crate::adapters::statements::{
    apply_forecast_assign, apply_forecast_percent, has_forecast_targets, update_rate_from_binding,
};
use crate::context::ExecutionContext;
use crate::error::{Error, Result};
use crate::spec::{OperationSpec, RateBindingSpec, ScenarioSpec};
use crate::warning::Warning;
use finstack_quant_core::dates::HolidayCalendar;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_statements::types::{FinancialModelSpec, NodeId};

/// Fail before any mutation when a statement operation or rate binding has no
/// model, names a model node or curve that does not exist, or a forecast shock
/// has nothing to change.
///
/// Statement and rate-binding operations run after the market is committed,
/// so these lookups are checked up front: a forecast shock or binding on a
/// missing node is [`Error::NodeNotFound`](crate::error::Error::NodeNotFound),
/// and a binding to a curve in neither the discount nor the forward
/// collection is [`Error::MarketDataNotFound`](crate::error::Error::MarketDataNotFound).
/// A forecast shock on a node with no explicit forecast value and no forecast
/// spec is a validation error. Scenario operations never add curves or remove
/// forecast periods, so the opening market and model decide.
pub(super) fn check_statement_targets(spec: &ScenarioSpec, ctx: &ExecutionContext) -> Result<()> {
    let mut bindings = Vec::new();
    for op in &spec.operations {
        match op {
            OperationSpec::RateBinding { binding } => {
                if ctx.model.is_none() {
                    return Err(Error::MissingStatementModel {
                        operation: "statement operation or rate binding".to_string(),
                    });
                }
                if let Some(model) = ctx.model.as_deref()
                    && model.get_node(binding.node_id.as_str()).is_none()
                {
                    return Err(Error::NodeNotFound {
                        node_id: binding.node_id.as_str().to_string(),
                    });
                }
                bindings.push(binding);
            }
            OperationSpec::StmtForecastPercent { node_id, .. }
            | OperationSpec::StmtForecastAssign { node_id, .. } => {
                let Some(model) = ctx.model.as_deref() else {
                    return Err(Error::MissingStatementModel {
                        operation: "statement operation or rate binding".to_string(),
                    });
                };
                if !has_forecast_targets(model, node_id.as_str())? {
                    return Err(Error::Validation(format!(
                        "Statement node '{node_id}' has no forecast period to shock: it holds no \
                         explicit forecast value and has no forecast spec"
                    )));
                }
            }
            _ => {}
        }
    }
    for binding in bindings {
        let curve_id = binding.curve_id.as_str();
        if let (Err(disc_err), Err(fwd_err)) = (
            ctx.market.get_discount(curve_id),
            ctx.market.get_forward(curve_id),
        ) {
            let mapped = map_curve_lookup_err(curve_id, disc_err);
            if matches!(mapped, Error::Core(_)) {
                return Err(mapped);
            }
            return Err(map_curve_lookup_err(curve_id, fwd_err));
        }
    }
    Ok(())
}

/// Apply the statement operations among `ops` in order and return how many
/// changed the model.
///
/// A calculation failure leaves its node unchanged and is recorded as a warning.
pub(super) fn apply_statement_operations(
    ops: &[OperationSpec],
    ctx: &mut ExecutionContext,
    warnings: &mut Vec<Warning>,
) -> Result<usize> {
    if !ops.iter().any(OperationSpec::is_statement) {
        return Ok(0);
    }
    let _span = tracing::info_span!("phase_2_statements").entered();
    let model = ctx
        .model
        .as_deref_mut()
        .ok_or_else(|| Error::MissingStatementModel {
            operation: "statement operation or rate binding".to_string(),
        })?;
    let mut applied = 0;
    for op in ops {
        let changed = match op {
            OperationSpec::RateBinding { binding } => {
                apply_rate_binding(binding, model, ctx.market, ctx.calendar, warnings)
            }
            OperationSpec::StmtForecastPercent { node_id, pct } => forecast_changed(
                apply_forecast_percent(model, node_id.as_str(), *pct, ctx.market, ctx.as_of),
                node_id,
                "forecast_percent",
                warnings,
            ),
            OperationSpec::StmtForecastAssign { node_id, value } => forecast_changed(
                apply_forecast_assign(model, node_id.as_str(), *value),
                node_id,
                "forecast_assign",
                warnings,
            ),
            _ => false,
        };
        applied += usize::from(changed);
    }
    Ok(applied)
}

/// Apply one rate binding, recording a warning instead of a hard error.
///
/// Returns `true` when the binding assigned at least one forecast value, and
/// `false` when it had no forecast period to assign or failed.
fn apply_rate_binding(
    binding: &RateBindingSpec,
    model: &mut FinancialModelSpec,
    market: &mut MarketContext,
    calendar: Option<&dyn HolidayCalendar>,
    warnings: &mut Vec<Warning>,
) -> bool {
    match update_rate_from_binding(binding, model, market, calendar) {
        Ok(0) => {
            warnings.push(Warning::RateBindingNoForecastValues {
                node_id: binding.node_id.as_str().to_string(),
                curve_id: binding.curve_id.as_str().to_string(),
            });
            false
        }
        Ok(_) => true,
        Err(e) => {
            warnings.push(Warning::RateBindingFailed {
                node_id: binding.node_id.as_str().to_string(),
                curve_id: binding.curve_id.as_str().to_string(),
                reason: e.to_string(),
            });
            false
        }
    }
}

/// Whether a forecast shock rewrote any period; a failure is recorded as a warning.
fn forecast_changed(
    result: Result<usize>,
    node_id: &NodeId,
    op: &str,
    warnings: &mut Vec<Warning>,
) -> bool {
    match result {
        Ok(periods) => periods > 0,
        Err(e) => {
            warnings.push(Warning::StatementOpFailed {
                node_id: node_id.as_str().to_string(),
                op: op.to_string(),
                reason: e.to_string(),
            });
            false
        }
    }
}
