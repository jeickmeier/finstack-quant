//! Criterion benchmarks for the `Performance` metrics that `analytics_hot_paths.rs`
//! and `analytics_scaling.rs` leave out, after a check against fixed values.

#[path = "support/fixtures.rs"]
mod fixtures;

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_analytics::{CagrDayCount, Performance};
use finstack_quant_core::dates::{DayCountContext, PeriodKind};
use finstack_quant_core::table::{TableColumnData, TableEnvelope};
use fixtures::{perf_from_returns, perf_panel, prices_panel, synthetic_dates, synthetic_returns};

// NumPy controls for the SplitMix64 input vectors. Calendar CAGR uses
// Act/365, volatility uses sample SD and Sortino includes all observations.
// Excess-return OLS uses 2% effective cash, capture uses geometric returns
// over 252 periods and CDaR averages the 125 deepest drawdown observations.
// Allow binary64 reduction error. These checks run before any timing.
fn check(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-10, "{actual} vs {expected}");
}

fn check_summary(table: &TableEnvelope, expected: f64) {
    assert_eq!(table.get_row_count(), 3);
    assert_eq!(table.get_columns()[1].name, "cagr");
    let TableColumnData::Float64(values) = &table.get_columns()[1].data else {
        panic!("expected floating-point CAGR")
    };
    check(values[0], expected);
}

/// Compare every timed estimator family with a fixed control first.
fn check_reference_values() {
    let panel = perf_panel(2_500, 2, 17);
    check(panel.beta().unwrap()[1].beta, 0.008960806542834614);
    check(panel.greeks(0.02).unwrap()[1].alpha, -0.07785738933378505);
    check(panel.tracking_error().unwrap()[1], 0.25590269403081073);
    check(panel.information_ratio().unwrap()[1], 0.002154143679793929);
    check(panel.r_squared().unwrap()[1], 8.025970403210108e-5);
    check(panel.capture_ratio().unwrap()[1], -0.100117032331539);

    let perf = perf_from_returns(2_500, 71);
    check(
        perf.rolling_returns(0, 63).unwrap().values[0],
        0.034574540835629275,
    );
    check(
        perf.rolling_volatility(0, 63).unwrap().values[0],
        0.1801470179751113,
    );
    check(
        perf.rolling_sortino(0, 63, 0.0).unwrap().values[0],
        1.2736781106765467,
    );
    check(perf.ulcer_index().unwrap()[0], 0.39009935634035553);
    check(perf.sortino(0.0).unwrap()[0], -0.43447151703495507);
    check(perf.calmar().unwrap()[0], -0.15642313074735592);
    check(perf.cdar(0.95).unwrap()[0], -0.6180417257282981);
    // Calendar January, 30 daily observations after the January 1 baseline.
    check(
        perf.periodic_returns(PeriodKind::Monthly).unwrap()[0][0].value,
        0.011187379502237249,
    );

    let panel = perf_panel(2_500, 3, 73);
    check_summary(
        &panel.summary(0.02, 0.0, 0.0, 0.95).unwrap(),
        -0.10049014388561112,
    );

    for (n, seed, expected) in [
        (500, 801, -0.07168515802151973),
        (2_500, 2801, -0.023901950690335277),
        (10_000, 10301, 0.0009630847398111038),
    ] {
        check(perf_panel(n, 2, seed).beta().unwrap()[1].beta, expected);
    }
    for (n, seed, expected) in [
        (500, 901, -0.07822258642027496),
        (2_500, 2901, -0.10319239624676729),
        (10_000, 10401, 0.0027956389118937055),
    ] {
        let summary = perf_panel(n, 3, seed).summary(0.02, 0.0, 0.0, 0.95);
        check_summary(&summary.unwrap(), expected);
    }
    for (n, seed, expected) in [
        (2_500, 3001, 0.1925585949561822),
        (10_000, 10501, 0.17744016120582695),
        (25_000, 25501, 0.18255053533330462),
    ] {
        let rolling = perf_from_returns(n, seed).rolling_volatility(0, 63);
        check(rolling.unwrap().values[0], expected);
    }
    for (n, seed, expected) in [
        (2_500, 3101, -5.153312586723595),
        (10_000, 10601, -0.19729959117279125),
        (25_000, 25601, -0.5578362297431966),
    ] {
        let rolling = perf_from_returns(n, seed).rolling_sortino(0, 63, 0.0);
        check(rolling.unwrap().values[0], expected);
    }
}

fn bench_risk_and_drawdown(c: &mut Criterion) {
    check_reference_values();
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

fn bench_benchmark_and_rolling(c: &mut Criterion) {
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

fn bench_aggregation_and_factors(c: &mut Criterion) {
    let perf = perf_panel(2_500, 4, 81);
    let rf = vec![0.02; perf.get_active_dates().len()];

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
}

fn bench_scaling(c: &mut Criterion) {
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
    bench_risk_and_drawdown,
    bench_benchmark_and_rolling,
    bench_aggregation_and_factors,
    bench_scaling,
);
criterion_main!(benches);
