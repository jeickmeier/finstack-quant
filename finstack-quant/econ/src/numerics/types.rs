use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Policy for an explicitly requested inverse.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum InversePolicy {
    /// Require a square matrix of full numerical rank.
    Strict,
    /// Moore–Penrose inverse retaining singular values strictly above the cutoff.
    Pseudo,
    /// Invert A + λI, where λ is a strictly positive diagonal shift in matrix units.
    Ridge(f64),
}

/// Policy for an explicitly requested Cholesky factor.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CholeskyPolicy {
    /// Require a symmetric positive definite matrix.
    Strict,
    /// Diagonal pivoting for a symmetric positive semidefinite matrix.
    Pivoted,
    /// Factor A + δI, where δ is a strictly positive diagonal shift in matrix units.
    Jitter(f64),
}

/// Original matrix and optional, mutually independent numerical operations.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MatrixDiagnosticsSpec {
    /// Nonempty finite rectangular rows, in original units.
    pub matrix: Vec<Vec<f64>>,
    /// Relative singular value cutoff in (0,1). The default and minimum
    /// effective value is binary64 epsilon times the larger dimension.
    pub relative_cutoff: Option<f64>,
    /// Right-hand side for a strict square solve of A x = b, one value per row.
    /// No shift or rank truncation is allowed for this identifying equation.
    pub rhs: Option<Vec<f64>>,
    /// Optional inverse, restricted to square matrices except for the pseudoinverse.
    pub inverse: Option<InversePolicy>,
    /// Optional factorization of a symmetric square matrix.
    pub cholesky: Option<CholeskyPolicy>,
}

/// Matrix spectrum, results of requested operations and their numerical checks.
/// Rank, cutoff and condition always describe the unmodified matrix.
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
    /// Maximum absolute solve error relative to the largest absolute right-hand side.
    pub residual: Option<f64>,
    /// Requested inverse policy, if any.
    pub inverse_policy: Option<InversePolicy>,
    /// Requested inverse, one row per original column.
    pub inverse: Option<Vec<Vec<f64>>>,
    /// Maximum discrepancy of the two identity products or the four
    /// Moore–Penrose conditions on the retained matrix.
    pub inverse_residual: Option<f64>,
    /// Largest discarded singular value relative to the largest original
    /// singular value for a truncated pseudoinverse, zero otherwise.
    pub truncation: f64,
    /// Diagonal addition applied to the inverse input alone, zero if none.
    pub ridge: f64,
    /// Requested Cholesky policy, if any.
    pub cholesky_policy: Option<CholeskyPolicy>,
    /// Lower triangular rows in elimination order. Columns beyond the
    /// Cholesky rank are zero under pivoting.
    pub cholesky: Option<Vec<Vec<f64>>>,
    /// Zero-based original index at each elimination position.
    pub order: Option<Vec<usize>>,
    /// Number of successful pivots, using the factor's own rank criterion.
    pub cholesky_rank: Option<usize>,
    /// Relative maximum absolute reconstruction error on the factorized matrix.
    pub cholesky_residual: Option<f64>,
    /// Diagonal addition applied to the Cholesky input alone, zero if none.
    pub jitter: f64,
    /// Conservative in-memory reservation for inputs, outputs and numerical work.
    pub workspace_bytes: usize,
}
