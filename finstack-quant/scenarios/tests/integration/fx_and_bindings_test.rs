//! Tests for FX shocks and rate bindings.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, build_periods};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::money::fx::FxMatrix;
use finstack_quant_core::money::fx::SimpleFxProvider;
use finstack_quant_scenarios::{
    CurveKind, ExecutionContext, OperationSpec, RateBindingSpec, ScenarioEngine, ScenarioSpec,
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
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    // Create FX shock scenario
    let scenario = ScenarioSpec {
        id: "fx_shock".into(),
        name: Some("FX Shock".into()),
        description: None,
        operations: vec![OperationSpec::MarketFxPct {
            base: Currency::EUR,
            quote: Currency::USD,
            pct: 10.0, // EUR strengthens by 10%
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    // Apply scenario
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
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

    let expected = 1.1 * 1.1; // 10% increase
    assert!(
        (rate - expected).abs() < 1e-6,
        "Expected {}, got {}",
        expected,
        rate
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
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    let scenario = ScenarioSpec {
        id: "fx_shock".into(),
        name: Some("FX Shock".into()),
        description: None,
        operations: vec![OperationSpec::MarketFxPct {
            base: Currency::EUR,
            quote: Currency::USD,
            pct: 5.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    engine.apply(&scenario, &mut ctx).unwrap();

    let fx = market.fx().unwrap();
    let gbp_query = finstack_quant_core::money::fx::FxQuery::new(
        Currency::GBP,
        Currency::USD,
        base_date,
        finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
    );
    let gbp_rate = fx.rate(gbp_query).unwrap().rate;
    assert!(
        (gbp_rate - 1.25).abs() < 1e-6,
        "Expected unchanged GBP/USD quote"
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
        rate_values.insert(period.id, AmountOrScalar::Scalar(0.015)); // 1.5% initial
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

    // Apply scenario with rate binding
    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 2);

    // Verify rate was updated from curve
    let updated_rate = model
        .get_node("InterestRate")
        .unwrap()
        .values
        .as_ref()
        .unwrap()
        .values()
        .next()
        .unwrap();

    match updated_rate {
        AmountOrScalar::Scalar(s) => {
            // Original curve had DF(1Y) = 0.98 → rate ≈ -ln(0.98)/1 ≈ 0.0202
            // After +100bp shock: rate ≈ 0.0302
            // Allow 50bp tolerance for rate extraction method differences
            assert!(
                *s > 0.025 && *s < 0.040,
                "Expected rate around 3% after +100bp shock, got {}",
                s
            );
        }
        AmountOrScalar::Amount(_) => panic!("Expected scalar value"),
    }
}
