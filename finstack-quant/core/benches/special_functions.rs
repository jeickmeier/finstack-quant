//! Benchmarks for special functions, distribution quantiles, and piecewise integration.
//!
//! Batch cases reuse a preallocated output buffer so timing isolates kernel
//! throughput.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::distributions::chi_squared_quantile;
use finstack_quant_core::math::piecewise::PiecewiseConstantCurve;
use finstack_quant_core::math::random::poisson_quantile;
use finstack_quant_core::math::special_functions::{
    erf, ln_gamma, log_norm_cdf, norm_cdf, norm_pdf, standard_normal_inv_cdf, student_t_cdf,
    student_t_inv_cdf,
};

use std::hint::black_box;

fn bench_normal_scalar(c: &mut Criterion) {
    let mut group = c.benchmark_group("normal_scalar");

    group.bench_function("norm_cdf", |b| {
        let x = 0.75;
        b.iter(|| black_box(norm_cdf(black_box(x)).expect("norm_cdf")));
    });

    group.bench_function("norm_cdf_unchecked", |b| {
        let x = 0.75;
        b.iter(|| black_box(norm_cdf_unchecked(black_box(x))));
    });

    group.bench_function("norm_pdf", |b| {
        let x = 0.75;
        b.iter(|| black_box(norm_pdf(black_box(x)).expect("norm_pdf")));
    });

    group.bench_function("log_norm_cdf_central", |b| {
        let x = -1.25;
        b.iter(|| black_box(log_norm_cdf(black_box(x)).expect("log_norm_cdf")));
    });

    group.bench_function("log_norm_cdf_pos", |b| {
        let x = 1.25;
        b.iter(|| black_box(log_norm_cdf(black_box(x)).expect("log_norm_cdf")));
    });

    group.bench_function("log_norm_cdf_deep_tail", |b| {
        let x = -15.0;
        b.iter(|| black_box(log_norm_cdf(black_box(x)).expect("log_norm_cdf deep tail")));
    });

    group.bench_function("inv_cdf_central", |b| {
        let p = 0.8413447460685429;
        b.iter(|| black_box(standard_normal_inv_cdf(black_box(p)).expect("inv_cdf")));
    });

    group.bench_function("inv_cdf_tail_1e_6", |b| {
        let p = 1e-6;
        b.iter(|| black_box(standard_normal_inv_cdf(black_box(p)).expect("inv_cdf")));
    });

    group.bench_function("inv_cdf_tail_1e_10", |b| {
        let p = 1e-10;
        b.iter(|| black_box(standard_normal_inv_cdf(black_box(p)).expect("inv_cdf")));
    });

    group.finish();
}

fn bench_normal_batch_1024(c: &mut Criterion) {
    let mut group = c.benchmark_group("normal_batch_1024");
    const N: usize = 1024;

    group.bench_function("norm_cdf", |b| {
        let xs: Vec<f64> = (0..N)
            .map(|i| -4.0 + 8.0 * (i as f64 + 0.5) / N as f64)
            .collect();
        let mut out = vec![0.0; N];
        b.iter(|| {
            for (dst, &x) in out.iter_mut().zip(black_box(xs.as_slice())) {
                *dst = norm_cdf(x).expect("norm_cdf batch");
            }
            black_box(out.as_slice());
        });
    });

    group.bench_function("norm_cdf_unchecked", |b| {
        let xs: Vec<f64> = (0..N)
            .map(|i| -4.0 + 8.0 * (i as f64 + 0.5) / N as f64)
            .collect();
        let mut out = vec![0.0; N];
        b.iter(|| {
            for (dst, &x) in out.iter_mut().zip(black_box(xs.as_slice())) {
                *dst = norm_cdf_unchecked(x);
            }
            black_box(out.as_slice());
        });
    });

    group.bench_function("norm_pdf", |b| {
        let xs: Vec<f64> = (0..N)
            .map(|i| -4.0 + 8.0 * (i as f64 + 0.5) / N as f64)
            .collect();
        let mut out = vec![0.0; N];
        b.iter(|| {
            for (dst, &x) in out.iter_mut().zip(black_box(xs.as_slice())) {
                *dst = norm_pdf(x).expect("norm_pdf batch");
            }
            black_box(out.as_slice());
        });
    });

    group.bench_function("standard_normal_inv_cdf", |b| {
        let ps: Vec<f64> = (0..N)
            .map(|i| 1e-4 + (1.0 - 2e-4) * (i as f64 + 0.5) / N as f64)
            .collect();
        let mut out = vec![0.0; N];
        for (dst, &p) in out.iter_mut().zip(&ps) {
            *dst = standard_normal_inv_cdf(p).expect("inv_cdf batch");
        }
        assert!(out.iter().all(|value| value.is_finite()));
        b.iter(|| {
            for (dst, &p) in out.iter_mut().zip(black_box(ps.as_slice())) {
                *dst = standard_normal_inv_cdf(p).expect("inv_cdf batch");
            }
            black_box(out.as_slice());
        });
    });

    group.finish();
}

