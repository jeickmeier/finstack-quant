#![allow(clippy::unwrap_used)]

//! FX exotic instrument pricing benchmarks.
//!
//! Covers the analytical hot paths for:
//! - [`FxBarrierOption`]: closed-form single-barrier pricing (Rubinstein & Reiner 1991).
//! - [`FxTouchOption`]: closed-form one-touch / no-touch pricing.
//! - [`FxDigitalOption`]: cash-or-nothing / asset-or-nothing digital options.
//! - [`FxVarianceSwap`]: fair-strike via Carr-Madan replication across vol surface.
//! - [`QuantoOption`]: quanto drift-adjusted Black-Scholes.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::math::stats::RealizedVarMethod;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::BarrierType;
use finstack_quant_core::types::{BarrierDirection, PayoutTiming};
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::Monitoring;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_fx::fx_barrier_option::FxBarrierOption;
use finstack_quant_valuations_fx::fx_digital_option::{DigitalPayoutType, FxDigitalOption};
use finstack_quant_valuations_fx::fx_touch_option::{FxTouchOption, TouchType};
use finstack_quant_valuations_fx::fx_variance_swap::FxVarianceSwap;
use finstack_quant_valuations_fx::quanto_option::QuantoOption;

#[path = "../../benches/support/mod.rs"]
mod support;
use std::hint::black_box;
use std::sync::Arc;
use time::Month;

// Market setup

fn base_date() -> Date {
    Date::from_calendar_date(2024, Month::January, 2).unwrap()
}

