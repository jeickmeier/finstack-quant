//! Growth of each attribution method with the number of bonds, positions and curves.
//!
//! The two markets are one day and a 1 bp parallel move of a flat USD curve apart.
//! `pnl_bridge` is the baseline: it prices twice and has no factor loop.

#[path = "support/credit.rs"]
mod credit;
#[path = "support/fixtures.rs"]
mod fixtures;
#[path = "support/markets.rs"]
mod markets;

use credit::{CreditFixture, SHIFT_BP, run_attribution_with_credit_model, sample_bond_idx};
use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, ExecutionPolicy, MarketRestoreFlags, MarketSnapshot,
    TaylorAttributionConfig, attribute_pnl, attribute_pnl_metrics_based,
    attribute_return_contribution, default_waterfall_order, pnl_bridge,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::PricingOptions;
use finstack_quant_valuations::metrics::MetricId;
use fixtures::{BASE_RATE, build_flat_curve, calendar_date, return_contribution_spec};
use markets::BondMarkets;
use std::hint::black_box;
use std::sync::Arc;

const PORTFOLIO_SIZES: &[usize] = &[10, 100, 1000];

/// Two markets of `n` flat discount curves, one basis point apart.
fn multi_curve_market(n: usize) -> (MarketContext, MarketContext) {
    let as_of = calendar_date(2025, 1, 15);
    let mut t0 = MarketContext::new();
    let mut t1 = MarketContext::new();
    for i in 0..n {
        let id = format!("USD-OIS-{i}");
        t0.insert_mut(build_flat_curve(&id, as_of, BASE_RATE))
            .expect("insert market curve");
        t1.insert_mut(build_flat_curve(&id, as_of, BASE_RATE + 0.0001))
            .expect("insert market curve");
    }
    (t0, t1)
}

/// Shared inputs for every methodology. Built once per N per benchmark run
/// so we don't re-allocate curves inside `b.iter`.
struct Fixture {
    bonds: Vec<Arc<dyn Instrument>>,
    markets: BondMarkets,
}

impl Fixture {
    fn new(n: usize) -> Self {
        let markets = BondMarkets::new(SHIFT_BP);
        let bonds: Vec<Arc<dyn Instrument>> = (0..n)
            .map(|i| Arc::new(sample_bond_idx(i)) as Arc<dyn Instrument>)
            .collect();
        Self { bonds, markets }
    }
}

/// Metrics requested for the metrics-based methodology. Limited to the
/// bond-applicable subset so `price_with_metrics` does not fail under
/// strict mode; `attribute_pnl_metrics_based` handles missing metrics
/// gracefully via `measures.get()`.
fn bond_attribution_metrics() -> Vec<MetricId> {
    vec![MetricId::Dv01, MetricId::Theta, MetricId::Convexity]
}

// Per-methodology inner loops

fn run_simple_bridge(fx: &Fixture) {
    for bond in &fx.bonds {
        let pnl = pnl_bridge(
            bond,
            black_box(&fx.markets.market_t0),
            black_box(&fx.markets.market_t1),
            black_box(fx.markets.as_of_t0),
            black_box(fx.markets.as_of_t1),
            Currency::USD,
        )
        .unwrap();
        black_box(pnl);
    }
}

fn run_metrics_based(fx: &Fixture) {
    let metrics = bond_attribution_metrics();
    let opts = PricingOptions::default();
    for bond in &fx.bonds {
        let val_t0 = bond
            .price_with_metrics(
                &fx.markets.market_t0,
                fx.markets.as_of_t0,
                &metrics,
                opts.clone(),
            )
            .unwrap();
        let val_t1 = bond
            .price_with_metrics(
                &fx.markets.market_t1,
                fx.markets.as_of_t1,
                &metrics,
                opts.clone(),
            )
            .unwrap();
        let attr = attribute_pnl_metrics_based(
            bond,
            black_box(&fx.markets.market_t0),
            black_box(&fx.markets.market_t1),
            &val_t0,
            &val_t1,
            black_box(fx.markets.as_of_t0),
            black_box(fx.markets.as_of_t1),
        )
        .unwrap();
        black_box(attr);
    }
}

/// Metrics-based attribution with valuations prepared outside the loop, so
/// the measured cost is the linear decomposition rather than `price_with_metrics`.
fn run_metrics_based_precomputed(
    fx: &Fixture,
    vals: &[(
        finstack_quant_valuations::results::ValuationResult,
        finstack_quant_valuations::results::ValuationResult,
    )],
) {
    for (bond, (val_t0, val_t1)) in fx.bonds.iter().zip(vals) {
        let attr = attribute_pnl_metrics_based(
            bond,
            black_box(&fx.markets.market_t0),
            black_box(&fx.markets.market_t1),
            val_t0,
            val_t1,
            black_box(fx.markets.as_of_t0),
            black_box(fx.markets.as_of_t1),
        )
        .unwrap();
        black_box(attr);
    }
}

fn run_parallel(fx: &Fixture, policy: ExecutionPolicy) {
    for bond in &fx.bonds {
        let attr = attribute_pnl(
            &AttributionMethod::Parallel,
            &AttributionRequest {
                execution_policy: policy,
                ..AttributionRequest::new(
                    bond,
                    black_box(&fx.markets.market_t0),
                    black_box(&fx.markets.market_t1),
                    black_box(fx.markets.as_of_t0),
                    black_box(fx.markets.as_of_t1),
                    &fx.markets.config,
                )
            },
        )
        .unwrap();
        black_box(attr);
    }
}

