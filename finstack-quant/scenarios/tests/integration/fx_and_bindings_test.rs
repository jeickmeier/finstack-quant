//! Tests for FX shocks and rate bindings.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, build_periods};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::money::fx::{FxConfig, FxMatrix, SimpleFxProvider};
use finstack_quant_scenarios::{
    CurveKind, ExecutionContext, OperationSpec, RateBindingSpec, ScenarioEngine, ScenarioSpec,
    Warning,
};
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_statements::types::{AmountOrScalar, NodeSpec, NodeType};
use indexmap::IndexMap;
use std::sync::Arc;
use time::Month;

#[test]
fn test_fx_shock() {
    // Setup FX provider
    let fx_provider = Arc::new(SimpleFxProvider::new());
    fx_provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.1)])
        .expect("valid rate");

    let fx_matrix = FxMatrix::new(fx_provider, None);
    let mut market = MarketContext::new().insert_fx(fx_matrix);

    // Setup empty model

    // Create FX shock scenario
    let scenario = ScenarioSpec {
        id: "fx_shock".into(),
        name: Some("FX Shock".into()),
        description: None,
        operations: vec![OperationSpec::MarketFxPct {
            policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            base: Currency::EUR,
            quote: Currency::USD,
            pct: 10.0, // EUR strengthens by 10%
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    // Apply scenario
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1);

    // Verify shocked FX rate
    let fx = market.fx().unwrap();
    let query = finstack_quant_core::money::fx::FxQuery::new(
        Currency::EUR,
        Currency::USD,
        base_date,
        finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
    );
    let rate = fx.rate(query).unwrap().rate;

    let expected = 1.21; // 10% increase
    assert!(
        (rate - expected).abs() < 1e-12,
        "Expected {expected}, got {rate}"
    );
}

#[test]
fn test_fx_shock_preserves_other_quotes() {
    let fx_provider = Arc::new(SimpleFxProvider::new());
    fx_provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.1)])
        .expect("valid rate");
    fx_provider
        .set_quotes(&[(Currency::GBP, Currency::USD, 1.25)])
        .expect("valid rate");

    let fx_matrix = FxMatrix::new(fx_provider, None);
    let mut market = MarketContext::new().insert_fx(fx_matrix);

    let scenario = ScenarioSpec {
        id: "fx_shock".into(),
        name: Some("FX Shock".into()),
        description: None,
        operations: vec![OperationSpec::MarketFxPct {
            policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            base: Currency::EUR,
            quote: Currency::USD,
            pct: 5.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    engine.apply(&scenario, &mut ctx).unwrap();

    let fx = market.fx().unwrap();
    let eur_query = finstack_quant_core::money::fx::FxQuery::new(
        Currency::EUR,
        Currency::USD,
        base_date,
        finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
    );
    let eur_rate = fx.rate(eur_query).unwrap().rate;
    assert!(
        (eur_rate - 1.155).abs() < 1e-12,
        "Expected shocked EUR/USD quote 1.155, got {eur_rate}"
    );
    let gbp_query = finstack_quant_core::money::fx::FxQuery::new(
        Currency::GBP,
        Currency::USD,
        base_date,
        finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
    );
    let gbp_rate = fx.rate(gbp_query).unwrap().rate;
    assert!(
        (gbp_rate - 1.25).abs() < 1e-12,
        "Expected unchanged GBP/USD quote 1.25, got {gbp_rate}"
    );
}

#[test]
fn test_rate_binding() {
    // Setup market with discount curve
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let curve = DiscountCurve::builder("USD_SOFR")
        .base_date(base_date)
        .knots(vec![
            (0.0, 1.0),
            (1.0, 0.98), // ~2% rate
            (5.0, 0.90),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let mut market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    // Setup model with interest rate node
    let period_plan = build_periods("2025Q1..Q4", None).unwrap();
    let periods = period_plan.into_periods();
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            periods.clone(),
        )
        .expect("valid period plan"),
    );

    // Add interest rate node with initial values
    let mut rate_values = IndexMap::new();
    for period in &periods {
        rate_values.insert(period.get_id(), AmountOrScalar::Scalar(0.015)); // 1.5% initial
    }

    let rate_node = NodeSpec::new("InterestRate", NodeType::Value).with_values(rate_values);
    model.nodes.insert(rate_node.node_id.clone(), rate_node);

    // Create scenario with curve shock, then bind the rate node to the shocked curve
    let scenario = ScenarioSpec {
        id: "rate_shock".into(),
        name: Some("Rate Shock".into()),
        description: None,
        operations: vec![
            OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD_SOFR".into(),
                discount_curve_id: None,
                bp: 100.0, // +100bp = +1%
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
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    // Apply scenario with rate binding
    let engine = ScenarioEngine::default()
        .with_statements(finstack_quant_scenarios::StatementConfig::full_snapshot());
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 2);

    // Verify rate was updated from curve across every forecast period.
    for (pid, updated_rate) in model
        .get_node("InterestRate")
        .unwrap()
        .values
        .as_ref()
        .unwrap()
    {
        match updated_rate {
            AmountOrScalar::Scalar(s) => {
                // Original curve had DF(1Y) = 0.98 → rate ≈ -ln(0.98)/1 ≈ 0.0202
                // After +100bp shock: rate ≈ 0.0302
                assert!(
                    (s - 0.030202707317519466).abs() < 1e-12,
                    "bound rate {pid}: {s}"
                );
            }
            AmountOrScalar::Amount(_) => panic!("Expected scalar value"),
        }
    }
}

/// USD-pivot matrix holding `quotes` as explicit matrix quotes.
fn usd_pivot_market(quotes: &[(Currency, Currency, f64)]) -> MarketContext {
    let fx = FxMatrix::with_config(
        Arc::new(SimpleFxProvider::new()),
        FxConfig::new(Some(Currency::USD)),
    )
    .expect("fx config");
    fx.set_quotes(quotes).expect("quotes");
    MarketContext::new().insert_fx(fx)
}

/// Details of the triangulation warnings raised by shocking `pairs` in order.
fn triangulation_warnings(
    market: &mut MarketContext,
    pairs: &[(Currency, Currency, f64)],
) -> Vec<String> {
    let scenario = ScenarioSpec {
        id: "fx_cross".into(),
        operations: pairs
            .iter()
            .map(|&(base, quote, pct)| OperationSpec::MarketFxPct {
                base,
                quote,
                pct,
                policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
            })
            .collect(),
        ..Default::default()
    };
    let mut ctx = ExecutionContext {
        market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: Date::from_calendar_date(2025, Month::January, 1).expect("date"),
    };
    let report = ScenarioEngine::default()
        .apply(&scenario, &mut ctx)
        .expect("FX shocks apply");
    report
        .warnings
        .into_iter()
        .map(|warning| match warning {
            Warning::FxTriangulationInconsistent { detail } => detail,
            other => panic!("unexpected warning: {other}"),
        })
        .collect()
}

/// EUR/JPY is implied by EUR/USD 1.10 and USD/JPY 150, so it is 165. A +10%
/// shock pins it at 181.50 while both legs stay put; a later -10% on EUR/USD
/// takes the implied cross to 148.50 and leaves the pinned one at 181.50. Each
/// step reports the cross once, in the direction the shock named it.
#[test]
fn shocking_an_implied_cross_warns_that_it_no_longer_matches_its_legs() {
    let quotes = [
        (Currency::EUR, Currency::USD, 1.10),
        (Currency::USD, Currency::JPY, 150.0),
    ];
    let warnings = triangulation_warnings(
        &mut usd_pivot_market(&quotes),
        &[
            (Currency::EUR, Currency::JPY, 10.0),
            (Currency::EUR, Currency::USD, -10.0),
        ],
    );
    assert_eq!(
        warnings,
        [
            "FX shock on EUR/JPY leaves direct quote EUR/JPY inconsistent with \
             USD-triangulated cross (direct=181.5000000000, implied=165.0000000000)",
            "FX shock on EUR/USD leaves direct quote EUR/JPY inconsistent with \
             USD-triangulated cross (direct=181.5000000000, implied=148.5000000000)",
        ]
    );

    // 1/165 = 0.0060606061 per yen, up 10% to 0.0066666667.
    let reverse = triangulation_warnings(
        &mut usd_pivot_market(&quotes),
        &[(Currency::JPY, Currency::EUR, 10.0)],
    );
    assert_eq!(
        reverse,
        [
            "FX shock on JPY/EUR leaves direct quote JPY/EUR inconsistent with \
             USD-triangulated cross (direct=0.0066666667, implied=0.0060606061)"
        ]
    );
}

/// A shock reports only the crosses it can move out of line. EUR/JPY 180 is
/// already off its 165 implied level, but a EUR/GBP shock touches neither it nor
/// its legs; EUR/GBP itself goes from 0.88 to 0.968 against 1.10 / 1.25 = 0.88.
#[test]
fn a_cross_shock_reports_only_the_crosses_it_affects() {
    let warnings = triangulation_warnings(
        &mut usd_pivot_market(&[
            (Currency::EUR, Currency::USD, 1.10),
            (Currency::GBP, Currency::USD, 1.25),
            (Currency::USD, Currency::JPY, 150.0),
            (Currency::EUR, Currency::GBP, 0.88),
            (Currency::EUR, Currency::JPY, 180.0),
        ]),
        &[(Currency::EUR, Currency::GBP, 10.0)],
    );
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("EUR/GBP inconsistent")
            && warnings[0].contains("direct=0.9680000000")
            && warnings[0].contains("implied=0.8800000000"),
        "{warnings:?}"
    );
}

/// A cross quoted by the provider is checked like one set on the matrix:
/// EUR/JPY 180 against 1.20 x 1.10 x 150 = 198. The provider's stale JPY/EUR is
/// shadowed by the matrix EUR/JPY in the second market, so it is not reported.
#[test]
fn provider_crosses_are_checked_and_shadowed_ones_are_not() {
    let provider = |cross: (Currency, Currency, f64)| {
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[
                (Currency::EUR, Currency::USD, 1.20),
                (Currency::USD, Currency::JPY, 150.0),
                cross,
            ])
            .expect("provider quotes");
        FxMatrix::with_config(Arc::new(provider), FxConfig::new(Some(Currency::USD)))
            .expect("fx config")
    };
    let shock = [(Currency::EUR, Currency::USD, 10.0)];

    let from_provider = triangulation_warnings(
        &mut MarketContext::new().insert_fx(provider((Currency::EUR, Currency::JPY, 180.0))),
        &shock,
    );
    assert_eq!(from_provider.len(), 1, "{from_provider:?}");
    assert!(
        from_provider[0].contains("EUR/JPY inconsistent")
            && from_provider[0].contains("direct=180.0000000000")
            && from_provider[0].contains("implied=198.0000000000"),
        "{from_provider:?}"
    );

    let shadowed = provider((Currency::JPY, Currency::EUR, 0.01));
    shadowed
        .set_quotes(&[(Currency::EUR, Currency::JPY, 180.0)])
        .expect("matrix quote");
    let warnings = triangulation_warnings(&mut MarketContext::new().insert_fx(shadowed), &shock);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("EUR/JPY inconsistent"), "{warnings:?}");
}
