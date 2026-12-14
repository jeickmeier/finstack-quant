//! Symmetric eigendecomposition, Cholesky decomposition/solve, and triangular matrix helpers.

use super::errors::{
    CholeskyError, CorrelationError, DIAGONAL_TOLERANCE, SINGULAR_THRESHOLD, SYMMETRY_TOLERANCE,
    check_square_finite, check_symmetric, square_len, square_len_label,
};
use super::factor::{CorrelationFactor, factor_with_tolerances};
use crate::Result;

/// Fixed total QR-iteration budget for symmetric eigendecomposition.
const MAX_EIGEN_ITERATIONS: usize = 1000;

/// Symmetric eigendecomposition of an `n × n` matrix stored row-major.
///
/// Returns `(eigenvalues, eigenvectors)` where `eigenvectors[i * n + k]` is
/// the `i`-th component of the `k`-th eigenvector — i.e. column-major in the
/// eigenvector index, matching the convention used by
/// [`apply_lower_triangular`] and by most linear-algebra references.
///
/// The routine delegates to `nalgebra::SymmetricEigen` (Householder
/// tridiagonalization followed by symmetric QR iteration, `O(n³)`), which is
/// numerically stable for the symmetric-
/// matrix case and significantly faster than hand-rolled Jacobi sweeps for
/// `n > 30`. It tolerates non-positive-definite input — callers that need
/// the PSD projection step can clamp negative eigenvalues before
/// reconstructing.
///
/// # Errors
///
/// Returns [`CholeskyError::DimensionMismatch`] if `matrix.len() != n * n`,
/// [`CholeskyError::NonFiniteInput`] if `matrix` contains NaN or infinity, or
/// [`CholeskyError::NotSymmetric`] if `matrix` violates symmetry beyond
/// relative tolerance. Returns [`CholeskyError::EigenDecompositionFailed`] if
/// the decomposition exceeds 1,000 total QR iterations or any eigenvalue or
/// eigenvector entry is non-finite. Unrepresentable eigenvalues are errors,
/// even when all matrix entries are finite.
///
/// # Example
///
/// ```
/// use finstack_quant_core::math::linalg::symmetric_eigen;
///
/// // Diagonal matrix: eigenvalues are the diagonal entries.
/// let m = vec![2.0, 0.0, 0.0, 5.0];
/// let (vals, _vecs) = symmetric_eigen(&m, 2).expect("symmetric");
/// let mut sorted = vals.clone();
/// sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
/// assert!((sorted[0] - 2.0).abs() < 1e-12);
/// assert!((sorted[1] - 5.0).abs() < 1e-12);
/// ```
///
/// # Arguments
///
/// * `matrix` - Symmetric square matrix in row-major order with exactly `n * n`
///   entries.
/// * `n` - Matrix dimension used to interpret the flat row-major buffer.
pub fn symmetric_eigen(
    matrix: &[f64],
    n: usize,
) -> std::result::Result<(Vec<f64>, Vec<f64>), CholeskyError> {
    check_square_finite(matrix, n)?;
    if n == 0 {
        return Ok((Vec::new(), Vec::new()));
    }
    check_symmetric(matrix, n)?;

    let a = nalgebra::DMatrix::from_fn(n, n, |i, j| matrix[i * n + j]);
    let eig = nalgebra::SymmetricEigen::try_new(a, f64::EPSILON, MAX_EIGEN_ITERATIONS).ok_or_else(
        || CholeskyError::EigenDecompositionFailed {
            reason: format!("did not converge within {MAX_EIGEN_ITERATIONS} QR iterations"),
        },
    )?;
    for (index, value) in eig.eigenvalues.iter().enumerate() {
        if !value.is_finite() {
            return Err(CholeskyError::EigenDecompositionFailed {
                reason: format!("non-finite eigenvalue at index {index}: {value}"),
            });
        }
    }
    let eigenvalues: Vec<f64> = (0..n).map(|i| eig.eigenvalues[i]).collect();
    let mut eigenvectors = vec![0.0_f64; n * n];
    for i in 0..n {
        for k in 0..n {
            let value = eig.eigenvectors[(i, k)];
            if !value.is_finite() {
                return Err(CholeskyError::EigenDecompositionFailed {
                    reason: format!("non-finite eigenvector entry at [{i}, {k}]: {value}"),
                });
            }
            eigenvectors[i * n + k] = value;
        }
    }
    Ok((eigenvalues, eigenvectors))
}

// ─── Generic (unpivoted) Cholesky — solver path ────────────────────────────────

