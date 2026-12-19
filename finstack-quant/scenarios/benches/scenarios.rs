//! Scenarios benchmarks.
//!
//! Measures performance of critical scenario operations:
//! - Scenario composition and priority-based merging
//! - Market data shocks (FX, equity, curves, vol surfaces, base correlation)
//! - Statement forecast adjustments
//! - Complex multi-operation scenarios
//! - Serde serialization/deserialization
//! - Time roll-forward operations

#[path = "support/fixtures.rs"]
mod fixtures;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, DayCountContextState, VolatilityClock};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::BaseCorrelationCurve;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::FxMatrix;
use finstack_quant_core::money::fx::SimpleFxProvider;
use finstack_quant_scenarios::{
    CurveKind, OperationSpec, RateBindingSpec, ScenarioEngine, ScenarioSpec, TenorMatchMode,
    compose_scenarios,
};
use finstack_quant_statements::types::AmountOrScalar;
use finstack_quant_statements::types::FinancialModelSpec;
use fixtures::{apply, check_discount, check_quotes, financial_model};
use std::hint::black_box;
use std::sync::Arc;
use time::macros::date;

/// Create a base market context with discount curves, FX, and equity prices
fn create_base_market() -> MarketContext {
    let base = date!(2025 - 01 - 01);

    // USD ACT/365F tenors for exact node shocks, including the 2028 leap day.
    let usd_curve = DiscountCurve::builder("USD_SOFR")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.2465753424657534, 0.99),
            (0.4958904109589041, 0.98),
            (1.0, 0.96),
            (2.0, 0.92),
            (5.002739726027397, 0.82),
            (10.0, 0.65),
            (30.0, 0.35),
        ])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // EUR discount curve
    let eur_curve = DiscountCurve::builder("EUR_ESTR")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.25, 0.985),
            (0.5, 0.97),
            (1.0, 0.95),
            (2.0, 0.91),
            (5.0, 0.81),
            (10.0, 0.64),
            (30.0, 0.34),
        ])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // FX matrix
    let fx_provider = Arc::new({
        let p = SimpleFxProvider::new();
        p.set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
            .expect("valid rate");
        p.set_quotes(&[(Currency::GBP, Currency::USD, 1.25)])
            .expect("valid rate");
        p.set_quotes(&[(Currency::JPY, Currency::USD, 0.0067)])
            .expect("valid rate");
        p
    });
    let fx_matrix = FxMatrix::new(fx_provider, None);

    let vol_clock =
        VolatilityClock::new(base, DayCount::Act365F, DayCountContextState::default()).unwrap();
    let vol_expiries = [0.2465753424657534, 0.4958904109589041, 1.0];

    // Vol surface
    let vol_surface = VolSurface::builder("SPX_VOL")
        .expiries(&vol_expiries)
        .secondary_values(&[90.0, 100.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiry_clock(vol_clock.clone())
        .row(&[0.25, 0.20, 0.22])
        .row(&[0.24, 0.19, 0.21])
        .row(&[0.23, 0.18, 0.20])
        .build()
        .unwrap();

    // Base correlation curve
    let base_corr = BaseCorrelationCurve::builder("CDX_IG")
        .knots(vec![(3.0, 0.30), (7.0, 0.50), (10.0, 0.60)])
        .build()
        .unwrap();

    // Hazard curves (credit)
    let hazard_ig = fixtures::calibrate_hazard(
        base,
        &usd_curve,
        "CDX_IG_HAZARD",
        0.40,
        &[("1Y", 60.0), ("3Y", 90.0), ("5Y", 120.0), ("10Y", 150.0)],
    );

    let hazard_hy = fixtures::calibrate_hazard(
        base,
        &usd_curve,
        "CDX_HY_HAZARD",
        0.30,
        &[("1Y", 350.0), ("3Y", 420.0), ("5Y", 490.0), ("10Y", 560.0)],
    );

    // Credit vol surface
    let credit_vol = VolSurface::builder("CDX_IG_VOL")
        .expiries(&vol_expiries)
        .secondary_values(&[90.0, 100.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiry_clock(vol_clock)
        .row(&[0.35, 0.30, 0.32])
        .row(&[0.34, 0.29, 0.31])
        .row(&[0.33, 0.28, 0.30])
        .build()
        .unwrap();

    MarketContext::new()
        .insert(usd_curve)
        .expect("insert market curve")
        .insert(eur_curve)
        .expect("insert market curve")
        .insert_fx(fx_matrix)
        .insert_surface(vol_surface)
        .insert_surface(credit_vol)
        .insert(base_corr)
        .expect("insert market curve")
        .insert(hazard_ig)
        .expect("insert market curve")
        .insert(hazard_hy)
        .expect("insert market curve")
        .insert_price(
            "SPY",
            MarketScalar::price(Money::new(450.0, Currency::USD).expect("valid money fixture")),
        )
        .insert_price(
            "QQQ",
            MarketScalar::price(Money::new(380.0, Currency::USD).expect("valid money fixture")),
        )
        .insert_price(
            "EWU",
            MarketScalar::price(Money::new(32.0, Currency::USD).expect("valid money fixture")),
        )
}

fn empty_model() -> FinancialModelSpec {
    FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    )
}

// All level checks are absolute post-shock quotes. Use sub-cent precision
// for nominal statements and roundoff precision for rates and market quotes.
fn check_scalar(result: &fixtures::Applied, id: &str, expected: f64, tolerance: f64) {
    let node = result
        .model
        .as_ref()
        .expect("statement model")
        .get_node(id)
        .expect("node");
    let values = node.values.as_ref().expect("period values");
    assert_eq!(values.len(), 8);
    let AmountOrScalar::Scalar(actual) = values.values().next().expect("first forecast") else {
        panic!("expected scalar {id}");
    };
    assert!(
        (actual - expected).abs() < tolerance,
        "{id} {actual} vs {expected}"
    );
}

fn check_fx(market: &MarketContext, expected: f64) {
    use finstack_quant_core::money::fx::{FxConversionPolicy, FxQuery};
    let query = FxQuery::new(
        Currency::EUR,
        Currency::USD,
        fixtures::AS_OF,
        FxConversionPolicy::CashflowDate,
    );
    let actual = market.fx().expect("FX").rate(query).expect("EUR/USD").rate;
    assert!(
        (actual - expected).abs() < 1e-12,
        "EUR/USD {actual} vs {expected}"
    );
}

fn check_price(market: &MarketContext, id: &str, expected: f64) {
    let price = market
        .get_price(id)
        .expect("quote")
        .get_price()
        .expect("money");
    assert_eq!(price.currency(), Currency::USD);
    assert!(
        (price.amount() - expected).abs() < 1e-10,
        "{id} {price:?} vs {expected}"
    );
}

fn check_levels(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (value, target) in actual.iter().zip(expected) {
        assert!((value - target).abs() < 1e-12, "{value} vs {target}");
    }
}

fn bench_scenario_composition(c: &mut Criterion) {
    let mut group = c.benchmark_group("scenario_composition");

    {
        let scenario_count = 10;
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}_scenarios", scenario_count)),
            &scenario_count,
            |b, &count| {
                // Pre-create scenarios outside `b.iter` so the benchmark
                // measures composition only (not scenario allocation).
                let scenarios = fixtures::compose_specs(count);
                assert_eq!(
                    compose_scenarios(scenarios.clone())
                        .unwrap()
                        .operations
                        .len(),
                    20
                );
                b.iter(|| {
                    black_box(
                        compose_scenarios(black_box(scenarios.clone()))
                            .expect("compose should succeed"),
                    )
                });
            },
        );
    }

    group.finish();
}

