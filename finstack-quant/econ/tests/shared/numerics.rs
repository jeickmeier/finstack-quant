//! Matrix tests cover spectrum, linear solves and explicit inverse and factorization
//! policies under rank loss.
//! Independent R, LAPACK and exact controls in tests/reference/numerics.md.
use finstack_quant_econ::{
    BoundOptimizer, BoundedRegressionSpec, CholeskyPolicy, InversePolicy, MatrixDiagnosticsSpec,
    MinimumBound, MinimumSpec, ModelEquation, ModelOp, ModelSpec, ModelVariable, ParameterBound,
    SteadySolver, bounded_regression, constrained_minimum, matrix_diagnostics, steady_state,
};

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 2e-12, "{a} versus {b}");
}
fn row(a: &[f64], b: &[f64]) {
    assert_eq!(a.len(), b.len());
    for (&x, &y) in a.iter().zip(b) {
        close(x, y);
    }
}
fn singular() -> MatrixDiagnosticsSpec {
    MatrixDiagnosticsSpec {
        matrix: vec![vec![1., 2.], vec![2., 4.]],
        ..Default::default()
    }
}
#[test]
fn original_spectrum_solution_inverse_and_cholesky_agree_with_lapack() {
    let spec = MatrixDiagnosticsSpec {
        matrix: vec![vec![4., 2.], vec![2., 2.]],
        rhs: Some(vec![10., 6.]),
        inverse: Some(InversePolicy::Strict),
        cholesky: Some(CholeskyPolicy::Strict),
        ..Default::default()
    };
    let fit = matrix_diagnostics(&spec).unwrap();
    assert_eq!((fit.rows, fit.columns, fit.rank), (2, 2, 2));
    close(fit.condition.unwrap(), 6.854101966249688);
    row(
        &fit.singular_values,
        &[5.236067977499791, 0.7639320225002101],
    );
    row(&fit.solution.unwrap(), &[2., 1.]);
    let inverse = fit.inverse.unwrap();
    row(&inverse[0], &[0.5, -0.5]);
    row(&inverse[1], &[-0.5, 1.]);
    assert_eq!(fit.cholesky.unwrap(), vec![vec![2., 0.], vec![1., 1.]]);
    assert_eq!(fit.order.unwrap(), vec![0, 1]);
    assert_eq!(fit.cholesky_rank, Some(2));
    close(fit.residual.unwrap(), 0.);
    close(fit.inverse_residual.unwrap(), 0.);
    close(fit.cholesky_residual.unwrap(), 0.);
    close(fit.jitter, 0.);
    close(fit.ridge, 0.);
}
#[test]
fn rank_loss_supports_only_explicit_robust_operations() {
    let mut spec = singular();
    let fit = matrix_diagnostics(&spec).unwrap();
    assert_eq!(fit.rank, 1);
    assert!(fit.condition.is_none() && fit.inverse.is_none() && fit.cholesky.is_none());
    spec.inverse = Some(InversePolicy::Strict);
    assert!(matrix_diagnostics(&spec).is_err());
    spec.inverse = None;
    spec.cholesky = Some(CholeskyPolicy::Strict);
    assert!(matrix_diagnostics(&spec).is_err());
    spec.inverse = Some(InversePolicy::Pseudo);
    spec.cholesky = Some(CholeskyPolicy::Pivoted);
    let fit = matrix_diagnostics(&spec).unwrap();
    row(&fit.singular_values, &[5., 0.]);
    let inverse = fit.inverse.unwrap();
    row(&inverse[0], &[0.04, 0.08]);
    row(&inverse[1], &[0.08, 0.16]);
    assert_eq!(fit.order.unwrap(), vec![1, 0]);
    assert_eq!(fit.cholesky_rank, Some(1));
    assert_eq!(fit.cholesky.unwrap(), vec![vec![2., 0.], vec![1., 0.]]);
    close(fit.inverse_residual.unwrap(), 0.);
    close(fit.cholesky_residual.unwrap(), 0.);
    spec.rhs = Some(vec![1., 2.]);
    assert!(matrix_diagnostics(&spec).is_err());
}
#[test]
fn shifts_are_separate_and_never_create_identification() {
    let mut spec = singular();
    spec.inverse = Some(InversePolicy::Ridge(1.));
    spec.cholesky = Some(CholeskyPolicy::Jitter(0.5));
    let fit = matrix_diagnostics(&spec).unwrap();
    assert_eq!(fit.rank, 1);
    assert!(fit.condition.is_none());
    close(fit.ridge, 1.);
    close(fit.jitter, 0.5);
    let inverse = fit.inverse.unwrap();
    row(&inverse[0], &[0.8333333333333333, -0.3333333333333333]);
    row(&inverse[1], &[-0.3333333333333333, 0.3333333333333333]);
    let factor = fit.cholesky.unwrap();
    row(&factor[0], &[1.224744871391589, 0.]);
    row(&factor[1], &[1.6329931618554523, 1.3540064007726598]);
    spec.rhs = Some(vec![1., 3.]);
    assert!(matrix_diagnostics(&spec).is_err());
}
#[test]
fn rectangular_truncation_zero_rank_and_invalid_policies() {
    let mut spec = MatrixDiagnosticsSpec {
        matrix: vec![vec![1., 0., 0.], vec![0., 2., 0.]],
        inverse: Some(InversePolicy::Pseudo),
        ..Default::default()
    };
    let fit = matrix_diagnostics(&spec).unwrap();
    close(fit.condition.unwrap(), 2.);
    let inv = fit.inverse.unwrap();
    row(&inv[0], &[1., 0.]);
    row(&inv[1], &[0., 0.5]);
    row(&inv[2], &[0., 0.]);
    spec.relative_cutoff = Some(0.5);
    let fit = matrix_diagnostics(&spec).unwrap();
    assert_eq!(fit.rank, 1);
    close(fit.truncation, 0.5);
    row(&fit.inverse.unwrap()[0], &[0., 0.]);
    spec.matrix = vec![vec![0., 0.], vec![0., 0.]];
    let zero = matrix_diagnostics(&spec).unwrap();
    assert_eq!(zero.rank, 0);
    close(zero.inverse_residual.unwrap(), 0.);
    for amount in [0., -1., f64::INFINITY, f64::NAN] {
        let mut bad = singular();
        bad.inverse = Some(InversePolicy::Ridge(amount));
        assert!(matrix_diagnostics(&bad).is_err());
        bad.inverse = None;
        bad.cholesky = Some(CholeskyPolicy::Jitter(amount));
        assert!(matrix_diagnostics(&bad).is_err());
    }
    for matrix in [
        vec![],
        vec![vec![1.], vec![]],
        vec![vec![f64::NAN]],
        vec![vec![1.; 1024]; 1024],
    ] {
        spec.matrix = matrix;
        assert!(matrix_diagnostics(&spec).is_err());
    }
}

