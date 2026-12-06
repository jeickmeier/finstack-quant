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
use finstack_quant_core::math::random::Pcg64Rng;
use std::hint::black_box;

fn spd_toeplitz_matrix(n: usize) -> Vec<f64> {
    let mut a = vec![0.0; n * n];
    for i in 0..n {
        let si = 1.0 + 0.05 * i as f64;
        for j in 0..=i {
            let sj = 1.0 + 0.05 * j as f64;
            let val = 0.85_f64.powi((i - j) as i32) * si * sj;
            a[i * n + j] = val;
            a[j * n + i] = val;
        }
    }
    a
}

fn dense_spd_correlation(n: usize) -> Vec<f64> {
    let mut rng = Pcg64Rng::new(7, n as u64);
    let mut f = vec![0.0; n * n];
    for v in &mut f {
        *v = rng.normal(0.0, 1.0).expect("normal");
    }
    let mut g = vec![0.0; n * n];
    for i in 0..n {
        for j in 0..=i {
            let mut dot = 0.0;
            for k in 0..n {
                dot += f[i * n + k] * f[j * n + k];
            }
            if i == j {
                dot += 0.5;
            }
            g[i * n + j] = dot;
            g[j * n + i] = dot;
        }
    }
    let mut c = vec![0.0; n * n];
    for i in 0..n {
        c[i * n + i] = 1.0;
        let di = g[i * n + i].sqrt();
        for j in 0..i {
            let dj = g[j * n + j].sqrt();
            let val = g[i * n + j] / (di * dj);
            c[i * n + j] = val;
            c[j * n + i] = val;
        }
    }
    c
}

fn rank_deficient_correlation(n: usize, rank: usize) -> Vec<f64> {
    let mut rng = Pcg64Rng::new(11, n as u64);
    let mut b = vec![0.0; n * rank];
    for i in 0..n {
        let mut norm_sq = 0.0;
        for k in 0..rank {
            let v = rng.normal(0.0, 1.0).expect("normal");
            b[i * rank + k] = v;
            norm_sq += v * v;
        }
        let inv_norm = 1.0 / norm_sq.sqrt();
        for k in 0..rank {
            b[i * rank + k] *= inv_norm;
        }
    }
    let mut c = vec![0.0; n * n];
    for i in 0..n {
        c[i * n + i] = 1.0;
        for j in 0..i {
            let mut dot = 0.0;
            for k in 0..rank {
                dot += b[i * rank + k] * b[j * rank + k];
            }
            c[i * n + j] = dot;
            c[j * n + i] = dot;
        }
    }
    c
}

fn perturbed_psd_defect_correlation(n: usize) -> Vec<f64> {
    let rank = 3;
    let mut rng = Pcg64Rng::new(17, n as u64);
    let mut b = vec![0.0; n * rank];
    for i in 0..n {
        let mut norm_sq = 0.0;
        for k in 0..rank {
            let v = rng.normal(0.0, 1.0).expect("normal");
            b[i * rank + k] = v;
            norm_sq += v * v;
        }
        let inv_norm = 1.0 / norm_sq.sqrt();
        for k in 0..rank {
            b[i * rank + k] *= inv_norm;
        }
    }
    let eps_scale = 0.18 / (n as f64).sqrt();
    let mut a = vec![0.0; n * n];
    for i in 0..n {
        a[i * n + i] = 1.0;
        for j in 0..i {
            let mut dot = 0.0;
            for k in 0..rank {
                dot += b[i * rank + k] * b[j * rank + k];
            }
            let pert = eps_scale * (2.0 * rng.uniform() - 1.0);
            let val = (0.95 * dot + pert).clamp(-0.99, 0.99);
            a[i * n + j] = val;
            a[j * n + i] = val;
        }
    }
    a
}

fn max_gram_error(l: &[f64], target: &[f64], n: usize) -> f64 {
    let mut max_err = 0.0_f64;
    for i in 0..n {
        for j in 0..n {
            let mut sum = 0.0;
            for k in 0..n {
                sum += l[i * n + k] * l[j * n + k];
            }
            max_err = max_err.max((sum - target[i * n + j]).abs());
        }
    }
    max_err
}