/// Reshape a row-major flat buffer of length `n * n` into `n` nested rows.
///
/// # Arguments
///
/// * `flat` - Row-major square matrix storage; `flat.len()` must equal `n * n`.
/// * `n` - Matrix dimension (rows == columns); `0` yields no rows.
///
/// # Errors
///
/// Returns [`CholeskyError::DimensionMismatch`] when `flat.len() != n * n`
/// (including when `n * n` overflows `usize`).
///
/// # Examples
///
/// ```
/// use finstack_quant_core::math::linalg::unflatten_square;
/// let rows = unflatten_square(&[1.0, 2.0, 3.0, 4.0], 2)?;
/// assert_eq!(rows, vec![vec![1.0, 2.0], vec![3.0, 4.0]]);
/// assert!(unflatten_square(&[1.0, 2.0, 3.0], 2).is_err());
/// # Ok::<(), finstack_quant_core::math::linalg::CholeskyError>(())
/// ```
pub fn unflatten_square(
    flat: &[f64],
    n: usize,
) -> std::result::Result<Vec<Vec<f64>>, CholeskyError> {
    if square_len(n) != Some(flat.len()) {
        return Err(CholeskyError::DimensionMismatch {
            expected: n,
            actual: flat.len(),
        });
    }
    if n == 0 {
        return Ok(Vec::new());
    }
    Ok(flat.chunks_exact(n).map(<[f64]>::to_vec).collect())
}

/// Flatten a row-major nested matrix after validating squareness against `n`.
///
/// The inverse of [`unflatten_square`]: host bindings use it to turn a
/// nested `n x n` list into the row-major buffer the matrix kernels take.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] when the matrix has the
/// wrong number of rows or any row has the wrong number of columns.
///
/// # Arguments
///
/// * `matrix` - Row-major nested vector with one inner vector per row.
/// * `n` - Expected square dimension.
/// * `label` - Caller-provided label included in validation messages.
///
/// # Examples
///
/// ```
/// use finstack_quant_core::math::linalg::flatten_square_matrix;
/// let flat = flatten_square_matrix(vec![vec![1.0, 2.0], vec![3.0, 4.0]], 2, "cov")?;
/// assert_eq!(flat, vec![1.0, 2.0, 3.0, 4.0]);
/// assert!(flatten_square_matrix(vec![vec![1.0, 2.0]], 2, "cov").is_err());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn flatten_square_matrix(
    matrix: Vec<Vec<f64>>,
    n: usize,
    label: &str,
) -> crate::Result<Vec<f64>> {
    if matrix.len() != n {
        return Err(crate::Error::Validation(format!(
            "{label} must have {n} rows, got {}",
            matrix.len()
        )));
    }
    let mut flat = Vec::with_capacity(n * n);
    for (index, row) in matrix.into_iter().enumerate() {
        if row.len() != n {
            return Err(crate::Error::Validation(format!(
                "{label} row {index} must have {n} columns, got {}",
                row.len()
            )));
        }
        flat.extend(row);
    }
    Ok(flat)
}

/// Copy a dense matrix into nested rows (`rows[i][j] == matrix[(i, j)]`).
///
/// The row-major nested form is the shape the host bindings exchange and the
/// shape `to_rows` accessors on matrix-backed model types return.
///
/// # Arguments
///
/// * `matrix` - Dense matrix of any shape; a matrix with zero rows yields an
///   empty vector, one with zero columns yields that many empty rows.
///
/// # Examples
///
/// ```
/// use finstack_quant_core::math::linalg::rows_of;
/// let m = nalgebra::DMatrix::from_row_slice(2, 3, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
/// assert_eq!(rows_of(&m), vec![vec![1.0, 2.0, 3.0], vec![4.0, 5.0, 6.0]]);
/// ```
#[must_use]
pub fn rows_of(matrix: &nalgebra::DMatrix<f64>) -> Vec<Vec<f64>> {
    matrix
        .row_iter()
        .map(|row| row.iter().copied().collect())
        .collect()
}

