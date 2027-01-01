//! Finite-difference Greeks benchmarks.
//!
//! Isolates the per-instrument cost of requesting the full five-metric FD
//! set (delta, gamma, vega, vanna, volga) against a cheap closed-form
//! baseline:
//! - Equity option closed-form Greeks (baseline)
//! - Barrier option FD Greeks (analytical pricer repriced per bump)
//! - Asian option FD Greeks (Monte Carlo pricer repriced per bump)

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{BarrierType, CurveId, InstrumentId, PriceId};
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
use finstack_quant_valuations::instruments::exotics::asian_option::AsianOption;
use finstack_quant_valuations::instruments::exotics::barrier_option::BarrierOption;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions, SettlementType};
use finstack_quant_valuations::pricer::{ModelKey, STANDARD};
use finstack_quant_valuations::results::ValuationResult;
use finstack_quant_valuations_test_support::volatility::{act365f_clock, flat_vol_surface};
use std::hint::black_box;
use time::Month;

mod support;

fn as_of() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

fn discount_curve(id: &str) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(as_of())
        .knots([
            (0.0, 1.0),
            (0.5, 0.98),
            (1.0, 0.96),
            (2.0, 0.92),
            (5.0, 0.80),
        ])
        .interp(InterpStyle::Linear)
        .day_count(DayCount::Act365F)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

/// Flat 25% volatility on the given expiry and strike grid.
fn equity_vol(id: &str, expiries: &[f64], strikes: &[f64]) -> VolSurface {
    flat_vol_surface(id, expiries, strikes, 0.25, Some(act365f_clock(as_of())))
}

const EXPIRIES: [f64; 4] = [0.25, 0.5, 1.0, 2.0];
const STRIKES: [f64; 5] = [80.0, 90.0, 100.0, 110.0, 120.0];

/// Spot and dividend yield of the equity call.
fn with_equity_quotes(market: MarketContext) -> MarketContext {
    market
        .insert_price(
            "EQUITY-SPOT",
            MarketScalar::price(Money::from((100_i64, Currency::USD))),
        )
        .insert_price(
            "EQUITY-DIVYIELD",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        )
}

/// One market with the curves, surfaces and prices of every instrument.
fn create_market() -> MarketContext {
    let market = MarketContext::new()
        .insert(discount_curve("USD-OIS"))
        .expect("insert market curve")
        .insert(discount_curve("USD_DISC"))
        .expect("insert market curve")
        .insert_surface(equity_vol("EQUITY-VOL", &EXPIRIES, &STRIKES))
        .insert_surface(equity_vol("SPX_VOL", &EXPIRIES, &STRIKES))
        .insert_price(
            "SPX",
            MarketScalar::price(Money::from((100_i64, Currency::USD))),
        )
        .insert_price(
            "SPX_DIV",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        );
    with_equity_quotes(market)
}

/// The curve of the equity call and `unrelated` curves that no pricer reads, each
/// with 40 knots. It shows what a bumped market costs as the number of curves grows.
fn create_wide_market(unrelated: usize) -> MarketContext {
    let points: Vec<_> = (0..40).map(|i| (f64::from(i) * 0.5, 0.05)).collect();
    let mut market = MarketContext::new();
    let unrelated_ids = (0..unrelated).map(|i| format!("UNUSED-{i}"));
    for id in unrelated_ids.chain(["USD-OIS".to_string()]) {
        let curve = DiscountCurve::from_zero_rates(
            id,
            as_of(),
            &points,
            Compounding::Continuous,
            DayCount::Act365F,
            InterpStyle::LogLinear,
            ExtrapolationPolicy::Extend,
        )
        .expect("valid curve");
        market.insert_mut(curve).expect("insert market curve");
    }
    let surface = equity_vol("EQUITY-VOL", &[0.25, 1.0, 2.0], &[80.0, 100.0, 120.0]);
    with_equity_quotes(market.insert_surface(surface))
}

fn create_equity_option() -> EquityOption {
    EquityOption::builder()
        .id(InstrumentId::new("GREEKS-EQ-CALL"))
        .underlying_ticker("EQUITY".to_string())
        .strike(100.0)
        .option_type(OptionType::Call)
        .exercise_style(ExerciseStyle::European)
        .expiry(as_of() + time::Duration::days(365))
        .quantity(100.0)
        .currency(Currency::USD)
        .day_count(DayCount::Act365F)
        .settlement(SettlementType::Cash)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .spot_id("EQUITY-SPOT".into())
        .vol_surface_id(CurveId::new("EQUITY-VOL"))
        .div_yield_id_opt(Some(PriceId::new("EQUITY-DIVYIELD")))
        .attributes(Default::default())
        .build()
        .expect("equity option should build in benchmarks")
}

