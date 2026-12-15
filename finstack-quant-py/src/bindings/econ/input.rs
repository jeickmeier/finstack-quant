//! Mask-aware numeric inputs for econometric estimators.

use crate::bindings::dataframe_utils::{extract_2d_f64, extract_f64_vec, observation_iter};
use crate::bindings::matrix_input::flatten_rectangular_rows;
use crate::errors::value_error;
use numpy::PyUntypedArray;
use pyo3::prelude::*;

// A MaskedArray is an ndarray subclass. Checking after dtype conversion or
// buffer extraction would let a masked observation's backing value into a fit.
pub(super) fn check_mask(values: &Bound<'_, PyAny>, label: &str) -> PyResult<()> {
    if values.is_instance_of::<PyUntypedArray>()
        && let Some(mask) = values.getattr_opt("mask")?
        && mask.call_method0("any")?.is_truthy()?
    {
        return Err(value_error(format!(
            "{label} contains masked observations. Resolve missing values explicitly."
        )));
    }
    Ok(())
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