/// Cholesky decomposition of a correlation/covariance matrix.
///
/// Computes L such that Σ = L L^T, where Σ is the correlation matrix.
/// Normalizes by the largest input diagonal magnitude before factorization,
/// then restores the factor's units. The singularity threshold is relative
/// to the square root of that magnitude.
///
/// # Arguments
///
/// * `matrix` - Symmetric positive definite matrix (n x n, row-major)
/// * `n` - Matrix dimension
///
/// # Returns
///
/// Lower triangular Cholesky factor L (n x n, row-major)
///
/// # Errors
///
/// Returns `CholeskyError` if:
/// - Matrix is not symmetric within relative tolerance (`NotSymmetric`)
/// - Matrix is not positive semi-definite (diagonal becomes negative)
/// - Matrix is numerically singular (division by near-zero)
/// - Matrix dimensions don't match
///
/// # Example
///
/// ```
/// use finstack_quant_core::math::linalg::cholesky_decomposition;
///
/// // Correlation matrix: [[1.0, 0.5], [0.5, 1.0]]
/// let corr = vec![1.0, 0.5, 0.5, 1.0];
/// let chol = cholesky_decomposition(&corr, 2).expect("Cholesky decomposition should succeed");
/// // chol = [[1.0, 0.0], [0.5, 0.866...]]
/// ```
pub fn cholesky_decomposition(
    matrix: &[f64],
    n: usize,
) -> std::result::Result<Vec<f64>, CholeskyError> {
    check_square_finite(matrix, n)?;
    check_symmetric(matrix, n)?;

    let matrix_scale = (0..n)
        .map(|i| matrix[i * n + i].abs())
        .fold(0.0_f64, f64::max);
    let factor_scale = matrix_scale.sqrt();

    if n > 0 && matrix_scale == 0.0 {
        return Err(CholeskyError::Singular {
            value: 0.0,
            row: 0,
            col: 0,
            threshold: 0.0,
        });
    }

    let scale_is_one = matrix_scale.to_bits() == 1.0_f64.to_bits();
    let mut l = vec![0.0; matrix.len()];
    for i in 0..n {
        let (prev_rows, rest) = l.split_at_mut(i * n);
        let row_i = &mut rest[..n];
        let m_row = &matrix[i * n..(i + 1) * n];
        for j in 0..i {
            let row_j = &prev_rows[j * n..=j * n + j];
            let mut sum = 0.0_f64;
            for (&lik, &ljk) in row_i[..j].iter().zip(&row_j[..j]) {
                sum += lik * ljk;
            }
            let scaled = if scale_is_one {
                m_row[j]
            } else {
                m_row[j] / matrix_scale
            };
            row_i[j] = (scaled - sum) / row_j[j];
        }
        let mut diag_sum = 0.0_f64;
        for &lik in &row_i[..i] {
            diag_sum += lik * lik;
        }
        let scaled_diag = if scale_is_one {
            m_row[i]
        } else {
            m_row[i] / matrix_scale
        };
        let diag = scaled_diag - diag_sum;
        if diag < 0.0 {
            return Err(CholeskyError::NotPositiveDefinite {
                diag: diag * matrix_scale,
                row: i,
            });
        }
        let l_ii = diag.sqrt();
        row_i[i] = l_ii;
        if l_ii < SINGULAR_THRESHOLD {
            return Err(CholeskyError::Singular {
                value: l_ii * factor_scale,
                row: i,
                col: i,
                threshold: SINGULAR_THRESHOLD * factor_scale,
            });
        }
    }

    if !scale_is_one {
        for i in 0..n {
            for value in &mut l[i * n..=i * n + i] {
                *value *= factor_scale;
            }
        }
    }

    Ok(l)
}
/// Apply a lower-triangular factor `L` to a vector `z`, returning `L z`.
///
/// This is the Cholesky *apply* step used to turn a vector of i.i.d. standard
/// normals into correlated normals: if `Sigma = L L^T` and `z ~ N(0, I)`, then
/// `L z ~ N(0, Sigma)`. Use [`CorrelationFactor::apply`](super::CorrelationFactor::apply) on hot Monte Carlo
/// paths where the allocation matters.
///
/// `l` is the same **row-major, `n * n`, lower-triangular** flat layout that
/// [`cholesky_decomposition`] returns — entry `(i, j)` lives at `l[i * n + j]`.
/// Only the lower triangle (`j <= i`) is read; the upper triangle is assumed
/// zero and is ignored rather than validated.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`], naming both lengths, if `l` does not
/// hold exactly `n * n` entries (including when `n * n` overflows `usize`) or
/// `z.len() != n`.
///
/// # Arguments
///
/// * `l` - Lower-triangular factor in row-major order with exactly `n * n`
///   entries, typically the output of [`cholesky_decomposition`].
/// * `n` - Dimension used to interpret both flat buffers (number of variables).
/// * `z` - Vector of length `n` to transform, typically i.i.d. standard normal
///   draws.
///
/// # Returns
///
/// A newly allocated vector of length `n` holding `L z`, in the same variable
/// order as `z`.
///
/// # Examples
///
/// ```
/// use finstack_quant_core::math::linalg::{apply_lower_triangular, cholesky_decomposition};
///
/// // Correlation matrix [[1.0, 0.5], [0.5, 1.0]].
/// let corr = vec![1.0, 0.5, 0.5, 1.0];
/// let l = cholesky_decomposition(&corr, 2).expect("Cholesky decomposition should succeed");
///
/// let correlated = apply_lower_triangular(&l, 2, &[1.0, 0.0]).expect("dimensions match");
/// assert!((correlated[0] - 1.0).abs() < 1e-12);
/// assert!((correlated[1] - 0.5).abs() < 1e-12);
/// ```
///
/// # Complexity
///
/// Time: O(n²), Space: O(n).
///
/// # References
///
/// - Glasserman, P. (2003). *Monte Carlo Methods in Financial Engineering*.
///   Springer. Section 2.3.3, pp. 71-73 (generating correlated normals from a
///   Cholesky factor). `docs/REFERENCES.md#glasserman-2004-monte-carlo`
/// - Golub, G. H., & Van Loan, C. F. (2013). *Matrix Computations* (4th ed.).
///   Johns Hopkins University Press. Section 3.1 (triangular matrix-vector
///   products). `docs/REFERENCES.md#golub-van-loan-matrix-computations`
///
/// # See Also
///
/// - [`CorrelationFactor::apply`](super::CorrelationFactor::apply) for the pivoted, rank-aware, allocation-free factor.
pub fn apply_lower_triangular(l: &[f64], n: usize, z: &[f64]) -> Result<Vec<f64>> {
    validate_lower_factor(l, n)?;
    if z.len() != n {
        return Err(crate::Error::Validation(format!(
            "vector has length {} but the factor is {n}x{n}",
            z.len()
        )));
    }
    let mut out = vec![0.0; n];
    apply_lower_row(l, n, z, &mut out)?;
    Ok(out)
}

