//! wasm-bindgen-test suite for `api::curve_fit`.

#![cfg(target_arch = "wasm32")]

use finstack_quant_core::dates::parse_iso_date;
use finstack_quant_core::table::TableEnvelope;
use finstack_quant_curve_fit::{
    CurveQuery, Diagnostics, ModelSpec, Outcome, PublishedCohort, PublishedCurve,
};
use finstack_quant_wasm::api::curve_fit::{JsPublishedCurve, fit, model_spec_new};
use serde_json::{Value, json};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_test::*;

fn example() -> Value {
    json!({
        "schema": "finstack_quant.curve_fit_spec/1",
        "cohort": { "mode": "pooled", "label": "ALL" },
        "response": { "column": "spread", "transform": "identity", "unit": "bp" },
        "weights": { "kind": "raw", "column": "weight" },
        "terms": [{
            "kind": "spline", "name": "base", "x": "duration", "basis": "natural_cubic",
            "knots": { "kind": "fixed", "values": [1.0, 5.0, 10.0] },
            "scope": "per_cohort",
            "penalties": [{ "kind": "curvature", "weight": "lambda" }]
        }],
        "loss": { "kind": "squared" },
        "search": { "kind": "fixed", "values": { "lambda": { "scalar": 1.0 } } },
        "control": {
            "tolerance": 1e-8, "max_iterations": 50, "min_pivot": 1e-10,
            "feasibility_tolerance": 1e-9
        },
        "constraints": []
    })
}

/// The returned object as the typed spec: a JavaScript number does not say
/// whether it was written `1` or `1.0`, so untyped JSON would not compare.
fn as_spec(value: &JsValue) -> ModelSpec {
    serde_wasm_bindgen::from_value(value.clone()).expect("a model spec")
}

fn error_name_and_kind(error: &JsValue) -> (String, String) {
    let name = error
        .dyn_ref::<js_sys::Error>()
        .expect("a structured error")
        .name()
        .as_string()
        .expect("an error name");
    let kind = js_sys::Reflect::get(error, &JsValue::from("kind"))
        .expect("a kind")
        .as_string()
        .expect("a string kind");
    (name, kind)
}

#[wasm_bindgen_test]
fn model_spec_new_returns_the_same_spec_for_an_object_and_for_text() {
    let from_object = model_spec_new(crate::js_object(&example())).expect("object");
    let from_text = model_spec_new(JsValue::from(example().to_string())).expect("text");
    let expected: ModelSpec = serde_json::from_value(example()).expect("the example spec");
    assert_eq!(as_spec(&from_object), expected);
    assert_eq!(as_spec(&from_text), expected);
}

#[wasm_bindgen_test]
fn model_spec_new_rejects_an_invalid_object_as_validation() {
    let mut invalid = example();
    invalid["terms"][0]["knots"]["values"] = json!([1.0, 1.0, 2.0]);
    let error = model_spec_new(crate::js_object(&invalid)).expect_err("repeated knots");
    assert_eq!(
        error_name_and_kind(&error),
        ("FinstackError".to_string(), "validation".to_string())
    );

    let mut unknown = example();
    unknown["control"]["extra"] = json!(1);
    let error = model_spec_new(crate::js_object(&unknown)).expect_err("unknown field");
    assert_eq!(
        error_name_and_kind(&error),
        ("FinstackError".to_string(), "validation".to_string())
    );
}

#[wasm_bindgen_test]
fn model_spec_new_reports_text_through_the_strict_loader() {
    let mut newer = example();
    newer["schema"] = json!("finstack_quant.curve_fit_spec/2");
    let error = model_spec_new(JsValue::from(newer.to_string())).expect_err("unsupported");
    assert_eq!(
        error_name_and_kind(&error),
        (
            "ContractValidationError".to_string(),
            "validation".to_string()
        )
    );
    let report = js_sys::Reflect::get(&error, &JsValue::from("report")).expect("a report");
    assert_eq!(
        serde_wasm_bindgen::from_value::<Value>(report).expect("a JSON report")["diagnostics"][0]["code"],
        json!("contract/version-unsupported")
    );
}

const DURATION: [f64; 6] = [1.0, 2.0, 3.0, 5.0, 8.0, 10.0];

fn floats(name: &str, values: &[f64]) -> Value {
    json!({ "name": name, "data": { "type": "float64", "values": values } })
}

