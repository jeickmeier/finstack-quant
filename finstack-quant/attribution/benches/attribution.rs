//! Cost of each attribution call at one size. `attribution_scale` measures growth.

#[path = "support/fixtures.rs"]
mod fixtures;
#[path = "support/markets.rs"]
mod markets;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_attribution::{
    AttributionEnvelope, AttributionMethod, AttributionRequest, AttributionSpec, ExecutionPolicy,
    MarketRestoreFlags, MarketSnapshot, ReturnContributionSpec, TaylorAttributionConfig,
    attribute_pnl, attribute_pnl_metrics_based, attribute_return_contribution,
    default_waterfall_order, pnl_bridge, translate_to_target_currency,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, StubKind};
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_core::market_data::scalars::{InflationSeries, MarketScalar};
use finstack_quant_core::market_data::term_structures::{HazardCurve, InflationCurve};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::Rate;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::PricingOptions;
use finstack_quant_valuations::instruments::equity::spot::Equity;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use finstack_quant_valuations::metrics::MetricId;
use fixtures::{
    BASE_RATE, USD_OIS, build_flat_curve, calendar_date, return_contribution_spec, sample_bond,
};
use markets::BondMarkets;
use std::hint::black_box;
use std::sync::Arc;
use time::Month;

const EUR_OIS: &str = "EUR-OIS";

fn sample_eur_bond(id: &str, maturity_year_offset: i32) -> Bond {
    let issue = calendar_date(2025, 1, 1);
    let maturity =
        Date::from_calendar_date(2025 + maturity_year_offset, Month::January, 1).unwrap();
    Bond::builder()
        .id(id.into())
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(
            finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::fixed(
                0.05,
                finstack_quant_core::dates::Tenor::semi_annual(),
                finstack_quant_core::dates::DayCount::Thirty360,
            )
            .expect("valid fixed spec"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id(EUR_OIS.into())
        .settlement_convention(
            finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 2,
                settlement_calendar_id: Some("target2".into()),
                ..Default::default()
            },
        )
        .build()
        .unwrap()
        .with_stub(StubKind::ShortFront)
        .unwrap()
}

/// Tenors in years of the ten knots on the credit and inflation curves.
const TENORS: [f64; 10] = [0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 7.0, 10.0, 20.0, 30.0];

/// Intensities that rise by 2 bp a year from `level`.
fn hazard_curve(as_of: Date, level: f64) -> HazardCurve {
    HazardCurve::builder("ACME-HAZ")
        .base_date(as_of)
        .knots(TENORS.map(|t| (t, level + 0.0002 * t)))
        .recovery_rate(0.40)
        .day_count(DayCount::Act365F)
        .build()
        .unwrap()
}

/// A price index that grows by 2% a year from `level`.
fn cpi_curve(as_of: Date, level: f64) -> InflationCurve {
    let mut knots = vec![(0.0, level)];
    knots.extend(TENORS.map(|t| (t, level * (0.02 * t).exp())));
    InflationCurve::builder("USD-CPI")
        .series(InflationSeries::new(
            "US-CPI-U",
            "fixture=100",
            false,
            Currency::USD,
            "first",
        ))
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots(knots)
        .build()
        .unwrap()
}

/// The bond markets with credit, inflation, FX and spot data that the bond does not use.
fn rich_markets(shift_bp: f64) -> BondMarkets {
    let lean = BondMarkets::new(shift_bp);
    let hazard_t0 = hazard_curve(lean.as_of_t0, 0.0055);
    let hazard_t1 = hazard_curve(lean.as_of_t1, 0.0060);
    let cpi_t0 = cpi_curve(lean.as_of_t0, 100.0);
    let cpi_t1 = cpi_curve(lean.as_of_t1, 100.2);
    let fx_t0 = eur_usd(1.10);
    let fx_t1 = eur_usd(1.12);

    BondMarkets {
        market_t0: lean
            .market_t0
            .insert(hazard_t0)
            .expect("insert market curve")
            .insert(cpi_t0)
            .expect("insert market curve")
            .insert_fx(fx_t0)
            .insert_price(
                "AAPL-SPOT",
                MarketScalar::price(Money::new(180.0, Currency::USD).expect("valid money fixture")),
            ),
        market_t1: lean
            .market_t1
            .insert(hazard_t1)
            .expect("insert market curve")
            .insert(cpi_t1)
            .expect("insert market curve")
            .insert_fx(fx_t1)
            .insert_price(
                "AAPL-SPOT",
                MarketScalar::price(Money::new(185.0, Currency::USD).expect("valid money fixture")),
            ),
        as_of_t0: lean.as_of_t0,
        as_of_t1: lean.as_of_t1,
        config: lean.config,
    }
}

fn eur_usd(rate: f64) -> FxMatrix {
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, rate)])
        .unwrap();
    FxMatrix::new(Arc::new(provider), None)
}

