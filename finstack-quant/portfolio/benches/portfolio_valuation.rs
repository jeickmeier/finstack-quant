//! Portfolio valuation benchmarks.
//!
//! Measures performance of portfolio operations for large institutional portfolios:
//! - Mixed-instrument portfolio valuation
//! - Scaling with portfolio size
//! - Multi-currency aggregation
//! - Entity-level aggregation
//! - Attribute grouping and filtering
//!
//! Simulates realistic institutional portfolios with:
//! - Multiple entities (funds, accounts)
//! - The instrument mix documented in `bench_common.rs`
//! - Cross-currency positions
//! - Various position sizes

#[path = "bench_common.rs"]
mod bench_common;

#[path = "support/metric_enrichment.rs"]
mod metric_enrichment;
#[path = "support/selective.rs"]
mod selective;
#[path = "support/trace.rs"]
mod trace;

#[path = "support/validity.rs"]
mod validity;

use bench_common::{base_date, create_institutional_portfolio, create_market_context, maturity_2y};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::dependencies::{DependencyIndex, MarketFactorKey};
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_portfolio::valuation::{
    PortfolioValuation, PortfolioValuationOptions, RequestedMetrics, revalue_affected,
    value_portfolio,
};
use finstack_quant_valuations::instruments::RatesCurveKind;
use finstack_quant_valuations::instruments::equity::spot::Equity;
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use finstack_quant_valuations::metrics::MetricId;
use rust_decimal_macros::dec;
use std::hint::black_box;
use std::sync::Arc;

fn xl_benchmarks_enabled() -> bool {
    std::env::var("FINSTACK_PORTFOLIO_BENCH_XL").is_ok_and(|value| value == "1")
}

/// Uniform-cost fixture used to isolate selective invalidation and scheduling.
///
/// The headline valuation and attribution groups remain mixed/credit-bearing.
/// This fixture intentionally assigns exact dependency bands so the benchmark
/// names correspond to measured 3%, 25%, 50%, and 100% dirty sets.
fn create_selective_benchmark_portfolio(
    num_positions: usize,
) -> finstack_quant_portfolio::Portfolio {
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
            .unwrap();
        builder = builder.position(
            Position::new(
                format!("SELECTIVE_POSITION_{index:05}"),
                "SELECTIVE_ENTITY",
                instrument_id,
                Arc::new(deposit),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        );
    }
    builder.build().unwrap()
}

const SELECTIVE_CURVES: [&str; 4] = [
    "SELECTIVE_SPARSE",
    "SELECTIVE_TO_25",
    "SELECTIVE_TO_50",
    "SELECTIVE_TO_100",
];

fn create_selective_benchmark_market() -> MarketContext {
    selective_market(create_market_context(), &[])
}

// Shift only the advertised inputs. Rebuilding the whole context would
// replace unrelated indices and force a conservative full revaluation.
fn selective_market(mut market: MarketContext, changed: &[MarketFactorKey]) -> MarketContext {
    if changed.contains(&MarketFactorKey::fx(Currency::EUR, Currency::USD)) {
        let fx = FxMatrix::new(Arc::new(SimpleFxProvider::new()), None);
        fx.set_quotes(&[(Currency::EUR, Currency::USD, 1.15)])
            .expect("shifted EUR/USD quote");
        market = market.insert_fx(fx);
    }
    for curve_id in SELECTIVE_CURVES {
        let shifted = changed.contains(&MarketFactorKey::curve(
            curve_id.into(),
            RatesCurveKind::Discount,
        ));
        if !shifted && market.get_discount(curve_id).is_ok() {
            continue;
        }
        let knots = if shifted {
            [(0.0, 1.0), (1.0, 0.95), (5.0, 0.79)]
        } else {
            [(0.0, 1.0), (1.0, 0.96), (5.0, 0.80)]
        };
        market = market
            .insert(
                DiscountCurve::builder(curve_id)
                    .base_date(base_date())
                    .knots(knots)
                    .interp(InterpStyle::Linear)
                    .day_count(DayCount::Act365F)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("selective discount curve"),
            )
            .expect("insert market curve");
    }
    market
}

