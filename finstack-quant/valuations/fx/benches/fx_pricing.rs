//! FX instrument pricing benchmarks.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::results::ValuationResult;
use finstack_quant_valuations_fx::FxSpotBasis;
use finstack_quant_valuations_fx::fx_forward::FxForward;
use finstack_quant_valuations_fx::fx_option::{
    FxDeltaConvention, FxOption, FxOptionDelivery, FxOptionPosition,
};
use finstack_quant_valuations_fx::fx_spot::FxSpot;
use finstack_quant_valuations_fx::fx_swap::FxSwap;
use finstack_quant_valuations_fx::ndf::Ndf;

#[path = "../../benches/support/mod.rs"]
mod support;
use std::hint::black_box;
use std::sync::Arc;
use time::Month;

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

/// Ten knots over ten years. The zero rate starts one percentage point below
/// `long_rate` and rises towards it.
fn discount_curve(id: &str, long_rate: f64) -> DiscountCurve {
    let knots = [0.0, 0.25, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 7.0, 10.0]
        .map(|t: f64| (t, (-(long_rate - 0.01 * (-t / 3.0).exp()) * t).exp()));
    DiscountCurve::builder(id)
        .base_date(base_date())
        .knots(knots)
        .interp(InterpStyle::Linear)
        .day_count(DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

fn create_market() -> MarketContext {
    let usd_curve = discount_curve("USD-OIS", 0.05);
    let eur_curve = discount_curve("EUR-OIS", 0.0475);

    let fx_provider = Arc::new(SimpleFxProvider::new());
    fx_provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .unwrap();
    fx_provider
        .set_quotes(&[(Currency::USD, Currency::CNY, 7.25)])
        .unwrap();
    let fx_matrix = FxMatrix::new(fx_provider, None);

    let vol_surface = VolSurface::from_grid(
        "EURUSD-VOL",
        &[0.25, 0.5, 1.0, 2.0],
        &[0.8, 0.9, 1.0, 1.1, 1.2],
        &[0.10; 20],
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .unwrap();

    MarketContext::new()
        .insert(usd_curve)
        .expect("insert market curve")
        .insert(eur_curve)
        .expect("insert market curve")
        .insert_fx(fx_matrix)
        .insert_surface(vol_surface)
}

fn call_option(id: String, expiry: Date) -> FxOption {
    FxOption::builder()
        .id(id.into())
        .spot_basis(FxSpotBasis::Cash)
        .delivery(FxOptionDelivery::cash_at_expiry())
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .strike(1.10)
        .option_type(OptionType::Call)
        .delta_convention(FxDeltaConvention::new(Currency::USD))
        .expiry(expiry)
        .day_count(DayCount::Act365F)
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .domestic_discount_curve_id("USD-OIS".into())
        .foreign_discount_curve_id("EUR-OIS".into())
        .vol_surface_id("EURUSD-VOL".into())
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .expect("valid FX option")
}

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

fn bench_fx_spot_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("fx_spot_pv");
    group.bench_function("eurusd", |b| {
        let market = create_market();
        let as_of = base_date();
        let spot = FxSpot::builder()
            .id(InstrumentId::new("EURUSD"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .notional(Money::from((1_i64, Currency::EUR)))
            .settlement_date(Date::from_calendar_date(2025, Month::January, 3).unwrap())
            .contract_rate(1.10)
            .domestic_discount_curve_id("USD-OIS".into())
            .foreign_discount_curve_id("EUR-OIS".into())
            .build()
            .expect("valid FX spot");
        support::bench(
            b,
            || {
                spot.value(black_box(&market), black_box(as_of))
                    .expect("FX spot PV")
            },
            check_usd,
        );
    });
    group.finish();
}

fn bench_fx_swap_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("fx_swap_pv");
    let swaps = [
        (
            "1M",
            Date::from_calendar_date(2025, Month::February, 3).unwrap(),
        ),
        (
            "3M",
            Date::from_calendar_date(2025, Month::April, 3).unwrap(),
        ),
        (
            "1Y",
            Date::from_calendar_date(2026, Month::January, 3).unwrap(),
        ),
    ];
    for (label, far_date) in swaps {
        group.bench_with_input(
            BenchmarkId::from_parameter(label),
            &far_date,
            |b, far_date| {
                let market = create_market();
                let as_of = base_date();
                let near_date = Date::from_calendar_date(2025, Month::January, 3).unwrap();
                let swap = FxSwap::builder()
                    .id(InstrumentId::new(format!("EURUSD-SWAP-{label}")))
                    .base_currency(Currency::EUR)
                    .quote_currency(Currency::USD)
                    .near_date(near_date)
                    .far_date(*far_date)
                    .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
                    .domestic_discount_curve_id("USD-OIS".into())
                    .foreign_discount_curve_id("EUR-OIS".into())
                    .near_rate(1.10)
                    .far_rate(1.105)
                    .build()
                    .unwrap();
                support::bench(
                    b,
                    || {
                        swap.value(black_box(&market), black_box(as_of))
                            .expect("FX swap PV")
                    },
                    check_usd,
                );
            },
        );
    }
    group.finish();
}

fn bench_fx_forward_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("fx_forward_pv");
    let tenors: [(&str, i64); 4] = [("1M", 30), ("3M", 90), ("6M", 180), ("1Y", 365)];
    for (label, days) in tenors {
        group.bench_with_input(BenchmarkId::from_parameter(label), &days, |b, days| {
            let market = create_market();
            let as_of = base_date();
            let maturity = as_of + time::Duration::days(*days);
            let forward = FxForward::builder()
                .spot_basis(FxSpotBasis::Cash)
                .id(InstrumentId::new(format!("EURUSD-FWD-{label}")))
                .base_currency(Currency::EUR)
                .quote_currency(Currency::USD)
                .maturity(maturity)
                .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
                .contract_rate(1.05)
                .domestic_discount_curve_id(CurveId::new("USD-OIS"))
                .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
                .attributes(Attributes::new())
                .build()
                .unwrap();
            support::bench(
                b,
                || {
                    forward
                        .value(black_box(&market), black_box(as_of))
                        .expect("FX forward PV")
                },
                check_usd,
            );
        });
    }
    group.finish();
}

fn bench_fx_option_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("fx_option_pv");
    let expiries: [(&str, i64); 3] = [("3M", 90), ("6M", 180), ("12M", 365)];
    for (label, days) in expiries {
        group.bench_with_input(BenchmarkId::from_parameter(label), &days, |b, days| {
            let market = create_market();
            let as_of = base_date();
            let expiry = as_of + time::Duration::days(*days);
            let option = call_option(format!("FX-CALL-{label}"), expiry);
            support::bench(
                b,
                || {
                    option
                        .value(black_box(&market), black_box(as_of))
                        .expect("FX option PV")
                },
                check_usd,
            );
        });
    }
    group.finish();
}

fn bench_fx_option_greeks(c: &mut Criterion) {
    let mut group = c.benchmark_group("fx_option_greeks_10_knots");
    group.bench_function("exercised_pending_delivery", |b| {
        let market = create_market();
        let as_of = base_date();
        let delivery = as_of + time::Duration::DAY;
        let mut option = FxOption::example().expect("EUR/USD call");
        option.expiry = as_of - time::Duration::DAY;
        option.strike = 1.05;
        option.delivery = FxOptionDelivery::Physical {
            date: delivery,
            position: FxOptionPosition::Long,
            exercised: Some(true),
            payment_status: None,
        };
        let greeks = [
            MetricId::Delta,
            MetricId::Gamma,
            MetricId::Vega,
            MetricId::Theta,
            MetricId::Rho,
            MetricId::ForeignRho,
        ];
        support::bench(
            b,
            || {
                option
                    .price_with_metrics(
                        black_box(&market),
                        black_box(as_of),
                        black_box(&greeks),
                        PricingOptions::default(),
                    )
                    .expect("exercised exchange Greeks")
            },
            |result| check_metrics(result, &greeks),
        );
    });
    group.bench_function("6M_delta_gamma_vega_theta_rho", |b| {
        let market = create_market();
        let as_of = base_date();
        let expiry = as_of + time::Duration::days(180);
        let option = call_option("FX-CALL-6M".to_string(), expiry);
        let greeks = [
            MetricId::Delta,
            MetricId::Gamma,
            MetricId::Vega,
            MetricId::Theta,
            MetricId::Rho,
        ];
        support::bench(
            b,
            || {
                option
                    .price_with_metrics(
                        black_box(&market),
                        black_box(as_of),
                        black_box(&greeks),
                        PricingOptions::default(),
                    )
                    .expect("FX option Greeks")
            },
            |result| check_metrics(result, &greeks),
        );
    });
    group.finish();
}

fn bench_ndf_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("ndf_pv");
    group.bench_function("cnyusd", |b| {
        let market = create_market();
        let as_of = base_date();
        let ndf = Ndf::example().expect("example");
        support::bench(
            b,
            || {
                ndf.value(black_box(&market), black_box(as_of))
                    .expect("NDF PV")
            },
            check_usd,
        );
    });
    group.finish();
}

criterion_group!(
    benches,
    bench_fx_spot_pv,
    bench_fx_swap_pv,
    bench_fx_forward_pv,
    bench_fx_option_pv,
    bench_fx_option_greeks,
    bench_ndf_pv
);
criterion_main!(benches);