/// Build a shared `MarketContext` for EUR/USD FX exotics.
///
/// Provides:
/// - `USD-OIS` domestic discount curve (5%)
/// - `EUR-OIS` foreign discount curve (3%)
/// - `JPY-OIS` third-currency discount curve (0.1%) for quanto benchmarks
/// - `NKY-DIV` dividend yield scalar (1%) for quanto benchmarks
/// - Flat `EURUSD-VOL` vol surface at 10%
/// - Flat `NKY-VOL` equity vol surface at 20% (strikes in JPY levels)
/// - Flat `JPYUSD-VOL` FX vol surface at 8% (quote-per-base: USD per JPY)
/// - EUR/USD spot = 1.10; JPY/USD spot = 1/150; NKY-SPOT = 35 000
fn create_market(as_of: Date) -> MarketContext {
    let usd_disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots(vec![
            (0.0, 1.0),
            (1.0, 0.9512),
            (2.0, 0.9048),
            (5.0, 0.7788),
            (10.0, 0.6065),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let eur_disc = DiscountCurve::builder("EUR-OIS")
        .base_date(as_of)
        .knots(vec![
            (0.0, 1.0),
            (1.0, 0.9704),
            (2.0, 0.9418),
            (5.0, 0.8607),
            (10.0, 0.7408),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let jpy_disc = DiscountCurve::builder("JPY-OIS")
        .base_date(as_of)
        .knots(vec![
            (0.0, 1.0),
            (1.0, 0.9990),
            (5.0, 0.9950),
            (10.0, 0.9900),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Flat EURUSD vol surface — strikes as dimensionless FX rates
    let eurusd_strikes = vec![0.90, 1.00, 1.10, 1.20, 1.30];
    let eurusd_tenors = vec![0.25, 0.5, 1.0, 2.0, 5.0];
    let flat_eurusd_row = vec![0.10_f64; eurusd_strikes.len()];
    let mut eurusd_vol_builder = VolSurface::builder(CurveId::new("EURUSD-VOL"))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&eurusd_tenors)
        .secondary_values(&eurusd_strikes);
    for _ in 0..eurusd_tenors.len() {
        eurusd_vol_builder = eurusd_vol_builder.row(&flat_eurusd_row);
    }
    let eurusd_vol = eurusd_vol_builder.build().unwrap();

    // Flat NKY equity vol surface — strikes as index levels (JPY)
    let nky_strikes = vec![25_000.0, 30_000.0, 35_000.0, 40_000.0, 45_000.0];
    let nky_tenors = vec![0.25, 0.5, 1.0, 2.0, 5.0];
    let flat_nky_row = vec![0.20_f64; nky_strikes.len()];
    let mut nky_vol_builder = VolSurface::builder(CurveId::new("NKY-VOL"))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&nky_tenors)
        .secondary_values(&nky_strikes);
    for _ in 0..nky_tenors.len() {
        nky_vol_builder = nky_vol_builder.row(&flat_nky_row);
    }
    let nky_vol = nky_vol_builder.build().unwrap();

    // Flat JPYUSD vol surface — strikes as dimensionless FX rates quoted
    // quote-per-base (USD per JPY), the direction the quanto pricer requires.
    let jpyusd_strikes = vec![
        0.0058823529411764705,
        0.00625,
        0.006666666666666667,
        0.007142857142857143,
        0.007692307692307693,
    ];
    let jpyusd_tenors = vec![0.25, 0.5, 1.0, 2.0, 5.0];
    let flat_jpyusd_row = vec![0.08_f64; jpyusd_strikes.len()];
    let mut jpyusd_vol_builder = VolSurface::builder(CurveId::new("JPYUSD-VOL"))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&jpyusd_tenors)
        .secondary_values(&jpyusd_strikes);
    for _ in 0..jpyusd_tenors.len() {
        jpyusd_vol_builder = jpyusd_vol_builder.row(&flat_jpyusd_row);
    }
    let jpyusd_vol = jpyusd_vol_builder.build().unwrap();

    let fx_provider = Arc::new(SimpleFxProvider::new());
    fx_provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .unwrap();
    fx_provider
        .set_quotes(&[(Currency::JPY, Currency::USD, 0.006666666666666667)])
        .unwrap();
    fx_provider
        .set_quotes(&[(Currency::USD, Currency::USD, 1.0)])
        .unwrap();
    let fx = FxMatrix::new(fx_provider, None);

    MarketContext::new()
        .insert(usd_disc)
        .expect("insert market curve")
        .insert(eur_disc)
        .expect("insert market curve")
        .insert(jpy_disc)
        .expect("insert market curve")
        .insert_surface(eurusd_vol)
        .insert_surface(nky_vol)
        .insert_surface(jpyusd_vol)
        .insert_fx(fx)
        .insert_price(
            "EURUSD",
            MarketScalar::unitless(1.10).expect("valid scalar"),
        )
        .insert_price(
            "EURUSD-SPOT",
            MarketScalar::unitless(1.10).expect("valid scalar"),
        )
        .insert_price(
            "NKY-SPOT",
            MarketScalar::unitless(35_000.0).expect("valid scalar"),
        )
        .insert_price(
            "NKY-DIV",
            MarketScalar::unitless(0.01).expect("valid scalar"),
        )
        .insert_price(
            "JPYUSD-SPOT",
            MarketScalar::unitless(0.006666666666666667).expect("valid scalar"),
        )
}

// Instrument factories

fn make_barrier(as_of: Date, tenor_years: i32, barrier_type: BarrierType) -> FxBarrierOption {
    let expiry =
        Date::from_calendar_date(as_of.year() + tenor_years, as_of.month(), as_of.day()).unwrap();
    FxBarrierOption::builder()
        .id(InstrumentId::new("FXBAR-BENCH"))
        .strike(1.10)
        .barrier(1.20)
        .option_type(OptionType::Call)
        .barrier_type(barrier_type)
        .expiry(expiry)
        .monitoring_start_date(as_of)
        .observed_barrier_breached_opt(None)
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .day_count(DayCount::Act365F)
        .monitoring(Monitoring::Continuous)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .fx_spot_id_opt(Some("EURUSD-SPOT".into()))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .unwrap()
}

fn make_touch(as_of: Date, tenor_years: i32, touch_type: TouchType) -> FxTouchOption {
    let expiry =
        Date::from_calendar_date(as_of.year() + tenor_years, as_of.month(), as_of.day()).unwrap();
    FxTouchOption::builder()
        .id(InstrumentId::new("FXTOUCH-BENCH"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .barrier(1.05)
        .touch_type(touch_type)
        .barrier_direction(BarrierDirection::Down)
        .payout_amount(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .payout_timing(PayoutTiming::AtExpiry)
        .expiry(expiry)
        .monitoring_start_date(as_of)
        .day_count(DayCount::Act365F)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .observed_barrier_breached_opt(None)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .unwrap()
}

fn make_digital(as_of: Date, tenor_years: i32, payout_type: DigitalPayoutType) -> FxDigitalOption {
    let expiry =
        Date::from_calendar_date(as_of.year() + tenor_years, as_of.month(), as_of.day()).unwrap();
    FxDigitalOption::builder()
        .id(InstrumentId::new("FXDIG-BENCH"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .strike(1.10)
        .option_type(OptionType::Call)
        .payout_type(payout_type)
        .payout_amount(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .expiry(expiry)
        .day_count(DayCount::Act365F)
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .unwrap()
}

fn make_variance_swap(as_of: Date, tenor_years: i32) -> FxVarianceSwap {
    use finstack_quant_valuations_core::instruments::PayReceive;
    let maturity =
        Date::from_calendar_date(as_of.year() + tenor_years, as_of.month(), as_of.day()).unwrap();
    FxVarianceSwap::builder()
        .id(InstrumentId::new("FXVAR-BENCH"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .spot_id("EURUSD".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .strike_variance(0.04)
        .start_date(as_of)
        .maturity(maturity)
        .observation_frequency(Tenor::daily())
        .base_calendar_id("TARGET2".into())
        .quote_calendar_id("USNY".into())
        .realized_var_method(RealizedVarMethod::CloseToClose)
        .side(PayReceive::Receive)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .unwrap()
}

fn make_quanto(as_of: Date, tenor_years: i32) -> QuantoOption {
    let expiry =
        Date::from_calendar_date(as_of.year() + tenor_years, as_of.month(), as_of.day()).unwrap();
    QuantoOption::builder()
        .id(InstrumentId::new("QUANTO-BENCH"))
        .underlying_ticker("NKY".to_string())
        .strike(35_000.0)
        .option_type(OptionType::Call)
        .expiry(expiry)
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .quantity_opt(Some(4_000.0))
        .payoff_fx_rate_opt(Some(0.007142857142857143))
        .base_currency(Currency::JPY)
        .quote_currency(Currency::USD)
        .correlation(-0.2)
        .day_count(DayCount::Act365F)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("JPY-OIS"))
        .spot_id("NKY-SPOT".into())
        .vol_surface_id(CurveId::new("NKY-VOL"))
        .div_yield_id_opt(Some(PriceId::new("NKY-DIV")))
        .fx_spot_id_opt(Some("JPYUSD-SPOT".into()))
        .fx_vol_surface_id_opt(Some(CurveId::new("JPYUSD-VOL")))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .unwrap()
}

// Benchmarks

/// Price a two-year live up-and-out barrier with the continuous closed form.
fn bench_barrier_option_tenor(c: &mut Criterion) {
    let mut group = c.benchmark_group("fx_barrier_option/tenor");
    let years = 2;
    group.bench_with_input(
        BenchmarkId::from_parameter(format!("{years}Y")),
        &years,
        |b, years| {
            let as_of = base_date();
            let market = create_market(as_of);
            let inst = make_barrier(as_of, *years, BarrierType::UpAndOut);
            assert_eq!(inst.default_model(), ModelKey::FxBarrierBSContinuous);
            assert!(inst.expiry > as_of);
            assert!(inst.barrier > 1.10);
            support::bench(
                b,
                || {
                    inst.value(black_box(&market), black_box(as_of))
                        .expect("FX barrier option PV")
                },
                |value| {
                    assert_eq!(value.currency(), Currency::USD);
                    assert!(value.amount().is_finite());
                },
            );
        },
    );
    group.finish();
}

/// Compare live up barriers and explicitly identified already-breached down controls.
fn bench_barrier_option_type(c: &mut Criterion) {
    let cases = [
        ("UpAndOut", BarrierType::UpAndOut),
        ("UpAndIn", BarrierType::UpAndIn),
        (
            "DownAndOut_already_breached_control",
            BarrierType::DownAndOut,
        ),
        ("DownAndIn_already_breached_control", BarrierType::DownAndIn),
    ];
    let mut group = c.benchmark_group("fx_barrier_option/barrier_type");
    for (name, barrier_type) in cases {
        group.bench_with_input(
            BenchmarkId::from_parameter(name),
            &barrier_type,
            |b, barrier_type| {
                let as_of = base_date();
                let market = create_market(as_of);
                let inst = make_barrier(as_of, 1, *barrier_type);
                assert_eq!(inst.default_model(), ModelKey::FxBarrierBSContinuous);
                assert_eq!(inst.barrier_type, *barrier_type);
                assert!(inst.expiry > as_of);
                // The preserved 1.20 barrier is above spot: live for up barriers,
                // already breached for the explicitly named down controls.
                assert!(
                    market
                        .get_price("EURUSD-SPOT")
                        .ok()
                        .and_then(|s| s.get_unitless())
                        .is_some_and(|spot| inst.barrier > spot)
                );
                support::bench(
                    b,
                    || {
                        inst.value(black_box(&market), black_box(as_of))
                            .expect("FX barrier option PV")
                    },
                    |value| {
                        assert_eq!(value.currency(), Currency::USD);
                        assert!(value.amount().is_finite());
                        if *barrier_type == BarrierType::DownAndOut {
                            assert_eq!(value.amount(), 0.0);
                        }
                    },
                );
            },
        );
    }
    group.finish();
}

/// Price a two-year one-touch contract with the closed form.
fn bench_touch_option_tenor(c: &mut Criterion) {
    let mut group = c.benchmark_group("fx_touch_option/tenor");
    let years = 2;
    group.bench_with_input(
        BenchmarkId::from_parameter(format!("{years}Y")),
        &years,
        |b, years| {
            let as_of = base_date();
            let market = create_market(as_of);
            let inst = make_touch(as_of, *years, TouchType::OneTouch);
            assert_eq!(inst.default_model(), ModelKey::Black76);
            assert_eq!(inst.touch_type, TouchType::OneTouch);
            assert!(inst.expiry > as_of);
            assert!(inst.barrier < 1.10);
            support::bench(
                b,
                || {
                    inst.value(black_box(&market), black_box(as_of))
                        .expect("FX one-touch PV")
                },
                |value| {
                    assert_eq!(value.currency(), Currency::USD);
                    assert!(value.amount().is_finite());
                },
            );
        },
    );
    group.finish();
}

/// Compare one-touch vs no-touch pricing.
fn bench_touch_option_type(c: &mut Criterion) {
    let mut group = c.benchmark_group("fx_touch_option/touch_type");
    for (name, touch_type) in [
        ("OneTouch", TouchType::OneTouch),
        ("NoTouch", TouchType::NoTouch),
    ] {
        group.bench_with_input(
            BenchmarkId::from_parameter(name),
            &touch_type,
            |b, touch_type| {
                let as_of = base_date();
                let market = create_market(as_of);
                let inst = make_touch(as_of, 1, *touch_type);
                assert_eq!(inst.default_model(), ModelKey::Black76);
                assert_eq!(inst.touch_type, *touch_type);
                assert!(inst.expiry > as_of);
                assert!(inst.barrier < 1.10);
                support::bench(
                    b,
                    || {
                        inst.value(black_box(&market), black_box(as_of))
                            .expect("FX touch option PV")
                    },
                    |value| {
                        assert_eq!(value.currency(), Currency::USD);
                        assert!(value.amount().is_finite());
                    },
                );
            },
        );
    }
    group.finish();
}

/// Compare cash-or-nothing vs asset-or-nothing digital options.
fn bench_digital_option_payout_type(c: &mut Criterion) {
    let mut group = c.benchmark_group("fx_digital_option/payout_type");
    for (name, payout_type) in [
        ("CashOrNothing", DigitalPayoutType::CashOrNothing),
        ("AssetOrNothing", DigitalPayoutType::AssetOrNothing),
    ] {
        group.bench_with_input(
            BenchmarkId::from_parameter(name),
            &payout_type,
            |b, payout_type| {
                let as_of = base_date();
                let market = create_market(as_of);
                let inst = make_digital(as_of, 1, *payout_type);
                assert_eq!(inst.default_model(), ModelKey::Black76);
                assert_eq!(inst.payout_type, *payout_type);
                assert!(inst.expiry > as_of);
                support::bench(
                    b,
                    || {
                        inst.value(black_box(&market), black_box(as_of))
                            .expect("FX digital option PV")
                    },
                    |value| {
                        assert_eq!(value.currency(), Currency::USD);
                        assert!(value.amount().is_finite());
                    },
                );
            },
        );
    }
    group.finish();
}

/// Price a two-year variance swap using Carr-Madan replication over its vol surface.
fn bench_variance_swap_tenor(c: &mut Criterion) {
    let mut group = c.benchmark_group("fx_variance_swap/tenor");
    let years = 2;
    group.bench_with_input(
        BenchmarkId::from_parameter(format!("{years}Y")),
        &years,
        |b, years| {
            let as_of = base_date();
            let market = create_market(as_of);
            let inst = make_variance_swap(as_of, *years);
            assert_eq!(inst.default_model(), ModelKey::Discounting);
            assert_eq!(inst.start_date, as_of);
            assert!(inst.maturity > as_of);
            support::bench(
                b,
                || {
                    inst.value(black_box(&market), black_box(as_of))
                        .expect("FX variance swap PV")
                },
                |value| {
                    assert_eq!(value.currency(), Currency::USD);
                    assert!(value.amount().is_finite());
                },
            );
        },
    );
    group.finish();
}

/// Price a two-year quanto option with the drift-adjusted Black-Scholes model.
fn bench_quanto_option_tenor(c: &mut Criterion) {
    let mut group = c.benchmark_group("fx_quanto_option/tenor");
    let years = 2;
    group.bench_with_input(
        BenchmarkId::from_parameter(format!("{years}Y")),
        &years,
        |b, years| {
            let as_of = base_date();
            let market = create_market(as_of);
            let inst = make_quanto(as_of, *years);
            assert_eq!(inst.default_model(), ModelKey::QuantoBS);
            assert_eq!(inst.base_currency, Currency::JPY);
            assert_eq!(inst.quote_currency, Currency::USD);
            assert!(inst.quantity.is_some() && inst.payoff_fx_rate.is_some());
            assert!(inst.expiry > as_of);
            support::bench(
                b,
                || {
                    inst.value(black_box(&market), black_box(as_of))
                        .expect("quanto option PV")
                },
                |value| {
                    assert_eq!(value.currency(), Currency::USD);
                    assert!(value.amount().is_finite());
                },
            );
        },
    );
    group.finish();
}

criterion_group!(
    benches,
    bench_barrier_option_tenor,
    bench_barrier_option_type,
    bench_touch_option_tenor,
    bench_touch_option_type,
    bench_digital_option_payout_type,
    bench_variance_swap_tenor,
    bench_quanto_option_tenor,
);
criterion_main!(benches);
