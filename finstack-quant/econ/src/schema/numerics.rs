//! Numerical schemas for bounded regression and matrix diagnostics. The examples constrain
//! one coefficient and request strict inversion and Cholesky factorization of a diagonal
//! matrix.

use super::registry::econ_schema;
use crate::{
    BoundedRegressionFit, BoundedRegressionSpec, CholeskyPolicy, InversePolicy,
    MatrixDiagnosticsFit, MatrixDiagnosticsSpec, ParameterBound,
};
use finstack_quant_core::schema::SchemaArtifact;

fn example() -> MatrixDiagnosticsSpec {
    MatrixDiagnosticsSpec {
        matrix: vec![vec![4., 0.], vec![0., 1.]],
        relative_cutoff: None,
        rhs: Some(vec![8., 3.]),
        inverse: Some(InversePolicy::Strict),
        cholesky: Some(CholeskyPolicy::Strict),
    }
}

pub(super) const ARTIFACTS: &[SchemaArtifact] = &[
    econ_schema!(
        BoundedRegressionSpec,
        "bounded_regression_spec",
        Input,
        "Named exposure observations, coefficient limits, initial values and optimizer.",
        regression()
    ),
    econ_schema!(
        BoundedRegressionFit,
        "bounded_regression_fit",
        Output,
        "Estimated exposures, transforms, projected gradients and numerical convergence.",
        crate::bounded_regression(&regression())?
    ),
    econ_schema!(
        MatrixDiagnosticsSpec,
        "matrix_diagnostics_spec",
        Input,
        "Rectangular matrix, identifying equation and explicit inverse and Cholesky policies.",
        example()
    ),
    econ_schema!(
        MatrixDiagnosticsFit,
        "matrix_diagnostics_fit",
        Output,
        "Original rank and condition, checked products, factorization, shifts and residuals.",
        crate::matrix_diagnostics(&example())?
    ),
];

fn regression() -> BoundedRegressionSpec {
    BoundedRegressionSpec {
        x: vec![vec![1., 0.], vec![0., 1.], vec![1., 0.], vec![0., 1.]],
        y: vec![2., -1., 4., 1.],
        names: vec!["beta".into(), "alpha".into()],
        initial: vec![0., 0.25],
        bounds: Some(vec![
            ParameterBound {
                lower: Some(-1.),
                upper: Some(1.),
            },
            ParameterBound::default(),
        ]),
        method: crate::BoundOptimizer::Lbfgs,
        max_iterations: 500,
    }
}