/// Apply one lower-triangular factor to consecutive rows of observations.
///
/// # Arguments
/// * `l` - Square row-major factor with `n * n` elements, typically a Cholesky factor.
///   The upper triangle is ignored.
/// * `n` - Number of variables per row and factor dimension.
/// * `z` - Row-major independent observations with `n` finite values per row.
///
/// # Errors
/// Rejects incompatible dimensions, non-finite input, or multiplication overflow.
pub fn apply_lower_triangular_many(l: &[f64], n: usize, z: &[f64]) -> Result<Vec<f64>> {
    validate_lower_factor(l, n)?;
    if n == 0 && z.is_empty() {
        return Ok(Vec::new());
    }
    if n == 0 || !z.len().is_multiple_of(n) {
        return Err(crate::Error::Validation(format!(
            "each observation row must have {n} entries"
        )));
    }
    let mut out = vec![0.0; z.len()];
    for (row, transformed) in z.chunks_exact(n).zip(out.chunks_exact_mut(n)) {
        apply_lower_row(l, n, row, transformed)?;
    }
    Ok(out)
}

pub(super) fn validate_lower_factor(l: &[f64], n: usize) -> Result<()> {
    if square_len(n) != Some(l.len()) {
        return Err(crate::Error::Validation(format!(
            "lower-triangular factor has {} entries but a {n}x{n} factor needs {}",
            l.len(),
            square_len_label(n)
        )));
    }
    for i in 0..n {
        let row = i * n;
        for &value in &l[row..=row + i] {
            if !value.is_finite() {
                return Err(crate::Error::Input(
                    crate::error::InputError::NonFiniteValue {
                        kind: crate::error::NonFiniteKind::classify(value),
                    },
                ));
            }
        }
    }

    Ok(())
}

pub(super) fn apply_lower_row(l: &[f64], n: usize, z: &[f64], out: &mut [f64]) -> Result<()> {
    for &value in z {
        if !value.is_finite() {
            return Err(crate::Error::Input(
                crate::error::InputError::NonFiniteValue {
                    kind: crate::error::NonFiniteKind::classify(value),
                },
            ));
        }
    }
    lower_triangular_mul(l, n, z, out).map_err(|(row, value)| {
        crate::Error::Internal(format!(
            "lower-triangular product produced non-finite value at row {row}: {value}"
        ))
    })?;
    Ok(())
}

