//! Scaling guards for `finstack-quant-analytics`.
//!
//! Complements `analytics_hot_paths.rs` (absolute cost at one size) by measuring
//! how cost grows with series length or matrix dimension. Read ns-per-element
//! across sizes: flat is linear; rising means a super-linear term is back.
//!
//! ```sh
//! mise run rust-bench-crate -- finstack-quant-analytics analytics_scaling
//! ```

#[path = "support/fixtures.rs"]
mod fixtures;
#[path = "support/histories.rs"]
mod histories;

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_analytics::Performance;
use finstack_quant_analytics::regression::constrained_least_squares;
use finstack_quant_core::dates::PeriodKind;
use finstack_quant_core::math::linalg::{
    NearestCorrelationOpts, nearest_correlation, validate_correlation_matrix,
};
use fixtures::{perf_from_returns, perf_panel, synthetic_dates, synthetic_returns};
use histories::HISTORIES;

/// Symmetric unit-diagonal matrix that is indefinite for every `n >= 3`.
///
/// The decaying off-diagonal kernel used by the crate's Higham unit test is
/// actually positive definite (smallest eigenvalue ≈ 0.20 at `n = 50`). This
/// fixture keeps that bulk and overwrites the leading 3×3 with the classic
/// indefinite correlation-shaped block so Cholesky fails and Higham iterates.
fn near_correlation_needs_repair(n: usize) -> Vec<f64> {
    let mut input = vec![0.0; n * n];
    for i in 0..n {
        input[i * n + i] = 1.0;
        for j in (i + 1)..n {
            let rho = 0.2 + 0.6 * ((i as f64 + 1.0) / (j as f64 + 1.0));
            let rho = rho.clamp(-0.9, 0.9);
            input[i * n + j] = rho;
            input[j * n + i] = rho;
        }
    }
    if n >= 3 {
        // Leading 3×3 in row-major layout: (0,1)/(1,0)/(0,2)/(2,0) = 0.9,
        // (1,2)/(2,1) = −0.9.
        input[1] = 0.9;
        input[n] = 0.9;
        input[2] = 0.9;
        input[2 * n] = 0.9;
        input[n + 2] = -0.9;
        input[2 * n + 1] = -0.9;
    }
    input
}

/// Full-rank exposure panel plus returns/weights for constrained LS.
fn constrained_ls_inputs(n_assets: usize, n_factors: usize) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let mut exposures = Vec::with_capacity(n_assets * n_factors);
    let mut returns = Vec::with_capacity(n_assets);
    let mut weights = Vec::with_capacity(n_assets);
    let w = 1.0 / n_assets as f64;
    for i in 0..n_assets {
        for j in 0..n_factors {
            let base = if i % n_factors == j { 1.0 } else { 0.05 };
            exposures.push(base + 0.01 * ((i * 17 + j * 13) % 7) as f64);
        }
        returns.push(0.01 + 0.001 * (i % 11) as f64);
        weights.push(w);
    }
    (exposures, returns, weights)
}

fn scaling_value_at_risk(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_value_at_risk");
    for n in HISTORIES {
        let perf = perf_from_returns(n, 42);
        let operation = || perf.value_at_risk(0.95).expect("valid confidence");
        assert_eq!(operation().len(), 1);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| black_box(operation()));
        });
    }
    group.finish();
}

fn scaling_expected_shortfall(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_expected_shortfall");
    for n in HISTORIES {
        let perf = perf_from_returns(n, 43);
        let operation = || perf.expected_shortfall(0.95).expect("valid confidence");
        assert_eq!(operation().len(), 1);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| black_box(operation()));
        });
    }
    group.finish();
}

fn scaling_from_returns(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_from_returns");
    for n in HISTORIES {
        let dates = synthetic_dates(n + 1);
        let rets = synthetic_returns(n, 3);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| {
                black_box(
                    Performance::new(&fixtures::returns_panel(
                        dates.clone(),
                        vec![rets.clone()],
                        vec!["X".to_string()],
                        None,
                        PeriodKind::Daily,
                    ))
                    .expect("from_returns"),
                )
            });
        });
    }
    group.finish();
}

fn scaling_cumulative_returns(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_cumulative_returns");
    for n in HISTORIES {
        let perf = perf_from_returns(n, 53);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| {
                black_box(
                    perf.cumulative_returns()
                        .expect("representable cumulative returns"),
                )
            });
        });
    }
    group.finish();
}

/// A cash fund accruing about 4.5% a year, with one 2% loss each year.
///
/// Its volatility without the loss is far below 1%, where the rolling kernels
/// often fall back to exact arithmetic.
fn cash_fund(n: usize) -> Vec<f64> {
    synthetic_returns(n, 17)
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            if i % 252 == 125 {
                -0.02
            } else {
                0.000_18 + 5e-6 * r
            }
        })
        .collect()
}

fn scaling_rolling_risk(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_rolling_risk");
    // One month, one quarter and one year of trading days.
    for window in [21_usize, 63, 252] {
        for n in HISTORIES.into_iter().filter(|&n| n > window) {
            let perf = perf_from_returns(n, 17);
            group.throughput(Throughput::Elements((n - window + 1) as u64));
            group.bench_function(BenchmarkId::new(format!("sharpe_w{window}"), n), |b| {
                b.iter(|| {
                    perf.rolling_sharpe(0, window, 0.02)
                        .expect("rolling Sharpe")
                });
            });
            group.bench_function(BenchmarkId::new(format!("volatility_w{window}"), n), |b| {
                b.iter(|| {
                    perf.rolling_volatility(0, window)
                        .expect("rolling volatility")
                });
            });
        }
    }
    group.finish();
}

