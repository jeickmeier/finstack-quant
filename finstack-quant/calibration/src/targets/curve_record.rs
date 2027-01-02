//! Construction evidence shared by discount, projection and hazard targets.

use crate::CalibrationReport;
use finstack_quant_core::market_data::context::{CurveStorage, MarketContext};
use finstack_quant_core::market_data::term_structures::CalibrationOutcome;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, Result};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

const PRODUCER: &str = concat!("finstack-quant-calibration/", env!("CARGO_PKG_VERSION"));

/// JavaScript has one number type. A serialized integral float can lose its
/// decimal suffix on the host. Permit that change only inside the exact
/// integer range, while preserving every key and array position.
pub(crate) fn same_payload(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Object(lhs), Value::Object(rhs)) => {
            lhs.len() == rhs.len()
                && lhs
                    .iter()
                    .all(|(k, v)| rhs.get(k).is_some_and(|other| same_payload(v, other)))
        }
        (Value::Array(lhs), Value::Array(rhs)) => {
            lhs.len() == rhs.len() && lhs.iter().zip(rhs).all(|(x, y)| same_payload(x, y))
        }
        (Value::Number(x), Value::Number(y)) if x.is_f64() != y.is_f64() => {
            x.as_f64().is_some_and(|value| {
                value.abs() <= 9_007_199_254_740_991.0 && Some(value) == y.as_f64()
            })
        }
        _ => a == b,
    }
}

pub(crate) fn require_complete(
    payload: &Value,
    decoded: &impl Serialize,
    field: &str,
) -> Result<()> {
    let expected = serde_json::to_value(decoded)
        .map_err(|e| Error::Validation(format!("invalid recorded {field}: {e}")))?;
    if !same_payload(payload, &expected) {
        return Err(Error::Validation(format!(
            "incomplete or noncanonical recorded {field}"
        )));
    }
    Ok(())
}

/// Only evaluator state belongs in the record. Recipe references would embed
/// entire dependency graphs. FX conversion policy is stamped after the solve.
pub(crate) fn evaluator(curve: &impl Serialize) -> Result<Value> {
    let mut state = serde_json::to_value(curve)
        .map_err(|e| Error::Validation(format!("cannot serialize calibration evaluator: {e}")))?;
    let fields = state
        .as_object_mut()
        .ok_or_else(|| Error::Validation("curve evaluator must be an object".into()))?;
    fields.remove("rate_calibration");
    fields.remove("hazard_calibration");
    fields.remove("fx_policy");
    Ok(state)
}

pub(crate) fn discount(context: &MarketContext, id: &CurveId) -> Result<Value> {
    match context.curve(id) {
        Some(CurveStorage::Parametric(curve)) => evaluator(curve.as_ref()),
        _ => evaluator(context.get_discount(id)?.as_ref()),
    }
}

/// Recover the native discount evaluator from a stored fit. Analytic curves
/// carry a model and nodal curves carry knot points. Both wire types reject
/// unexpected fields. Check the complete canonical state after rebuilding.
pub(crate) fn discount_market(record: &CalibrationOutcome, id: &CurveId) -> Result<MarketContext> {
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ParametricCurve};
    let invalid = || Error::Validation(format!("invalid recorded discount evaluator '{id}'"));
    let value = record.dependencies.get(id.as_str()).ok_or_else(invalid)?;
    let market = if value.get("model").is_some() {
        let curve =
            serde_json::from_value::<ParametricCurve>(value.clone()).map_err(|_| invalid())?;
        MarketContext::new().insert(curve)?
    } else {
        let curve =
            serde_json::from_value::<DiscountCurve>(value.clone()).map_err(|_| invalid())?;
        MarketContext::new().insert(curve)?
    };
    if !same_payload(value, &discount(&market, id)?) {
        return Err(invalid());
    }
    Ok(market)
}

pub(crate) fn outcome(
    curve: &impl Serialize,
    dependency: Option<(&CurveId, Value)>,
    report: &CalibrationReport,
) -> Result<CalibrationOutcome> {
    let mut dependencies = BTreeMap::new();
    if let Some((id, state)) = dependency {
        dependencies.insert(id.to_string(), state);
    }
    Ok(CalibrationOutcome {
        producer: PRODUCER.into(),
        output: evaluator(curve)?,
        dependencies,
        residuals_per_unit: report.residuals.clone(),
        accepted: report.success,
    })
}

/// Check exact original evaluator and dependency identity separately from
/// tolerance-based numerical acceptance of a fresh solve.
pub(crate) fn verify(
    curve: &impl Serialize,
    recorded: &CalibrationOutcome,
    dependencies: &BTreeMap<String, Value>,
    tolerance: f64,
    family: &str,
) -> Result<()> {
    verify_fit(curve, recorded, tolerance, family)?;
    verify_dependencies(recorded, dependencies, family)
}

/// Bind the dependencies of an intrinsically checked fit to an external market.
pub(crate) fn verify_dependencies(
    recorded: &CalibrationOutcome,
    dependencies: &BTreeMap<String, Value>,
    family: &str,
) -> Result<()> {
    if recorded.dependencies.len() != dependencies.len()
        || dependencies.iter().any(|(id, state)| {
            recorded
                .dependencies
                .get(id)
                .is_none_or(|value| !same_payload(value, state))
        })
    {
        return Err(mismatched_fit(family));
    }
    Ok(())
}

/// Validate intrinsic acceptance even for a report that retains only the
/// closing market. A captured source must additionally use [`verify`] to
/// compare dependencies with their independently retained evaluators.
pub(crate) fn verify_fit(
    curve: &impl Serialize,
    recorded: &CalibrationOutcome,
    tolerance: f64,
    family: &str,
) -> Result<()> {
    if !recorded.accepted
        || recorded.producer != PRODUCER
        || !same_payload(&recorded.output, &evaluator(curve)?)
        || recorded
            .residuals_per_unit
            .values()
            .any(|x| !x.is_finite() || x.abs() > tolerance)
    {
        return Err(mismatched_fit(family));
    }
    Ok(())
}

fn mismatched_fit(family: &str) -> Error {
    Error::Validation(format!(
        "zero-shock {family} replay differs from the original evaluator, dependencies or accepted fit"
    ))
}
