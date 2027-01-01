//! Equity option pricing benchmarks.
//!
//! Measures performance of Black-Scholes pricing and Greeks:
//! - Present value (call and put)
//! - Full Greeks calculation (delta, gamma, vega, theta, rho)
//! - Bucketed equity vega
//!
//! Barrier option FD Greeks live in `finstack-quant-valuations-exotics`'s
//! `mc_exotics_pricing` target.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions, SettlementType};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::results::ValuationResult;
use finstack_quant_valuations_equity::equity_option::EquityOption;

#[path = "../../benches/support/mod.rs"]
mod support;
use std::hint::black_box;
use time::Month;

fn create_call_option(expiry_months: i64) -> EquityOption {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let expiry = base + time::Duration::days(expiry_months * 30);

    EquityOption::builder()
        .id(format!("CALL-{expiry_months}M").into())
        .underlying_ticker("AAPL".to_string())
        .strike(100.0) // at the money
        .option_type(OptionType::Call)
        .exercise_style(ExerciseStyle::European)
        .expiry(expiry)
        .quantity(100.0)
        .currency(Currency::USD)
        .day_count(DayCount::Act365F)
        .settlement(SettlementType::Cash)
        .discount_curve_id("USD-OIS".into())
        .spot_id("EQUITY-SPOT".into())
        .vol_surface_id("EQUITY-VOL".into())
        .div_yield_id_opt(Some("EQUITY-DIVYIELD".into()))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .expect("valid equity option")
}

fn create_market() -> MarketContext {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (0.5, 0.98),
            (1.0, 0.96),
            (2.0, 0.92),
            (5.0, 0.80),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let vol_surface = VolSurface::from_grid(
        "EQUITY-VOL",
        &[0.25, 0.5, 1.0, 2.0],
        &[80.0, 90.0, 100.0, 110.0, 120.0],
        &[0.25; 20], // Flat 25% vol
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .unwrap()
    .with_expiry_clock(finstack_quant_valuations_test_support::volatility::act365f_clock(base));

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_price(
            "EQUITY-SPOT",
            MarketScalar::price(Money::new(100.0, Currency::USD).expect("valid money fixture")),
        )
        .insert_price(
            "EQUITY-DIVYIELD",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        )
}

const GREEKS: [MetricId; 5] = [
    MetricId::Delta,
    MetricId::Gamma,
    MetricId::Vega,
    MetricId::Theta,
    MetricId::Rho,
];

/// Untimed shape check, so a failed setup is not timed as pricing.
fn check_usd(pv: &Money) {
    assert_eq!(pv.currency(), Currency::USD);
    assert!(pv.amount().is_finite());
}

fn check_metrics(result: &ValuationResult, ids: &[MetricId]) {
    check_usd(&result.value);
    for id in ids {
        assert!(
            result.metric(id.clone()).is_some_and(f64::is_finite),
            "{id}"
        );
    }
}

fn bench_option_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("option_pv");
    for months in [3, 6, 12, 24] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}M", months)),
            &months,
            |b, months| {
                let market = create_market();
                let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
                let option = create_call_option(*months);
                support::bench(
                    b,
                    || {
                        option
                            .value(black_box(&market), black_box(as_of))
                            .expect("equity option PV")
                    },
                    check_usd,
                );
            },
        );
    }
    group.finish();
}

fn bench_option_greeks(c: &mut Criterion) {
    let mut group = c.benchmark_group("option_greeks");
    for months in [3, 6, 12] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}M", months)),
            &months,
            |b, months| {
                let market = create_market();
                let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
                let option = create_call_option(*months);
                support::bench(
                    b,
                    || {
                        option
                            .price_with_metrics(
                                black_box(&market),
                                black_box(as_of),
                                black_box(&GREEKS),
                                PricingOptions::default(),
                            )
                            .expect("equity option Greeks")
                    },
                    |result| check_metrics(result, &GREEKS),
                );
            },
        );
    }
    group.finish();
}

fn bench_greek_menus(c: &mut Criterion) {
    let market = create_market();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut group = c.benchmark_group("option_greek_menus");
    for style in [ExerciseStyle::American, ExerciseStyle::European] {
        let mut option = create_call_option(24);
        option.exercise_style = style;
        let price = |ids: &[MetricId]| {
            option
                .price_with_metrics(&market, as_of, ids, PricingOptions::default())
                .expect("live equity option")
        };
        for (name, ids) in [
            ("pv", &[][..]),
            ("delta", &[MetricId::Delta][..]),
            ("gamma", &[MetricId::Gamma][..]),
            ("vega", &[MetricId::Vega][..]),
            ("rho", &[MetricId::Rho][..]),
            ("theta", &[MetricId::Theta][..]),
            ("delta_theta", &[MetricId::Delta, MetricId::Theta][..]),
            ("theta_delta", &[MetricId::Theta, MetricId::Delta][..]),
            ("bundle", &GREEKS[..]),
        ] {
            group.bench_function(BenchmarkId::new(format!("{style:?}"), name), |b| {
                support::bench(
                    b,
                    || price(black_box(ids)),
                    |result| check_metrics(result, ids),
                );
            });
        }
    }
    group.finish();
}

fn bench_option_bucketed_vega(c: &mut Criterion) {
    c.bench_function("equity_option_bucketed_vega_4x5", |b| {
        let market = create_market();
        let option = create_call_option(12);
        let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
        support::bench(
            b,
            || {
                option
                    .price_with_metrics(
                        black_box(&market),
                        black_box(as_of),
                        black_box(&[MetricId::BucketedVega]),
                        PricingOptions::default(),
                    )
                    .expect("equity option bucketed vega")
            },
            |result| {
                let buckets = result
                    .get_measures()
                    .keys()
                    .filter(|id| id.decode_components(&MetricId::BucketedVega).is_some())
                    .count();
                assert_eq!(buckets, 20, "one bucket per surface node");
            },
        );
    });
}

criterion_group!(
    benches,
    bench_option_pv,
    bench_option_greeks,
    bench_greek_menus,
    bench_option_bucketed_vega
);
criterion_main!(benches);