/// `out = L z` for a row-major `n × n` lower-triangular `l`, reading only the
/// lower half with 4-row ILP tiling (bit-identical left-to-right per row).
pub(super) fn lower_triangular_mul(
    l: &[f64],
    n: usize,
    z: &[f64],
    out: &mut [f64],
) -> std::result::Result<(), (usize, f64)> {
    let mut i = 0;
    while i + 4 <= n {
        let r0 = &l[i * n..i * n + i + 1];
        let r1 = &l[(i + 1) * n..(i + 1) * n + i + 2];
        let r2 = &l[(i + 2) * n..(i + 2) * n + i + 3];
        let r3 = &l[(i + 3) * n..(i + 3) * n + i + 4];
        let mut s0 = 0.0_f64;
        let mut s1 = 0.0_f64;
        let mut s2 = 0.0_f64;
        let mut s3 = 0.0_f64;
        for j in 0..=i {
            let zj = z[j];
            s0 += r0[j] * zj;
            s1 += r1[j] * zj;
            s2 += r2[j] * zj;
            s3 += r3[j] * zj;
        }
        let z1 = z[i + 1];
        s1 += r1[i + 1] * z1;
        s2 += r2[i + 1] * z1;
        s3 += r3[i + 1] * z1;

        let z2 = z[i + 2];
        s2 += r2[i + 2] * z2;
        s3 += r3[i + 2] * z2;

        s3 += r3[i + 3] * z[i + 3];

        if !(s0.is_finite() && s1.is_finite() && s2.is_finite() && s3.is_finite()) {
            for (k, val) in [s0, s1, s2, s3].into_iter().enumerate() {
                if !val.is_finite() {
                    return Err((i + k, val));
                }
            }
        }
        out[i] = s0;
        out[i + 1] = s1;
        out[i + 2] = s2;
        out[i + 3] = s3;
        i += 4;
    }
    while i < n {
        let row = i * n;
        let mut sum = 0.0;
        for (&l_j, &z_j) in l[row..=row + i].iter().zip(z[..=i].iter()) {
            sum += l_j * z_j;
        }
        if !sum.is_finite() {
            return Err((i, sum));
        }
        out[i] = sum;
        i += 1;
    }
    Ok(())
}

/// Solve linear system Ax = b using Cholesky decomposition L of A (A = L L^T).
///
/// Solves L y = b (forward substitution) then L^T x = y (backward substitution).
///
/// # Arguments
///
/// * `chol` - Lower triangular Cholesky factor L (n x n, row-major)
/// * `b` - Right-hand side vector (length n)
/// * `x` - Output solution vector (length n)
///
/// The caller supplies the factor rather than the original matrix, so this
/// function does not re-check triangularity, symmetry, or factorization
/// accuracy. `x` is used as temporary storage for the forward-substitution
/// solution before it is overwritten with the final solution.
///
/// # Errors
///
/// Returns an error if `chol.len() != b.len()²`, `x.len() != b.len()`, or a
/// diagonal factor is too close to zero relative to the largest diagonal
/// magnitude. Rejects non-finite entries in the consumed lower triangle and
/// right-hand side, or a non-finite substitution result. The unused upper
/// triangle is ignored. On a numerical error, `x` may contain a partial result
/// and must not be used as a solution.
pub fn cholesky_solve(chol: &[f64], b: &[f64], x: &mut [f64]) -> Result<()> {
    let singular_threshold = triangular_system_threshold(chol, b, x.len())?;
    forward_substitute(chol, b, x, singular_threshold)?;
    backward_substitute(chol, x)
}

/// Solve `L y = b` for a lower-triangular `L` by forward substitution.
///
/// This is the first half of [`cholesky_solve`], for callers that need the
/// intermediate vector itself: with `A = L Lᵀ`, `y = L⁻¹ b` are the
/// coordinates in which `A` is the identity.
///
/// # Arguments
///
/// * `l` - Lower-triangular factor `L` (n x n, row-major), typically a
///   Cholesky factor. The upper triangle is ignored.
/// * `b` - Right-hand side vector (length n); every entry must be finite.
/// * `y` - Output solution vector (length n).
///
/// # Errors
///
/// Returns an error if `l.len() != b.len()²`, `y.len() != b.len()`, or a
/// diagonal entry is too close to zero relative to the largest diagonal
/// magnitude. Rejects non-finite entries in the consumed lower triangle and
/// right-hand side, or a non-finite substitution result. On a numerical
/// error, `y` may contain a partial result and must not be used as a
/// solution.
///
/// # Example
///
/// ```
/// use finstack_quant_core::math::linalg::solve_lower_triangular;
///
/// // L = [[2, 0], [1, 1]]
/// let l = [2.0, 0.0, 1.0, 1.0];
/// let mut y = [0.0; 2];
/// solve_lower_triangular(&l, &[2.0, 3.0], &mut y).expect("triangular solve");
/// assert_eq!(y, [1.0, 2.0]);
/// ```
pub fn solve_lower_triangular(l: &[f64], b: &[f64], y: &mut [f64]) -> Result<()> {
    let singular_threshold = triangular_system_threshold(l, b, y.len())?;
    forward_substitute(l, b, y, singular_threshold)
}