/// Rows on the line `50 + 2 x`, which the curvature penalty leaves alone.
fn training() -> Value {
    json!({
        "row_count": DURATION.len(),
        "columns": [
            floats("duration", &DURATION),
            floats("spread", &[52.0, 54.0, 56.0, 60.0, 66.0, 70.0]),
            floats("weight", &[1.0; 6]),
        ]
    })
}

fn probe(duration: &[f64]) -> Value {
    json!({ "row_count": duration.len(), "columns": [floats("duration", duration)] })
}

fn typed<T: serde::de::DeserializeOwned>(value: &Value) -> T {
    serde_json::from_value(value.clone()).expect("a typed test input")
}

// In basis points, allowing for floating-point spline solves.
fn check_grid(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (value, control) in actual.iter().zip(expected) {
        assert!((value - control).abs() < 1e-9, "{value} vs {control}");
    }
}

#[wasm_bindgen_test]
fn fit_predicts_what_the_rust_crate_predicts() {
    let grid = [0.0, 1.0, 4.0, 7.5, 10.0, 12.0];
    let spec: ModelSpec = typed(&example());
    let table: TableEnvelope = typed(&training());
    let expected = finstack_quant_curve_fit::fit(&spec, &table)
        .expect("the Rust fit")
        .predict(&typed::<TableEnvelope>(&probe(&grid)))
        .expect("the Rust prediction");

    let from_objects = fit(crate::js_object(&example()), crate::js_object(&training()))
        .expect("a fit from objects");
    let from_text = fit(
        JsValue::from(example().to_string()),
        JsValue::from(training().to_string()),
    )
    .expect("a fit from text");
    for model in [&from_objects, &from_text] {
        assert_eq!(
            model
                .predict(crate::js_object(&probe(&grid)))
                .expect("object rows"),
            expected
        );
        assert_eq!(
            model
                .predict(JsValue::from(probe(&grid).to_string()))
                .expect("text rows"),
            expected
        );
    }
    // The straight line incurs zero curvature cost and has flat tails.
    check_grid(&expected, &[52.0, 52.0, 58.0, 65.0, 70.0, 70.0]);
}

#[wasm_bindgen_test]
fn get_diagnostics_returns_the_typed_value() {
    let mut by_rating = example();
    by_rating["cohort"] =
        json!({ "mode": "independent", "column": "rating", "levels": ["A", "BBB"] });
    let mut rows = training();
    rows["columns"]
        .as_array_mut()
        .expect("columns")
        .push(json!({ "name": "rating", "data": { "type": "string", "values": vec!["A"; 6] } }));
    let model = fit(crate::js_object(&by_rating), crate::js_object(&rows)).expect("a fit");
    let diagnostics: Diagnostics =
        serde_wasm_bindgen::from_value(model.get_diagnostics().expect("diagnostics"))
            .expect("the Diagnostics wire shape");
    let expected = finstack_quant_curve_fit::fit(&typed(&by_rating), &typed(&rows))
        .expect("the Rust fit")
        .get_diagnostics()
        .clone();
    assert_eq!(diagnostics, expected);
    assert_eq!(diagnostics.cohorts[0].outcome, Outcome::Converged {});
    assert_eq!(diagnostics.cohorts[1].outcome, Outcome::NoData {});

    // A cohort with no converged fit is named when a row asks for it.
    let mut unfitted = probe(&[4.0]);
    unfitted["columns"]
        .as_array_mut()
        .expect("columns")
        .push(json!({ "name": "rating", "data": { "type": "string", "values": ["BBB"] } }));
    let error = model
        .predict(crate::js_object(&unfitted))
        .expect_err("no fit for BBB");
    assert_eq!(
        error_name_and_kind(&error),
        ("FinstackError".to_string(), "validation".to_string())
    );
}

/// The example's curve held at or below `cap` at every whole duration.
fn capped(cap: f64) -> Value {
    let mut spec = example();
    spec["constraints"] = json!([{
        "kind": "compare", "name": "capped",
        "high": { "kind": "constant", "value": cap },
        "low": { "kind": "row", "cohort": "ALL", "effects": [] },
        "grid": {
            "column": "duration",
            "points": { "kind": "stepped", "over": "union", "step": 1.0 },
            "pairing": "same"
        },
        "relation": "ge", "gap": 0.0
    }]);
    spec
}

