//! Portfolio metrics aggregation benchmarks.
//!
//! - `portfolio_metrics_only` — `aggregate_metrics` on a valued mixed book
//! - `portfolio_metrics_qualified` — the same with a distinct z-spread CS01 key per position
//! - `portfolio_value_metrics` — `value_portfolio` followed by `aggregate_metrics`
//! - `portfolio_metrics_export` — `metrics_to_table` and `positions_to_table`

#[path = "bench_common.rs"]
mod bench_common;
#[path = "support/qualified.rs"]
mod qualified;

use bench_common::{BookTerms, create_market_context, create_portfolio};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_portfolio::dataframe::{metrics_to_table, positions_to_table};
use finstack_quant_portfolio::metrics::aggregate_metrics;
use finstack_quant_portfolio::valuation::{
    PortfolioValuation, PortfolioValuationOptions, value_portfolio,
};
use qualified::qualified_valuation;
use std::cell::LazyCell;
use std::hint::black_box;

fn valued_book(num_positions: usize) -> PortfolioValuation {
    value_portfolio(
        &create_portfolio(num_positions, &BookTerms::default()),
        &create_market_context(),
        &FinstackConfig::default(),
        &PortfolioValuationOptions::default(),
    )
    .expect("portfolio valuation")
}

fn bench_metrics_only(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_metrics_only");
    for num_positions in [63_usize, 64, 250, 3_000] {
        // Criterion calls the closure below once per sample. Value the book only once.
        let valuation = LazyCell::new(|| valued_book(num_positions));
        group.bench_function(
            BenchmarkId::from_parameter(format!("{num_positions}pos")),
            |b| {
                let valuation = &*valuation;
                b.iter(|| aggregate_metrics(black_box(valuation)).expect("metric aggregation"));
            },
        );
    }
    group.finish();
}

fn bench_qualified_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_metrics_qualified");
    for count in [250_usize, 3_000] {
        group.bench_function(format!("{count}pos"), |b| {
            let valuation = qualified_valuation(count);
            let aggregate =
                || aggregate_metrics(black_box(&valuation)).expect("metric aggregation");
            assert!(aggregate().aggregated.len() >= count, "one key per bond");
            b.iter(aggregate);
        });
    }
    group.finish();
}

fn bench_value_and_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_value_metrics");
    group.bench_function(BenchmarkId::from_parameter("250pos"), |b| {
        let market = create_market_context();
        let config = FinstackConfig::default();
        let portfolio = create_portfolio(250, &BookTerms::default());
        let options = PortfolioValuationOptions::default();
        b.iter(|| {
            let valuation = value_portfolio(
                black_box(&portfolio),
                black_box(&market),
                black_box(&config),
                &options,
            )
            .expect("portfolio valuation");
            aggregate_metrics(black_box(&valuation)).expect("metric aggregation")
        });
    });
    group.finish();
}

fn bench_metrics_export(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_metrics_export");
    group.bench_function("metrics_to_table_250pos", |b| {
        let metrics = aggregate_metrics(&valued_book(250)).expect("metric aggregation");
        b.iter(|| metrics_to_table(black_box(&metrics)).expect("metrics table export"));
    });
    group.bench_function("positions_to_table_250pos", |b| {
        let valuation = valued_book(250);
        b.iter(|| positions_to_table(black_box(&valuation)).expect("positions table export"));
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_metrics_only,
    bench_qualified_metrics,
    bench_value_and_metrics,
    bench_metrics_export
);
criterion_main!(benches);