fn exposures(method: BoundOptimizer) -> BoundedRegressionSpec {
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
        method,
        max_iterations: 500,
    }
}

#[test]
fn constrained_exposure_matches_the_kkt_solution_and_r() {
    for method in [
        BoundOptimizer::Lbfgs,
        BoundOptimizer::Bfgs,
        BoundOptimizer::ActiveSet,
        BoundOptimizer::Simplex,
    ] {
        let spec = exposures(method);
        let fit = bounded_regression(&spec).unwrap();
        close(fit.coefficients[0], 1.);
        assert!(fit.coefficients[1].abs() <= 1e-7);
        close(fit.objective, 6.);
        close(fit.gradient[0], -4.);
        row(&fit.lower_multipliers, &[0., 0.]);
        row(&fit.upper_multipliers, &[4., 0.]);
        assert!(fit.gradient[1].abs() <= 1e-7);
        assert!(fit.projected_gradient.iter().all(|v| v.abs() <= 1e-7));
        assert!(fit.iterations > 0);
        let mut exhausted = spec;
        exhausted.max_iterations = 1;
        assert!(bounded_regression(&exhausted).is_err());
    }
}
#[test]
fn scalar_minimum_accepts_endpoints_and_interior_score_roots() {
    let mut spec = BoundedRegressionSpec {
        x: vec![vec![1.], vec![1.]],
        y: vec![2., 4.],
        names: vec!["mean".into()],
        initial: vec![1.],
        bounds: Some(vec![ParameterBound {
            lower: Some(0.),
            upper: Some(4.),
        }]),
        method: BoundOptimizer::Scalar,
        max_iterations: 100,
    };
    close(bounded_regression(&spec).unwrap().coefficients[0], 3.);
    spec.y = vec![-2., -1.];
    let lower = bounded_regression(&spec).unwrap();
    close(lower.coefficients[0], 0.);
    row(&lower.lower_multipliers, &[3.]);
    row(&lower.upper_multipliers, &[0.]);
    spec.y = vec![5., 6.];
    let upper = bounded_regression(&spec).unwrap();
    close(upper.coefficients[0], 4.);
    row(&upper.lower_multipliers, &[0.]);
    row(&upper.upper_multipliers, &[3.]);
    spec.bounds = None;
    assert!(bounded_regression(&spec).is_err());
}

