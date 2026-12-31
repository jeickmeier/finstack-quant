//! Benchmarks for dense linear algebra kernels.
//!
//! Covers unpivoted Cholesky factorization and triangular solve, pivoted
//! correlation factorization (dense SPD and exact rank-deficient PSD),
//! symmetric eigendecomposition, Higham nearest-correlation projection, and
//! Ledoit-Wolf covariance shrinkage. Each selected case builds its input in its
//! own closure, outside the timed loop.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::linalg::{
    NearestCorrelationOpts, cholesky_decomposition, cholesky_psd, cholesky_solve,
    exact_risk_shares, ledoit_wolf_shrinkage, nearest_correlation, symmetric_eigen,
    symmetric_quadratic_form, validate_correlation_matrix,
};
use finstack_quant_core::math::random::Pcg64Rng;
use finstack_quant_core::math::scaled::ScaledFloat;
use finstack_quant_core::math::stats::{DesignOptions, PreparedDesign};
use std::hint::black_box;

#[path = "support/matrices.rs"]
mod matrices;
use matrices::symmetric;

/// Positive definite covariance: correlation `0.85^|i - j|`, rising volatilities.
fn toeplitz_covariance(n: usize) -> Vec<f64> {
    symmetric(n, |i, j| {
        let (si, sj) = (1.0 + 0.05 * i as f64, 1.0 + 0.05 * j as f64);
        0.85_f64.powi((i - j) as i32) * si * sj
    })
}

fn row_product(rows: &[f64], width: usize, i: usize, j: usize) -> f64 {
    let (left, right) = (&rows[i * width..][..width], &rows[j * width..][..width]);
    left.iter().zip(right).map(|(a, b)| a * b).sum()
}

/// Full-rank correlation: a normalized Gaussian Gram matrix plus a small ridge.
fn dense_correlation(n: usize) -> Vec<f64> {
    let mut rng = Pcg64Rng::new(7, n as u64);
    let draws: Vec<f64> = (0..n * n)
        .map(|_| rng.normal(0.0, 1.0).expect("normal draw"))
        .collect();
    let gram = symmetric(n, |i, j| {
        row_product(&draws, n, i, j) + if i == j { 0.5 } else { 0.0 }
    });
    symmetric(n, |i, j| {
        if i == j {
            1.0
        } else {
            gram[i * n + j] / (gram[i * n + i].sqrt() * gram[j * n + j].sqrt())
        }
    })
}

/// Gaussian factor loadings with every row scaled to unit length.
fn unit_loadings(rng: &mut Pcg64Rng, n: usize, rank: usize) -> Vec<f64> {
    let mut loadings: Vec<f64> = (0..n * rank)
        .map(|_| rng.normal(0.0, 1.0).expect("normal draw"))
        .collect();
    for row in loadings.chunks_exact_mut(rank) {
        let inverse_norm = 1.0 / row.iter().map(|v| v * v).sum::<f64>().sqrt();
        row.iter_mut().for_each(|v| *v *= inverse_norm);
    }
    loadings
}

/// Positive semidefinite correlation of exactly the given rank.
fn deficient_correlation(n: usize, rank: usize) -> Vec<f64> {
    let loadings = unit_loadings(&mut Pcg64Rng::new(11, n as u64), n, rank);
    symmetric(n, |i, j| {
        if i == j {
            1.0
        } else {
            row_product(&loadings, rank, i, j)
        }
    })
}

/// Three-factor correlation with noise that makes some eigenvalues negative.
fn defective_correlation(n: usize) -> Vec<f64> {
    let mut rng = Pcg64Rng::new(17, n as u64);
    let loadings = unit_loadings(&mut rng, n, 3);
    let noise = 0.18 / (n as f64).sqrt();
    symmetric(n, |i, j| {
        if i == j {
            1.0
        } else {
            let shift = noise * (2.0 * rng.uniform() - 1.0);
            (0.95 * row_product(&loadings, 3, i, j) + shift).clamp(-0.99, 0.99)
        }
    })
}

/// `t` rows of `n` returns from three common factors and specific noise.
fn factor_returns(t: usize, n: usize) -> Vec<f64> {
    let mut rng = Pcg64Rng::new(29, n as u64);
    let mut normal = |sigma: f64| rng.normal(0.0, sigma).expect("normal draw");
    let loadings: Vec<f64> = (0..n * 3).map(|_| normal(0.5)).collect();
    let mut returns = Vec::with_capacity(t * n);
    for _ in 0..t {
        let factors = [normal(0.01), normal(0.008), normal(0.006)];
        for (j, loading) in loadings.as_chunks::<3>().0.iter().enumerate() {
            let specific = normal(0.008 + 0.0004 * j as f64);
            returns.push(
                loading[0] * factors[0]
                    + loading[1] * factors[1]
                    + loading[2] * factors[2]
                    + specific,
            );
        }
    }
    returns
}

