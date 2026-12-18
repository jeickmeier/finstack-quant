//! Portfolio P&L attribution benchmarks.
//!
//! `attribute_portfolio_pnl` is the most expensive portfolio-level operation:
//! each position is repriced under T0 and T1 markets (or more, depending on
//! method), then factor contributions are FX-converted and aggregated.
//!
//! This bench uses synthetic day-over-day markets (forward rates +10bp,
//! discount factors -0.001 and selected FX moves) so
//! every code path — repricing, waterfall decomposition, FX translation, and
//! neumaier aggregation — is exercised.
//!
//! Benchmark groups:
//! - `portfolio_attribution_parallel`      — `AttributionMethod::Parallel`
//! - `portfolio_attribution_metrics_based` — `AttributionMethod::MetricsBased`

#[path = "bench_common.rs"]
mod bench_common;

use bench_common::{
    base_date, create_attribution_portfolio, create_market_context, create_t1_market_context,
    t1_date,
};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_attribution::{
    AttributionMethod, TaylorAttributionConfig, default_waterfall_order,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_portfolio::attribution::attribute_portfolio_pnl;
use std::hint::black_box;

// Independent deposit worksheet. 4% ACT/360 on USD 1mm and EUR 2mm,
// 730 days, ACT/365F opening D(2) .915/.9325. Closing D(2) .914/.9315,
// rolled one day with linear DF interpolation. EUR/USD 1.10 to 1.11.
// Half-cent tolerances apply to each reported cash amount.
fn check_attribution(
    portfolio: &finstack_quant_portfolio::Portfolio,
    n: usize,
    method: AttributionMethod,
) {
    let market = create_market_context();
    let closing = create_t1_market_context();
    let config = FinstackConfig::default();
    let run = |book| {
        attribute_portfolio_pnl(
            book,
            &market,
            &closing,
            base_date(),
            t1_date(),
            &config,
            method.clone(),
        )
        .expect("attribution preflight")
    };
    let full = run(portfolio);
    let expected = match n {
        40 => 34,
        120 => 110,
        250 => 234,
        _ => unreachable!(),
    };
    assert_eq!(full.by_position.len(), expected);
    assert!(!full.result_invalid);
    let usd = &full.by_position["POS_0"];
    assert!(
        (usd.total_pnl.amount() + 970.102592955).abs() < 0.005,
        "{:?}",
        usd.total_pnl
    );
    assert!((full.by_position["POS_1"].total_pnl.amount() + 1_991.146_295_226).abs() < 0.005);
    if matches!(
        method,
        AttributionMethod::Parallel | AttributionMethod::Waterfall(_)
    ) {
        assert!(
            (usd.carry.amount() - 108.419187491).abs() < 0.005,
            "{:?}",
            usd.carry
        );
    }
    let mut pair = portfolio.clone();
    pair.set_positions(portfolio.positions()[..2].to_vec())
        .expect("deposit pair");
    let deposits = run(&pair);
    assert!((deposits.fx_translation_pnl.amount() - 20_162.722_222_222).abs() < 0.005);
    assert!((deposits.total_pnl.amount() - 16_982.447_241_567).abs() < 0.005);
}
// Parallel attribution
//
// Each position is independently repriced under T0 and T1 markets.  Cost is
// proportional to 2 × (valuation cost per position) × num_positions.

fn bench_attribution_parallel(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_attribution_parallel");
    let market_t0 = create_market_context();
    let market_t1 = create_t1_market_context();
    let config = FinstackConfig::default();
    let as_of_t0 = base_date();
    let as_of_t1 = t1_date();

    for num_positions in [40usize, 120, 250] {
        let portfolio = create_attribution_portfolio(num_positions);
        check_attribution(&portfolio, num_positions, AttributionMethod::Parallel);
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}pos", num_positions)),
            &num_positions,
            |b, _| {
                b.iter(|| {
                    attribute_portfolio_pnl(
                        black_box(&portfolio),
                        black_box(&market_t0),
                        black_box(&market_t1),
                        black_box(as_of_t0),
                        black_box(as_of_t1),
                        black_box(&config),
                        AttributionMethod::Parallel,
                    )
                    .unwrap()
                });
            },
        );
    }
    group.finish();
}

// Metrics-based attribution
//
// Linear approximation using pre-computed sensitivities (theta, DV01, CS01).
// Much faster than Parallel but exercising the same aggregation / FX path.

fn bench_attribution_metrics_based(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_attribution_metrics_based");
    let market_t0 = create_market_context();
    let market_t1 = create_t1_market_context();
    let config = FinstackConfig::default();
    let as_of_t0 = base_date();
    let as_of_t1 = t1_date();

    for num_positions in [40usize, 120, 250] {
        let portfolio = create_attribution_portfolio(num_positions);
        check_attribution(&portfolio, num_positions, AttributionMethod::MetricsBased);
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}pos", num_positions)),
            &num_positions,
            |b, _| {
                b.iter(|| {
                    attribute_portfolio_pnl(
                        black_box(&portfolio),
                        black_box(&market_t0),
                        black_box(&market_t1),
                        black_box(as_of_t0),
                        black_box(as_of_t1),
                        black_box(&config),
                        AttributionMethod::MetricsBased,
                    )
                    .unwrap()
                });
            },
        );
    }
    group.finish();
}

// Method-owned controls
//
// Waterfall and Taylor intentionally keep financially distinct state-building
// paths. Retain explicit controls so endpoint reuse in MetricsBased cannot hide
// a regression in either method.

fn bench_attribution_method_owned_controls(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_attribution_method_owned_controls");
    group.sample_size(10);
    let market_t0 = create_market_context();
    let market_t1 = create_t1_market_context();
    let config = FinstackConfig::default();
    let as_of_t0 = base_date();
    let as_of_t1 = t1_date();
    let methods = [
        (
            "waterfall",
            AttributionMethod::Waterfall(default_waterfall_order()),
        ),
        (
            "taylor",
            AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        ),
    ];

    for num_positions in [40usize, 120] {
        let portfolio = create_attribution_portfolio(num_positions);
        for (label, method) in &methods {
            check_attribution(&portfolio, num_positions, method.clone());
            group.bench_with_input(
                BenchmarkId::new(*label, format!("{num_positions}pos")),
                method,
                |b, method| {
                    b.iter(|| {
                        attribute_portfolio_pnl(
                            black_box(&portfolio),
                            black_box(&market_t0),
                            black_box(&market_t1),
                            black_box(as_of_t0),
                            black_box(as_of_t1),
                            black_box(&config),
                            black_box(method.clone()),
                        )
                        .unwrap()
                    });
                },
            );
        }
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_attribution_parallel,
    bench_attribution_metrics_based,
    bench_attribution_method_owned_controls,
);
criterion_main!(benches);
