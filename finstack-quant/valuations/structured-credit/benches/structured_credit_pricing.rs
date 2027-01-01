//! Structured credit pricing benchmarks.
//!
//! - PV by deal type (ABS, CLO, CMBS, RMBS) and at 100 assets
//! - Waterfall cashflows
//! - WAL, duration, spread duration and CS01
//! - Pool metrics (WAS, WAM, WARF), price metrics and a ten-metric request

#[path = "support/pool_deal.rs"]
mod pool_deal;
#[path = "../../benches/support/mod.rs"]
mod support;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::results::ValuationResult;
use finstack_quant_valuations_structured_credit::structured_credit::DealType;
use pool_deal::{create_deal, create_market, test_date};
use std::hint::black_box;

/// Untimed shape check, so a failed setup is not timed as pricing.
fn check_usd(value: &Money) {
    assert_eq!(value.currency(), Currency::USD);
    assert!(value.amount().is_finite());
}

fn check_metrics(result: &ValuationResult, metrics: &[MetricId]) {
    check_usd(&result.value);
    for metric in metrics {
        assert!(
            result.metric(metric.clone()).is_some_and(f64::is_finite),
            "{metric}"
        );
    }
}

// NPV Benchmarks by Deal Type

fn bench_npv_by_deal_type(c: &mut Criterion) {
    let mut group = c.benchmark_group("structured_credit_npv");

    for deal_type in [DealType::Abs, DealType::Clo, DealType::Cmbs, DealType::Rmbs].iter() {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{:?}", deal_type)),
            deal_type,
            |b, _| {
                let market = create_market();
                let as_of = test_date();
                let deal = create_deal(*deal_type, 10);
                support::bench(
                    b,
                    || {
                        deal.value(black_box(&market), black_box(as_of))
                            .expect("structured-credit NPV")
                    },
                    check_usd,
                );
            },
        );
    }
    group.finish();
}

// Cashflow Generation Benchmarks

fn bench_cashflow_generation(c: &mut Criterion) {
    let mut group = c.benchmark_group("structured_credit_cashflows");

    {
        let num_assets = &50;
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}assets", num_assets)),
            num_assets,
            |b, _| {
                let market = create_market();
                let as_of = test_date();
                let deal = create_deal(DealType::Clo, *num_assets);
                support::bench(
                    b,
                    || {
                        CashflowProvider::get_settlements(
                            &deal,
                            black_box(&market),
                            black_box(as_of),
                            black_box(as_of),
                            true,
                        )
                        .expect("structured-credit waterfall cashflows")
                    },
                    |flows| assert!(!flows.is_empty()),
                );
            },
        );
    }
    group.finish();
}

// Risk Metrics Benchmarks

fn bench_wal_calculation(c: &mut Criterion) {
    let mut group = c.benchmark_group("structured_credit_wal");

    for deal_type in [DealType::Clo, DealType::Rmbs].iter() {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{:?}", deal_type)),
            deal_type,
            |b, _| {
                let market = create_market();
                let as_of = test_date();
                let deal = create_deal(*deal_type, 20);
                support::bench(
                    b,
                    || {
                        deal.price_with_metrics(
                            black_box(&market),
                            black_box(as_of),
                            black_box(&[MetricId::WAL]),
                            finstack_quant_valuations_core::instruments::PricingOptions::default(),
                        )
                        .expect("structured-credit WAL")
                    },
                    |result| check_metrics(result, &[MetricId::WAL]),
                );
            },
        );
    }
    group.finish();
}

fn bench_duration_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("structured_credit_duration");

    group.bench_function("duration_suite", |b| {
        let market = create_market();
        let as_of = test_date();
        let deal = create_deal(DealType::Clo, 25);
        let metrics = vec![MetricId::DurationMod, MetricId::SpreadDuration];
        support::bench(
            b,
            || {
                deal.price_with_metrics(
                    black_box(&market),
                    black_box(as_of),
                    black_box(&metrics),
                    finstack_quant_valuations_core::instruments::PricingOptions::default(),
                )
                .expect("structured-credit duration metrics")
            },
            |result| check_metrics(result, &metrics),
        );
    });
    group.finish();
}

fn bench_cs01(c: &mut Criterion) {
    let mut group = c.benchmark_group("structured_credit_cs01");

    {
        let num_assets = &50;
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}assets", num_assets)),
            num_assets,
            |b, _| {
                let market = create_market();
                let as_of = test_date();
                let deal = create_deal(DealType::Clo, *num_assets);
                support::bench(
                    b,
                    || {
                        deal.price_with_metrics(
                            black_box(&market),
                            black_box(as_of),
                            black_box(&[MetricId::Cs01]),
                            finstack_quant_valuations_core::instruments::PricingOptions::default(),
                        )
                        .expect("structured-credit CS01")
                    },
                    |result| check_metrics(result, &[MetricId::Cs01]),
                );
            },
        );
    }
    group.finish();
}

