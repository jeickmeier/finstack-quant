//! Checked benchmarks for special functions, distribution quantiles, and piecewise integration.
//!
//! Fixture construction and independent numerical preflight assertions run inside
//! each selected Criterion case closure before timing. Batch cases reuse a
//! preallocated output buffer so timing isolates kernel throughput.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::distributions::chi_squared_quantile;
use finstack_quant_core::math::piecewise::PiecewiseConstantCurve;
use finstack_quant_core::math::random::poisson_inverse_cdf;
use finstack_quant_core::math::special_functions::{
    erf, ln_gamma, log_norm_cdf, norm_cdf, norm_cdf_unchecked, norm_pdf, standard_normal_inv_cdf,
    student_t_cdf, student_t_inv_cdf,
};

use std::hint::black_box;

fn assert_close(actual: f64, expected: f64, tol: f64, label: &str) {
    assert!(actual.is_finite(), "{label}: non-finite actual={actual}");
    assert!(
        (actual - expected).abs() <= tol,
        "{label}: actual={actual} differs from expected={expected} (tol={tol})"
    );
}

fn bench_normal_scalar(c: &mut Criterion) {
    let mut group = c.benchmark_group("normal_scalar");

    group.bench_function("norm_cdf", |b| {
        let x = 0.75;
        let actual = norm_cdf(x).expect("norm_cdf");
        let expected = 0.7733726476231317;
        assert_close(actual, expected, 1e-14, "norm_cdf");
        b.iter(|| black_box(norm_cdf(black_box(x)).expect("norm_cdf")));
    });

    group.bench_function("norm_cdf_unchecked", |b| {
        let x = 0.75;
        let actual = norm_cdf_unchecked(x);
        let checked = norm_cdf(x).expect("norm_cdf");
        assert_eq!(actual.to_bits(), checked.to_bits());
        assert_close(actual, 0.7733726476231317, 1e-14, "unchecked CDF");
        b.iter(|| black_box(norm_cdf_unchecked(black_box(x))));
    });

    group.bench_function("norm_pdf", |b| {
        let x = 0.75;
        let actual = norm_pdf(x).expect("norm_pdf");
        let expected = 0.30113743215480443;
        assert_close(actual, expected, 1e-14, "norm_pdf");
        b.iter(|| black_box(norm_pdf(black_box(x)).expect("norm_pdf")));
    });

    group.bench_function("log_norm_cdf_central", |b| {
        let x = -1.25;
        let actual = log_norm_cdf(x).expect("log_norm_cdf");
        assert_close(actual, -2.247625677214318, 1e-14, "log_norm_cdf central");
        b.iter(|| black_box(log_norm_cdf(black_box(x)).expect("log_norm_cdf")));
    });

    group.bench_function("log_norm_cdf_pos", |b| {
        let x = 1.25;
        let actual = log_norm_cdf(x).expect("log_norm_cdf");
        assert_close(actual, -0.11165782847292514, 1e-14, "log_norm_cdf pos");
        b.iter(|| black_box(log_norm_cdf(black_box(x)).expect("log_norm_cdf")));
    });

    group.bench_function("log_norm_cdf_deep_tail", |b| {
        let x = -15.0;
        let actual = log_norm_cdf(x).expect("log_norm_cdf deep tail");
        assert_close(
            actual,
            -116.13138484571166,
            1e-12,
            "deep tail log probability",
        );
        b.iter(|| black_box(log_norm_cdf(black_box(x)).expect("log_norm_cdf deep tail")));
    });

    group.bench_function("inv_cdf_central", |b| {
        let p = 0.8413447460685429;
        let q = standard_normal_inv_cdf(p).expect("inv_cdf central");
        assert_close(
            norm_cdf(q).expect("roundtrip"),
            p,
            1e-9,
            "inv_cdf central roundtrip",
        );
        assert_close(q, 1.0, 1e-8, "inv_cdf central value");
        b.iter(|| black_box(standard_normal_inv_cdf(black_box(p)).expect("inv_cdf")));
    });

    group.bench_function("inv_cdf_tail_1e_6", |b| {
        let p = 1e-6;
        let q = standard_normal_inv_cdf(p).expect("inv_cdf 1e-6");
        let expected = -4.753424308822899;
        assert_close(q, expected, 1e-7 * expected.abs(), "inv_cdf 1e-6");
        b.iter(|| black_box(standard_normal_inv_cdf(black_box(p)).expect("inv_cdf")));
    });

    group.bench_function("inv_cdf_tail_1e_10", |b| {
        let p = 1e-10;
        let q = standard_normal_inv_cdf(p).expect("inv_cdf 1e-10");
        let expected = -6.361340902404056;
        assert_close(q, expected, 1e-7 * expected.abs(), "inv_cdf 1e-10");
        b.iter(|| black_box(standard_normal_inv_cdf(black_box(p)).expect("inv_cdf")));
    });

    group.finish();
}

