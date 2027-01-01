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
use finstack_quant_core::market_data::scalars::{
    MarketScalar, ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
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
use finstack_quant_valuations_core::instruments::pricing::variance_observations::{
    PreparedVarianceSchedule, VariancePayment, VariancePhase, VariancePublication,
};
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::instruments::{Monitoring, Position};
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_fx::FxSpotBasis;
use finstack_quant_valuations_fx::fx_barrier_option::FxBarrierOption;
use finstack_quant_valuations_fx::fx_digital_option::{DigitalPayoutType, FxDigitalOption};
use finstack_quant_valuations_fx::fx_touch_option::{FxTouchOption, TouchType};
use finstack_quant_valuations_fx::fx_variance_swap::FxVarianceSwap;
use finstack_quant_valuations_fx::quanto_option::QuantoOption;

#[path = "../../benches/support/mod.rs"]
mod support;
#[path = "../../benches/support/variance.rs"]
mod variance;
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_valuations_core::metrics::MetricId;
use serde_json::json;
use std::hint::black_box;
use std::sync::Arc;
use time::Month;
use time::macros::date;
use variance::Case;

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
        .position(Position::Long)
        .spot_basis(FxSpotBasis::Cash)
        .barrier_type(barrier_type)
        .expiry(expiry)
        .payment_date(expiry)
        .monitoring_start_date(as_of)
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
        .position(Position::Long)
        .spot_basis(FxSpotBasis::Cash)
        .barrier_direction(BarrierDirection::Down)
        .payout_amount(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .payout_timing(PayoutTiming::AtExpiry)
        .expiry(expiry)
        .payment_date(expiry)
        .monitoring_start_date(as_of)
        .day_count(DayCount::Act365F)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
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
        .position(Position::Long)
        .spot_basis(FxSpotBasis::Cash)
        .payout_type(payout_type)
        .payout_amount(
            Money::new(
                1_000_000.0,
                match payout_type {
                    DigitalPayoutType::CashOrNothing => Currency::USD,
                    DigitalPayoutType::AssetOrNothing => Currency::EUR,
                    _ => unreachable!("benchmark tests only CashOrNothing and AssetOrNothing"),
                },
            )
            .expect("valid money fixture"),
        )
        .expiry(expiry)
        .benchmark_value_date(expiry)
        .payment_date(expiry)
        .day_count(DayCount::Act365F)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .unwrap()
}

fn make_variance_swap(start: Date, maturity: Date, as_of: Date) -> FxVarianceSwap {
    use finstack_quant_valuations_core::instruments::PayReceive;
    FxVarianceSwap::builder()
        .id(InstrumentId::new("FXVAR-BENCH"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .spot_id("EURUSD".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .strike_variance(0.04)
        .start_date(start)
        .maturity(maturity)
        .settlement_date(maturity)
        .publication(VariancePublication::released(as_of))
        .payment(VariancePayment::Unpaid)
        .observation_frequency(Tenor::daily())
        .base_calendar_id("TARGET2".into())
        .quote_calendar_id("USNY".into())
        .realized_var_method(RealizedVarMethod::CloseToClose)
        .trading_days_per_year(252.0)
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
        .position(Position::Long)
        .spot_basis(FxSpotBasis::Cash)
        .expiry(expiry)
        .payment_date(expiry)
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .quantity(4_000.0)
        .payoff_fx_rate(0.007142857142857143)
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

// The vanilla five-strike grid cannot resolve short-dated OTM prices.
// Use the same flat 10% quote with a finer EUR/USD strike mesh.
fn variance_market(as_of: Date, strikes: Vec<f64>) -> MarketContext {
    let surface = VolSurface::builder("EURUSD-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.01, 3.0])
        .secondary_values(&strikes)
        .row(&vec![0.10; strikes.len()])
        .row(&vec![0.10; strikes.len()])
        .build()
        .unwrap();
    create_market(as_of).insert_surface(surface)
}

fn dense_market(as_of: Date) -> MarketContext {
    variance_market(as_of, (300..=2050).map(|i| f64::from(i) * 0.001).collect())
}

fn variance_history(swap: &FxVarianceSwap) -> ScalarTimeSeries {
    ScalarTimeSeries::new(
        "EURUSD",
        vec![
            (date!(2025 - 01 - 06), 1.10),
            (date!(2025 - 01 - 07), 1.11),
            (date!(2025 - 01 - 08), 1.12),
        ],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .unwrap()
    .with_authority(swap.publication.authority())
    .unwrap()
}

fn bench_variance_swap_tenor(c: &mut Criterion) {
    let mut group = c.benchmark_group("fx_variance_swap/tenor");
    let dates: Vec<_> = include_str!("../../benches/support/eurusd-2024-26.txt")
        .split_whitespace()
        .collect();
    let as_of = base_date();
    let inst = make_variance_swap(as_of, date!(2026 - 01 - 02), as_of);
    assert_eq!(inst.default_model(), ModelKey::Discounting);
    assert_eq!(inst.observation_dates().unwrap().len(), 494);
    let missing = dense_market(as_of);
    let market = missing.clone().insert_series(
        ScalarTimeSeries::new(
            "EURUSD",
            vec![(as_of, 1.09)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .unwrap()
        .with_authority(inst.publication.authority())
        .unwrap(),
    );

    // Independent continuous Black strip at 10%, 731 ACT/365 days and
    // 493 joint returns. The sum of squared carry-minus-half-variance terms
    // is 0.00000253829743496825 before opening. The released path adds the
    // move from 1.09 to 1.10. Log-linear payment DF 0.9046760966191473.
    // Allow USD 1 for the discrete strike mesh.
    // The second control independently integrates erfc premiums over the
    // forward-split refined mesh, pinning PV to USD 0.00001.
    for (label, phase, target, mesh) in [
        (
            "released_2Y",
            VariancePhase::Released,
            -26885.67055983136,
            -26_885.613_302_759_393,
        ),
        (
            "before_open_2Y",
            VariancePhase::BeforeClose,
            -26924.585068007145,
            -26_924.527_618_596_27,
        ),
    ] {
        let mut swap = inst.clone();
        swap.publication.phase = phase;
        let case = if phase == VariancePhase::Released {
            Case::new(&dates, &dates[..1]).history("EURUSD", &dates[..1])
        } else {
            Case::new(&dates, &[])
        };
        group.bench_function(label, |b| {
            case.strips(&dates[1..], 927_333, 1881).run(
                b,
                &format!("fx_variance_swap/tenor/{label}"),
                || {
                    swap.value(black_box(&market), black_box(as_of))
                        .expect("FX variance swap PV")
                },
                |value| {
                    assert!((value.amount() - target).abs() < 1.0);
                    variance::usd(value, mesh, 1e-5)
                },
            );
        });
    }
    group.bench_function("reject_missing_2Y", |b| {
        Case::new(&dates, &dates[..1]).history("EURUSD", &[]).run(
            b,
            "fx_variance_swap/tenor/reject_missing_2Y",
            || {
                inst.value(black_box(&missing), black_box(as_of))
                    .expect_err("missing eligible opening")
            },
            |err| {
                assert!(matches!(err, finstack_quant_core::Error::Validation(_)));
                assert!(
                    err.to_string()
                        .contains("required variance series 'EURUSD' missing for 2024-01-02")
                );
                json!(err.to_string())
            },
        );
    });
    // Match the SPX opening and closing dates. TARGET closes on Good
    // Friday, Easter Monday and May 1, leaving 122 joint dates in 6M.
    // External erfc Black prices on the forward-split strip refined around
    // the forward, truncated-moment flat wings, cash spot 1.10, ACT/365F log-linear
    // carry and A=252.
    let as_of = date!(2025 - 01 - 01);
    let dates = &dates[247..370];
    let jan2 = date!(2025 - 01 - 02);
    let jul1 = date!(2025 - 07 - 01);
    for (id, start, end, expiries, calls, per_strip, expected) in [
        (
            "short_forward",
            jan2,
            date!(2025 - 01 - 03),
            &dates[..2],
            3_762,
            1881,
            -33_074.565_498_458_8,
        ),
        (
            "long_forward",
            jul1,
            date!(2025 - 07 - 02),
            &dates[121..123],
            3_762,
            1881,
            -32_279.868_336_788_57,
        ),
        (
            "6M",
            jan2,
            jul1,
            &dates[..122],
            229_482,
            1881,
            -28_999.474_277_509_51,
        ),
        (
            "cap_1000000",
            jan2,
            date!(2025 - 05 - 29),
            &dates[..100],
            1_000_000,
            10_000,
            -29_149.739_195_018_23,
        ),
    ] {
        let swap = make_variance_swap(start, end, as_of);
        let case = Case::new(expiries, &[]);
        let prepare = || {
            PreparedVarianceSchedule::prepare(
                swap.observation_dates().unwrap(),
                as_of,
                swap.realized_var_method,
                &swap.publication,
            )
            .expect("prepared schedule")
        };
        group.bench_function(format!("prepare/{id}"), |b| {
            case.run(
                b,
                &format!("fx_variance_swap/tenor/prepare/{id}"),
                prepare,
                |schedule| {
                    assert_eq!(schedule.replication_endpoints().unwrap(), expiries.len());
                    case.schedule(schedule)
                },
            );
        });
        group.bench_function(id, |b| {
            case.schedule(&prepare());
            let market = if id == "cap_1000000" {
                variance_market(
                    as_of,
                    (1500..=11369).map(|i| f64::from(i) * 0.0002).collect(),
                )
            } else {
                dense_market(as_of)
            };
            case.strips(expiries, calls, per_strip).run(
                b,
                &format!("fx_variance_swap/tenor/{id}"),
                || {
                    swap.value(black_box(&market), as_of)
                        .expect("forward-start PV")
                },
                |pv| variance::usd(pv, expected, 1e-5),
            );
        });
    }
    // The mesh misses the forward at the very first endpoint. Count
    // the attempted integral even though no option can be priced.
    group.bench_function("reject_one_sided", |b| {
        let swap = make_variance_swap(jan2, date!(2025 - 01 - 03), as_of);
        let market = variance_market(as_of, vec![1.20, 1.25, 1.30]);
        Case::new(&dates[..2], &[]).rejected_strip(&dates[..1]).run(
            b,
            "fx_variance_swap/tenor/reject_one_sided",
            || {
                swap.value(black_box(&market), as_of)
                    .expect_err("one-sided strike grid")
            },
            |err| {
                assert!(matches!(err, finstack_quant_core::Error::Validation(_)));
                assert!(err.to_string().contains("Carr-Madan replication failed"));
                json!(err.to_string())
            },
        );
    });
    group.bench_function("reject_1000001", |b| {
        let swap = make_variance_swap(jan2, date!(2025 - 05 - 30), as_of);
        let market = variance_market(
            as_of,
            (1500..=11270).map(|i| f64::from(i) * 0.0002).collect(),
        );
        Case::new(&dates[..101], &[]).run(
            b,
            "fx_variance_swap/tenor/reject_1000001",
            || {
                swap.value(black_box(&market), as_of)
                    .expect_err("above call cap")
            },
            |err| {
                assert!(
                    err.to_string()
                        .contains("101 expiries x 9901 steps) exceeds cap 1000000")
                );
                json!(err.to_string())
            },
        );
    });
    // Two EUR/USD log returns, A=126, receive on USD 1m, strike .01.
    // Settlement and central +/-1 bp DV01 use the independent slice 44
    // controls for a one-year ACT/365F payment factor of .99.
    let dates = &dates[2..5];
    let jan7 = date!(2025 - 01 - 07);
    let jan8 = date!(2025 - 01 - 08);
    let mut swap = make_variance_swap(date!(2025 - 01 - 06), jan8, jan7);
    swap.strike_variance = 0.01;
    swap.trading_days_per_year = 126.;
    group.bench_function("partial", |b| {
        let market = dense_market(jan7).insert_series(variance_history(&swap));
        // First close-to-close return is realized. The second carries the
        // observed move from 1.11 to 1.10 plus one day's Black strip.
        Case::new(dates, &dates[..2])
            .history("EURUSD", &dates[..2])
            .strips(&dates[2..], 1881, 1881)
            .run(
                b,
                "fx_variance_swap/tenor/partial",
                || swap.value(black_box(&market), jan7).expect("partial PV"),
                |pv| variance::usd(pv, 2_001.283_400_304_413_4, 1e-5),
            );
    });
    swap.publication = VariancePublication::released(jan8);
    swap.settlement_date = date!(2026 - 01 - 08);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(jan8)
        .day_count(DayCount::Act365F)
        .knots([(0., 1.), (1., 0.99)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert(discount)
        .unwrap()
        .insert_series(variance_history(&swap));
    for (label, phase, qualified, expected) in [
        ("before", VariancePhase::Unpublished, &dates[..2], 0.5),
        ("released", VariancePhase::Released, dates, 1.0),
    ] {
        let mut swap = swap.clone();
        swap.publication.phase = phase;
        group.bench_function(format!("status/{label}"), |b| {
            Case::new(dates, qualified)
                .history("EURUSD", qualified)
                .run(
                    b,
                    &format!("fx_variance_swap/tenor/status/{label}"),
                    || {
                        swap.realized_fraction_by_observations(black_box(&market), jan8)
                            .expect("qualified fraction")
                    },
                    |fraction| {
                        assert_eq!(*fraction, expected);
                        json!(fraction)
                    },
                );
        });
    }
    let fixed = Case::new(dates, dates).history("EURUSD", dates);
    group.bench_function("fixed_unpaid", |b| {
        fixed.run(
            b,
            "fx_variance_swap/tenor/fixed_unpaid",
            || swap.value(black_box(&market), jan8).expect("fixed PV"),
            |pv| variance::usd(pv, 224.931_508_981_571, 1e-8),
        );
    });
    group.bench_function("fixed_dv01", |b| {
        fixed.central_dv01().run(
            b,
            "fx_variance_swap/tenor/fixed_dv01",
            || {
                swap.price_with_metrics(
                    black_box(&market),
                    jan8,
                    &[MetricId::Dv01],
                    Default::default(),
                )
                .expect("signed DV01")
            },
            |result| {
                let dv01 = result.get_measures()[MetricId::Dv01.as_str()];
                assert!((dv01 + 0.022_493_150_935_650_703).abs() < 1e-9, "{dv01}");
                json!({"pv":variance::usd(&result.value,224.931_508_981_571,1e-8),"dv01":dv01})
            },
        );
    });
    group.bench_function("export/fixed", |b| {
        fixed.run(
            b,
            "fx_variance_swap/tenor/export/fixed",
            || {
                swap.cashflow_schedule(black_box(&market), jan8)
                    .expect("fixed cash")
            },
            |schedule| {
                variance::settlement(
                    schedule,
                    "FXVAR-BENCH",
                    &swap.publication,
                    date!(2026 - 01 - 08),
                    Some(227.203_544_425_829_3),
                )
            },
        );
    });
    swap.settlement_date = jan8;
    swap.payment = VariancePayment::Discharged { date: jan8 };
    let empty = MarketContext::new();
    group.bench_function("discharged", |b| {
        Case::new(dates, dates).run(
            b,
            "fx_variance_swap/tenor/discharged",
            || swap.value(black_box(&empty), jan8).expect("discharged"),
            |pv| variance::usd(pv, 0., 1e-8),
        );
    });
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
            assert!(inst.quantity > 0.0 && inst.payoff_fx_rate > 0.0);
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
