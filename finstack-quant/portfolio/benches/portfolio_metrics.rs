//! Portfolio metrics aggregation benchmarks.
//!
//! Measures `aggregate_metrics` independently from valuation so regressions in
//! the O(P × M) aggregation loop, FX conversion, and neumaier summation are
//! visible without being swamped by instrument-pricing cost.
//!
//! Benchmark groups:
//! - `portfolio_metrics_only`   — pre-valued portfolio, bench just `aggregate_metrics`
//! - `portfolio_metrics_qualified` — one distinct z-spread CS01 key per position
//! - `portfolio_value_metrics`  — full pipeline: `value_portfolio` + `aggregate_metrics`
//! - `portfolio_metrics_export` — `metrics_to_table` / `positions_to_table` on a valued book

#[path = "bench_common.rs"]
mod bench_common;

#[path = "support/validity.rs"]
mod validity;

use bench_common::{create_institutional_portfolio, create_market_context};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::{currency::Currency, math::Compounding, money::Money};
use finstack_quant_portfolio::metrics::{PortfolioMetrics, aggregate_metrics};
use finstack_quant_portfolio::valuation::{
    PortfolioValuation, PortfolioValuationOptions, RequestedMetrics, value_portfolio,
};
use finstack_quant_portfolio::{
    Portfolio,
    position::{Position, PositionUnit},
    types::Entity,
};
use finstack_quant_portfolio::{dataframe::metrics_to_table, dataframe::positions_to_table};
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::metrics::{MetricAggregation, MetricId};
use std::hint::black_box;
use std::sync::Arc;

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
    // ACT/360 deposits, 730 days at 4%, ACT/365F D(2) .915/.9325/.905.
    // Central ±1 bp continuous shocks, USD/EUR/GBP, micro-unit rounding.
    for (id, target) in [
        ("POS_0", -197.843334652289),
        ("POS_1", -403.254447132808),
        ("POS_2", -587.043337246956),
    ] {
        assert!((metrics.by_position[id].metrics[&MetricId::Dv01] - target).abs() < 1e-6);
    }
    assert_eq!(valuation.position_values["POS_1"].fx_rate, Some(1.1));
    assert_eq!(valuation.position_values["POS_2"].fx_rate, Some(1.25));
    let groups = match metrics.get_metric("dv01") {
        Some(total) => std::slice::from_ref(total),
        None => metrics.subtotals["dv01"].as_slice(),
    };
    assert_eq!(groups.len(), 1);
    let total = metrics.get_total("dv01").expect("single USD DV01 total");
    let group = &groups[0];
    assert!(group.missing_positions.is_empty());
    assert_eq!(group.currency, Some(Currency::USD));
    assert_eq!(group.basis.aggregation, MetricAggregation::NativeMoney);
    // Independent full-book USD DV01 rollups (central ±1 bp continuous zero
    // shifts, forward +1 bp for variance swaps, EUR 1.10 / GBP 1.25). A cent
    // covers quadrature and spread-solve tolerances on options and tranches.
    let (expected_total, tol, expected_entities): (f64, f64, &[(&str, f64)]) =
        match valuation.position_values.len() {
            3 => (
                -1_375.227_398_057_072,
                1e-6,
                &[
                    ("FUND_1", -197.843_334_652_289),
                    ("FUND_2", -443.579_891_846_088),
                    ("FUND_3", -733.804_171_558_695),
                ],
            ),
            63 => (
                -8_503.866_326_114_9,
                0.01,
                &[
                    ("FUND_1", -2_453.266_469_312_4),
                    ("FUND_2", -10_017.714_125_217_3),
                    ("FUND_3", 4_125.388_936_136_5),
                    ("FUND_4", -79.137_333_860_9),
                    ("FUND_5", -79.137_333_860_9),
                ],
            ),
            64 => (
                -8_523.650_659_580_1,
                0.01,
                &[
                    ("FUND_1", -2_453.266_469_312_4),
                    ("FUND_2", -10_017.714_125_217_3),
                    ("FUND_3", 4_125.388_936_136_5),
                    ("FUND_4", -98.921_667_326_1),
                    ("FUND_5", -79.137_333_860_9),
                ],
            ),
            250 => (
                -79_699.530_892_742_1,
                0.01,
                &[
                    ("FUND_1", -3_665.299_413_619_3),
                    ("FUND_2", -35_387.901_583_283_7),
                    ("FUND_3", -19_848.353_254_902_3),
                    ("FUND_4", 1_530.868_574_305_8),
                    ("FUND_5", -22_328.845_215_242_6),
                ],
            ),
            3_000 => (
                -8_186_539.275_011_306,
                0.01,
                &[
                    ("FUND_1", -1_735_004.768_322_983),
                    ("FUND_2", -1_414_043.061_897_543),
                    ("FUND_3", -1_769_766.610_683_753),
                    ("FUND_4", -1_452_331.248_614_195),
                    ("FUND_5", -1_815_393.585_491_856),
                ],
            ),
            other => panic!("unexpected portfolio position count {other}"),
        };
    assert!(
        (total - expected_total).abs() < tol,
        "dv01 total {total} vs {expected_total}"
    );
    assert_eq!(group.by_entity.len(), expected_entities.len());
    for &(entity, target) in expected_entities {
        let actual = group.by_entity[entity];
        assert!(
            (actual - target).abs() < tol,
            "{entity} dv01 {actual} vs {target}"
        );
    }
    for position in metrics.by_position.values() {
        assert!(position.metrics.values().all(|value| value.is_finite()));
    }
}