// Portfolio Valuation Benchmarks

fn bench_portfolio_valuation(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_valuation");
    group.bench_with_input(
        BenchmarkId::from_parameter("250pos"),
        &250usize,
        |b, &count| {
            let market = create_market_context();
            let config = FinstackConfig::default();
            let options = PortfolioValuationOptions::default();
            let portfolio = create_institutional_portfolio(count);
            validity::bench(
                b,
                || {
                    value_portfolio(
                        black_box(&portfolio),
                        black_box(&market),
                        black_box(&config),
                        &options,
                    )
                    .expect("complete standard-risk portfolio valuation")
                },
                |result| validity::valuation(&portfolio, result, &[MetricId::Dv01]),
            );
        },
    );
    group.finish();
}

// Entity Aggregation Benchmarks

fn bench_entity_aggregation(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_entity_aggregation");
    group.bench_with_input(
        BenchmarkId::from_parameter("250pos"),
        &250usize,
        |b, &count| {
            let market = create_market_context();
            let config = FinstackConfig::default();
            let options = PortfolioValuationOptions::default();
            let portfolio = create_institutional_portfolio(count);
            validity::bench(
                b,
                || {
                    let valuation = value_portfolio(
                        black_box(&portfolio),
                        black_box(&market),
                        black_box(&config),
                        &options,
                    )
                    .expect("complete standard-risk entity valuation");
                    for i in 1..=5 {
                        black_box(
                            valuation
                                .get_entity_value(&format!("FUND_{i}"))
                                .expect("benchmark entity aggregate"),
                        );
                    }
                    valuation
                },
                |result| {
                    validity::valuation(&portfolio, result, &[MetricId::Dv01]);
                    assert_eq!(result.by_entity.len(), 5);
                },
            );
        },
    );
    group.finish();
}

// Multi-Currency Aggregation Benchmarks

fn bench_multicurrency_aggregation(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_multicurrency");
    group.bench_function("100pos_multicurrency", |b| {
        let market = create_market_context();
        let config = FinstackConfig::default();
        let options = PortfolioValuationOptions::default();
        let portfolio = create_institutional_portfolio(100);
        validity::bench(
            b,
            || {
                value_portfolio(
                    black_box(&portfolio),
                    black_box(&market),
                    black_box(&config),
                    &options,
                )
                .expect("complete multicurrency standard-risk valuation")
            },
            |result| {
                validity::valuation(&portfolio, result, &[MetricId::Dv01]);
                assert!(
                    result
                        .position_values
                        .values()
                        .any(|value| value.fx_rate.is_some())
                );
            },
        );
    });
    group.finish();
}

// Position Filtering Benchmarks

fn bench_position_filtering(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_filtering");
    group.bench_function("filter_by_entity", |b| {
        let portfolio = create_institutional_portfolio(250);
        let expected = portfolio
            .positions()
            .iter()
            .filter(|position| position.entity_id.as_str() == "FUND_1")
            .count();
        assert!(expected > 0);
        validity::bench(
            b,
            || {
                portfolio
                    .positions()
                    .iter()
                    .filter(|position| position.entity_id.as_str() == black_box("FUND_1"))
                    .collect::<Vec<_>>()
            },
            |matched| assert_eq!(matched.len(), expected),
        );
    });
    group.bench_function("position_count", |b| {
        let portfolio = create_institutional_portfolio(250);
        validity::bench(
            b,
            || black_box(&portfolio).positions().len(),
            |count| assert_eq!(*count, 250),
        );
    });
    group.finish();
}

// Scaling Benchmarks