fn bench_erf_and_gamma(c: &mut Criterion) {
    let mut group = c.benchmark_group("erf_and_gamma");

    group.bench_function("erf", |b| {
        let x = 1.25;
        b.iter(|| black_box(erf(black_box(x)).expect("erf")));
    });

    for (name, x) in [
        ("ln_gamma_small", 0.25),
        ("ln_gamma_mid", 5.5),
        ("ln_gamma_large", 100.5),
    ] {
        group.bench_function(name, |b| {
            b.iter(|| black_box(ln_gamma(black_box(x)).expect("ln_gamma")));
        });
    }

    group.finish();
}

fn bench_student_t(c: &mut Criterion) {
    let mut group = c.benchmark_group("student_t");

    for df in [3.0_f64, 10.0, 100.0] {
        let label = format!("df_{}", df as u32);
        group.bench_with_input(BenchmarkId::new("cdf", &label), &df, |b, &df| {
            let x = -1.96;
            b.iter(|| {
                black_box(student_t_cdf(black_box(x), black_box(df)).expect("student_t_cdf"))
            });
        });

        group.bench_with_input(BenchmarkId::new("inv_cdf", &label), &df, |b, &df| {
            let p = 0.975;
            b.iter(|| {
                black_box(
                    student_t_inv_cdf(black_box(p), black_box(df)).expect("student_t_inv_cdf"),
                )
            });
        });
    }

    group.finish();
}

fn bench_chi_squared_quantile(c: &mut Criterion) {
    let mut group = c.benchmark_group("chi_squared_quantile");

    for (name, p, df) in [
        ("df_2_p95", 0.95, 2.0),
        ("df_10_p05", 0.05, 10.0),
        ("df_10_p95", 0.95, 10.0),
        ("df_50_p95", 0.95, 50.0),
    ] {
        group.bench_function(name, |b| {
            b.iter(|| {
                black_box(chi_squared_quantile(black_box(p), black_box(df)).expect("chi2 quantile"))
            });
        });
    }

    group.finish();
}

fn bench_poisson_quantile(c: &mut Criterion) {
    let mut group = c.benchmark_group("poisson_quantile");

    for (regime, u) in [("lower_u04", 0.4_f64), ("upper_u99", 0.99)] {
        for (label, lambda) in [
            ("lambda_0.05", 0.05_f64),
            ("lambda_10", 10.0),
            ("lambda_1000", 1000.0),
        ] {
            group.bench_with_input(
                BenchmarkId::new(regime, label),
                &(lambda, u),
                |b, &(lambda, u)| {
                    b.iter(|| {
                        black_box(
                            poisson_quantile(black_box(lambda), black_box(u))
                                .expect("poisson_quantile"),
                        )
                    });
                },
            );
        }
    }

    group.finish();
}

fn bench_piecewise_integrate(c: &mut Criterion) {
    let mut group = c.benchmark_group("piecewise_integrate");

    group.bench_function("1_seg", |b| {
        let curve = PiecewiseConstantCurve::constant(0.015).expect("constant curve");
        let kappa = 0.05;
        let anchor = 10.0;
        let start = 0.0;
        let end = 10.0;
        b.iter(|| {
            black_box(
                black_box(&curve)
                    .integrate(
                        black_box(kappa),
                        black_box(anchor),
                        black_box(start),
                        black_box(end),
                    )
                    .expect("1_seg integrate"),
            )
        });
    });

    group.bench_function("10_seg", |b| {
        let times = vec![0.0, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0, 20.0];
        let values = vec![
            0.008, 0.009, 0.010, 0.011, 0.012, 0.013, 0.015, 0.016, 0.018, 0.020,
        ];
        let curve = PiecewiseConstantCurve::new(times, values).expect("10_seg");
        let kappa = 0.05;
        let anchor = 25.0;
        let start = 0.0;
        let end = 25.0;
        b.iter(|| {
            black_box(
                black_box(&curve)
                    .integrate(
                        black_box(kappa),
                        black_box(anchor),
                        black_box(start),
                        black_box(end),
                    )
                    .expect("10_seg integrate"),
            )
        });
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_normal_scalar,
    bench_normal_batch_1024,
    bench_erf_and_gamma,
    bench_student_t,
    bench_chi_squared_quantile,
    bench_poisson_quantile,
    bench_piecewise_integrate,
);
criterion_main!(benches);
