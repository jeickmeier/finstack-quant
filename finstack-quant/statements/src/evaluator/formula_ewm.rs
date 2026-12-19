//! Exponentially-weighted moving statistics: `ewm_mean`, `ewm_std`, `ewm_var`.
//!
//! The weights decay once per canonical plan slot from the model start
//! through the target (`adjust=False`, `ignore_na=False` in pandas terms). A
//! slot without a value ages the weights and carries the previous estimate
//! without adding an observation.

use crate::error::Result;
use crate::evaluator::cell::UnavailableReason;
use crate::evaluator::context::EvaluationContext;
use crate::evaluator::formula::{eval_error, evaluate_formula, evaluate_value, require_args};
use crate::evaluator::formula_aggregates::{Series, prefix_slots};
use crate::evaluator::formula_timeseries::at;
use crate::evaluator::value::Value;
use finstack_quant_core::expr::{Expr, Function};
use finstack_quant_core::math::stats::EwmaMoments;

const MISSING: Value = Value::Unavailable(UnavailableReason::MissingInput);

/// Recursive moments over one float per slot, `NaN` for a gap. Returns the
/// Core [`EwmaMoments`] state, the sum of squared normalized weights and the
/// observation count; `Ok(None)` without an observation.
fn ewm_weighted_moments(
    values: &[f64],
    alpha: f64,
    where_: crate::evaluator::value::At<'_>,
) -> Result<Option<(EwmaMoments, f64, usize)>> {
    let mut state: Option<EwmaMoments> = None;
    let mut weight_sq = 1.0;
    let mut old_weight = 1.0;
    let mut count = 0;
    for &value in values {
        let Some(previous) = state else {
            if value.is_finite() {
                state = Some(
                    EwmaMoments::first(value)
                        .map_err(|cause| where_.error(format!("ewm failed ({cause})")))?,
                );
                count = 1;
            }
            continue;
        };
        old_weight *= 1.0 - alpha;
        if !value.is_finite() {
            continue;
        }
        let denom = old_weight + alpha;
        let retained = old_weight / denom;
        let added = alpha / denom;
        let next = previous
            .update_with_weights(value, retained, added)
            .map_err(|cause| where_.error(format!("ewm failed ({cause})")))?;
        state = Some(next);
        weight_sq = retained * retained * weight_sq + added * added;
        old_weight = 1.0;
        count += 1;
    }
    Ok(state.map(|s| (s, weight_sq, count)))
}

/// The decay parameter: a finite number in `(0, 1]`.
fn alpha(
    func: &str,
    expr: &Expr,
    context: &mut EvaluationContext,
    node_id: Option<&str>,
) -> Result<f64> {
    let alpha = evaluate_formula(expr, context, node_id)?;
    if !(alpha > 0.0 && alpha <= 1.0) {
        return Err(eval_error(
            node_id,
            format!("{func} alpha must be in (0, 1]"),
        ));
    }
    Ok(alpha)
}

/// The series in every plan slot from the model start through the target.
fn slot_series(
    expr: &Expr,
    context: &mut EvaluationContext,
    node_id: Option<&str>,
) -> Result<Series> {
    let slots = prefix_slots(context)?;
    Series::collect(expr, &slots, context, node_id)
}

pub(crate) fn eval_ewm_mean(
    args: &[Expr],
    context: &mut EvaluationContext,
    node_id: Option<&str>,
) -> Result<Value> {
    require_args("ewm_mean", args, 2, node_id)?;
    let alpha = alpha("ewm_mean", &args[1], context, node_id)?;
    let series = slot_series(&args[0], context, node_id)?;
    let here = at(context, node_id);
    match ewm_weighted_moments(&series.floats(), alpha, here)? {
        Some((state, _, _)) => series.lift(state.mean(), "ewm_mean()", here),
        None => Ok(MISSING),
    }
}

