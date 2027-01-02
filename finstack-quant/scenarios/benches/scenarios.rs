//! One scenario of each kind, applied to a small market, model or bond.
//!
//! Every case but composition and serde copies its inputs and applies the whole
//! scenario. `scenarios_scaling` measures growth.

#[path = "support/fixtures.rs"]
mod fixtures;
#[path = "support/timing.rs"]
mod timing;

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    DayCount, DayCountContextState, PeriodCalendar, PeriodPlan, VolatilityClock, build_periods,
};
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
    CurveKind, OperationSpec, RateBindingSpec, ScenarioSpec, TenorMatchMode, compose_scenarios,
};
use finstack_quant_statements::types::{AmountOrScalar, FinancialModelSpec, NodeSpec, NodeType};
use fixtures::{AS_OF, Inputs, calibrate_hazard, compose_specs, sample_bond, spec};
use std::hint::black_box;
use std::sync::Arc;
use timing::bench_apply;

/// Two discount curves, FX, two volatility surfaces, a base correlation curve, two
/// calibrated hazard curves and three equity prices.
fn create_base_market() -> MarketContext {
    // Knots on the exact dates of 3M, 6M and 5Y, which the node shock matches.
    let usd_curve = DiscountCurve::builder("USD_SOFR")
        .base_date(AS_OF)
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
        .base_date(AS_OF)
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
        VolatilityClock::new(AS_OF, DayCount::Act365F, DayCountContextState::default()).unwrap();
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
    let hazard_ig = calibrate_hazard(
        AS_OF,
        &usd_curve,
        "CDX_IG_HAZARD",
        0.40,
        &[("1Y", 60.0), ("3Y", 90.0), ("5Y", 120.0), ("10Y", 150.0)],
    );

    let hazard_hy = calibrate_hazard(
        AS_OF,
        &usd_curve,
        "CDX_HY_HAZARD",
        0.30,
        &[("1Y", 350.0), ("3Y", 420.0), ("5Y", 490.0), ("10Y", 560.0)],
    );

    let base_corr = Arc::new(base_corr);
    let hazard_ig = Arc::new(hazard_ig);
    let index = finstack_quant_core::market_data::term_structures::CreditIndexData::builder()
        .homogeneous(125, 0.40)
        .index_credit_curve(Arc::clone(&hazard_ig))
        .base_correlation_curve(Arc::clone(&base_corr))
        .numeric_tranche(
            42,
            1,
            time::macros::date!(2029 - 12 - 20),
            AS_OF,
            finstack_quant_models::correlation::CopulaSpec::Gaussian
                .fingerprint()
                .unwrap(),
        )
        .build()
        .unwrap();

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
        .insert_credit_index("CDX-42", index)
        .expect("qualified correlation source")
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

/// Eight quarters of revenue, cost of goods and an interest rate.
fn financial_model() -> FinancialModelSpec {
    let periods = build_periods("2025Q1..2026Q4", None)
        .expect("periods")
        .into_periods();
    let plan = PeriodPlan::new(PeriodCalendar::Gregorian, periods.clone()).expect("period plan");
    let mut model = FinancialModelSpec::new("test_model", plan);
    for (id, series) in [
        (
            "Revenue",
            [
                1_000_000.0,
                1_050_000.0,
                1_100_000.0,
                1_150_000.0,
                1_200_000.0,
                1_250_000.0,
                1_300_000.0,
                1_350_000.0,
            ],
        ),
        (
            "COGS",
            [
                600_000.0, 624_000.0, 648_000.0, 672_000.0, 696_000.0, 720_000.0, 744_000.0,
                768_000.0,
            ],
        ),
        ("InterestRate", [0.045; 8]),
    ] {
        let values = periods
            .iter()
            .zip(series)
            .map(|(period, value)| (period.get_id(), AmountOrScalar::Scalar(value)))
            .collect();
        model.nodes.insert(
            id.into(),
            NodeSpec::new(id, NodeType::Value).with_values(values),
        );
    }
    model
}

fn bench_scenario_composition(c: &mut Criterion) {
    let mut group = c.benchmark_group("scenario_composition");

    let scenarios = compose_specs(10);
    group.bench_function("10_scenarios", |b| {
        b.iter(|| compose_scenarios("composed", black_box(scenarios.clone())).expect("compose"));
    });

    group.finish();
}

fn bench_curve_parallel_shock(c: &mut Criterion) {
    let mut group = c.benchmark_group("curve_parallel_shock");

    let scenario = spec(
        "curve_shock",
        vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD_SOFR".into(),
            discount_curve_id: None,
            bp: 50.0,
        }],
    );

    let inputs = Inputs::market(create_base_market());
    group.bench_function("single_curve", |b| bench_apply(b, &scenario, &inputs));

    group.finish();
}

