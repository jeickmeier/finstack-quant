//! Monte Carlo, barrier PDE, and analytical barrier FD Greeks exotic pricing benchmarks.
//!
//! `AsianOption`'s `Instrument::value` uses Turnbull–Wakeman for arithmetic averages; the Asian group
//! selects `ModelKey::MonteCarloGBM` through the `EXOTICS` family registry so timings reflect
//! configured Monte Carlo paths.
//!
//! Barrier cases price total at-hit rebates under continuous and quarterly monitoring, plus
//! analytical barrier FD Greeks (`barrier_option_fd_greeks_5_metrics`).
//!
//! Equity path-dependent MC benchmarks (`autocallable_mc`, `cliquet_option_mc`) live in
//! `finstack-quant-valuations-equity`'s `equity_exotics_pricing` target.

#![allow(clippy::unwrap_used)]

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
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
use finstack_quant_core::types::{Attributes, BarrierType, CurveId, PayoutTiming, PriceId};
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::instruments::{
    Instrument, Monitoring, Position, PricingOptions,
};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::{InstrumentType, ModelKey, PricerKey, PricerRegistry};
use finstack_quant_valuations_exotics::EXOTICS;
use finstack_quant_valuations_exotics::exotics::asian_option::{AsianMcEstimator, AsianOption};
use finstack_quant_valuations_exotics::exotics::barrier_option::{
    BarrierOption, BarrierPdeConfig, FlatCarryPolicy,
};
use finstack_quant_valuations_exotics::exotics::lookback_option::{LookbackOption, LookbackType};
use std::hint::black_box;
use time::Month;

#[path = "../../benches/support/equity_mc.rs"]
mod equity_mc;
use equity_mc::{as_of, assert_usd_value, create_mc_market, fixture_fields};
#[path = "../../benches/support/record.rs"]
mod record;
#[path = "../../benches/support/mod.rs"]
mod support;

fn exotics_pricer_registry() -> PricerRegistry {
    let mut registry = PricerRegistry::new();
    EXOTICS
        .register_pricers(&mut registry)
        .expect("register exotics pricers");
    registry
}

fn asian_option(mc_paths: usize) -> AsianOption {
    let expiry = Date::from_calendar_date(2026, Month::January, 1).unwrap();
    AsianOption {
        id: "ASIAN-BENCH".into(),
        underlying_ticker: "SPOT".to_string(),
        spot_id: "SPOT".into(),
        strike: 100.0,
        option_type: OptionType::Call,
        position: Position::Long,
        expiry,
        payment_date: None,
        payment_status: None,
        fixing_authority: None,
        mc_estimator: Some(AsianMcEstimator::PlainGbm),
        quantity: 1.0,
        currency: Currency::USD,
        averaging_method: AveragingMethod::Arithmetic,
        fixing_dates: vec![
            Date::from_calendar_date(2025, Month::July, 1).unwrap(),
            expiry,
        ],
        day_count: DayCount::Act365F,
        discount_curve_id: "USD-OIS".into(),
        vol_surface_id: "SPOT_VOL".into(),
        div_yield_id: None,
        instrument_pricing_overrides: InstrumentPricingOverrides::default().with_mc_paths(mc_paths),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
        past_fixings: vec![],
    }
}

