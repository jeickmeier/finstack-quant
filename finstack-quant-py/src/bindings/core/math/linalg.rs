//! Python bindings for `finstack_quant_core::math::linalg`.

use finstack_quant_core::math::linalg;
use pyo3::prelude::*;
use pyo3::types::{PyList, PyModule};

use crate::bindings::dataframe_utils::{
    NumericSequence, extract_2d_f64, extract_f64_vec, extract_numeric_sequence,
};
use crate::errors::{core_to_py, value_error};

pyo3::create_exception!(
    finstack_quant.core.math.linalg,
    CholeskyError,
    crate::errors::FinstackError,
    "Cholesky/eigen input validation failure (inherits FinstackError, ValueError); non-SPD/singular failures raise RuntimeError."
);

/// Map a core Cholesky/eigen error to ``CholeskyError`` for input validation
/// failures, or the standard kinded Python exception (``RuntimeError`` for
/// non-positive-definite / singular computation failures) otherwise.
fn cholesky_err(e: finstack_quant_core::math::linalg::CholeskyError) -> PyErr {
    match e.kind() {
        finstack_quant_core::ErrorKind::Validation => CholeskyError::new_err(e.to_string()),
        kind => crate::errors::kind_to_py(kind, e.to_string()),
    }
}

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

/// Compute the Cholesky decomposition L of a symmetric positive-definite matrix
/// such that A = L L^T.
///
/// Accepts a square matrix as a ``numpy.ndarray`` (``float64``) or
/// ``list[list[float]]`` and returns the lower-triangular factor in the same
/// shape. Rust normalizes the matrix before factorization and restores the
/// factor's units afterwards. Numerical singularity is measured relative to
/// the square root of the largest input diagonal magnitude: uniformly scaling
/// A by a positive constant scales L by its square root.
///
/// # Arguments
///
/// * `matrix` - Finite symmetric positive-definite square matrix in logical row and column order; NumPy strides do not change that ordering.
///
/// # Returns
///
/// Lower-triangular factor L as a nested list, satisfying A = L L^T in the
/// original variable order, with the factor's scale restored.
///
/// # Errors
///
/// Raises ``CholeskyError`` (a ``ValueError`` subclass) when the matrix is not
/// symmetric, has mismatched dimensions, or contains non-finite entries.
/// Raises ``RuntimeError`` when a symmetric matrix is not positive-definite or
/// is numerically singular. Raises ``ValueError`` when the input cannot be read
/// as a square matrix, and ``TypeError`` for non-numeric or ``bool`` entries.
#[pyfunction]
#[pyo3(text_signature = "(matrix)")]
fn cholesky_decomposition(py: Python<'_>, matrix: &Bound<'_, PyAny>) -> PyResult<Vec<Vec<f64>>> {
    let (flat, n) = square_matrix(matrix)?;
    let result = py
        .detach(|| linalg::cholesky_decomposition(&flat, n))
        .map_err(cholesky_err)?;
    linalg::unflatten_square(&result, n).map_err(cholesky_err)
}

/// Solve a symmetric positive-definite linear system A x = b given the Cholesky
/// factor L of A (where A = L L^T).
///
/// Returns x as ``list[float]``. The unused upper triangle of L is ignored.
/// The singularity threshold is relative to the largest factor diagonal;
/// uniformly scaling A and b preserves x when L is scaled by the square root
/// of the same positive constant.
///
/// # Arguments
///
/// * `chol` - Square lower-triangular Cholesky factor L as a nested list or float64 NumPy array; the consumed lower triangle must be finite.
/// * `b` - Finite right-hand side sequence with one value per factor row.
///
/// # Errors
///
/// Raises ``ValueError`` for a non-square factor, dimension mismatch, a diagonal
/// too close to zero relative to the largest diagonal magnitude, non-finite
/// entries in the consumed lower triangle or right-hand side, or a non-finite
/// substitution result (including overflow). Raises ``TypeError`` if ``b``
/// contains values that cannot be converted to float.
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

/// Apply a lower-triangular factor L to a vector z, returning L z.
///
/// This is the Cholesky "apply" step that turns independent standard normals into
/// correlated normals: if A = L L^T and z ~ N(0, I), then L z ~ N(0, A).
///
/// Accepts L as a ``numpy.ndarray`` (``float64``) or ``list[list[float]]``
/// (only the lower triangle is read; the upper triangle is assumed zero) and z
/// as ``list[float]``. Returns L z as ``list[float]``.
///
/// Raises ``ValueError`` when L is not square or z's length does not match L's
/// dimension, and ``TypeError`` when inputs contain ``bool`` or non-numeric values.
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

/// Symmetric eigendecomposition of a square matrix.
///
/// Returns ``(eigenvalues, eigenvectors)`` where ``eigenvectors[i][k]`` is the
/// ``i``-th component of the ``k``-th eigenvector (eigenvectors are the
/// columns). Eigenvalues are not sorted. Accepts ``list[list[float]]`` or a
/// ``numpy.ndarray``.
///
/// Raises ``CholeskyError`` on asymmetry, a dimension mismatch, or non-finite entries.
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

/// Ledoit-Wolf (2004) shrinkage of a sample covariance matrix toward a scaled
/// identity target with the estimated shrinkage intensity.
///
/// ``observations`` is a ``t × n`` matrix (``t`` observations of ``n``
/// variables, one observation per row) as ``list[list[float]]`` or a
/// ``numpy.ndarray``. Returns ``(covariance, shrinkage)``: the ``n × n``
/// shrunk covariance as nested lists and the intensity ``δ* ∈ [0, 1]``.
/// Columns are demeaned and the sample covariance uses the divisor ``t``.
/// Centered observations are normalized before computing second and fourth
/// moments, then covariance units are restored. Uniformly rescaling all
/// observations preserves the shrinkage intensity and rescales covariance by
/// the square of that factor.
///
/// # Arguments
///
/// * `observations` - Finite rectangular observation matrix with ``t >= 2`` rows and ``n >= 1`` columns; use comparable units across columns because the target pools their variances.
///
/// # Returns
///
/// Pair of the unannualized covariance matrix in squared observation units
/// and its dimensionless shrinkage intensity. Constant observations produce
/// a zero covariance matrix and zero intensity.
///
/// # Errors
///
/// Raises ``ValueError`` for an invalid matrix shape, ``t < 2``, ``n == 0``,
/// or non-finite entries. Raises ``RuntimeError`` when the estimated covariance or intensity
/// cannot be resolved in the representable range.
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
    let covariance = linalg::unflatten_square(&result.covariance, n)
        .map_err(|e| crate::errors::value_error(e.to_string()))?;
    Ok((covariance, result.shrinkage))
}

/// Build the `finstack_quant.core.math.linalg` submodule.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "linalg")?;
    m.setattr(
        "__doc__",
        "Linear algebra utilities: Cholesky decomposition, triangular solves, symmetric eigendecomposition, Ledoit-Wolf shrinkage.",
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
    crate::bindings::module_utils::attach_submodule(
        parent,
        &m,
        crate::bindings::module_utils::Exposure::Compiled,
    )?;

    Ok(())
}
