//! Checked benchmarks for summation, batch/online statistics, quantiles, tail risk, realized variance, and OLS.
//!
//! Fixture construction and independent numerical preflight assertions run inside
//! each selected Criterion case closure before timing. In-place `quantile` uses
//! `iter_batched_ref` so every timed call operates on fresh unsorted input while
//! excluding clone/drop overhead.

use criterion::{BatchSize, BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::random::Pcg64Rng;
use finstack_quant_core::math::scaled::{ScaledFloat, scaled_float_dot, scaled_float_sum};
use finstack_quant_core::math::stats::{
    CenterScale, OnlineStats, RealizedVarMethod, ScaledRatioOutcome, correlation, covariance,
    empirical_tail_mean, excess_kurtosis, excess_risk_ratio, expected_shortfall, log_returns, mean,
    mean_var, median, ols, quantile, quantile_sorted, realized_variance_ohlc, scaled_median_mad,
    scaled_std_dev, skewness, variance,
};
use finstack_quant_core::math::summation::{NeumaierAccumulator, kahan_sum, neumaier_sum};
use std::hint::black_box;

fn assert_close(actual: f64, expected: f64, tol: f64, label: &str) {
    assert!(actual.is_finite(), "{label}: non-finite actual={actual}");
    assert!(
        (actual - expected).abs() <= tol,
        "{label}: actual={actual} differs from expected={expected} (tol={tol})"
    );
}

fn normal_series(seed: u64, stream: u64, n: usize, mu: f64, sigma: f64) -> Vec<f64> {
    let mut rng = Pcg64Rng::new(seed, stream);
    (0..n)
        .map(|_| rng.normal(mu, sigma).expect("normal draw"))
        .collect()
}

/// Asymmetric, fat-tailed return series so `skewness` and `excess_kurtosis`
/// stay unambiguously on the regular floating-point path rather than triggering
/// near-zero cancellation fallbacks.
fn skewed_leptokurtic_series(seed: u64, stream: u64, n: usize) -> Vec<f64> {
    let mut rng = Pcg64Rng::new(seed, stream);
    (0..n)
        .map(|_| {
            let z = rng.normal(0.0, 1.0).expect("normal draw");
            z * 0.015 + 0.004 * z * z + 0.0015 * z * z * z
        })
        .collect()
}

// NumPy PCG64 streams with O'Neill initseq and Box-Muller inputs.
// References use NumPy covariance, R7 quantiles, weighted tails and SVD,
// pandas Fisher G1/G2 and math.fsum. See data/README.md.
fn bench_summation(c: &mut Criterion) {
    let mut group = c.benchmark_group("summation");

    for (n, reference) in [
        (64usize, -0.2056293722857894),
        (1024, -0.11605987314912578),
        (16384, 0.42717891626178317),
    ] {
        group.bench_with_input(BenchmarkId::new("neumaier_sum", n), &n, |b, &n| {
            let data = normal_series(42, n as u64, n, 0.0, 0.02);
            let s_neu = neumaier_sum(data.iter().copied()).expect("neumaier_sum");
            let s_kah = kahan_sum(data.iter().copied()).expect("kahan_sum");
            assert_close(s_neu, s_kah, 1e-12, "neumaier vs kahan");
            assert_close(s_neu, reference, 1e-12, "sum");
            b.iter(|| {
                black_box(
                    neumaier_sum(black_box(data.as_slice()).iter().copied()).expect("neumaier_sum"),
                )
            });
        });

        group.bench_with_input(BenchmarkId::new("neumaier_accumulator", n), &n, |b, &n| {
            let data = normal_series(42, n as u64, n, 0.0, 0.02);
            let mut acc = NeumaierAccumulator::new();
            for &x in &data {
                acc.add(x).expect("acc add");
            }
            let total = acc.get_total().expect("acc total");
            let ref_sum = neumaier_sum(data.iter().copied()).expect("ref");
            assert_eq!(total.to_bits(), ref_sum.to_bits());
            assert_close(total, reference, 1e-12, "sum");
            b.iter(|| {
                let mut acc = NeumaierAccumulator::new();
                for &x in black_box(data.as_slice()) {
                    acc.add(x).expect("acc add");
                }
                black_box(acc.get_total().expect("acc total"))
            });
        });

        group.bench_with_input(BenchmarkId::new("kahan_sum", n), &n, |b, &n| {
            let data = normal_series(42, n as u64, n, 0.0, 0.02);
            let s_kah = kahan_sum(data.iter().copied()).expect("kahan_sum");
            let s_neu = neumaier_sum(data.iter().copied()).expect("neumaier_sum");
            assert_close(s_kah, s_neu, 1e-12, "kahan vs neumaier");
            assert_close(s_kah, reference, 1e-12, "sum");
            b.iter(|| {
                black_box(kahan_sum(black_box(data.as_slice()).iter().copied()).expect("kahan_sum"))
            });
        });
    }

    group.finish();
}

fn bench_batch_moments(c: &mut Criterion) {
    let mut group = c.benchmark_group("batch_moments");

    for (n, [ref_mean, ref_var, ref_cov, ref_skew, ref_kurt]) in [
        (
            252usize,
            [
                0.004155202998284781,
                0.0004554209944878869,
                0.0002588932734212836,
                2.3620908724782566,
                11.518507934699107,
            ],
        ),
        (
            4096,
            [
                0.003650737085535551,
                0.00041046311332042966,
                0.0002687458645759639,
                1.6245825633428548,
                6.15418763434283,
            ],
        ),
    ] {
        group.bench_with_input(BenchmarkId::new("mean", n), &n, |b, &n| {
            let x = skewed_leptokurtic_series(101, n as u64, n);
            let actual = mean(&x).expect("mean").expect("non-empty");

            assert_close(actual, ref_mean, 1e-13, "mean");
            b.iter(|| black_box(mean(black_box(x.as_slice())).expect("mean")));
        });

        group.bench_with_input(BenchmarkId::new("variance", n), &n, |b, &n| {
            let x = skewed_leptokurtic_series(101, n as u64, n);
            let actual = variance(&x).expect("variance").expect("non-empty");

            assert!(actual > 0.0);
            assert_close(actual, ref_var, 1e-12, "variance");
            b.iter(|| black_box(variance(black_box(x.as_slice())).expect("variance")));
        });

        group.bench_with_input(BenchmarkId::new("mean_var", n), &n, |b, &n| {
            let x = skewed_leptokurtic_series(101, n as u64, n);
            let (m, v) = mean_var(&x).expect("mean_var");
            let m = m.expect("mean");
            let v = v.expect("var");
            assert_close(m, ref_mean, 1e-13, "mean");
            assert_close(v, ref_var, 1e-12, "variance");
            assert_eq!(m.to_bits(), mean(&x).expect("m").expect("m").to_bits());
            assert_eq!(v.to_bits(), variance(&x).expect("v").expect("v").to_bits());
            b.iter(|| black_box(mean_var(black_box(x.as_slice())).expect("mean_var")));
        });

        group.bench_with_input(BenchmarkId::new("covariance", n), &n, |b, &n| {
            let x = skewed_leptokurtic_series(101, n as u64, n);
            let z = normal_series(202, n as u64, n, 0.0, 0.015);
            let y: Vec<f64> = x
                .iter()
                .zip(&z)
                .map(|(&xi, &zi)| 0.65 * xi + 0.76 * zi)
                .collect();
            let cov = covariance(&x, &y).expect("covariance").expect("some");
            assert!(cov > 0.0);
            assert_close(cov, ref_cov, 1e-12, "covariance");
            b.iter(|| {
                black_box(
                    covariance(black_box(x.as_slice()), black_box(y.as_slice()))
                        .expect("covariance"),
                )
            });
        });

        group.bench_with_input(BenchmarkId::new("skewness", n), &n, |b, &n| {
            let x = skewed_leptokurtic_series(101, n as u64, n);
            let sk = skewness(&x).expect("skewness").expect("some");
            assert_close(sk, ref_skew, 1e-11, "skewness");
            assert!(
                sk.is_finite() && sk.abs() > 0.3,
                "skewness {sk} should be strongly nonzero"
            );
            b.iter(|| black_box(skewness(black_box(x.as_slice())).expect("skewness")));
        });

        group.bench_with_input(BenchmarkId::new("excess_kurtosis", n), &n, |b, &n| {
            let x = skewed_leptokurtic_series(101, n as u64, n);
            let ek = excess_kurtosis(&x).expect("excess_kurtosis").expect("some");
            assert_close(ek, ref_kurt, 1e-10, "kurtosis");
            assert!(
                ek.is_finite() && ek > 0.5,
                "excess_kurtosis {ek} should be clearly leptokurtic"
            );
            b.iter(|| {
                black_box(excess_kurtosis(black_box(x.as_slice())).expect("excess_kurtosis"))
            });
        });
    }

    group.finish();
}

fn bench_correlation(c: &mut Criterion) {
    let mut group = c.benchmark_group("correlation");

    for (n, expected) in [(252usize, 0.6398909429754353), (4096, 0.6625563722921737)] {
        group.bench_with_input(BenchmarkId::new("ordinary", n), &n, |b, &n| {
            let x = normal_series(303, n as u64, n, 0.0003, 0.015);
            let z = normal_series(404, n as u64, n, 0.0, 0.015);
            let y: Vec<f64> = x
                .iter()
                .zip(&z)
                .map(|(&xi, &zi)| 0.65 * xi + 0.76 * zi)
                .collect();
            let r = correlation(&x, &y).expect("correlation").expect("some");
            assert_close(r, expected, 1e-12, "correlation");
            assert!(r > 0.5 && r < 0.8, "ordinary corr={r}");
            b.iter(|| {
                black_box(
                    correlation(black_box(x.as_slice()), black_box(y.as_slice()))
                        .expect("correlation"),
                )
            });
        });

        group.bench_with_input(BenchmarkId::new("self_corr", n), &n, |b, &n| {
            let x = normal_series(303, n as u64, n, 0.0003, 0.015);
            let r = correlation(&x, &x)
                .expect("self correlation")
                .expect("some");
            assert_eq!(r, 1.0);
            b.iter(|| {
                black_box(
                    correlation(black_box(x.as_slice()), black_box(x.as_slice()))
                        .expect("self correlation"),
                )
            });
        });

        group.bench_with_input(BenchmarkId::new("high_corr", n), &n, |b, &n| {
            // Scale noise by 5e-8 so 1 - r ≈ 1.25e-15 < 16*eps (triggers exact::pearson)
            // while remaining strictly distinguishable from 1.0 in f64.
            let x = normal_series(303, n as u64, n, 0.0003, 0.015);
            let z = normal_series(505, n as u64, n, 0.0, 0.015);
            let y: Vec<f64> = x.iter().zip(&z).map(|(&xi, &zi)| xi + 5e-8 * zi).collect();
            let r = correlation(&x, &y)
                .expect("high correlation")
                .expect("some");
            assert!(
                r > 1.0 - 16.0 * f64::EPSILON && r < 1.0,
                "high_corr r={r} did not land in exact-fallback window"
            );
            b.iter(|| {
                black_box(
                    correlation(black_box(x.as_slice()), black_box(y.as_slice()))
                        .expect("high correlation"),
                )
            });
        });
    }

    group.finish();
}

fn bench_online_stats(c: &mut Criterion) {
    let mut group = c.benchmark_group("online_stats");

    group.bench_function("update_10k", |b| {
        let data = normal_series(606, 1, 10_000, 0.0004, 0.015);
        let mut stats = OnlineStats::new();
        for &x in &data {
            stats.update(x).expect("online update");
        }
        assert_eq!(stats.get_count(), 10_000);
        let ref_m: f64 = 0.00031995499632820473;
        let ref_v: f64 = 0.0002224563915238183;
        assert_close(
            stats.get_mean().expect("m").expect("m"),
            ref_m,
            1e-11 * ref_m.abs().max(1e-6),
            "online mean",
        );
        assert_close(
            stats.get_variance().expect("v").expect("v"),
            ref_v,
            1e-11 * ref_v.abs().max(1e-6),
            "online var",
        );
        b.iter(|| {
            let mut s = OnlineStats::new();
            for &x in black_box(data.as_slice()) {
                s.update(x).expect("online update");
            }
            black_box(s)
        });
    });

    group.bench_function("merge", |b| {
        let data = normal_series(606, 2, 10_000, 0.0004, 0.015);
        let mut left = OnlineStats::new();
        let mut right = OnlineStats::new();
        let mut full = OnlineStats::new();
        for (i, &x) in data.iter().enumerate() {
            full.update(x).expect("full");
            if i < 5_000 {
                left.update(x).expect("left");
            } else {
                right.update(x).expect("right");
            }
        }
        let mut merged = left;
        merged.merge(&right).expect("merge");
        assert_eq!(merged.get_count(), 10_000);
        assert_close(
            merged.get_mean().expect("stat").expect("nonempty"),
            0.00045734526998459816,
            1e-12,
            "merge mean",
        );
        assert_close(
            merged.get_variance().expect("stat").expect("nonempty"),
            0.00022220931461001028,
            1e-12,
            "merge variance",
        );
        assert_close(
            merged.get_mean().expect("m").expect("m"),
            full.get_mean().expect("fm").expect("fm"),
            1e-12,
            "merged mean",
        );
        assert_close(
            merged.get_variance().expect("v").expect("v"),
            full.get_variance().expect("fv").expect("fv"),
            1e-12,
            "merged var",
        );
        b.iter(|| {
            let mut acc = black_box(left);
            acc.merge(black_box(&right)).expect("merge");
            black_box(acc)
        });
    });

    group.finish();
}

fn bench_quantiles_and_tail(c: &mut Criterion) {
    let mut group = c.benchmark_group("quantiles_and_tail");

    for (n, [median_ref, q05, tail_mean]) in [
        (
            252usize,
            [
                -0.0001189041092630993,
                -0.02494650138575245,
                -0.032668406459432725,
            ],
        ),
        (
            2000,
            [
                -6.199255144864415e-05,
                -0.024006662209759506,
                -0.030169679605180758,
            ],
        ),
    ] {
        group.bench_with_input(BenchmarkId::new("quantile", n), &n, |b, &n| {
            let unsorted = normal_series(707, n as u64, n, 0.0003, 0.015);
            let mut sorted = unsorted.clone();
            sorted.sort_unstable_by(f64::total_cmp);
            let mut check_buf = unsorted.clone();
            let q = quantile(&mut check_buf, 0.05)
                .expect("quantile")
                .expect("some");
            let q_sorted = quantile_sorted(&sorted, 0.05)
                .expect("quantile_sorted")
                .expect("some");
            assert_eq!(q.to_bits(), q_sorted.to_bits());
            assert_close(q, q05, 1e-14, "5% quantile");
            assert!(q < 0.);
            b.iter_batched_ref(
                || unsorted.clone(),
                |buf| {
                    black_box(quantile(black_box(buf), black_box(0.05)).expect("quantile"));
                },
                BatchSize::NumIterations(256),
            );
        });

        group.bench_with_input(BenchmarkId::new("quantile_sorted", n), &n, |b, &n| {
            let mut sorted = normal_series(707, n as u64, n, 0.0003, 0.015);
            sorted.sort_unstable_by(f64::total_cmp);
            let q = quantile_sorted(&sorted, 0.05)
                .expect("quantile_sorted")
                .expect("some");
            assert_close(q, q05, 1e-14, "5% sorted quantile");
            assert!(q.is_finite() && q < 0.0 && q >= sorted[0] && q <= sorted[n - 1]);
            b.iter(|| {
                black_box(
                    quantile_sorted(black_box(sorted.as_slice()), black_box(0.05))
                        .expect("quantile_sorted"),
                )
            });
        });

        group.bench_with_input(BenchmarkId::new("median", n), &n, |b, &n| {
            let unsorted = normal_series(707, n as u64, n, 0.0003, 0.015);
            let med = median(&unsorted).expect("median").expect("some");
            let expected = median_ref;
            assert_close(med, expected, 1e-14, "median");
            b.iter(|| black_box(median(black_box(unsorted.as_slice())).expect("median")));
        });

        group.bench_with_input(BenchmarkId::new("expected_shortfall", n), &n, |b, &n| {
            let data = normal_series(707, n as u64, n, 0.0003, 0.015);
            let mut sorted = data.clone();
            sorted.sort_unstable_by(f64::total_cmp);
            let es = expected_shortfall(&data, 0.95).expect("expected_shortfall");
            assert_close(es, tail_mean, 1e-12, "expected shortfall");
            let q = quantile_sorted(&sorted, 0.05).expect("q").expect("some");
            assert!(es < q && q < 0.0);
            b.iter(|| {
                black_box(
                    expected_shortfall(black_box(data.as_slice()), black_box(0.95))
                        .expect("expected_shortfall"),
                )
            });
        });

        group.bench_with_input(BenchmarkId::new("empirical_tail_mean", n), &n, |b, &n| {
            let mut sorted = normal_series(707, n as u64, n, 0.0003, 0.015);
            sorted.sort_unstable_by(f64::total_cmp);
            let tm = empirical_tail_mean(&sorted, 0.05).expect("empirical_tail_mean");
            assert_close(tm, tail_mean, 1e-12, "empirical tail mean");
            assert!(tm < quantile_sorted(&sorted, 0.05).expect("q").expect("some"));
            b.iter(|| {
                black_box(
                    empirical_tail_mean(black_box(sorted.as_slice()), black_box(0.05))
                        .expect("empirical_tail_mean"),
                )
            });
        });
    }

    group.finish();
}

#[derive(serde::Deserialize)]
struct OhlcSeries {
    open: Vec<f64>,
    high: Vec<f64>,
    low: Vec<f64>,
    close: Vec<f64>,
    prev_close: f64,
}

fn bench_realized_vol(c: &mut Criterion) {
    let mut group = c.benchmark_group("realized_vol");

    for n in [252usize, 2000] {
        group.bench_with_input(BenchmarkId::new("log_returns", n), &n, |b, &n| {
            let mut inputs: std::collections::BTreeMap<usize, Vec<f64>> =
                serde_json::from_str(include_str!("data/close_inputs.json")).expect("price inputs");
            let prices = inputs.remove(&n).expect("price series");
            assert_eq!(prices.len(), n);
            let rets = log_returns(&prices).expect("log_returns");
            assert_eq!(rets.len(), n - 1);
            let rows: std::collections::BTreeMap<usize, Vec<f64>> =
                serde_json::from_str(include_str!("data/returns.json")).expect("log returns");
            assert_eq!(rets.len(), rows[&n].len());
            for (&r, &expected) in rets.iter().zip(&rows[&n]) {
                assert_close(r, expected, 1e-14, "log returns");
            }
            drop(rets);
            b.iter(|| black_box(log_returns(black_box(prices.as_slice())).expect("log_returns")));
        });
    }

    for (name, method, needs_prev_close, expected) in [
        (
            "ohlc_close_to_close",
            RealizedVarMethod::CloseToClose,
            true,
            0.0447086378991526,
        ),
        (
            "ohlc_parkinson",
            RealizedVarMethod::Parkinson,
            false,
            0.04436815267765755,
        ),
        (
            "ohlc_garman_klass",
            RealizedVarMethod::GarmanKlass,
            false,
            0.044571764378250375,
        ),
        (
            "ohlc_rogers_satchell",
            RealizedVarMethod::RogersSatchell,
            false,
            0.0407937877474502,
        ),
        (
            "ohlc_yang_zhang",
            RealizedVarMethod::YangZhang,
            true,
            0.04469318441919985,
        ),
    ] {
        group.bench_with_input(BenchmarkId::new(name, 252usize), &252usize, |b, &n| {
            let ohlc: OhlcSeries =
                serde_json::from_str(include_str!("data/ohlc_inputs.json")).expect("OHLC prices");
            assert_eq!(ohlc.close.len(), n);
            let prev = needs_prev_close.then_some(ohlc.prev_close);
            let rv = realized_variance_ohlc(
                &ohlc.open,
                &ohlc.high,
                &ohlc.low,
                &ohlc.close,
                Some(method),
                Some(252.0),
                prev,
            )
            .expect("realized_variance_ohlc")
            .expect("some");
            assert_close(rv, expected, 1e-12, name);
            assert!(
                rv.is_finite() && rv > 0.005 && rv < 0.5,
                "{name}: annualized realized variance {rv} out of range"
            );
            b.iter(|| {
                black_box(
                    realized_variance_ohlc(
                        black_box(ohlc.open.as_slice()),
                        black_box(ohlc.high.as_slice()),
                        black_box(ohlc.low.as_slice()),
                        black_box(ohlc.close.as_slice()),
                        black_box(Some(method)),
                        black_box(Some(252.0)),
                        black_box(prev),
                    )
                    .expect("realized_variance_ohlc"),
                )
            });
        });
    }

    group.finish();
}

#[derive(serde::Deserialize)]
struct Fit {
    intercept: f64,
    coefficients: Vec<f64>,
    residuals: Vec<f64>,
    r_squared: f64,
}
fn bench_ols(c: &mut Criterion) {
    let mut group = c.benchmark_group("ols");

    for (label, n_obs, n_features) in [("252x10", 252usize, 10usize), ("1000x10", 1000, 10)] {
        group.bench_function(label, |b| {
            let mut inputs: std::collections::BTreeMap<usize, (Vec<f64>, Vec<f64>)> =
                serde_json::from_str(include_str!("data/ols_inputs.json")).expect("OLS inputs");
            let (x, y) = inputs.remove(&n_obs).expect("design matrix and response");
            assert_eq!(x.len(), n_obs * n_features);
            assert_eq!(y.len(), n_obs);
            let fit = ols(&x, n_obs, n_features, &y, true).expect("ols preflight");
            assert_eq!(fit.coefficients.len(), n_features);
            assert!(fit.intercept.is_some());
            assert_eq!(fit.residuals.len(), n_obs);
            assert!(fit.r_squared > 0.99, "r_squared={}", fit.r_squared);
            let rows: std::collections::BTreeMap<usize, Fit> =
                serde_json::from_str(include_str!("data/ols.json")).expect("OLS cases");
            let expected = &rows[&n_obs];
            assert_close(
                fit.intercept.expect("intercept"),
                expected.intercept,
                1e-11,
                "intercept",
            );
            assert_close(fit.r_squared, expected.r_squared, 1e-12, "R squared");
            assert_eq!(expected.coefficients.len(), n_features);
            assert_eq!(expected.residuals.len(), n_obs);
            for (&actual, &value) in fit.coefficients.iter().zip(&expected.coefficients) {
                assert_close(actual, value, 1e-11, "coefficient");
            }
            for (&actual, &value) in fit.residuals.iter().zip(&expected.residuals) {
                assert_close(actual, value, 1e-11, "residual");
            }
            drop(fit);
            b.iter(|| {
                black_box(
                    ols(
                        black_box(x.as_slice()),
                        black_box(n_obs),
                        black_box(n_features),
                        black_box(y.as_slice()),
                        black_box(true),
                    )
                    .expect("ols"),
                )
            });
        });
    }

    group.finish();
}

fn bench_centering(c: &mut Criterion) {
    // Each triple has its midpoint last. All references are exact dyadics
    // from the power-of-two grid in data/README.md.
    let mut group = c.benchmark_group("center_scale");
    for (label, triple, origin, exp, first_centered) in [
        (
            "translated",
            [
                1_000_000_000_000_004.,
                1_000_000_000_000_000.,
                1_000_000_000_000_002.,
            ],
            1_000_000_000_000_000.,
            3,
            0.25,
        ),
        ("negative", [-8., -4., -6.], -4., 3, -0.25),
        (
            "subnormal",
            [f64::from_bits(3), f64::from_bits(1), f64::from_bits(2)],
            f64::from_bits(1),
            -1072,
            0.25,
        ),
        (
            "opposite_extremes",
            [f64::MAX, f64::MIN, 0.],
            0.,
            1024,
            0.999_999_999_999_999_9,
        ),
    ] {
        for copies in [21, 84, 1365] {
            let values = triple.repeat(copies);
            let n = values.len();
            group.bench_function(BenchmarkId::new(label, n), |b| {
                let run = || CenterScale::fit(black_box(&values)).expect("valid finite sample");
                let fit = run();
                assert_eq!(fit.count(), n);
                assert_eq!(fit.origin(), origin);
                assert_eq!(fit.exponent(), exp);
                assert_eq!(fit.mean(), triple[2]);
                assert_eq!(
                    fit.centered_scaled(triple[0]).expect("center"),
                    first_centered
                );
                b.iter(run);
            });
        }
    }
    group.finish();
}

fn bench_remediation(c: &mut Criterion) {
    let mut group = c.benchmark_group("remediation_stats");
    // The balanced 252-observation panel has mean 5/2 and squared
    // deviations summing to 315. The subnormal pair has SD u/sqrt(2).
    let ordinary = [1.0, 2.0, 3.0, 4.0].repeat(63);
    let tiny = [0.0, f64::from_bits(1)];
    for (label, rows, scale, expected) in [
        (
            "ordinary",
            ordinary.as_slice(),
            1.0,
            1.120_258_934_211_762_8,
        ),
        (
            "subnormal",
            tiny.as_slice(),
            15.874_507_866_387_544,
            f64::from_bits(11),
        ),
    ] {
        group.bench_function(BenchmarkId::new("sample_std", label), |b| {
            let run = || {
                scaled_std_dev(black_box(rows), true, black_box(scale))
                    .expect("SD")
                    .expect("defined")
            };
            if expected.is_subnormal() {
                assert_eq!(run(), expected);
            } else {
                assert_close(run(), expected, 2e-15, label);
            }
            b.iter(run);
        });
    }
    // For (a,-a,b), the sample variance is a² + b²/3. The reference
    // uses 100 decimal digits on the exact binary inputs with sqrt(252).
    // The tiny annualized ratio is sqrt(126).
    for (label, rows, scale, expected, tolerance) in [
        (
            "ordinary",
            ordinary.as_slice(),
            1.0,
            2.231_626_924_501_210_6,
            4e-15,
        ),
        (
            "cancelling",
            &[0.01, -0.01, 1e-20],
            15.874_507_866_387_544,
            5.291_502_622_129_181e-18,
            1e-32,
        ),
        (
            "subnormal",
            tiny.as_slice(),
            15.874_507_866_387_544,
            11.224_972_160_321_824,
            2e-14,
        ),
    ] {
        group.bench_function(BenchmarkId::new("excess_ratio", label), |b| {
            let run =
                || excess_risk_ratio(black_box(rows), 0.0, true, black_box(scale)).expect("ratio");
            let ScaledRatioOutcome::Finite(ratio) = run() else {
                panic!("expected finite excess ratio")
            };
            assert_close(ratio, expected, tolerance, label);
            b.iter(run);
        });
    }
    // Even midpoint 2.5 with MAD 1, and the midpoint of 1 and 1+epsilon
    // with MAD epsilon/2. The extreme sample has median zero and MAD .75.
    for (label, rows, x, expected, tolerance) in [
        (
            "ordinary",
            ordinary.as_slice(),
            4.0,
            1.011_734_625_294_122_6,
            2e-15,
        ),
        (
            "adjacent",
            &[1.0, 1.000_000_000_000_000_2],
            1.0,
            -0.674_489_750_196_081_7,
            1e-15,
        ),
        (
            "extreme",
            &[-0.75, 0.0, f64::MAX],
            f64::MAX,
            1.616_700_791_283_325_8e308,
            3e293,
        ),
    ] {
        group.bench_function(BenchmarkId::new("mad_score", label), |b| {
            let run = || {
                scaled_median_mad(black_box(rows))
                    .expect("MAD")
                    .expect("nonempty")
                    .standardized_deviation(black_box(x), 0.674_489_750_196_081_7)
                    .expect("score")
                    .expect("defined")
            };
            assert_close(run(), expected, tolerance, label);
            b.iter(run);
        });
    }
    for (label, exponent) in [("ordinary", 1), ("cancelling", 2_001)] {
        // Every triple sums to one, even if the two opposite outer
        // terms exceed binary64 and the middle term initially vanishes.
        let terms = [
            ScaledFloat::normalize(0.5, exponent),
            ScaledFloat::new(1.0),
            ScaledFloat::normalize(-0.5, exponent),
        ]
        .repeat(84);
        group.bench_function(BenchmarkId::new("scaled_sum", label), |b| {
            let run = || scaled_float_sum(black_box(&terms).iter().copied()).expect("sum");
            assert_eq!(run().checked_value().expect("finite"), 84.0);
            b.iter(run);
        });
        group.bench_function(BenchmarkId::new("scaled_dot", label), |b| {
            let factors = [2.0; 252];
            let run = || scaled_float_dot(black_box(&factors), black_box(&terms)).expect("dot");
            assert_eq!(run().checked_value().expect("finite"), 168.0);
            b.iter(run);
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_centering,
    bench_remediation,
    bench_summation,
    bench_batch_moments,
    bench_correlation,
    bench_online_stats,
    bench_quantiles_and_tail,
    bench_realized_vol,
    bench_ols,
);
criterion_main!(benches);