fn lookback_option(mc_paths: usize) -> LookbackOption {
    let expiry = Date::from_calendar_date(2026, Month::January, 1).unwrap();
    LookbackOption::builder()
        .id("LOOKBACK-BENCH".into())
        .monitoring_start_opt(Some(as_of()))
        .underlying_ticker("SPOT".to_string())
        .strike_opt(Some(100.0))
        .option_type(OptionType::Call)
        .lookback_type(LookbackType::FixedStrike)
        .expiry(expiry)
        .quantity(1.0)
        .currency(Currency::USD)
        .day_count(DayCount::Act365F)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .spot_id("SPOT".into())
        .vol_surface_id(CurveId::new("SPOT_VOL"))
        .div_yield_id_opt(Some(PriceId::new("SPOT_DIV")))
        .monitoring(Monitoring::Discrete {
            // Monthly contractual observations through expiry.
            observation_dates: (2..=12)
                .map(|month| {
                    Date::from_calendar_date(2025, Month::try_from(month).unwrap(), 1).unwrap()
                })
                .chain(std::iter::once(expiry))
                .collect(),
        })
        .instrument_pricing_overrides(InstrumentPricingOverrides::default().with_mc_paths(mc_paths))
        .attributes(Attributes::new())
        .observed_max_opt(None)
        .build()
        .unwrap()
}

fn bench_asian_option_mc(c: &mut Criterion) {
    let mut group = c.benchmark_group("asian_option_mc");
    // These dated options have no control pilot. Compare the raw arithmetic
    // call mean in USD on the independent Philox4x32-10 GBM panel.
    let references: serde_json::Value =
        serde_json::from_str(include_str!("../tests/performance/asian_option.json"))
            .expect("seeded Asian references");
    // Register the 10,000-path/12-fixing pivot only once across the two axes.
    for (name, paths, fixing_count, seasoned) in [
        ("2500", 2_500_usize, 2, false),
        ("paths_2500_fixings_12", 2_500, 12, false),
        ("paths_10000_fixings_12", 10_000, 12, false),
        ("paths_50000_fixings_12", 50_000, 12, false),
        ("paths_10000_fixings_2", 10_000, 2, false),
        ("paths_10000_fixings_52", 10_000, 52, false),
        ("seasoned_paths_10000_fixings_12_past_6", 10_000, 12, true),
    ] {
        let case = format!("asian_option_mc/{name}");
        let expected = references[&case]["base"]["mean_x"]
            .as_f64()
            .expect("base case value");
        group.throughput(Throughput::Elements(paths as u64));
        group.bench_with_input(BenchmarkId::from_parameter(name), &paths, |b, &paths| {
            let as_of = if seasoned {
                Date::from_calendar_date(2025, Month::July, 1).expect("seasoned valuation date")
            } else {
                as_of()
            };
            let market = create_mc_market(as_of);
            let mut option = asian_option(paths);
            if fixing_count == 12 {
                option.fixing_dates = (2..=12)
                    .map(|month| Date::from_calendar_date(2025, Month::try_from(month).unwrap(), 1).unwrap())
                    .chain(std::iter::once(option.expiry))
                    .collect();
            } else if fixing_count == 52 {
                option.fixing_dates = (1..=52)
                    .map(|i| as_of + time::Duration::days(365 * i / 52))
                    .collect();
            }
            if seasoned {
                option.past_fixings = option.fixing_dates.iter().copied().take(6)
                    .zip([98.0, 101.0, 99.0, 102.0, 103.0, 100.0])
                    .collect();
            }
            let registry = exotics_pricer_registry();
            assert_eq!(option.instrument_pricing_overrides.model_config.mc_paths, Some(paths));
            assert_eq!(option.instrument_pricing_overrides.model_config.asian_control_pilot_groups, None);
            assert_eq!(option.fixing_dates.len(), fixing_count);
            assert_eq!(option.past_fixings.len(), if seasoned { 6 } else { 0 });
            support::bench(
                b,
                || {
                    registry
                        .price_with_metrics(
                            &option,
                            ModelKey::MonteCarloGBM,
                            black_box(&market),
                            black_box(as_of),
                            &[],
                            PricingOptions::default(),
                        )
                        .expect("Asian Monte Carlo price")
                },
                |result| {
                    assert_usd_value(&result.value);
                    assert_eq!(result.provenance.as_ref().expect("pricing provenance").model, ModelKey::MonteCarloGBM);
                    assert!((result.value.amount() - expected).abs() <= 1e-10);
                    record::capture(&case, || {
                        serde_json::json!({
                            "fixture": fixture_fields(&option, &market, as_of, ModelKey::MonteCarloGBM),
                            "output": {"valuation": result},
                        })
                    });
                },
            );
        });
    }
    group.finish();
}

