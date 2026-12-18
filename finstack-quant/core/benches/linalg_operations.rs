//! Checked benchmarks for dense linear algebra kernels.
//!
//! Covers unpivoted Cholesky factorization and triangular solve, pivoted
//! correlation factorization (dense SPD and exact rank-deficient PSD),
//! symmetric eigendecomposition, Higham nearest-correlation projection, and
//! Ledoit-Wolf covariance shrinkage. Fixture construction and preflight checks
//! run inside each selected Criterion case closure before timing.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::linalg::{
    NearestCorrelationOpts, cholesky_correlation, cholesky_decomposition, cholesky_solve,
    ledoit_wolf_shrinkage, nearest_correlation, symmetric_eigen, validate_correlation_matrix,
    validate_covariance_matrix,
};
use std::collections::BTreeMap;
use std::hint::black_box;

// Fixed row-major inputs and results from NumPy LAPACK and an independent
// dual solution of the nearest-correlation problem. See data/README.md.
#[derive(serde::Deserialize)]
struct Case {
    input: Vec<f64>,
    expected: Vec<f64>,
}

fn case(label: &str, n: usize) -> Case {
    let data = match label {
        "ledoit" => include_str!("data/linear_ledoit.json"),
        "dense" | "deficient" | "nearest" => include_str!("data/linear_correlation.json"),
        _ => include_str!("data/linear.json"),
    };
    let mut cases: BTreeMap<String, Case> =
        serde_json::from_str(data).expect("linear algebra panels");
    cases.remove(&format!("{label}_{n}")).expect("matrix case")
}

fn check_entries(actual: &[f64], expected: &[f64], tol: f64) {
    assert_eq!(actual.len(), expected.len());
    for (i, (&value, &reference)) in actual.iter().zip(expected).enumerate() {
        assert!(
            (value - reference).abs() < tol,
            "entry {i}, got {value}, expected {reference}"
        );
    }
}

