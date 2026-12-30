//! Bounded estimation, checked matrix operations and nonlinear forecasts.
//! Fixed comparison values are documented under tests/golden/numerics.md
//! and tests/golden/expectations.md. Keep input construction outside timing.

use criterion::Criterion;
use finstack_quant_econ::{
    BoundOptimizer, BoundedRegressionSpec, CholeskyPolicy, ExpectationSpec, ForecastLaw,
    ForecastMoment, InversePolicy, MatrixDiagnosticsSpec, ParameterBound, bounded_regression,
    expectation, matrix_diagnostics,
};
use std::{hint::black_box, time::Duration};

pub(super) fn studies(c: &mut Criterion) {
    let mut group = c.benchmark_group("shared");
    group
        .sample_size(20)
        .warm_up_time(Duration::from_millis(300))
        .measurement_time(Duration::from_secs(1));
    let matrix = MatrixDiagnosticsSpec {
        matrix: vec![vec![4., 2.], vec![2., 2.]],
        rhs: Some(vec![10., 6.]),
        inverse: Some(InversePolicy::Strict),
        cholesky: Some(CholeskyPolicy::Strict),
        ..Default::default()
    };
    let fit = matrix_diagnostics(&matrix).expect("positive definite");
    assert_eq!(fit.rank, 2);
    assert!(fit.residual.is_some_and(|r| r.abs() <= 2e-12));
    eprintln!(
        "matrix workspace {} bytes, solve {:?}, inverse {:?}, Cholesky {:?}",
        fit.workspace_bytes, fit.residual, fit.inverse_residual, fit.cholesky_residual
    );
    group.bench_function("matrix", |b| {
        b.iter(|| matrix_diagnostics(black_box(&matrix)).expect("positive definite"))
    });

    let spec = BoundedRegressionSpec {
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
        method: BoundOptimizer::Lbfgs,
        max_iterations: 500,
    };
    let fit = bounded_regression(&spec).expect("bounded exposure");
    assert!((fit.objective - 6.).abs() <= 2e-12);
    assert!(fit.projected_gradient.iter().all(|v| v.abs() <= 1e-7));
    eprintln!(
        "projected gradient {:?}, iterations {}",
        fit.projected_gradient, fit.iterations
    );
    group.bench_function("bounded", |b| {
        b.iter(|| bounded_regression(black_box(&spec)).expect("bounded exposure"))
    });

    let law = ExpectationSpec {
        law: ForecastLaw::Normal {
            mean: vec![0., 0.],
            covariance: vec![vec![4., 1.], vec![1., 1.]],
        },
        terms: vec![
            ForecastMoment {
                powers: vec![1, 1],
                tilt: None,
            },
            ForecastMoment {
                powers: vec![4, 0],
                tilt: None,
            },
        ],
        order: 5,
        tolerance: Some(1e-10),
    };
    let fit = expectation(&law).expect("Gaussian moments");
    assert!((fit.values[0] - 1.).abs() <= 1e-12);
    assert!((fit.values[1] - 48.).abs() <= 1e-11);
    eprintln!("{} nodes, successive changes {:?}", fit.nodes, fit.changes);
    group.bench_function("moments", |b| {
        b.iter(|| expectation(black_box(&law)).expect("Gaussian moments"))
    });
    group.finish();
}
