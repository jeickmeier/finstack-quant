//! Absolute cost of the most used `Performance` calls, at one realistic size.
//!
//! `analytics_scaling.rs` measures how the same calls grow with history length.

#[path = "support/fixtures.rs"]
mod fixtures;
#[path = "support/prices.rs"]
mod prices;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_analytics::Performance;
use finstack_quant_core::dates::PeriodKind;
use fixtures::{perf_from_returns, perf_panel, synthetic_dates, synthetic_returns};
use prices::synthetic_prices;
use std::hint::black_box;

fn bench_tail_risk(c: &mut Criterion) {
    let perf = perf_from_returns(2_500, 42);
    assert_eq!(perf.get_active_dates().len(), 2_500);
    c.bench_function("Performance::value_at_risk 2.5k", |b| {
        b.iter(|| black_box(perf.value_at_risk(0.95).expect("valid confidence")));
    });
    c.bench_function("Performance::expected_shortfall 2.5k", |b| {
        b.iter(|| black_box(perf.expected_shortfall(0.95).expect("valid confidence")));
    });

    // Rejected requests: the cost of building the error.
    c.bench_function("Performance::value_at_risk invalid confidence", |b| {
        b.iter(|| black_box(perf.value_at_risk(0.5)));
    });
    c.bench_function("Performance::expected_shortfall invalid confidence", |b| {
        b.iter(|| black_box(perf.expected_shortfall(f64::NAN)));
    });
    // The bad value is last, so validation reads the whole history.
    let mut returns = synthetic_returns(2_500, 42);
    returns[2_499] = f64::INFINITY;
    let malformed = fixtures::returns_panel(
        synthetic_dates(2_501),
        vec![returns],
        vec!["X".into()],
        None,
        PeriodKind::Daily,
    );
    c.bench_function("Performance::new invalid returns 2.5k", |b| {
        b.iter(|| black_box(Performance::new(&malformed)));
    });
}

fn bench_return_based(c: &mut Criterion) {
    let perf = perf_from_returns(2_500, 7);
    c.bench_function("Performance::volatility 2.5k", |b| {
        b.iter(|| black_box(perf.volatility(true).expect("valid volatility")));
    });
    c.bench_function("Performance::sharpe 2.5k", |b| {
        b.iter(|| black_box(perf.sharpe(0.02).expect("valid Sharpe")));
    });
}

fn bench_drawdown(c: &mut Criterion) {
    // `Performance` caches drawdown paths at construction, so the full
    // reduction from returns is timed apart from the copy of the stored path.
    let history = synthetic_returns(2_500, 11);
    c.bench_function("max_drawdown 2.5k", |b| {
        b.iter(|| {
            black_box(
                finstack_quant_analytics::max_drawdown(black_box(&history)).expect("valid returns"),
            )
        });
    });
    let perf = perf_from_returns(2_500, 11);
    assert_eq!(perf.get_drawdown_series().len(), 1);
    c.bench_function("Performance::get_drawdown_series 2.5k", |b| {
        b.iter(|| black_box(perf.get_drawdown_series()));
    });
}

fn bench_performance(c: &mut Criterion) {
    let n = 750;
    let dates = synthetic_dates(n);
    let prices_a = synthetic_prices(n - 1, 5);
    let prices_b = synthetic_prices(n - 1, 6);
    let make = || {
        Performance::new(&fixtures::prices_panel(
            dates.clone(),
            vec![prices_a.clone(), prices_b.clone()],
            vec!["A".to_string(), "B".to_string()],
            Some("B"),
            PeriodKind::Daily,
        ))
        .expect("perf")
    };
    let perf = make();
    assert_eq!(perf.get_returns().len(), 2);
    assert_eq!(perf.get_drawdown_series().len(), 2);
    c.bench_function("Performance::new 750x2 daily price paths", |b| {
        b.iter(|| black_box(make()));
    });
    c.bench_function("Performance::sharpe 750x2 price paths", |b| {
        b.iter(|| black_box(perf.sharpe(0.02).expect("valid Sharpe")));
    });
    c.bench_function("Performance::value_at_risk 750x2 price paths", |b| {
        b.iter(|| black_box(perf.value_at_risk(0.95).expect("valid confidence")));
    });
}

fn bench_rolling_greeks(c: &mut Criterion) {
    let perf = perf_panel(2_500, 2, 17);
    c.bench_function("Performance::rolling_greeks 2.5k window=63", |b| {
        b.iter(|| {
            black_box(
                perf.rolling_greeks(1, 63, 0.0)
                    .expect("rolling greeks bench input"),
            )
        });
    });
}

fn bench_multi_factor_greeks(c: &mut Criterion) {
    let perf = perf_panel(2_500, 4, 23);
    let factor_a = synthetic_returns(2_500, 23);
    let factor_b = synthetic_returns(2_500, 24);
    let factor_c = synthetic_returns(2_500, 25);
    c.bench_function("Performance::multi_factor_greeks 2.5k k=3", |b| {
        b.iter(|| {
            let factors: [&[f64]; 3] = [&factor_a, &factor_b, &factor_c];
            black_box(
                perf.multi_factor_greeks(3, &factors, 0.0)
                    .expect("multi factor regression"),
            )
        });
    });
}

fn bench_correlation_matrix(c: &mut Criterion) {
    let perf = perf_panel(1_000, 50, 31);
    let operation = || {
        perf.correlation_matrix()
            .expect("valid common-sample correlation")
    };
    assert_eq!(operation().matrix.len(), 50);
    c.bench_function("Performance::correlation_matrix 1k x 50", |b| {
        b.iter(|| black_box(operation()));
    });
}

fn bench_period_stats(c: &mut Criterion) {
    let perf = perf_from_returns(2_500, 47);
    c.bench_function("Performance::period_stats 2.5k monthly", |b| {
        b.iter(|| {
            black_box(
                perf.period_stats(0, PeriodKind::Monthly, None)
                    .expect("period stats bench"),
            )
        });
    });
}

criterion_group!(
    benches,
    bench_tail_risk,
    bench_return_based,
    bench_drawdown,
    bench_performance,
    bench_rolling_greeks,
    bench_multi_factor_greeks,
    bench_correlation_matrix,
    bench_period_stats,
);
criterion_main!(benches);
