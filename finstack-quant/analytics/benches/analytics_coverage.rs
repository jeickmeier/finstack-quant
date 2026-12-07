//! Criterion benchmarks for previously uncovered `finstack-quant-analytics`
//! hot paths and scaling workloads.
//!
//! Complements `analytics_hot_paths.rs` and `analytics_scaling.rs` without
//! modifying existing benchmark workloads or fixtures.

#[path = "support/fixtures.rs"]
mod fixtures;

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_analytics::{CagrDayCount, Performance};
use finstack_quant_core::dates::{DayCountContext, PeriodKind};
use fixtures::{perf_from_returns, perf_panel, prices_panel, synthetic_dates, synthetic_returns};

fn bench_uncovered_risk_and_drawdown(c: &mut Criterion) {
    let perf = perf_from_returns(2_500, 61);
    let perf_10k = perf_from_returns(10_000, 62);
    let perf_panel_4 = perf_panel(2_500, 4, 63);

    c.bench_function("Performance::summary 2.5k x 4", |b| {
        b.iter(|| {
            black_box(
                perf_panel_4
                    .summary(0.02, 0.0, 0.0, 0.95)
                    .expect("valid summary"),
            )
        });
    });
    c.bench_function("Performance::sortino 2.5k", |b| {
        b.iter(|| black_box(perf.sortino(0.0).expect("valid sortino")));
    });
    c.bench_function("Performance::calmar 2.5k", |b| {
        b.iter(|| black_box(perf.calmar().expect("valid calmar")));
    });
    c.bench_function("Performance::martin_ratio 2.5k", |b| {
        b.iter(|| black_box(perf.martin_ratio(0.02).expect("valid martin")));
    });
    c.bench_function("Performance::sterling_ratio 2.5k", |b| {
        b.iter(|| black_box(perf.sterling_ratio(0.02, 5).expect("valid sterling")));
    });
    c.bench_function("Performance::burke_ratio 2.5k", |b| {
        b.iter(|| black_box(perf.burke_ratio(0.02).expect("valid burke")));
    });
    c.bench_function("Performance::pain_ratio 2.5k", |b| {
        b.iter(|| black_box(perf.pain_ratio(0.02).expect("valid pain ratio")));
    });
    c.bench_function("Performance::recovery_factor 2.5k", |b| {
        b.iter(|| black_box(perf.recovery_factor().expect("valid recovery factor")));
    });
    c.bench_function("Performance::ulcer_index 10k", |b| {
        b.iter(|| black_box(perf_10k.ulcer_index().expect("valid ulcer index")));
    });
    c.bench_function("Performance::pain_index 10k", |b| {
        b.iter(|| black_box(perf_10k.pain_index().expect("valid pain index")));
    });
    c.bench_function("Performance::cdar 10k", |b| {
        b.iter(|| black_box(perf_10k.cdar(0.95).expect("valid cdar")));
    });
    c.bench_function("Performance::tail_ratio 2.5k", |b| {
        b.iter(|| black_box(perf.tail_ratio(0.95).expect("valid tail ratio")));
    });
    c.bench_function("Performance::omega_ratio 2.5k", |b| {
        b.iter(|| black_box(perf.omega_ratio(0.0).expect("valid omega ratio")));
    });
    c.bench_function("Performance::gain_to_pain 2.5k", |b| {
        b.iter(|| black_box(perf.gain_to_pain().expect("valid gain to pain")));
    });
    c.bench_function("Performance::downside_deviation 2.5k", |b| {
        b.iter(|| black_box(perf.downside_deviation(0.0).expect("valid downside dev")));
    });
    c.bench_function("Performance::cagr 2.5k", |b| {
        b.iter(|| {
            black_box(
                perf.cagr(CagrDayCount::default(), DayCountContext::default())
                    .expect("valid cagr"),
            )
        });
    });
    c.bench_function("Performance::geometric_mean 2.5k", |b| {
        b.iter(|| black_box(perf.geometric_mean().expect("valid geometric mean")));
    });
    c.bench_function("Performance::parametric_var 2.5k", |b| {
        b.iter(|| black_box(perf.parametric_var(0.95, None).expect("valid param var")));
    });
    c.bench_function("Performance::skewness 2.5k", |b| {
        b.iter(|| black_box(perf.skewness().expect("valid skewness")));
    });
    c.bench_function("Performance::kurtosis 2.5k", |b| {
        b.iter(|| black_box(perf.kurtosis().expect("valid kurtosis")));
    });
}