/// A EUR discount curve and EUR/USD rates.
fn eur_fx_markets(shift_bp: f64) -> BondMarkets {
    let as_of_t0 = calendar_date(2025, 1, 15);
    let as_of_t1 = calendar_date(2025, 1, 16);
    let fx_t0 = eur_usd(1.10);
    let fx_t1 = eur_usd(1.12);
    BondMarkets {
        market_t0: MarketContext::new()
            .insert(build_flat_curve(EUR_OIS, as_of_t0, BASE_RATE))
            .expect("insert market curve")
            .insert_fx(fx_t0),
        market_t1: MarketContext::new()
            .insert(build_flat_curve(
                EUR_OIS,
                as_of_t1,
                BASE_RATE + shift_bp / 10_000.0,
            ))
            .expect("insert market curve")
            .insert_fx(fx_t1),
        as_of_t0,
        as_of_t1,
        config: FinstackConfig::default(),
    }
}

fn sample_equity() -> Arc<dyn Instrument> {
    Arc::new(Equity::new("AAPL", "AAPL", Currency::USD, 100.0, "USD-OIS").with_spot_id("AAPL-SPOT"))
}

fn equity_markets() -> BondMarkets {
    let as_of_t0 = calendar_date(2025, 1, 15);
    let as_of_t1 = calendar_date(2025, 1, 16);
    let disc_t0 = build_flat_curve(USD_OIS, as_of_t0, BASE_RATE);
    let disc_t1 = build_flat_curve(USD_OIS, as_of_t1, BASE_RATE);
    BondMarkets {
        market_t0: MarketContext::new()
            .insert(disc_t0)
            .expect("insert market curve")
            .insert_price(
                "AAPL-SPOT",
                MarketScalar::price(Money::new(180.0, Currency::USD).expect("valid money fixture")),
            ),
        market_t1: MarketContext::new()
            .insert(disc_t1)
            .expect("insert market curve")
            .insert_price(
                "AAPL-SPOT",
                MarketScalar::price(Money::new(185.0, Currency::USD).expect("valid money fixture")),
            ),
        as_of_t0,
        as_of_t1,
        config: FinstackConfig::default(),
    }
}

fn parallel_spec_envelope(shift_bp: f64) -> AttributionEnvelope {
    let markets = BondMarkets::new(shift_bp);
    let bond = sample_bond("BENCH-BOND-SPEC", 5);
    let market_t0 =
        MarketContextState::try_from(&markets.market_t0).expect("coherent market snapshot");
    let market_t1 =
        MarketContextState::try_from(&markets.market_t1).expect("coherent market snapshot");
    AttributionEnvelope::new(AttributionSpec {
        instrument: InstrumentJson::Bond(bond),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0,
            market_t1,
            options: finstack_quant_attribution::AttributionOptions::new(
                markets.as_of_t0,
                markets.as_of_t1,
                AttributionMethod::Parallel,
            ),
        },
    })
}