// AssetPool Metrics Benchmarks

fn bench_pool_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("structured_credit_pool_metrics");

    {
        let num_assets = &100;
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}assets", num_assets)),
            num_assets,
            |b, _| {
                let market = create_market();
                let as_of = test_date();
                let deal = create_deal(DealType::Clo, *num_assets);
                let pool_metrics = vec![MetricId::CloWas, MetricId::WAM];
                support::bench(
                    b,
                    || {
                        deal.price_with_metrics(
                            black_box(&market),
                            black_box(as_of),
                            black_box(&pool_metrics),
                            finstack_quant_valuations_core::instruments::PricingOptions::default(),
                        )
                        .expect("structured-credit pool metrics")
                    },
                    |result| check_metrics(result, &pool_metrics),
                );
            },
        );
    }
    group.finish();
}

fn bench_warf_calculation(c: &mut Criterion) {
    let mut group = c.benchmark_group("structured_credit_warf");

    {
        let num_assets = &100;
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}assets", num_assets)),
            num_assets,
            |b, _| {
                let market = create_market();
                let as_of = test_date();
                let deal = create_deal(DealType::Clo, *num_assets);
                support::bench(
                    b,
                    || {
                        deal.price_with_metrics(
                            black_box(&market),
                            black_box(as_of),
                            black_box(&[MetricId::CloWarf]),
                            finstack_quant_valuations_core::instruments::PricingOptions::default(),
                        )
                        .expect("structured-credit WARF")
                    },
                    |result| check_metrics(result, &[MetricId::CloWarf]),
                );
            },
        );
    }
    group.finish();
}

// Price Metrics Benchmarks

fn bench_price_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("structured_credit_prices");

    group.bench_function("price_suite", |b| {
        let market = create_market();
        let as_of = test_date();
        let deal = create_deal(DealType::Abs, 20);
        let price_metrics = vec![
            MetricId::DirtyPrice,
            MetricId::CleanPrice,
            MetricId::Accrued,
        ];
        support::bench(
            b,
            || {
                deal.price_with_metrics(
                    black_box(&market),
                    black_box(as_of),
                    black_box(&price_metrics),
                    finstack_quant_valuations_core::instruments::PricingOptions::default(),
                )
                .expect("structured-credit price metrics")
            },
            |result| check_metrics(result, &price_metrics),
        );
    });
    group.finish();
}

// Full Metrics Suite Benchmark

fn bench_full_metrics_suite(c: &mut Criterion) {
    let mut group = c.benchmark_group("structured_credit_full_metrics");

    group.bench_function("all_metrics", |b| {
        let market = create_market();
        let as_of = test_date();
        let deal = create_deal(DealType::Clo, 50);
        let all_metrics = vec![
            MetricId::DirtyPrice,
            MetricId::CleanPrice,
            MetricId::Accrued,
            MetricId::WAL,
            MetricId::DurationMod,
            MetricId::SpreadDuration,
            MetricId::Cs01,
            MetricId::CloWas,
            MetricId::WAM,
            MetricId::CloWarf,
        ];
        support::bench(
            b,
            || {
                deal.price_with_metrics(
                    black_box(&market),
                    black_box(as_of),
                    black_box(&all_metrics),
                    finstack_quant_valuations_core::instruments::PricingOptions::default(),
                )
                .expect("structured-credit full metric suite")
            },
            |result| check_metrics(result, &all_metrics),
        );
    });
    group.finish();
}

// Scaling Benchmarks

fn bench_scaling_with_pool_size(c: &mut Criterion) {
    let mut group = c.benchmark_group("structured_credit_scaling");

    {
        let num_assets = &100;
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}assets", num_assets)),
            num_assets,
            |b, _| {
                let market = create_market();
                let as_of = test_date();
                let deal = create_deal(DealType::Clo, *num_assets);
                support::bench(
                    b,
                    || {
                        deal.value(black_box(&market), black_box(as_of))
                            .expect("structured-credit scaled NPV")
                    },
                    check_usd,
                );
            },
        );
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_npv_by_deal_type,
    bench_cashflow_generation,
    bench_wal_calculation,
    bench_duration_metrics,
    bench_cs01,
    bench_pool_metrics,
    bench_warf_calculation,
    bench_price_metrics,
    bench_full_metrics_suite,
    bench_scaling_with_pool_size
);
criterion_main!(benches);
