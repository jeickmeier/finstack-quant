//! Checked matrix diagnostics and constrained linear exposures.

mod active;
mod bounded;
mod diagnostics;
mod search;
mod types;

pub use bounded::{
    BoundOptimizer, BoundedRegressionFit, BoundedRegressionSpec, bounded_regression,
};
pub use diagnostics::matrix_diagnostics;
pub use types::{CholeskyPolicy, InversePolicy, MatrixDiagnosticsFit, MatrixDiagnosticsSpec};
