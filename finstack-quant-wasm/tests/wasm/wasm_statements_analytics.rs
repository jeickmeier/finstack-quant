//! wasm-bindgen-test suite for `api::statements_analytics`.
//!
//! Covers goal_seek, backtest_forecast, and pl_summary_report_text which use JsValue.

#![cfg(target_arch = "wasm32")]

use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_wasm::api::statements_analytics::*;
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

fn test_model_json() -> String {
    use finstack_quant_core::dates::PeriodId;
    use finstack_quant_statements::builder::ModelBuilder;
    use finstack_quant_statements::types::AmountOrScalar;

    let q1 = PeriodId::quarter(2024, 1).expect("valid period fixture");
    let q2 = PeriodId::quarter(2024, 2).expect("valid period fixture");
    let model = {
        let mut model_builder = ModelBuilder::new("test_model");
        model_builder.source_snapshot("forecast-basis");
        model_builder.periods("2024Q1..Q2", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (q1, AmountOrScalar::scalar(100_000.0)),
                (q2, AmountOrScalar::scalar(110_000.0)),
            ],
        );
        model_builder.value(
            "cogs",
            &[
                (q1, AmountOrScalar::scalar(40_000.0)),
                (q2, AmountOrScalar::scalar(44_000.0)),
            ],
        );
        model_builder
            .compute("gross_profit", "revenue - cogs")
            .unwrap();
        model_builder.build().unwrap()
    };
    serde_json::to_string(&model).unwrap()
}

fn evaluated_results_json() -> String {
    let model_json = test_model_json();
    let model: finstack_quant_statements::types::FinancialModelSpec =
        serde_json::from_str(&model_json).unwrap();
    let mut evaluator = finstack_quant_statements::evaluator::Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();
    serde_json::to_string(&results).unwrap()
}

#[wasm_bindgen_test]
fn goal_seek_finds_revenue_for_target_gross_profit() {
    let model_json = test_model_json();
    let spec = serde_json::json!({
        "target": { "kind": "cell", "node": "gross_profit", "period": "2024Q1" },
        "driver": { "kind": "cell", "node": "revenue", "period": "2024Q1" },
        "target_value": 80_000.0,
        "target_tolerance": 1e-7,
        "driver_tolerance": 1e-10,
        "max_iterations": 100,
        "as_of": "2023-12-31",
        "observed_through": "2023-12-31",
        "update_model": true,
        "search": { "kind": "bracket", "lower": 50_000.0, "upper": 200_000.0 },
    });
    let result = goal_seek(
        JsValue::from(&model_json),
        JsValue::from(spec.to_string()),
        None,
    )
    .unwrap();
    let obj: serde_json::Value = serde_wasm_bindgen::from_value(result).unwrap();
    let solved = obj["solved_value"].as_f64().unwrap();
    // Gross profit target 80k, fixed costs 40k. Use the configured
    // absolute solver tolerance on the driver and the re-evaluated cells.
    assert!((solved - 120_000.0).abs() <= 1e-7);
    assert!((obj["achieved_value"].as_f64().unwrap() - 80_000.0).abs() <= 1e-7);
    let updated: finstack_quant_statements::types::FinancialModelSpec =
        serde_json::from_value(obj["model"].clone()).unwrap();
    let result = finstack_quant_statements::evaluator::Evaluator::new()
        .evaluate(&updated)
        .unwrap();
    let q1 = finstack_quant_core::dates::PeriodId::quarter(2024, 1).unwrap();
    assert!((result.get("revenue", &q1).unwrap() - 120_000.0).abs() <= 1e-7);
    assert!((result.get("gross_profit", &q1).unwrap() - 80_000.0).abs() <= 1e-7);
    // The updated model is the `FinancialModelSpec` object, not a JSON string.
    assert!(obj["model"].is_object());
    assert!(obj.get("updated_model_json").is_none());
}

