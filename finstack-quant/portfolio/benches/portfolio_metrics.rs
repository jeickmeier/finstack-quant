//! Portfolio metrics aggregation benchmarks.
//!
//! - `portfolio_metrics_only` — `aggregate_metrics` on a valued mixed book
//! - `portfolio_metrics_qualified` — the same with a distinct z-spread CS01 key per position
//! - `portfolio_value_metrics` — `value_portfolio` followed by `aggregate_metrics`
//! - `portfolio_metrics_export` — `metrics_to_table` and `positions_to_table`

#[path = "bench_common.rs"]
mod bench_common;

use bench_common::{BookTerms, base_date, create_market_context, create_portfolio};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::{currency::Currency, math::Compounding, money::Money};
use finstack_quant_portfolio::dataframe::{metrics_to_table, positions_to_table};
use finstack_quant_portfolio::metrics::aggregate_metrics;
use finstack_quant_portfolio::valuation::{
    PortfolioValuation, PortfolioValuationOptions, RequestedMetrics, value_portfolio,
};
use finstack_quant_portfolio::{
    Portfolio,
    position::{Position, PositionUnit},
    types::Entity,
};
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::metrics::MetricId;
use std::cell::LazyCell;
use std::hint::black_box;
use std::sync::Arc;
use time::macros::date;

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

/// One-year zeros, alternating between a USD and a EUR fund.
fn zero_coupon_book(count: usize) -> Portfolio {
    let mut builder = Portfolio::builder("QUALIFIED")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("DOMESTIC"))
        .entity(Entity::new("FOREIGN"));
    for i in 0..count {
        let (ccy, curve, fund) = if i % 2 == 0 {
            (Currency::USD, "USD-OIS", "DOMESTIC")
        } else {
            (Currency::EUR, "EUR-OIS", "FOREIGN")
        };
        let id = format!("B{i}");
        let bond = Bond::zero_coupon(
            id.clone(),
            Money::from((100_000_i64, ccy)),
            base_date(),
            date!(2026 - 01 - 01),
            Compounding::Continuous,
            curve,
        )
        .expect("one-year zero");
        builder = builder.position(
            Position::new(
                format!("P{i}"),
                fund,
                id,
                Arc::new(bond),
                1.0,
                PositionUnit::Units,
            )
            .expect("holding"),
        );
    }
    builder.build().expect("qualified book")
}

fn bench_qualified_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_metrics_qualified");
    let options = PortfolioValuationOptions {
        strict_risk: true,
        metrics: RequestedMetrics::Only(vec![MetricId::Cs01]),
    };
    for count in [250_usize, 3_000] {
        group.bench_function(format!("{count}pos"), |b| {
            let valuation = value_portfolio(
                &zero_coupon_book(count),
                &create_market_context(),
                &FinstackConfig::default(),
                &options,
            )
            .expect("spread risk");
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
