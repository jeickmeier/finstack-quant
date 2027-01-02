//! wasm-bindgen-test suite for `api::portfolio`.
//!
//! Every portfolio computation result is a plain structured JavaScript object.
//! These tests are the only place that contract can be exercised: `JsValue`
//! cannot be constructed off `wasm32`, so the in-crate `#[cfg(test)]` modules
//! keep only the `String` / `f64` / `Option<f64>` exports.
//!
//! Each object-returning assertion goes through [`as_json`], which reads the
//! value back via `JSON.stringify`. That is the ES-`Map` regression gate: a
//! `serde_wasm_bindgen` default serializer emits ES2015 `Map`s, whose property
//! reads silently yield `undefined` and which `JSON.stringify` renders as `{}`.

#![cfg(target_arch = "wasm32")]

use finstack_quant_wasm::api::core::market_context::JsMarketContext;
use finstack_quant_wasm::api::models::factor::risk::decompose_factors;
use finstack_quant_wasm::api::portfolio::brinson::*;
use finstack_quant_wasm::api::portfolio::cashflows::*;
use finstack_quant_wasm::api::portfolio::fi_attribution::*;
use finstack_quant_wasm::api::portfolio::metrics::*;
use finstack_quant_wasm::api::portfolio::performance::*;
use finstack_quant_wasm::api::portfolio::replay::*;
use finstack_quant_wasm::api::portfolio::scenarios::*;
use finstack_quant_wasm::api::portfolio::valuation::*;
use finstack_quant_wasm::api::portfolio::*;
use finstack_quant_wasm::api::scenarios::parse_scenario_spec;
use finstack_quant_wasm::utils::materialization_to_js_error;
use wasm_bindgen::JsValue;
use wasm_bindgen_test::*;

fn portfolio_spec_json() -> String {
    r#"{"id":"test_portfolio","name":"Test","base_currency":"USD","as_of":"2024-01-15","entities":{},"positions":[]}"#.to_string()
}

fn empty_market_json() -> String {
    let ctx = finstack_quant_core::market_data::context::MarketContext::new();
    serde_json::to_string(&ctx).unwrap()
}

/// Assert a binding result is a real structured JS value and return it as
/// `serde_json::Value`.
///
/// `JSON.stringify` is the load-bearing step: an ES2015 `Map` stringifies to
/// `{}` and would fail the non-empty check below.
fn as_json(value: &JsValue) -> serde_json::Value {
    let text = js_sys::JSON::stringify(value)
        .expect("result must be JSON.stringify-able")
        .as_string()
        .expect("JSON.stringify yields a string");
    assert!(
        text.len() > 2,
        "JSON.stringify round-trip must not be empty (ES Map regression): {text}"
    );
    serde_json::from_str(&text).expect("stringified result must be valid JSON")
}

/// Read one own property directly off the JS object, proving it is not a `Map`.
fn get_f64(value: &JsValue, key: &str) -> f64 {
    js_sys::Reflect::get(value, &JsValue::from_str(key))
        .unwrap_or_else(|_| panic!("property read for {key}"))
        .as_f64()
        .unwrap_or_else(|| panic!("property {key} must be directly readable as a number"))
}

#[wasm_bindgen_test]
fn value_portfolio_returns_a_structured_object() {
    let spec = portfolio_spec_json();
    let market = empty_market_json();
    let valuation = value_portfolio(
        &JsPortfolio::from_spec(JsValue::from(&spec)).expect("portfolio"),
        &JsMarketContext::from_json(JsValue::from(&market)).expect("market"),
        Some(JsValue::from(false)),
        None,
    )
    .unwrap();
    // Direct property reads: a `Map` would give `undefined` for each of these.
    for key in ["as_of", "position_values", "total_base_currency"] {
        assert!(
            !js_sys::Reflect::get(&valuation, &JsValue::from_str(key))
                .unwrap()
                .is_undefined(),
            "valuation.{key} must be directly readable"
        );
    }
    let parsed = as_json(&valuation);
    assert_eq!(parsed["as_of"], "2024-01-15");
    assert_eq!(parsed["total_base_currency"]["currency"], "USD");

    let valuation_json = js_sys::JSON::stringify(&valuation)
        .unwrap()
        .as_string()
        .unwrap();
    let metrics = aggregate_metrics(JsValue::from(&valuation_json)).unwrap();
    assert!(as_json(&metrics).is_object());
}