fn bench_lookback_option_mc(c: &mut Criterion) {
    let mut group = c.benchmark_group("lookback_option_mc");
    let as_of = as_of();
    let paths = 2_500_u64;
    group.throughput(Throughput::Elements(paths));
    group.bench_with_input(BenchmarkId::from_parameter(paths), &paths, |b, &paths| {
        let market = create_mc_market(as_of);
        let option = lookback_option(paths as usize);
        assert_eq!(option.default_model(), ModelKey::MonteCarloGBM);
        assert_eq!(
            option.instrument_pricing_overrides.model_config.mc_paths,
            Some(paths as usize)
        );
        support::bench(
            b,
            || {
                option
                    .value(black_box(&market), black_box(as_of))
                    .expect("lookback Monte Carlo price")
            },
            |value| {
                assert_usd_value(value);
                record::capture(&format!("lookback_option_mc/{paths}"), || {
                    serde_json::json!({
                        "fixture": fixture_fields(&option, &market, as_of, ModelKey::MonteCarloGBM),
                        "output": {"value": value},
                    })
                });
            },
        );
    });
    group.finish();
}

fn bench_barrier_monitoring(c: &mut Criterion) {
    let as_of = as_of();
    let mut group = c.benchmark_group("barrier_monitoring");
    for (monitoring_name, monitoring) in [
        ("continuous", Monitoring::Continuous),
        (
            "quarterly",
            Monitoring::Discrete {
                observation_dates: [91, 182, 273, 365]
                    .map(|days| as_of + time::Duration::days(days))
                    .to_vec(),
            },
        ),
    ] {
        for (model_name, model) in [
            ("gbm_2500_paths", ModelKey::MonteCarloGBM),
            ("heston_2500_paths", ModelKey::MonteCarloHeston),
            ("pde", ModelKey::PdeCrankNicolson1D),
        ] {
            group.bench_function(format!("{monitoring_name}/{model_name}"), |b| {
                let market = create_mc_market(as_of)
                    .insert_stochastic_vol_model(
                        finstack_quant_core::market_data::context::StochasticVolModel {
                            underlying: "SPX".into(),
                            base_date: as_of,
                            day_count: DayCount::Act365F,
                            parameters:
                                finstack_quant_core::market_data::context::StochasticVolParameters::Heston {
                                    v0: 0.0625,
                                    kappa: 2.0,
                                    theta: 0.0625,
                                    vol_of_vol: 0.3,
                                    rho: -0.5,
                                },
                        },
                    )
                    .expect("Heston block");
                let mut option = BarrierOption::example().unwrap();
                option.expiry = as_of + time::Duration::days(365);
                option.strike = 100.0;
                option.barrier = 120.0;
                option.barrier_type = BarrierType::UpAndOut;
                option.quantity = 1_000.0;
                option.rebate = Some(Money::from((25_i64, Currency::USD)));
                option.rebate_timing = Some(PayoutTiming::AtHit);
                option.spot_id = "SPOT".into();
                option.vol_surface_id = "SPOT_VOL".into();
                option.div_yield_id = Some("SPOT_DIV".into());
                option.instrument_pricing_overrides =
                    InstrumentPricingOverrides::default().with_mc_paths(2_500);
                option.monitoring = monitoring.clone();
                option.pde_config = Some(BarrierPdeConfig {
                    space_points: 201,
                    time_steps: 100,
                    truncation_std_devs: 6.0,
                    min_truncation_half_width: 0.5,
                    grid_concentration: 0.1,
                    max_grid_work: 500_000,
                });
                let registry = exotics_pricer_registry();
                let key = PricerKey::new(InstrumentType::BarrierOption, model);
                let pricer = registry.get_pricer(key).expect("barrier model available");
                assert_eq!(pricer.key(), key);
                support::bench(
                    b,
                    || {
                        pricer
                            .price_dyn(black_box(&option), black_box(&market), black_box(as_of))
                            .expect("barrier model price")
                    },
                    |result| {
                        assert_usd_value(&result.value);
                        record::capture(&format!("barrier_monitoring/{monitoring_name}/{model_name}"), || {
                            let fixture = fixture_fields(&option, &market, as_of, model);
                            serde_json::json!({"fixture": fixture, "output": {"valuation": result}})
                        });
                    },
                );
            });
        }
    }
    group.finish();
}