fn run_waterfall(fx: &Fixture, factor_order: &[finstack_quant_attribution::AttributionFactor]) {
    for bond in &fx.bonds {
        let attr = attribute_pnl(
            &AttributionMethod::Waterfall(factor_order.to_vec()),
            &AttributionRequest {
                strict_validation: false,
                model_params_t0: None,
                ..AttributionRequest::new(
                    bond,
                    black_box(&fx.markets.market_t0),
                    black_box(&fx.markets.market_t1),
                    black_box(fx.markets.as_of_t0),
                    black_box(fx.markets.as_of_t1),
                    &fx.markets.config,
                )
            },
        )
        .unwrap();
        black_box(attr);
    }
}

fn run_taylor(fx: &Fixture, taylor_cfg: &TaylorAttributionConfig) {
    for bond in &fx.bonds {
        let attr = attribute_pnl(
            &AttributionMethod::Taylor(taylor_cfg.clone()),
            &AttributionRequest {
                execution_policy: ExecutionPolicy::Parallel,
                ..AttributionRequest::new(
                    bond,
                    black_box(&fx.markets.market_t0),
                    black_box(&fx.markets.market_t1),
                    black_box(fx.markets.as_of_t0),
                    black_box(fx.markets.as_of_t1),
                    &finstack_quant_core::config::FinstackConfig::default(),
                )
            },
        )
        .unwrap();
        black_box(attr);
    }
}

// Criterion entry point

fn bench_attribution_scale(c: &mut Criterion) {
    let mut group = c.benchmark_group("attribution");
    // 1,000 bonds take too long at the default of 100 samples.
    group.sample_size(10);

    let waterfall_order = default_waterfall_order();
    let taylor_cfg = TaylorAttributionConfig::default();

    for &n in PORTFOLIO_SIZES {
        let fx = Fixture::new(n);
        group.throughput(Throughput::Elements(n as u64));

        group.bench_with_input(BenchmarkId::new("simple_bridge", n), &fx, |b, fx| {
            b.iter(|| run_simple_bridge(fx));
        });

        group.bench_with_input(BenchmarkId::new("metrics_based", n), &fx, |b, fx| {
            b.iter(|| run_metrics_based(fx));
        });

        let metrics = bond_attribution_metrics();
        let opts = PricingOptions::default();
        let precomputed: Vec<_> = fx
            .bonds
            .iter()
            .map(|bond| {
                (
                    bond.price_with_metrics(
                        &fx.markets.market_t0,
                        fx.markets.as_of_t0,
                        &metrics,
                        opts.clone(),
                    )
                    .unwrap(),
                    bond.price_with_metrics(
                        &fx.markets.market_t1,
                        fx.markets.as_of_t1,
                        &metrics,
                        opts.clone(),
                    )
                    .unwrap(),
                )
            })
            .collect();
        group.bench_with_input(
            BenchmarkId::new("metrics_based_precomputed", n),
            &fx,
            |b, fx| {
                b.iter(|| run_metrics_based_precomputed(fx, &precomputed));
            },
        );

        group.bench_with_input(BenchmarkId::new("parallel", n), &fx, |b, fx| {
            b.iter(|| run_parallel(fx, ExecutionPolicy::Parallel));
        });

        group.bench_with_input(BenchmarkId::new("parallel_serial", n), &fx, |b, fx| {
            b.iter(|| run_parallel(fx, ExecutionPolicy::Serial));
        });

        group.bench_with_input(BenchmarkId::new("waterfall", n), &fx, |b, fx| {
            b.iter(|| run_waterfall(fx, &waterfall_order));
        });

        group.bench_with_input(BenchmarkId::new("taylor", n), &fx, |b, fx| {
            b.iter(|| run_taylor(fx, &taylor_cfg));
        });
    }

    group.finish();
}

// Credit factor model

fn bench_attribution_with_credit_model(c: &mut Criterion) {
    const CREDIT_N: usize = 200;
    let mut group = c.benchmark_group("attribution_credit");
    group.sample_size(10);
    group.throughput(Throughput::Elements(CREDIT_N as u64));

    let fx = CreditFixture::new(CREDIT_N);
    group.bench_function("parallel_with_credit_model/200", |b| {
        b.iter(|| run_attribution_with_credit_model(&fx));
    });

    group.finish();
}

fn bench_return_contribution_scale(c: &mut Criterion) {
    let mut group = c.benchmark_group("return_contribution");
    group.sample_size(20);
    for &n in &[100_usize, 1_000, 10_000] {
        let spec = return_contribution_spec(n, false);
        let brinson = return_contribution_spec(n, true);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::new("gross", n), &spec, |b, spec| {
            b.iter(|| black_box(attribute_return_contribution(spec).unwrap()));
        });
        group.bench_with_input(BenchmarkId::new("brinson", n), &brinson, |b, spec| {
            b.iter(|| black_box(attribute_return_contribution(spec).unwrap()));
        });
    }
    group.finish();
}

fn bench_snapshot_scale(c: &mut Criterion) {
    let mut group = c.benchmark_group("snapshot_extract_restore");
    group.sample_size(20);
    for &n in &[1_usize, 10, 50] {
        let (t0, t1) = multi_curve_market(n);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_with_input(BenchmarkId::new("rates", n), &(t0, t1), |b, (t0, t1)| {
            b.iter(|| {
                let snap = MarketSnapshot::extract(black_box(t0), MarketRestoreFlags::RATES);
                let restored =
                    MarketSnapshot::restore_market(black_box(t1), &snap, MarketRestoreFlags::RATES)
                        .unwrap();
                black_box(restored);
            });
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_attribution_scale,
    bench_attribution_with_credit_model,
    bench_return_contribution_scale,
    bench_snapshot_scale
);
criterion_main!(benches);