#[wasm_bindgen_test]
fn a_constrained_fit_returns_what_the_rust_crate_returns() {
    // The rows reach 70 at the long end, so a cap of 65 binds there.
    let spec = capped(65.0);
    let grid = [1.0, 4.0, 7.5, 10.0];
    let expected =
        finstack_quant_curve_fit::fit(&typed(&spec), &typed(&training())).expect("the Rust fit");
    let model = fit(crate::js_object(&spec), crate::js_object(&training())).expect("a fit");
    let predicted = model
        .predict(crate::js_object(&probe(&grid)))
        .expect("predictions");
    assert_eq!(
        predicted,
        expected
            .predict(&typed::<TableEnvelope>(&probe(&grid)))
            .expect("the Rust prediction")
    );
    // Offline SciPy natural cubic cardinal basis, exact Gauss integration
    // of curvature and a KKT solve. Only the 10-year cap is active.
    check_grid(
        &predicted,
        &[
            51.55296843501516,
            58.785148617766225,
            63.55624372730099,
            65.0,
        ],
    );

    let diagnostics: Diagnostics =
        serde_wasm_bindgen::from_value(model.get_diagnostics().expect("diagnostics"))
            .expect("the Diagnostics wire shape");
    assert_eq!(&diagnostics, expected.get_diagnostics());
    let summary = &diagnostics.constraints[0];
    assert_eq!(summary.comparison.name, "capped");
    assert_eq!(summary.rows.len(), 10);
    let active: Vec<_> = summary
        .rows
        .iter()
        .filter(|row| row.binding)
        .map(|row| row.low_x)
        .collect();
    assert_eq!(active, [10.0]);
    assert_eq!(diagnostics.cohorts[0].binding_rows, Some(1));

    // A cap the curve already meets leaves the fit as it was.
    let free = fit(crate::js_object(&example()), crate::js_object(&training())).expect("a fit");
    let loose = fit(
        crate::js_object(&capped(80.0)),
        crate::js_object(&training()),
    )
    .expect("a fit");
    let loose_grid = loose
        .predict(crate::js_object(&probe(&grid)))
        .expect("loose");
    check_grid(&loose_grid, &[52.0, 58.0, 65.0, 70.0]);
    assert_eq!(
        loose_grid,
        free.predict(crate::js_object(&probe(&grid))).expect("free")
    );
    let diagnostics: Diagnostics =
        serde_wasm_bindgen::from_value(loose.get_diagnostics().expect("diagnostics"))
            .expect("typed diagnostics");
    assert_eq!(diagnostics.cohorts[0].binding_rows, Some(0));
    assert!(
        diagnostics.constraints[0]
            .rows
            .iter()
            .all(|row| !row.binding)
    );

    // A cap and a floor no curve meets together are a validation error
    // naming one of them.
    let mut infeasible = capped(65.0);
    let mut floor = infeasible["constraints"][0].clone();
    floor["name"] = json!("floored");
    floor["high"] = floor["low"].clone();
    floor["low"] = json!({ "kind": "constant", "value": 66.0 });
    infeasible["constraints"]
        .as_array_mut()
        .expect("constraints")
        .push(floor);
    let error = fit(crate::js_object(&infeasible), crate::js_object(&training()))
        .expect_err("no curve is under 65 and over 66");
    assert_eq!(
        error_name_and_kind(&error),
        ("FinstackError".to_string(), "validation".to_string())
    );
    assert!(message(&error).contains("cannot all hold"));
    assert!(message(&error).contains("'capped'") || message(&error).contains("'floored'"));
}

fn message(error: &JsValue) -> String {
    error
        .dyn_ref::<js_sys::Error>()
        .expect("a structured error")
        .message()
        .as_string()
        .expect("an error message")
}