fn create_barrier_fd_option() -> BarrierOption {
    let as_of = as_of();
    BarrierOption {
        expiry_fixing: None,
        id: "BARRIER-12M".into(),
        underlying_ticker: "SPX".into(),
        strike: 100.0,
        barrier: 80.0,
        rebate: None,
        rebate_timing: None,
        option_type: OptionType::Call,
        position: Position::Long,
        barrier_type: BarrierType::DownAndOut,
        expiry: as_of + time::Duration::days(365),
        payment_date: None,
        payment_status: None,
        flat_carry_policy: FlatCarryPolicy::TerminalMatchedProxy,
        pde_config: None,
        monitoring_start_date: Some(as_of),
        at_hit_payment: None,
        observed_barrier_breached: None,
        quantity: 100.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        monitoring: Monitoring::Continuous,
        discount_curve_id: "USD_DISC".into(),
        spot_id: "SPX".into(),
        vol_surface_id: "SPX_VOL".into(),
        div_yield_id: Some("SPX_DIV".into()),
        instrument_pricing_overrides: InstrumentPricingOverrides::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

fn create_barrier_fd_market() -> MarketContext {
    let as_of = as_of();
    let disc = DiscountCurve::builder("USD_DISC")
        .base_date(as_of)
        .knots([
            (0.0, 1.0),
            (0.5, 0.98),
            (1.0, 0.96),
            (2.0, 0.92),
            (5.0, 0.80),
        ])
        .interp(InterpStyle::Linear)
        .day_count(DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let vol_surface = VolSurface::from_grid(
        "SPX_VOL",
        &[0.25, 0.5, 1.0, 2.0],
        &[80.0, 90.0, 100.0, 110.0, 120.0],
        &[0.25; 20],
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .unwrap();

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_price(
            "SPX",
            MarketScalar::price(Money::new(100.0, Currency::USD).expect("valid money fixture")),
        )
        .insert_price(
            "SPX_DIV",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        )
}

fn bench_barrier_option_fd_greeks(c: &mut Criterion) {
    c.bench_function("barrier_option_fd_greeks_5_metrics", |b| {
        let market = create_barrier_fd_market();
        let option = create_barrier_fd_option();
        let as_of = as_of();
        let greeks = [
            MetricId::Delta,
            MetricId::Gamma,
            MetricId::Vega,
            MetricId::Vanna,
            MetricId::Volga,
        ];
        assert_eq!(option.default_model(), ModelKey::BarrierBSContinuous);
        assert!(option.expiry > as_of);
        assert!(option.barrier < 100.0);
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
                    .expect("barrier option finite-difference Greeks")
            },
            |result| {
                assert_eq!(result.value.currency(), Currency::USD);
                assert!(result.value.amount().is_finite());
                for metric in &greeks {
                    assert!(
                        result
                            .get_measures()
                            .get(metric)
                            .expect("requested Greek")
                            .is_finite()
                    );
                }
            },
        );
    });
}

criterion_group!(
    benches,
    bench_asian_option_mc,
    bench_lookback_option_mc,
    bench_barrier_monitoring,
    bench_barrier_option_fd_greeks,
);
criterion_main!(benches);
