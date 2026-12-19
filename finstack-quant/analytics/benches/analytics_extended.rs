//! Extended Criterion benchmarks covering previously uncovered analytics hot paths
//! and scaling workloads (`beta`, `greeks`, `tracking_error`, `information_ratio`,
//! `r_squared`, `capture_ratio`, `summary`,
//! `rolling_returns`, `rolling_volatility`, `rolling_sortino`, `periodic_returns`,
//! `sortino`, `calmar`, `ulcer_index`, `cdar`).

#[path = "support/fixtures.rs"]
mod fixtures;

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::dates::PeriodKind;
use finstack_quant_core::table::{TableColumnData, TableEnvelope};
use fixtures::{perf_from_returns, perf_panel};

// NumPy controls for the SplitMix64 input vectors. Calendar CAGR uses
// Act/365, volatility uses sample SD and Sortino includes all observations.
// Excess-return OLS uses 2% effective cash, capture uses geometric returns
// over 252 periods and CDaR averages the 125 deepest drawdown observations.
// Allow binary64 reduction error. These checks run outside timed closures.
fn check(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-10, "{actual} vs {expected}");
}

fn check_summary(table: &TableEnvelope, expected: f64) {
    assert_eq!(table.row_count, 3);
    assert_eq!(table.columns[1].name, "cagr");
    let TableColumnData::Float64(values) = &table.columns[1].data else {
        panic!("expected floating-point CAGR")
    };
    check(values[0], expected);
}

fn bench_extended_regression_and_benchmark(c: &mut Criterion) {
    let panel = perf_panel(2_500, 2, 17);
    check(panel.beta().unwrap()[1].beta, 0.008960806542834614);
    check(panel.greeks(0.02).unwrap()[1].alpha, -0.07785738933378505);
    check(panel.tracking_error().unwrap()[1], 0.25590269403081073);
    check(panel.information_ratio().unwrap()[1], 0.002154143679793929);
    check(panel.r_squared().unwrap()[1], 8.025970403210108e-5);
    check(panel.capture_ratio().unwrap()[1], -0.100117032331539);
    c.bench_function("Extended::beta 2.5k", |b| {
        b.iter(|| black_box(panel.beta().expect("valid beta workload")));
    });
    c.bench_function("Extended::greeks 2.5k", |b| {
        b.iter(|| black_box(panel.greeks(0.02).expect("valid greeks workload")));
    });
    c.bench_function("Extended::tracking_error 2.5k", |b| {
        b.iter(|| {
            black_box(
                panel
                    .tracking_error()
                    .expect("valid tracking_error workload"),
            )
        });
    });
    c.bench_function("Extended::information_ratio 2.5k", |b| {
        b.iter(|| {
            black_box(
                panel
                    .information_ratio()
                    .expect("valid information_ratio workload"),
            )
        });
    });
    c.bench_function("Extended::r_squared 2.5k", |b| {
        b.iter(|| black_box(panel.r_squared().expect("valid r_squared workload")));
    });
    c.bench_function("Extended::capture_ratio 2.5k", |b| {
        b.iter(|| black_box(panel.capture_ratio().expect("valid capture_ratio workload")));
    });
}

