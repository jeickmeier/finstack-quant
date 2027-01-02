//! Portfolio valuation benchmarks.
//!
//! - full valuation of mixed books and its scaling with book size
//! - entity and multi-currency aggregation, filtering
//! - dependency queries and selective repricing
//! - lots that share an instrument
//! - `valuation_trace`, which times each product class and risk menu by itself
//! - a risk batch that is withheld because one metric fails
//!
//! `bench_common.rs` documents the mixed book.

#[path = "bench_common.rs"]
mod bench_common;
#[path = "support/options.rs"]
mod options;

use bench_common::{BookTerms, base_date, create_market_context, create_portfolio, maturity_2y};
use criterion::{Bencher, BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::bumps::{BumpSpec, MarketDataTarget};
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, OvernightProjection};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_models::types::ExerciseStyle;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::dependencies::{DependencyIndex, MarketFactorKey};
use finstack_quant_portfolio::metrics::aggregate_metrics;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_portfolio::valuation::{
    PortfolioValuation, PortfolioValuationOptions, RequestedMetrics, revalue_affected,
    value_portfolio,
};
use finstack_quant_valuations::instruments::RatesCurveKind;
use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
use finstack_quant_valuations::instruments::equity::spot::Equity;
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;
use finstack_quant_valuations::metrics::MetricId;
use options::only;
use rust_decimal_macros::dec;
use std::hint::black_box;
use std::sync::Arc;
use time::macros::date;

fn xl_benchmarks_enabled() -> bool {
    std::env::var("FINSTACK_PORTFOLIO_BENCH_XL").is_ok_and(|value| value == "1")
}

/// Whether some position reports each metric. A strict valuation succeeds without a
/// metric that no instrument in the book supports.
fn reports(valuation: &PortfolioValuation, metrics: &[MetricId]) -> bool {
    metrics.iter().all(|metric| {
        valuation.position_values.values().any(|row| {
            row.valuation_result
                .as_ref()
                .is_some_and(|result| result.get_measures().contains_key(metric))
        })
    })
}

fn time_valuation(
    b: &mut Bencher<'_>,
    portfolio: &Portfolio,
    market: &MarketContext,
    config: &FinstackConfig,
    options: &PortfolioValuationOptions,
) {
    b.iter(|| {
        value_portfolio(
            black_box(portfolio),
            black_box(market),
            black_box(config),
            options,
        )
        .expect("portfolio valuation")
    });
}

/// Ten knots over ten years, on a zero curve rising from 4% to 5% plus `shift`.
fn curve_knots(shift: f64) -> [(f64, f64); 10] {
    [0.0, 0.25, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 7.0, 10.0]
        .map(|t: f64| (t, (-(0.05 + shift - 0.01 * (-t / 3.0).exp()) * t).exp()))
}

/// Book of equal deposits, so that a repricing time depends only on how many are repriced.
///
/// The curve bands make 3%, 25%, 50% and 100% of the positions depend on the first one,
/// two, three and four curves.
fn create_deposit_book(num_positions: usize) -> Portfolio {
    let sparse_end = num_positions * 3 / 100;
    let quarter_end = num_positions / 4;
    let half_end = num_positions / 2;
    let mut builder = Portfolio::builder("SELECTIVE_BENCHMARK")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("SELECTIVE_ENTITY"));

    for index in 0..num_positions {
        let (curve_id, currency) = if index < sparse_end {
            (SELECTIVE_CURVES[0], Currency::USD)
        } else if index < quarter_end {
            (SELECTIVE_CURVES[1], Currency::USD)
        } else if index < half_end {
            (SELECTIVE_CURVES[2], Currency::USD)
        } else {
            (SELECTIVE_CURVES[3], Currency::EUR)
        };
        let instrument_id = format!("SELECTIVE_DEPOSIT_{index:05}");
        let deposit = Deposit::builder()
            .id(instrument_id.clone().into())
            .notional(Money::new(100_000.0, currency).expect("valid money fixture"))
            .start_date(base_date())
            .maturity(maturity_2y())
            .day_count(DayCount::Act360)
            .discount_curve_id(curve_id.into())
            .fixed_rate_opt(Some(dec!(0.04)))
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("deposit");
        builder = builder.position(
            Position::new(
                format!("SELECTIVE_POSITION_{index:05}"),
                "SELECTIVE_ENTITY",
                instrument_id,
                Arc::new(deposit),
                1.0,
                PositionUnit::Units,
            )
            .expect("deposit position"),
        );
    }
    builder.build().expect("deposit book")
}