fn bench_attribution_parallel_1_bond(c: &mut Criterion) {
    let fx = BondMarkets::new(5.0);
    let bond: Arc<dyn Instrument> = Arc::new(sample_bond("BENCH-BOND-1", 5));

    c.bench_function("parallel_1_bond", |b| {
        b.iter(|| {
            let attr = attribute_pnl(
                &AttributionMethod::Parallel,
                &AttributionRequest {
                    execution_policy: ExecutionPolicy::Parallel,
                    ..AttributionRequest::new(
                        &bond,
                        black_box(&fx.market_t0),
                        black_box(&fx.market_t1),
                        black_box(fx.as_of_t0),
                        black_box(fx.as_of_t1),
                        &fx.config,
                    )
                },
            )
            .unwrap();
            black_box(attr);
        });
    });
}

fn bench_attribution_waterfall_1_bond(c: &mut Criterion) {
    let fx = BondMarkets::new(5.0);
    let bond: Arc<dyn Instrument> = Arc::new(sample_bond("BENCH-BOND-1", 5));
    let factor_order = default_waterfall_order();

    c.bench_function("waterfall_1_bond", |b| {
        b.iter(|| {
            let attr = attribute_pnl(
                &AttributionMethod::Waterfall(factor_order.clone()),
                &AttributionRequest {
                    strict_validation: false,
                    model_params_t0: None,
                    ..AttributionRequest::new(
                        &bond,
                        black_box(&fx.market_t0),
                        black_box(&fx.market_t1),
                        black_box(fx.as_of_t0),
                        black_box(fx.as_of_t1),
                        &fx.config,
                    )
                },
            )
            .unwrap();
            black_box(attr);
        });
    });
}

fn bench_attribution_parallel_5_bonds(c: &mut Criterion) {
    let fx = BondMarkets::new(5.0);
    let bonds: Vec<Arc<dyn Instrument>> = (0..5)
        .map(|i| {
            let id = format!("BENCH-BOND-{i}");
            Arc::new(sample_bond(id.as_str(), 3 + i * 2)) as Arc<dyn Instrument>
        })
        .collect();

    c.bench_function("parallel_5_bonds", |b| {
        b.iter(|| {
            for bond in &bonds {
                let attr = attribute_pnl(
                    &AttributionMethod::Parallel,
                    &AttributionRequest {
                        execution_policy: ExecutionPolicy::Parallel,
                        ..AttributionRequest::new(
                            bond,
                            black_box(&fx.market_t0),
                            black_box(&fx.market_t1),
                            black_box(fx.as_of_t0),
                            black_box(fx.as_of_t1),
                            &fx.config,
                        )
                    },
                )
                .unwrap();
                black_box(attr);
            }
        });
    });
}

