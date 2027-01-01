//! Bond future benchmarks: conversion factor, fair price, value, DV01, bucketed DV01
//! and a combined metric request.

#[path = "../../benches/support/mod.rs"]
mod support;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::{ListedFutureTerms, Position};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::results::ValuationResult;
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_fixed_income::bond_future::{
    BondFuture, DeliverableBond, UstContract, ust_conversion_factor,
};
use std::hint::black_box;
use time::macros::date;

const AS_OF: Date = date!(2025 - 01 - 15);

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

/// Create a synthetic UST 10Y contract fixture with a one-bond basket.
fn create_ust_10y_future() -> BondFuture {
    let expiry = date!(2025 - 03 - 20);
    let delivery_start = date!(2025 - 03 - 21);
    let last_delivery_date = date!(2025 - 03 - 31);

    let basket = vec![DeliverableBond {
        bond: create_ctd_bond(),
        conversion_factor: 0.8234,
    }];

    BondFuture::builder()
        .id(InstrumentId::from("TYH5"))
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.50,
                expiry,
                last_delivery_date,
                Position::Long,
            )
            .expect("terms"),
        )
        .delivery_start(delivery_start)
        .repo_day_count(finstack_quant_core::dates::DayCount::Act360)
        .deliverable_basket(basket)
        .discount_curve_id(CurveId::from("USD-TREASURY"))
        .attributes(Attributes::new())
        .build()
        .expect("bond future")
}

/// Create a CTD bond for testing
fn create_ctd_bond() -> Bond {
    let issue = date!(2024 - 01 - 15);
    let maturity = date!(2029 - 01 - 15);

    {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.035).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id(InstrumentId::from("US912828XG33"))
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id(CurveId::from("USD-TREASURY"))
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("Bond::fixed should succeed with valid parameters")
}

/// Create a realistic market with USD Treasury curve
fn create_market() -> MarketContext {
    // Realistic USD Treasury discount curve
    let disc = DiscountCurve::builder("USD-TREASURY")
        .base_date(AS_OF)
        .knots([
            (0.0, 1.0),
            (0.25, 0.9890),
            (0.5, 0.9780),
            (1.0, 0.9560),
            (2.0, 0.9140),
            (3.0, 0.8730),
            (5.0, 0.7950),
            (7.0, 0.7210),
            (10.0, 0.6230),
            (15.0, 0.4980),
            (20.0, 0.3920),
            (30.0, 0.2710),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
}

/// Benchmark conversion factor calculation
fn bench_conversion_factor(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_future_conversion_factor");
    group.bench_function("ust_10y", |b| {
        let ctd_bond = create_ctd_bond();
        let delivery_month = date!(2025 - 03 - 01);
        support::bench(
            b,
            || {
                ust_conversion_factor(
                    black_box(UstContract::Zn),
                    black_box(&ctd_bond),
                    black_box(delivery_month),
                )
                .expect("CTD conversion factor")
            },
            |factor| assert!(factor.is_finite()),
        );
    });
    group.finish();
}

/// Benchmark model futures price calculation
fn bench_model_price(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_future_model_price");
    group.bench_function("ust_10y", |b| {
        let future = create_ust_10y_future();
        let market = create_market();
        support::bench(
            b,
            || {
                future
                    .fair_price(black_box(&market), black_box(AS_OF))
                    .expect("bond future fair price")
            },
            |price| assert!(price.is_finite()),
        );
    });
    group.finish();
}

/// Benchmark Instrument trait value() method
fn bench_instrument_value(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_future_instrument_value");
    group.bench_function("ust_10y", |b| {
        let future = create_ust_10y_future();
        let market = create_market();
        support::bench(
            b,
            || {
                future
                    .value(black_box(&market), black_box(AS_OF))
                    .expect("bond future instrument value")
            },
            check_usd,
        );
    });
    group.finish();
}

/// Benchmark DV01 calculation via metrics registry
fn bench_dv01(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_future_dv01");
    group.bench_function("ust_10y", |b| {
        let future = create_ust_10y_future();
        let market = create_market();
        let metrics = [MetricId::Dv01];
        support::bench(
            b,
            || {
                // The request allocation is part of the timed work.
                let metrics = vec![MetricId::Dv01];
                future
                    .price_with_metrics(
                        black_box(&market),
                        black_box(AS_OF),
                        black_box(&metrics),
                        finstack_quant_valuations_core::instruments::PricingOptions::default(),
                    )
                    .expect("bond future risk metrics")
            },
            |result| check_metrics(result, &metrics),
        );
    });
    group.finish();
}

/// Benchmark bucketed DV01 calculation
fn bench_bucketed_dv01(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_future_bucketed_dv01");
    group.bench_function("ust_10y", |b| {
        let future = create_ust_10y_future();
        let market = create_market();
        let metrics = [MetricId::BucketedDv01];
        support::bench(
            b,
            || {
                // The request allocation is part of the timed work.
                let metrics = vec![MetricId::BucketedDv01];
                future
                    .price_with_metrics(
                        black_box(&market),
                        black_box(AS_OF),
                        black_box(&metrics),
                        finstack_quant_valuations_core::instruments::PricingOptions::default(),
                    )
                    .expect("bond future risk metrics")
            },
            |result| check_metrics(result, &metrics),
        );
    });
    group.finish();
}

/// Benchmark full pricing with all metrics
fn bench_full_metrics(c: &mut Criterion) {
    let mut group = c.benchmark_group("bond_future_full_metrics");
    group.bench_function("ust_10y_all", |b| {
        let future = create_ust_10y_future();
        let market = create_market();
        let metrics = [MetricId::Dv01, MetricId::BucketedDv01, MetricId::Theta];
        support::bench(
            b,
            || {
                future
                    .price_with_metrics(
                        black_box(&market),
                        black_box(AS_OF),
                        black_box(&metrics),
                        finstack_quant_valuations_core::instruments::PricingOptions::default(),
                    )
                    .expect("bond future risk metrics")
            },
            |result| check_metrics(result, &metrics),
        );
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_conversion_factor,
    bench_model_price,
    bench_instrument_value,
    bench_dv01,
    bench_bucketed_dv01,
    bench_full_metrics
);
criterion_main!(benches);