/// Evaluate `ewm_std` or `ewm_var`.
///
/// The optional third argument toggles the squared-weight correction
/// `1 / (1 − Σŵ²)` over the normalized weights (RiskMetrics TD4; pandas
/// `bias=False`). It is on by default; a Boolean, or exactly `0` or `1`,
/// selects it explicitly. The corrected statistic needs two observations.
pub(crate) fn eval_ewm_std_or_var(
    func: &Function,
    args: &[Expr],
    context: &mut EvaluationContext,
    node_id: Option<&str>,
) -> Result<Value> {
    if args.len() < 2 || args.len() > 3 {
        return Err(eval_error(
            node_id,
            format!("{func}() requires 2 or 3 arguments (series, alpha, [unbiased])"),
        ));
    }
    let alpha = alpha("ewm", &args[1], context, node_id)?;
    let corrected = match args.get(2) {
        None => true,
        Some(toggle) => {
            let invalid = || {
                eval_error(
                    node_id,
                    format!("{func}() unbiased toggle must be a Boolean, 0 or 1"),
                )
            };
            match evaluate_value(toggle, context, node_id)? {
                Value::Bool(flag) => flag,
                unavailable @ Value::Unavailable(_) => return Ok(unavailable),
                Value::Scalar(flag) | Value::Number(flag) => match flag {
                    0.0 => false,
                    1.0 => true,
                    _ => return Err(invalid()),
                },
                Value::Money(_) => return Err(invalid()),
            }
        }
    };
    let series = slot_series(&args[0], context, node_id)?;
    let here = at(context, node_id);
    let Some((state, weight_sq, observations)) =
        ewm_weighted_moments(&series.floats(), alpha, here)?
    else {
        return Ok(MISSING);
    };
    let std_val = if corrected {
        let denominator = 1.0 - weight_sq;
        if observations < 2 || denominator <= 0.0 {
            return Ok(MISSING);
        }
        state.std_dev() / denominator.sqrt()
    } else {
        state.std_dev()
    };
    match func {
        Function::EwmVar => Ok(Value::Scalar(here.finite(std_val * std_val, "ewm_var()")?)),
        Function::EwmStd => series.lift(std_val, "ewm_std()", here),
        other => Err(eval_error(
            node_id,
            format!(
                "Function {:?} is not an exponentially weighted std/var function",
                other
            ),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evaluator::value::At;

    #[test]
    fn gap_aged_ewm_matches_statements_contract_and_extreme_biased_std() {
        let dummy = At {
            node_id: Some("test"),
            period: finstack_quant_core::dates::PeriodId::quarter(2025, 1).expect("valid quarter"),
        };
        // [10, gap, 20] with span 3 (alpha = 0.5): carries 10, updates to 16 2/3.
        let (s1, _, _) = ewm_weighted_moments(&[10.0], 0.5, dummy).unwrap().unwrap();
        assert_eq!(s1.mean(), 10.0);
        let (s2, _, _) = ewm_weighted_moments(&[10.0, f64::NAN], 0.5, dummy)
            .unwrap()
            .unwrap();
        assert_eq!(s2.mean(), 10.0);
        let (s3, _, _) = ewm_weighted_moments(&[10.0, f64::NAN, 20.0], 0.5, dummy)
            .unwrap()
            .unwrap();
        assert!((s3.mean() - (50.0 / 3.0)).abs() < 1e-12);

        // Extreme biased volatility survives at +-1e200 and +-1e-200 without squaring.
        let (big, _, _) = ewm_weighted_moments(&[1e200, -1e200], 0.5, dummy)
            .unwrap()
            .unwrap();
        assert!((big.std_dev() / 1e200 - 1.0).abs() < 1e-12);
        let (tiny, _, _) = ewm_weighted_moments(&[1e-200, -1e-200], 0.5, dummy)
            .unwrap()
            .unwrap();
        assert!((tiny.std_dev() / 1e-200 - 1.0).abs() < 1e-12);
    }
}