fn bench_hot_paths(c: &mut Criterion) {
    let mut group = c.benchmark_group("attribution_hot_paths");
    group.sample_size(20);

    let lean = BondMarkets::new(5.0);
    let fat = rich_markets(5.0);
    let fx_mkts = eur_fx_markets(5.0);
    let eq_mkts = equity_markets();
    let bond: Arc<dyn Instrument> = Arc::new(sample_bond("BENCH-BOND-1", 5));
    let eur_bond: Arc<dyn Instrument> = Arc::new(sample_eur_bond("BENCH-EUR-BOND", 5));
    let equity = sample_equity();
    let waterfall_order = default_waterfall_order();
    let taylor_cfg = TaylorAttributionConfig::default();
    let taylor_gamma = TaylorAttributionConfig {
        include_gamma: true,
        ..TaylorAttributionConfig::default()
    };
    let metrics = vec![MetricId::Dv01, MetricId::Theta, MetricId::Convexity];
    let opts = PricingOptions::default();
    let val_t0 = bond
        .price_with_metrics(&lean.market_t0, lean.as_of_t0, &metrics, opts.clone())
        .unwrap();
    let val_t1 = bond
        .price_with_metrics(&lean.market_t1, lean.as_of_t1, &metrics, opts)
        .unwrap();
    let rc_1k = return_contribution_spec(1_000, false);
    let rc_brinson_1k = return_contribution_spec(1_000, true);
    let rc_json = serde_json::to_string(&rc_1k).unwrap();
    let spec_envelope = parallel_spec_envelope(5.0);

    let template = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &eur_bond,
                &fx_mkts.market_t0,
                &fx_mkts.market_t1,
                fx_mkts.as_of_t0,
                fx_mkts.as_of_t1,
                &fx_mkts.config,
            )
        },
    )
    .unwrap();
    let val_t0_eur = eur_bond
        .value(&fx_mkts.market_t0, fx_mkts.as_of_t0)
        .unwrap();
    let long_src = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &bond,
                &lean.market_t0,
                &lean.market_t1,
                lean.as_of_t0,
                lean.as_of_t1,
                &lean.config,
            )
        },
    )
    .unwrap();

    group.bench_function("simple_bridge_1_bond", |b| {
        b.iter(|| {
            let pnl = pnl_bridge(
                &bond,
                black_box(&lean.market_t0),
                black_box(&lean.market_t1),
                black_box(lean.as_of_t0),
                black_box(lean.as_of_t1),
                Currency::USD,
            )
            .unwrap();
            black_box(pnl);
        });
    });

    group.bench_function("metrics_based_precomputed_1_bond", |b| {
        b.iter(|| {
            let attr = attribute_pnl_metrics_based(
                &bond,
                black_box(&lean.market_t0),
                black_box(&lean.market_t1),
                black_box(&val_t0),
                black_box(&val_t1),
                black_box(lean.as_of_t0),
                black_box(lean.as_of_t1),
            )
            .unwrap();
            black_box(attr);
        });
    });

    group.bench_function("taylor_1_bond", |b| {
        b.iter(|| {
            let attr = attribute_pnl(
                &AttributionMethod::Taylor(taylor_cfg.clone()),
                &AttributionRequest {
                    execution_policy: ExecutionPolicy::Serial,
                    ..AttributionRequest::new(
                        &bond,
                        black_box(&lean.market_t0),
                        black_box(&lean.market_t1),
                        black_box(lean.as_of_t0),
                        black_box(lean.as_of_t1),
                        &FinstackConfig::default(),
                    )
                },
            )
            .unwrap();
            black_box(attr);
        });
    });

    group.bench_function("taylor_gamma_1_bond", |b| {
        b.iter(|| {
            let attr = attribute_pnl(
                &AttributionMethod::Taylor(taylor_gamma.clone()),
                &AttributionRequest {
                    execution_policy: ExecutionPolicy::Serial,
                    ..AttributionRequest::new(
                        &bond,
                        black_box(&lean.market_t0),
                        black_box(&lean.market_t1),
                        black_box(lean.as_of_t0),
                        black_box(lean.as_of_t1),
                        &FinstackConfig::default(),
                    )
                },
            )
            .unwrap();
            black_box(attr);
        });
    });

    group.bench_function("parallel_serial_1_bond", |b| {
        b.iter(|| {
            let attr = attribute_pnl(
                &AttributionMethod::Parallel,
                &AttributionRequest {
                    execution_policy: ExecutionPolicy::Serial,
                    ..AttributionRequest::new(
                        &bond,
                        black_box(&lean.market_t0),
                        black_box(&lean.market_t1),
                        black_box(lean.as_of_t0),
                        black_box(lean.as_of_t1),
                        &lean.config,
                    )
                },
            )
            .unwrap();
            black_box(attr);
        });
    });

    group.bench_function("parallel_fat_market_1_bond", |b| {
        b.iter(|| {
            let attr = attribute_pnl(
                &AttributionMethod::Parallel,
                &AttributionRequest {
                    execution_policy: ExecutionPolicy::Serial,
                    ..AttributionRequest::new(
                        &bond,
                        black_box(&fat.market_t0),
                        black_box(&fat.market_t1),
                        black_box(fat.as_of_t0),
                        black_box(fat.as_of_t1),
                        &fat.config,
                    )
                },
            )
            .unwrap();
            black_box(attr);
        });
    });

    group.bench_function("waterfall_fat_market_1_bond", |b| {
        b.iter(|| {
            let attr = attribute_pnl(
                &AttributionMethod::Waterfall(waterfall_order.clone()),
                &AttributionRequest {
                    strict_validation: false,
                    model_params_t0: None,
                    ..AttributionRequest::new(
                        &bond,
                        black_box(&fat.market_t0),
                        black_box(&fat.market_t1),
                        black_box(fat.as_of_t0),
                        black_box(fat.as_of_t1),
                        &fat.config,
                    )
                },
            )
            .unwrap();
            black_box(attr);
        });
    });

    group.bench_function("equity_parallel_1", |b| {
        b.iter(|| {
            let attr = attribute_pnl(
                &AttributionMethod::Parallel,
                &AttributionRequest {
                    execution_policy: ExecutionPolicy::Serial,
                    ..AttributionRequest::new(
                        &equity,
                        black_box(&eq_mkts.market_t0),
                        black_box(&eq_mkts.market_t1),
                        black_box(eq_mkts.as_of_t0),
                        black_box(eq_mkts.as_of_t1),
                        &eq_mkts.config,
                    )
                },
            )
            .unwrap();
            black_box(attr);
        });
    });

    group.bench_function("fx_translate_1_bond", |b| {
        b.iter(|| {
            let mut attr = template.clone();
            translate_to_target_currency(
                &mut attr,
                val_t0_eur,
                Currency::USD,
                black_box(&fx_mkts.market_t0),
                black_box(&fx_mkts.market_t1),
                black_box(fx_mkts.as_of_t0),
                black_box(fx_mkts.as_of_t1),
            )
            .unwrap();
            black_box(attr);
        });
    });

    group.bench_function("long_rows_1_bond", |b| {
        b.iter(|| {
            let table = black_box(&long_src).to_long_table().unwrap();
            black_box(table);
        });
    });

    group.bench_function("snapshot_extract_restore_rates", |b| {
        b.iter(|| {
            let snap =
                MarketSnapshot::extract(black_box(&lean.market_t0), MarketRestoreFlags::RATES);
            let restored = MarketSnapshot::restore_market(
                black_box(&lean.market_t1),
                &snap,
                MarketRestoreFlags::RATES,
            )
            .unwrap();
            black_box(restored);
        });
    });

    group.bench_function("snapshot_extract_restore_all_fat", |b| {
        b.iter(|| {
            let snap =
                MarketSnapshot::extract(black_box(&fat.market_t0), MarketRestoreFlags::all());
            let restored = MarketSnapshot::restore_market(
                black_box(&fat.market_t1),
                &snap,
                MarketRestoreFlags::all(),
            )
            .unwrap();
            black_box(restored);
        });
    });

    group.bench_function("return_contribution_1k", |b| {
        b.iter(|| {
            let result = attribute_return_contribution(black_box(&rc_1k)).unwrap();
            black_box(result);
        });
    });

    group.bench_function("return_contribution_brinson_1k", |b| {
        b.iter(|| {
            let result = attribute_return_contribution(black_box(&rc_brinson_1k)).unwrap();
            black_box(result);
        });
    });

    group.bench_function("return_contribution_json_1k", |b| {
        b.iter(|| {
            let spec: ReturnContributionSpec = serde_json::from_str(black_box(&rc_json)).unwrap();
            let result = attribute_return_contribution(&spec).unwrap();
            let json = serde_json::to_string(&result).unwrap();
            black_box(json);
        });
    });

    group.bench_function("spec_execute_1_bond", |b| {
        b.iter(|| {
            let result =
                finstack_quant_attribution::attribute_pnl_envelope(&spec_envelope).unwrap();
            black_box(result);
        });
    });

    group.finish();
}

criterion_group!(
    attribution_parallel_1_bond,
    bench_attribution_parallel_1_bond
);
criterion_group!(
    attribution_waterfall_1_bond,
    bench_attribution_waterfall_1_bond
);
criterion_group!(
    attribution_parallel_5_bonds,
    bench_attribution_parallel_5_bonds
);
criterion_group!(attribution_hot_paths, bench_hot_paths);
criterion_main!(
    attribution_parallel_1_bond,
    attribution_waterfall_1_bond,
    attribution_parallel_5_bonds,
    attribution_hot_paths
);