fn two_limits() -> BoundedRegressionSpec {
    BoundedRegressionSpec {
        x: vec![vec![1., 0.], vec![0., 1.], vec![1., 1.]],
        y: vec![-3., 4., 3.],
        names: vec!["floor".into(), "cap".into()],
        initial: vec![0.5, 0.5],
        bounds: Some(vec![
            ParameterBound {
                lower: Some(0.),
                upper: None,
            },
            ParameterBound {
                lower: None,
                upper: Some(1.),
            },
        ]),
        method: BoundOptimizer::ActiveSet,
        max_iterations: 10,
    }
}

#[test]
fn active_face_checks_both_sides_with_correlated_exposures() {
    let mut spec = two_limits();
    let fit = bounded_regression(&spec).unwrap();
    row(&fit.coefficients, &[0., 1.]);
    row(&fit.fitted, &[0., 1., 1.]);
    row(&fit.residuals, &[-3., 3., 2.]);
    close(fit.objective, 11.);
    row(&fit.gradient, &[1., -5.]);
    row(&fit.lower_multipliers, &[1., 0.]);
    row(&fit.upper_multipliers, &[0., 5.]);
    row(&fit.projected_gradient, &[0., 0.]);
    spec.max_iterations = 1;
    let error = bounded_regression(&spec).unwrap_err().to_string();
    assert!(error.contains("active-set iteration limit"));
}

#[test]
fn wrong_sign_releases_the_first_blocking_limit() {
    let mut spec = two_limits();
    spec.x = vec![vec![1., 0.], vec![1., 1.]];
    spec.y = vec![-2., 4.];
    spec.initial = vec![0.1, 0.];
    let fit = bounded_regression(&spec).unwrap();
    row(&fit.coefficients, &[0.5, 1.]);
    row(&fit.fitted, &[0.5, 1.5]);
    row(&fit.residuals, &[-2.5, 2.5]);
    close(fit.objective, 6.25);
    row(&fit.gradient, &[0., -2.5]);
    row(&fit.lower_multipliers, &[0., 0.]);
    row(&fit.upper_multipliers, &[0., 2.5]);
    row(&fit.projected_gradient, &[0., 0.]);
}

#[test]
fn scaled_free_face_retains_the_smaller_exposure_and_rejects_rank_loss() {
    let mut spec = two_limits();
    spec.x = vec![vec![1e8, 0.], vec![0., 1.], vec![0., 1.]];
    spec.y = vec![2e8, -3., -1.];
    let fit = bounded_regression(&spec).unwrap();
    row(&fit.coefficients, &[2., -2.]);
    row(&fit.lower_multipliers, &[0., 0.]);
    row(&fit.upper_multipliers, &[0., 0.]);
    close(fit.objective, 1.);
    spec.x = vec![vec![1., 2.], vec![2., 4.], vec![1., 2.]];
    assert!(bounded_regression(&spec).is_err());
    spec.x = vec![vec![1., 0.], vec![1., 1.], vec![1., 2.]];
    spec.max_iterations = usize::MAX;
    assert!(bounded_regression(&spec).is_err());
}

