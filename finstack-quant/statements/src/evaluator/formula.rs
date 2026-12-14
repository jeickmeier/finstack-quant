//! Evaluate compiled formulas against an evaluation context.
//!
//! [`evaluate_value`] is the typed evaluator: checked scalar arithmetic,
//! exact money, Boolean controls and unavailable values (see
//! [`crate::evaluator::value`]). History kernels (`lag`, rolling windows,
//! cumulative and exponentially weighted statistics) still read the float
//! view of their operands through [`evaluate_formula`], where an unavailable
//! value is `NaN`.

use crate::error::{Error, Result};
use crate::evaluator::context::EvaluationContext;
use crate::evaluator::value::{self, At, Value};
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::expr::Expr;
use std::collections::BTreeSet;

fn annotate_error(err: Error, node_id: Option<&str>) -> Error {
    match (node_id, err) {
        (Some(id), Error::Eval(msg)) => {
            if msg.starts_with("[node ") {
                Error::Eval(msg)
            } else {
                Error::Eval(format!("[node {}] {}", id, msg))
            }
        }
        (_, other) => other,
    }
}

pub(crate) fn eval_error(node_id: Option<&str>, msg: impl Into<String>) -> Error {
    annotate_error(Error::eval(msg), node_id)
}

pub(crate) fn map_err_with_node<T, E>(
    res: std::result::Result<T, E>,
    node_id: Option<&str>,
) -> Result<T>
where
    E: Into<Error>,
{
    res.map_err(|err| annotate_error(err.into(), node_id))
}

/// Validate that a function has exactly the expected number of arguments.
#[inline]
pub(crate) fn require_args(
    func_name: &str,
    args: &[Expr],
    expected: usize,
    node_id: Option<&str>,
) -> Result<()> {
    if args.len() != expected {
        return Err(eval_error(
            node_id,
            format!(
                "{}() requires exactly {} argument{}",
                func_name,
                expected,
                if expected == 1 { "" } else { "s" }
            ),
        ));
    }
    Ok(())
}

/// Validate that a function has at least the minimum number of arguments.
#[inline]
pub(crate) fn require_min_args(
    func_name: &str,
    args: &[Expr],
    min: usize,
    node_id: Option<&str>,
) -> Result<()> {
    if args.len() < min {
        return Err(eval_error(
            node_id,
            format!(
                "{}() requires at least {} argument{}",
                func_name,
                min,
                if min == 1 { "" } else { "s" }
            ),
        ));
    }
    Ok(())
}

#[inline]
pub(crate) fn evaluate_non_negative_integer_arg(
    func_name: impl std::fmt::Display,
    expr: &Expr,
    context: &mut EvaluationContext,
    node_id: Option<&str>,
) -> Result<i32> {
    let value = evaluate_formula(expr, context, node_id)?;
    if !value.is_finite() {
        return Err(eval_error(
            node_id,
            format!("{func_name}() requires a finite integer argument"),
        ));
    }
    if value.fract() != 0.0 {
        return Err(eval_error(
            node_id,
            format!("{func_name}() requires an integer argument"),
        ));
    }
    if value < 0.0 || value > i32::MAX as f64 {
        return Err(eval_error(
            node_id,
            format!("{func_name}() argument must be a non-negative integer within i32 range"),
        ));
    }

    Ok(value as i32)
}

#[inline]
pub(crate) fn evaluate_integer_arg(
    func_name: &str,
    expr: &Expr,
    context: &mut EvaluationContext,
    node_id: Option<&str>,
) -> Result<i32> {
    let value = evaluate_formula(expr, context, node_id)?;
    if !value.is_finite() {
        return Err(eval_error(
            node_id,
            format!("{func_name}() requires a finite integer argument"),
        ));
    }
    if value.fract() != 0.0 {
        return Err(eval_error(
            node_id,
            format!("{func_name}() requires an integer argument"),
        ));
    }
    if value < i32::MIN as f64 || value > i32::MAX as f64 {
        return Err(eval_error(
            node_id,
            format!("{func_name}() argument value is out of i32 range"),
        ));
    }
    Ok(value as i32)
}

/// Build a period-specific evaluation context so an expression can be
/// re-evaluated historically with the correct current/historical split.
pub(crate) fn build_context_for_period(
    target_period: PeriodId,
    context: &EvaluationContext,
) -> EvaluationContext {
    // Share the full columnar history. The period_id on the new context
    // determines what is "current"; aggregate functions filter by ordering.
    let mut period_context = EvaluationContext::new_with_history(
        target_period,
        std::sync::Arc::clone(&context.history),
        std::sync::Arc::clone(&context.historical_capital_structure_cashflows),
    );
    period_context.capital_structure_cashflows = if target_period == context.period_id {
        context.capital_structure_cashflows.clone()
    } else {
        context
            .historical_capital_structure_cashflows
            .get(&target_period)
            .cloned()
    };

    if target_period == context.period_id {
        // Same period: the column layout is identical (both share the same
        // `node_to_column` via `Arc`), so copy the evaluated column vector
        // directly. This avoids round-tripping every node through a
        // `String`-keyed `IndexMap` (one heap allocation per node) and
        // re-hashing each name via `set_value`. The temporary context is only
        // used to re-evaluate an expression and read back a single value, so
        // skipping `set_value`'s warning bookkeeping is intentional.
        period_context.current_values = context.current_values.clone();
        period_context.current_cells = context.current_cells.clone();
    } else if let Some(row) = context.history.row(&target_period) {
        period_context.current_values = row.to_vec();
        if let Some(cells) = context.history.cell_row(&target_period) {
            period_context.current_cells = cells.to_vec();
        }
    }

    period_context
}

