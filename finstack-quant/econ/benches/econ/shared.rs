//! Bounded estimation, matrix operations with diagnostics and nonlinear forecasts.

use criterion::Criterion;
use finstack_quant_econ::{
    BoundOptimizer, BoundedRegressionSpec, CholeskyPolicy, ExpectationSpec, ForecastLaw,
    ForecastMoment, GeneratorBatchSpec, GeneratorDesign, GeneratorSource, GeneratorSpec,
    InversePolicy, MatrixDiagnosticsSpec, ParameterBound, bounded_regression, expectation,
    generate_batch, matrix_diagnostics,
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
    group.bench_function("bounded", |b| {
        b.iter(|| bounded_regression(black_box(&spec)).expect("bounded exposure"))
    });

    let active = BoundedRegressionSpec {
        method: BoundOptimizer::ActiveSet,
        ..spec
    };
    group.bench_function("active_set", |b| {
        b.iter(|| bounded_regression(black_box(&active)).expect("active face"))
    });

    let batch = GeneratorBatchSpec {
        sample: GeneratorSpec {
            design: GeneratorDesign::Hac { rho: 0.5 },
            observations: 64,
            burn_in: 1,
            mask: None,
            source: GeneratorSource::Seeded {
                seed: "18446744073709551615".into(),
                replicate: 1_234_567,
            },
        },
        replications: 64,
        chunk_size: 32,
    };
    group.bench_function("batch_64x64", |b| {
        b.iter(|| generate_batch(black_box(&batch)).expect("indexed batch"))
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
    group.bench_function("moments", |b| {
        b.iter(|| expectation(black_box(&law)).expect("Gaussian moments"))
    });
    group.finish();
}
