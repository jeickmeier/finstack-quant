//! Benchmarks for correlated-shock transforms.
//!
//! `PsdFactor::apply` runs per timestep per path in multi-asset Monte
//! Carlo, so its cost scales with n (asset count) × paths × steps. Measures the
//! exact-triangular hot path and the pivoted dense path separately.
//! Factorization and allocation are excluded. Each timed call applies the
//! existing factor to a fixed complete shock vector.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::linalg::cholesky_correlation;
use std::hint::black_box;

#[path = "support/matrices.rs"]
mod matrices;
use matrices::symmetric;

const RHO: f64 = 0.5;

fn bench_correlation_apply(c: &mut Criterion) {
    let mut group = c.benchmark_group("correlation_factor_apply");
    for &n in &[2usize, 8, 32, 64] {
        let z: Vec<f64> = (0..n).map(|i| (i % 13) as f64 * 0.07 - 0.4).collect();
        group.bench_with_input(BenchmarkId::new("triangular", n), &n, |b, _| {
            // Equal variances leave the pivot order unchanged, so the factor
            // is lower triangular.
            let correlation = symmetric(n, |i, j| if i == j { 1.0 } else { RHO });
            let triangular =
                cholesky_correlation(&correlation, n, 1e-10).expect("valid equicorrelation matrix");
            let mut out = vec![0.0; n];
            triangular.apply(&z, &mut out).expect("matching dimensions");
            assert!(out.iter().all(|value| value.is_finite()));
            b.iter(|| {
                triangular
                    .apply(black_box(&z), &mut out)
                    .expect("matching dimensions");
                black_box(out.as_slice());
            });
        });

        group.bench_with_input(BenchmarkId::new("pivoted_dense", n), &n, |b, _| {
            // Increasing variances force pivoting, so the factor has nonzero
            // entries above the diagonal.
            let covariance = symmetric(n, |i, j| {
                let corr = if i == j { 1.0 } else { RHO };
                (1.0 + 0.01 * i as f64) * (1.0 + 0.01 * j as f64) * corr
            });
            let pivoted =
                cholesky_correlation(&covariance, n, 1e-10).expect("valid covariance matrix");
            let mut out = vec![0.0; n];
            pivoted.apply(&z, &mut out).expect("matching dimensions");
            assert!(out.iter().all(|value| value.is_finite()));
            b.iter(|| {
                pivoted
                    .apply(black_box(&z), &mut out)
                    .expect("matching dimensions");
                black_box(out.as_slice());
            });
        });
    }
    group.finish();
}

criterion_group!(benches, bench_correlation_apply);
criterion_main!(benches);