#[wasm_bindgen_test]
fn aggregate_full_cashflows_returns_a_structured_object_for_an_empty_portfolio() {
    let spec = portfolio_spec_json();
    let market = empty_market_json();
    let aggregate = || {
        let result = aggregate_full_cashflows(
            &JsPortfolio::from_spec(JsValue::from(&spec)).expect("portfolio"),
            &JsMarketContext::from_json(JsValue::from(&market)).expect("market"),
            JsValue::from_str("2024-01-15"),
            JsValue::TRUE,
            None,
        )
        .unwrap();
        as_json(&result)
    };
    let parsed = aggregate();
    assert_eq!(parsed["events"], serde_json::json!([]));
    assert_eq!(parsed["by_position"], serde_json::json!({}));
    assert_eq!(parsed["by_date"], serde_json::json!({}));
    assert_eq!(parsed["position_summaries"], serde_json::json!({}));
    assert_eq!(parsed["issues"], serde_json::json!([]));
    assert_eq!(parsed, aggregate(), "empty cashflows must be deterministic");
}

#[wasm_bindgen_test]
fn brinson_fachler_reconstructs_active_return() {
    let config = serde_json::json!({
        "start": "2025-01-01",
        "end": "2025-04-01",
        "currency": "USD",
        "basis": {
            "portfolio_series_id": "PORT",
            "benchmark_series_id": "BENCH",
            "return_policy": "total_return",
            "valuation": "dirty settlement",
            "fx": "native USD",
            "fees": "net of fees"
        }
    });
    let sectors = serde_json::json!([
        {
            "sector": "A",
            "portfolio_weight": "0.60",
            "benchmark_weight": "0.40",
            "portfolio_return": 0.08,
            "benchmark_return": 0.06
        },
        {
            "sector": "B",
            "portfolio_weight": "0.40",
            "benchmark_weight": "0.60",
            "portfolio_return": 0.01,
            "benchmark_return": 0.03
        }
    ]);
    let result = brinson_fachler(
        JsValue::from(&sectors.to_string()),
        JsValue::from(&config.to_string()),
    )
    .unwrap();
    let reconstructed = get_f64(&result, "total_allocation")
        + get_f64(&result, "total_selection")
        + get_f64(&result, "total_interaction");
    assert!((reconstructed - get_f64(&result, "total_excess_return")).abs() < 1e-12);
    assert!(as_json(&result).is_object());
}