fn bench_curve_node_shock(c: &mut Criterion) {
    let mut group = c.benchmark_group("curve_node_shock");

    let nodes = vec![
        ("3M".into(), 5.),
        ("6M".into(), 10.),
        ("1Y".into(), 15.),
        ("2Y".into(), 20.),
        ("5Y".into(), 25.),
    ];

    let scenario = spec(
        "node_shock",
        vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD_SOFR".into(),
            discount_curve_id: None,
            nodes,
            match_mode: TenorMatchMode::Exact,
        }],
    );

    let inputs = Inputs::market(create_base_market());
    group.bench_function("5_nodes", |b| bench_apply(b, &scenario, &inputs));

    group.finish();
}

fn bench_fx_shock(c: &mut Criterion) {
    let mut group = c.benchmark_group("fx_shock");

    let scenario = spec(
        "fx_shock",
        vec![OperationSpec::MarketFxPct {
            policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            base: Currency::EUR,
            quote: Currency::USD,
            pct: 5.0,
        }],
    );

    let inputs = Inputs::market(create_base_market());
    group.bench_function("single_pair", |b| bench_apply(b, &scenario, &inputs));

    group.finish();
}

fn bench_equity_shock(c: &mut Criterion) {
    let mut group = c.benchmark_group("equity_shock");

    let ids = vec!["SPY".into(), "QQQ".into(), "EWU".into()];

    let scenario = spec(
        "equity_shock",
        vec![OperationSpec::EquityPricePct { ids, pct: -10.0 }],
    );

    let inputs = Inputs::market(create_base_market());
    group.bench_function("3_equities", |b| bench_apply(b, &scenario, &inputs));

    group.finish();
}

// Decimal products of create_base_market's selected quotes with the
// declared SPX factors 1.10 / 1.15 and CDX factors 1.20 / 1.25.
// Allow 2e-16 annual sigma for binary64 rounding below .44.
fn assert_delivered_sigmas(scenario: &ScenarioSpec, inputs: &Inputs, expected: &[f64]) {
    use finstack_quant_scenarios::{ScenarioEngine, ShockMagnitude};
    let engine = ScenarioEngine::default();
    let report = fixtures::apply(&engine, scenario, inputs);
    assert_eq!(report.applied_shocks.len(), 1);
    let ShockMagnitude::VolBucket { cells, .. } = &report.applied_shocks[0].shock else {
        panic!("expected stored sigma delivery");
    };
    assert_eq!(cells.len(), expected.len());
    for (cell, reference) in cells.iter().zip(expected) {
        assert!((cell.after - reference).abs() <= 2e-16);
    }
}

fn bench_vol_surface_shock(c: &mut Criterion) {
    let mut group = c.benchmark_group("vol_surface_shock");

    // Parallel shock
    let parallel_scenario = spec(
        "vol_parallel",
        vec![OperationSpec::VolSurfaceParallelPct {
            vol_surface_id: "SPX_VOL".into(),
            pct: 10.0,
        }],
    );

    let inputs = Inputs::market(create_base_market());
    assert_delivered_sigmas(
        &parallel_scenario,
        &inputs,
        &[
            0.275, 0.220, 0.242, 0.264, 0.209, 0.231, 0.253, 0.198, 0.220,
        ],
    );
    group.bench_function("parallel", |b| bench_apply(b, &parallel_scenario, &inputs));

    // Bucket shock
    let bucket_scenario = spec(
        "vol_bucket",
        vec![OperationSpec::VolSurfaceBucketPct {
            vol_surface_id: "SPX_VOL".into(),
            expiries: Some(vec!["3M".into(), "6M".into()]),
            secondary: Some(finstack_quant_scenarios::VolSurfaceFilter {
                axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
                values: vec![90.0, 100.0, 110.0],
            }),
            pct: 15.0,
        }],
    );

    assert_delivered_sigmas(
        &bucket_scenario,
        &inputs,
        &[0.2875, 0.230, 0.253, 0.276, 0.2185, 0.2415],
    );
    group.bench_function("bucket", |b| bench_apply(b, &bucket_scenario, &inputs));

    group.finish();
}

