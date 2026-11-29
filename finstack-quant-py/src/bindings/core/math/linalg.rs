//! Python bindings for `finstack_quant_core::math::linalg`.

use finstack_quant_core::math::linalg;
use pyo3::prelude::*;
use pyo3::types::{PyList, PyModule};

use crate::bindings::dataframe_utils::{
    NumericSequence, extract_2d_f64, extract_f64_vec, extract_numeric_sequence,
};
use crate::errors::{CholeskyError, cholesky_err, core_to_py, value_error};

/// Extract a matrix in logical row-major order regardless of NumPy strides.
pub(super) fn extract_matrix(matrix: &Bound<'_, PyAny>) -> PyResult<(Vec<f64>, usize, usize)> {
    if let Some(mat) = extract_2d_f64(matrix, "matrix")? {
        return Ok(mat);
    }
    let rows = match extract_numeric_sequence(matrix, "matrix")? {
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

/// Extract an n×n matrix from a NumPy array or a nested list.
fn square_matrix(matrix: &Bound<'_, PyAny>) -> PyResult<(Vec<f64>, usize)> {
    let (flat, rows, cols) = extract_matrix(matrix)?;
    if rows != cols {
        return Err(crate::errors::value_error(format!(
            "Matrix must be square, got {rows}x{cols}"
        )));
    }
    Ok((flat, rows))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.linalg", "cholesky_decomposition")]
#[pyfunction]
#[pyo3(text_signature = "(matrix)")]
fn cholesky_decomposition(py: Python<'_>, matrix: &Bound<'_, PyAny>) -> PyResult<Vec<Vec<f64>>> {
    let (flat, n) = square_matrix(matrix)?;
    let result = py
        .detach(|| linalg::cholesky_decomposition(&flat, n))
        .map_err(cholesky_err)?;
    linalg::unflatten_square(&result, n).map_err(cholesky_err)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.linalg", "cholesky_solve")]
#[pyfunction]
#[pyo3(text_signature = "(chol, b)")]
fn cholesky_solve(
    py: Python<'_>,
    chol: &Bound<'_, PyAny>,
    b: &Bound<'_, PyAny>,
) -> PyResult<Vec<f64>> {
    let (flat, _) = square_matrix(chol)?;
    let b = extract_f64_vec(b, "b")?;
    let mut x = vec![0.0; b.len()];
    py.detach(|| linalg::cholesky_solve(&flat, &b, &mut x))
        .map_err(core_to_py)?;
    Ok(x)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.linalg", "apply_lower_triangular")]
#[pyfunction]
#[pyo3(text_signature = "(l, z)")]
fn apply_lower_triangular(
    py: Python<'_>,
    l: &Bound<'_, PyAny>,
    z: &Bound<'_, PyAny>,
) -> PyResult<Vec<f64>> {
    let (flat, n) = square_matrix(l)?;
    let z = extract_f64_vec(z, "z")?;
    py.detach(|| linalg::apply_lower_triangular(&flat, n, &z))
        .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.linalg", "apply_lower_triangular_many")]
#[pyfunction]
fn apply_lower_triangular_many<'py>(
    py: Python<'py>,
    l: &Bound<'_, PyAny>,
    z: &Bound<'_, PyAny>,
) -> PyResult<Bound<'py, numpy::PyArray2<f64>>> {
    let (factor, n) = square_matrix(l)?;
    let (draws, rows, cols) = extract_matrix(z)?;
    if cols != n {
        return Err(crate::errors::value_error(format!(
            "each observation row must have {n} entries, got {cols}"
        )));
    }
    let transformed = py
        .detach(|| linalg::apply_lower_triangular_many(&factor, n, &draws))
        .map_err(core_to_py)?;
    let array = numpy::ndarray::Array2::from_shape_vec((rows, cols), transformed)
        .map_err(|error| crate::errors::value_error(error.to_string()))?;
    Ok(numpy::PyArray2::from_owned_array(py, array))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.linalg", "symmetric_eigen")]
#[pyfunction]
#[pyo3(text_signature = "(matrix)")]
fn symmetric_eigen(
    py: Python<'_>,
    matrix: &Bound<'_, PyAny>,
) -> PyResult<(Vec<f64>, Vec<Vec<f64>>)> {
    let (flat, n) = square_matrix(matrix)?;
    let (values, vectors) = py
        .detach(|| linalg::symmetric_eigen(&flat, n))
        .map_err(cholesky_err)?;
    let vectors = linalg::unflatten_square(&vectors, n).map_err(cholesky_err)?;
    Ok((values, vectors))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.linalg", "ledoit_wolf_shrinkage")]
#[pyfunction]
#[pyo3(text_signature = "(observations)")]
fn ledoit_wolf_shrinkage(
    py: Python<'_>,
    observations: &Bound<'_, PyAny>,
) -> PyResult<(Vec<Vec<f64>>, f64)> {
    let (flat, t, n) = extract_matrix(observations)?;
    let result = py
        .detach(|| linalg::ledoit_wolf_shrinkage(&flat, t, n))
        .map_err(core_to_py)?;
    let covariance = linalg::unflatten_square(&result.covariance, n).map_err(cholesky_err)?;
    Ok((covariance, result.shrinkage))
}

/// Build the `finstack_quant.core.math.linalg` submodule.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "linalg")?;
    m.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.core.math.linalg", "__module__"),
    )?;

    m.add_function(wrap_pyfunction!(apply_lower_triangular, &m)?)?;
    m.add_function(wrap_pyfunction!(apply_lower_triangular_many, &m)?)?;
    m.add_function(wrap_pyfunction!(cholesky_decomposition, &m)?)?;
    m.add_function(wrap_pyfunction!(cholesky_solve, &m)?)?;
    m.add_function(wrap_pyfunction!(ledoit_wolf_shrinkage, &m)?)?;
    m.add_function(wrap_pyfunction!(symmetric_eigen, &m)?)?;

    m.add("CholeskyError", py.get_type::<CholeskyError>())?;

    let all = PyList::new(
        py,
        [
            "CholeskyError",
            "apply_lower_triangular",
            "apply_lower_triangular_many",
            "cholesky_decomposition",
            "cholesky_solve",
            "ledoit_wolf_shrinkage",
            "symmetric_eigen",
        ],
    )?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;

    Ok(())
}