/// Solve `Lᵀ x = b` for a lower-triangular `L` by backward substitution.
///
/// This is the second half of [`cholesky_solve`], for callers that hold a
/// vector in the coordinates `y = Lᵀ x` and need `x`.
///
/// # Arguments
///
/// * `l` - Lower-triangular factor `L` (n x n, row-major), typically a
///   Cholesky factor. The upper triangle is ignored; the system solved is
///   the transpose of the lower triangle.
/// * `b` - Right-hand side vector (length n); every entry must be finite.
/// * `x` - Output solution vector (length n).
///
/// # Errors
///
/// Returns an error if `l.len() != b.len()²`, `x.len() != b.len()`, or a
/// diagonal entry is too close to zero relative to the largest diagonal
/// magnitude. Rejects non-finite entries in the consumed lower triangle and
/// right-hand side, or a non-finite substitution result. On a numerical
/// error, `x` may contain a partial result and must not be used as a
/// solution.
///
/// # Example
///
/// ```
/// use finstack_quant_core::math::linalg::solve_lower_triangular_transpose;
///
/// // L = [[2, 0], [1, 1]], so Lᵀ = [[2, 1], [0, 1]]
/// let l = [2.0, 0.0, 1.0, 1.0];
/// let mut x = [0.0; 2];
/// solve_lower_triangular_transpose(&l, &[4.0, 2.0], &mut x).expect("triangular solve");
/// assert_eq!(x, [1.0, 2.0]);
/// ```
pub fn solve_lower_triangular_transpose(l: &[f64], b: &[f64], x: &mut [f64]) -> Result<()> {
    let singular_threshold = triangular_system_threshold(l, b, x.len())?;
    let n = b.len();
    if (0..n).any(|i| l[i * n + i].abs() < singular_threshold) {
        return Err(singular_factor());
    }
    x.copy_from_slice(b);
    backward_substitute(l, x)
}