fn bench_cholesky_decomposition(c: &mut Criterion) {
    let mut group = c.benchmark_group("cholesky_decomposition");

    for n in [5usize, 20, 50] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("n_{n}")),
            &n,
            |b, &n| {
                let a = spd_toeplitz_matrix(n);
                let l = cholesky_decomposition(&a, n).expect("cholesky_decomposition");
                assert_eq!(l.len(), n * n);
                for i in 0..n {
                    for j in (i + 1)..n {
                        assert_eq!(l[i * n + j], 0.0);
                    }
                }
                let err = max_gram_error(&l, &a, n);
                assert!(err < 1e-11, "n={n}: max |L L^T - A|={err}");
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
                let a = spd_toeplitz_matrix(n);
                let chol = cholesky_decomposition(&a, n).expect("cholesky");
                let rhs: Vec<f64> = (0..n).map(|i| ((i % 11) as f64 - 5.0) * 0.25).collect();
                let mut x = vec![0.0; n];
                cholesky_solve(&chol, &rhs, &mut x).expect("cholesky_solve");
                let mut max_res = 0.0_f64;
                for i in 0..n {
                    let ax: f64 = (0..n).map(|j| a[i * n + j] * x[j]).sum();
                    max_res = max_res.max((ax - rhs[i]).abs());
                }
                assert!(max_res < 1e-11, "n={n}: max |Ax - b|={max_res}");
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

    for n in [8usize, 32, 64] {
        group.bench_with_input(BenchmarkId::new("dense", n), &n, |b, &n| {
            let corr = dense_spd_correlation(n);
            validate_correlation_matrix(&corr, n).expect("valid dense correlation");
            let factor = cholesky_correlation(&corr, n, PIVOT_TOL).expect("cholesky_correlation");
            let l = factor.factor_matrix();
            let active_cols = (0..n)
                .filter(|&k| (0..n).any(|i| l[i * n + k].abs() > 1e-12))
                .count();
            assert_eq!(active_cols, n);
            let err = max_gram_error(l, &corr, n);
            assert!(err < 1e-10, "dense n={n}: max |L L^T - C|={err}");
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
            let rank = n / 2;
            let corr = rank_deficient_correlation(n, rank);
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
            let err = max_gram_error(l, &corr, n);
            assert!(err < 1e-10, "rank_deficient n={n}: max |L L^T - C|={err}");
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
                let a = spd_toeplitz_matrix(n);
                let (vals, vecs) = symmetric_eigen(&a, n).expect("symmetric_eigen");
                assert_eq!(vals.len(), n);
                assert_eq!(vecs.len(), n * n);
                let trace: f64 = (0..n).map(|i| a[i * n + i]).sum();
                let eig_sum: f64 = vals.iter().sum();
                assert!((eig_sum - trace).abs() < 1e-11, "trace mismatch");
                let mut max_err = 0.0_f64;
                for k in 0..n {
                    let lambda = vals[k];
                    for i in 0..n {
                        let av: f64 = (0..n).map(|j| a[i * n + j] * vecs[j * n + k]).sum();
                        max_err = max_err.max((av - lambda * vecs[i * n + k]).abs());
                    }
                }
                assert!(max_err < 1e-11, "n={n}: max |Av - lv|={max_err}");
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
            let input = perturbed_psd_defect_correlation(n);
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
            let opts = NearestCorrelationOpts::default();
            let repaired = nearest_correlation(&input, n, opts).expect("nearest_correlation");
            validate_correlation_matrix(&repaired, n).expect("repaired correlation valid");
            for i in 0..n {
                assert!((repaired[i * n + i] - 1.0).abs() < 1e-12);
            }
            let diff_norm = input
                .iter()
                .zip(&repaired)
                .map(|(a, r)| (a - r) * (a - r))
                .sum::<f64>()
                .sqrt();
            let input_norm = input.iter().map(|v| v * v).sum::<f64>().sqrt();
            assert!(diff_norm > 1e-3 && diff_norm < 0.5 * input_norm);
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
            let mut rng = Pcg64Rng::new(29, n as u64);
            let mut loadings = Vec::with_capacity(n * 3);
            for _ in 0..(n * 3) {
                loadings.push(rng.normal(0.0, 0.5).expect("loading"));
            }
            let mut obs = Vec::with_capacity(t * n);
            for _ in 0..t {
                let f0 = rng.normal(0.0, 0.01).expect("f0");
                let f1 = rng.normal(0.0, 0.008).expect("f1");
                let f2 = rng.normal(0.0, 0.006).expect("f2");
                for j in 0..n {
                    let vol = 0.008 + 0.0004 * j as f64;
                    let eps = rng.normal(0.0, vol).expect("eps");
                    let r = loadings[j * 3] * f0
                        + loadings[j * 3 + 1] * f1
                        + loadings[j * 3 + 2] * f2
                        + eps;
                    obs.push(r);
                }
            }
            let res = ledoit_wolf_shrinkage(&obs, t, n).expect("ledoit_wolf_shrinkage");
            assert_eq!(res.covariance.len(), n * n);
            assert!(
                res.shrinkage.is_finite() && res.shrinkage > 0.0 && res.shrinkage < 1.0,
                "{label}: shrinkage={}",
                res.shrinkage
            );
            validate_covariance_matrix(&res.covariance, n).expect("valid shrunk covariance");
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