const SELECTIVE_CURVES: [&str; 4] = [
    "SELECTIVE_SPARSE",
    "SELECTIVE_TO_25",
    "SELECTIVE_TO_50",
    "SELECTIVE_TO_100",
];

fn create_deposit_market() -> MarketContext {
    SELECTIVE_CURVES
        .iter()
        .fold(create_market_context(), |market, curve_id| {
            market
                .insert(selective_curve(curve_id, 0.0))
                .expect("insert market curve")
        })
}

fn selective_curve(curve_id: &str, shift: f64) -> DiscountCurve {
    DiscountCurve::builder(curve_id)
        .base_date(base_date())
        .knots(curve_knots(shift))
        .interp(InterpStyle::Linear)
        .day_count(DayCount::Act365F)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("selective discount curve")
}

// Replace only the changed inputs. A rebuilt context would also replace unrelated
// market data and force a full revaluation.
fn shift_deposit_market(mut market: MarketContext, changed: &[MarketFactorKey]) -> MarketContext {
    if changed.contains(&MarketFactorKey::fx(Currency::EUR, Currency::USD)) {
        let fx = FxMatrix::new(Arc::new(SimpleFxProvider::new()), None);
        fx.set_quotes(&[(Currency::EUR, Currency::USD, 1.15)])
            .expect("shifted EUR/USD quote");
        market = market.insert_fx(fx);
    }
    for curve_id in SELECTIVE_CURVES {
        if changed.contains(&MarketFactorKey::curve(
            curve_id.into(),
            RatesCurveKind::Discount,
        )) {
            market = market
                .insert(selective_curve(curve_id, 0.005))
                .expect("insert market curve");
        }
    }
    market
}

// Portfolio Valuation Benchmarks

fn bench_portfolio_valuation(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_valuation");
    group.bench_function(BenchmarkId::from_parameter("250pos"), |b| {
        let market = create_market_context();
        let portfolio = create_portfolio(250, &BookTerms::default());
        time_valuation(
            b,
            &portfolio,
            &market,
            &FinstackConfig::default(),
            &PortfolioValuationOptions::default(),
        );
    });
    group.finish();
}

// Entity Aggregation Benchmarks

fn bench_entity_aggregation(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_entity_aggregation");
    group.bench_function(BenchmarkId::from_parameter("250pos"), |b| {
        let market = create_market_context();
        let config = FinstackConfig::default();
        let options = PortfolioValuationOptions::default();
        let portfolio = create_portfolio(250, &BookTerms::default());
        b.iter(|| {
            let valuation = value_portfolio(
                black_box(&portfolio),
                black_box(&market),
                black_box(&config),
                &options,
            )
            .expect("entity valuation");
            for i in 1..=5 {
                black_box(
                    valuation
                        .get_entity_value(&format!("FUND_{i}"))
                        .expect("entity aggregate"),
                );
            }
            valuation
        });
    });
    group.finish();
}

// Multi-Currency Aggregation Benchmarks

fn bench_multicurrency_aggregation(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_multicurrency");
    group.bench_function("100pos_multicurrency", |b| {
        let market = create_market_context();
        let portfolio = create_portfolio(100, &BookTerms::default());
        time_valuation(
            b,
            &portfolio,
            &market,
            &FinstackConfig::default(),
            &PortfolioValuationOptions::default(),
        );
    });
    group.finish();
}

// Position Filtering Benchmarks

