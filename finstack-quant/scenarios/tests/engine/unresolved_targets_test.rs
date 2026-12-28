//! Unresolved scenario targets (audit M6, owner decision D1): a miss on an
//! equity id or an instrument filter is one `UnresolvedTarget` warning and is
//! not counted; a padded id is rejected at validation; a statement node or a
//! rate-binding curve that does not exist is an error raised before the
//! market is touched.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, build_periods};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_scenarios::{
    CurveKind, ExecutionContext, OperationSpec, RateBindingSpec, ScenarioEngine, ScenarioSpec,
};
use finstack_quant_statements::types::{AmountOrScalar, FinancialModelSpec, NodeSpec, NodeType};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::pricer::InstrumentType;
use indexmap::IndexMap;
use time::Month;

fn as_of() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).expect("date")
}

fn spec(operations: Vec<OperationSpec>) -> ScenarioSpec {
    ScenarioSpec {
        id: "unresolved".into(),
        operations,
        ..Default::default()
    }
}

fn usd_ois() -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(as_of())
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots(vec![(0.0, 1.0), (1.0, 0.96), (5.0, 0.82)])
        .build()
        .expect("curve")
}

fn rate_model() -> FinancialModelSpec {
    let periods = build_periods("2025Q1..Q2", Some("2025Q1"))
        .expect("periods")
        .into_periods();
    let mut model = FinancialModelSpec::new(
        "rates",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            periods.clone(),
        )
        .expect("valid period plan"),
    );
    let values: IndexMap<_, _> = periods
        .iter()
        .map(|p| (p.get_id(), AmountOrScalar::Scalar(0.05)))
        .collect();
    model.nodes.insert(
        "Rate".into(),
        NodeSpec::new("Rate", NodeType::Value).with_values(values),
    );
    model
}

fn warning_json(report: &finstack_quant_scenarios::ApplicationReport) -> Vec<serde_json::Value> {
    report
        .warnings
        .iter()
        .map(|w| serde_json::to_value(w).expect("warning serializes"))
        .collect()
}

#[test]
fn padded_equity_id_fails_validation() {
    let padded = spec(vec![OperationSpec::EquityPricePct {
        ids: vec!["SPX ".into()],
        pct: -10.0,
    }]);
    assert!(padded.validate().is_err(), "'SPX ' must be rejected");
    let blank = spec(vec![OperationSpec::EquityPricePct {
        ids: vec!["   ".into()],
        pct: -10.0,
    }]);
    assert!(blank.validate().is_err(), "a blank id must be rejected");
}

/// SPX is in the market, NDX is not: SPX moves 100 -> 90 and counts once; NDX
/// is one unresolved-equity warning and is not counted.
#[test]
fn unknown_equity_is_one_unresolved_target_and_not_counted() {
    let mut market = MarketContext::new().insert_price(
        "SPX",
        MarketScalar::price(Money::new(100.0, Currency::USD).expect("money")),
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: as_of(),
    };
    let report = ScenarioEngine::default()
        .apply(
            &spec(vec![OperationSpec::EquityPricePct {
                ids: vec!["SPX".into(), "NDX".into()],
                pct: -10.0,
            }]),
            &mut ctx,
        )
        .expect("apply");
    assert_eq!(report.operations_applied, 1);
    assert_eq!(
        warning_json(&report),
        vec![serde_json::json!({
            "kind": "unresolved_target",
            "target_kind": "equity",
            "target": "NDX",
        })]
    );
}

/// A type filter that matches nothing is reported, as the attribute filter is.
#[test]
fn instrument_type_filter_matching_nothing_is_unresolved() {
    let mut market = MarketContext::new();
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(Bond::example().expect("bond"))];
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: as_of(),
    };
    let report = ScenarioEngine::default()
        .apply(
            &spec(vec![OperationSpec::InstrumentPricePctByType {
                instrument_types: vec![InstrumentType::Cds],
                pct: -5.0,
            }]),
            &mut ctx,
        )
        .expect("apply");
    assert_eq!(report.operations_applied, 0);
    let warnings = warning_json(&report);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0]["kind"], "unresolved_target");
    assert_eq!(warnings[0]["target_kind"], "instrument_types");
    assert_eq!(warnings[0]["target"], "credit_default_swap");
}