#[wasm_bindgen_test]
fn fit_reports_a_bad_table_as_validation_and_a_non_table_as_a_type_error() {
    let validation = ("FinstackError".to_string(), "validation".to_string());

    let mut absent = training();
    absent["columns"].as_array_mut().expect("columns").pop();
    let error =
        fit(crate::js_object(&example()), crate::js_object(&absent)).expect_err("no weight");
    assert_eq!(error_name_and_kind(&error), validation);
    assert!(message(&error).contains("'weight' is not in the table"));

    // A native object carries a non-finite number as a number, so the Rust
    // check that names the column and the row is the one that reports it.
    let table = crate::js_object(&training());
    let columns = js_sys::Reflect::get(&table, &JsValue::from("columns")).expect("columns");
    let spread = js_sys::Reflect::get(&columns, &JsValue::from(1)).expect("the spread column");
    let data = js_sys::Reflect::get(&spread, &JsValue::from("data")).expect("data");
    let values = js_sys::Reflect::get(&data, &JsValue::from("values")).expect("values");
    js_sys::Reflect::set(&values, &JsValue::from(3), &JsValue::from(f64::NAN)).expect("set");
    let error = fit(crate::js_object(&example()), table).expect_err("a NaN response");
    assert_eq!(error_name_and_kind(&error), validation);
    assert!(message(&error).contains("'spread'") && message(&error).contains("row 3"));

    let mut misshapen = training();
    misshapen["columns"][0]["data"]["type"] = json!("float32");
    for data in [
        crate::js_object(&misshapen),
        JsValue::from(misshapen.to_string()),
        JsValue::from("{"),
    ] {
        let error = fit(crate::js_object(&example()), data).expect_err("not a table");
        assert_eq!(error_name_and_kind(&error), validation);
        assert!(message(&error).starts_with("Validation error: data: "));
    }

    let error = fit(crate::js_object(&example()), JsValue::from(42)).expect_err("a number");
    assert_eq!(
        error_name_and_kind(&error),
        ("TypeError".to_string(), "invalid_type".to_string())
    );

    let mut invalid = example();
    invalid["terms"][0]["knots"]["values"] = json!([1.0, 1.0, 2.0]);
    let error = fit(crate::js_object(&invalid), crate::js_object(&training())).expect_err("spec");
    assert_eq!(error_name_and_kind(&error), validation);
}

/// A two-cohort spec with a currency effect, and rows for cohort `A` only.
fn two_cohorts() -> (Value, Value) {
    let mut spec = example();
    spec["cohort"] = json!({ "mode": "independent", "column": "rating", "levels": ["A", "BBB"] });
    spec["terms"].as_array_mut().expect("terms").push(json!({
        "kind": "categorical", "name": "currency", "column": "currency", "unseen": "error",
        "scope": "per_cohort",
        "penalties": []
    }));
    let currency = ["USD", "EUR", "USD", "EUR", "USD", "EUR"];
    let spread = [48.0, 58.0, 52.0, 64.0, 62.0, 74.0];
    let rows = json!({
        "row_count": 6,
        "columns": [
            floats("duration", &DURATION),
            floats("spread", &spread),
            floats("weight", &[1.0; 6]),
            { "name": "currency", "data": { "type": "string", "values": currency } },
            { "name": "rating", "data": { "type": "string", "values": vec!["A"; 6] } },
        ]
    });
    (spec, rows)
}

fn query(cohort: &str, x: f64, level: Option<&str>) -> Value {
    match level {
        Some(level) => json!({ "cohort": cohort, "x": x, "levels": { "currency": level } }),
        None => json!({ "cohort": cohort, "x": x, "levels": {} }),
    }
}

#[wasm_bindgen_test]
fn publish_returns_the_curve_the_rust_crate_publishes() {
    let (spec, rows) = two_cohorts();
    let rust_model =
        finstack_quant_curve_fit::fit(&typed(&spec), &typed(&rows)).expect("the Rust fit");
    let expected = rust_model.publish(parse_iso_date("2026-12-12").expect("a date"));
    let text = serde_json::to_string(&expected).expect("serialize");

    let model = fit(crate::js_object(&spec), crate::js_object(&rows)).expect("a fit");
    let curve = model
        .publish(JsValue::from("2026-12-12"))
        .expect("a published curve");
    assert_eq!(curve.to_json().expect("JSON"), text);
    assert_eq!(curve.as_of(), "2026-12-12");
    let cohorts: Vec<PublishedCohort> =
        serde_wasm_bindgen::from_value(curve.cohorts().expect("cohorts"))
            .expect("the PublishedCohort wire shape");
    assert_eq!(cohorts, expected.cohorts);
    assert_eq!(cohorts[0].summary.outcome, Outcome::Converged {});
    assert!(cohorts[1].curve.is_none());
    assert_eq!(as_spec(&curve.spec().expect("spec")), expected.spec);

    // The zero-residual, zero-curvature solution has centered effects of
    // +4 bp for EUR and -4 bp for USD. Columns are baseline, EUR and USD.
    for (x, controls) in [
        (-1.0, [52.0, 56.0, 48.0]),
        (0.0, [52.0, 56.0, 48.0]),
        (1.0, [52.0, 56.0, 48.0]),
        (2.5, [55.0, 59.0, 51.0]),
        (4.0, [58.0, 62.0, 54.0]),
        (7.5, [65.0, 69.0, 61.0]),
        (10.0, [70.0, 74.0, 66.0]),
        (12.0, [70.0, 74.0, 66.0]),
        (30.0, [70.0, 74.0, 66.0]),
    ] {
        for (level, control) in [None, Some("EUR"), Some("USD")].into_iter().zip(controls) {
            let query = query("A", x, level);
            let from_object = curve.value(crate::js_object(&query)).expect("an object");
            let from_text = curve.value(JsValue::from(query.to_string())).expect("text");
            assert_eq!(from_object, from_text);
            assert_eq!(
                from_object,
                expected
                    .value(&typed::<CurveQuery>(&query))
                    .expect("the Rust value")
            );
            assert!((from_object - control).abs() < 1e-9);
            if let Some(level) = level {
                let row = json!({
                    "row_count": 1,
                    "columns": [
                        floats("duration", &[x]),
                        { "name": "currency", "data": { "type": "string", "values": [level] } },
                        { "name": "rating", "data": { "type": "string", "values": ["A"] } },
                    ]
                });
                let predicted = model.predict(crate::js_object(&row)).expect("predict");
                check_grid(&predicted, &[control]);
                assert!((from_object - predicted[0]).abs() < 1e-11);
            }
        }
    }

    let curve_rows: Value =
        serde_wasm_bindgen::from_value(curve.get_curve_rows().expect("curve rows"))
            .expect("a table");
    assert_eq!(
        typed::<TableEnvelope>(&curve_rows),
        expected.get_curve_rows().expect("the Rust rows")
    );
    let effect_rows: Value =
        serde_wasm_bindgen::from_value(curve.get_effect_rows().expect("effect rows"))
            .expect("a table");
    assert_eq!(
        typed::<TableEnvelope>(&effect_rows),
        expected.get_effect_rows().expect("the Rust rows")
    );
    assert_eq!(effect_rows["row_count"], json!(2));

    // Fitted one at a time, the cohorts share no term.
    assert_eq!(curve.shared_degrees_of_freedom(), None);
}