fn bench_position_filtering(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_filtering");
    group.bench_function("filter_by_entity", |b| {
        let portfolio = create_portfolio(250, &BookTerms::default());
        b.iter(|| {
            portfolio
                .positions()
                .iter()
                .filter(|position| position.entity_id.as_str() == black_box("FUND_1"))
                .collect::<Vec<_>>()
        });
    });
    group.bench_function("position_count", |b| {
        let portfolio = create_portfolio(250, &BookTerms::default());
        b.iter(|| black_box(&portfolio).positions().len());
    });
    group.finish();
}

// Scaling Benchmarks

fn bench_portfolio_scaling(c: &mut Criterion) {
    // The mixed book has a minimum number of derivatives. The small sizes around the
    // scheduling boundary use one distinct deposit per position.
    let mut simple = c.benchmark_group("portfolio_simple_pv");
    for count in [15, 16, 17] {
        simple.bench_function(format!("{count}pos"), |b| {
            let market = create_deposit_market();
            let book = create_deposit_book(count);
            time_valuation(b, &book, &market, &FinstackConfig::default(), &only(&[]));
        });
    }
    simple.finish();
    let mut group = c.benchmark_group("portfolio_pv_scaling");
    let mut position_counts = vec![63usize, 64, 65, 250, 3_000];
    if xl_benchmarks_enabled() {
        position_counts.push(25_000);
    }
    for count in position_counts {
        group.bench_function(BenchmarkId::from_parameter(format!("{count}pos")), |b| {
            let market = create_market_context();
            let portfolio = create_portfolio(count, &BookTerms::default());
            time_valuation(
                b,
                &portfolio,
                &market,
                &FinstackConfig::default(),
                &only(&[]),
            );
        });
    }
    group.finish();
}

/// Dependency lookup without pricing. Every equity has its own spot, and the book shares
/// eight interleaved dividend yields and one discount curve.
fn bench_affected_positions(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_affected_positions_3000");
    let cases = [
        ("single_spot", vec![MarketFactorKey::spot("EQ_1500")]),
        (
            "two_spots",
            vec![
                MarketFactorKey::spot("EQ_2900"),
                MarketFactorKey::spot("EQ_100"),
            ],
        ),
        (
            "interleaved_25pct",
            vec![
                MarketFactorKey::spot("DIV_5"),
                MarketFactorKey::spot("DIV_1"),
            ],
        ),
        (
            "overlapping_100pct",
            vec![
                MarketFactorKey::spot("EQ_1500"),
                MarketFactorKey::curve("USD-OIS".into(), RatesCurveKind::Discount),
                MarketFactorKey::spot("DIV_1"),
            ],
        ),
    ];
    for (label, changed) in &cases {
        group.bench_function(*label, |b| {
            let positions: Vec<_> = (0..3_000)
                .map(|i| {
                    let id = format!("EQ_{i}");
                    let equity = Equity::new(id.clone(), id.clone(), Currency::USD, 1.0, "USD-OIS")
                        .with_spot_id(id.clone())
                        .with_div_yield_id(format!("DIV_{}", i % 8));
                    Position::new(
                        id.clone(),
                        "FUND",
                        id,
                        Arc::new(equity),
                        1.0,
                        PositionUnit::Units,
                    )
                    .expect("equity position")
                })
                .collect();
            let index = DependencyIndex::build(&positions);
            let market = MarketContext::new();
            let query = || {
                index
                    .affected_positions(black_box(changed), black_box(&market))
                    .expect("equity dependency query")
            };
            assert!(!query().is_empty());
            b.iter(query);
        });
    }
    group.finish();
}