#[wasm_bindgen_test]
fn carino_link_reconstructs_compounded_active_return() {
    let basis = serde_json::json!({
        "portfolio_series_id": "PORT",
        "benchmark_series_id": "BENCH",
        "return_policy": "total_return",
        "valuation": "dirty settlement",
        "fx": "native USD",
        "fees": "net of fees"
    });
    let configs = [
        serde_json::json!({
            "start": "2025-01-01",
            "end": "2025-04-01",
            "currency": "USD",
            "basis": basis
        }),
        serde_json::json!({
            "start": "2025-04-01",
            "end": "2025-07-01",
            "currency": "USD",
            "basis": basis
        }),
    ];
    let periods = serde_json::json!([
        [
            {
                "sector": "A",
                "portfolio_weight": "0.70",
                "benchmark_weight": "0.50",
                "portfolio_return": 0.10,
                "benchmark_return": 0.06
            },
            {
                "sector": "B",
                "portfolio_weight": "0.30",
                "benchmark_weight": "0.50",
                "portfolio_return": 0.04,
                "benchmark_return": 0.05
            }
        ],
        [
            {
                "sector": "A",
                "portfolio_weight": "0.60",
                "benchmark_weight": "0.50",
                "portfolio_return": 0.02,
                "benchmark_return": 0.03
            },
            {
                "sector": "B",
                "portfolio_weight": "0.40",
                "benchmark_weight": "0.50",
                "portfolio_return": -0.01,
                "benchmark_return": 0.00
            }
        ]
    ]);
    // Raw sector periods are attributed one at a time, then Carino-linked.
    let period_results: Vec<serde_json::Value> = periods
        .as_array()
        .unwrap()
        .iter()
        .zip(configs.iter())
        .map(|(sectors, cfg)| {
            as_json(
                &brinson_fachler(
                    JsValue::from(&sectors.to_string()),
                    JsValue::from(&cfg.to_string()),
                )
                .unwrap(),
            )
        })
        .collect();
    let result = carino_link(JsValue::from(
        &serde_json::Value::from(period_results).to_string(),
    ))
    .unwrap();
    let geometric_active = get_f64(&result, "portfolio_return_compounded")
        - get_f64(&result, "benchmark_return_compounded");
    let reconstructed = get_f64(&result, "linked_allocation")
        + get_f64(&result, "linked_selection")
        + get_f64(&result, "linked_interaction");

    assert!((reconstructed - geometric_active).abs() < 1e-10);
    // Raw sector periods are not `BrinsonPeriodResult`s.
    assert!(carino_link(JsValue::from(&periods.to_string())).is_err());
}

#[wasm_bindgen_test]
fn twrr_linked_geometrically_links_returns() {
    let dates = JsValue::from(
        serde_wasm_bindgen::to_value(&["2024-01-01", "2024-07-01", "2025-01-01"]).unwrap(),
    );
    let result = twrr_linked(
        JsValue::from(&serde_json::json!([0.05, 0.03]).to_string()),
        dates,
    )
    .unwrap();
    assert!((get_f64(&result, "cumulative") - 0.0815).abs() < 1e-12);
    assert!((get_f64(&result, "annualised") - 0.08126851000451098).abs() < 1e-12);
    assert_eq!(as_json(&result)["is_annualised"], serde_json::json!(true));
    assert_eq!(as_json(&result)["terminal_loss"], serde_json::json!(false));
    assert_eq!(as_json(&result)["num_periods"], serde_json::json!(2));
}

#[wasm_bindgen_test]
fn replay_portfolio_returns_a_structured_object() {
    let market_val: serde_json::Value = serde_json::from_str(&empty_market_json()).unwrap();
    let snapshots_json = serde_json::json!([
        {"date": "2024-01-15", "market": market_val},
        {"date": "2024-01-16", "market": market_val}
    ])
    .to_string();
    let config_json =
        serde_json::json!({"mode": "pv_only", "attribution_method": "parallel"}).to_string();

    let result = replay_portfolio(
        &JsPortfolio::from_spec(JsValue::from(&portfolio_spec_json())).expect("portfolio"),
        JsValue::from(&snapshots_json),
        JsValue::from(&config_json),
    )
    .unwrap();
    let parsed = as_json(&result);
    assert!(parsed["steps"].is_array());
    assert_eq!(parsed["steps"].as_array().unwrap().len(), 2);
}