fn bench_cholesky_decomposition(c: &mut Criterion) {
    let mut group = c.benchmark_group("cholesky_decomposition");

    for n in [5usize, 20, 50] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("n_{n}")),
            &n,
            |b, &n| {
                let Case { input: a, expected } = case("decomposition", n);
                let l = cholesky_decomposition(&a, n).expect("cholesky_decomposition");
                assert_eq!(l.len(), n * n);
                for i in 0..n {
                    for j in (i + 1)..n {
                        assert_eq!(l[i * n + j], 0.0);
                    }
                }
                check_entries(&l, &expected, 1e-12);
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
                let Case { input: a, expected } = case("decomposition", n);
                let chol = cholesky_decomposition(&a, n).expect("cholesky");
                check_entries(&chol, &expected, 1e-12);
                let Case {
                    input: rhs,
                    expected: solution,
                } = case("solve", n);
                let mut x = vec![0.0; n];
                cholesky_solve(&chol, &rhs, &mut x).expect("cholesky_solve");
                check_entries(&x, &solution, 1e-12);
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

fn bench_cholesky_correlation(c: &mut Criterion) {
    let mut group = c.benchmark_group("cholesky_correlation");
    const PIVOT_TOL: f64 = 1e-10;

    for (n, rank) in [(8usize, 4usize), (32, 16), (64, 32)] {
        group.bench_with_input(BenchmarkId::new("dense", n), &n, |b, &n| {
            let Case {
                input: corr,
                expected,
            } = case("dense", n);
            validate_correlation_matrix(&corr, n).expect("valid dense correlation");
            let factor = cholesky_correlation(&corr, n, PIVOT_TOL).expect("cholesky_correlation");
            let l = factor.factor_matrix();
            let active_cols = (0..n)
                .filter(|&k| (0..n).any(|i| l[i * n + k].abs() > 1e-12))
                .count();
            assert_eq!(active_cols, n);
            check_entries(l, &expected, 1e-12);
            drop(factor);
            b.iter(|| {
                black_box(
                    cholesky_correlation(
                        black_box(corr.as_slice()),
                        black_box(n),
                        black_box(PIVOT_TOL),
                    )
                    .expect("cholesky_correlation"),
                )
            });
        });

        group.bench_with_input(BenchmarkId::new("rank_deficient", n), &n, |b, &n| {
            let Case {
                input: corr,
                expected,
            } = case("deficient", n);
            validate_correlation_matrix(&corr, n).expect("valid PSD correlation");
            let factor = cholesky_correlation(&corr, n, PIVOT_TOL).expect("rank_deficient chol");
            let l = factor.factor_matrix();
            let active_cols = (0..n)
                .filter(|&k| (0..n).any(|i| l[i * n + k].abs() > 1e-12))
                .count();
            assert_eq!(
                active_cols, rank,
                "rank_deficient n={n}: expected rank {rank}"
            );
            check_entries(l, &expected, 1e-12);
            drop(factor);
            b.iter(|| {
                black_box(
                    cholesky_correlation(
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

    for n in [8usize, 32] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("n_{n}")),
            &n,
            |b, &n| {
                let Case { input: a, expected } = case("eigen", n);
                let (vals, vecs) = symmetric_eigen(&a, n).expect("symmetric_eigen");
                assert_eq!(vals.len(), n);
                assert_eq!(vecs.len(), n * n);
                // Eigenvector order and sign are free. Match each distinct
                // eigenvalue exactly once, then require a whole reference
                // column in either of its two tabulated orientations.
                let (values, columns) = expected.split_at(n);
                let (positive, negative) = columns.split_at(n * n);
                assert_eq!(negative.len(), n * n);
                for (index, &expected_value) in values.iter().enumerate() {
                    let mut matches = vals
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| (**v - expected_value).abs() < 1e-12);
                    let (k, _) = matches.next().expect("missing eigenvalue");
                    assert!(matches.next().is_none());
                    assert!(
                        [positive, negative].into_iter().any(|reference| {
                            (0..n)
                                .all(|i| (vecs[i * n + k] - reference[i * n + index]).abs() < 1e-12)
                        }),
                        "unexpected eigenvector for {expected_value}"
                    );
                }
                drop((vals, vecs));
                b.iter(|| {
                    black_box(
                        symmetric_eigen(black_box(a.as_slice()), black_box(n))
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

    for n in [8usize, 32] {
        group.bench_with_input(BenchmarkId::new("psd_defect", n), &n, |b, &n| {
            let Case { input, expected } = case("nearest", n);
            assert!(
                validate_correlation_matrix(&input, n).is_err(),
                "n={n}: input must fail correlation validation to exercise Higham loop"
            );
            let (eigs, _) = symmetric_eigen(&input, n).expect("input eigen");
            let min_eig = eigs.iter().copied().fold(f64::INFINITY, f64::min);
            assert!(
                min_eig < -1e-3,
                "n={n}: min eigenvalue {min_eig} must be genuinely negative"
            );
            assert!((min_eig - expected[0]).abs() < 1e-12);
            let opts = NearestCorrelationOpts::default();
            let repaired = nearest_correlation(&input, n, opts).expect("nearest_correlation");
            validate_correlation_matrix(&repaired, n).expect("repaired correlation valid");
            for i in 0..n {
                assert!((repaired[i * n + i] - 1.0).abs() < 1e-12);
            }
            // The production stopping rule is relative Frobenius error of 1e-10.
            check_entries(&repaired, &expected[1..], 1e-9);
            drop(repaired);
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

    for (label, t, n) in [("252x10", 252usize, 10usize), ("252x50", 252, 50)] {
        group.bench_function(label, |b| {
            let Case {
                input: obs,
                expected,
            } = case("ledoit", n);
            assert_eq!(obs.len(), t * n);
            let res = ledoit_wolf_shrinkage(&obs, t, n).expect("ledoit_wolf_shrinkage");
            assert_eq!(res.covariance.len(), n * n);
            assert!(
                res.shrinkage.is_finite() && res.shrinkage > 0.0 && res.shrinkage < 1.0,
                "{label}: shrinkage={}",
                res.shrinkage
            );
            validate_covariance_matrix(&res.covariance, n).expect("valid shrunk covariance");
            assert!((res.shrinkage - expected[0]).abs() < 1e-12);
            check_entries(&res.covariance, &expected[1..], 1e-15);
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

criterion_group!(
    benches,
    bench_cholesky_decomposition,
    bench_cholesky_solve,
    bench_cholesky_correlation,
    bench_symmetric_eigen,
    bench_nearest_correlation,
    bench_ledoit_wolf_shrinkage,
);
criterion_main!(benches);