/// Solve `A X = B` for several right-hand sides from the Cholesky factor of `A`.
///
/// This is [`cholesky_solve`] for every column of `B` at once: the factor is
/// checked once and each substitution step updates a whole row of `X`, so `m`
/// right-hand sides cost `m n²` multiplications over contiguous memory. Use
/// it when every column is needed, such as for the diagonal of `A⁻¹ B`.
///
/// A column of the result is not bit-for-bit the vector [`cholesky_solve`]
/// returns for that column: a forward step here subtracts one product at a
/// time, where the single solve subtracts their sum. The order of every
/// operation is fixed, so equal input gives equal bits on every platform.
///
/// A step whose entry of the factor is zero is skipped, as the reference
/// triangular solves do, so the factor of a matrix made of separate blocks
/// costs its non-zero entries and not `n²`.
///
/// # Arguments
///
/// * `chol` - Lower-triangular Cholesky factor `L` of `A = L Lᵀ` (n x n,
///   row-major), such as [`cholesky_decomposition`] returns. The upper
///   triangle is ignored.
/// * `n` - Dimension of the factor, which is the number of rows of `b`.
/// * `b` - Right-hand sides as the columns of an `n x m` matrix, row-major:
///   entry `i` of right-hand side `j` is `b[i * m + j]`, with
///   `m = b.len() / n`. Every entry must be finite. An empty `b` is no
///   right-hand side and gives an empty result.
///
/// # Returns
///
/// `X`, `n x m` and row-major as `b` is: column `j` solves `A x = ` column
/// `j` of `b`.
///
/// # Errors
///
/// Returns an error if `chol.len() != n²`, `b.len()` is not a multiple of
/// `n`, or a diagonal factor is too close to zero relative to the largest
/// diagonal magnitude. Rejects non-finite entries in the consumed lower
/// triangle and the right-hand sides, and a non-finite result.
///
/// # Example
///
/// ```
/// use finstack_quant_core::math::linalg::cholesky_solve_many;
///
/// // L = [[2, 0], [1, 1]], so A = L Lᵀ = [[4, 2], [2, 2]]. The right-hand
/// // sides are the columns (8, 6) and (4, 2).
/// let x = cholesky_solve_many(&[2.0, 0.0, 1.0, 1.0], 2, &[8.0, 4.0, 6.0, 2.0]).expect("solve");
/// assert_eq!(x, [1.0, 1.0, 2.0, 0.0]);
/// ```
pub fn cholesky_solve_many(chol: &[f64], n: usize, b: &[f64]) -> Result<Vec<f64>> {
    validate_lower_factor(chol, n)?;
    if b.is_empty() {
        // No right-hand side, whatever the dimension.
        return Ok(Vec::new());
    }
    if n == 0 || !b.len().is_multiple_of(n) {
        return Err(crate::Error::Validation(format!(
            "right-hand sides have {} entries, which is not a whole number of rows of a {n}x{n} system",
            b.len()
        )));
    }
    let non_finite = |value: f64| -> crate::Error {
        crate::InputError::NonFiniteValue {
            kind: crate::NonFiniteKind::classify(value),
        }
        .into()
    };
    if let Some(&value) = b.iter().find(|value| !value.is_finite()) {
        return Err(non_finite(value));
    }
    let diagonal_scale = (0..n)
        .map(|i| chol[i * n + i].abs())
        .fold(0.0_f64, f64::max);
    let singular_threshold = SINGULAR_THRESHOLD * diagonal_scale.max(f64::MIN_POSITIVE);
    if (0..n).any(|i| chol[i * n + i].abs() < singular_threshold) {
        return Err(singular_factor());
    }

    let m = b.len() / n;
    let mut x = b.to_vec();
    // Forward substitution, `L Y = B`: row i of Y from the rows above it.
    for i in 0..n {
        let (above, rest) = x.split_at_mut(i * m);
        let row = &mut rest[..m];
        for (k, solved) in above.chunks_exact(m).enumerate() {
            let l_ik = chol[i * n + k];
            if l_ik == 0.0 {
                continue;
            }
            for (out, &value) in row.iter_mut().zip(solved) {
                *out -= l_ik * value;
            }
        }
        let diagonal = chol[i * n + i];
        for out in row.iter_mut() {
            *out /= diagonal;
        }
    }
    // Backward substitution, `Lᵀ X = Y`: row i of X, then its share of
    // every row above it.
    for i in (0..n).rev() {
        let (above, rest) = x.split_at_mut(i * m);
        let row = &mut rest[..m];
        let diagonal = chol[i * n + i];
        for out in row.iter_mut() {
            *out /= diagonal;
        }
        for (k, pending) in above.chunks_exact_mut(m).enumerate() {
            let l_ik = chol[i * n + k];
            if l_ik == 0.0 {
                continue;
            }
            for (out, &value) in pending.iter_mut().zip(&*row) {
                *out -= l_ik * value;
            }
        }
    }
    if let Some(&value) = x.iter().find(|value| !value.is_finite()) {
        return Err(non_finite(value));
    }
    Ok(x)
}

/// Check a lower-triangular system before any substitution and return the
/// magnitude below which a diagonal entry of the factor is singular.
///
/// `solution_len` is the length of the caller's output buffer.
fn triangular_system_threshold(chol: &[f64], b: &[f64], solution_len: usize) -> Result<f64> {
    let n = b.len();
    if square_len(n) != Some(chol.len()) {
        return Err(crate::Error::Validation(format!(
            "Cholesky factor has {} entries but a right-hand side of length {n} needs {}",
            chol.len(),
            square_len_label(n)
        )));
    }
    if solution_len != n {
        return Err(crate::Error::Validation(format!(
            "solution buffer has length {solution_len} but the right-hand side has length {n}"
        )));
    }
    for &value in b {
        if !value.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(value),
            }
            .into());
        }
    }
    let mut diagonal_scale = 0.0_f64;
    for i in 0..n {
        let row = &chol[i * n..=i * n + i];
        for &value in row {
            if !value.is_finite() {
                return Err(crate::InputError::NonFiniteValue {
                    kind: crate::NonFiniteKind::classify(value),
                }
                .into());
            }
        }
        diagonal_scale = diagonal_scale.max(row[i].abs());
    }
    Ok(SINGULAR_THRESHOLD * diagonal_scale.max(f64::MIN_POSITIVE))
}

/// The error of a factor whose diagonal is singular.
fn singular_factor() -> crate::Error {
    crate::Error::Validation(
        "Cholesky factor has a near-zero diagonal; the matrix is singular".to_string(),
    )
}