fn bench_selective_repricing_shapes(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_selective_repricing_3000_10_knots");
    group.bench_function("full_control", |b| {
        let market = create_deposit_market();
        let portfolio = create_deposit_book(3_000);
        time_valuation(
            b,
            &portfolio,
            &market,
            &FinstackConfig::default(),
            &only(&[]),
        );
    });
    let curves = |count: usize| {
        SELECTIVE_CURVES[..count]
            .iter()
            .map(|&id| MarketFactorKey::curve(id.into(), RatesCurveKind::Discount))
            .collect::<Vec<_>>()
    };
    let pv: &[MetricId] = &[];
    let dv01: &[MetricId] = &[MetricId::Dv01];
    let fx = MarketFactorKey::fx(Currency::EUR, Currency::USD);
    for (label, changed, menu) in [
        ("no_change", vec![], pv),
        ("dirty_03pct", curves(1), pv),
        ("dirty_25pct", curves(2), pv),
        ("dirty_50pct", curves(3), pv),
        ("dirty_100pct", curves(4), pv),
        ("fx_conversion_refresh", vec![fx], pv),
        ("dirty_03pct_dv01", curves(1), dv01),
    ] {
        group.bench_function(label, |b| {
            let base = create_deposit_market();
            let market = shift_deposit_market(base.clone(), &changed);
            let portfolio = create_deposit_book(3_000);
            let config = FinstackConfig::default();
            let options = only(menu);
            let prior =
                value_portfolio(&portfolio, &base, &config, &options).expect("prior valuation");
            b.iter(|| {
                revalue_affected(
                    black_box(&portfolio),
                    black_box(&market),
                    black_box(&config),
                    &options,
                    black_box(&prior),
                    black_box(&changed),
                )
                .expect("selective valuation")
            });
        });
    }
    group.finish();
}

// Selective Repricing Benchmarks

/// Curve, equity-spot and hazard-curve invalidation on the mixed book.
fn bench_revalue_affected(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_revalue_affected");
    let scenarios = [
        (
            "broad_curve",
            MarketFactorKey::curve("USD-OIS".into(), RatesCurveKind::Discount),
        ),
        ("equity_spot", MarketFactorKey::spot("AAPL")),
        (
            "hazard_curve",
            MarketFactorKey::curve("CORP-HAZARD".into(), RatesCurveKind::Credit),
        ),
    ];
    for (label, changed) in scenarios {
        let changed = [changed];
        group.bench_function(BenchmarkId::new("250pos", label), |b| {
            let market = create_market_context();
            let config = FinstackConfig::default();
            let options = PortfolioValuationOptions::default();
            let portfolio = create_portfolio(250, &BookTerms::default());
            let prior =
                value_portfolio(&portfolio, &market, &config, &options).expect("prior valuation");
            b.iter(|| {
                revalue_affected(
                    black_box(&portfolio),
                    black_box(&market),
                    black_box(&config),
                    &options,
                    black_box(&prior),
                    black_box(&changed),
                )
                .expect("selective valuation")
            });
        });
    }
    group.finish();
}

/// Five funds hold differently sized lots of the same 50 instruments.
fn bench_shared_lots(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_shared_lots_250");
    for (label, selective) in [("full", false), ("equity_spot", true)] {
        group.bench_function(label, |b| {
            let mut portfolio = create_portfolio(50, &BookTerms::default());
            let mut lots = Vec::with_capacity(250);
            for fund in 1..=5 {
                for mut lot in portfolio.positions().iter().cloned() {
                    lot.position_id = format!("{}_{}", lot.position_id, fund).into();
                    lot.entity_id = format!("FUND_{fund}").into();
                    lot.quantity *= f64::from(fund);
                    lots.push(lot);
                }
            }
            portfolio.set_positions(lots).expect("shared lots");
            let config = FinstackConfig::default();
            let options = PortfolioValuationOptions::default();
            let opening = create_market_context();
            let market = opening.clone().insert_price(
                "AAPL",
                MarketScalar::price(Money::new(155.0, Currency::USD).expect("updated spot")),
            );
            if !selective {
                time_valuation(b, &portfolio, &market, &config, &options);
                return;
            }
            let prior =
                value_portfolio(&portfolio, &opening, &config, &options).expect("prior valuation");
            let changed = [MarketFactorKey::spot("AAPL")];
            b.iter(|| {
                revalue_affected(
                    black_box(&portfolio),
                    black_box(&market),
                    black_box(&config),
                    &options,
                    black_box(&prior),
                    black_box(&changed),
                )
                .expect("selective valuation")
            });
        });
    }
    group.finish();
}

