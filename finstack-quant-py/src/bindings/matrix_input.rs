//! Fast extraction helpers for dense model and portfolio matrices.
//!
//! Python lists retain the existing `Vec<Vec<f64>>` conversion path and its
//! canonical Rust validation. C-contiguous `float64` NumPy arrays are copied
//! directly from their backing buffer, avoiding per-element Python extraction.

use finstack_quant_core::math::linalg::flatten_square_matrix as core_flatten_square_matrix;
use numpy::{PyUntypedArray, PyUntypedArrayMethods};
use pyo3::prelude::*;

use crate::bindings::dataframe_utils::{
    NumericSequence, extract_2d_f64, extract_numeric_sequence, materialize_arrow_input,
    table_axis_labels,
};
use crate::errors::{core_to_py, value_error};

/// Extract a rectangular matrix in logical row-major order regardless of NumPy strides.
pub(crate) fn extract_rectangular_matrix(
    matrix: &Bound<'_, PyAny>,
    label: &str,
) -> PyResult<(Vec<f64>, usize, usize)> {
    if let Some(mat) = extract_2d_f64(matrix, label)? {
        return Ok(mat);
    }
    let rows = match extract_numeric_sequence(matrix, label)? {
        NumericSequence::Rows(rows) => rows,
        NumericSequence::Flat(values) if values.is_empty() => return Ok((values, 0, 0)),
        NumericSequence::Flat(_) => {
            return Err(value_error(
                "expected a rectangular nested list or 2-D array",
            ));
        }
    };
    flatten_rectangular_rows(rows, label)
}

/// Validate row widths before discarding the two-dimensional shape.
pub(crate) fn flatten_rectangular_rows(
    rows: Vec<Vec<f64>>,
    label: &str,
) -> PyResult<(Vec<f64>, usize, usize)> {
    let nrows = rows.len();
    let ncols = rows.first().map_or(0, Vec::len);
    if let Some((i, row)) = rows.iter().enumerate().find(|(_, row)| row.len() != ncols) {
        return Err(value_error(format!(
            "{label}: Row {i} has length {} but expected {ncols} (ragged matrix)",
            row.len()
        )));
    }
    Ok((rows.into_iter().flatten().collect(), nrows, ncols))
}

/// Extract an `n × n` matrix with inferred dimension from a NumPy array,
/// DataFrame, Arrow table, or nested list.
pub(crate) fn extract_square_matrix_inferred(
    matrix: &Bound<'_, PyAny>,
    label: &str,
) -> PyResult<(Vec<f64>, usize)> {
    let (flat, rows, cols) = extract_rectangular_matrix(matrix, label)?;
    if rows != cols {
        return Err(value_error(format!(
            "Matrix must be square, got {rows}x{cols}"
        )));
    }
    Ok((flat, rows))
}

/// Extract and flatten an `n x n` covariance-style matrix from a DataFrame,
/// Arrow table, NumPy array, flat list, or nested rows.
pub(crate) fn extract_square_matrix(
    py: Python<'_>,
    matrix: &Bound<'_, PyAny>,
    n: usize,
    label: &str,
) -> PyResult<Vec<f64>> {
    let flat = extract_flat_or_square_matrix(py, matrix, n, label)?;
    if n.checked_mul(n) != Some(flat.len()) {
        return Err(value_error(format!(
            "{label} must contain {n} x {n} values"
        )));
    }
    Ok(flat)
}

/// Extract the `n x n` matrix of `n` ordered row labels and `n` ordered column labels.
///
/// Values are read by position. A DataFrame or Arrow table that names an axis
/// must therefore name it in the given order: another order, such as the
/// alphabetical one of a pivot, would attach the values to the wrong labels.
pub(crate) fn extract_labeled_square_matrix(
    matrix: &Bound<'_, PyAny>,
    row_labels: &[String],
    column_labels: &[String],
    label: &str,
) -> PyResult<Vec<f64>> {
    // An Arrow stream can be read once, so both reads share one table.
    let matrix = &materialize_arrow_input(matrix)?;
    let flat = extract_square_matrix(matrix.py(), matrix, row_labels.len(), label)?;
    if let Some((rows, columns)) = table_axis_labels(matrix)? {
        let fix = "frame.loc[labels, labels] in pandas";
        check_axis_labels(rows, row_labels, &format!("{label} rows"), fix)?;
        check_axis_labels(columns, column_labels, &format!("{label} columns"), fix)?;
    }
    Ok(flat)
}

/// Refuse an axis named in another order than `expected`.
///
/// Default positions name nothing, unless they are the expected names themselves.
/// `fix` is the expression the error suggests for reordering the table.
pub(crate) fn check_axis_labels(
    found: Vec<String>,
    expected: &[String],
    axis: &str,
    fix: &str,
) -> PyResult<()> {
    let unnamed = found
        .iter()
        .enumerate()
        .all(|(i, name)| *name == i.to_string() || *name == format!("column_{i}"))
        && !found.iter().all(|name| expected.contains(name));
    if unnamed || found == expected {
        return Ok(());
    }
    Err(value_error(format!(
        "{axis} are labelled {found:?} but the order must be {expected:?}; reorder the table, \
         for example {fix}"
    )))
}

/// Extract a square matrix, leaving the flat input's declared size to its caller.
pub(crate) fn extract_flat_or_square_matrix(
    py: Python<'_>,
    matrix: &Bound<'_, PyAny>,
    n: usize,
    label: &str,
) -> PyResult<Vec<f64>> {
    let is_flat_array = matrix
        .cast::<PyUntypedArray>()
        .is_ok_and(|array| array.ndim() == 1);
    if !is_flat_array && let Some((flat, rows, cols)) = extract_2d_f64(matrix, label)? {
        if rows != n {
            return Err(value_error(format!(
                "{label} must have {n} rows, got {rows}"
            )));
        }
        if cols != n {
            return Err(value_error(format!(
                "{label} must have {n} columns, got {cols}"
            )));
        }
        return Ok(flat);
    }

    match extract_numeric_sequence(matrix, label)? {
        NumericSequence::Flat(flat) => Ok(flat),
        NumericSequence::Rows(rows) => {
            let label = label.to_owned();
            py.detach(move || core_flatten_square_matrix(rows, n, &label))
                .map_err(core_to_py)
        }
    }
}
