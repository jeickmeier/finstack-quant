//! Integration scenarios tests for portfolio.

use crate::common::*;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::scenarios::{
    ScenarioPnl, ScenarioPnlBatchItem, apply_scenario_and_revalue, scenario_pnl,
};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_scenarios::{CurveKind, OperationSpec, ScenarioSpec};
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use time::Duration;
use time::macros::date;

/// The one result of `scenario_pnl` for a single scenario.
fn one_scenario_pnl(
    portfolio: &finstack_quant_portfolio::Portfolio,
    scenario: &finstack_quant_scenarios::ScenarioSpec,
    market: &MarketContext,
    config: &FinstackConfig,
) -> finstack_quant_portfolio::Result<ScenarioPnlBatchItem> {
    Ok(scenario_pnl(portfolio, std::slice::from_ref(scenario), market, config)?.remove(0))
}

#[test]
fn reporting_fx_shock_preserves_exact_signed_native_lots() {
    use finstack_quant_core::money::fx::{FxConversionPolicy, FxMatrix, SimpleFxProvider};
    let deposit = Deposit::builder()
        .id("PRINCIPAL".into())
        .notional(Money::from((10_000_000_000_000_001_i64, Currency::USD)))
        .start_date(base_date())
        .maturity(date!(2024 - 02 - 01))
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .fixed_rate_opt(Some(rust_decimal::Decimal::ZERO))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("zero-rate deposit");
    let position = Position::new(
        "SHORT",
        "FUND",
        "PRINCIPAL",
        Arc::new(deposit),
        -50.0,
        PositionUnit::Percentage,
    )
    .expect("half short");
    let portfolio = Portfolio::builder("FX")
        .base_currency(Currency::EUR)
        .as_of(base_date())
        .entity(Entity::new("FUND"))
        .position(position)
        .build()
        .expect("one position");
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::USD, Currency::EUR, 0.5)])
        .expect("EUR per USD");
    let market = market_with_usd().insert_fx(FxMatrix::new(provider, None));
    let scenario = scenario_with(vec![OperationSpec::MarketFxPct {
        base: Currency::USD,
        quote: Currency::EUR,
        policy: FxConversionPolicy::CashflowDate,
        pct: -25.0,
    }]);
    let item = one_scenario_pnl(&portfolio, &scenario, &market, &FinstackConfig::default())
        .expect("reporting-currency move");

    // The zero-rate par redemption stays fixed in USD. The short half
    // lot converts first at 1/2 then at 3/8 EUR per USD. The EUR gain is
    // exactly one sixteenth of par. A binary64 sizing step loses USD 0.50.
    let par = Money::from((10_000_000_000_000_001_i64, Currency::USD));
    let native = Money::from_decimal_str("-5000000000000000.5", Currency::USD).unwrap();
    let opening = Money::from_decimal_str("-2500000000000000.25", Currency::EUR).unwrap();
    let closing = Money::from_decimal_str("-1875000000000000.1875", Currency::EUR).unwrap();
    let gain = Money::from_decimal_str("625000000000000.0625", Currency::EUR).unwrap();
    let evidence = &item.reconciliation;
    let lot = &evidence.holdings[0];
    assert_eq!(lot.opening.unit_value, par);
    assert_eq!(lot.stressed.unit_value, par);
    assert_eq!(lot.opening.value_native, native);
    assert_eq!(lot.stressed.value_native, native);
    assert_eq!(lot.opening.fx_rate, Some(0.5));
    assert_eq!(lot.stressed.fx_rate, Some(0.375));
    assert_eq!(lot.opening.value_base, opening);
    assert_eq!(lot.stressed.value_base, closing);
    assert_eq!(item.pnl.base_value, opening);
    assert_eq!(evidence.stressed_value, closing);
    assert_eq!(item.pnl.total, gain);
    assert_eq!(item.pnl.by_position["SHORT"], gain);
    assert_eq!(evidence.holding_subtotal, gain);
    assert_eq!(evidence.difference, Money::zero(Currency::EUR));

    let doc = serde_json::to_value(&item).expect("signed FX item");
    for path in [
        "/reconciliation/holdings/0/opening/fx_rate",
        "/reconciliation/holdings/0/stressed/fx_rate",
    ] {
        let mut bad = doc.clone();
        *bad.pointer_mut(path).expect("reported FX quote") = serde_json::json!(2.0);
        serde_json::from_value::<ScenarioPnlBatchItem>(bad)
            .expect_err("inconsistent FX must not reconcile");
    }
}