fn bench_base_correlation_shock(c: &mut Criterion) {
    let mut group = c.benchmark_group("base_correlation_shock");

    // Parallel shock
    let parallel_scenario = spec(
        "basecorr_parallel",
        vec![OperationSpec::BaseCorrParallelPts {
            surface_id: "CDX_IG".into(),
            points: 0.05,
        }],
    );

    let inputs = Inputs::market(create_base_market());

    // Bucket shock
    let bucket_scenario = spec(
        "basecorr_bucket",
        vec![OperationSpec::BaseCorrBucketPts {
            surface_id: "CDX_IG".into(),
            detachment_bp: Some(vec![300, 700]),
            points: 0.03,
        }],
    );

    // Native decimal controls on the original .30, .50, .60 ladder.
    // A parallel +.05 affects all three knots. The +.03 bucket moves
    // only 3% and 7%. Allow two binary64 rounding steps below one.
    let engine = finstack_quant_scenarios::ScenarioEngine::default();
    for (scenario, expected) in [
        (
            &parallel_scenario,
            &[(3., 0.35), (7., 0.55), (10., 0.65)][..],
        ),
        (&bucket_scenario, &[(3., 0.33), (7., 0.53)][..]),
    ] {
        let report = fixtures::apply(&engine, scenario, &inputs);
        let finstack_quant_scenarios::ShockMagnitude::BaseCorrelation { levels, .. } =
            &report.applied_shocks[0].shock
        else {
            panic!("expected a base-correlation delivery");
        };
        assert_eq!(levels.len(), expected.len());
        assert_eq!(report.changed_effects, expected.len());
        for (level, &(strike, correlation)) in levels.iter().zip(expected) {
            assert_eq!(level.detachment_pct.to_bits(), f64::to_bits(strike));
            assert!((level.after - correlation).abs() <= 2.3e-16);
        }
    }
    group.bench_function("parallel", |b| bench_apply(b, &parallel_scenario, &inputs));
    group.bench_function("bucket", |b| bench_apply(b, &bucket_scenario, &inputs));

    group.finish();
}

/// Check the published final quarter before timing the full transaction.
fn assert_statement_result(
    inputs: &Inputs,
    scenario: &ScenarioSpec,
    node_id: &str,
    expected: f64,
    tolerance: f64,
) {
    use finstack_quant_scenarios::{ScenarioEngine, StatementConfig};
    let engine = ScenarioEngine::default().with_statements(StatementConfig::full_snapshot());
    let statement = fixtures::apply(&engine, scenario, inputs)
        .statements
        .expect("evaluated statement");
    let period = finstack_quant_core::dates::PeriodId::quarter(2026, 4).expect("quarter");
    let actual = statement.result.get(node_id, &period).expect("final value");
    assert!(
        (actual - expected).abs() <= tolerance,
        "{node_id}: {actual}, expected {expected}"
    );
}

fn bench_statement_operations(c: &mut Criterion) {
    let mut group = c.benchmark_group("statement_operations");

    // Percent change
    let percent_scenario = spec(
        "stmt_percent",
        vec![OperationSpec::StmtForecastPercent {
            node_id: "Revenue".into(),
            pct: -5.0,
        }],
    );

    let inputs = Inputs {
        model: Some(financial_model()),
        ..Inputs::market(create_base_market())
    };
    // 95% of Q4 2026 revenue (1,350,000) is exactly 1,282,500.
    assert_statement_result(&inputs, &percent_scenario, "Revenue", 1_282_500.0, 0.0);
    group.bench_function("forecast_percent", |b| {
        bench_apply(b, &percent_scenario, &inputs)
    });

    // Value assign
    let assign_scenario = spec(
        "stmt_assign",
        vec![OperationSpec::StmtForecastAssign {
            node_id: "Revenue".into(),
            value: 1_500_000.0.into(),
        }],
    );

    assert_statement_result(&inputs, &assign_scenario, "Revenue", 1_500_000.0, 0.0);
    group.bench_function("forecast_assign", |b| {
        bench_apply(b, &assign_scenario, &inputs)
    });

    group.finish();
}

fn bench_complex_multi_operation(c: &mut Criterion) {
    let mut group = c.benchmark_group("complex_multi_operation");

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
            policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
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
            policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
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
        name: Some("Complex 10 ops".into()),
        ..spec("complex_10", operations)
    };

    let inputs = Inputs {
        model: Some(financial_model()),
        ..Inputs::market(create_base_market())
    };
    // Q4 revenue increased by 8% then 18%. Allow less than five binary64 ulps.
    assert_statement_result(&inputs, &scenario, "Revenue", 1_720_440.0, 1e-9);
    group.bench_function("10_operations", |b| bench_apply(b, &scenario, &inputs));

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
                policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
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
                value: 750_000.0.into(),
            },
        ],
        priority: 0,
        template_lineage: Vec::new(),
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

    let scenario = spec(
        "rate_bindings",
        vec![
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD_SOFR".into(),
                discount_curve_id: None,
                bp: 100.0,
            },
            OperationSpec::RateBinding {
                binding: RateBindingSpec {
                    node_id: "InterestRate".into(),
                    source: finstack_quant_scenarios::RateSource::Discount {
                        curve_id: "USD_SOFR".into(),
                    },
                    start: time::macros::date!(2025 - 01 - 01),
                    end: time::macros::date!(2026 - 01 - 01),
                    compounding: Compounding::Continuous,
                    day_count: finstack_quant_core::dates::DayCount::Act365F,
                    context: Default::default(),
                },
            },
        ],
    );

    let inputs = Inputs {
        model: Some(financial_model()),
        ..Inputs::market(create_base_market())
    };
    // 1Y ACT/365F continuous quote -ln(.96) plus 100 bp.
    assert_statement_result(
        &inputs,
        &scenario,
        "InterestRate",
        0.05082199452025513,
        1e-12,
    );
    group.bench_function("with_rate_bindings", |b| bench_apply(b, &scenario, &inputs));

    group.finish();
}