/// Visible statement and capital-structure dates for historical expressions.
/// Standalone contexts may contain cashflow snapshots without statement rows.
pub(super) fn expression_periods(context: &EvaluationContext) -> BTreeSet<PeriodId> {
    context
        .history
        .keys()
        .chain(context.historical_capital_structure_cashflows.keys())
        .filter(|period| **period < context.period_id)
        .copied()
        .chain(std::iter::once(context.period_id))
        .collect()
}

/// Evaluate a compiled expression to its float view.
///
/// The float view is the typed result of the formula with an unavailable
/// value as `NaN`, a Boolean as `1.0` or `0.0` and money as its nearest
/// float. History kernels and callers that have not moved to typed values
/// read it; the evaluator itself publishes typed cells.
///
/// # Arguments
///
/// * `expr` - Compiled DSL expression to evaluate for the context's current
///   model period.
/// * `context` - Mutable evaluation context providing current, historical, and
///   capital-structure values; diagnostics may be recorded while evaluating.
/// * `node_id` - Optional owning statement-node identifier included in
///   diagnostics; `None` is appropriate for standalone expressions.
///
/// # Errors
///
/// Returns an evaluation error naming the node and period when an expression
/// needs an unknown node or capital-structure value, a function receives
/// invalid arguments, a control is not Boolean, units or currencies are
/// mixed, a value is outside a function's domain, a division or remainder is
/// by zero, or a result overflows.
pub fn evaluate_formula(
    expr: &Expr,
    context: &mut EvaluationContext,
    node_id: Option<&str>,
) -> Result<f64> {
    evaluate_value(expr, context, node_id).map(Value::float)
}

/// Evaluate a compiled expression to a typed value.
///
/// `if`, `and` and `or` evaluate only the operands they need. `and` and
/// `or` use strong three-valued logic: a false operand decides `and` and a
/// true operand decides `or` even when the other is unavailable; otherwise an
/// unavailable operand makes the result unavailable. An unavailable `if`
/// condition makes the result unavailable.
pub(crate) fn evaluate_value(
    expr: &Expr,
    context: &mut EvaluationContext,
    node_id: Option<&str>,
) -> Result<Value> {
    use finstack_quant_core::expr::{BinOp, ExprNode, UnaryOp};

    let at = At {
        node_id,
        period: context.period_id,
    };
    match &expr.node {
        ExprNode::Literal(val) => Ok(Value::Scalar(*val)),
        ExprNode::MoneyLiteral(money) => Ok(Value::Money(*money)),
        ExprNode::CsRef {
            component,
            instrument_or_total,
        } => map_err_with_node(context.get_cs(component, instrument_or_total), node_id),
        ExprNode::Column(name) => map_err_with_node(context.get_operand(name), node_id),
        ExprNode::Call(func, args) => {
            crate::evaluator::formula_dispatch::evaluate_function(func, args, context, node_id)
        }
        ExprNode::BinOp { op, left, right } => match op {
            BinOp::And | BinOp::Or => {
                let what = if *op == BinOp::And { "and" } else { "or" };
                // `and` is decided by a false operand, `or` by a true one.
                let deciding = *op == BinOp::Or;
                let left_val = evaluate_value(left, context, node_id)?;
                let left_flag = value::control(left_val, what, at)?;
                if left_flag == Some(deciding) {
                    return Ok(Value::Bool(deciding));
                }
                // The right operand is needed. With an unavailable left it
                // can still decide the result; otherwise the result is
                // unavailable.
                let right_val = evaluate_value(right, context, node_id)?;
                Ok(match (left_flag, value::control(right_val, what, at)?) {
                    (_, Some(flag)) if flag == deciding => Value::Bool(deciding),
                    (Some(_), Some(flag)) => Value::Bool(flag),
                    (None, _) => left_val,
                    (Some(_), None) => right_val,
                })
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let left_val = evaluate_value(left, context, node_id)?;
                let right_val = evaluate_value(right, context, node_id)?;
                value::compare(*op, left_val, right_val, at)
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod => {
                let left_val = evaluate_value(left, context, node_id)?;
                let right_val = evaluate_value(right, context, node_id)?;
                value::arithmetic(*op, left_val, right_val, at)
            }
        },
        ExprNode::UnaryOp { op, operand } => {
            let val = evaluate_value(operand, context, node_id)?;
            match op {
                UnaryOp::Neg => value::negate(val, at),
                UnaryOp::Not => Ok(match value::control(val, "not", at)? {
                    Some(flag) => Value::Bool(!flag),
                    None => val,
                }),
            }
        }
        ExprNode::IfThenElse {
            condition,
            then_expr,
            else_expr,
        } => {
            let cond_val = evaluate_value(condition, context, node_id)?;
            match value::control(cond_val, "if condition", at)? {
                Some(true) => evaluate_value(then_expr, context, node_id),
                Some(false) => evaluate_value(else_expr, context, node_id),
                None => Ok(cond_val),
            }
        }
    }
}

/// Float view of one function call, for the kernel tests below.
#[cfg(test)]
fn evaluate_function(
    func: &finstack_quant_core::expr::Function,
    args: &[Expr],
    context: &mut EvaluationContext,
    node_id: Option<&str>,
) -> Result<f64> {
    crate::evaluator::formula_dispatch::evaluate_function(func, args, context, node_id)
        .map(Value::float)
}

#[cfg(test)]
#[path = "tests/formula.rs"]
mod tests;