fn bench_cholesky_decomposition(c: &mut Criterion) {
    let mut group = c.benchmark_group("cholesky_decomposition");

    for n in [5usize, 20, 50] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("n_{n}")),
            &n,
            |b, &n| {
                let a = toeplitz_covariance(n);
                let l = cholesky_decomposition(&a, n).expect("cholesky_decomposition");
                assert_eq!(l.len(), n * n);
                drop(l);
                b.iter(|| {
                    black_box(
                        cholesky_decomposition(black_box(a.as_slice()), black_box(n))
                            .expect("cholesky_decomposition"),
                    )
                });
            },
        );
    }

    group.finish();
}

fn bench_cholesky_solve(c: &mut Criterion) {
    let mut group = c.benchmark_group("cholesky_solve");

    for n in [5usize, 20, 50] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("n_{n}")),
            &n,
            |b, &n| {
                let a = toeplitz_covariance(n);
                let chol = cholesky_decomposition(&a, n).expect("cholesky");
                let rhs: Vec<f64> = (0..n).map(|i| ((i % 11) as f64 - 5.0) * 0.25).collect();
                let mut x = vec![0.0; n];
                b.iter(|| {
                    cholesky_solve(
                        black_box(chol.as_slice()),
                        black_box(rhs.as_slice()),
                        &mut x,
                    )
                    .expect("cholesky_solve");
                    black_box(x.as_slice());
                });
            },
        );
    }

    group.finish();
}

fn bench_cholesky_psd(c: &mut Criterion) {
    let mut group = c.benchmark_group("cholesky_psd");
    const PIVOT_TOL: f64 = 1e-10;

    for n in [8usize, 32, 64] {
        group.bench_with_input(BenchmarkId::new("dense", n), &n, |b, &n| {
            let corr = dense_correlation(n);
            validate_correlation_matrix(&corr, n, 1e-10).expect("valid dense correlation");
            b.iter(|| {
                black_box(
                    cholesky_psd(
                        black_box(corr.as_slice()),
                        black_box(n),
                        black_box(PIVOT_TOL),
                    )
                    .expect("cholesky_psd"),
                )
            });
        });

        group.bench_with_input(BenchmarkId::new("rank_deficient", n), &n, |b, &n| {
            let corr = deficient_correlation(n, n / 2);
            validate_correlation_matrix(&corr, n, 1e-10).expect("valid PSD correlation");
            b.iter(|| {
                black_box(
                    cholesky_psd(
                        black_box(corr.as_slice()),
                        black_box(n),
                        black_box(PIVOT_TOL),
                    )
                    .expect("rank_deficient chol"),
                )
            });
        });
    }

    group.finish();
}

fn bench_symmetric_eigen(c: &mut Criterion) {
    let mut group = c.benchmark_group("symmetric_eigen");

    for n in [8usize, 32, 128] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("n_{n}")),
            &n,
            |b, &n| {
                let a = toeplitz_covariance(n);
                let (vals, vecs) =
                    symmetric_eigen(&a, n, f64::EPSILON, 1000).expect("symmetric_eigen");
                assert_eq!(vals.len(), n);
                assert_eq!(vecs.len(), n * n);
                drop((vals, vecs));
                b.iter(|| {
                    black_box(
                        symmetric_eigen(black_box(a.as_slice()), black_box(n), f64::EPSILON, 1000)
                            .expect("symmetric_eigen"),
                    )
                });
            },
        );
    }

    group.finish();
}

fn bench_nearest_correlation(c: &mut Criterion) {
    let mut group = c.benchmark_group("nearest_correlation");

    for n in [8usize, 32, 64] {
        group.bench_with_input(BenchmarkId::new("psd_defect", n), &n, |b, &n| {
            let input = defective_correlation(n);
            assert!(
                validate_correlation_matrix(&input, n, 1e-10).is_err(),
                "n={n}: input must fail correlation validation to exercise Higham loop"
            );
            let (eigs, _) = symmetric_eigen(&input, n, f64::EPSILON, 1000).expect("input eigen");
            let min_eig = eigs.iter().copied().fold(f64::INFINITY, f64::min);
            assert!(
                min_eig < -1e-3,
                "n={n}: min eigenvalue {min_eig} must be genuinely negative"
            );
            let opts = NearestCorrelationOpts::new(1e-12, 200, f64::EPSILON, 1000, 1e-10, 10.0)
                .expect("valid controls");
            b.iter(|| {
                black_box(
                    nearest_correlation(black_box(input.as_slice()), black_box(n), black_box(opts))
                        .expect("nearest_correlation"),
                )
            });
        });
    }

    group.finish();
}