#[test]
fn apply_scenario_and_revalue_succeeds() {
    let as_of = base_date();
    let end_date = as_of + Duration::days(30);

    let dep = Deposit::builder()
        .id("D".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(end_date)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let pos = Position::new("P", "E", "D", Arc::new(dep), 1.0, PositionUnit::Units).unwrap();
    let portfolio = Portfolio::builder("PF")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E"))
        .position(pos)
        .build()
        .unwrap();

    let market = market_with_usd();
    let config = FinstackConfig::default();

    // Get base valuation first
    let base_valuation = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &config,
        &Default::default(),
    )
    .unwrap();

    let scenario = ScenarioSpec {
        id: "s".to_string(),
        name: Some("s".to_string()),
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD".into(),
            discount_curve_id: None,
            bp: 10.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let finstack_quant_portfolio::scenarios::ScenarioRevalueView {
        valuation: shocked_valuation,
        report,
    } = apply_scenario_and_revalue(&portfolio, &scenario, &market, &config, None).unwrap();
    assert!(report.operations_applied > 0);

    // Verify the shocked valuation differs from base
    // +10bp shift should change deposit value slightly
    let base_total = base_valuation.total_base_currency.amount();
    let shocked_total = shocked_valuation.total_base_currency.amount();

    // Hand value. The deposit repays 1M · (1 + 4.5% · 30/360) = 1,003,750 in
    // 30 days; t = 30/365 on the curve's act/365F clock. The curve is flat at
    // DF = 1, and +10bp multiplies DF(t) by exp(−0.001 t), so the P&L is
    // 1,003,750 · (exp(−0.001 · 30/365) − 1) ≈ −82.495 USD: a loss, since a
    // long deposit loses value when rates rise.
    assert!((base_total - 1_003_750.0).abs() < 1e-6);
    assert!((shocked_total - 1_003_667.503390318).abs() < 1e-6);
}

/// End-to-end scenario P&L across a two-entity book: the drill-down must foot
/// to the headline, and the headline must agree with an independently computed
/// stressed-minus-base total.
#[test]
fn scenario_pnl_reconciles_end_to_end() {
    let as_of = base_date();

    let build_deposit = |id: &str, notional: f64, days: i64| {
        Deposit::builder()
            .id(id.into())
            .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
            .start_date(as_of)
            .maturity(as_of + Duration::days(days))
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .discount_curve_id("USD".into())
            .fixed_rate_opt(Some(
                rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
            ))
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .unwrap()
    };

    let pos_a = Position::new(
        "P_A",
        "E_A",
        "D_A",
        Arc::new(build_deposit("D_A", 1_000_000.0, 30)),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let pos_b = Position::new(
        "P_B",
        "E_B",
        "D_B",
        Arc::new(build_deposit("D_B", 2_500_000.0, 180)),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();

    let portfolio = Portfolio::builder("PF")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E_A"))
        .entity(Entity::new("E_B"))
        .position(pos_a)
        .position(pos_b)
        .build()
        .unwrap();

    let market = market_with_usd();
    let config = FinstackConfig::default();

    let scenario = ScenarioSpec {
        id: "pnl".to_string(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD".into(),
            discount_curve_id: None,
            bp: 100.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let ScenarioPnlBatchItem { pnl, report, .. } =
        one_scenario_pnl(&portfolio, &scenario, &market, &config).unwrap();

    assert!(report.operations_applied > 0);
    assert_eq!(pnl.by_position.len(), 2);
    assert_eq!(pnl.total.currency(), Currency::USD);

    // ACT/360 payoffs discounted ACT/365F at 1%, in USD.
    assert!((pnl.by_position["P_A"].amount() + 824.661051773).abs() < 1e-6);
    assert!((pnl.by_position["P_B"].amount() + 12575.131724109).abs() < 1e-6);
    assert!((pnl.total.amount() + 13399.792775882).abs() < 1e-6);
    let base = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &config,
        &Default::default(),
    )
    .unwrap();
    let finstack_quant_portfolio::scenarios::ScenarioRevalueView {
        valuation: stressed,
        report: _,
    } = apply_scenario_and_revalue(&portfolio, &scenario, &market, &config, None).unwrap();
    assert!((base.total_base_currency.amount() - 3560000.0).abs() < 1e-6);
    assert!((stressed.total_base_currency.amount() - 3546600.207224118).abs() < 1e-6);
}

/// A scenario with no operations must produce exactly zero P&L in every
/// position and in the total — the deterministic-baseline check.
#[test]
fn scenario_pnl_no_op_scenario_is_flat() {
    let as_of = base_date();

    let dep = Deposit::builder()
        .id("D".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(as_of + Duration::days(90))
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let pos = Position::new("P", "E", "D", Arc::new(dep), 1.0, PositionUnit::Units).unwrap();
    let portfolio = Portfolio::builder("PF")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E"))
        .position(pos)
        .build()
        .unwrap();

    let scenario = ScenarioSpec {
        id: "noop".to_string(),
        name: None,
        description: None,
        operations: vec![],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let ScenarioPnlBatchItem {
        pnl,
        report: _report,
        ..
    } = one_scenario_pnl(
        &portfolio,
        &scenario,
        &market_with_usd(),
        &FinstackConfig::default(),
    )
    .unwrap();

    assert_eq!(pnl.total.amount(), 0.0);
    for (position_id, delta) in &pnl.by_position {
        assert_eq!(delta.amount(), 0.0, "position '{position_id}' must be flat");
    }

    let shock = ScenarioSpec {
        id: "shock".to_string(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD".into(),
            discount_curve_id: None,
            bp: 25.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let market = market_with_usd();
    let config = FinstackConfig::default();
    let batch = scenario_pnl(&portfolio, &[scenario, shock.clone()], &market, &config)
        .expect("scenario batch");
    let ScenarioPnlBatchItem {
        pnl: standalone, ..
    } = one_scenario_pnl(&portfolio, &shock, &market, &config).expect("standalone scenario");

    assert_eq!(
        batch
            .iter()
            .map(|item| item.scenario_id.as_str())
            .collect::<Vec<_>>(),
        vec!["noop", "shock"],
    );
    assert_eq!(batch[0].pnl.total.amount(), 0.0);
    assert!(
        (batch[1].pnl.total.amount() - standalone.total.amount()).abs() < 1e-10,
        "batched and standalone P&L must match"
    );
}

#[test]
fn scenario_batch_reports_earliest_error_across_application_and_valuation_phases() {
    // A 100% loss is a valid scenario operation. A zero spot cannot be priced by the option model.
    let as_of = date!(2025 - 01 - 02);
    let portfolio = Portfolio::builder("ERROR_ORDER_PORTFOLIO")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENTITY"))
        .position(
            Position::new(
                "ERROR_ORDER_POSITION",
                "ENTITY",
                "OPTION",
                Arc::new(crate::aggregation_metrics::spx_call()),
                1.0,
                PositionUnit::Units,
            )
            .expect("valid error-order position"),
        )
        .build()
        .expect("valid error-order portfolio");
    let market = crate::factor_model_engines::equity_vol_market(as_of).unwrap();
    let scenarios = vec![
        ScenarioSpec {
            id: "earlier_valuation_error".to_string(),
            name: None,
            description: None,
            operations: vec![OperationSpec::EquityPricePct {
                ids: vec!["EQUITY-SPOT".to_string()],
                pct: -100.0,
            }],
            priority: 0,
            template_lineage: Vec::new(),
            resolution_mode: Default::default(),
        },
        ScenarioSpec {
            id: "later_application_error".to_string(),
            name: None,
            description: None,
            operations: vec![OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "MISSING_CURVE".into(),
                discount_curve_id: None,
                bp: 10.0,
            }],
            priority: 0,
            template_lineage: Vec::new(),
            resolution_mode: Default::default(),
        },
    ];

    for _ in 0..8 {
        let error = scenario_pnl(&portfolio, &scenarios, &market, &FinstackConfig::default())
            .expect_err("both scenarios are configured to fail");
        let message = error.to_string();
        assert!(
            message.contains("ERROR_ORDER_POSITION"),
            "the first logical scenario error must win across phases: {message}"
        );
        assert!(
            !message.contains("MISSING_CURVE"),
            "a later application error must not mask an earlier valuation error: {message}"
        );
    }
}

#[test]
fn linked_overnight_pnl_matches_independent_revaluation_and_preserves_clean_cash() {
    use finstack_quant_portfolio::valuation::{
        PortfolioValuationOptions, RequestedMetrics, value_portfolio,
    };
    let crate::linked::LinkedBook {
        portfolio,
        opening,
        bumped,
        ..
    } = crate::linked::fixture();
    let cfg = FinstackConfig::default();
    let options = PortfolioValuationOptions {
        metrics: RequestedMetrics::Only(vec![]),
        strict_risk: true,
    };
    let prior = value_portfolio(&portfolio, &opening, &cfg, &options).expect("opening");
    let fresh = value_portfolio(&portfolio, &bumped, &cfg, &options).expect("independent shock");
    let scenario = ScenarioSpec {
        id: "OIS-UP".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            bp: 10.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let item = one_scenario_pnl(&portfolio, &scenario, &opening, &cfg).expect("scenario");
    assert_eq!(item.scenario_id, "OIS-UP");
    assert!((item.pnl.total.amount() - 45_473.487_730).abs() < 1e-6);
    assert!((item.pnl.by_position["P"].amount() - 45_473.487_730).abs() < 1e-6);
    assert_eq!(
        fresh.position_values["CASH"].value_base,
        prior.position_values["CASH"].value_base
    );
    assert_eq!(
        item.pnl.by_position["CASH"],
        Money::from((0_i64, Currency::USD))
    );
    assert!(item.pnl.by_position.keys().eq(prior.position_values.keys()));
}

/// Single-position USD portfolio used by the scenario-P&L tests.
fn single_position_portfolio() -> Portfolio {
    let as_of = date!(2024 - 01 - 01);

    let deposit = Deposit::builder()
        .id("DEP_1M".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .start_date(as_of)
        .maturity(date!(2024 - 02 - 01))
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("test should succeed");

    let position = Position::new(
        "POS_001",
        "ENTITY_A",
        "DEP_1M",
        Arc::new(deposit),
        1.0,
        PositionUnit::Units,
    )
    .expect("test should succeed");

    Portfolio::builder("TEST")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .expect("test should succeed")
}

fn scenario_with(operations: Vec<OperationSpec>) -> ScenarioSpec {
    ScenarioSpec {
        id: "pnl_scenario".to_string(),
        name: None,
        description: None,
        operations,
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    }
}

#[test]
fn no_op_preserves_pv_and_has_zero_scenario_pnl() {
    let portfolio = single_position_portfolio();
    let market = market_with_usd();
    let config = FinstackConfig::default();
    let scenario = scenario_with(Vec::new());

    let base = finstack_quant_portfolio::valuation::value_portfolio(
        &portfolio,
        &market,
        &config,
        &Default::default(),
    )
    .expect("base valuation");
    let direct = apply_scenario_and_revalue(&portfolio, &scenario, &market, &config, None)
        .expect("no-op revaluation");
    assert_eq!(direct.report.operations_applied, 0);
    assert_eq!(
        direct.valuation.total_base_currency,
        base.total_base_currency
    );
    assert_eq!(direct.valuation.position_values.len(), 1);
    assert_eq!(
        direct.valuation.position_values["POS_001"].value_base,
        base.position_values["POS_001"].value_base
    );

    let item = one_scenario_pnl(&portfolio, &scenario, &market, &config).expect("no-op P&L");
    assert_eq!(item.report.operations_applied, 0);
    assert_eq!(item.pnl.total, Money::zero(Currency::USD));
    assert_eq!(item.pnl.by_position.len(), 1);
    assert_eq!(item.pnl.by_position["POS_001"], Money::zero(Currency::USD));
}

#[test]
fn scenario_batch_values_the_base_once_and_reuses_no_op_children() {
    let probe = crate::evaluation_plan::Probe::default();
    let instrument = crate::evaluation_plan::watch(
        crate::test_optimization_fixes::share("COUNTING_PV", 100.),
        &probe,
    );
    let position = Position::new(
        "POS_COUNT",
        "ENTITY_A",
        "COUNTING_PV",
        instrument,
        1.0,
        PositionUnit::Units,
    )
    .expect("counting position");
    let portfolio = Portfolio::builder("COUNTING_SCENARIO_BATCH")
        .base_currency(Currency::USD)
        .as_of(date!(2024 - 01 - 01))
        .entity(Entity::new("ENTITY_A"))
        .position(position)
        .build()
        .expect("counting portfolio");
    let scenarios: Vec<ScenarioSpec> = (0..10)
        .map(|index| ScenarioSpec {
            id: format!("NO_OP_{index}"),
            name: None,
            description: None,
            operations: Vec::new(),
            priority: 0,
            template_lineage: Vec::new(),
            resolution_mode: Default::default(),
        })
        .collect();

    let results = scenario_pnl(
        &portfolio,
        &scenarios,
        &market_with_usd(),
        &FinstackConfig::default(),
    )
    .expect("no-op batch");

    assert_eq!(results.len(), scenarios.len());
    assert_eq!(
        probe.pv_only_calls.load(Ordering::SeqCst),
        1,
        "the shared base should be the only PV call for no-op children"
    );
    assert!(results.iter().all(|item| item.pnl.total.amount() == 0.0));
}

#[test]
fn scenario_pnl_by_position_reconciles_to_total() {
    let portfolio = single_position_portfolio();
    let market = market_with_usd();
    let config = FinstackConfig::default();

    let scenario = scenario_with(vec![OperationSpec::CurveParallelBp {
        curve_kind: CurveKind::Discount,
        curve_id: "USD".into(),
        discount_curve_id: None,
        bp: 50.0,
    }]);

    let ScenarioPnlBatchItem { pnl, report, .. } =
        one_scenario_pnl(&portfolio, &scenario, &market, &config).expect("test should succeed");

    assert!(report.operations_applied > 0);

    // 31 days, USD 1,003,875 maturity, +50 bp ACT/365F discounting.
    assert!((pnl.by_position["POS_001"].amount() + 426.2125785954).abs() < 1e-6);
    assert!((pnl.total.amount() + 426.2125785954).abs() < 1e-6);
}

#[test]
fn scenario_pnl_serializes_for_binding_surfaces() {
    let portfolio = single_position_portfolio();
    let market = market_with_usd();

    let view = one_scenario_pnl(
        &portfolio,
        &scenario_with(vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD".into(),
            discount_curve_id: None,
            bp: 25.0,
        }]),
        &market,
        &FinstackConfig::default(),
    )
    .expect("test should succeed");

    let json = serde_json::to_string(&view).expect("view must serialize");
    assert!(json.contains("\"pnl\""), "missing pnl key: {json}");
    assert!(json.contains("\"report\""), "missing report key: {json}");
    assert!(
        json.contains("\"by_position\""),
        "missing by_position key: {json}"
    );

    // The ladder round-trips so Python/WASM callers can rehydrate it.
    let reparsed: ScenarioPnl =
        serde_json::from_str(&serde_json::to_string(&view.pnl).expect("pnl serializes"))
            .expect("pnl round-trips");
    assert_eq!(reparsed.by_position.len(), view.pnl.by_position.len());
    assert_eq!(reparsed.total.amount(), view.pnl.total.amount());
}

/// A batch of scenario P&L becomes a position-major historical risk source,
/// and each result carries the unstressed value its return is measured on.
#[test]
fn scenario_pnl_batch_feeds_a_historical_risk_source() {
    use finstack_quant_factor::risk::PositionRiskSource;
    use finstack_quant_portfolio::scenarios::historical_risk_source;
    use finstack_quant_portfolio::types::PositionId;

    let as_of = base_date();
    let dep = Deposit::builder()
        .id("D".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(as_of + Duration::days(30))
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();
    let pos = Position::new("P", "E", "D", Arc::new(dep), 1.0, PositionUnit::Units).unwrap();
    let portfolio = Portfolio::builder("PF")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E"))
        .position(pos)
        .build()
        .unwrap();
    let shift = |id: &str, bp: f64| ScenarioSpec {
        id: id.to_string(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD".into(),
            discount_curve_id: None,
            bp,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let batch = scenario_pnl(
        &portfolio,
        &[shift("up", 10.0), shift("flat", 0.0)],
        &market_with_usd(),
        &FinstackConfig::default(),
    )
    .unwrap();

    // Hand value: the deposit repays 1M x (1 + 4.5% x 30/360) = 1,003,750 on a
    // flat DF = 1 curve.
    assert!((batch[0].pnl.base_value.amount() - 1_003_750.0).abs() < 1e-6);
    let up = batch[0].pnl.total.amount();
    assert!(up < 0.0);
    assert_eq!(
        batch[0].pnl.total_return().unwrap(),
        up / batch[0].pnl.base_value.amount()
    );

    let source = historical_risk_source(&batch, &[PositionId::new("P")]).unwrap();
    let PositionRiskSource::Historical { pnls, scenario_ids } = source else {
        panic!("a scenario batch gives a historical source");
    };
    assert_eq!(pnls, vec![vec![up, batch[1].pnl.by_position["P"].amount()]]);
    assert_eq!(
        scenario_ids,
        Some(vec!["up".to_string(), "flat".to_string()])
    );

    let missing = historical_risk_source(&batch, &[PositionId::new("NOT-HELD")])
        .expect_err("a position outside the batch is an error, not zero");
    assert!(missing.to_string().contains("NOT-HELD"), "{missing}");
    assert!(historical_risk_source(&[], &[PositionId::new("P")]).is_err());
}

#[test]
fn deterministic_portfolio_rejects_a_stochastic_default_correlation_action() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_models::credit::pool::{PoolGranularity, StochasticDefaultSpec};
    use finstack_quant_valuations::instruments::fixed_income::structured_credit::StructuredCredit;

    let as_of = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).unwrap())
        .unwrap();
    let mut deal = StructuredCredit::example().unwrap();
    deal.instrument_pricing_overrides
        .model_config
        .structured_credit_pool_granularity = Some(PoolGranularity::PerName);
    deal.credit_model.stochastic_default_spec =
        Some(StochasticDefaultSpec::gaussian_copula(0.02, 0.20));
    let position = Position::new(
        "LOT",
        "E",
        "CLO-EXAMPLE",
        Arc::new(deal),
        1.0,
        PositionUnit::Units,
    )
    .unwrap();
    let portfolio = Portfolio::builder("PF")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E"))
        .position(position)
        .build()
        .unwrap();
    let scenario = scenario_with(vec![OperationSpec::AssetCorrelationPts {
        instrument_ids: vec!["CLO-EXAMPLE".into()],
        delta_pts: 0.05,
    }]);
    let error = apply_scenario_and_revalue(
        &portfolio,
        &scenario,
        &market,
        &FinstackConfig::default(),
        None,
    )
    .expect_err("the portfolio route discounts deterministic waterfall cash flows");
    assert!(
        error
            .to_string()
            .contains("requires structured_credit_stochastic revaluation"),
        "{error}"
    );
}