// Valuation trace

fn subset(source: &Portfolio, positions: Vec<Position>) -> Portfolio {
    let mut portfolio = source.clone();
    portfolio.set_positions(positions).expect("valid book");
    portfolio
}

fn american_call(call: &Position) -> Position {
    let mut american = call.clone();
    let mut option = american
        .instrument
        .as_any()
        .downcast_ref::<EquityOption>()
        .expect("equity option fixture")
        .clone();
    option.exercise_style = ExerciseStyle::American;
    american.instrument = Arc::new(option);
    american
}

/// Book and risk menu of every traced workload.
fn trace_cases(book: &Portfolio) -> Vec<(String, Portfolio, Vec<MetricId>)> {
    let select = |prefix: &str, keep: bool| {
        let positions = book.positions().iter();
        let positions = positions.filter(|p| p.instrument_id.starts_with(prefix) == keep);
        subset(book, positions.cloned().collect())
    };
    let call = select("OPTION_", true).positions()[0].clone();
    let tranches = select("CDSTRANCHE_", true);
    let single_tranche = subset(book, vec![tranches.positions()[0].clone()]);
    let no_tranches = select("CDSTRANCHE_", false);
    // The same book with its tranches 125 positions apart.
    let mut spaced = no_tranches.positions().to_vec();
    for (i, tranche) in tranches.positions().iter().enumerate() {
        spaced.insert(i * 125, tranche.clone());
    }

    let mut cases = vec![];
    for (label, portfolio) in [
        ("full", book.clone()),
        ("separated", subset(book, spaced)),
        ("no_tranches", no_tranches),
        ("tranches", tranches),
        ("single_tranche", single_tranche.clone()),
    ] {
        cases.push((format!("{label}/pv"), portfolio.clone(), vec![]));
        cases.push((format!("{label}/standard"), portfolio, vec![MetricId::Dv01]));
    }
    cases.push((
        "single_tranche/parallel+bucketed".into(),
        single_tranche,
        vec![MetricId::Dv01, MetricId::BucketedDv01],
    ));
    for (label, option) in [("american", american_call(&call)), ("european", call)] {
        let portfolio = subset(book, vec![option]);
        for (name, menu) in [
            ("pv", vec![]),
            ("delta", vec![MetricId::Delta]),
            ("delta_theta", vec![MetricId::Delta, MetricId::Theta]),
            ("theta_delta", vec![MetricId::Theta, MetricId::Delta]),
        ] {
            cases.push((format!("{label}/{name}"), portfolio.clone(), menu));
        }
    }
    for prefix in [
        "DEPOSIT_",
        "BOND_",
        "IRS_",
        "EQUITY_",
        "OPTION_",
        "CDS_",
        "REPO_",
        "FXSPOT_",
        "SWAPTION_",
        "FXOPTION_",
        "CDSOPTION_",
        "VARSWAP_",
        "TIPS_",
        "INFLSWAP_",
        "CLO_",
        "CONV_",
    ] {
        let portfolio = select(prefix, true);
        let label = format!("{prefix}{}", portfolio.positions().len());
        cases.push((format!("{label}/pv"), portfolio.clone(), vec![]));
        cases.push((format!("{label}/standard"), portfolio, vec![MetricId::Dv01]));
    }
    cases.push((
        "irs12/legs".into(),
        select("IRS_", true),
        vec![
            MetricId::ParRate,
            MetricId::Annuity,
            MetricId::PvFixed,
            MetricId::PvFloat,
        ],
    ));
    cases.push((
        "swaption3/greeks".into(),
        select("SWAPTION_", true),
        vec![MetricId::Delta, MetricId::Gamma, MetricId::Vega],
    ));
    cases.push((
        "bond12/parallel+bucketed".into(),
        select("BOND_", true),
        vec![MetricId::Dv01, MetricId::BucketedDv01],
    ));
    cases
}

