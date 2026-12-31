//! Convertible bond benchmarks on the binomial tree: PV by step count, moneyness and
//! contract features, Greeks, a five-metric request, and parity.
//!
//! The discount curve has ten knots.

#[path = "support/convertible.rs"]
mod convertible;
#[path = "../../benches/support/discount.rs"]
mod discount;
#[path = "../../benches/support/mod.rs"]
mod support;

use convertible::{
    CONVERSION_RATIO, DIV_YIELD, NOTIONAL, SPOT_PRICE, VOL_STANDARD, base_date,
    create_market_context, create_standard_convertible, issue_date, with_tree_steps,
};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::GreekBumps;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::{CallPut, CallPutSchedule};
use finstack_quant_valuations_fixed_income::convertible::{ConvertibleBond, ConvertibleGreeks};
use finstack_quant_valuations_fixed_income::convertible::{
    calculate_convertible_greeks, price_convertible_bond,
};
use finstack_quant_valuations_fixed_income::{
    AntiDilutionPolicy, ConversionPolicy, ConversionSpec, DividendAdjustment,
};
use std::hint::black_box;
use time::macros::date;

const SPOT_ATM: f64 = 100.0;

fn maturity_3y() -> Date {
    date!(2028 - 01 - 01)
}

fn create_callable_convertible() -> ConvertibleBond {
    let mut bond = create_standard_convertible();
    let mut call_put = CallPutSchedule::default();

    call_put.calls.push(CallPut {
        start: maturity_3y(),
        end: maturity_3y(),
        price_pct_of_par: 105.0,
        make_whole: None,
    });

    bond.call_put = Some(call_put);
    bond
}

fn create_zero_coupon_convertible() -> ConvertibleBond {
    let conversion_spec = ConversionSpec {
        ratio: Some(CONVERSION_RATIO),
        price: None,
        policy: ConversionPolicy::Voluntary,
        anti_dilution: AntiDilutionPolicy::None,
        dividend_adjustment: DividendAdjustment::None,
        dilution_events: Vec::new(),
    };

    ConvertibleBond {
        id: "ZERO_COUPON".to_string().into(),
        notional: Money::new(NOTIONAL, Currency::USD).expect("valid money fixture"),
        issue_date: issue_date(),
        maturity: finstack_quant_valuations_test_support::date::date(2030, 1, 1),
        quote_compounding: finstack_quant_core::math::Compounding::SEMI_ANNUAL,
        discount_curve_id: "USD-OIS".into(),
        credit_curve_id: None,
        conversion: conversion_spec,
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL-VOL".into(),
        div_yield_id: Some("AAPL-DIVYIELD".into()),
        call_put: None,
        soft_call_trigger: None,
        resolved_settlement: None,
        cashflow_spec:
            finstack_quant_valuations_fixed_income::bond::CashflowSpec::fixed(0.0,finstack_quant_core::dates::Tenor::semi_annual(),finstack_quant_core::dates::DayCount::Thirty360).expect("valid zero coupon"), // zero coupon
        settlement_days: None,
        recovery_rate: None,
        instrument_pricing_overrides:
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

/// Untimed shape check, so a failed setup is not timed as pricing.
fn check_usd(value: &Money) {
    assert!(value.amount().is_finite());
    assert_eq!(value.currency(), Currency::USD);
}

fn check_greeks(greeks: &ConvertibleGreeks) {
    for value in [
        greeks.price,
        greeks.delta,
        greeks.gamma,
        greeks.vega,
        greeks.rho,
        greeks.theta,
    ] {
        assert!(value.is_finite());
    }
}

fn bench_npv_binomial(c: &mut Criterion) {
    let mut group = c.benchmark_group("convertible_npv_binomial");

    {
        let steps = &100;
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}steps", steps)),
            steps,
            |b, &s| {
                let bond = with_tree_steps(create_standard_convertible(), s);
                let market = create_market_context(SPOT_PRICE, VOL_STANDARD, DIV_YIELD);
                support::bench(
                    b,
                    || {
                        price_convertible_bond(black_box(&bond), black_box(&market), base_date())
                            .expect("convertible binomial price")
                    },
                    check_usd,
                );
            },
        );
    }
    group.finish();
}

// NPV Benchmarks - Moneyness

fn bench_npv_by_moneyness(c: &mut Criterion) {
    let mut group = c.benchmark_group("convertible_npv_moneyness");

    {
        let (label, spot) = &("ATM", SPOT_ATM);
        group.bench_with_input(BenchmarkId::from_parameter(label), label, |b, _| {
            let bond = with_tree_steps(create_standard_convertible(), 50);
            let market = create_market_context(*spot, VOL_STANDARD, DIV_YIELD);
            support::bench(
                b,
                || {
                    price_convertible_bond(black_box(&bond), black_box(&market), base_date())
                        .expect("convertible moneyness price")
                },
                check_usd,
            );
        });
    }
    group.finish();
}

// NPV Benchmarks - Features

