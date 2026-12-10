//! Portfolio metrics aggregation benchmarks.
//!
//! Measures `aggregate_metrics` independently from valuation so regressions in
//! the O(P × M) aggregation loop, FX conversion, and neumaier summation are
//! visible without being swamped by instrument-pricing cost.
//!
//! Benchmark groups:
//! - `portfolio_metrics_only`   — pre-valued portfolio, bench just `aggregate_metrics`
//! - `portfolio_metrics_qualified` — one distinct synthetic CS01 key per position
//! - `portfolio_value_metrics`  — full pipeline: `value_portfolio` + `aggregate_metrics`
//! - `portfolio_metrics_export` — `metrics_to_table` / `positions_to_table` on a valued book

#[path = "bench_common.rs"]
mod bench_common;

#[path = "support/validity.rs"]
mod validity;

use bench_common::{create_institutional_portfolio, create_market_context};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_portfolio::metrics::{PortfolioMetrics, aggregate_metrics};
use finstack_quant_portfolio::valuation::{
    PortfolioValuation, PortfolioValuationOptions, RequestedMetrics, value_portfolio,
};
use finstack_quant_portfolio::{dataframe::metrics_to_table, dataframe::positions_to_table};
use finstack_quant_valuations::metrics::{MetricAggregation, MetricBasis, MetricId, ShockBasis};
use indexmap::IndexMap;
use std::hint::black_box;

/// Require finite aggregates and a complete position-level metric export.
///
/// # Arguments
///
/// * `metrics` - Aggregated result inspected outside the timing loop.
/// * `valuation` - Preflight holding amounts, lot sizes and historical conversion rates.
fn check_metrics(metrics: &PortfolioMetrics, valuation: &PortfolioValuation) {
    assert_eq!(metrics.by_position.len(), valuation.position_values.len());
    assert!(metrics.degraded_positions.is_empty());
    assert!(metrics.skipped_metrics.is_empty());
    let base = valuation.total_base_currency.currency();
    let mut expected = IndexMap::<MetricBasis, f64>::new();
    let mut foreign_rates = 0;
    for (id, position) in &valuation.position_values {
        let result = position
            .valuation_result
            .as_ref()
            .expect("preflight values");
        let Some(raw) = result.measures.get(&MetricId::Dv01) else {
            assert!(position.inapplicable_metrics.contains(&MetricId::Dv01));
            continue;
        };
        let basis = position.metric_bases[&MetricId::Dv01];
        assert_eq!(basis.aggregation, MetricAggregation::NativeMoney);
        let fx = if position.value_native.currency() == base {
            1.0
        } else {
            foreign_rates += 1;
            position
                .fx_rate
                .expect("foreign monetary risk needs frozen FX")
        };
        let native = raw * position.metric_scale;
        assert_eq!(metrics.by_position[id].metrics[&MetricId::Dv01], native);
        *expected.entry(basis).or_default() += native * fx;
    }
    assert!(foreign_rates > 0);
    assert!(expected.values().any(|v| v.abs() > 1.0));
    let groups = match metrics.get_metric("dv01") {
        Some(total) => std::slice::from_ref(total),
        None => metrics.subtotals["dv01"].as_slice(),
    };
    assert_eq!(groups.len(), expected.len());
    assert_eq!(metrics.get_total("dv01").is_some(), groups.len() == 1);
    for group in groups {
        assert!(group.missing_positions.is_empty());
        assert_eq!(group.currency, Some(base));
        let reference = expected
            .swap_remove(&group.basis)
            .expect("distinct monetary basis");
        assert!((group.total - reference).abs() <= 1e-10 * reference.abs().max(1.0));
        assert!(group.by_entity.values().all(|value| value.is_finite()));
    }
    for position in metrics.by_position.values() {
        assert!(position.metrics.values().all(|value| value.is_finite()));
    }
}

// aggregate_metrics in isolation (valuation pre-computed outside bench loop)

fn bench_metrics_only(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_metrics_only");

    // Retain 63/64 for comparisons across the former parallel cutover.
    // Build and value only the selected case before measuring aggregation.
    for num_positions in [63_usize, 64, 250, 3_000] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}pos", num_positions)),
            &num_positions,
            |b, &num_positions| {
                let market = create_market_context();
                let config = FinstackConfig::default();
                let portfolio = create_institutional_portfolio(num_positions);
                let valuation = value_portfolio(
                    &portfolio,
                    &market,
                    &config,
                    &PortfolioValuationOptions::default(),
                )
                .expect("complete standard-risk benchmark valuation");
                validity::valuation(&portfolio, &valuation, &[MetricId::Dv01]);
                validity::bench(
                    b,
                    || {
                        aggregate_metrics(black_box(&valuation))
                            .expect("complete benchmark metric aggregation")
                    },
                    |metrics| check_metrics(metrics, &valuation),
                );
            },
        );
    }
    group.finish();
}