fn bench_curve_parallel_shock(c: &mut Criterion) {
    let mut group = c.benchmark_group("curve_parallel_shock");

    let scenario = ScenarioSpec {
        id: "curve_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD_SOFR".into(),
            discount_curve_id: None,
            bp: 50.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let base_market = create_base_market();
    let model = empty_model();
    let run = || {
        apply(
            &engine,
            black_box(&scenario),
            base_market.clone(),
            Some(model.clone()),
            None,
        )
    };
    let result = run();
    result.check_report(1, 1, 1);
    check_discount(&result.market, "USD_SOFR", 1.0, 0.955211980024975);
    group.bench_function("single_curve", |b| b.iter(&run));

    group.finish();
}

fn bench_curve_node_shock(c: &mut Criterion) {
    let mut group = c.benchmark_group("curve_node_shock");

    for num_nodes in [5] {
        let nodes = vec![
            ("3M".into(), 5.),
            ("6M".into(), 10.),
            ("1Y".into(), 15.),
            ("2Y".into(), 20.),
            ("5Y".into(), 25.),
        ];

        let scenario = ScenarioSpec {
            id: "node_shock".into(),
            name: None,
            description: None,
            operations: vec![OperationSpec::CurveNodeBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD_SOFR".into(),
                discount_curve_id: None,
                nodes,
                match_mode: TenorMatchMode::Exact,
            }],
            priority: 0,
            resolution_mode: Default::default(),
        };

        let engine = ScenarioEngine::default();
        let base_market = create_base_market();
        let model = empty_model();
        let run = || {
            apply(
                &engine,
                black_box(&scenario),
                base_market.clone(),
                Some(model.clone()),
                None,
            )
        };
        let result = run();
        result.check_report(1, 1, 5);
        for (t, df) in [
            (0.2465753424657534, 0.989877952729096),
            (0.4958904109589041, 0.9795141478719223),
            (1., 0.9585610794602024),
            (2., 0.9163273501964722),
            (5.002739726027397, 0.8098082497541398),
        ] {
            check_discount(&result.market, "USD_SOFR", t, df);
        }
        group.bench_function(
            BenchmarkId::from_parameter(format!("{}_nodes", num_nodes)),
            |b| b.iter(&run),
        );
    }

    group.finish();
}

