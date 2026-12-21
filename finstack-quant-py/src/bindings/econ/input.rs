//! Mask-aware numeric inputs for econometric estimators.

use crate::bindings::dataframe_utils::{
    extract_2d_f64, extract_f64_vec, extract_real_f64, integer, is_bool_scalar, observation_iter,
    reject_active_mask,
};
use crate::bindings::json_bridge::{json_default, py_to_serde_with_default, serde_to_py};
use crate::bindings::matrix_input::flatten_rectangular_rows;
use crate::errors::{core_to_py, type_error, value_error};
use pyo3::prelude::*;
use pyo3::types::PyDict;

// json.dumps calls this for each array, including rows nested inside a
// specification. An active mask must never become an implicit JSON null.
#[pyfunction]
fn econ_default<'py>(py: Python<'py>, obj: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    check_mask(obj, "Econ input")?;
    json_default(py, obj)
}

pub(super) fn py_to_serde<T: serde::de::DeserializeOwned + Send>(
    py: Python<'_>,
    obj: &Bound<'_, PyAny>,
    label: &str,
) -> PyResult<T> {
    py_to_serde_with_default(py, obj, label, wrap_pyfunction!(econ_default, py)?)
}

// Keep schema-based fits on the same JSON and error paths as forecast().
pub(super) fn estimate<'py, S, F>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
    label: &str,
    fit: fn(&S) -> finstack_quant_core::Result<F>,
) -> PyResult<Bound<'py, PyAny>>
where
    S: serde::de::DeserializeOwned + Send,
    F: serde::Serialize + Send + Sync,
{
    let input: S = py_to_serde(py, spec, label)?;
    let result = py.detach(move || fit(&input)).map_err(core_to_py)?;
    serde_to_py(py, &result)
}

// Every result table converts the wire dict back to its Rust result and calls
// the Rust table export, so Python and WASM read the same columns.
pub(super) fn table<T: serde::de::DeserializeOwned + Send>(
    py: Python<'_>,
    fit: &Bound<'_, PyAny>,
    label: &str,
    export: fn(&T) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    let fit: T = py_to_serde(py, fit, label)?;
    let table = export(&fit).map_err(core_to_py)?;
    crate::bindings::core::table::PyArrowTable::from_envelope(&table)
}

// A MaskedArray is an ndarray subclass. Checking after dtype conversion or
// buffer extraction would let a masked observation's backing value into a fit.
fn check_mask(values: &Bound<'_, PyAny>, label: &str) -> PyResult<()> {
    reject_active_mask(values, label)
}

pub(super) fn vector(values: &Bound<'_, PyAny>, label: &str) -> PyResult<Vec<f64>> {
    check_mask(values, label)?;
    extract_f64_vec(values, label)
}

pub(super) fn model_rows(x: &Bound<'_, PyAny>, label: &str, columns: usize) -> PyResult<Vec<f64>> {
    let (values, _, width) = matrix(x, label)?;
    if width != columns {
        return Err(value_error(format!(
            "{label} needs one column per variable name"
        )));
    }
    Ok(values)
}

pub(super) fn matrix(values: &Bound<'_, PyAny>, label: &str) -> PyResult<(Vec<f64>, usize, usize)> {
    check_mask(values, label)?;
    if let Some(matrix) = extract_2d_f64(values, label)? {
        return Ok(matrix);
    }
    // Each row of a nested sequence can carry its own mask. Consume iterators
    // only once, preserving the shared rectangular shape validation.
    let rows = observation_iter(values, &format!("{label} must contain numeric rows"))?
        .map(|row| vector(&row?, label))
        .collect::<PyResult<_>>()?;
    flatten_rectangular_rows(rows, label)
}

pub(super) fn opt_vector(values: &Bound<'_, PyAny>, label: &str) -> PyResult<Vec<Option<f64>>> {
    check_mask(values, label)?;
    observation_iter(
        values,
        &format!("{label} must be a sequence of numbers or None"),
    )?
    .map(|item| {
        let item = item?;
        if item.is_none() {
            Ok(None)
        } else {
            extract_real_f64(&item, label).map(Some)
        }
    })
    .collect()
}

pub(super) fn bool_vector(values: &Bound<'_, PyAny>, label: &str) -> PyResult<Vec<bool>> {
    check_mask(values, label)?;
    observation_iter(values, &format!("{label} must be a sequence of booleans"))?
        .map(|item| {
            let item = item?;
            if !is_bool_scalar(&item) {
                return Err(type_error(format!("{label} must contain booleans")));
            }
            item.is_truthy()
        })
        .collect()
}

pub(super) fn i32_vector(values: &Bound<'_, PyAny>, label: &str) -> PyResult<Vec<i32>> {
    check_mask(values, label)?;
    observation_iter(values, &format!("{label} must be a sequence of integers"))?
        .map(|item| integer::<i32>(&item?))
        .collect()
}

pub(super) fn usize_vector(values: &Bound<'_, PyAny>, label: &str) -> PyResult<Vec<usize>> {
    check_mask(values, label)?;
    observation_iter(values, &format!("{label} must be a sequence of integers"))?
        .map(|item| integer::<usize>(&item?))
        .collect()
}