// aggregate_metrics in isolation (valuation pre-computed outside bench loop)

fn bench_metrics_only(c: &mut Criterion) {
    // Isolate the common discount basis on a real three-currency sub-book.
    // The USD conversion table uses EUR/USD 1.10 and GBP/USD 1.25.
    let mut deposits = create_institutional_portfolio(63);
    deposits
        .set_positions(deposits.positions()[..3].to_vec())
        .expect("three deposits");
    let valuation = value_portfolio(
        &deposits,
        &create_market_context(),
        &FinstackConfig::default(),
        &PortfolioValuationOptions::default(),
    )
    .expect("discount risk");
    let risk = aggregate_metrics(&valuation).expect("deposit aggregation");
    check_metrics(&risk, &valuation);
    let dv01 = risk.get_metric("dv01").expect("single discount basis");
    assert!((dv01.total + 1_375.227_398_057_072).abs() < 1e-6);
    for (entity, target) in [
        ("FUND_1", -197.843334652289),
        ("FUND_2", -443.579891846088),
        ("FUND_3", -733.804171558695),
    ] {
        assert!((dv01.by_entity[entity] - target).abs() < 1e-6);
    }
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
            let mut builder = Portfolio::builder("QUALIFIED")
                .base_currency(Currency::USD)
                .as_of(bench_common::base_date())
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
                    bench_common::base_date(),
                    time::macros::date!(2026 - 01 - 01),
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
            let portfolio = builder.build().expect("qualified book");
            let options = PortfolioValuationOptions {
                strict_risk: true,
                metrics: RequestedMetrics::Only(vec![MetricId::Cs01]),
            };
            let valuation =
                value_portfolio(&portfolio, &market, &FinstackConfig::default(), &options)
                    .expect("qualified spread risk");
            validity::valuation(&portfolio, &valuation, &[MetricId::Cs01]);

            validity::bench(
                b,
                || aggregate_metrics(black_box(&valuation)).expect("qualified metric aggregation"),
                |metrics| {
                    assert_eq!(metrics.by_position.len(), count);
                    assert_eq!(
                        metrics
                            .aggregated
                            .keys()
                            .filter(|key| key.as_str().starts_with("cs01::"))
                            .count(),
                        count
                    );
                    assert!(metrics.degraded_positions.is_empty());
                    assert!(metrics.skipped_metrics.is_empty());
                    assert!(metrics.unaggregated_metrics.is_empty());
                    // USD/EUR discount factors .96/.97, one-year continuous
                    // z-spread +1 bp on 100k principal. EUR/USD = 1.10.
                    // Allow sub-micro currency rounding on the spread solve.
                    for i in 0..count {
                        let (native, total, entity) = if i % 2 == 0 {
                            (-9.599520016, -9.599520016, "DOMESTIC")
                        } else {
                            (-9.699515016, -10.669466518, "FOREIGN")
                        };
                        let name = format!("P{i}");
                        let id = name.as_str();
                        if entity == "FOREIGN" {
                            assert_eq!(valuation.position_values[id].fx_rate, Some(1.10));
                        }
                        let key = MetricId::composite(&MetricId::Cs01, &[&format!("B{i}")]);
                        let metric = &metrics.aggregated[&key];
                        let amount = metrics.by_position[id].metrics[&key];
                        assert!((amount - native).abs() < 1e-7, "{id}: {amount}");
                        assert!((metric.total - total).abs() < 1e-7);
                        assert_eq!(metric.basis.aggregation, MetricAggregation::NativeMoney);
                        assert_eq!(metric.currency, Some(Currency::USD));
                        assert!(metric.missing_positions.is_empty());
                        assert_eq!(metric.by_entity.len(), 1);
                        assert!((metric.by_entity[entity] - total).abs() < 1e-7);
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