fn bench_trace(c: &mut Criterion) {
    let market = create_market_context();
    let config = FinstackConfig::default();
    let book = create_portfolio(250, &BookTerms::default());
    // The bucketed cases run on this shorter grid and on the default grid.
    let mut short_grid = config.clone();
    short_grid
        .extensions
        .insert(
            "valuations.sensitivities.v1",
            serde_json::json!({
                "dv01_buckets_years": [0.25, 0.5, 1., 2., 3., 4., 5., 6., 7., 8., 10.]
            }),
        )
        .expect("valid risk grid");

    let mut group = c.benchmark_group("valuation_trace");
    for (label, portfolio, menu) in trace_cases(&book) {
        let standard = menu == [MetricId::Dv01];
        let options = if standard {
            PortfolioValuationOptions::default()
        } else {
            only(&menu)
        };
        let mut run = |name: &str, config: &FinstackConfig| {
            group.bench_function(name, |b| {
                if !standard && !menu.is_empty() {
                    let valuation = value_portfolio(&portfolio, &market, config, &options)
                        .expect("portfolio valuation");
                    assert!(reports(&valuation, &menu), "{name}");
                }
                time_valuation(b, &portfolio, &market, config, &options);
            });
        };
        if menu.contains(&MetricId::BucketedDv01) {
            run(&label, &short_grid);
            run(&format!("{label}_default"), &config);
        } else {
            run(&label, &config);
        }
    }
    group.bench_function("full/aggregation_only", |b| {
        let valuation = value_portfolio(
            &book,
            &market,
            &config,
            &PortfolioValuationOptions::default(),
        )
        .expect("portfolio valuation");
        b.iter(|| aggregate_metrics(black_box(&valuation)).expect("aggregate"));
    });
    group.finish();
}

/// `withheld_no_history` also asks for historical VaR. The market has no history, so every
/// position keeps its value and its DV01 is withheld.
fn bench_metric_enrichment(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_metric_enrichment_10_knots");
    for (label, menu, degraded) in [
        ("complete_dv01", vec![MetricId::Dv01], 0),
        (
            "withheld_no_history",
            vec![MetricId::Dv01, MetricId::HVar],
            16,
        ),
    ] {
        group.bench_function(label, |b| {
            let book = create_deposit_book(16);
            let market = create_deposit_market();
            let config = FinstackConfig::default();
            let options = PortfolioValuationOptions {
                strict_risk: false,
                metrics: RequestedMetrics::Only(menu.clone()),
            };
            let valuation =
                value_portfolio(&book, &market, &config, &options).expect("portfolio valuation");
            assert_eq!(valuation.degraded_positions.len(), degraded);
            time_valuation(b, &book, &market, &config, &options);
        });
    }
    group.finish();
}

// Overnight swap whose projection curve is linked to a discount curve

const LINKED_AS_OF: Date = date!(2023 - 12 - 20);
const LINKED_SOURCE: &str = "USD-OIS";
const LINKED_COLLATERAL: &str = "USD-COLLATERAL";
const LINKED_PROJECTION: &str = "SOFR-PROJECTION";

fn linked_curve(id: &str, base_date: Date) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(base_date)
        .knots(curve_knots(0.0))
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("linked discount curve")
}

/// The source curve is five days old and conditioned to the valuation date.
fn linked_market() -> MarketContext {
    let market = MarketContext::new()
        .insert(linked_curve(LINKED_SOURCE, date!(2023 - 12 - 15)))
        .expect("source curve");
    let mut state = MarketContextState::try_from(&market).expect("market state");
    state.overnight_projections.insert(
        LINKED_SOURCE.into(),
        OvernightProjection {
            index_id: "USD-SOFR-OIS".into(),
            projection_curve_id: LINKED_PROJECTION.into(),
        },
    );
    MarketContext::try_from(state)
        .expect("linked market")
        .condition(LINKED_AS_OF)
        .expect("conditioned market")
        .insert(linked_curve(LINKED_COLLATERAL, LINKED_AS_OF))
        .expect("collateral curve")
}