fn bench_uncovered_benchmark_and_rolling(c: &mut Criterion) {
    let perf = perf_panel(2_500, 2, 71);

    c.bench_function("Performance::beta 2.5k", |b| {
        b.iter(|| black_box(perf.beta().expect("valid beta")));
    });
    c.bench_function("Performance::greeks 2.5k", |b| {
        b.iter(|| black_box(perf.greeks(0.02).expect("valid greeks")));
    });
    c.bench_function("Performance::tracking_error 2.5k", |b| {
        b.iter(|| black_box(perf.tracking_error().expect("valid tracking error")));
    });
    c.bench_function("Performance::information_ratio 2.5k", |b| {
        b.iter(|| black_box(perf.information_ratio().expect("valid information ratio")));
    });
    c.bench_function("Performance::r_squared 2.5k", |b| {
        b.iter(|| black_box(perf.r_squared().expect("valid r squared")));
    });
    c.bench_function("Performance::treynor 2.5k", |b| {
        b.iter(|| black_box(perf.treynor(0.02).expect("valid treynor")));
    });
    c.bench_function("Performance::up_capture 2.5k", |b| {
        b.iter(|| black_box(perf.up_capture().expect("valid up capture")));
    });
    c.bench_function("Performance::down_capture 2.5k", |b| {
        b.iter(|| black_box(perf.down_capture().expect("valid down capture")));
    });
    c.bench_function("Performance::capture_ratio 2.5k", |b| {
        b.iter(|| black_box(perf.capture_ratio().expect("valid capture ratio")));
    });
    c.bench_function("Performance::batting_average 2.5k", |b| {
        b.iter(|| black_box(perf.batting_average().expect("valid batting average")));
    });
    c.bench_function("Performance::m_squared 2.5k", |b| {
        b.iter(|| black_box(perf.m_squared(0.02).expect("valid m squared")));
    });
    c.bench_function("Performance::rolling_volatility 2.5k window=63", |b| {
        b.iter(|| {
            black_box(
                perf.rolling_volatility(1, 63)
                    .expect("valid rolling volatility"),
            )
        });
    });
    c.bench_function("Performance::rolling_sortino 2.5k window=63", |b| {
        b.iter(|| {
            black_box(
                perf.rolling_sortino(1, 63, 0.0)
                    .expect("valid rolling sortino"),
            )
        });
    });
    c.bench_function("Performance::rolling_returns 2.5k window=63", |b| {
        b.iter(|| black_box(perf.rolling_returns(1, 63).expect("valid rolling returns")));
    });
}

fn bench_uncovered_aggregation_and_factors(c: &mut Criterion) {
    let perf = perf_panel(2_500, 4, 81);
    let rf = vec![0.02; perf.get_active_dates().len()];
    let factor_dates = perf
        .get_active_dates_for_ticker(3)
        .expect("active dates")
        .to_vec();
    let factor_a = synthetic_returns(2_500, 82);
    let factor_b = synthetic_returns(2_500, 83);
    let factor_c = synthetic_returns(2_500, 84);

    c.bench_function("Performance::lookback_returns 2.5k x 4", |b| {
        b.iter(|| black_box(perf.lookback_returns(None, None).expect("valid lookback")));
    });
    c.bench_function("Performance::periodic_returns 2.5k monthly", |b| {
        b.iter(|| {
            black_box(
                perf.periodic_returns(PeriodKind::Monthly)
                    .expect("valid periodic returns"),
            )
        });
    });
    c.bench_function("Performance::excess_returns 2.5k x 4", |b| {
        b.iter(|| black_box(perf.excess_returns(&rf).expect("valid excess returns")));
    });
    c.bench_function("Performance::cumulative_returns_outperformance 2.5k", |b| {
        b.iter(|| {
            black_box(
                perf.cumulative_returns_outperformance()
                    .expect("valid relative wealth"),
            )
        });
    });
    c.bench_function("Performance::drawdown_difference 2.5k", |b| {
        b.iter(|| {
            black_box(
                perf.drawdown_difference()
                    .expect("valid drawdown difference"),
            )
        });
    });
    c.bench_function("Performance::multi_factor_greeks_dated 2.5k k=3", |b| {
        b.iter(|| {
            let factors: [&[f64]; 3] = [&factor_a, &factor_b, &factor_c];
            black_box(
                perf.multi_factor_greeks_dated(3, &factor_dates, &factors, 0.0)
                    .expect("valid dated multifactor"),
            )
        });
    });
}

