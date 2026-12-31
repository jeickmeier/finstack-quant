//! Commodity instrument pricing benchmarks.
//!
//! Covers:
//! - [`CommodityForward`]: outright forward PV.
//! - [`CommoditySwap`]: fixed-float swap with monthly resets.
//! - [`CommoditySpotOption`]: Black-76 vanilla option PV and Greeks.
//! - [`CommodityAsianOption`]: arithmetic and geometric averaging, by fixing count.
//! - [`CommoditySpreadOption`]: Kirk's approximation for two-leg spreads.
//! - [`CommoditySwaption`]: option on commodity swap via Black-76 swaption model.

#[path = "../../benches/support/mod.rs"]
mod support;

use criterion::{Bencher, BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor, TenorUnit};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, PriceCurve, PriceCurveKind,
};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::Position;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::instruments::{PayReceive, PricingOptions, SettlementType};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_exotics::commodity::CommodityUnderlyingParams;
use finstack_quant_valuations_exotics::commodity::commodity_asian_option::CommodityAsianOption;
use finstack_quant_valuations_exotics::commodity::commodity_forward::CommodityForward;
use finstack_quant_valuations_exotics::commodity::commodity_spot_option::CommoditySpotOption;
use finstack_quant_valuations_exotics::commodity::commodity_spread_option::CommoditySpreadOption;
use finstack_quant_valuations_exotics::commodity::commodity_swap::CommoditySwap;
use finstack_quant_valuations_exotics::commodity::commodity_swaption::CommoditySwaption;
use finstack_quant_valuations_test_support::volatility as volatility_support;
use std::hint::black_box;
use time::macros::date;

const BASE_DATE: Date = date!(2025 - 01 - 01);

/// Ten forward prices over five years, growing from `spot` at the annual `carry` rate.
fn price_curve(id: &str, spot: f64, carry: f64) -> PriceCurve {
    let knots = [0.0, 0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0]
        .map(|t: f64| (t, spot * (carry * t).exp()));
    PriceCurve::builder(id)
        .kind(PriceCurveKind::Price)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .base_date(BASE_DATE)
        .knots(knots)
        .build()
        .expect("commodity price curve")
}

/// USD-OIS discount curve, WTI, CL, NG and RBOB forward curves, and flat vol surfaces.
fn create_commodity_market() -> MarketContext {
    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(BASE_DATE)
        .knots([
            (0.0, 1.0),
            (0.5, 0.975),
            (1.0, 0.95),
            (2.0, 0.90),
            (5.0, 0.78),
            (10.0, 0.60),
        ])
        .interp(InterpStyle::Linear)
        .day_count(DayCount::Act365F)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    let wti_vol = volatility_support::flat_vol_surface(
        "WTI-VOL",
        &[0.25, 0.5, 1.0, 2.0],
        &[50.0, 60.0, 70.0, 80.0, 90.0],
        0.30,
        None,
    );
    let cl_vol = volatility_support::flat_vol_surface(
        "CL-VOL",
        &[0.25, 0.5, 1.0, 2.0],
        &[50.0, 60.0, 70.0, 80.0, 90.0],
        0.30,
        None,
    );
    let ng_vol = volatility_support::flat_vol_surface(
        "NG-VOL",
        &[0.25, 0.5, 1.0, 2.0],
        &[2.0, 3.0, 4.0, 5.0, 6.0],
        0.35,
        None,
    );
    let rbob_vol = volatility_support::flat_vol_surface(
        "RBOB-VOL",
        &[0.25, 0.5, 1.0, 2.0],
        &[60.0, 75.0, 90.0, 105.0, 120.0],
        0.32,
        None,
    );

    MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(price_curve("WTI-FWD", 75.0, 0.05))
        .expect("insert market curve")
        .insert(price_curve("CL-FORWARD", 75.0, 0.05))
        .expect("insert market curve")
        .insert(price_curve("NG-FORWARD", 3.5, 0.02))
        .expect("insert market curve")
        .insert(price_curve("RBOB-FORWARD", 90.0, 0.04))
        .expect("insert market curve")
        .insert_surface(wti_vol)
        .insert_surface(cl_vol)
        .insert_surface(ng_vol)
        .insert_surface(rbob_vol)
}

fn wti_underlying() -> CommodityUnderlyingParams {
    CommodityUnderlyingParams::new("Energy", "CL", "BBL", Currency::USD)
}