#[wasm_bindgen_test]
fn backtest_forecast_returns_metrics() {
    let actual = crate::js_object(&vec![100.0, 200.0, 300.0, 400.0]);
    let forecast = crate::js_object(&vec![110.0, 190.0, 310.0, 390.0]);
    let result = backtest_forecast(actual, forecast).unwrap();
    let obj: serde_json::Value = serde_wasm_bindgen::from_value(result).unwrap();
    // All four absolute errors are 10. MAPE in percentage points is
    // the mean of 10, 5, 3 1/3 and 2.5. Allow binary64 rounding.
    assert_eq!(obj["mae"].as_f64().unwrap(), 10.0);
    assert!((obj["mape"].as_f64().unwrap() - 5.208333333333333).abs() < 1e-12);
    assert_eq!(obj["rmse"].as_f64().unwrap(), 10.0);
    assert_eq!(obj["n"].as_u64().unwrap(), 4);
}

#[wasm_bindgen_test]
fn generate_tornado_entries_returns_structured_array() {
    let result = run_sensitivity(
        JsValue::from(&test_model_json()),
        JsValue::from(r#"{"mode":"tornado","parameters":[{"target":{"kind":"cell","node_id":"revenue","period_id":"2024Q1"},"base_value":100000.0,"perturbations":[90000.0,110000.0]}],"target_metrics":["revenue"]}"#),
        None,
        None,
        None,
    )
        .unwrap();
    let result: serde_json::Value = serde_wasm_bindgen::from_value(result).unwrap();
    let entries = generate_tornado_entries(
        JsValue::from(&serde_json::to_string(&result).unwrap()),
        JsValue::from("revenue"),
        JsValue::from("2024Q1"),
    )
    .unwrap();
    let entries: Vec<finstack_quant_statements_analytics::analysis::TornadoEntry> =
        serde_wasm_bindgen::from_value(entries).unwrap();

    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].parameter_id, "revenue@2024Q1");
}

#[wasm_bindgen_test]
fn compute_multiple_uses_canonical_company_metric_fields() {
    let metrics = serde_json::json!({
        "id": "subject",
        "enterprise_value": 8_500.0,
        "ebitda": 1_000.0,
        "revenue": null,
        "custom": { "custom_signal": 3.0 }
    });
    let result = compute_multiple(crate::js_object(&metrics), JsValue::from("ev_ebitda"))
        .unwrap()
        .expect("ev_ebitda multiple is defined");
    let multiple: f64 = serde_wasm_bindgen::from_value(result).unwrap();
    assert!((multiple - 8.5).abs() < 1e-12);

    let untyped_metrics = serde_json::json!({
        "id": "subject",
        "enterprise_value": 8_500.0,
        "ebitda": 1_000.0,
        "custom_signal": 3.0
    });
    assert!(
        compute_multiple(
            crate::js_object(&untyped_metrics),
            JsValue::from("ev_ebitda")
        )
        .is_err()
    );
}

#[wasm_bindgen_test]
fn scoring_accepts_one_optional_predictor_and_rejects_vectors() {
    use finstack_quant_statements_analytics::analysis::{CompanyMetrics, PeerSet, PeriodBasis};
    use serde_json::json;
    let mut subject = CompanyMetrics::new("subject");
    subject.oas_bp = Some(250.0);
    subject.leverage = Some(2.0);
    // Regression scoring requires positive peer residual dispersion, so the
    // middle spread deliberately differs from a perfect leverage/spread line.
    let peers = [(1.0, 100.0), (2.0, 210.0), (3.0, 300.0)].map(|(x, spread)| {
        let mut peer = CompanyMetrics::new(format!("peer-{x}"));
        peer.oas_bp = Some(spread);
        peer.leverage = Some(x);
        peer
    });
    let peers = PeerSet::new(subject, peers.to_vec(), PeriodBasis::Ltm).unwrap();
    // Peer spread mean 203 1/3 bp. Univariate sample SD is 100.16653 bp.
    // OLS slope 100, intercept 3 1/3, sample residual SD 5.77350 bp.
    // The tolerance covers the least-squares solve in binary64.
    for (predictor, expected) in [
        (json!(null), 0.4658908279478052),
        (json!({"named": "leverage"}), 8.08290376865476),
    ] {
        let dimensions = json!([{
            "label": "spread", "y_extractor": {"named": "oas_bp"},
            "x_extractor": predictor, "weight": 1.0
        }]);
        let result = score_relative_value(
            crate::js_object(&peers),
            js_sys::JSON::parse(&dimensions.to_string()).expect("dimensions"),
        )
        .expect("supported predictor shape");
        let result: serde_json::Value = serde_wasm_bindgen::from_value(result).expect("score");
        assert!((result["composite_score"].as_f64().expect("score") - expected).abs() < 1e-11);
    }
    let dimensions = json!([{
        "label": "spread", "y_extractor": {"named": "oas_bp"},
        "x_extractors": [{"named": "leverage"}], "weight": 1.0
    }]);
    assert!(
        score_relative_value(
            crate::js_object(&peers),
            js_sys::JSON::parse(&dimensions.to_string()).expect("dimensions"),
        )
        .is_err()
    );
}