#[wasm_bindgen_test]
fn mo25_26_decompose_factors_accepts_zero_factors_with_canonical_measure() {
    let sensitivities = serde_json::json!({
        "base_currency": "USD",
        "position_ids": [],
        "factor_ids": [],
        "data": []
    })
    .to_string();
    let covariance = finstack_quant_factor::FactorCovarianceMatrix::new(Vec::new(), Vec::new())
        .expect("empty covariance should build");
    let covariance_json = serde_json::to_string(&covariance).expect("serialize covariance");

    let output = decompose_factors(
        JsValue::from(&sensitivities),
        JsValue::from(&covariance_json),
        JsValue::from("variance"),
        JsValue::from(r#"{"reporting_currency": "USD", "horizon_years": 1.0, "sensitivity_units": [], "covariance_units": []}"#),
    )
    .expect("MO-26: zero-factor decomposition should be accepted");
    let value = as_json(&output);
    assert_eq!(value["total_risk"], 0.0);
    assert_eq!(
        value["measure"], "variance",
        "MO-25: measure should use canonical serde form, not Debug"
    );
}

// Campisi fixed-income attribution over the accepted dated source shape.

fn campisi_config(start: &str, end: &str) -> JsValue {
    let config = serde_json::json!({
        "start": start, "end": end, "currency": "USD", "sectors": ["GOVT"],
        "basis": {
            "portfolio_series_id": "portfolio", "benchmark_series_id": "benchmark",
            "return_policy": "reinvested", "valuation": "dirty-settlement",
            "fx": "native USD", "fees": "net"
        }
    });
    serde::Serialize::serialize(&config, &serde_wasm_bindgen::Serializer::json_compatible())
        .expect("config")
}

fn campisi_side(total_return: f64, annual_coupon: &str, has_risk: bool) -> JsValue {
    let leg = |basis: &str, duration: f64, opening: f64, closing: f64| {
        serde_json::json!({
            "sensitivity_basis": basis, "duration": duration,
            "opening": { "basis": basis, "rate": opening },
            "closing": { "basis": basis, "rate": closing }
        })
    };
    let snapshots = serde_json::json!([{
        "id": if has_risk { "BOND" } else { "CASH" },
        "sector": "GOVT", "weight": "1", "total_return": total_return,
        "opening_market_value": {"amount": "80", "currency": "USD"},
        "annual_coupon": {"amount": annual_coupon, "currency": "USD"},
        "treasury": has_risk.then(|| leg("UST 5Y par", 5.0, 0.03, 0.031)),
        "spread": has_risk.then(|| leg("USD-OIS settlement Z", 4.0, -0.0015, 0.001)),
    }]);
    serde::Serialize::serialize(
        &snapshots,
        &serde_wasm_bindgen::Serializer::json_compatible(),
    )
    .expect("snapshots")
}

#[wasm_bindgen_test]
fn campisi_attribution_matches_independent_dated_pins() {
    let report = campisi_attribution(
        campisi_side(0.02, "5", true),
        campisi_side(0.0, "0", false),
        campisi_config("2025-01-01", "2025-03-15"),
    )
    .expect("report");
    for (key, expected) in [
        ("active_return", 0.02),
        ("total_active_carry", 0.0125),
        ("total_active_treasury", -0.005),
        ("total_active_spread", -0.01),
        ("total_residual", 0.0225),
    ] {
        assert!((get_f64(&report, key) - expected).abs() < 1e-12, "{key}");
    }
    let check = fi_attribution_result_reconciliation_check(report.clone(), JsValue::from(1e-10))
        .expect("reconciliation");
    assert_eq!(as_json(&check)["is_reconciled"], true);
    assert!(fi_attribution_result_reconciliation_check(report, JsValue::from(f64::NAN)).is_err());
}

#[wasm_bindgen_test]
fn campisi_link_requires_verified_contiguous_periods() {
    let report = |start, end| {
        campisi_attribution(
            campisi_side(0.02, "5", true),
            campisi_side(0.0, "0", false),
            campisi_config(start, end),
        )
        .expect("report")
    };
    let jan = report("2025-01-01", "2025-02-01");
    let feb = report("2025-02-01", "2025-03-01");
    assert!(
        (get_f64(&jan, "total_active_carry") - get_f64(&feb, "total_active_carry")).abs() > 1e-9
    );
    let periods = js_sys::Array::of2(&jan, &feb);
    let linked = campisi_carino_link(periods.into()).expect("link uneven dated periods");
    let result = as_json(&linked);
    assert_eq!(result["periods"].as_array().expect("periods").len(), 2);
    assert!((get_f64(&linked, "portfolio_return_compounded") - 0.0404).abs() < 1e-12);
    assert!(campisi_carino_link(js_sys::Array::of2(&jan, &jan).into()).is_err());
    js_sys::Reflect::set(&jan, &JsValue::from("active_return"), &JsValue::from(0.4))
        .expect("tamper");
    assert!(campisi_carino_link(js_sys::Array::of2(&jan, &feb).into()).is_err());
    assert!(fi_attribution_result_reconciliation_check(jan, JsValue::from(1.0)).is_err());
}

fn empty_scenario_json() -> String {
    let value =
        parse_scenario_spec(JsValue::from(r#"{"id":"stress","operations":[]}"#)).expect("scenario");
    // Use the public object reader and bounded Rust loader. Direct
    // serde_wasm_bindgen decoding has no raw JSON token stream.
    let text = finstack_quant_wasm::utils::input::json_text(&value, "scenarioJson")
        .expect("lossless scenario object");
    let spec = finstack_quant_scenarios::ScenarioSpec::from_json(&text).expect("typed scenario");
    serde_json::to_string(&spec).expect("scenario json")
}

#[wasm_bindgen_test]
fn apply_scenario_and_revalue_empty_portfolio() {
    let spec = portfolio_spec_json();
    let scenario = empty_scenario_json();
    let market = empty_market_json();
    let result = apply_scenario_and_revalue(
        &JsPortfolio::from_spec(JsValue::from(&spec)).expect("portfolio"),
        JsValue::from(&scenario),
        &JsMarketContext::from_json(JsValue::from(&market)).expect("market"),
        None,
    )
    .unwrap();
    let obj = as_json(&result);
    assert!(obj["valuation"].is_object());
    assert!(obj["report"].is_object());
}

#[wasm_bindgen_test]
fn apply_scenario_and_revalue_built_empty_portfolio() {
    let spec = portfolio_spec_json();
    let portfolio = JsPortfolio::from_spec(JsValue::from(&spec)).unwrap();
    let scenario = empty_scenario_json();
    let market = empty_market_json();
    let result = apply_scenario_and_revalue(
        &portfolio,
        JsValue::from(&scenario),
        &JsMarketContext::from_json(JsValue::from(&market)).expect("market"),
        Some(JsValue::from(r#"{"metrics":{"mode":"only","metrics":[]}}"#)),
    )
    .unwrap();
    let obj = as_json(&result);
    assert!(obj["valuation"].is_object());
    assert!(obj["report"].is_object());
}

#[wasm_bindgen_test]
fn materialization_errors_carry_the_rust_kind_and_code() {
    let cases = [
        (
            finstack_quant_portfolio::Error::ContractLimitExceeded {
                what: "bytes".to_string(),
                found: 2,
                limit: 1,
            },
            "ContractValidationError",
            "validation",
            Some("limit_exceeded"),
        ),
        (
            finstack_quant_portfolio::Error::InvalidInput(
                "unrelated validation failure".to_string(),
            ),
            "FinstackError",
            "validation",
            None,
        ),
        (
            finstack_quant_portfolio::Error::MissingMarketData("USD-OIS".to_string()),
            "FinstackError",
            "not_found",
            None,
        ),
    ];

    for (error, name, kind, code) in cases {
        let js_error = materialization_to_js_error(error);
        let get = |key: &str| {
            js_sys::Reflect::get(&js_error, &JsValue::from(key))
                .unwrap()
                .as_string()
        };
        assert_eq!(get("name").as_deref(), Some(name));
        assert_eq!(get("kind").as_deref(), Some(kind));
        assert_eq!(get("code").as_deref(), code);
    }
}

fn minimal_portfolio_spec_json() -> String {
    serde_json::json!({
        "id": "test_portfolio",
        "name": "Test",
        "base_currency": "USD",
        "as_of": "2024-01-15",
        "entities": {},
        "positions": []
    })
    .to_string()
}

#[wasm_bindgen_test]
fn portfolio_handle_exposes_spec_metadata_and_roundtrips() {
    let spec_json = minimal_portfolio_spec_json();
    let handle = JsPortfolio::from_spec(JsValue::from(&spec_json)).expect("build handle");
    assert_eq!(handle.id(), "test_portfolio");
    assert_eq!(handle.base_currency(), "USD");
    assert_eq!(handle.as_of(), "2024-01-15");
    assert_eq!(handle.num_positions(), 0);

    let round = handle.to_json().expect("to spec json");
    let parsed: serde_json::Value = serde_json::from_str(&round).expect("json");
    assert_eq!(parsed["id"], "test_portfolio");
}

#[wasm_bindgen_test]
fn twrr_modified_dietz_matches_single_contribution_example() {
    let period = serde_json::json!({
        "start": "2024-01-01",
        "end": "2024-01-11",
        "beginning_market_value": 10_000_000.0,
        "ending_market_value": 10_500_000.0,
        "cashflows": [
            {
                "date": "2024-01-05",
                "amount": 1_000_000.0
            }
        ]
    });

    let result = twrr_modified_dietz(JsValue::from(&period.to_string())).expect("modified dietz");
    let expected = -0.04716981132075472;
    assert!((result - expected).abs() < 1e-12);
}

#[wasm_bindgen_test]
fn mwr_xirr_solves_money_weighted_return() {
    let cashflows = serde_json::json!([
        {"date": "2025-01-01", "amount": -100.0},
        {"date": "2026-01-01", "amount": 110.0}
    ]);

    let result = mwr_xirr(JsValue::from(&cashflows.to_string())).expect("xirr");
    assert!((result - 0.10).abs() < 1e-6);
}

#[wasm_bindgen_test]
fn allocation_checked_replay_preserves_decimal_residuals_and_subnormal_sources() {
    use finstack_quant_portfolio::allocation::WeightAllocationResult;
    use finstack_quant_wasm::api::portfolio::allocation::allocate_weights;

    let cases: serde_json::Value = serde_json::from_str(include_str!(
        "../../../finstack-quant/portfolio/tests/fixtures/allocation_cases.json"
    ))
    .expect("allocation references");
    for case in cases.as_object().expect("named cases").values() {
        let request = case["request"].to_string();
        let live = allocate_weights(JsValue::from_str(&request)).expect("allocation");
        let mut payload = as_json(&live);
        let result: WeightAllocationResult =
            serde_json::from_value(payload.clone()).expect("checked replay");
        assert_eq!(
            result.allocations.len(),
            case["weights"].as_array().expect("targets").len()
        );
        for (index, row) in result.allocations.iter().enumerate() {
            assert!(
                (row.weight - case["weights"][index].as_f64().expect("weight")).abs()
                    <= case["weight_tolerance"]
                        .as_f64()
                        .expect("absolute tolerance")
            );
            assert_eq!(
                payload["allocations"][index]["capital"],
                case["capital"][index]
            );
        }
        if let Some(residuals) = case.get("residuals") {
            assert_eq!(
                result.allocations[0].risk_contribution_residual,
                residuals[0].as_f64()
            );
            payload["diagnostics"]["risk_budget"]["max_relative_error"] = serde_json::json!(0.0);
        } else {
            payload["allocations"][0]["capital"] = serde_json::json!("-1");
        }
        assert!(serde_json::from_value::<WeightAllocationResult>(payload).is_err());
    }
}

#[wasm_bindgen_test]
fn allocation_shape_guard_checks_wasm32_addressability_before_storage() {
    use finstack_quant_portfolio::{Error, allocation::AllocationCovarianceProvenance};

    AllocationCovarianceProvenance::check_shape(1975, 1975).expect("within 512 MB workspace");
    for dimension in [1976, 65_536, usize::MAX] {
        assert!(matches!(
            AllocationCovarianceProvenance::check_shape(dimension, dimension),
            Err(Error::ContractLimitExceeded { .. })
        ));
    }
}