fn bench_fx_shock(c: &mut Criterion) {
    let mut group = c.benchmark_group("fx_shock");

    let scenario = ScenarioSpec {
        id: "fx_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::MarketFxPct {
            base: Currency::EUR,
            quote: Currency::USD,
            pct: 5.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let base_market = create_base_market();
    let model = empty_model();
    let run = || {
        apply(
            &engine,
            black_box(&scenario),
            base_market.clone(),
            Some(model.clone()),
            None,
        )
    };
    let result = run();
    result.check_report(1, 1, 1);
    check_fx(&result.market, 1.155);
    group.bench_function("single_pair", |b| b.iter(&run));

    group.finish();
}

fn bench_equity_shock(c: &mut Criterion) {
    let mut group = c.benchmark_group("equity_shock");

    {
        let num_equities = 3;
        let ids = vec!["SPY".into(), "QQQ".into(), "EWU".into()];

        let scenario = ScenarioSpec {
            id: "equity_shock".into(),
            name: None,
            description: None,
            operations: vec![OperationSpec::EquityPricePct { ids, pct: -10.0 }],
            priority: 0,
            resolution_mode: Default::default(),
        };

        let engine = ScenarioEngine::default();
        let base_market = create_base_market();
        let model = empty_model();
        let run = || {
            apply(
                &engine,
                black_box(&scenario),
                base_market.clone(),
                Some(model.clone()),
                None,
            )
        };
        let result = run();
        result.check_report(1, 1, 3);
        for (id, price) in [("SPY", 405.), ("QQQ", 342.), ("EWU", 28.8)] {
            check_price(&result.market, id, price);
        }
        group.bench_function(
            BenchmarkId::from_parameter(format!("{}_equities", num_equities)),
            |b| b.iter(&run),
        );
    }

    group.finish();
}

fn bench_vol_surface_shock(c: &mut Criterion) {
    let mut group = c.benchmark_group("vol_surface_shock");

    // Parallel shock
    let parallel_scenario = ScenarioSpec {
        id: "vol_parallel".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::VolSurfaceParallelPct {
            vol_surface_id: "SPX_VOL".into(),
            pct: 10.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let base_market = create_base_market();
    let model = empty_model();
    let run = || {
        apply(
            &engine,
            black_box(&parallel_scenario),
            base_market.clone(),
            Some(model.clone()),
            None,
        )
    };
    let result = run();
    result.check_report(1, 1, 1);
    check_levels(
        result.market.get_surface("SPX_VOL").unwrap().vols(),
        &[0.275, 0.22, 0.242, 0.264, 0.209, 0.231, 0.253, 0.198, 0.22],
    );
    group.bench_function("parallel", |b| b.iter(&run));

    // Bucket shock
    let bucket_scenario = ScenarioSpec {
        id: "vol_bucket".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::VolSurfaceBucketPct {
            vol_surface_id: "SPX_VOL".into(),
            tenors: Some(vec!["3M".into(), "6M".into()]),
            strikes: Some(vec![90.0, 100.0, 110.0]),
            pct: 15.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let run = || {
        apply(
            &engine,
            black_box(&bucket_scenario),
            base_market.clone(),
            Some(model.clone()),
            None,
        )
    };
    let result = run();
    result.check_report(1, 1, 1);
    check_levels(
        result.market.get_surface("SPX_VOL").unwrap().vols(),
        &[0.2875, 0.23, 0.253, 0.276, 0.2185, 0.2415, 0.23, 0.18, 0.20],
    );
    group.bench_function("bucket", |b| b.iter(&run));

    group.finish();
}

fn bench_base_correlation_shock(c: &mut Criterion) {
    let mut group = c.benchmark_group("base_correlation_shock");

    // Parallel shock
    let parallel_scenario = ScenarioSpec {
        id: "basecorr_parallel".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::BaseCorrParallelPts {
            surface_id: "CDX_IG".into(),
            points: 0.05,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let base_market = create_base_market();
    let model = empty_model();
    let run = || {
        apply(
            &engine,
            black_box(&parallel_scenario),
            base_market.clone(),
            Some(model.clone()),
            None,
        )
    };
    let result = run();
    result.check_report(1, 1, 1);
    check_levels(
        result
            .market
            .get_base_correlation("CDX_IG")
            .unwrap()
            .correlations(),
        &[0.35, 0.55, 0.65],
    );
    group.bench_function("parallel", |b| b.iter(&run));

    // Bucket shock
    let bucket_scenario = ScenarioSpec {
        id: "basecorr_bucket".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::BaseCorrBucketPts {
            surface_id: "CDX_IG".into(),
            detachment_bp: Some(vec![300, 700]),
            points: 0.03,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let run = || {
        apply(
            &engine,
            black_box(&bucket_scenario),
            base_market.clone(),
            Some(model.clone()),
            None,
        )
    };
    let result = run();
    result.check_report(1, 1, 1);
    check_levels(
        result
            .market
            .get_base_correlation("CDX_IG")
            .unwrap()
            .correlations(),
        &[0.33, 0.53, 0.60],
    );
    group.bench_function("bucket", |b| b.iter(&run));

    group.finish();
}

fn bench_statement_operations(c: &mut Criterion) {
    let mut group = c.benchmark_group("statement_operations");

    // Percent change
    let percent_scenario = ScenarioSpec {
        id: "stmt_percent".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::StmtForecastPercent {
            node_id: "Revenue".into(),
            pct: -5.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let base_market = create_base_market();
    let model = financial_model();
    let run = || {
        apply(
            &engine,
            black_box(&percent_scenario),
            base_market.clone(),
            Some(model.clone()),
            None,
        )
    };
    let result = run();
    result.check_report(1, 1, 1);
    check_scalar(&result, "Revenue", 950_000., 1e-8);
    group.bench_function("forecast_percent", |b| b.iter(&run));

    // Value assign
    let assign_scenario = ScenarioSpec {
        id: "stmt_assign".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::StmtForecastAssign {
            node_id: "Revenue".into(),
            value: 1_500_000.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let run = || {
        apply(
            &engine,
            black_box(&assign_scenario),
            base_market.clone(),
            Some(model.clone()),
            None,
        )
    };
    let result = run();
    result.check_report(1, 1, 1);
    check_scalar(&result, "Revenue", 1_500_000., 1e-8);
    group.bench_function("forecast_assign", |b| b.iter(&run));

    group.finish();
}

fn bench_complex_multi_operation(c: &mut Criterion) {
    let mut group = c.benchmark_group("complex_multi_operation");

    for num_ops in [10] {
        let operations = vec![
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD_SOFR".into(),
                discount_curve_id: None,
                bp: 5.,
            },
            OperationSpec::EquityPricePct {
                ids: vec!["SPY".into()],
                pct: -2.,
            },
            OperationSpec::MarketFxPct {
                base: Currency::EUR,
                quote: Currency::USD,
                pct: 1.5,
            },
            OperationSpec::StmtForecastPercent {
                node_id: "Revenue".into(),
                pct: 8.,
            },
            OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: "SPX_VOL".into(),
                pct: 15.,
            },
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "EUR_ESTR".into(),
                discount_curve_id: None,
                bp: 30.,
            },
            OperationSpec::EquityPricePct {
                ids: vec!["SPY".into()],
                pct: -7.,
            },
            OperationSpec::MarketFxPct {
                base: Currency::EUR,
                quote: Currency::USD,
                pct: 4.,
            },
            OperationSpec::StmtForecastPercent {
                node_id: "Revenue".into(),
                pct: 18.,
            },
            OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: "SPX_VOL".into(),
                pct: 30.,
            },
        ];

        let scenario = ScenarioSpec {
            id: format!("complex_{}", num_ops),
            name: Some(format!("Complex {} ops", num_ops)),
            description: None,
            operations,
            priority: 0,
            resolution_mode: Default::default(),
        };

        let engine = ScenarioEngine::default();
        let base_market = create_base_market();
        let model = financial_model();
        let run = || {
            apply(
                &engine,
                black_box(&scenario),
                base_market.clone(),
                Some(model.clone()),
                None,
            )
        };
        let result = run();
        result.check_report(10, 10, 10);
        check_discount(&result.market, "USD_SOFR", 1.0, 0.9595201199800025);
        check_discount(&result.market, "EUR_ESTR", 1.0, 0.9471542707282044);
        check_price(&result.market, "SPY", 410.13);
        check_fx(&result.market, 1.16116);
        check_scalar(&result, "Revenue", 1_274_400., 1e-8);
        check_levels(
            result.market.get_surface("SPX_VOL").unwrap().vols(),
            &[
                0.37375, 0.299, 0.3289, 0.3588, 0.28405, 0.31395, 0.34385, 0.2691, 0.299,
            ],
        );
        group.bench_function(
            BenchmarkId::from_parameter(format!("{}_operations", num_ops)),
            |b| b.iter(&run),
        );
    }

    group.finish();
}

fn bench_serde_roundtrip(c: &mut Criterion) {
    let mut group = c.benchmark_group("serde_roundtrip");

    let scenario = ScenarioSpec {
        id: "serde_test".into(),
        name: Some("Serde Benchmark".into()),
        description: Some("Testing serialization performance".into()),
        operations: vec![
            // Rates
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD_SOFR".into(),
                discount_curve_id: None,
                bp: 50.0,
            },
            // Credit hazard curves
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "CDX_IG_HAZARD".into(),
                discount_curve_id: Some("USD_SOFR".into()),
                bp: 75.0,
            },
            OperationSpec::CurveNodeBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "CDX_HY_HAZARD".into(),
                discount_curve_id: Some("USD_SOFR".into()),
                nodes: vec![("3Y".into(), 100.0), ("5Y".into(), 150.0)],
                match_mode: TenorMatchMode::Exact,
            },
            // FX
            OperationSpec::MarketFxPct {
                base: Currency::EUR,
                quote: Currency::USD,
                pct: 5.0,
            },
            // Equity
            OperationSpec::EquityPricePct {
                ids: vec!["SPY".into(), "QQQ".into(), "EWU".into()],
                pct: -10.0,
            },
            // Equity vol
            OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: "SPX_VOL".into(),
                pct: 15.0,
            },
            // Credit vol
            OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: "CDX_IG_VOL".into(),
                pct: 20.0,
            },
            // Base correlation
            OperationSpec::BaseCorrParallelPts {
                surface_id: "CDX_IG".into(),
                points: 0.05,
            },
            // Credit spreads
            OperationSpec::InstrumentSpreadBpByType {
                instrument_types: vec![finstack_quant_valuations::pricer::InstrumentType::Cds],
                bp: 100.0,
            },
            // Statements
            OperationSpec::StmtForecastPercent {
                node_id: "Revenue".into(),
                pct: -5.0,
            },
            OperationSpec::StmtForecastAssign {
                node_id: "COGS".into(),
                value: 750_000.0,
            },
        ],
        priority: 0,
        resolution_mode: Default::default(),
    };

    group.bench_function("serialize", |b| {
        b.iter(|| black_box(serde_json::to_string(black_box(&scenario)).unwrap()));
    });

    let json = serde_json::to_string(&scenario).unwrap();

    group.bench_function("deserialize", |b| {
        b.iter(|| black_box(serde_json::from_str::<ScenarioSpec>(black_box(&json)).unwrap()));
    });

    group.bench_function("roundtrip", |b| {
        b.iter(|| {
            let json = serde_json::to_string(black_box(&scenario)).unwrap();
            black_box(serde_json::from_str::<ScenarioSpec>(&json).unwrap())
        });
    });

    group.finish();
}

fn bench_rate_bindings(c: &mut Criterion) {
    let mut group = c.benchmark_group("rate_bindings");

    let scenario = ScenarioSpec {
        id: "rate_bindings".into(),
        name: None,
        description: None,
        operations: vec![
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD_SOFR".into(),
                discount_curve_id: None,
                bp: 100.0,
            },
            OperationSpec::RateBinding {
                binding: RateBindingSpec {
                    node_id: "InterestRate".into(),
                    curve_id: "USD_SOFR".into(),
                    tenor: "1Y".to_string(),
                    compounding: Compounding::Continuous,
                    day_count: None,
                },
            },
        ],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let base_market = create_base_market();
    let model = financial_model();
    let run = || {
        apply(
            &engine,
            black_box(&scenario),
            base_market.clone(),
            Some(model.clone()),
            None,
        )
    };
    let result = run();
    result.check_report(2, 2, 2);
    check_scalar(&result, "InterestRate", 0.05082199452025517, 1e-12);
    group.bench_function("with_rate_bindings", |b| b.iter(&run));

    group.finish();
}

fn bench_hazard_curve_shock(c: &mut Criterion) {
    let mut group = c.benchmark_group("hazard_curve_shock");

    // Parallel hazard shock
    let parallel_scenario = ScenarioSpec {
        id: "hazard_parallel".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::ParCDS,
            curve_id: "CDX_IG_HAZARD".into(),
            discount_curve_id: Some("USD_SOFR".into()),
            bp: 50.0, // +50bp widening
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let base_market = create_base_market();
    let model = empty_model();
    let run = || {
        apply(
            &engine,
            black_box(&parallel_scenario),
            base_market.clone(),
            Some(model.clone()),
            None,
        )
    };
    let result = run();
    result.check_report(1, 1, 1);
    check_quotes(&result.market, "CDX_IG_HAZARD", &[110., 140., 170., 200.]);
    group.bench_function("parallel_ig", |b| b.iter(&run));

    // Node-specific hazard shock (key rate bumps)
    let node_scenario = ScenarioSpec {
        id: "hazard_node".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::ParCDS,
            curve_id: "CDX_HY_HAZARD".into(),
            discount_curve_id: Some("USD_SOFR".into()),
            nodes: vec![("3Y".into(), 100.0), ("5Y".into(), 150.0)],
            match_mode: TenorMatchMode::Exact,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let run = || {
        apply(
            &engine,
            black_box(&node_scenario),
            base_market.clone(),
            Some(model.clone()),
            None,
        )
    };
    let result = run();
    result.check_report(1, 1, 1);
    check_quotes(&result.market, "CDX_HY_HAZARD", &[350., 520., 640., 560.]);
    group.bench_function("node_hy", |b| b.iter(&run));

    group.finish();
}

fn bench_credit_vol_shock(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_vol_shock");

    // Parallel credit vol shock
    let parallel_scenario = ScenarioSpec {
        id: "credit_vol_parallel".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::VolSurfaceParallelPct {
            vol_surface_id: "CDX_IG_VOL".into(),
            pct: 20.0, // +20% credit vol increase
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let base_market = create_base_market();
    let model = empty_model();
    let run = || {
        apply(
            &engine,
            black_box(&parallel_scenario),
            base_market.clone(),
            Some(model.clone()),
            None,
        )
    };
    let result = run();
    result.check_report(1, 1, 1);
    check_levels(
        result.market.get_surface("CDX_IG_VOL").unwrap().vols(),
        &[0.42, 0.36, 0.384, 0.408, 0.348, 0.372, 0.396, 0.336, 0.36],
    );
    group.bench_function("parallel", |b| b.iter(&run));

    // Bucket credit vol shock (specific tenors)
    let bucket_scenario = ScenarioSpec {
        id: "credit_vol_bucket".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::VolSurfaceBucketPct {
            vol_surface_id: "CDX_IG_VOL".into(),
            tenors: Some(vec!["3M".into(), "1Y".into()]),
            strikes: Some(vec![90.0, 100.0]),
            pct: 25.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let run = || {
        apply(
            &engine,
            black_box(&bucket_scenario),
            base_market.clone(),
            Some(model.clone()),
            None,
        )
    };
    let result = run();
    result.check_report(1, 1, 1);
    check_levels(
        result.market.get_surface("CDX_IG_VOL").unwrap().vols(),
        &[0.4375, 0.375, 0.32, 0.34, 0.29, 0.31, 0.4125, 0.35, 0.30],
    );
    group.bench_function("bucket", |b| b.iter(&run));

    group.finish();
}

fn bench_instrument_spread_shock(c: &mut Criterion) {
    let mut group = c.benchmark_group("instrument_spread_shock");

    // Spread shock by instrument type
    let type_scenario = ScenarioSpec {
        id: "spread_by_type".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::InstrumentSpreadBpByType {
            instrument_types: vec![finstack_quant_valuations::pricer::InstrumentType::Bond],
            bp: 100.0, // +100bp spread widening
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let base_market = create_base_market();
    let model = empty_model();
    let bonds = [fixtures::sample_bond("BOND", 5)];
    let run = || {
        apply(
            &engine,
            black_box(&type_scenario),
            base_market.clone(),
            Some(model.clone()),
            Some(fixtures::boxed_bonds(&bonds)),
        )
    };
    let result = run();
    result.check_report(1, 1, 1);
    result.check_spread(1, 100.);
    group.bench_function("by_type", |b| b.iter(&run));

    group.finish();
}

fn bench_comprehensive_credit_scenario(c: &mut Criterion) {
    let mut group = c.benchmark_group("comprehensive_credit_scenario");

    // Multi-operation credit stress scenario
    let credit_stress = ScenarioSpec {
        id: "credit_stress".into(),
        name: Some("Credit Market Stress".into()),
        description: Some("Comprehensive credit shock with hazard, vol, and correlation".into()),
        operations: vec![
            // Widen hazard rates
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "CDX_IG_HAZARD".into(),
                discount_curve_id: Some("USD_SOFR".into()),
                bp: 75.0,
            },
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::ParCDS,
                curve_id: "CDX_HY_HAZARD".into(),
                discount_curve_id: Some("USD_SOFR".into()),
                bp: 200.0,
            },
            // Increase credit vol
            OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: "CDX_IG_VOL".into(),
                pct: 30.0,
            },
            // Increase correlation (contagion)
            OperationSpec::BaseCorrParallelPts {
                surface_id: "CDX_IG".into(),
                points: 0.15,
            },
            // Spreads widen
            OperationSpec::InstrumentSpreadBpByType {
                instrument_types: vec![finstack_quant_valuations::pricer::InstrumentType::Bond],
                bp: 150.0,
            },
        ],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let base_market = create_base_market();
    let model = empty_model();
    let bonds = [fixtures::sample_bond("BOND", 5)];
    let run = || {
        apply(
            &engine,
            black_box(&credit_stress),
            base_market.clone(),
            Some(model.clone()),
            Some(fixtures::boxed_bonds(&bonds)),
        )
    };
    let result = run();
    result.check_report(5, 5, 5);
    result.check_spread(1, 150.);
    check_quotes(&result.market, "CDX_IG_HAZARD", &[135., 165., 195., 225.]);
    check_quotes(&result.market, "CDX_HY_HAZARD", &[550., 620., 690., 760.]);
    check_levels(
        result.market.get_surface("CDX_IG_VOL").unwrap().vols(),
        &[0.455, 0.39, 0.416, 0.442, 0.377, 0.403, 0.429, 0.364, 0.39],
    );
    check_levels(
        result
            .market
            .get_base_correlation("CDX_IG")
            .unwrap()
            .correlations(),
        &[0.45, 0.65, 0.75],
    );
    group.bench_function("credit_stress", |b| b.iter(&run));

    group.finish();
}

criterion_group!(
    benches,
    bench_scenario_composition,
    bench_curve_parallel_shock,
    bench_curve_node_shock,
    bench_fx_shock,
    bench_equity_shock,
    bench_vol_surface_shock,
    bench_base_correlation_shock,
    bench_statement_operations,
    bench_complex_multi_operation,
    bench_serde_roundtrip,
    bench_rate_bindings,
    bench_hazard_curve_shock,
    bench_credit_vol_shock,
    bench_instrument_spread_shock,
    bench_comprehensive_credit_scenario,
);

criterion_main!(benches);