// Isolate the cost of distinct risk factors from the cost of pricing credit.
fn bench_qualified_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_metrics_qualified");
    for count in [250_usize, 3_000] {
        group.bench_function(format!("{count}pos"), |b| {
            let market = create_market_context();
            let portfolio = create_institutional_portfolio(count);
            let options = PortfolioValuationOptions {
                strict_risk: true,
                metrics: RequestedMetrics::Only(Vec::new()),
            };
            let mut valuation =
                value_portfolio(&portfolio, &market, &FinstackConfig::default(), &options)
                    .expect("complete PV benchmark valuation");
            validity::valuation(&portfolio, &valuation, &[]);
            for position in valuation.position_values.values_mut() {
                let result = std::sync::Arc::make_mut(
                    position.valuation_result.as_mut().expect("validated PV"),
                );
                let key = MetricId::composite(&MetricId::Cs01, &[&result.instrument_id]);
                position.metric_bases = std::sync::Arc::new(
                    [(
                        key.clone(),
                        MetricBasis::new(MetricAggregation::NativeMoney, ShockBasis::ParSpread),
                    )]
                    .into(),
                );
                result.measures = [(key, 1.0)].into();
            }

            validity::bench(
                b,
                || aggregate_metrics(black_box(&valuation)).expect("qualified metric aggregation"),
                |metrics| {
                    assert_eq!(metrics.by_position.len(), count);
                    assert_eq!(metrics.aggregated.len(), count);
                    assert!(metrics.degraded_positions.is_empty());
                    assert!(metrics.skipped_metrics.is_empty());
                    assert!(metrics.unaggregated_metrics.is_empty());
                    for ((id, position), (key, metric)) in
                        valuation.position_values.iter().zip(&metrics.aggregated)
                    {
                        let result = position.valuation_result.as_ref().expect("validated PV");
                        assert_eq!(key.as_str(), format!("cs01::{}", result.instrument_id));
                        assert_eq!(metrics.by_position[id].metrics[key], position.metric_scale);
                        let total = position.metric_scale * position.fx_rate.unwrap_or(1.0);
                        assert_eq!(metric.total, total);
                        assert_eq!(metric.basis, position.metric_bases[key]);
                        assert_eq!(metric.currency, Some(portfolio.base_currency));
                        assert!(metric.missing_positions.is_empty());
                        assert_eq!(metric.by_entity.len(), 1);
                        assert_eq!(metric.by_entity[&position.entity_id], total);
                    }
                },
            );
        });
    }
    group.finish();
}

// Full pipeline: value_portfolio + aggregate_metrics

fn bench_value_and_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_value_metrics");
    let num_positions = 250usize;
    group.bench_with_input(
        BenchmarkId::from_parameter(format!("{}pos", num_positions)),
        &num_positions,
        |b, &num_positions| {
            let market = create_market_context();
            let config = FinstackConfig::default();
            let portfolio = create_institutional_portfolio(num_positions);
            let options = PortfolioValuationOptions::default();
            let preflight = value_portfolio(&portfolio, &market, &config, &options)
                .expect("complete standard-risk benchmark valuation");
            validity::valuation(&portfolio, &preflight, &[MetricId::Dv01]);
            validity::bench(
                b,
                || {
                    let valuation = value_portfolio(
                        black_box(&portfolio),
                        black_box(&market),
                        black_box(&config),
                        &options,
                    )
                    .expect("complete standard-risk benchmark valuation");
                    aggregate_metrics(black_box(&valuation))
                        .expect("complete benchmark metric aggregation")
                },
                |metrics| check_metrics(metrics, &preflight),
            );
        },
    );
    group.finish();
}

fn bench_metrics_export(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_metrics_export");

    group.bench_function("metrics_to_table_250pos", |b| {
        let market = create_market_context();
        let config = FinstackConfig::default();
        let portfolio = create_institutional_portfolio(250);
        let valuation = value_portfolio(
            &portfolio,
            &market,
            &config,
            &PortfolioValuationOptions::default(),
        )
        .expect("complete standard-risk export fixture");
        validity::valuation(&portfolio, &valuation, &[MetricId::Dv01]);
        let metrics = aggregate_metrics(&valuation).expect("complete export metrics");
        check_metrics(&metrics, &valuation);
        let expected_rows: usize = metrics.by_position.values().map(|p| p.metrics.len()).sum();
        assert!(expected_rows > 0);
        validity::bench(
            b,
            || metrics_to_table(black_box(&metrics)).expect("metrics table export"),
            |table| assert_eq!(table.row_count, expected_rows),
        );
    });
    group.bench_function("positions_to_table_250pos", |b| {
        let market = create_market_context();
        let config = FinstackConfig::default();
        let portfolio = create_institutional_portfolio(250);
        let valuation = value_portfolio(
            &portfolio,
            &market,
            &config,
            &PortfolioValuationOptions::default(),
        )
        .expect("complete standard-risk export fixture");
        validity::valuation(&portfolio, &valuation, &[MetricId::Dv01]);
        validity::bench(
            b,
            || positions_to_table(black_box(&valuation)).expect("positions table export"),
            |table| assert_eq!(table.row_count, 250),
        );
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