#[wasm_bindgen_test]
fn a_joint_fit_returns_what_the_rust_crate_returns() {
    let (mut spec, rows) = two_cohorts();
    spec["cohort"]["mode"] = json!("joint");
    spec["terms"][1]["scope"] = json!("shared");
    let rust_model =
        finstack_quant_curve_fit::fit(&typed(&spec), &typed(&rows)).expect("the Rust fit");
    let expected = rust_model.publish(parse_iso_date("2026-12-12").expect("a date"));
    let shared = expected
        .shared_degrees_of_freedom
        .expect("a joint fit that converged");
    // One free currency coefficient with no penalty: a whole degree.
    assert!((shared - 1.0).abs() < 1e-9, "{shared}");

    let model = fit(crate::js_object(&spec), crate::js_object(&rows)).expect("a fit");
    let diagnostics: Diagnostics =
        serde_wasm_bindgen::from_value(model.get_diagnostics().expect("diagnostics"))
            .expect("the Diagnostics wire shape");
    assert_eq!(&diagnostics, rust_model.get_diagnostics());
    assert_eq!(diagnostics.shared_degrees_of_freedom, Some(shared));
    let curve = model
        .publish(JsValue::from("2026-12-12"))
        .expect("a published curve");
    assert_eq!(
        curve.to_json().expect("JSON"),
        serde_json::to_string(&expected).expect("serialize")
    );
    assert_eq!(curve.shared_degrees_of_freedom(), Some(shared));

    // The scope of a term is checked with the rest of the spec.
    spec["cohort"]["mode"] = json!("independent");
    let error = model_spec_new(crate::js_object(&spec)).expect_err("shared outside a joint fit");
    assert_eq!(
        error_name_and_kind(&error),
        ("FinstackError".to_string(), "validation".to_string())
    );
    assert!(message(&error).contains("needs the cohort mode 'joint'"));
}