fn bench_portfolio_scaling(c: &mut Criterion) {
    // The mixed book has a minimum number of derivative legs. Use one
    // distinct deposit per row for the small scheduling boundary.
    let mut simple = c.benchmark_group("portfolio_simple_pv");
    for count in [15, 16, 17] {
        simple.bench_function(format!("{count}pos"), |b| {
            let market = create_selective_benchmark_market();
            let book = create_selective_benchmark_portfolio(count);
            let config = FinstackConfig::default();
            let options = PortfolioValuationOptions {
                strict_risk: true,
                metrics: RequestedMetrics::Only(Vec::new()),
            };
            assert_eq!(book.positions().len(), count);
            validity::bench(
                b,
                || value_portfolio(&book, &market, &config, &options).expect("deposit portfolio"),
                |result| {
                    validity::valuation(&book, result, &[]);
                    check_selective_marks(result, 0, false);
                },
            );
        });
    }
    simple.finish();
    let mut group = c.benchmark_group("portfolio_pv_scaling");
    let mut position_counts = vec![63usize, 64, 65, 250, 3_000];
    if xl_benchmarks_enabled() {
        position_counts.push(25_000);
    }
    for num_positions in position_counts {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{num_positions}pos")),
            &num_positions,
            |b, &count| {
                let market = create_market_context();
                let config = FinstackConfig::default();
                let options = PortfolioValuationOptions {
                    strict_risk: true,
                    metrics: RequestedMetrics::Only(Vec::new()),
                };
                let portfolio = create_institutional_portfolio(count);
                validity::bench(
                    b,
                    || {
                        value_portfolio(
                            black_box(&portfolio),
                            black_box(&market),
                            black_box(&config),
                            &options,
                        )
                        .expect("successful canonical portfolio PV")
                    },
                    |result| validity::valuation(&portfolio, result, &[]),
                );
            },
        );
    }
    group.finish();
}

/// Isolate invalidation from pricing with unique spots, interleaved dividend
/// groups and a discount curve shared across the entire equity book.
fn bench_affected_positions(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_affected_positions_3000");
    let cases = [
        (
            "single_spot",
            vec![MarketFactorKey::spot("EQ_1500")],
            vec![1500],
        ),
        (
            "two_spots",
            vec![
                MarketFactorKey::spot("EQ_2900"),
                MarketFactorKey::spot("EQ_100"),
            ],
            vec![100, 2900],
        ),
        (
            "interleaved_25pct",
            vec![
                MarketFactorKey::spot("DIV_5"),
                MarketFactorKey::spot("DIV_1"),
            ],
            (0..3_000).filter(|i| i % 4 == 1).collect(),
        ),
        (
            "overlapping_100pct",
            vec![
                MarketFactorKey::spot("EQ_1500"),
                MarketFactorKey::curve("USD-OIS".into(), RatesCurveKind::Discount),
                MarketFactorKey::spot("DIV_1"),
            ],
            (0..3_000).collect(),
        ),
    ];
    for (label, changed, expected) in &cases {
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
            validity::bench(
                b,
                || {
                    index
                        .affected_positions(black_box(changed), black_box(&market))
                        .expect("equity dependency query")
                },
                |indices| assert_eq!(indices, expected),
            );
        });
    }
    group.finish();
}