fn bench_ledoit_wolf_shrinkage(c: &mut Criterion) {
    let mut group = c.benchmark_group("ledoit_wolf_shrinkage");

    for (label, t, n) in [
        ("252x10", 252usize, 10usize),
        ("252x50", 252, 50),
        ("252x100", 252, 100),
    ] {
        group.bench_function(label, |b| {
            let obs = factor_returns(t, n);
            assert_eq!(obs.len(), t * n);
            let res = ledoit_wolf_shrinkage(&obs, t, n).expect("ledoit_wolf_shrinkage");
            assert_eq!(res.covariance.len(), n * n);
            drop(res);
            b.iter(|| {
                black_box(
                    ledoit_wolf_shrinkage(black_box(obs.as_slice()), black_box(t), black_box(n))
                        .expect("ledoit_wolf_shrinkage"),
                )
            });
        });
    }

    group.finish();
}

fn bench_quadratic(c: &mut Criterion) {
    let mut group = c.benchmark_group("remediation_quadratic");
    let mut matrix = [1.0; 4096];
    for entry in matrix.iter_mut().step_by(65) {
        *entry = 2.0;
    }
    group.bench_function("ordinary_64", |b| {
        let scores = [1.0; 64];
        b.iter(|| {
            symmetric_quadratic_form(black_box(&matrix), black_box(&scores)).expect("quadratic")
        });
    });
    group.bench_function("exact_64", |b| {
        let scores = [ScaledFloat::new(1.0); 64];
        b.iter(|| {
            exact_risk_shares(black_box(&matrix), black_box(&scores))
                .expect("exact")
                .expect("positive")
        });
    });
    group.bench_function("cancellation", |b| {
        // The two large scores cancel and leave a net score of one.
        b.iter(|| {
            symmetric_quadratic_form(black_box(&[1.0; 9]), black_box(&[1.0e16, 1.0, -1.0e16]))
                .expect("hedge")
        });
    });
    group.bench_function("exact_extreme", |b| {
        // Opposite scores at the upper exponent limit cancel.
        let scores = [
            ScaledFloat::normalize(0.5, 4096),
            ScaledFloat::new(1.0),
            ScaledFloat::normalize(-0.5, 4096),
        ];
        b.iter(|| {
            exact_risk_shares(black_box(&[1.0; 9]), black_box(&scores))
                .expect("exact")
                .expect("positive")
        });
    });
    group.bench_function("reject_exponent", |b| {
        let scores = [ScaledFloat::normalize(0.5, 4097)];
        b.iter(|| exact_risk_shares(black_box(&[1.0]), black_box(&scores)));
    });
    group.finish();
}

fn bench_prepared_design(c: &mut Criterion) {
    let mut group = c.benchmark_group("remediation_design");
    // Regression on a binary indicator, with one response near zero and the
    // same response shifted to 1e15.
    let x = [0.0, 0.0, 1.0, 1.0].repeat(63);
    let design = PreparedDesign::new(&x, 252, 1, None, DesignOptions::default()).expect("design");
    let y = [1.0, -1.0, 3.0, 1.0].repeat(63);
    let shifted = [
        1_000_000_000_000_001.0,
        999_999_999_999_999.0,
        1_000_000_000_000_003.0,
        1_000_000_000_000_001.0,
    ]
    .repeat(63);
    group.bench_function("project_shifted", |b| {
        b.iter(|| {
            design
                .project_residuals(black_box(&shifted))
                .expect("projection")
        });
    });
    group.bench_function("solve_two_responses", |b| {
        b.iter(|| {
            (
                design.solve(black_box(&y)).expect("solve"),
                design.solve(black_box(&shifted)).expect("shifted solve"),
            )
        });
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_quadratic,
    bench_prepared_design,
    bench_cholesky_decomposition,
    bench_cholesky_solve,
    bench_cholesky_psd,
    bench_symmetric_eigen,
    bench_nearest_correlation,
    bench_ledoit_wolf_shrinkage,
);
criterion_main!(benches);