fn bench_normal_batch_1024(c: &mut Criterion) {
    let mut group = c.benchmark_group("normal_batch_1024");
    const N: usize = 1024;
    let reference: Vec<[f64; 3]> =
        serde_json::from_str(include_str!("data/normal.json")).expect("NormalDist references");
    assert_eq!(reference.len(), N);

    group.bench_function("norm_cdf", |b| {
        let xs: Vec<f64> = (0..N)
            .map(|i| -4.0 + 8.0 * (i as f64 + 0.5) / N as f64)
            .collect();
        let mut out = vec![0.0; N];
        for (dst, &x) in out.iter_mut().zip(&xs) {
            *dst = norm_cdf(x).expect("norm_cdf batch");
        }
        for i in 0..N {
            assert!(out[i].is_finite() && out[i] > 0.0 && out[i] < 1.0);
            if i > 0 {
                assert!(out[i] > out[i - 1]);
            }
            assert_close(out[i], reference[i][0], 1e-13, "batch CDF");
        }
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
        for (dst, &x) in out.iter_mut().zip(&xs) {
            *dst = norm_cdf_unchecked(x);
        }
        for (i, &v) in out.iter().enumerate() {
            assert_eq!(v.to_bits(), norm_cdf(xs[i]).expect("ref").to_bits());
            assert_close(v, reference[i][0], 1e-13, "unchecked batch CDF");
        }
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
        for (dst, &x) in out.iter_mut().zip(&xs) {
            *dst = norm_pdf(x).expect("norm_pdf batch");
        }
        for i in 0..N {
            assert!(out[i].is_finite() && out[i] > 0.0);
            assert_close(out[i], out[N - 1 - i], 1e-14, "pdf symmetry");
            assert_close(out[i], reference[i][1], 1e-14, "batch PDF");
        }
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
        for i in 0..N {
            assert!(out[i].is_finite());
            if i > 0 {
                assert!(out[i] > out[i - 1]);
            }
            assert_close(out[i], reference[i][2], 1e-11, "batch quantile");
        }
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
        let pos = erf(x).expect("erf");
        let neg = erf(-x).expect("erf neg");
        assert!(pos > 0.92 && pos < 0.93);
        assert_close(pos, 0.9229001282564582, 1e-14, "erf");
        assert_close(neg, -0.9229001282564582, 1e-14, "erf");
        b.iter(|| black_box(erf(black_box(x)).expect("erf")));
    });

    for (name, x, expected, successor) in [
        (
            "ln_gamma_small",
            0.25,
            1.2880225246980772,
            -0.09827183642181264,
        ),
        ("ln_gamma_mid", 5.5, 3.9578139676187165, 5.662562059857141),
        (
            "ln_gamma_large",
            100.5,
            361.4355404677776,
            366.04569819527677,
        ),
    ] {
        group.bench_function(name, |b| {
            let val = ln_gamma(x).expect("ln_gamma");
            let next = ln_gamma(x + 1.0).expect("ln_gamma(x+1)");
            assert_close(next, successor, 1e-11, name);
            assert_close(val, expected, 1e-11, name);
            b.iter(|| black_box(ln_gamma(black_box(x)).expect("ln_gamma")));
        });
    }

    group.finish();
}

