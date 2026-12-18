//! Benchmarks for correlated-shock transforms.
//!
//! `CorrelationFactor::apply` runs per timestep per path in multi-asset Monte
//! Carlo, so its cost scales with n (asset count) × paths × steps. Measures the
//! exact-triangular hot path and the pivoted dense path separately.
//! Factorization, allocation and checked preflight are excluded. Each timed
//! call applies the existing factor to a fixed complete shock vector.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::linalg::CorrelationFactor;
use finstack_quant_core::math::linalg::cholesky_correlation;
use std::hint::black_box;

// NumPy Cholesky in fixed variance order gives each full matrix.
// The shock vectors also have binary64 controls for ordered accumulation.
#[derive(serde::Deserialize)]
struct ApplyCase {
    input: Vec<f64>,
    factor: Vec<f64>,
    output: Vec<f64>,
}

#[derive(serde::Deserialize)]
struct Panel {
    shocks: Vec<f64>,
    triangular: ApplyCase,
    pivoted: ApplyCase,
}

fn check_apply(factor: &CorrelationFactor, z: &[f64], case: &ApplyCase) {
    let matrix = factor.factor_matrix();
    assert_eq!(matrix.len(), case.factor.len());
    assert_eq!(z.len(), case.output.len());
    for (entry, &expected) in matrix.iter().zip(&case.factor) {
        assert!((entry - expected).abs() <= 1e-13);
    }
    let mut out = vec![f64::NAN; z.len()];
    factor.apply(z, &mut out).expect("valid apply preflight");
    for (&actual, &expected) in out.iter().zip(&case.output) {
        assert!(actual.is_finite());
        assert_eq!(actual, expected);
    }
}

fn bench_correlation_apply(c: &mut Criterion) {
    let mut group = c.benchmark_group("correlation_factor_apply");
    let panels: std::collections::BTreeMap<usize, Panel> =
        serde_json::from_str(include_str!("data/correlation_apply.json")).expect("shock cases");
    for &n in &[2usize, 8, 32, 64] {
        let panel = &panels[&n];
        let z = &panel.shocks;
        assert_eq!(z.len(), n);
        group.bench_with_input(BenchmarkId::new("triangular", n), &n, |b, _| {
            let triangular = cholesky_correlation(&panel.triangular.input, n, 1e-10)
                .expect("valid equicorrelation matrix");
            assert!(
                (0..n)
                    .all(|i| (i + 1..n).all(|j| { triangular.factor_matrix()[i * n + j] == 0.0 }))
            );
            check_apply(&triangular, z, &panel.triangular);
            let mut out = vec![0.0; n];
            b.iter(|| {
                triangular
                    .apply(black_box(z), &mut out)
                    .expect("matching dimensions");
                black_box(out.as_slice());
            });
        });

        group.bench_with_input(BenchmarkId::new("pivoted_dense", n), &n, |b, _| {
            let pivoted = cholesky_correlation(&panel.pivoted.input, n, 1e-10)
                .expect("valid covariance matrix");
            let matrix = pivoted.factor_matrix();
            assert!((0..n).any(|i| (i + 1..n).any(|j| matrix[i * n + j] != 0.0)));
            check_apply(&pivoted, z, &panel.pivoted);
            let mut out = vec![0.0; n];
            b.iter(|| {
                pivoted
                    .apply(black_box(z), &mut out)
                    .expect("matching dimensions");
                black_box(out.as_slice());
            });
        });
    }
    group.finish();
}

criterion_group!(benches, bench_correlation_apply);
criterion_main!(benches);