// Each 100k ACT/360 deposit earns 4% for 730 days. D(2) is .92
// opening and .91 shifted. EUR/USD goes from 1.10 to 1.15 in the
// conversion-only case. USD totals independently tabulated by cohort.
// Allow half a cent on monetary amounts, 1e-7 on central DV01.
fn check_selective_marks(marks: &PortfolioValuation, dirty: usize, fx_refresh: bool) {
    if marks.position_values.len() == 3_000 {
        let expected = match (dirty, fx_refresh) {
            (0, false) => 313_306_000.,
            (90, false) => 313_208_700.,
            (750, false) => 312_495_166.666_666_7,
            (1500, false) => 311_684_333.333_333_3,
            (3000, false) => 309_900_500.,
            (0, true) => 320_765_666.666_666_7,
            _ => panic!("unknown repricing shape"),
        };
        assert!(
            (marks.total_base_currency.amount() - expected).abs() < 0.005,
            "{dirty} {:?}",
            marks.total_base_currency
        );
        assert!((marks.by_entity["SELECTIVE_ENTITY"].amount() - expected).abs() < 0.005);
    }
    for (index, row) in marks.position_values.values().enumerate() {
        let (native, dv01) = if index < dirty {
            (98_381.111_111_111, -19.676222353397)
        } else {
            (99_462.222_222_222, -19.892444577061)
        };
        assert!(
            (row.value_native.amount() - native).abs() < 0.005,
            "{index}: {:?}",
            row.value_native
        );
        if let Some(risk) = row
            .valuation_result
            .as_ref()
            .expect("deposit")
            .get_measures()
            .get(&MetricId::Dv01)
        {
            assert!((risk - dv01).abs() < 1e-7, "{index}: {risk}");
        }
        let usd = if index < marks.position_values.len() / 2 {
            native
        } else {
            assert_eq!(row.fx_rate, Some(if fx_refresh { 1.15 } else { 1.10 }));
            if fx_refresh {
                114_381.555_555_556
            } else if index < dirty {
                108_219.222_222_222
            } else {
                109_408.444_444_444
            }
        };
        assert!((row.value_base.amount() - usd).abs() < 0.005);
    }
}
// The dirty curve bands are consecutive from the start of the book. Only
// the EUR half should change base PV on a pure FX move, with no native reprices.
fn check_selective_valuation(
    prior: &PortfolioValuation,
    full: &PortfolioValuation,
    selective: &PortfolioValuation,
    expected_dirty: usize,
    fx_refresh: bool,
) {
    check_selective_marks(prior, 0, false);
    check_selective_marks(selective, expected_dirty, fx_refresh);
    assert_eq!(selective.total_base_currency, full.total_base_currency);
    assert_eq!(selective.by_entity, full.by_entity);
    for (index, (id, expected)) in full.position_values.iter().enumerate() {
        let old = &prior.position_values[id];
        let actual = &selective.position_values[id];
        let dirty = index < expected_dirty;
        let converted = fx_refresh && old.value_native.currency() == Currency::EUR;
        assert_eq!(old.value_native != expected.value_native, dirty, "{id}");
        assert_eq!(
            old.value_base != expected.value_base,
            dirty || converted,
            "{id}"
        );
        assert_eq!(old.fx_rate != expected.fx_rate, converted, "{id}");
        assert_eq!(actual.value_native, expected.value_native, "{id}");
        assert_eq!(actual.value_base, expected.value_base, "{id}");
        assert_eq!(actual.fx_rate, expected.fx_rate, "{id}");
        assert_eq!(actual.fx_triangulated, expected.fx_triangulated, "{id}");
        let actual_result = actual.valuation_result.as_ref().expect("selective result");
        let prior_result = old.valuation_result.as_ref().expect("prior result");
        assert_eq!(
            !Arc::ptr_eq(actual_result, prior_result),
            dirty,
            "unexpected native repricing for {id}"
        );
        let full_result = expected.valuation_result.as_ref().expect("full result");
        assert_eq!(
            actual_result.get_measures(),
            full_result.get_measures(),
            "{id}"
        );
    }
}