fn forward_contract(label: &str, maturity: Date) -> CommodityForward {
    CommodityForward::builder()
        .id(InstrumentId::new(label))
        .underlying(wti_underlying())
        .quantity(1000.0)
        .multiplier(1.0)
        .maturity(maturity)
        .position(Position::Long)
        .contract_price_opt(Some(72.0))
        .forward_curve_id(CurveId::new("WTI-FWD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .settlement_calendar_id_opt(Some("usny".into()))
        .attributes(Attributes::default())
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .build()
        .expect("commodity forward for benchmark")
}

fn commodity_swap_contract(label: &str, end: Date) -> CommoditySwap {
    CommoditySwap::builder()
        .id(InstrumentId::new(label))
        .underlying(wti_underlying())
        .quantity(10_000.0)
        .fixed_price(75.0)
        .forward_curve_id(CurveId::new("WTI-FWD"))
        .side(PayReceive::Pay)
        .start_date(BASE_DATE)
        .maturity(end)
        .frequency(Tenor::new(1, TenorUnit::Months).expect("valid tenor fixture"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .attributes(Attributes::default())
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .build()
        .expect("commodity swap for benchmark")
}

fn commodity_call_option(label: &str, expiry: Date) -> CommoditySpotOption {
    CommoditySpotOption::builder()
        .id(InstrumentId::new(label))
        .underlying(wti_underlying())
        .strike(75.0)
        .option_type(OptionType::Call)
        .exercise_style(ExerciseStyle::European)
        .expiry(expiry)
        .quantity(1000.0)
        .multiplier(1.0)
        .settlement(SettlementType::Cash)
        .forward_curve_id(CurveId::new("WTI-FWD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("WTI-VOL"))
        .day_count(DayCount::Act365F)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::default())
        .build()
        .expect("commodity option for benchmark")
}

fn bench_commodity_forward_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("commodity_forward_pv");
    group.bench_function("6M", |b| {
        let market = create_commodity_market();
        let fwd = forward_contract("WTI-FWD-6M", date!(2025 - 07 - 01));
        support::bench(
            b,
            || {
                fwd.value(black_box(&market), black_box(BASE_DATE))
                    .expect("commodity forward pricing must succeed")
            },
            |value| assert!(value.amount().is_finite()),
        );
    });
    group.finish();
}

fn bench_commodity_swap_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("commodity_swap_pv");
    group.bench_function("2Y", |b| {
        let market = create_commodity_market();
        let swap = commodity_swap_contract("WTI-SWAP-2Y", date!(2027 - 01 - 01));
        support::bench(
            b,
            || {
                swap.value(black_box(&market), black_box(BASE_DATE))
                    .expect("commodity swap pricing must succeed")
            },
            |value| assert!(value.amount().is_finite()),
        );
    });
    group.finish();
}

fn bench_commodity_spot_option_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("commodity_spot_option_pv");
    group.bench_function("6M", |b| {
        let market = create_commodity_market();
        let opt = commodity_call_option("WTI-OPT-6M", date!(2025 - 07 - 01));
        support::bench(
            b,
            || {
                opt.value(black_box(&market), black_box(BASE_DATE))
                    .expect("commodity spot option pricing must succeed")
            },
            |value| assert!(value.amount().is_finite()),
        );
    });
    group.finish();
}

fn bench_commodity_spot_option_greeks(c: &mut Criterion) {
    let mut group = c.benchmark_group("commodity_spot_option_greeks");
    group.bench_function("6M", |b| {
        let market = create_commodity_market();
        let opt_6m = commodity_call_option("WTI-OPT-6M-GREEKS", date!(2025 - 07 - 01));
        let greeks = [
            MetricId::Delta,
            MetricId::Gamma,
            MetricId::Vega,
            MetricId::Theta,
        ];
        support::bench(
            b,
            || {
                opt_6m
                    .price_with_metrics(
                        black_box(&market),
                        black_box(BASE_DATE),
                        black_box(&greeks),
                        PricingOptions::default(),
                    )
                    .expect("commodity spot option Greeks must succeed")
            },
            |result| {
                let measures = result.get_measures();
                assert!(greeks.iter().all(|greek| measures.contains_key(greek)));
            },
        );
    });
    group.finish();
}

// Asian option benchmarks

/// Asian call with `n_obs` fixings, one every `spacing_days`, paid two days after the last.
fn asian_option(method: AveragingMethod, n_obs: i64, spacing_days: i64) -> CommodityAsianOption {
    let fixing_dates = (1..=n_obs)
        .map(|i| BASE_DATE + time::Duration::days(i * spacing_days))
        .collect();
    CommodityAsianOption::builder()
        .id(InstrumentId::new("CL-ASIAN-BENCH"))
        .underlying(wti_underlying())
        .strike(75.0)
        .option_type(OptionType::Call)
        .averaging_method(method)
        .fixing_dates(fixing_dates)
        .quantity(1000.0)
        .expiry(BASE_DATE + time::Duration::days(n_obs * spacing_days + 2))
        .forward_curve_id(CurveId::new("CL-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("CL-VOL"))
        .day_count(DayCount::Act365F)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::default())
        .build()
        .expect("commodity Asian option")
}

fn time_asian(
    b: &mut Bencher<'_>,
    asian: &CommodityAsianOption,
    market: &MarketContext,
    as_of: Date,
) {
    support::bench(
        b,
        || {
            asian
                .value(black_box(market), black_box(as_of))
                .expect("commodity Asian PV")
        },
        |value| assert!(value.amount().is_finite()),
    );
}

const METHODS: [(&str, AveragingMethod); 2] = [
    ("arithmetic", AveragingMethod::Arithmetic),
    ("geometric", AveragingMethod::Geometric),
];

/// Turnbull-Wakeman moment matching over twelve monthly fixings.
fn bench_commodity_asian_option_obs_count(c: &mut Criterion) {
    let mut group = c.benchmark_group("commodity_asian_option/obs_count");
    group.bench_function("12obs", |b| {
        let asian = asian_option(AveragingMethod::Arithmetic, 12, 30);
        time_asian(b, &asian, &create_commodity_market(), BASE_DATE);
    });
    group.finish();
}

/// Arithmetic against geometric averaging.
fn bench_commodity_asian_option_method(c: &mut Criterion) {
    let mut group = c.benchmark_group("commodity_asian_option/method");
    for (name, method) in METHODS {
        group.bench_function(name, |b| {
            let asian = asian_option(method, 12, 30);
            time_asian(b, &asian, &create_commodity_market(), BASE_DATE);
        });
    }
    group.finish();
}

// Spread option benchmarks

/// Benchmark crack spread option (WTI vs RBOB) using Kirk's approximation.
///
/// Measures Kirk's approximation: two forward lookups, vol surface interpolation
/// per leg, and correlation-adjusted effective volatility computation.
fn bench_commodity_spread_option_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("commodity_spread_option/tenor");
    group.bench_function("6M", |b| {
        let market = create_commodity_market();
        let expiry = BASE_DATE + time::Duration::days(180);
        let spread_opt = CommoditySpreadOption::builder()
            .id(InstrumentId::new("CRACK-SPREAD-BENCH"))
            .currency(Currency::USD)
            .option_type(OptionType::Call)
            .expiry(expiry)
            .strike(10.0)
            .quantity(1000.0)
            .leg1_forward_curve_id(CurveId::new("RBOB-FORWARD"))
            .leg2_forward_curve_id(CurveId::new("WTI-FWD"))
            .leg1_vol_surface_id(CurveId::new("RBOB-VOL"))
            .leg2_vol_surface_id(CurveId::new("WTI-VOL"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .correlation(0.85)
            .day_count(DayCount::Act365F)
            .instrument_pricing_overrides(InstrumentPricingOverrides::default())
            .attributes(Attributes::default())
            .build()
            .expect("commodity option");

        support::bench(
            b,
            || {
                spread_opt
                    .value(black_box(&market), black_box(BASE_DATE))
                    .expect("commodity spread option pricing must succeed")
            },
            |value| assert!(value.amount().is_finite()),
        );
    });
    group.finish();
}

// Swaption benchmarks

/// Benchmark commodity swaption pricing with a two-year underlying swap.
///
/// Measures Black-76 swaption model: swap payment schedule generation,
/// weighted-average forward rate computation, and discount factor chain.
fn bench_commodity_swaption_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("commodity_swaption/swap_tenor");
    group.bench_function("2Y", |b| {
        let market = create_commodity_market();
        let expiry = date!(2026 - 01 - 01);
        let swap_start = expiry + time::Duration::days(2);
        let swap_end = date!(2028 - 01 - 01);

        let swaption = CommoditySwaption::builder()
            .id(InstrumentId::new("NG-SWAPTION-BENCH"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "NG",
                "MMBTU",
                Currency::USD,
            ))
            .option_type(OptionType::Call)
            .expiry(expiry)
            .underlying_start_date(swap_start)
            .underlying_maturity(swap_end)
            .swap_frequency(Tenor::new(1, TenorUnit::Months).expect("valid tenor fixture"))
            .fixed_price(3.50)
            .quantity(10_000.0)
            .forward_curve_id(CurveId::new("NG-FORWARD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .vol_surface_id(CurveId::new("NG-VOL"))
            .day_count(DayCount::Act365F)
            .instrument_pricing_overrides(InstrumentPricingOverrides::default())
            .attributes(Attributes::default())
            .build()
            .expect("commodity swaption");

        support::bench(
            b,
            || {
                swaption
                    .value(black_box(&market), black_box(BASE_DATE))
                    .expect("commodity swaption pricing must succeed")
            },
            |value| assert!(value.amount().is_finite()),
        );
    });
    group.finish();
}

/// Market with a volatility surface out to five years, past the last fixing.
fn long_dated_market(volatility: f64) -> MarketContext {
    create_commodity_market().insert_surface(volatility_support::flat_vol_surface(
        "CL-VOL",
        &[0.25, 0.5, 1.0, 2.0, 5.0],
        &[50.0, 60.0, 70.0, 80.0, 90.0],
        volatility,
        None,
    ))
}

/// Scale the fixing count over a fixed horizon of 1,260 calendar days.
fn bench_commodity_asian_fixing_count(c: &mut Criterion) {
    let mut group = c.benchmark_group("commodity_asian_option/fixing_count");
    for (name, method) in METHODS {
        for n_obs in [12_i64, 60, 252, 1260] {
            group.bench_function(BenchmarkId::new(name, n_obs), |b| {
                let asian = asian_option(method, n_obs, 1260 / n_obs);
                time_asian(b, &asian, &long_dated_market(0.30), BASE_DATE);
            });
        }
    }
    group.finish();
}

/// Half of the fixings are in the past, so pricing also checks and accumulates history.
fn bench_commodity_asian_seasoned(c: &mut Criterion) {
    let mut group = c.benchmark_group("commodity_asian_option/seasoned");
    for (name, method) in METHODS {
        group.bench_function(format!("{name}_252obs_126realized"), |b| {
            let as_of = BASE_DATE + time::Duration::days(630);
            let mut asian = asian_option(method, 252, 5);
            let history = (1..=126).map(|i| 75.0 + 0.02 * f64::from(i));
            asian.past_fixings = asian.fixing_dates.iter().copied().zip(history).collect();
            time_asian(b, &asian, &long_dated_market(0.30), as_of);
        });
    }
    group.finish();
}

/// Zero and very small volatility, in the money on a flat forward curve.
fn bench_commodity_asian_volatility(c: &mut Criterion) {
    let mut group = c.benchmark_group("commodity_asian_option/volatility");
    for (name, method) in METHODS {
        for (vol_name, volatility) in [("zero", 0.0), ("small", 1.0e-5)] {
            group.bench_function(format!("{name}_252obs_{vol_name}"), |b| {
                let flat_forward = PriceCurve::flat(
                    "CL-FORWARD",
                    BASE_DATE,
                    75.0,
                    PriceCurveKind::Price,
                    DayCount::Act365F,
                )
                .expect("flat price curve");
                let market = long_dated_market(volatility)
                    .insert(flat_forward)
                    .expect("insert market curve");
                let mut asian = asian_option(method, 252, 5);
                asian.strike = 70.0;
                time_asian(b, &asian, &market, BASE_DATE);
            });
        }
    }
    group.finish();
}

criterion_group!(
    commodity_benches,
    bench_commodity_forward_pv,
    bench_commodity_swap_pv,
    bench_commodity_spot_option_pv,
    bench_commodity_spot_option_greeks,
    bench_commodity_asian_option_obs_count,
    bench_commodity_asian_option_method,
    bench_commodity_spread_option_pv,
    bench_commodity_swaption_pv,
    bench_commodity_asian_fixing_count,
    bench_commodity_asian_seasoned,
    bench_commodity_asian_volatility,
);
criterion_main!(commodity_benches);