fn bench_hazard_curve_shock(c: &mut Criterion) {
    let mut group = c.benchmark_group("hazard_curve_shock");

    // Parallel hazard shock
    let parallel_scenario = spec(
        "hazard_parallel",
        vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::ParCDS,
            curve_id: "CDX_IG_HAZARD".into(),
            discount_curve_id: Some("USD_SOFR".into()),
            bp: 50.0, // +50bp widening
        }],
    );

    let inputs = Inputs::market(create_base_market());
    group.bench_function("parallel_ig", |b| {
        bench_apply(b, &parallel_scenario, &inputs)
    });

    // Node-specific hazard shock (key rate bumps)
    let node_scenario = spec(
        "hazard_node",
        vec![OperationSpec::CurveNodeBp {
            curve_kind: CurveKind::ParCDS,
            curve_id: "CDX_HY_HAZARD".into(),
            discount_curve_id: Some("USD_SOFR".into()),
            nodes: vec![("3Y".into(), 100.0), ("5Y".into(), 150.0)],
            match_mode: TenorMatchMode::Exact,
        }],
    );

    group.bench_function("node_hy", |b| bench_apply(b, &node_scenario, &inputs));

    group.finish();
}

fn bench_credit_vol_shock(c: &mut Criterion) {
    let mut group = c.benchmark_group("credit_vol_shock");

    // Parallel credit vol shock
    let parallel_scenario = spec(
        "credit_vol_parallel",
        vec![OperationSpec::VolSurfaceParallelPct {
            vol_surface_id: "CDX_IG_VOL".into(),
            pct: 20.0, // +20% credit vol increase
        }],
    );

    let inputs = Inputs::market(create_base_market());
    assert_delivered_sigmas(
        &parallel_scenario,
        &inputs,
        &[
            0.420, 0.360, 0.384, 0.408, 0.348, 0.372, 0.396, 0.336, 0.360,
        ],
    );
    group.bench_function("parallel", |b| bench_apply(b, &parallel_scenario, &inputs));

    // Bucket credit vol shock (specific tenors)
    let bucket_scenario = spec(
        "credit_vol_bucket",
        vec![OperationSpec::VolSurfaceBucketPct {
            vol_surface_id: "CDX_IG_VOL".into(),
            expiries: Some(vec!["3M".into(), "1Y".into()]),
            secondary: Some(finstack_quant_scenarios::VolSurfaceFilter {
                axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
                values: vec![90.0, 100.0],
            }),
            pct: 25.0,
        }],
    );

    assert_delivered_sigmas(&bucket_scenario, &inputs, &[0.4375, 0.3750, 0.4125, 0.3500]);
    group.bench_function("bucket", |b| bench_apply(b, &bucket_scenario, &inputs));

    group.finish();
}

fn bench_instrument_spread_shock(c: &mut Criterion) {
    let mut group = c.benchmark_group("instrument_spread_shock");

    // Spread shock by instrument type
    let type_scenario = spec(
        "spread_by_type",
        vec![OperationSpec::InstrumentSpreadBpByType {
            instrument_types: vec![finstack_quant_valuations::pricer::InstrumentType::Bond],
            bp: 100.0, // +100bp spread widening
        }],
    );

    let inputs = Inputs {
        bonds: Some(vec![sample_bond("BOND", 5, Some(0.0))]),
        ..Inputs::market(create_base_market())
    };
    timing::assert_spread(&type_scenario, &inputs, 1, 100.0);
    group.bench_function("by_type", |b| bench_apply(b, &type_scenario, &inputs));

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
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let inputs = Inputs {
        bonds: Some(vec![sample_bond("BOND", 5, Some(0.0))]),
        ..Inputs::market(create_base_market())
    };
    timing::assert_spread(&credit_stress, &inputs, 1, 150.0);
    group.bench_function("credit_stress", |b| bench_apply(b, &credit_stress, &inputs));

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