#[test]
fn nonlinear_stationarity_does_not_satisfy_an_equilibrium_equation() {
    use ModelOp::{Add, Constant, Current, Mul};
    for solver in [SteadySolver::TrustRegion, SteadySolver::Newton] {
        let spec = ModelSpec {
            solver,
            variables: vec![ModelVariable {
                name: "q".into(),
                initial: 0.,
                ..Default::default()
            }],
            equations: vec![ModelEquation {
                label: "clearing".into(),
                residual: vec![
                    Current("q".into()),
                    Current("q".into()),
                    Mul,
                    Constant(1.),
                    Add,
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        let error = steady_state(&spec).unwrap_err().to_string();
        assert!(
            error.contains("stationary non-root") && error.contains("clearing"),
            "{error}"
        );
    }
}

#[test]
fn structural_sqp_resolves_the_same_correlated_floor_and_cap() {
    use ModelOp::{Add, Constant, Current, Mul, Pow, Sub};
    let spec = MinimumSpec {
        variables: vec!["floor".into(), "cap".into()],
        initial: vec![0.5, 0.5],
        objective: vec![
            Current("floor".into()),
            Constant(3.),
            Add,
            Pow(2.),
            Current("cap".into()),
            Constant(4.),
            Sub,
            Pow(2.),
            Add,
            Current("floor".into()),
            Current("cap".into()),
            Add,
            Constant(3.),
            Sub,
            Pow(2.),
            Add,
            Constant(0.5),
            Mul,
        ],
        bounds: vec![
            MinimumBound {
                variable: "floor".into(),
                lower: Some(0.),
                upper: None,
            },
            MinimumBound {
                variable: "cap".into(),
                lower: None,
                upper: Some(1.),
            },
        ],
        ..Default::default()
    };
    let fit = constrained_minimum(&spec).unwrap();
    assert!(fit.levels[0].abs() <= 1e-8);
    assert!((fit.levels[1] - 1.).abs() <= 1e-8);
    assert!((fit.lower_multipliers[0] - 1.).abs() <= 1e-8);
    assert!((fit.upper_multipliers[1] - 5.).abs() <= 1e-8);
    close(fit.lower_multipliers[1], 0.);
    close(fit.upper_multipliers[0], 0.);
    assert!(fit.feasibility <= 1e-8);
    assert!(fit.complementarity <= 1e-8);
    assert!(fit.max_error <= 1e-8);
    assert!(fit.stationarity.iter().all(|score| score.abs() <= 1e-8));
}
#[test]
fn transforms_cover_open_tails_near_endpoints_and_the_free_line() {
    let mut spec = BoundedRegressionSpec {
        x: vec![
            vec![1., 0., 0., 0.],
            vec![0., 1., 0., 0.],
            vec![0., 0., 1., 0.],
            vec![0., 0., 0., 1.],
        ],
        y: vec![0.5, 0.2, 1.4, 0.2],
        names: ["a", "b", "c", "d"].map(String::from).to_vec(),
        initial: vec![0.999999, 0.3, 1.5, 0.3],
        bounds: Some(vec![
            ParameterBound {
                lower: Some(-1.),
                upper: Some(1.),
            },
            ParameterBound {
                lower: Some(0.),
                upper: None,
            },
            ParameterBound {
                lower: None,
                upper: Some(2.),
            },
            ParameterBound::default(),
        ]),
        method: BoundOptimizer::Lbfgs,
        max_iterations: 20,
    };
    let fit = bounded_regression(&spec).unwrap();
    row(
        &fit.unconstrained,
        &[
            14.508657238495339,
            -1.203972804325936,
            -std::f64::consts::LN_2,
            0.3,
        ],
    );
    row(&fit.decoded, &[0.999999, 0.3, 1.5, 0.3]);
    row(&fit.derivatives, &[9.999995000287555e-7, 0.3, -0.5, 1.]);
    close(fit.log_jacobian, -15.712631042821524);
    row(&fit.coefficients, &[0.5, 0.2, 1.4, 0.2]);
    spec.initial[0] = 1.;
    assert!(bounded_regression(&spec).is_err());
    spec.initial[0] = 0.;
    spec.x[3] = vec![1., 0., 0., 0.];
    assert!(bounded_regression(&spec).is_err());
}

#[test]
fn scale_of_cash_exposures_preserves_the_constrained_fit() {
    let mut spec = exposures(BoundOptimizer::Lbfgs);
    spec.x = vec![
        vec![1e10, 0.],
        vec![0., 1e10],
        vec![1e10, 0.],
        vec![0., 1e10],
    ];
    spec.y = vec![2e10, -1e10, 4e10, 1e10];
    let fit = bounded_regression(&spec).unwrap();
    row(&fit.coefficients, &[1., 0.]);
    let mut original = singular();
    original.matrix = vec![vec![1e-50, 0.], vec![0., 2e-50]];
    original.rhs = Some(vec![2e-50, 2e-50]);
    let result = matrix_diagnostics(&original).unwrap();
    close(result.condition.unwrap(), 2.);
    row(&result.solution.unwrap(), &[2., 1.]);
}

#[test]
fn strict_factorization_rejects_unequal_triangles_and_ineffective_jitter() {
    let mut spec = singular();
    spec.matrix = vec![vec![4., 0.], vec![1., 4.]];
    spec.cholesky = Some(CholeskyPolicy::Strict);
    assert!(matrix_diagnostics(&spec).is_err());
    spec.matrix = vec![vec![4., 0.], vec![0., 4.]];
    spec.cholesky = Some(CholeskyPolicy::Jitter(1e-30));
    assert!(matrix_diagnostics(&spec).is_err());
}
