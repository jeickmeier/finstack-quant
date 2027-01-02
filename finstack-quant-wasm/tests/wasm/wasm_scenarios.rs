//! wasm-bindgen-test suite for `api::scenarios`.
//!
//! Covers built-in template metadata and scenario application with optional
//! model inputs, returning JsValue.

#![cfg(target_arch = "wasm32")]

use finstack_quant_wasm::api::scenarios::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

fn empty_market_json() -> String {
    let ctx = finstack_quant_core::market_data::context::MarketContext::new();
    serde_json::to_string(&ctx).unwrap()
}

/// A model with one period and one empty node: the smallest model that passes the
/// Rust `FinancialModelSpec::from_json` validation `applyScenario` applies.
fn empty_model_json() -> String {
    let periods = finstack_quant_core::dates::build_periods("2024Q1..Q1", None)
        .unwrap()
        .into_periods();
    let mut model = finstack_quant_statements::types::FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            periods,
        )
        .expect("valid period plan"),
    );
    let mut placeholder = finstack_quant_statements::types::NodeSpec::new(
        "placeholder",
        finstack_quant_statements::types::NodeType::Value,
    );
    placeholder.value_type = Some(finstack_quant_statements::types::NodeValueType::Scalar);
    model.nodes.insert(placeholder.node_id.clone(), placeholder);
    serde_json::to_string(&model).unwrap()
}

fn built_scenario_json(resolution_mode: Option<String>) -> String {
    let value = parse_scenario_spec(JsValue::from(
        serde_json::json!({
            "id": "test",
            "operations": [],
            "resolution_mode": resolution_mode.unwrap_or_else(|| "most_specific_wins".into()),
        })
        .to_string(),
    ))
    .unwrap();
    // Use the public object reader and bounded Rust loader. Direct
    // serde_wasm_bindgen decoding has no raw JSON token stream.
    let text = finstack_quant_wasm::utils::input::json_text(&value, "scenarioJson")
        .expect("lossless scenario object");
    let spec = finstack_quant_scenarios::ScenarioSpec::from_json(&text).expect("typed scenario");
    serde_json::to_string(&spec).unwrap()
}

#[wasm_bindgen_test]
fn lists_builtin_template_metadata_with_components() {
    let result = list_builtin_template_metadata().unwrap();
    let templates: Vec<finstack_quant_scenarios::TemplateMetadata> =
        serde_wasm_bindgen::from_value(result).unwrap();
    let gfc = templates.iter().find(|template| template.id == "gfc_2008");
    assert!(gfc.is_some_and(|template| template.components.len() == 5));
}

#[wasm_bindgen_test]
fn apply_scenario_with_model_empty_spec() {
    let scenario = built_scenario_json(None);
    let market = empty_market_json();
    let model = empty_model_json();
    let result = apply_scenario(
        JsValue::from(&scenario),
        JsValue::from(&market),
        JsValue::from("2024-01-15"),
        Some(JsValue::from(&model)),
        None,
        None,
        None,
    )
    .unwrap();
    let obj: serde_json::Value = serde_wasm_bindgen::from_value(result).unwrap();
    assert!(
        obj["market"].is_object(),
        "market should be a nested object"
    );
    assert!(obj["model"].is_object(), "model should be a nested object");
    assert_eq!(obj["report"]["operations_applied"].as_u64().unwrap(), 0);
}

#[wasm_bindgen_test]
fn apply_scenario_rejects_a_model_without_periods() {
    let model = finstack_quant_statements::types::FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );
    let err = apply_scenario(
        JsValue::from(&built_scenario_json(None)),
        JsValue::from(&empty_market_json()),
        JsValue::from("2024-01-15"),
        Some(JsValue::from(&serde_json::to_string(&model).unwrap())),
        None,
        None,
        None,
    )
    .expect_err("applyScenario validates the model like Python apply_scenario");
    let message = js_sys::Reflect::get(&err, &JsValue::from("message"))
        .unwrap()
        .as_string()
        .unwrap();
    assert!(message.contains("at least one period"), "{message}");
}

#[wasm_bindgen_test]
fn apply_scenario_without_model_empty_spec() {
    let scenario = built_scenario_json(None);
    let market = empty_market_json();
    let result = apply_scenario(
        JsValue::from(&scenario),
        JsValue::from(&market),
        JsValue::from("2024-06-01"),
        None,
        None,
        None,
        None,
    )
    .unwrap();
    let obj: serde_json::Value = serde_wasm_bindgen::from_value(result).unwrap();
    assert!(
        obj["market"].is_object(),
        "market should be a nested object"
    );
    assert!(obj["model"].is_null(), "no model was supplied");
    assert_eq!(obj["report"]["operations_applied"].as_u64().unwrap(), 0);
}