fn bench_student_t(c: &mut Criterion) {
    let mut group = c.benchmark_group("student_t");

    for (df, left, right) in [
        (3.0_f64, 0.07242610428242674, 0.9275738957175732),
        (10.0_f64, 0.039218120123849454, 0.9607818798761505),
        (100.0_f64, 0.026389450683113935, 0.9736105493168861),
    ] {
        let label = format!("df_{}", df as u32);
        group.bench_with_input(BenchmarkId::new("cdf", &label), &df, |b, &df| {
            let x = -1.96;
            let lo = student_t_cdf(x, df).expect("student_t_cdf");
            let hi = student_t_cdf(-x, df).expect("student_t_cdf sym");
            assert_close(lo, left, 1e-13, "Student lower CDF");
            assert_close(hi, right, 1e-13, "Student upper CDF");
            let normal_tail = 0.02499789514822043;
            assert!(lo > normal_tail && lo < 0.5);
            b.iter(|| {
                black_box(student_t_cdf(black_box(x), black_box(df)).expect("student_t_cdf"))
            });
        });

        group.bench_with_input(BenchmarkId::new("inv_cdf", &label), &df, |b, &df| {
            let p = 0.975;
            let q = student_t_inv_cdf(p, df).expect("student_t_inv_cdf");
            assert!(q > 1.96 && q.is_finite());
            let roundtrip = student_t_cdf(q, df).expect("student_t roundtrip");
            assert_close(roundtrip, p, 1e-8, "student_t_inv_cdf roundtrip");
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

    for (name, p, df, lo, hi) in [
        ("df_2_p95", 0.95, 2.0, 5.991, 5.992),
        ("df_10_p05", 0.05, 10.0, 3.940, 3.941),
        ("df_10_p95", 0.95, 10.0, 18.306, 18.308),
        ("df_50_p95", 0.95, 50.0, 67.504, 67.506),
    ] {
        group.bench_function(name, |b| {
            let q = chi_squared_quantile(p, df).expect("chi_squared_quantile");
            assert!(
                q.is_finite() && q > lo && q < hi,
                "{name}: quantile {q} outside ({lo}, {hi})"
            );
            if (df - 2.0).abs() < 1e-12 {
                let exact = 5.991_464_547_107_982;
                assert_close(q, exact, 1e-10 * exact, "chi2 df=2 exact");
            }
            b.iter(|| {
                black_box(chi_squared_quantile(black_box(p), black_box(df)).expect("chi2 quantile"))
            });
        });
    }

    group.finish();
}

fn bench_poisson_inverse_cdf(c: &mut Criterion) {
    let mut group = c.benchmark_group("poisson_inverse_cdf");

    for (regime, u, cases) in [
        (
            "lower_u04",
            0.4_f64,
            [
                ("lambda_0.05", 0.05_f64, 0usize, 0usize),
                ("lambda_10", 10.0, 9, 9),
                ("lambda_1000", 1000.0, 990, 995),
            ],
        ),
        (
            "upper_u99",
            0.99_f64,
            [
                ("lambda_0.05", 0.05_f64, 1usize, 1usize),
                ("lambda_10", 10.0, 18, 18),
                ("lambda_1000", 1000.0, 1070, 1080),
            ],
        ),
    ] {
        for (label, lambda, min_k, max_k) in cases {
            group.bench_with_input(
                BenchmarkId::new(regime, label),
                &(lambda, u),
                |b, &(lambda, u)| {
                    let k = poisson_inverse_cdf(lambda, u).expect("poisson_inverse_cdf");
                    assert!(
                        (min_k..=max_k).contains(&k),
                        "{regime}/{label}: k={k} outside [{min_k}, {max_k}]"
                    );
                    b.iter(|| {
                        black_box(
                            poisson_inverse_cdf(black_box(lambda), black_box(u))
                                .expect("poisson_inverse_cdf"),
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
        let actual = curve
            .integrate(kappa, anchor, start, end)
            .expect("1_seg integrate");
        let expected = 0.0014222712573642546;
        assert_close(actual, expected, 1e-14, "piecewise 1_seg");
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
        let actual = curve
            .integrate(kappa, anchor, start, end)
            .expect("10_seg integrate");
        let expected = 0.0029623273272082608;
        assert_close(actual, expected, 1e-14, "piecewise 10_seg");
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
    bench_poisson_inverse_cdf,
    bench_piecewise_integrate,
);
criterion_main!(benches);