/// Forward substitution: solve `L y = b` into `x` (contiguous row dot
/// product). The system has passed [`triangular_system_threshold`].
fn forward_substitute(
    chol: &[f64],
    b: &[f64],
    x: &mut [f64],
    singular_threshold: f64,
) -> Result<()> {
    let n = b.len();
    for i in 0..n {
        let row = &chol[i * n..=i * n + i];
        let mut sum = 0.0_f64;
        for (&l_ij, &x_j) in row[..i].iter().zip(&x[..i]) {
            sum += l_ij * x_j;
        }
        let diag = row[i];
        if diag.abs() < singular_threshold {
            return Err(singular_factor());
        }
        let yi = (b[i] - sum) / diag;
        if !yi.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(yi),
            }
            .into());
        }
        x[i] = yi;
    }
    Ok(())
}

/// Backward substitution: solve `L^T x = y` in place, with `y` in `x`, using
/// a unit-stride row-oriented axpy. The diagonal has passed the singular
/// threshold.
fn backward_substitute(chol: &[f64], x: &mut [f64]) -> Result<()> {
    let n = x.len();
    for i in (0..n).rev() {
        let row = &chol[i * n..=i * n + i];
        let xi = x[i] / row[i];
        if !xi.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(xi),
            }
            .into());
        }
        x[i] = xi;
        for (xj, &l_ij) in x[..i].iter_mut().zip(&row[..i]) {
            *xj -= l_ij * xi;
        }
    }
    Ok(())
}
/// Validate a flattened row-major correlation matrix with located diagnostics.
///
/// Checks matrix size, unit diagonal, coefficient bounds, symmetry, and
/// positive semidefiniteness in that order. The diagonal check uses `1e-10`
/// and the symmetry check uses `1e-10`; positive
/// semidefiniteness is tested with [`factor_correlation_matrix`].
///
/// # Arguments
///
/// * `matrix` - Correlation coefficients in row-major `n × n` order; each
///   entry at row `i`, column `j` is stored at `i * n + j`.
/// * `n` - Number of variables represented by each matrix dimension; `0`
///   accepts an empty matrix.
///
/// # Errors
///
/// Returns the first [`CorrelationError`] detected.
pub fn validate_correlation_matrix(
    matrix: &[f64],
    n: usize,
) -> std::result::Result<(), CorrelationError> {
    factor_correlation_matrix(matrix, n).map(|_| ())
}

/// Validate a correlation matrix and return the factor that maps independent
/// unit-variance shocks to correlated shocks in the original variable order.
///
/// Uses the same numerical admission as [`validate_correlation_matrix`].
/// Positive pivots are retained when the residual block supports them. A
/// numerically indefinite residual block within the relative `1e-10`
/// admission tolerance may be discarded.
///
/// # Arguments
///
/// * `matrix` - Row-major correlation coefficients with a unit diagonal,
///   symmetry within `1e-10`, and off-diagonals in `[-1, 1]`.
/// * `n` - Number of correlated variables. Zero accepts the empty matrix.
///
/// # Errors
///
/// Returns the first [`CorrelationError`] for size, coefficient, symmetry or
/// positive-semidefiniteness violations.
pub fn factor_correlation_matrix(
    matrix: &[f64],
    n: usize,
) -> std::result::Result<CorrelationFactor, CorrelationError> {
    if square_len(n) != Some(matrix.len()) {
        return Err(CorrelationError::InvalidSize {
            expected: n,
            actual: matrix.len(),
        });
    }
    for i in 0..n {
        let value = matrix[i * n + i];
        if !value.is_finite() {
            return Err(CorrelationError::OutOfBounds { i, j: i, value });
        }
        if (value - 1.0).abs() > DIAGONAL_TOLERANCE {
            return Err(CorrelationError::DiagonalNotOne { index: i, value });
        }
    }

    for i in 0..n {
        for j in 0..n {
            if i == j {
                continue;
            }

            let value = matrix[i * n + j];
            if !(-1.0..=1.0).contains(&value) {
                return Err(CorrelationError::OutOfBounds { i, j, value });
            }
        }
    }

    for i in 0..n {
        for j in (i + 1)..n {
            let diff = (matrix[i * n + j] - matrix[j * n + i]).abs();
            if diff > SYMMETRY_TOLERANCE {
                return Err(CorrelationError::NotSymmetric { i, j, diff });
            }
        }
    }

    factor_with_tolerances(matrix, n, 0.0, 1e-10).map_err(|error| {
        let row = match error {
            CholeskyError::NotPositiveDefinite { row, .. } => row,
            _ => 0,
        };
        CorrelationError::NotPositiveSemiDefinite { row }
    })
}
