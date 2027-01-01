//! Structured-credit stochastic pricing benchmarks.
//!
//! - Deterministic waterfall PV (`value`), which isolates the non-Monte Carlo cost
//! - Monte Carlo PV at 100 and 1,000 paths, with antithetic variates on and off
//!
//! The discount curve has ten knots.

#[path = "../../benches/support/discount.rs"]
mod discount;
#[path = "../../benches/support/mod.rs"]
mod support;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::results::structured_credit::{
    StructuredCreditPricingMode, TrancheSeniority,
};
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, PoolAsset, StandardDealParams, StructuredCredit, Tranche, TrancheStructure,
};
use std::hint::black_box;
use time::macros::date;

fn closing_date() -> Date {
    date!(2024 - 01 - 01)
}

fn legal_maturity() -> Date {
    date!(2030 - 01 - 01)
}

fn simple_pool(balance: f64) -> AssetPool {
    let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "A1",
        Money::new(balance, Currency::USD).expect("valid money fixture"),
        0.06,
        date!(2029 - 01 - 01),
        DayCount::Thirty360,
    ));
    pool
}

fn single_tranche_structure(balance: f64) -> TrancheStructure {
    let tranche = Tranche::new(
        "SENIOR",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        Money::new(balance, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        },
        legal_maturity(),
    )
    .expect("tranche");
    TrancheStructure::new(vec![tranche]).expect("tranche structure")
}

fn create_deal(id: &str, balance: f64) -> StructuredCredit {
    StructuredCredit::new_standard(
        DealType::Abs,
        StandardDealParams {
            id: id.into(),
            pool: simple_pool(balance),
            tranches: single_tranche_structure(balance),
            closing_date: closing_date(),
            maturity: legal_maturity(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates")
}

fn create_market() -> MarketContext {
    MarketContext::new()
        .insert(discount::discount_curve(
            "USD-OIS",
            closing_date(),
            InterpStyle::MonotoneConvex,
        ))
        .expect("insert market curve")
}

/// Untimed shape check, so a failed setup is not timed as pricing.
fn check_usd(value: &Money) {
    assert_eq!(value.currency(), Currency::USD);
    assert!(value.amount().is_finite());
}

/// Deterministic waterfall baseline: everything except the stochastic engine
/// (validation, schedule build, calendar resolution, waterfall execution).
fn bench_waterfall_baseline(c: &mut Criterion) {
    c.bench_function("structured_credit_waterfall_baseline_npv", |b| {
        let deal = create_deal("SC-BENCH-WATERFALL", 1_000_000.0);
        let market = create_market();
        support::bench(
            b,
            || {
                deal.value(black_box(&market), black_box(closing_date()))
                    .expect("structured-credit deterministic waterfall NPV")
            },
            check_usd,
        );
    });
}

fn bench_stochastic_mc(c: &mut Criterion) {
    let mut group = c.benchmark_group("structured_credit_stochastic_mc");

    for (num_paths, antithetic, expected_paths) in [
        (100, false, 100),
        (100, true, 200),
        (1000, false, 1000),
        (1000, true, 2000),
    ] {
        let mode = StructuredCreditPricingMode::MonteCarlo {
            num_paths,
            antithetic,
        };
        group.bench_with_input(
            BenchmarkId::new(
                if antithetic {
                    format!("{num_paths}_paths_antithetic")
                } else {
                    format!("{num_paths}_paths")
                },
                num_paths,
            ),
            &mode,
            |b, mode| {
                let deal = create_deal("SC-BENCH-STOCHASTIC", 1_000_000.0);
                let market = create_market();
                support::bench(
                    b,
                    || {
                        deal.price_stochastic_with_mode(
                            black_box(&market),
                            black_box(closing_date()),
                            mode.clone(),
                            None,
                        )
                        .expect("structured-credit stochastic NPV")
                    },
                    |result| {
                        check_usd(&result.npv);
                        assert_eq!(result.num_paths, expected_paths);
                    },
                );
            },
        );
    }
    group.finish();
}

criterion_group!(benches, bench_waterfall_baseline, bench_stochastic_mc);
criterion_main!(benches);