#[wasm_bindgen_test]
fn from_json_runs_the_strict_loader_on_text_and_on_an_object() {
    let (spec, rows) = two_cohorts();
    let expected: PublishedCurve = finstack_quant_curve_fit::fit(&typed(&spec), &typed(&rows))
        .expect("the Rust fit")
        .publish(parse_iso_date("2026-12-12").expect("a date"));
    let text = serde_json::to_string(&expected).expect("serialize");
    let document: Value = serde_json::from_str(&text).expect("JSON");

    let from_text = JsPublishedCurve::from_json(JsValue::from(text.clone())).expect("text");
    let from_object = JsPublishedCurve::from_json(crate::js_object(&document)).expect("object");
    assert_eq!(from_text.to_json().expect("JSON"), text);
    assert_eq!(from_object.to_json().expect("JSON"), text);

    let contract = (
        "ContractValidationError".to_string(),
        "validation".to_string(),
    );
    let mut newer = document.clone();
    newer["schema"] = json!("finstack_quant.curve_fit_published_curve/2");
    let mut unknown = document.clone();
    unknown["cohorts"][0]["curve"]["extra"] = json!(1);
    let mut reversed = document.clone();
    reversed["cohorts"][0]["curve"]["nodes"]
        .as_array_mut()
        .expect("nodes")
        .reverse();
    for (invalid, fragment) in [
        (&newer, "unsupported contract version"),
        (&unknown, "extra"),
        (&reversed, "strictly ascending"),
    ] {
        for input in [
            crate::js_object(invalid),
            JsValue::from(invalid.to_string()),
        ] {
            let error = JsPublishedCurve::from_json(input).expect_err("an invalid curve");
            assert_eq!(error_name_and_kind(&error), contract);
            assert!(message(&error).contains(fragment), "{}", message(&error));
        }
    }
    let error = JsPublishedCurve::from_json(JsValue::from("{")).expect_err("malformed");
    assert_eq!(error_name_and_kind(&error), contract);
    let error = JsPublishedCurve::from_json(JsValue::from(42)).expect_err("a number");
    assert_eq!(
        error_name_and_kind(&error),
        ("TypeError".to_string(), "invalid_type".to_string())
    );
}

#[wasm_bindgen_test]
fn value_and_publish_report_what_they_cannot_serve() {
    let validation = ("FinstackError".to_string(), "validation".to_string());
    let not_found = ("FinstackError".to_string(), "not_found".to_string());
    let (spec, rows) = two_cohorts();
    let model = fit(crate::js_object(&spec), crate::js_object(&rows)).expect("a fit");
    let curve = model
        .publish(JsValue::from("2026-12-12"))
        .expect("a published curve");

    for (query, fragment) in [
        (query("CCC", 4.0, None), "cohort 'CCC'"),
        (
            json!({ "cohort": "A", "x": 4.0, "levels": { "sector": "TECH" } }),
            "categorical term 'sector'",
        ),
        (
            query("A", 4.0, Some("JPY")),
            "level 'JPY' of term 'currency' in cohort 'A'",
        ),
    ] {
        let error = curve.value(crate::js_object(&query)).expect_err("not held");
        assert_eq!(error_name_and_kind(&error), not_found);
        assert!(message(&error).contains(fragment), "{}", message(&error));
    }

    let error = curve
        .value(crate::js_object(&query("BBB", 4.0, None)))
        .expect_err("an unpublished cohort");
    assert_eq!(error_name_and_kind(&error), validation);
    assert!(message(&error).contains("'BBB'") && message(&error).contains("no_data"));

    // A query is read as JSON whether it arrives as an object or as text,
    // so a key the wire shape does not have is refused in both forms.
    let missing = json!({ "cohort": "A", "x": 4.0 });
    let unknown = json!({ "cohort": "A", "x": 4.0, "levels": {}, "extra": 1 });
    for input in [
        crate::js_object(&missing),
        JsValue::from(missing.to_string()),
        crate::js_object(&unknown),
        JsValue::from(unknown.to_string()),
        JsValue::from("{"),
    ] {
        let error = curve.value(input).expect_err("not a query");
        assert_eq!(error_name_and_kind(&error), validation);
        assert!(message(&error).starts_with("Validation error: query: "));
    }

    // JSON has no non-finite number, so one in an object is refused before
    // the query is read.
    let invalid_type = ("TypeError".to_string(), "invalid_type".to_string());
    let non_finite = crate::js_object(&query("A", 4.0, None));
    js_sys::Reflect::set(&non_finite, &JsValue::from("x"), &JsValue::from(f64::NAN)).expect("set");
    let error = curve.value(non_finite).expect_err("a NaN x");
    assert_eq!(error_name_and_kind(&error), invalid_type);
    assert!(message(&error).starts_with("query"), "{}", message(&error));
    let error = curve.value(JsValue::from(42)).expect_err("a number");
    assert_eq!(error_name_and_kind(&error), invalid_type);

    let error = model
        .publish(JsValue::from("12 December 2026"))
        .expect_err("not a date");
    assert_eq!(error_name_and_kind(&error), validation);
    let error = model
        .publish(JsValue::from(20_261_212))
        .expect_err("not a string");
    assert_eq!(error_name_and_kind(&error), invalid_type);
}
