//! Shared input validation for typed econometric specifications and numeric buffers.

use crate::utils::input::{from_js_json, invalid_type, js_f64_seq, js_string_seq};
use crate::utils::to_js_err;
use finstack_quant_core::Error;
use js_sys::{Array, ArrayBuffer};
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::*;

/// Reject stringified objects and positional arrays before serde decodes a spec or fit.
pub(super) fn object<T: DeserializeOwned>(value: &JsValue, label: &str) -> Result<T, JsValue> {
    if !value.is_object() || Array::is_array(value) || ArrayBuffer::is_view(value) {
        return Err(invalid_type(label, "expected a plain object"));
    }
    from_js_json(value, label)
}

pub(super) fn specification<T: DeserializeOwned>(value: &JsValue) -> Result<T, JsValue> {
    object(value, "spec")
}

/// Limit the host copy before a sparse JavaScript array can force a large
/// typed-array allocation. The model separately bounds its own workspace.
pub(super) fn check_size<T>(count: usize, label: &str) -> Result<(), JsValue> {
    if count > finstack_quant_core::math::MAX_WORKSPACE_BYTES / size_of::<T>() {
        return Err(to_js_err(Error::Validation(format!(
            "{label} exceeds the numeric buffer size limit"
        ))));
    }
    Ok(())
}

pub(super) fn numeric_length(value: &JsValue, label: &str) -> Result<usize, JsValue> {
    if let Some(array) = value.dyn_ref::<Array>() {
        Ok(array.length() as usize)
    } else if let Some(array) = value.dyn_ref::<js_sys::Float64Array>() {
        Ok(array.length() as usize)
    } else {
        Err(invalid_type(
            label,
            "expected a number array or Float64Array",
        ))
    }
}

pub(super) fn numbers(value: &JsValue, label: &str) -> Result<Vec<f64>, JsValue> {
    check_size::<f64>(numeric_length(value, label)?, label)?;
    js_f64_seq(value, label)
}

/// Require exactly one row when a model has only an intercept.
pub(super) fn prediction_inputs(
    x: &JsValue,
    names: &JsValue,
) -> Result<(Vec<f64>, Vec<String>), JsValue> {
    let labels = names
        .dyn_ref::<Array>()
        .ok_or_else(|| invalid_type("names", "expected an array of predictor names"))?;
    check_size::<String>(labels.length() as usize, "names")?;
    let names = js_string_seq(names, "names")?;
    let x = matrix(x, "x", names.len(), names.is_empty().then_some(1))?;
    Ok((x, names))
}

/// Check nested row boundaries before flattening. The estimator checks the
/// total length of a flat buffer against its declared predictor names.
pub(super) fn matrix(
    value: &JsValue,
    label: &str,
    width: usize,
    height: Option<usize>,
) -> Result<Vec<f64>, JsValue> {
    if let Some(rows) = value.dyn_ref::<Array>() {
        let first = rows.get(0);
        if Array::is_array(&first) || ArrayBuffer::is_view(&first) {
            if let Some(n) = height
                && n != rows.length() as usize
            {
                return Err(to_js_err(Error::Validation(format!(
                    "{label} requires {n} rows, found {}",
                    rows.length()
                ))));
            }
            let count = (rows.length() as usize).saturating_mul(width);
            check_size::<f64>(count, label)?;
            let mut flat = Vec::new();
            for (i, row) in rows.iter().enumerate() {
                let row = numbers(&row, &format!("{label}[{i}]"))?;
                if row.len() != width {
                    return Err(to_js_err(Error::Validation(format!(
                        "{label}[{i}] must have {width} columns, found {}",
                        row.len()
                    ))));
                }
                flat.extend(row);
            }
            return Ok(flat);
        }
    }
    numbers(value, label)
}
