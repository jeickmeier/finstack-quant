//! Benchmarks for summation, batch/online statistics, quantiles, tail risk, realized variance, and OLS.
//!
//! Each selected case builds its input in its own closure, outside the timed
//! loop. In-place `quantile` uses `iter_batched_ref` so every timed call operates
//! on fresh unsorted input while excluding clone/drop overhead.

use criterion::{BatchSize, BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::math::random::Pcg64Rng;
use finstack_quant_core::math::scaled::{ScaledFloat, scaled_float_dot, scaled_float_sum};
use finstack_quant_core::math::stats::{
    CenterScale, OhlcParams, OnlineStats, RealizedVarMethod, ScaledRatioOutcome, correlation,
    covariance, excess_kurtosis, excess_risk_ratio, expected_shortfall, log_returns, mean,
    mean_var, median, ols, quantile, quantile_sorted, realized_variance_ohlc,
    scaled_median_mad_in_place, skewness, variance,
};
use finstack_quant_core::math::summation::{NeumaierAccumulator, kahan_sum, neumaier_sum};
use std::hint::black_box;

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

/// Geometric price path starting at 100.
fn price_path(n: usize) -> Vec<f64> {
    let mut rng = Pcg64Rng::new(909, n as u64);
    let mut price = 100.0;
    let mut prices = vec![price];
    for _ in 1..n {
        let ret = rng
            .normal(0.0002, 0.015)
            .expect("normal draw")
            .clamp(-0.1, 0.1);
        price *= ret.exp();
        prices.push(price);
    }
    prices
}

struct OhlcSeries {
    open: Vec<f64>,
    high: Vec<f64>,
    low: Vec<f64>,
    close: Vec<f64>,
    prev_close: f64,
}

/// Bars with an overnight gap, an intraday return and wicks on both sides.
fn ohlc_series(n: usize) -> OhlcSeries {
    let mut rng = Pcg64Rng::new(808, n as u64);
    let mut series = OhlcSeries {
        open: Vec::with_capacity(n),
        high: Vec::with_capacity(n),
        low: Vec::with_capacity(n),
        close: Vec::with_capacity(n),
        prev_close: 100.0,
    };
    let mut last = series.prev_close;
    for _ in 0..n {
        let gap = rng.normal(0.0, 0.004).expect("normal draw");
        let open = last * gap.clamp(-0.05, 0.05).exp();
        let ret = rng.normal(0.0002, 0.012).expect("normal draw");
        let close = open * ret.clamp(-0.08, 0.08).exp();
        let up = rng.uniform() * 0.008 + 0.001;
        let down = rng.uniform() * 0.008 + 0.001;
        series.open.push(open);
        series.high.push(open.max(close) * up.exp());
        series.low.push(open.min(close) * (-down).exp());
        series.close.push(close);
        last = close;
    }
    series
}

/// Row-major Gaussian regressors and a linear response with small noise.
fn regression_sample(n_obs: usize, n_features: usize) -> (Vec<f64>, Vec<f64>) {
    let mut rng = Pcg64Rng::new(1111, n_obs as u64);
    let mut x = Vec::with_capacity(n_obs * n_features);
    let mut y = Vec::with_capacity(n_obs);
    for _ in 0..n_obs {
        let mut response = 0.25;
        for j in 0..n_features {
            let value = rng.normal(0.0, 1.0).expect("normal draw");
            x.push(value);
            response += (0.5 + 0.15 * j as f64) * value;
        }
        y.push(response + rng.normal(0.0, 0.01).expect("normal draw"));
    }
    (x, y)
}

fn bench_summation(c: &mut Criterion) {
    let mut group = c.benchmark_group("summation");

    for n in [64usize, 1024, 16384] {
        group.bench_with_input(BenchmarkId::new("neumaier_sum", n), &n, |b, &n| {
            let data = normal_series(42, n as u64, n, 0.0, 0.02);
            b.iter(|| {
                black_box(
                    neumaier_sum(black_box(data.as_slice()).iter().copied()).expect("neumaier_sum"),
                )
            });
        });

        group.bench_with_input(BenchmarkId::new("neumaier_accumulator", n), &n, |b, &n| {
            let data = normal_series(42, n as u64, n, 0.0, 0.02);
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
            b.iter(|| black_box(mean(black_box(x.as_slice())).expect("mean")));
        });

        group.bench_with_input(BenchmarkId::new("variance", n), &n, |b, &n| {
            let x = skewed_leptokurtic_series(101, n as u64, n);
            b.iter(|| black_box(variance(black_box(x.as_slice())).expect("variance")));
        });

        group.bench_with_input(BenchmarkId::new("mean_var", n), &n, |b, &n| {
            let x = skewed_leptokurtic_series(101, n as u64, n);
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
            b.iter(|| {
                black_box(
                    covariance(black_box(x.as_slice()), black_box(y.as_slice()))
                        .expect("covariance"),
                )
            });
        });

        group.bench_with_input(BenchmarkId::new("skewness", n), &n, |b, &n| {
            let x = skewed_leptokurtic_series(101, n as u64, n);
            b.iter(|| black_box(skewness(black_box(x.as_slice())).expect("skewness")));
        });

        group.bench_with_input(BenchmarkId::new("excess_kurtosis", n), &n, |b, &n| {
            let x = skewed_leptokurtic_series(101, n as u64, n);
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
            b.iter(|| {
                black_box(
                    correlation(black_box(x.as_slice()), black_box(y.as_slice()))
                        .expect("correlation"),
                )
            });
        });

        group.bench_with_input(BenchmarkId::new("self_corr", n), &n, |b, &n| {
            let x = normal_series(303, n as u64, n, 0.0003, 0.015);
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
        for (i, &x) in data.iter().enumerate() {
            if i < 5_000 {
                left.update(x).expect("left");
            } else {
                right.update(x).expect("right");
            }
        }
        let mut merged = left;
        merged.merge(&right).expect("merge");
        assert_eq!(merged.get_count(), 10_000);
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
            b.iter(|| {
                black_box(
                    quantile_sorted(black_box(sorted.as_slice()), black_box(0.05))
                        .expect("quantile_sorted"),
                )
            });
        });

        group.bench_with_input(BenchmarkId::new("median", n), &n, |b, &n| {
            let unsorted = normal_series(707, n as u64, n, 0.0003, 0.015);
            b.iter(|| black_box(median(black_box(unsorted.as_slice())).expect("median")));
        });

        group.bench_with_input(BenchmarkId::new("expected_shortfall", n), &n, |b, &n| {
            let data = normal_series(707, n as u64, n, 0.0003, 0.015);
            b.iter(|| {
                black_box(
                    expected_shortfall(black_box(data.as_slice()), black_box(0.95))
                        .expect("expected_shortfall"),
                )
            });
        });
    }

    group.finish();
}

fn bench_realized_vol(c: &mut Criterion) {
    let mut group = c.benchmark_group("realized_vol");

    for n in [252usize, 2000, 16000] {
        group.bench_with_input(BenchmarkId::new("log_returns", n), &n, |b, &n| {
            let prices = price_path(n);
            assert_eq!(prices.len(), n);
            let rets = log_returns(&prices).expect("log_returns");
            assert_eq!(rets.len(), n - 1);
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
        for n in [252usize, 2000, 16000] {
            group.bench_with_input(BenchmarkId::new(name, n), &n, |b, &n| {
                let ohlc = ohlc_series(n);
                assert_eq!(ohlc.close.len(), n);
                let prev = needs_prev_close.then_some(ohlc.prev_close);
                b.iter(|| {
                    black_box(
                        realized_variance_ohlc(OhlcParams {
                            open: black_box(ohlc.open.as_slice()),
                            high: black_box(ohlc.high.as_slice()),
                            low: black_box(ohlc.low.as_slice()),
                            close: black_box(ohlc.close.as_slice()),
                            method: black_box(method),
                            annualization_factor: black_box(252.0),
                            previous_close: black_box(prev),
                        })
                        .expect("realized_variance_ohlc"),
                    )
                });
            });
        }
    }

    group.finish();
}

fn bench_ols(c: &mut Criterion) {
    let mut group = c.benchmark_group("ols");

    for (label, n_obs, n_features) in [
        ("252x10", 252usize, 10usize),
        ("1000x10", 1000, 10),
        ("10000x10", 10000, 10),
    ] {
        group.bench_function(label, |b| {
            let (x, y) = regression_sample(n_obs, n_features);
            assert_eq!(x.len(), n_obs * n_features);
            assert_eq!(y.len(), n_obs);
            let fit = ols(&x, n_obs, n_features, &y, true).expect("ols setup");
            assert_eq!(fit.coefficients.len(), n_features);
            assert!(fit.intercept.is_some());
            assert_eq!(fit.residuals.len(), n_obs);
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
    // Each triple has its midpoint last.
    let mut group = c.benchmark_group("center_scale");
    for (label, triple) in [
        (
            "translated",
            [
                1_000_000_000_000_004.,
                1_000_000_000_000_000.,
                1_000_000_000_000_002.,
            ],
        ),
        ("negative", [-8., -4., -6.]),
        (
            "subnormal",
            [f64::from_bits(3), f64::from_bits(1), f64::from_bits(2)],
        ),
        ("opposite_extremes", [f64::MAX, f64::MIN, 0.]),
    ] {
        for copies in [21, 84, 1365] {
            let values = triple.repeat(copies);
            let n = values.len();
            group.bench_function(BenchmarkId::new(label, n), |b| {
                let run = || CenterScale::fit(black_box(&values)).expect("valid finite sample");
                assert_eq!(run().count(), n);
                b.iter(run);
            });
        }
    }
    group.finish();
}

fn bench_remediation(c: &mut Criterion) {
    let mut group = c.benchmark_group("remediation_stats");
    let ordinary = [1.0, 2.0, 3.0, 4.0].repeat(63);
    let tiny = [0.0, f64::from_bits(1)];
    for (label, rows, scale) in [
        ("ordinary", ordinary.as_slice(), 1.0),
        ("cancelling", &[0.01, -0.01, 1e-20], 15.874_507_866_387_544),
        ("subnormal", tiny.as_slice(), 15.874_507_866_387_544),
    ] {
        group.bench_function(BenchmarkId::new("excess_ratio", label), |b| {
            let run =
                || excess_risk_ratio(black_box(rows), 0.0, true, black_box(scale)).expect("ratio");
            assert!(matches!(run(), ScaledRatioOutcome::Finite(_)));
            b.iter(run);
        });
    }
    for (label, rows, x) in [
        ("ordinary", ordinary.as_slice(), 4.0),
        ("adjacent", &[1.0, 1.000_000_000_000_000_2], 1.0),
        ("extreme", &[-0.75, 0.0, f64::MAX], f64::MAX),
    ] {
        group.bench_function(BenchmarkId::new("mad_score", label), |b| {
            let run = |values: &mut Vec<f64>| {
                let fit = scaled_median_mad_in_place(black_box(values))
                    .expect("MAD")
                    .expect("nonempty");
                let score = fit.scorer(0.674_489_750_196_081_7).expect("multiplier");
                score(black_box(x)).expect("score").expect("defined")
            };
            b.iter_batched_ref(|| rows.to_vec(), run, BatchSize::SmallInput);
        });
    }
    for (label, exponent) in [("ordinary", 1), ("cancelling", 2_001)] {
        // The outer terms of each triple cancel, and in the second case they
        // exceed the binary64 range.
        let terms = [
            ScaledFloat::normalize(0.5, exponent),
            ScaledFloat::new(1.0),
            ScaledFloat::normalize(-0.5, exponent),
        ]
        .repeat(84);
        group.bench_function(BenchmarkId::new("scaled_sum", label), |b| {
            let run = || scaled_float_sum(black_box(&terms).iter().copied()).expect("sum");
            b.iter(run);
        });
        group.bench_function(BenchmarkId::new("scaled_dot", label), |b| {
            let factors = [2.0; 252];
            let run = || scaled_float_dot(black_box(&factors), black_box(&terms)).expect("dot");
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