#[wasm_bindgen_test]
fn run_checks_returns_structured_report() {
    let spec = serde_json::json!({
        "name": "formula suite",
        "builtin_checks": [],
        "formula_checks": [{
            "id": "revenue_positive",
            "name": "Revenue must be positive",
            "category": "internal_consistency",
            "severity": "error",
            "mode": "predicate",
            "scope": "all_periods",
            "formula": "revenue > 0",
            "message_template": "Revenue not positive in {period}",
            "tolerance": null
        }]
    });

    let value = run_checks(
        JsValue::from(&test_model_json()),
        JsValue::from_str("full_snapshot"),
        JsValue::from(&spec.to_string()),
        None,
    )
    .unwrap();
    let report: serde_json::Value = serde_wasm_bindgen::from_value(value).unwrap();

    assert!(report.is_object());
    assert_eq!(report["results"][0]["check_id"], "revenue_positive");
    assert_eq!(report["summary"]["failed"], 0);
}

#[wasm_bindgen_test]
fn pl_summary_report_text_returns_text() {
    let results_json = evaluated_results_json();
    let line_items: JsValue = crate::js_object(&vec![
        "revenue".to_string(),
        "cogs".to_string(),
        "gross_profit".to_string(),
    ]);
    let periods: JsValue = crate::js_object(&vec!["2024Q1".to_string()]);
    let text = pl_summary_report_text(JsValue::from(&results_json), line_items, periods).unwrap();
    assert!(!text.is_empty());
}

#[wasm_bindgen_test]
fn regression_rejects_constant_predictor_and_unequal_lengths() {
    let x = crate::js_object(&vec![1.0, 1.0, 1.0]);
    let y = crate::js_object(&vec![2.0, 4.0, 6.0]);
    assert!(
        regression_fair_value(x, y.clone(), JsValue::from(2.0), JsValue::from(6.0))
            .unwrap()
            .is_none()
    );
    let x = crate::js_object(&vec![1.0, 2.0, 3.0, 4.0]);
    assert!(
        regression_fair_value(x, y, JsValue::from(2.0), JsValue::from(6.0))
            .unwrap()
            .is_none()
    );
}

