//! Checked benchmarks for summation, batch/online statistics, quantiles, tail risk, realized variance, and OLS.
//!
//! Fixture construction and independent numerical preflight assertions run inside
//! each selected Criterion case closure before timing. In-place `quantile` uses
//! `iter_batched_ref` so every timed call operates on fresh unsorted input while
//! excluding clone/drop overhead.

use criterion::{BatchSize, BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::random::Pcg64Rng;
use finstack_quant_core::math::stats::{
    OnlineStats, RealizedVarMethod, correlation, covariance, empirical_tail_mean, excess_kurtosis,
    expected_shortfall, log_returns, mean, mean_var, median, ols, quantile, quantile_sorted,
    realized_variance_ohlc, skewness, variance,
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

fn naive_mean_var(xs: &[f64]) -> (f64, f64) {
    let n = xs.len() as f64;
    let m = xs.iter().sum::<f64>() / n;
    let ss: f64 = xs.iter().map(|&x| (x - m) * (x - m)).sum();
    (m, ss / (n - 1.0))
}

fn bench_summation(c: &mut Criterion) {
    let mut group = c.benchmark_group("summation");

    for n in [64usize, 1024, 16384] {
        group.bench_with_input(BenchmarkId::new("neumaier_sum", n), &n, |b, &n| {
            let data = normal_series(42, n as u64, n, 0.0, 0.02);
            let s_neu = neumaier_sum(data.iter().copied()).expect("neumaier_sum");
            let s_kah = kahan_sum(data.iter().copied()).expect("kahan_sum");
            assert_close(s_neu, s_kah, 1e-12, "neumaier vs kahan");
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
            b.iter(|| {
                black_box(kahan_sum(black_box(data.as_slice()).iter().copied()).expect("kahan_sum"))
            });
        });
    }

    group.finish();
}

fn bench_batch_moments(c: &mut Criterion) {
    let mut group = c.benchmark_group("batch_moments");

    for n in [252usize, 4096] {
        group.bench_with_input(BenchmarkId::new("mean", n), &n, |b, &n| {
            let x = skewed_leptokurtic_series(101, n as u64, n);
            let actual = mean(&x).expect("mean").expect("non-empty");
            let (ref_mean, _) = naive_mean_var(&x);
            assert_close(actual, ref_mean, 1e-13, "mean");
            b.iter(|| black_box(mean(black_box(x.as_slice())).expect("mean")));
        });

        group.bench_with_input(BenchmarkId::new("variance", n), &n, |b, &n| {
            let x = skewed_leptokurtic_series(101, n as u64, n);
            let actual = variance(&x).expect("variance").expect("non-empty");
            let (_, ref_var) = naive_mean_var(&x);
            assert!(actual > 0.0);
            assert_close(actual, ref_var, 1e-12, "variance");
            b.iter(|| black_box(variance(black_box(x.as_slice())).expect("variance")));
        });

        group.bench_with_input(BenchmarkId::new("mean_var", n), &n, |b, &n| {
            let x = skewed_leptokurtic_series(101, n as u64, n);
            let (m, v) = mean_var(&x).expect("mean_var");
            let m = m.expect("mean");
            let v = v.expect("var");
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
            let (mx, _) = naive_mean_var(&x);
            let (my, _) = naive_mean_var(&y);
            let ref_cov = x
                .iter()
                .zip(&y)
                .map(|(&xi, &yi)| (xi - mx) * (yi - my))
                .sum::<f64>()
                / (n as f64 - 1.0);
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
            assert!(
                sk.is_finite() && sk.abs() > 0.3,
                "skewness {sk} should be strongly nonzero"
            );
            b.iter(|| black_box(skewness(black_box(x.as_slice())).expect("skewness")));
        });

        group.bench_with_input(BenchmarkId::new("excess_kurtosis", n), &n, |b, &n| {
            let x = skewed_leptokurtic_series(101, n as u64, n);
            let ek = excess_kurtosis(&x).expect("excess_kurtosis").expect("some");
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

    for n in [252usize, 4096] {
        group.bench_with_input(BenchmarkId::new("ordinary", n), &n, |b, &n| {
            let x = normal_series(303, n as u64, n, 0.0003, 0.015);
            let z = normal_series(404, n as u64, n, 0.0, 0.015);
            let y: Vec<f64> = x
                .iter()
                .zip(&z)
                .map(|(&xi, &zi)| 0.65 * xi + 0.76 * zi)
                .collect();
            let r = correlation(&x, &y).expect("correlation").expect("some");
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
        let ref_m = mean(&data).expect("m").expect("m");
        let ref_v = variance(&data).expect("v").expect("v");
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

    for n in [252usize, 2000] {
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
            assert!(q < 0.0);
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
            let mut sorted = unsorted.clone();
            sorted.sort_unstable_by(f64::total_cmp);
            let med = median(&unsorted).expect("median").expect("some");
            let expected = 0.5 * (sorted[n / 2 - 1] + sorted[n / 2]);
            assert_close(med, expected, 1e-14, "median");
            b.iter(|| black_box(median(black_box(unsorted.as_slice())).expect("median")));
        });

        group.bench_with_input(BenchmarkId::new("expected_shortfall", n), &n, |b, &n| {
            let data = normal_series(707, n as u64, n, 0.0003, 0.015);
            let mut sorted = data.clone();
            sorted.sort_unstable_by(f64::total_cmp);
            let es = expected_shortfall(&data, 0.95).expect("expected_shortfall");
            let ref_es = empirical_tail_mean(&sorted, 1.0 - 0.95).expect("ref tail mean");
            assert_eq!(es.to_bits(), ref_es.to_bits());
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
            // Independent scalar lower-tail average for exact-mass 0.05 * n.
            let mass = 0.05 * n as f64;
            let whole = mass.floor() as usize;
            let frac = mass - whole as f64;
            let mut total: f64 = sorted[..whole].iter().sum();
            if frac > 0.0 {
                total += frac * sorted[whole];
            }
            let naive = total / mass;
            assert_close(tm, naive, 1e-12, "empirical_tail_mean");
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

struct OhlcSeries {
    open: Vec<f64>,
    high: Vec<f64>,
    low: Vec<f64>,
    close: Vec<f64>,
    prev_close: f64,
}

fn generate_ohlc(n: usize) -> OhlcSeries {
    let mut rng = Pcg64Rng::new(808, n as u64);
    let prev_close = 100.0;
    let mut open = Vec::with_capacity(n);
    let mut high = Vec::with_capacity(n);
    let mut low = Vec::with_capacity(n);
    let mut close = Vec::with_capacity(n);
    let mut last_close = prev_close;
    for _ in 0..n {
        let gap = rng.normal(0.0, 0.004).expect("gap").clamp(-0.05, 0.05);
        let o = last_close * gap.exp();
        let ret = rng.normal(0.0002, 0.012).expect("ret").clamp(-0.08, 0.08);
        let c = o * ret.exp();
        let up = rng.uniform() * 0.008 + 0.001;
        let dn = rng.uniform() * 0.008 + 0.001;
        let h = o.max(c) * up.exp();
        let l = o.min(c) * (-dn).exp();
        open.push(o);
        high.push(h);
        low.push(l);
        close.push(c);
        last_close = c;
    }
    OhlcSeries {
        open,
        high,
        low,
        close,
        prev_close,
    }
}

fn bench_realized_vol(c: &mut Criterion) {
    let mut group = c.benchmark_group("realized_vol");

    for n in [252usize, 2000] {
        group.bench_with_input(BenchmarkId::new("log_returns", n), &n, |b, &n| {
            let mut rng = Pcg64Rng::new(909, n as u64);
            let mut prices = Vec::with_capacity(n);
            let mut p = 100.0;
            prices.push(p);
            for _ in 1..n {
                let r = rng.normal(0.0002, 0.015).expect("ret").clamp(-0.1, 0.1);
                p *= r.exp();
                prices.push(p);
            }
            let rets = log_returns(&prices).expect("log_returns");
            assert_eq!(rets.len(), n - 1);
            for (i, &r) in rets.iter().enumerate() {
                assert_close(r, (prices[i + 1] / prices[i]).ln(), 1e-14, "log_returns");
            }
            drop(rets);
            b.iter(|| black_box(log_returns(black_box(prices.as_slice())).expect("log_returns")));
        });
    }

    for (name, method, needs_prev_close) in [
        ("ohlc_close_to_close", RealizedVarMethod::CloseToClose, true),
        ("ohlc_parkinson", RealizedVarMethod::Parkinson, false),
        ("ohlc_garman_klass", RealizedVarMethod::GarmanKlass, false),
        (
            "ohlc_rogers_satchell",
            RealizedVarMethod::RogersSatchell,
            false,
        ),
        ("ohlc_yang_zhang", RealizedVarMethod::YangZhang, true),
    ] {
        group.bench_with_input(BenchmarkId::new(name, 252usize), &252usize, |b, &n| {
            let ohlc = generate_ohlc(n);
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

fn bench_ols(c: &mut Criterion) {
    let mut group = c.benchmark_group("ols");

    for (label, n_obs, n_features) in [("252x10", 252usize, 10usize), ("1000x10", 1000, 10)] {
        group.bench_function(label, |b| {
            let mut rng = Pcg64Rng::new(1111, n_obs as u64);
            let mut x = Vec::with_capacity(n_obs * n_features);
            let mut y = Vec::with_capacity(n_obs);
            let true_intercept = 0.25;
            let true_beta: Vec<f64> = (0..n_features).map(|j| 0.5 + 0.15 * j as f64).collect();
            for _ in 0..n_obs {
                let mut yi = true_intercept;
                for &beta in &true_beta {
                    let xij = rng.normal(0.0, 1.0).expect("x");
                    x.push(xij);
                    yi += beta * xij;
                }
                yi += rng.normal(0.0, 0.01).expect("noise");
                y.push(yi);
            }
            let fit = ols(&x, n_obs, n_features, &y, true).expect("ols preflight");
            assert_eq!(fit.coefficients.len(), n_features);
            assert!(fit.intercept.is_some());
            assert_eq!(fit.residuals.len(), n_obs);
            assert!(fit.r_squared > 0.99, "r_squared={}", fit.r_squared);
            // Normal equations: sum(r) == 0 and X^T r == 0.
            let r_sum: f64 = fit.residuals.iter().sum();
            assert!(r_sum.abs() < 1e-9, "sum(r)={r_sum}");
            for j in 0..n_features {
                let xtr: f64 = (0..n_obs)
                    .map(|i| x[i * n_features + j] * fit.residuals[i])
                    .sum();
                assert!(xtr.abs() < 1e-9, "X^T r [{j}]={xtr}");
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

criterion_group!(
    benches,
    bench_summation,
    bench_batch_moments,
    bench_correlation,
    bench_online_stats,
    bench_quantiles_and_tail,
    bench_realized_vol,
    bench_ols,
);
criterion_main!(benches);
