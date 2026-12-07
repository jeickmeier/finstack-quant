//! Extended Criterion benchmarks covering previously uncovered analytics hot paths
//! and scaling workloads (`beta`, `greeks`, `tracking_error`, `information_ratio`,
//! `r_squared`, `capture_ratio`, `multi_factor_greeks_dated`, `summary`,
//! `rolling_returns`, `rolling_volatility`, `rolling_sortino`, `periodic_returns`,
//! `sortino`, `calmar`, `ulcer_index`, `cdar`).

#[path = "support/fixtures.rs"]
mod fixtures;

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::dates::PeriodKind;
use fixtures::{perf_from_returns, perf_panel, synthetic_dates, synthetic_returns};

fn bench_extended_regression_and_benchmark(c: &mut Criterion) {
    let panel = perf_panel(2_500, 2, 17);
    c.bench_function("Extended::beta 2.5k", |b| {
        b.iter(|| {
            if let Ok(res) = panel.beta() {
                black_box(res);
            }
        });
    });
    c.bench_function("Extended::greeks 2.5k", |b| {
        b.iter(|| {
            if let Ok(res) = panel.greeks(0.02) {
                black_box(res);
            }
        });
    });
    c.bench_function("Extended::tracking_error 2.5k", |b| {
        b.iter(|| {
            if let Ok(res) = panel.tracking_error() {
                black_box(res);
            }
        });
    });
    c.bench_function("Extended::information_ratio 2.5k", |b| {
        b.iter(|| {
            if let Ok(res) = panel.information_ratio() {
                black_box(res);
            }
        });
    });
    c.bench_function("Extended::r_squared 2.5k", |b| {
        b.iter(|| {
            if let Ok(res) = panel.r_squared() {
                black_box(res);
            }
        });
    });
    c.bench_function("Extended::capture_ratio 2.5k", |b| {
        b.iter(|| {
            if let Ok(res) = panel.capture_ratio() {
                black_box(res);
            }
        });
    });

    let dates = synthetic_dates(2_501);
    let factor_dates = &dates[1..];
    let f0 = synthetic_returns(2_500, 201);
    let f1 = synthetic_returns(2_500, 202);
    let f2 = synthetic_returns(2_500, 203);
    let factor_refs: Vec<&[f64]> = vec![&f0, &f1, &f2];
    c.bench_function("Extended::multi_factor_greeks_dated 2.5k k=3", |b| {
        b.iter(|| {
            if let Ok(res) = panel.multi_factor_greeks_dated(1, factor_dates, &factor_refs, 0.02) {
                black_box(res);
            }
        });
    });
}

fn bench_extended_scalar_and_rolling(c: &mut Criterion) {
    let perf = perf_from_returns(2_500, 71);
    c.bench_function("Extended::sortino 2.5k", |b| {
        b.iter(|| {
            if let Ok(res) = perf.sortino(0.0) {
                black_box(res);
            }
        });
    });
    c.bench_function("Extended::calmar 2.5k", |b| {
        b.iter(|| {
            if let Ok(res) = perf.calmar() {
                black_box(res);
            }
        });
    });
    c.bench_function("Extended::ulcer_index 2.5k", |b| {
        b.iter(|| {
            if let Ok(res) = perf.ulcer_index() {
                black_box(res);
            }
        });
    });
    c.bench_function("Extended::cdar 2.5k", |b| {
        b.iter(|| {
            if let Ok(res) = perf.cdar(0.95) {
                black_box(res);
            }
        });
    });
    c.bench_function("Extended::rolling_returns 2.5k window=63", |b| {
        b.iter(|| {
            if let Ok(res) = perf.rolling_returns(0, 63) {
                black_box(res);
            }
        });
    });
    c.bench_function("Extended::rolling_volatility 2.5k window=63", |b| {
        b.iter(|| {
            if let Ok(res) = perf.rolling_volatility(0, 63) {
                black_box(res);
            }
        });
    });
    c.bench_function("Extended::rolling_sortino 2.5k window=63", |b| {
        b.iter(|| {
            if let Ok(res) = perf.rolling_sortino(0, 63, 0.0) {
                black_box(res);
            }
        });
    });
    c.bench_function("Extended::periodic_returns 2.5k monthly", |b| {
        b.iter(|| {
            if let Ok(res) = perf.periodic_returns(PeriodKind::Monthly) {
                black_box(res);
            }
        });
    });

    let panel = perf_panel(2_500, 3, 73);
    c.bench_function("Extended::summary 2.5k x 3", |b| {
        b.iter(|| {
            if let Ok(res) = panel.summary(0.02, 0.0, 0.0, 0.95) {
                black_box(res);
            }
        });
    });
}

fn bench_extended_scaling(c: &mut Criterion) {
    let mut beta_group = c.benchmark_group("scaling_extended_beta");
    for &n in &[500usize, 2_500, 10_000] {
        let panel = perf_panel(n, 2, 301 + n as u64);
        beta_group.bench_with_input(BenchmarkId::from_parameter(n), &panel, |b, p| {
            b.iter(|| {
                if let Ok(res) = p.beta() {
                    black_box(res);
                }
            });
        });
    }
    beta_group.finish();

    let mut summary_group = c.benchmark_group("scaling_extended_summary");
    for &n in &[500usize, 2_500, 10_000] {
        let panel = perf_panel(n, 3, 401 + n as u64);
        summary_group.bench_with_input(BenchmarkId::from_parameter(n), &panel, |b, p| {
            b.iter(|| {
                if let Ok(res) = p.summary(0.02, 0.0, 0.0, 0.95) {
                    black_box(res);
                }
            });
        });
    }
    summary_group.finish();

    let mut rvol_group = c.benchmark_group("scaling_extended_rolling_volatility");
    for &n in &[2_500usize, 10_000, 25_000] {
        let perf = perf_from_returns(n, 501 + n as u64);
        rvol_group.bench_with_input(BenchmarkId::from_parameter(n), &perf, |b, p| {
            b.iter(|| {
                if let Ok(res) = p.rolling_volatility(0, 63) {
                    black_box(res);
                }
            });
        });
    }
    rvol_group.finish();

    let mut rsortino_group = c.benchmark_group("scaling_extended_rolling_sortino");
    for &n in &[2_500usize, 10_000, 25_000] {
        let perf = perf_from_returns(n, 601 + n as u64);
        rsortino_group.bench_with_input(BenchmarkId::from_parameter(n), &perf, |b, p| {
            b.iter(|| {
                if let Ok(res) = p.rolling_sortino(0, 63, 0.0) {
                    black_box(res);
                }
            });
        });
    }
    rsortino_group.finish();
}

criterion_group!(
    benches,
    bench_extended_regression_and_benchmark,
    bench_extended_scalar_and_rolling,
    bench_extended_scaling
);
criterion_main!(benches);