/// A curve shock followed by a forecast shock on a missing node errors, and
/// the curve shock is not committed: DF(1Y) stays 0.96.
#[test]
fn unknown_statement_node_errors_before_the_market_changes() {
    let mut market = MarketContext::new().insert(usd_ois()).expect("market");
    let mut model = rate_model();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: as_of(),
    };
    let error = ScenarioEngine::default()
        .apply(
            &spec(vec![
                OperationSpec::CurveParallelBp {
                    curve_kind: CurveKind::Discount,
                    curve_id: "USD-OIS".into(),
                    discount_curve_id: None,
                    bp: 100.0,
                },
                OperationSpec::StmtForecastPercent {
                    node_id: "Revenue".into(),
                    pct: 10.0,
                },
            ]),
            &mut ctx,
        )
        .expect_err("a missing statement node is an error");
    assert!(
        matches!(&error, finstack_quant_scenarios::Error::NodeNotFound { node_id } if node_id == "Revenue"),
        "{error:?}"
    );
    let df = market
        .get_discount("USD-OIS")
        .expect("curve")
        .df(1.0)
        .expect("df");
    assert!((df - 0.96).abs() < 1e-15, "market changed: DF(1Y) = {df}");
}

/// A rate binding to a curve absent from the market is an error; the model is
/// untouched.
#[test]
fn rate_binding_to_missing_curve_errors() {
    let binding = RateBindingSpec {
        node_id: "Rate".into(),
        curve_id: "EUR-OIS".into(),
        tenor: "1Y".into(),
        compounding: Compounding::Continuous,
        day_count: None,
    };
    let mut market = MarketContext::new().insert(usd_ois()).expect("market");
    let mut model = rate_model();
    let before = model.get_node("Rate").expect("node").values.clone();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None,
        calendar: None,
        as_of: as_of(),
    };
    let error = ScenarioEngine::default()
        .apply(
            &spec(vec![OperationSpec::RateBinding { binding }]),
            &mut ctx,
        )
        .expect_err("a binding to a missing curve is an error");
    assert!(
        matches!(&error, finstack_quant_scenarios::Error::MarketDataNotFound { id } if id == "EUR-OIS"),
        "{error:?}"
    );
    assert_eq!(model.get_node("Rate").expect("node").values, before);
}

/// m4: a statement operation without a model fails before the market changes:
/// the curve shock ahead of it is not committed (DF(1Y) stays 0.96).
#[test]
fn statement_op_without_model_errors_before_the_market_changes() {
    let mut market = MarketContext::new().insert(usd_ois()).expect("market");
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: as_of(),
    };
    let error = ScenarioEngine::default()
        .apply(
            &spec(vec![
                OperationSpec::CurveParallelBp {
                    curve_kind: CurveKind::Discount,
                    curve_id: "USD-OIS".into(),
                    discount_curve_id: None,
                    bp: 100.0,
                },
                OperationSpec::StmtForecastPercent {
                    node_id: "Revenue".into(),
                    pct: 10.0,
                },
            ]),
            &mut ctx,
        )
        .expect_err("a statement op needs a model");
    assert!(
        matches!(
            error,
            finstack_quant_scenarios::Error::MissingStatementModel { .. }
        ),
        "{error:?}"
    );
    let df = market
        .get_discount("USD-OIS")
        .expect("curve")
        .df(1.0)
        .expect("df");
    assert!((df - 0.96).abs() < 1e-15, "market changed: DF(1Y) = {df}");
}

/// m14: validation and application parse the binding tenor the same way, so a
/// padded tenor is rejected up front instead of failing after the market
/// commit.
#[test]
fn padded_rate_binding_tenor_fails_validation() {
    let binding = RateBindingSpec {
        node_id: "Rate".into(),
        curve_id: "USD-OIS".into(),
        tenor: " 1Y".into(),
        compounding: Compounding::Continuous,
        day_count: None,
    };
    let error = binding.validate().expect_err("' 1Y' must be rejected");
    assert!(
        matches!(error, finstack_quant_scenarios::Error::Validation(_)),
        "{error:?}"
    );
}