fn bench_npv_features(c: &mut Criterion) {
    let mut group = c.benchmark_group("convertible_npv_features");

    // Standard convertible
    group.bench_function("standard", |b| {
        let standard = with_tree_steps(create_standard_convertible(), 50);
        let market = create_market_context(SPOT_PRICE, VOL_STANDARD, DIV_YIELD);
        support::bench(
            b,
            || {
                price_convertible_bond(black_box(&standard), black_box(&market), base_date())
                    .expect("standard convertible price")
            },
            check_usd,
        );
    });

    // Callable convertible
    group.bench_function("callable", |b| {
        let callable = with_tree_steps(create_callable_convertible(), 50);
        let market = create_market_context(SPOT_PRICE, VOL_STANDARD, DIV_YIELD);
        support::bench(
            b,
            || {
                price_convertible_bond(black_box(&callable), black_box(&market), base_date())
                    .expect("callable convertible price")
            },
            check_usd,
        );
    });

    // Zero coupon
    group.bench_function("zero_coupon", |b| {
        let zero_coupon = with_tree_steps(create_zero_coupon_convertible(), 50);
        let market = create_market_context(SPOT_PRICE, VOL_STANDARD, DIV_YIELD);
        support::bench(
            b,
            || {
                price_convertible_bond(black_box(&zero_coupon), black_box(&market), base_date())
                    .expect("zero-coupon convertible price")
            },
            check_usd,
        );
    });

    group.finish();
}

// NPV Benchmarks - Volatility Sensitivity

fn bench_npv_volatility(c: &mut Criterion) {
    let mut group = c.benchmark_group("convertible_npv_volatility");

    {
        let (label, vol) = &("std", VOL_STANDARD);
        group.bench_with_input(BenchmarkId::from_parameter(label), label, |b, _| {
            let bond = with_tree_steps(create_standard_convertible(), 50);
            let market = create_market_context(SPOT_PRICE, *vol, DIV_YIELD);
            support::bench(
                b,
                || {
                    price_convertible_bond(black_box(&bond), black_box(&market), base_date())
                        .expect("convertible volatility price")
                },
                check_usd,
            );
        });
    }
    group.finish();
}

// Greeks Benchmarks

fn bench_greeks_calculation(c: &mut Criterion) {
    let mut group = c.benchmark_group("convertible_greeks_10_knots");

    {
        let steps = &100;
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}steps", steps)),
            steps,
            |b, &s| {
                let bond = with_tree_steps(create_standard_convertible(), s);
                let market = create_market_context(SPOT_PRICE, VOL_STANDARD, DIV_YIELD);
                support::bench(
                    b,
                    || {
                        calculate_convertible_greeks(
                            black_box(&bond),
                            black_box(&market),
                            black_box(GreekBumps::default()),
                            base_date(),
                        )
                        .expect("convertible Greeks")
                    },
                    check_greeks,
                );
            },
        );
    }
    group.finish();
}

fn bench_greeks_by_moneyness(c: &mut Criterion) {
    let mut group = c.benchmark_group("convertible_greeks_moneyness_10_knots");

    {
        let (label, spot) = &("ATM", SPOT_ATM);
        group.bench_with_input(BenchmarkId::from_parameter(label), label, |b, _| {
            let bond = with_tree_steps(create_standard_convertible(), 50);
            let market = create_market_context(*spot, VOL_STANDARD, DIV_YIELD);
            support::bench(
                b,
                || {
                    calculate_convertible_greeks(
                        black_box(&bond),
                        black_box(&market),
                        black_box(GreekBumps::default()),
                        base_date(),
                    )
                    .expect("convertible moneyness Greeks")
                },
                check_greeks,
            );
        });
    }
    group.finish();
}

// Metrics Benchmarks

fn bench_metrics_suite(c: &mut Criterion) {
    let mut group = c.benchmark_group("convertible_metrics_10_knots");

    group.bench_function("full_suite", |b| {
        let bond = create_standard_convertible();
        let market = create_market_context(SPOT_PRICE, VOL_STANDARD, DIV_YIELD);
        let as_of = base_date();
        let metrics = [
            MetricId::Delta,
            MetricId::Gamma,
            MetricId::Vega,
            MetricId::Rho,
            MetricId::Theta,
        ];
        support::bench(
            b,
            || {
                bond.price_with_metrics(
                    black_box(&market),
                    black_box(as_of),
                    black_box(&metrics),
                    finstack_quant_valuations_core::instruments::PricingOptions::default(),
                )
                .expect("convertible metrics")
            },
            |result| {
                check_usd(&result.value);
                for metric in &metrics {
                    assert!(
                        result.metric(metric.clone()).is_some_and(f64::is_finite),
                        "{metric}"
                    );
                }
            },
        );
    });

    group.finish();
}

// Parity Benchmarks

fn bench_parity_calculation(c: &mut Criterion) {
    let mut group = c.benchmark_group("convertible_parity");

    {
        let (label, spot) = &("ATM", SPOT_ATM);
        group.bench_with_input(BenchmarkId::from_parameter(label), label, |b, _| {
            let bond = create_standard_convertible();
            let market = create_market_context(*spot, VOL_STANDARD, DIV_YIELD);
            support::bench(
                b,
                || bond.parity(black_box(&market)).expect("convertible parity"),
                |parity| assert!(parity.is_finite()),
            );
        });
    }
    group.finish();
}

// Convergence Benchmarks

fn bench_tree_convergence(c: &mut Criterion) {
    let mut group = c.benchmark_group("convertible_convergence");

    {
        let steps = &100;
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}steps", steps)),
            steps,
            |b, &s| {
                let bond = with_tree_steps(create_standard_convertible(), s);
                let market = create_market_context(SPOT_PRICE, VOL_STANDARD, DIV_YIELD);
                support::bench(
                    b,
                    || {
                        price_convertible_bond(black_box(&bond), black_box(&market), base_date())
                            .expect("convertible convergence price")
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
    bench_npv_binomial,
    bench_npv_by_moneyness,
    bench_npv_features,
    bench_npv_volatility,
    bench_greeks_calculation,
    bench_greeks_by_moneyness,
    bench_metrics_suite,
    bench_parity_calculation,
    bench_tree_convergence
);
criterion_main!(benches);
