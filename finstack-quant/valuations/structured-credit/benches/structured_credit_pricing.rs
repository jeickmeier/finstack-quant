//! Structured credit pricing benchmarks.
//!
//! Measures performance of structured credit operations across deal types:
//! - NPV calculation (ABS, CLO, CMBS, RMBS)
//! - Cashflow generation with waterfall
//! - Risk metrics (WAL, duration, spread duration)
//! - AssetPool metrics (WAC, WAS, WARF, diversity)
//! - Deal-specific metrics
//! - Scaling with pool size
//!
//! Market Standards Review (Week 5)

#[path = "../../benches/support/mod.rs"]
mod support;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CreditRating;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_core::results::ValuationResult;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, PoolAsset, StandardDealParams, StructuredCredit, Tranche, TrancheStructure,
};
use std::hint::black_box;
use time::Month;

fn test_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

fn maturity_date() -> Date {
    Date::from_calendar_date(2030, Month::December, 31).unwrap()
}

fn closing_date() -> Date {
    Date::from_calendar_date(2024, Month::January, 1).unwrap()
}

// Helper to create a pool with a specified number of assets
fn create_pool(deal_type: DealType, num_assets: usize) -> AssetPool {
    let mut pool = AssetPool::new("POOL", deal_type, Currency::USD).with_rating_factor_table(
        serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../models/tests/data/rating_factors.json"
        )))
        .expect("synthetic rating-factor snapshot"),
    );
    let asset_balance = match num_assets {
        10 => 1_000_000.0,
        20 => 500_000.0,
        25 => 400_000.0,
        50 => 200_000.0,
        100 => 100_000.0,
        _ => unreachable!("benchmark pool sizes"),
    };

    for i in 0..num_assets {
        let asset = PoolAsset::fixed_rate_bond(
            format!("ASSET-{:03}", i + 1),
            Money::new(asset_balance, Currency::USD).expect("valid money fixture"),
            0.05 + (i as f64 * 0.001), // Vary rates slightly
            Date::from_calendar_date(2028 + (i % 3) as i32, Month::January, 1).unwrap(),
            DayCount::Act360,
        )
        .with_rating(CreditRating::BBB);

        pool.assets.push(asset);
    }
    pool
}

// Create tranches with realistic structure
fn create_tranches() -> TrancheStructure {
    let senior = Tranche::new(
        "SENIOR",
        0.0,
        70.0, // 70% senior
        TrancheSeniority::Senior,
        Money::new(7_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(35, 3),
        },
        maturity_date(),
    )
    .unwrap();

    let mezz = Tranche::new(
        "MEZZ",
        70.0,
        90.0, // 20% mezzanine
        TrancheSeniority::Mezzanine,
        Money::new(2_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        },
        maturity_date(),
    )
    .unwrap();

    let equity = Tranche::new(
        "EQUITY",
        90.0,
        100.0, // 10% equity
        TrancheSeniority::Equity,
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(12, 2),
        },
        maturity_date(),
    )
    .unwrap();

    TrancheStructure::new(vec![senior, mezz, equity]).unwrap()
}

fn create_market() -> MarketContext {
    let base = test_date();
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.96),
            (3.0, 0.88),
            (5.0, 0.78),
            (10.0, 0.60),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
}

fn create_deal(deal_type: DealType, num_assets: usize) -> StructuredCredit {
    let pool = create_pool(deal_type, num_assets);
    let tranches = create_tranches();

    let id = format!("{deal_type:?}-BENCHMARK");
    let (close, legal) = (closing_date(), maturity_date());
    let mut deal = StructuredCredit::new_standard(
        deal_type,
        StandardDealParams {
            id: id.into(),
            pool,
            tranches,
            closing_date: close,
            maturity: legal,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");
    // Spread duration and CS01 solve the quoted settlement price's z-spread.
    deal.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);
    deal
}

fn validate_value(value: &Money) {
    assert_eq!(value.currency(), Currency::USD);
    assert!(value.amount().is_finite());
    assert!(value.amount() > 0.0);
}

fn validate_metrics(result: &ValuationResult, requested: &[MetricId]) {
    validate_value(&result.value);
    assert_eq!(result.as_of, test_date());
    assert_eq!(
        result
            .provenance
            .as_ref()
            .expect("pricing provenance")
            .model,
        ModelKey::Discounting,
    );
    for metric in requested {
        let value = result
            .metric(metric.clone())
            .unwrap_or_else(|| panic!("missing requested metric {metric}"));
        assert!(value.is_finite(), "non-finite requested metric {metric}");
    }
    assert!(
        result
            .get_measures()
            .values()
            .all(|value| value.is_finite())
    );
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
                    validate_value,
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
                    |flows| {
                        assert!(!flows.is_empty());
                        assert!(flows.windows(2).all(|pair| pair[0].0 <= pair[1].0));
                        for (date, amount) in flows {
                            assert!(*date >= as_of);
                            assert_eq!(amount.currency(), Currency::USD);
                            assert!(amount.amount().is_finite());
                        }
                        assert!(flows.iter().any(|(_, amount)| amount.amount() > 0.0));
                    },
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
                    |result| validate_metrics(result, &[MetricId::WAL]),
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
            |result| validate_metrics(result, &metrics),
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
                    |result| validate_metrics(result, &[MetricId::Cs01]),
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
                    |result| validate_metrics(result, &pool_metrics),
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
                    |result| validate_metrics(result, &[MetricId::CloWarf]),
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
            |result| validate_metrics(result, &price_metrics),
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
            |result| validate_metrics(result, &all_metrics),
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
                    validate_value,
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