fn bench_selective_repricing_shapes(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_selective_repricing_3000");
    group.bench_function("full_control", |b| {
        let market = create_selective_benchmark_market();
        let portfolio = create_selective_benchmark_portfolio(3_000);
        let config = FinstackConfig::default();
        let options = PortfolioValuationOptions {
            strict_risk: true,
            metrics: RequestedMetrics::Only(Vec::new()),
        };
        validity::bench(
            b,
            || {
                value_portfolio(
                    black_box(&portfolio),
                    black_box(&market),
                    black_box(&config),
                    &options,
                )
                .expect("full selective control")
            },
            |result| {
                validity::valuation(&portfolio, result, &[]);
                check_selective_marks(result, 0, false);
            },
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
    for (label, changed, expected_dirty, menu) in [
        ("no_change", vec![], 0, pv),
        ("dirty_03pct", curves(1), 90, pv),
        ("dirty_25pct", curves(2), 750, pv),
        ("dirty_50pct", curves(3), 1_500, pv),
        ("dirty_100pct", curves(4), 3_000, pv),
        ("fx_conversion_refresh", vec![fx.clone()], 0, pv),
        ("dirty_03pct_dv01", curves(1), 90, dv01),
    ] {
        group.bench_function(label, |b| {
            let base = create_selective_benchmark_market();
            let market = selective_market(base.clone(), &changed);
            let portfolio = create_selective_benchmark_portfolio(3_000);
            let config = FinstackConfig::default();
            let options = PortfolioValuationOptions {
                strict_risk: true,
                metrics: RequestedMetrics::Only(menu.to_vec()),
            };
            let prior =
                value_portfolio(&portfolio, &base, &config, &options).expect("selective prior");
            validity::valuation(&portfolio, &prior, menu);
            let affected = portfolio
                .dependency_index()
                .affected_positions(&changed, &market)
                .expect("selective dependencies");
            assert!(affected.into_iter().eq(0..expected_dirty));
            validity::bench(
                b,
                || {
                    revalue_affected(
                        black_box(&portfolio),
                        black_box(&market),
                        black_box(&config),
                        &options,
                        black_box(&prior),
                        black_box(&changed),
                    )
                    .expect("selective shape valuation")
                },
                |result| {
                    validity::valuation(&portfolio, result, menu);
                    let full = value_portfolio(&portfolio, &market, &config, &options)
                        .expect("full reprice on the shifted market");
                    validity::valuation(&portfolio, &full, menu);
                    check_selective_valuation(
                        &prior,
                        &full,
                        result,
                        expected_dirty,
                        changed.contains(&fx),
                    );
                },
            );
        });
    }
    group.finish();
}

// Selective Repricing Benchmarks

/// Measure broad rate, equity-spot and hazard-curve invalidation on the mixed book.
fn bench_revalue_affected(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_revalue_affected");
    let scenarios = [
        (
            "broad_curve",
            vec![MarketFactorKey::curve(
                "USD-OIS".into(),
                RatesCurveKind::Discount,
            )],
        ),
        ("equity_spot", vec![MarketFactorKey::spot("AAPL")]),
        (
            "hazard_curve",
            vec![MarketFactorKey::curve(
                "CORP-HAZARD".into(),
                RatesCurveKind::Credit,
            )],
        ),
    ];
    for (label, changed) in &scenarios {
        group.bench_with_input(BenchmarkId::new("250pos", label), changed, |b, changed| {
            let market = create_market_context();
            let config = FinstackConfig::default();
            let options = PortfolioValuationOptions::default();
            let portfolio = create_institutional_portfolio(250);
            let prior = value_portfolio(&portfolio, &market, &config, &options)
                .expect("complete standard-risk prior");
            validity::valuation(&portfolio, &prior, &[MetricId::Dv01]);
            validity::bench(
                b,
                || {
                    revalue_affected(
                        black_box(&portfolio),
                        black_box(&market),
                        black_box(&config),
                        &options,
                        black_box(&prior),
                        black_box(changed),
                    )
                    .expect("complete standard-risk selective valuation")
                },
                |result| validity::valuation(&portfolio, result, &[MetricId::Dv01]),
            );
        });
    }
    group.finish();
}

/// Five funds hold differently sized lots of the same 50 instruments.
fn bench_shared_lots(c: &mut Criterion) {
    use finstack_quant_core::market_data::scalars::MarketScalar;

    let mut group = c.benchmark_group("portfolio_shared_lots_250");
    for (label, selective) in [("full", false), ("equity_spot", true)] {
        group.bench_function(label, |b| {
            let mut portfolio = create_institutional_portfolio(50);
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
            let market = create_market_context();
            let prior = value_portfolio(&portfolio, &market, &config, &options).expect("prior");
            // Independent rollup of the same ten AAPL lots. The five funds
            // hold a total of 4,500 shares at USD 150 opening and 155 closing.
            let mut stocks = portfolio.clone();
            stocks
                .set_positions(
                    portfolio
                        .positions()
                        .iter()
                        .filter(|lot| lot.instrument_id.starts_with("EQUITY_"))
                        .cloned()
                        .collect(),
                )
                .expect("equity lots");
            let opening =
                value_portfolio(&stocks, &market, &config, &options).expect("lot opening");
            assert_eq!(opening.total_base_currency.amount(), 675_000.);
            assert_eq!(
                prior.position_values["POS_6_1"].value_native.amount(),
                15_000.
            );
            assert_eq!(
                prior.position_values["POS_7_5"].value_native.amount(),
                150_000.
            );
            let market = market.insert_price(
                "AAPL",
                MarketScalar::price(Money::new(155.0, Currency::USD).expect("updated spot")),
            );
            let changed = [MarketFactorKey::spot("AAPL")];
            let closing = if selective {
                revalue_affected(&stocks, &market, &config, &options, &opening, &changed)
            } else {
                value_portfolio(&stocks, &market, &config, &options)
            }
            .expect("lot closing");
            assert_eq!(closing.total_base_currency.amount(), 697_500.);
            assert_eq!(closing.by_entity["FUND_5"].amount(), 232_500.);

            // Independent instruments make the full reference insensitive to lot sharing.
            let mut control = portfolio.clone();
            let mut positions = portfolio.positions().to_vec();
            for position in &mut positions {
                position.instrument = Arc::from(position.instrument.clone_box());
            }
            control.set_positions(positions).expect("independent lots");
            let expected = value_portfolio(&control, &market, &config, &options).expect("control");
            assert_ne!(prior.total_base_currency, expected.total_base_currency);
            validity::bench(
                b,
                || {
                    if selective {
                        revalue_affected(&portfolio, &market, &config, &options, &prior, &changed)
                    } else {
                        value_portfolio(&portfolio, &market, &config, &options)
                    }
                    .expect("shared-lot valuation")
                },
                |result| {
                    validity::valuation(&portfolio, result, &[MetricId::Dv01]);
                    assert_eq!(
                        result.position_values["POS_6_1"].value_native.amount(),
                        15_500.
                    );
                    assert_eq!(
                        result.position_values["POS_7_5"].value_native.amount(),
                        155_000.
                    );
                    assert_eq!(result.total_base_currency, expected.total_base_currency);
                    assert_eq!(result.by_entity, expected.by_entity);
                    let distinct_marks = result
                        .position_values
                        .values()
                        .map(|row| Arc::as_ptr(row.valuation_result.as_ref().expect("mark")))
                        .collect::<std::collections::HashSet<_>>();
                    assert_eq!(distinct_marks.len(), 50);
                    for (id, value) in &result.position_values {
                        let reference = &expected.position_values[id];
                        assert_eq!(value.value_native, reference.value_native);
                        assert_eq!(value.value_base, reference.value_base);
                        assert_eq!(value.metric_scale, reference.metric_scale);
                        assert_eq!(
                            value.valuation_result.as_ref().map(|r| r.get_measures()),
                            reference
                                .valuation_result
                                .as_ref()
                                .map(|r| r.get_measures()),
                        );
                    }
                },
            );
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
    trace::bench_trace,
    metric_enrichment::bench_metric_enrichment,
    selective::bench_selective_evidence,
);
criterion_main!(benches);
