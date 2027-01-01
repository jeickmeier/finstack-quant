//! Shared listed/OTC futures-option lattice benchmarks.
//!
//! [`InterestRateFutureOption`] is the public wrapper; the hot path is
//! [`FutureOptionTerms::live_unit_price`]. European Black-76 is closed form.
//! American future delivery uses an explicitly sized tree (`O(steps²)`).
//! American fixed-date cash settlement is a separate closed-form case.
//!
//! FX, commodity, and vol-index future options share the same lattice, so one
//! representative American case covers that family.

#[path = "../../benches/support/mod.rs"]
mod support;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_models::types::ExerciseStyle;
use finstack_quant_valuations_core::instruments::{FutureOptionSettlement, Instrument};
use finstack_quant_valuations_rates::ir_future_option::InterestRateFutureOption;
use std::hint::black_box;
use time::macros::date;

fn as_of() -> Date {
    date!(2026 - 01 - 01)
}

fn market() -> MarketContext {
    // Ten knots on a zero curve rising from 4% to 5%.
    let knots = [0.0, 0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 5.0]
        .map(|t: f64| (t, (-(0.05 - 0.01 * (-t).exp()) * t).exp()));
    MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of())
                .knots(knots)
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::MonotoneConvex)
                .extrapolation(ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .expect("insert market curve")
}

fn european_option() -> InterestRateFutureOption {
    InterestRateFutureOption::example().unwrap()
}

fn american_option(steps: usize) -> InterestRateFutureOption {
    let mut option = InterestRateFutureOption::example().unwrap();
    option.terms.exercise_style = ExerciseStyle::American;
    option.terms.settlement = FutureOptionSettlement::Future {
        underlying_last_trading_date: date!(2026 - 12 - 16),
        underlying_settlement_date: date!(2026 - 12 - 17),
        underlying_settlement_price: None,
    };
    option.instrument_pricing_overrides =
        option.instrument_pricing_overrides.with_tree_steps(steps);
    option
}

fn check_usd(value: &Money) {
    assert!(value.amount().is_finite());
    assert_eq!(value.currency(), Currency::USD);
}

fn bench_future_option_european(c: &mut Criterion) {
    let mut group = c.benchmark_group("ir_future_option_european");
    group.bench_function("black76", |b| {
        let market = market();
        let as_of = as_of();
        let option = european_option();
        support::bench(
            b,
            || {
                black_box(&option)
                    .value(black_box(&market), black_box(as_of))
                    .expect("European Black-76 PV")
            },
            check_usd,
        );
    });
    group.finish();
}

fn bench_future_option_american(c: &mut Criterion) {
    let mut group = c.benchmark_group("ir_future_option_american");
    for steps in [201, 401] {
        group.throughput(Throughput::Elements(steps as u64));
        group.bench_with_input(BenchmarkId::from_parameter(steps), &steps, |b, _| {
            let market = market();
            let as_of = as_of();
            let option = american_option(steps);
            support::bench(
                b,
                || {
                    black_box(&option)
                        .value(black_box(&market), black_box(as_of))
                        .expect("American future-delivery lattice PV")
                },
                check_usd,
            );
        });
    }
    group.finish();
}

fn bench_future_option_american_greeks(c: &mut Criterion) {
    let mut group = c.benchmark_group("ir_future_option_american_greeks");
    for steps in [201, 401] {
        group.bench_function(format!("cash_delta_{steps}"), |b| {
            let market = market();
            let as_of = as_of();
            let option = american_option(steps);
            support::bench(
                b,
                || {
                    option
                        .terms
                        .cash_delta(
                            black_box(&option.instrument_pricing_overrides.model_config),
                            black_box(Some(0.20)),
                            black_box(&market),
                            black_box(as_of),
                        )
                        .expect("American future-delivery lattice delta")
                },
                |delta| assert!(delta.is_finite()),
            );
        });
    }
    group.finish();
}

fn bench_future_option_terms_lattice(c: &mut Criterion) {
    let mut group = c.benchmark_group("future_option_terms_lattice");
    group.throughput(Throughput::Elements(401));
    group.bench_function("american_401", |b| {
        let market = market();
        let as_of = as_of();
        let option = american_option(401);
        let terms = &option.terms;
        let id = InstrumentId::new("FOP-BENCH");
        let config = &option.instrument_pricing_overrides.model_config;
        support::bench(
            b,
            || {
                terms
                    .npv_raw(
                        black_box(&id),
                        black_box(config),
                        black_box(Some(0.20)),
                        black_box(&market),
                        black_box(as_of),
                    )
                    .expect("American future-delivery terms PV")
            },
            |pv| assert!(pv.is_finite()),
        );
    });
    group.finish();
}

fn bench_future_option_american_cash(c: &mut Criterion) {
    let mut group = c.benchmark_group("ir_future_option_american_cash");
    group.bench_function("black76_closed_form", |b| {
        let market = market();
        let as_of = as_of();
        let mut option = european_option();
        option.terms.exercise_style = ExerciseStyle::American;
        support::bench(
            b,
            || {
                option
                    .value(black_box(&market), black_box(as_of))
                    .expect("American fixed-date cash Black-76 PV")
            },
            check_usd,
        );
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_future_option_european,
    bench_future_option_american,
    bench_future_option_american_greeks,
    bench_future_option_terms_lattice,
    bench_future_option_american_cash,
);
criterion_main!(benches);
