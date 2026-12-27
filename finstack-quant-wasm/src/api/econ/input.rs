//! Shared input validation for typed econometric specifications and numeric buffers.

use crate::utils::input::{
    from_js_json, invalid_type, js_bool, js_f64, js_f64_seq, js_int, js_string_seq, js_uint,
};
use crate::utils::to_js_err;
use finstack_quant_core::Error;
use js_sys::{Array, ArrayBuffer, Int32Array};
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::*;

/// Reject stringified objects and positional arrays before serde decodes a spec or fit.
pub(super) fn object<T: DeserializeOwned>(value: &JsValue, label: &str) -> Result<T, JsValue> {
    if !value.is_object() || Array::is_array(value) || ArrayBuffer::is_view(value) {
        return Err(invalid_type(label, "expected a plain object"));
    }
    from_js_json(value, label)
}

/// Decode a wire result and lay it out with its Rust table export.
pub(super) fn table<T: DeserializeOwned>(
    fit: &JsValue,
    label: &str,
    export: fn(&T) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope>,
) -> Result<JsValue, JsValue> {
    let fit: T = object(fit, label)?;
    crate::utils::to_js_table_numeric(&export(&fit).map_err(to_js_err)?)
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

pub(super) fn nullable_numbers(value: &JsValue, label: &str) -> Result<Vec<Option<f64>>, JsValue> {
    // Missing data must be explicit. A hole or undefined entry is a caller error.
    check_size::<Option<f64>>(numeric_length(value, label)?, label)?;
    if let Some(cells) = value.dyn_ref::<Array>() {
        cells
            .iter()
            .enumerate()
            .map(|(i, cell)| {
                (!cell.is_null())
                    .then(|| js_f64(&cell, &format!("{label}[{i}]")))
                    .transpose()
            })
            .collect()
    } else {
        Ok(js_f64_seq(value, label)?.into_iter().map(Some).collect())
    }
}

pub(super) fn integers(value: &JsValue, label: &str) -> Result<Vec<i32>, JsValue> {
    if let Some(array) = value.dyn_ref::<Array>() {
        check_size::<i32>(array.length() as usize, label)?;
        array
            .iter()
            .enumerate()
            .map(|(i, item)| js_int(&item, &format!("{label}[{i}]")))
            .collect()
    } else if let Some(array) = value.dyn_ref::<Int32Array>() {
        check_size::<i32>(array.length() as usize, label)?;
        Ok(array.to_vec())
    } else {
        Err(invalid_type(
            label,
            "expected an integer array or Int32Array",
        ))
    }
}

pub(super) fn bool_vector(value: &JsValue, label: &str) -> Result<Vec<bool>, JsValue> {
    let values = value
        .dyn_ref::<Array>()
        .ok_or_else(|| invalid_type(label, "expected an array of boolean indicators"))?;
    check_size::<bool>(values.length() as usize, label)?;
    values
        .iter()
        .enumerate()
        .map(|(i, item)| js_bool(&item, &format!("{label}[{i}]")))
        .collect()
}

pub(super) fn usize_vector(value: &JsValue, label: &str) -> Result<Vec<usize>, JsValue> {
    let values = value
        .dyn_ref::<Array>()
        .ok_or_else(|| invalid_type(label, "expected an integer array"))?;
    check_size::<usize>(values.length() as usize, label)?;
    values
        .iter()
        .enumerate()
        .map(|(i, item)| js_uint(&item, &format!("{label}[{i}]")))
        .collect()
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
            check_size::<f64>(rows.length() as usize, label)?;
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