fn create_barrier_option() -> BarrierOption {
    BarrierOption {
        expiry_fixing: None,
        id: InstrumentId::new("GREEKS-BARRIER"),
        underlying_ticker: "SPX".into(),
        strike: 100.0,
        barrier: 80.0,
        rebate: None,
        rebate_timing: None,
        option_type: OptionType::Call,
        position: finstack_quant_valuations::instruments::Position::Long,
        barrier_type: BarrierType::DownAndOut,
        expiry: as_of() + time::Duration::days(365),
        payment_date: None,
        payment_status: None,
        monitoring_start_date: Some(as_of()),
        at_hit_payment: None,
        observed_barrier_breached: None,
        flat_carry_policy: finstack_quant_valuations::instruments::exotics::barrier_option::FlatCarryPolicy::default(),
        pde_config: None,
        quantity: 100.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        monitoring: finstack_quant_valuations::instruments::Monitoring::Continuous,
        discount_curve_id: CurveId::new("USD_DISC"),
        spot_id: "SPX".into(),
        vol_surface_id: CurveId::new("SPX_VOL"),
        div_yield_id: Some(finstack_quant_core::types::PriceId::new("SPX_DIV")),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

fn create_asian_option() -> AsianOption {
    // Monthly fixings over the 1y life; all strictly after `as_of`.
    let fixing_dates: Vec<finstack_quant_core::dates::Date> = (1..=12)
        .map(|m| Date::from_calendar_date(2025, Month::try_from(m).unwrap(), 28).unwrap())
        .collect();
    // Cap MC paths: each FD greek reprices the full simulation, so the
    // production default (10k paths) would make one iteration take seconds.
    let overrides = finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides::default()
        .with_mc_paths(200);
    AsianOption::builder()
        .id(InstrumentId::new("GREEKS-ASIAN"))
        .underlying_ticker("SPX".to_string())
        .strike(100.0)
        .option_type(OptionType::Call)
        .averaging_method(
            finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod::Arithmetic,
        )
        .expiry(as_of() + time::Duration::days(365))
        .fixing_dates(fixing_dates)
        .quantity(100.0)
        .currency(Currency::USD)
        .day_count(DayCount::Act365F)
        .discount_curve_id(CurveId::new("USD_DISC"))
        .spot_id("SPX".into())
        .vol_surface_id(CurveId::new("SPX_VOL"))
        .div_yield_id_opt(Some(PriceId::new("SPX_DIV")))
        .instrument_pricing_overrides(overrides)
        .attributes(Default::default())
        .build()
        .expect("asian option should build in benchmarks")
}

const FD_GREEK_SET: [finstack_quant_valuations::metrics::MetricId; 5] = [
    finstack_quant_valuations::metrics::MetricId::Delta,
    finstack_quant_valuations::metrics::MetricId::Gamma,
    finstack_quant_valuations::metrics::MetricId::Vega,
    finstack_quant_valuations::metrics::MetricId::Vanna,
    finstack_quant_valuations::metrics::MetricId::Volga,
];

/// The result must come from the expected model.
fn assert_model(result: &ValuationResult, model: ModelKey) {
    let provenance = result.provenance.as_ref().expect("pricing provenance");
    assert_eq!(provenance.model, model);
}

fn bench_full_greek_set<I: Instrument>(
    c: &mut Criterion,
    name: &str,
    make_instrument: impl Fn() -> I,
    model: ModelKey,
) {
    c.bench_function(name, |b| {
        let market = create_market();
        let instrument = make_instrument();
        support::bench(
            b,
            || {
                instrument
                    .price_with_metrics(
                        black_box(&market),
                        black_box(as_of()),
                        black_box(&FD_GREEK_SET),
                        PricingOptions::default(),
                    )
                    .expect("full FD Greek set")
            },
            |result| assert_model(result, model),
        );
    });
}

fn bench_fd_greeks(c: &mut Criterion) {
    bench_full_greek_set(
        c,
        "fd_greeks/equity_option_closed_form",
        create_equity_option,
        ModelKey::Black76,
    );
    bench_full_greek_set(
        c,
        "fd_greeks/barrier_option_fd",
        create_barrier_option,
        ModelKey::BarrierBSContinuous,
    );
    c.bench_function("fd_greeks/asian_option_mc_fd", |b| {
        let market = create_market();
        let instrument = create_asian_option();
        let registry = STANDARD.pricers();
        support::bench(
            b,
            || {
                registry
                    .price_with_metrics(
                        black_box(&instrument),
                        ModelKey::MonteCarloGBM,
                        black_box(&market),
                        black_box(as_of()),
                        black_box(&FD_GREEK_SET),
                        PricingOptions::default(),
                    )
                    .expect("Monte Carlo full FD Greek set")
            },
            |result| assert_model(result, ModelKey::MonteCarloGBM),
        );
    });
}

fn bench_context_bump_vanna(c: &mut Criterion) {
    use finstack_quant_valuations::metrics::MetricId;

    for unrelated in [64usize, 1024] {
        c.bench_function(
            &format!("context_bump_consumer/equity_vanna/curves_{unrelated}"),
            |b| {
                let market = create_wide_market(unrelated);
                let instrument = create_equity_option();
                b.iter(|| {
                    instrument
                        .price_with_metrics(
                            black_box(&market),
                            as_of(),
                            black_box(&[MetricId::Vanna]),
                            PricingOptions::default(),
                        )
                        .expect("equity vanna")
                });
            },
        );
    }
}

criterion_group!(benches, bench_fd_greeks, bench_context_bump_vanna);
criterion_main!(benches);