fn bench_extended_scalar_and_rolling(c: &mut Criterion) {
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
    c.bench_function("Extended::sortino 2.5k", |b| {
        b.iter(|| black_box(perf.sortino(0.0).expect("valid sortino workload")));
    });
    c.bench_function("Extended::calmar 2.5k", |b| {
        b.iter(|| black_box(perf.calmar().expect("valid calmar workload")));
    });
    c.bench_function("Extended::ulcer_index 2.5k", |b| {
        b.iter(|| black_box(perf.ulcer_index().expect("valid ulcer_index workload")));
    });
    c.bench_function("Extended::cdar 2.5k", |b| {
        b.iter(|| black_box(perf.cdar(0.95).expect("valid cdar workload")));
    });
    c.bench_function("Extended::rolling_returns 2.5k window=63", |b| {
        b.iter(|| {
            black_box(
                perf.rolling_returns(0, 63)
                    .expect("valid rolling_returns workload"),
            )
        });
    });
    c.bench_function("Extended::rolling_volatility 2.5k window=63", |b| {
        b.iter(|| {
            black_box(
                perf.rolling_volatility(0, 63)
                    .expect("valid rolling_volatility workload"),
            )
        });
    });
    c.bench_function("Extended::rolling_sortino 2.5k window=63", |b| {
        b.iter(|| {
            black_box(
                perf.rolling_sortino(0, 63, 0.0)
                    .expect("valid rolling_sortino workload"),
            )
        });
    });
    c.bench_function("Extended::periodic_returns 2.5k monthly", |b| {
        b.iter(|| {
            black_box(
                perf.periodic_returns(PeriodKind::Monthly)
                    .expect("valid periodic_returns workload"),
            )
        });
    });

    let panel = perf_panel(2_500, 3, 73);
    check_summary(
        &panel.summary(0.02, 0.0, 0.0, 0.95).unwrap(),
        -0.10049014388561112,
    );
    c.bench_function("Extended::summary 2.5k x 3", |b| {
        b.iter(|| {
            black_box(
                panel
                    .summary(0.02, 0.0, 0.0, 0.95)
                    .expect("valid summary workload"),
            )
        });
    });
}

fn bench_extended_scaling(c: &mut Criterion) {
    let mut beta_group = c.benchmark_group("scaling_extended_beta");
    for (n, seed, expected) in [
        (500usize, 801, -0.07168515802151973),
        (2500usize, 2801, -0.023901950690335277),
        (10000usize, 10301, 0.0009630847398111038),
    ] {
        let panel = perf_panel(n, 2, seed);
        check(panel.beta().unwrap()[1].beta, expected);
        beta_group.bench_with_input(BenchmarkId::from_parameter(n), &panel, |b, p| {
            b.iter(|| black_box(p.beta().expect("valid beta workload")));
        });
    }
    beta_group.finish();

    let mut summary_group = c.benchmark_group("scaling_extended_summary");
    for (n, seed, expected) in [
        (500usize, 901, -0.07822258642027496),
        (2500usize, 2901, -0.10319239624676729),
        (10000usize, 10401, 0.0027956389118937055),
    ] {
        let panel = perf_panel(n, 3, seed);
        check_summary(&panel.summary(0.02, 0.0, 0.0, 0.95).unwrap(), expected);
        summary_group.bench_with_input(BenchmarkId::from_parameter(n), &panel, |b, p| {
            b.iter(|| {
                black_box(
                    p.summary(0.02, 0.0, 0.0, 0.95)
                        .expect("valid summary workload"),
                )
            });
        });
    }
    summary_group.finish();

    let mut rvol_group = c.benchmark_group("scaling_extended_rolling_volatility");
    for (n, seed, expected) in [
        (2500usize, 3001, 0.1925585949561822),
        (10000usize, 10501, 0.17744016120582695),
        (25000usize, 25501, 0.18255053533330462),
    ] {
        let perf = perf_from_returns(n, seed);
        check(perf.rolling_volatility(0, 63).unwrap().values[0], expected);
        rvol_group.bench_with_input(BenchmarkId::from_parameter(n), &perf, |b, p| {
            b.iter(|| {
                black_box(
                    p.rolling_volatility(0, 63)
                        .expect("valid rolling_volatility workload"),
                )
            });
        });
    }
    rvol_group.finish();

    let mut rsortino_group = c.benchmark_group("scaling_extended_rolling_sortino");
    for (n, seed, expected) in [
        (2500usize, 3101, -5.153312586723595),
        (10000usize, 10601, -0.19729959117279125),
        (25000usize, 25601, -0.5578362297431966),
    ] {
        let perf = perf_from_returns(n, seed);
        check(
            perf.rolling_sortino(0, 63, 0.0).unwrap().values[0],
            expected,
        );
        rsortino_group.bench_with_input(BenchmarkId::from_parameter(n), &perf, |b, p| {
            b.iter(|| {
                black_box(
                    p.rolling_sortino(0, 63, 0.0)
                        .expect("valid rolling_sortino workload"),
                )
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