#[wasm_bindgen_test]
fn parse_scenario_spec_preserves_cumulative_resolution_mode() {
    let scenario = built_scenario_json(Some("cumulative".to_string()));
    let value: serde_json::Value = serde_json::from_str(&scenario).unwrap();
    assert_eq!(value["resolution_mode"], "cumulative");
}

#[wasm_bindgen_test]
fn parse_scenario_spec_rejects_retired_hazard_bump_mode_as_javascript_error() {
    let error = parse_scenario_spec(JsValue::from(
        serde_json::json!({
            "id": "legacy",
            "operations": [],
            "hazard_bump_mode": "first_order_shift",
        })
        .to_string(),
    ))
    .expect_err("retired hazard_bump_mode field should be rejected");
    let message: String = error
        .dyn_into::<js_sys::Error>()
        .expect("binding errors should be JavaScript Error objects")
        .message()
        .into();
    assert!(
        message.contains("unknown field") && message.contains("hazard_bump_mode"),
        "unexpected error: {message}"
    );
}

#[wasm_bindgen_test]
fn instrument_copies_are_returned_and_missing_inventory_is_rejected() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::{
        context::MarketContext, term_structures::DiscountCurve,
    };
    use finstack_quant_scenarios::{OperationSpec, ScenarioSpec};
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
    use finstack_quant_valuations::instruments::json_loader::{
        InstrumentEnvelope, instrument_json_of,
    };
    use finstack_quant_valuations::pricer::InstrumentType;
    let bond = Bond::example().unwrap();
    // Treasury DCF, 18 semiannual USD 21,250 coupons plus USD 1m
    // principal. Pay on USNY following dates and discount at 4% ACT/365F.
    let as_of = time::macros::date!(2025 - 01 - 15);
    let curve = DiscountCurve::flat("USD-TREASURY", as_of, 0.04, DayCount::Act365F).unwrap();
    let pricing_market = MarketContext::new().insert(curve).unwrap();
    let base = bond.value(&pricing_market, as_of).unwrap();
    assert!((base.amount() - 1_015_363.378_932_887_8).abs() < 1e-7);
    let inventory = serde_json::to_string(&vec![InstrumentEnvelope::new(
        instrument_json_of(&bond).unwrap(),
    )])
    .unwrap();
    let scenario = ScenarioSpec {
        id: "price".into(),
        operations: vec![
            OperationSpec::InstrumentPricePctByType {
                instrument_types: vec![InstrumentType::Bond],
                pct: -60.0,
            },
            OperationSpec::InstrumentPricePctByType {
                instrument_types: vec![InstrumentType::Bond],
                pct: -60.0,
            },
        ],
        ..Default::default()
    };
    let scenario = serde_json::to_string(&scenario).unwrap();
    assert!(
        apply_scenario(
            JsValue::from(&scenario),
            JsValue::from(&empty_market_json()),
            JsValue::from("2025-01-15"),
            None,
            None,
            None,
            None
        )
        .is_err()
    );
    for with_model in [false, true] {
        let result = if with_model {
            apply_scenario(
                JsValue::from(&scenario),
                JsValue::from(&empty_market_json()),
                JsValue::from("2025-01-15"),
                Some(JsValue::from(&empty_model_json())),
                Some(JsValue::from(inventory.clone())),
                None,
                None,
            )
        } else {
            apply_scenario(
                JsValue::from(&scenario),
                JsValue::from(&empty_market_json()),
                JsValue::from("2025-01-15"),
                None,
                Some(JsValue::from(inventory.clone())),
                None,
                None,
            )
        }
        .unwrap();
        let instruments = js_sys::Reflect::get(&result, &JsValue::from_str("instruments")).unwrap();
        let mut envelopes: Vec<InstrumentEnvelope> =
            serde_wasm_bindgen::from_value(instruments).unwrap();
        let returned = envelopes.remove(0).into_boxed().unwrap();
        let shock = returned
            .get_scenario_pricing_overrides()
            .unwrap()
            .scenario_price_shock_decimal
            .unwrap();
        // Compounded retained fraction is 16%. The wire value is a decimal shock.
        assert!((shock - (-0.84)).abs() < 1e-14);
        let shocked = returned.value(&pricing_market, as_of).unwrap();
        assert!((shocked.amount() - 162_458.140_629_262_05).abs() < 1e-7);
    }
}