/// The swap depends on the source curve through its projection. The deposit does not.
fn linked_book() -> Portfolio {
    let mut swap = InterestRateSwap::example().expect("swap");
    swap.fixed_leg.discount_curve_id = LINKED_COLLATERAL.into();
    swap.float_leg.discount_curve_id = LINKED_COLLATERAL.into();
    swap.float_leg.compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    swap.float_leg.index_id = "USD-SOFR-OIS".into();
    swap.float_leg.forward_curve_id = LINKED_PROJECTION.into();
    swap.float_leg.reset_lag_days = 0;
    swap.float_leg.fixing_calendar_id = Some("sofr".into());
    let deposit = Deposit::builder()
        .id("CASH".into())
        .notional(Money::from((100_000_i64, Currency::USD)))
        .start_date(LINKED_AS_OF)
        .maturity(date!(2024 - 03 - 20))
        .day_count(DayCount::Act360)
        .discount_curve_id(LINKED_COLLATERAL.into())
        .fixed_rate_opt(Some(dec!(0.04)))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("deposit");
    let swap_id = swap.id.to_string();
    Portfolio::builder("LINKED")
        .base_currency(Currency::USD)
        .as_of(LINKED_AS_OF)
        .entity(Entity::new("E"))
        .position(
            Position::new("P", "E", swap_id, Arc::new(swap), 1.0, PositionUnit::Units)
                .expect("swap position"),
        )
        .position(
            Position::new(
                "CASH",
                "E",
                "CASH",
                Arc::new(deposit),
                1.0,
                PositionUnit::Units,
            )
            .expect("deposit position"),
        )
        .build()
        .expect("linked book")
}

/// Selective repricing after a shock to the linked source curve, after a change of the
/// risk grid, and after no change.
fn bench_selective_evidence(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_selective_evidence_10_knots");
    let portfolio = linked_book();
    let opening = linked_market();
    let bumped = opening
        .bump([MarketDataTarget::DiscountCurve(LINKED_SOURCE.into())
            .into_bump(BumpSpec::parallel_bp(10.0))])
        .expect("source shock");
    let default = FinstackConfig::default();
    let mut two_buckets = FinstackConfig::default();
    two_buckets
        .extensions
        .insert(
            "valuations.sensitivities.v1",
            serde_json::json!({"dv01_buckets_years": [4.0, 6.0]}),
        )
        .expect("valid risk grid");
    let menu = [MetricId::Dv01, MetricId::BucketedDv01];
    let options = only(&menu);
    let prior =
        value_portfolio(&portfolio, &opening, &default, &options).expect("opening valuation");
    assert!(reports(&prior, &menu));
    let source = [MarketFactorKey::curve(
        LINKED_SOURCE.into(),
        RatesCurveKind::Discount,
    )];
    for (name, market, config, changed) in [
        ("linked_source", &bumped, &default, &source[..]),
        ("changed_grid", &opening, &two_buckets, &[]),
        ("unchanged", &opening, &default, &[]),
    ] {
        group.bench_function(name, |b| {
            b.iter(|| {
                revalue_affected(
                    black_box(&portfolio),
                    black_box(market),
                    black_box(config),
                    &options,
                    black_box(&prior),
                    black_box(changed),
                )
                .expect("selective valuation")
            });
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_portfolio_valuation,
    bench_entity_aggregation,
    bench_multicurrency_aggregation,
    bench_position_filtering,
    bench_portfolio_scaling,
    bench_affected_positions,
    bench_selective_repricing_shapes,
    bench_revalue_affected,
    bench_shared_lots,
    bench_trace,
    bench_metric_enrichment,
    bench_selective_evidence,
);
criterion_main!(benches);