fn bench_uncovered_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_summary");
    for n in [500_usize, 2_500, 10_000] {
        let perf = perf_panel(n, 4, 91);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| black_box(perf.summary(0.02, 0.0, 0.0, 0.95).expect("summary")));
        });
    }
    group.finish();

    let mut group = c.benchmark_group("scaling_rolling_volatility");
    for n in [2_500_usize, 10_000, 40_000] {
        let perf = perf_from_returns(n, 92);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| black_box(perf.rolling_volatility(0, 63).expect("rolling vol")));
        });
    }
    group.finish();

    let mut group = c.benchmark_group("scaling_rolling_sortino");
    for n in [2_500_usize, 10_000, 40_000] {
        let perf = perf_from_returns(n, 93);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| black_box(perf.rolling_sortino(0, 63, 0.0).expect("rolling sortino")));
        });
    }
    group.finish();

    let mut group = c.benchmark_group("scaling_rolling_returns");
    for n in [2_500_usize, 10_000, 40_000] {
        let perf = perf_from_returns(n, 94);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| black_box(perf.rolling_returns(0, 63).expect("rolling returns")));
        });
    }
    group.finish();

    let mut group = c.benchmark_group("scaling_lookback_returns");
    for n in [2_500_usize, 10_000, 40_000] {
        let perf = perf_panel(n, 4, 95);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| black_box(perf.lookback_returns(None, None).expect("lookback")));
        });
    }
    group.finish();

    let mut group = c.benchmark_group("scaling_correlation_matrix_obs");
    let n_tickers = 50_usize;
    for n_obs in [500_usize, 1_000, 4_000] {
        let perf = perf_panel(n_obs, n_tickers, 96);
        group.throughput(Throughput::Elements(n_obs as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n_obs), &n_obs, |b, _| {
            b.iter(|| black_box(perf.correlation_matrix().expect("correlation")));
        });
    }
    group.finish();

    let mut group = c.benchmark_group("scaling_beta");
    for n in [2_500_usize, 10_000, 40_000] {
        let perf = perf_panel(n, 2, 97);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| black_box(perf.beta().expect("beta")));
        });
    }
    group.finish();

    let mut group = c.benchmark_group("scaling_cdar");
    for n in [2_500_usize, 10_000, 40_000] {
        let perf = perf_from_returns(n, 98);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| black_box(perf.cdar(0.95).expect("valid cdar")));
        });
    }
    group.finish();

    let mut group = c.benchmark_group("scaling_ulcer_index");
    for n in [2_500_usize, 10_000, 40_000] {
        let perf = perf_from_returns(n, 99);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| black_box(perf.ulcer_index().expect("valid ulcer_index")));
        });
    }
    group.finish();

    let mut group = c.benchmark_group("scaling_from_prices");
    for n in [750_usize, 2_500, 10_000] {
        let dates = synthetic_dates(n + 1);
        let returns = synthetic_returns(n, 100);
        let mut prices = Vec::with_capacity(n + 1);
        let mut p = 100.0_f64;
        prices.push(p);
        for r in returns {
            p *= 1.0 + r;
            prices.push(p);
        }
        let panel = prices_panel(
            dates,
            vec![prices],
            vec!["X".to_string()],
            None,
            PeriodKind::Daily,
        );
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| black_box(Performance::new(&panel).expect("from_prices")));
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_uncovered_risk_and_drawdown,
    bench_uncovered_benchmark_and_rolling,
    bench_uncovered_aggregation_and_factors,
    bench_uncovered_scaling,
);
criterion_main!(benches);
