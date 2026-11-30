//! Fast extraction helpers for dense model and portfolio matrices.
//!
//! Python lists retain the existing `Vec<Vec<f64>>` conversion path and its
//! canonical Rust validation. C-contiguous `float64` NumPy arrays are copied
//! directly from their backing buffer, avoiding per-element Python extraction.

use finstack_quant_core::math::linalg::flatten_square_matrix as core_flatten_square_matrix;
use finstack_quant_factor::risk::flatten_position_pnls as core_flatten_position_pnls;
use numpy::{PyReadonlyArray2, PyUntypedArray, PyUntypedArrayMethods};
use pyo3::prelude::*;

use crate::bindings::dataframe_utils::{
    NumericSequence, extract_2d_f64, extract_numeric_rows, extract_numeric_sequence,
};
use crate::errors::{core_to_py, value_error};

/// Storage order of an extracted position-by-scenario P&L matrix.
enum PositionPnlOrder {
    /// Already transposed into the scenario-major engine layout.
    ScenarioMajor,
    /// Position-major row order copied directly from a NumPy array.
    PositionMajor,
}

/// Owned position P&L matrix ready to cross a GIL-release boundary.
pub(crate) struct PositionPnlMatrix {
    data: Vec<f64>,
    n_scenarios: usize,
    order: PositionPnlOrder,
}

impl PositionPnlMatrix {
    /// Number of scenarios represented by each position row.
    pub(crate) fn n_scenarios(&self) -> usize {
        self.n_scenarios
    }

    /// Convert into the scenario-major layout expected by the Rust engine.
    ///
    /// NumPy inputs defer this O(`n_positions * n_scenarios`) transpose until
    /// after the caller releases the GIL.
    pub(crate) fn into_scenario_major(self, n_positions: usize) -> Vec<f64> {
        match self.order {
            PositionPnlOrder::ScenarioMajor => self.data,
            PositionPnlOrder::PositionMajor if n_positions <= 1 || self.n_scenarios <= 1 => {
                self.data
            }
            PositionPnlOrder::PositionMajor => {
                transpose_row_major(&self.data, n_positions, self.n_scenarios)
            }
        }
    }
}

/// Transpose a flat row-major `rows × cols` buffer into `cols × rows`.
///
/// `data.len()` is `rows * cols` by construction (the NumPy array's shape).
fn transpose_row_major(data: &[f64], rows: usize, cols: usize) -> Vec<f64> {
    let mut out = Vec::with_capacity(data.len());
    for c in 0..cols {
        for r in 0..rows {
            out.push(data[r * cols + c]);
        }
    }
    out
}

/// Copy a NumPy matrix into logical C/row-major order.
pub(crate) fn numpy_row_major(array: &PyReadonlyArray2<'_, f64>) -> Vec<f64> {
    if array.is_c_contiguous()
        && let Ok(slice) = array.as_slice()
    {
        return slice.to_vec();
    }
    array.as_array().iter().copied().collect()
}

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
    let nrows = rows.len();
    let ncols = rows.first().map_or(0, Vec::len);
    if let Some((i, row)) = rows.iter().enumerate().find(|(_, row)| row.len() != ncols) {
        return Err(value_error(format!(
            "Row {i} has length {} but expected {ncols} (ragged matrix)",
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

/// Extract position-major P&Ls from lists or a two-dimensional NumPy array.
pub(crate) fn extract_position_pnls(
    py: Python<'_>,
    position_pnls: &Bound<'_, PyAny>,
    n_positions: usize,
) -> PyResult<PositionPnlMatrix> {
    if let Some((data, rows, cols)) = extract_2d_f64(position_pnls, "position_pnls")? {
        if rows != n_positions {
            return Err(value_error(format!(
                "position_pnls must have {n_positions} rows, got {rows}"
            )));
        }
        return Ok(PositionPnlMatrix {
            data,
            n_scenarios: if n_positions == 0 { 0 } else { cols },
            order: PositionPnlOrder::PositionMajor,
        });
    }

    let nested = extract_numeric_rows(position_pnls, "position_pnls")?;
    let (data, n_scenarios) = py
        .detach(move || core_flatten_position_pnls(&nested, n_positions))
        .map_err(crate::errors::core_to_py)?;
    Ok(PositionPnlMatrix {
        data,
        n_scenarios,
        order: PositionPnlOrder::ScenarioMajor,
    })
}

impl PositionPnlMatrix {
    /// Wrap a buffer that is already in the scenario-major engine layout
    /// (`n_scenarios` rows of `n_positions` P&Ls, row-major).
    pub(crate) fn from_scenario_major(data: Vec<f64>, n_scenarios: usize) -> Self {
        Self {
            data,
            n_scenarios,
            order: PositionPnlOrder::ScenarioMajor,
        }
    }
}