#[wasm_bindgen_test]
fn monetary_goal_seek_returns_a_valid_updated_model() {
    use finstack_quant_core::{currency::Currency, dates::PeriodId};
    use finstack_quant_statements::{builder::ModelBuilder, types::AmountOrScalar};
    let period = PeriodId::annual(2025).expect("valid annual period");
    let model = {
        let mut model_builder = ModelBuilder::new("monetary-goal");
        model_builder.source_snapshot("forecast-basis");
        model_builder.periods("2025..2025", None).unwrap();
        model_builder.value(
            "revenue",
            &[(
                period,
                AmountOrScalar::amount(100.0, Currency::USD).unwrap(),
            )],
        );
        model_builder.compute("profit", "revenue * 0.5").unwrap();
        model_builder.build().unwrap()
    };
    let json = serde_json::to_string(&model).unwrap();
    let spec = serde_json::json!({
        "target": { "kind": "cell", "node": "profit", "period": "2025" },
        "driver": { "kind": "cell", "node": "revenue", "period": "2025" },
        "target_value": {"amount":"60","currency":"USD"},
        "target_tolerance": {"amount":"0.0000001","currency":"USD"},
        "driver_tolerance": 1e-10,
        "max_iterations": 100,
        "as_of": "2024-12-31",
        "observed_through": "2024-12-31",
        "update_model": true,
        "search": { "kind": "bracket", "lower": 1.0, "upper": 200.0 },
    });
    let result = goal_seek(JsValue::from(&json), JsValue::from(spec.to_string()), None).unwrap();
    let output: serde_json::Value = serde_wasm_bindgen::from_value(result).unwrap();
    let updated = {
        let model_builder =
            ModelBuilder::from_spec(serde_json::from_value(output["model"].clone()).unwrap())
                .unwrap();
        model_builder.build().unwrap()
    };
    let results = finstack_quant_statements::evaluator::Evaluator::new()
        .evaluate(&updated)
        .unwrap();
    let revenue = results.get_money("revenue", &period).unwrap();
    assert_eq!(revenue.currency(), Currency::USD);
    assert!((revenue.amount() - 120.0).abs() < 1e-8);
}

fn evaluated_results() -> (String, String) {
    let model_json = test_model_json();
    let model: finstack_quant_statements::types::FinancialModelSpec =
        serde_json::from_str(&model_json).expect("parse");
    let mut evaluator = finstack_quant_statements::evaluator::Evaluator::new();
    let results = evaluator.evaluate(&model).expect("evaluate");
    let results_json = serde_json::to_string(&results).expect("serialize results");
    (model_json, results_json)
}

#[wasm_bindgen_test]
fn credit_assessment_rejects_results_without_requested_period() {
    let results = StatementResult::default();
    let results_json = serde_json::to_string(&results).expect("serialize results");
    let error = credit_assessment(JsValue::from(&results_json), JsValue::from("2024"))
        .expect_err("the requested period is absent");
    let message = js_sys::Reflect::get(&error, &JsValue::from_str("message"))
        .expect("error message property")
        .as_string()
        .expect("error message");
    assert!(message.contains("is not a period of the statement results"));
}

#[wasm_bindgen_test]
fn dependency_tree_returns_the_rust_tree_and_its_text() {
    let model_json = test_model_json();
    let tracer = JsDependencyTracer::new(JsValue::from(&model_json)).expect("tracer");
    let tree = tracer
        .dependency_tree(JsValue::from("gross_profit"))
        .expect("tree");
    let tree: finstack_quant_statements_analytics::analysis::DependencyTree =
        serde_wasm_bindgen::from_value(tree).expect("DependencyTree shape");
    assert_eq!(tree.node_id, "gross_profit");
    assert_eq!(tree.children.len(), 2);
    let text = tracer
        .dependency_tree_text(JsValue::from("gross_profit"))
        .expect("text");
    assert_eq!(
        text,
        finstack_quant_statements_analytics::analysis::render_tree_ascii(&tree)
    );
    assert!(text.contains("├── "), "{text}");
}

#[wasm_bindgen_test]
fn explain_formula_text_succeeds() {
    let (model_json, results_json) = evaluated_results();
    let explanation = explain_formula_text(
        JsValue::from(&model_json),
        JsValue::from(&results_json),
        JsValue::from("gross_profit"),
        JsValue::from("2024Q1"),
    )
    .expect("explain");
    assert!(!explanation.is_empty());
}

#[wasm_bindgen_test]
fn credit_assessment_formats_the_computed_point() {
    let (_, results_json) = evaluated_results();
    let assessment = credit_assessment(JsValue::from(&results_json), JsValue::from("2024Q1"))
        .expect("assessment");
    let text = credit_assessment_to_text(assessment).expect("formatted assessment");
    assert!(text.starts_with("Credit Assessment as of 2024Q1"));
}