/// Rolling risk of a cash fund, which costs many times an ordinary history.
fn scaling_rolling_cash_fund(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_rolling_cash_fund");
    for n in HISTORIES {
        let perf = Performance::new(&fixtures::returns_panel(
            synthetic_dates(n + 1),
            vec![cash_fund(n)],
            vec!["X".to_string()],
            None,
            PeriodKind::Daily,
        ))
        .expect("cash fund panel");
        group.throughput(Throughput::Elements((n - 63 + 1) as u64));
        group.bench_function(BenchmarkId::new("sharpe_w63", n), |b| {
            b.iter(|| perf.rolling_sharpe(0, 63, 0.02).expect("rolling Sharpe"));
        });
        group.bench_function(BenchmarkId::new("volatility_w63", n), |b| {
            b.iter(|| perf.rolling_volatility(0, 63).expect("rolling volatility"));
        });
    }
    group.finish();
}

fn scaling_rolling_greeks(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_rolling_greeks");
    for n in HISTORIES {
        let perf = perf_panel(n, 2, 17);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| black_box(perf.rolling_greeks(1, 63, 0.0).expect("rolling greeks")));
        });
    }
    group.finish();
}

fn scaling_correlation_matrix(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_correlation_matrix");
    // Fixed 1k observations; vary ticker count so ns-per-pair is comparable.
    let n_obs = 1_000_usize;
    for n_tickers in [10_usize, 25, 50, 100] {
        let perf = perf_panel(n_obs, n_tickers, 31);
        let pairs = (n_tickers * (n_tickers - 1) / 2) as u64;
        group.throughput(Throughput::Elements(pairs));
        group.bench_with_input(
            BenchmarkId::from_parameter(n_tickers),
            &n_tickers,
            |b, _| {
                b.iter(|| {
                    black_box(
                        perf.correlation_matrix()
                            .expect("valid common-sample correlation"),
                    )
                });
            },
        );
    }
    group.finish();
}

fn scaling_nearest_correlation(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_nearest_correlation");
    let opts = NearestCorrelationOpts::new(1e-12, 200, f64::EPSILON, 1000, 1e-10, 10.0)
        .expect("valid controls");
    for n in [20_usize, 40, 60, 80] {
        let input = near_correlation_needs_repair(n);
        assert!(
            validate_correlation_matrix(&input, n, 1e-10).is_err(),
            "needs_repair fixture must fail Cholesky so Higham iterates"
        );
        group.throughput(Throughput::Elements((n * n) as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, &n| {
            b.iter(|| black_box(nearest_correlation(&input, n, opts).expect("Higham converges")));
        });
    }
    group.finish();
}

fn scaling_constrained_least_squares(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_constrained_least_squares");
    for (n_assets, n_factors) in [(50_usize, 4_usize), (200, 8), (500, 8), (2_000, 8)] {
        let (exposures, returns, weights) = constrained_ls_inputs(n_assets, n_factors);
        let id = format!("{n_assets}x{n_factors}");
        group.throughput(Throughput::Elements(n_assets as u64));
        group.bench_with_input(BenchmarkId::from_parameter(&id), &n_assets, |b, _| {
            b.iter(|| {
                black_box(
                    constrained_least_squares(&exposures, n_factors, &returns, &weights)
                        .expect("full rank"),
                )
            });
        });
    }
    group.finish();
}

fn scaling_drawdown_details(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_drawdown_details");
    for n in HISTORIES {
        let perf = perf_from_returns(n, 11);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| black_box(perf.drawdown_details(0, 10).expect("details")));
        });
    }
    group.finish();
}

fn scaling_period_stats(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_period_stats");
    for n in HISTORIES {
        let perf = perf_from_returns(n, 47);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| {
                black_box(
                    perf.period_stats(0, PeriodKind::Monthly, None)
                        .expect("period stats"),
                )
            });
        });
    }
    group.finish();
}

fn scaling_multi_factor_greeks(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_multi_factor_greeks");
    for n in HISTORIES {
        let perf = perf_panel(n, 4, 23);
        let factor_a = synthetic_returns(n, 23);
        let factor_b = synthetic_returns(n, 24);
        let factor_c = synthetic_returns(n, 25);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| {
                let factors: [&[f64]; 3] = [&factor_a, &factor_b, &factor_c];
                black_box(
                    perf.multi_factor_greeks(3, &factors, 0.0)
                        .expect("multi factor"),
                )
            });
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    scaling_value_at_risk,
    scaling_expected_shortfall,
    scaling_from_returns,
    scaling_cumulative_returns,
    scaling_rolling_risk,
    scaling_rolling_cash_fund,
    scaling_rolling_greeks,
    scaling_correlation_matrix,
    scaling_nearest_correlation,
    scaling_constrained_least_squares,
    scaling_drawdown_details,
    scaling_period_stats,
    scaling_multi_factor_greeks,
);
criterion_main!(benches);
