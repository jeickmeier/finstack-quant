//! Operation-specific choices for [`crate::matrix_diagnostics()`].
//!
//! The solve always uses the supplied matrix. Separate inverse and Cholesky
//! policies let a caller measure the impact of truncation or a diagonal shift
//! without changing the rank reported for the original problem.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Policy for an explicitly requested inverse.
///
/// Choose `Pseudo` for a rectangular matrix or to discard directions below
/// the rank threshold. Both `Strict` and `Ridge` require full numerical rank
/// of the square matrix actually inverted.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum InversePolicy {
    /// Require a square matrix of full numerical rank.
    Strict,
    /// Moore–Penrose inverse retaining singular values strictly above the cutoff.
    Pseudo,
    /// Invert A + λI. Supply a finite positive λ in matrix units large enough
    /// to change every diagonal entry. The shifted matrix must pass the rank test.
    Ridge(f64),
}

/// Policy for an explicitly requested Cholesky factor.
///
/// Only `Pivoted` can return fewer pivots than rows. Use the returned
/// permutation to align a pivoted factor with the original labels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CholeskyPolicy {
    /// Require a symmetric positive definite matrix.
    Strict,
    /// Diagonal pivoting for a symmetric positive semidefinite matrix.
    Pivoted,
    /// Factor A + δI. Supply a finite positive δ in matrix units large enough
    /// to change every diagonal entry and make the matrix positive definite.
    Jitter(f64),
}

/// Original matrix and optional, mutually independent numerical operations.
///
/// Supply just the matrix for a rank and condition check. Rectangular inputs
/// also support the pseudoinverse. A right-hand side requests a unique solve
/// even if the same request also asks for a regularized inverse.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MatrixDiagnosticsSpec {
    /// Matrix A in original units, with one inner vector per row. Supply
    /// at least one row and column, equal row lengths and finite entries.
    pub matrix: Vec<Vec<f64>>,
    /// Fraction of the largest singular value used to determine rank. Only
    /// singular values strictly above this threshold count. Supply a fraction
    /// in (0, 1). The default and minimum effective fraction is binary64
    /// epsilon times the larger dimension.
    pub relative_cutoff: Option<f64>,
    /// Right-hand side b of A x = b, one finite value per row. Omit to skip
    /// the solve. A must be square and full rank at the selected cutoff.
    /// Neither an inverse shift nor rank truncation applies to this equation.
    pub rhs: Option<Vec<f64>>,
    /// Inversion policy. Select the pseudoinverse for a rectangular input.
    /// Omit to skip both the inverse and its product checks.
    pub inverse: Option<InversePolicy>,
    /// Factorization policy for a symmetric square matrix. Select pivoting
    /// for positive semidefinite inputs. Omit to skip the factor and its
    /// reconstruction check.
    pub cholesky: Option<CholeskyPolicy>,
}

/// Matrix spectrum, results of requested operations and their numerical checks.
///
/// Rank, cutoff and condition always describe the unmodified matrix.
/// Each requested operation returns its result and error measure together.
/// An unsuccessful operation fails the request, so an absent result means
/// that the corresponding operation was skipped.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MatrixDiagnosticsFit {
    /// Original row count.
    pub rows: usize,
    /// Original column count.
    pub columns: usize,
    /// Singular values in nonincreasing order and original units.
    pub singular_values: Vec<f64>,
    /// Effective fraction of the largest singular value used in the rank test.
    pub relative_cutoff: f64,
    /// Absolute cutoff in the units of the singular values.
    pub cutoff: f64,
    /// Count of singular values strictly above the cutoff.
    pub rank: usize,
    /// Ratio of extreme singular values, absent at numerical rank loss.
    pub condition: Option<f64>,
    /// Unique solution in the original column order if a right-hand side was supplied.
    pub solution: Option<Vec<f64>>,
    /// Maximum absolute solve error divided by the largest absolute right-hand
    /// side, or the absolute error if that scale is zero. Absent without a solve.
    pub residual: Option<f64>,
    /// Requested inverse policy, if any.
    pub inverse_policy: Option<InversePolicy>,
    /// Inverse in original column by original row order, absent without an inverse policy.
    pub inverse: Option<Vec<Vec<f64>>>,
    /// Maximum discrepancy of the two identity products or the four
    /// Moore–Penrose conditions on the retained matrix. Absent without inversion.
    pub inverse_residual: Option<f64>,
    /// Largest discarded singular value relative to the largest original
    /// singular value for a truncated pseudoinverse, zero otherwise.
    pub truncation: f64,
    /// Diagonal addition applied to the inverse input alone, zero if none.
    pub ridge: f64,
    /// Requested Cholesky policy, if any.
    pub cholesky_policy: Option<CholeskyPolicy>,
    /// Lower triangular rows in elimination order. Columns beyond the
    /// Cholesky rank are zero under pivoting. Absent without factorization.
    pub cholesky: Option<Vec<Vec<f64>>>,
    /// Zero-based original index at each elimination position. Identity order
    /// for unpivoted factors and absent without factorization.
    pub order: Option<Vec<usize>>,
    /// Number of successful pivots if a factor was requested. Its pivot
    /// criterion can give a different rank from the singular value test.
    pub cholesky_rank: Option<usize>,
    /// Maximum entrywise reconstruction error relative to the largest absolute
    /// target entry, absolute for a zero target. Absent without factorization.
    pub cholesky_residual: Option<f64>,
    /// Diagonal addition applied to the Cholesky input alone, zero if none.
    pub jitter: f64,
    /// Conservative in-memory reservation for inputs, outputs and numerical work.
    pub workspace_bytes: usize,
}
