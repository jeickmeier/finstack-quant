//! Checked matrix diagnostics and constrained linear exposures.
//!
//! [`matrix_diagnostics()`] exposes the effect of deliberate regularization
//! on a single operator. [`bounded_regression()`] requires a full-rank design
//! and imposes its restrictions directly on the fitted coefficients.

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
