//! `ModelSpec`: strict loading, canonical bytes and validation.

use finstack_quant_core::ErrorKind;
use finstack_quant_core::contract::{ContractError, LoadLimits};
use finstack_quant_curve_fit::{Hyperparameter, ModelSpec, Search};
use serde_json::{Value, json};

const EXAMPLE: &str = include_str!("../data/model_spec.json");

fn example() -> Value {
    serde_json::from_str(EXAMPLE).expect("fixture is JSON")
}

fn load(value: &Value) -> Result<ModelSpec, ContractError> {
    ModelSpec::from_slice_strict(value.to_string().as_bytes(), &LoadLimits::default())
}

/// Fixed knots at `values`.
fn fixed_knots(values: &[f64]) -> Value {
    json!({ "kind": "fixed", "values": values })
}

/// The example with one JSON pointer replaced.
fn with(pointer: &str, replacement: Value) -> Value {
    let mut value = example();
    *value
        .pointer_mut(pointer)
        .unwrap_or_else(|| panic!("no {pointer} in the example")) = replacement;
    value
}

/// The example with a key added to the object at a JSON pointer.
fn with_key(pointer: &str, key: &str, added: Value) -> Value {
    let mut value = example();
    value
        .pointer_mut(pointer)
        .and_then(Value::as_object_mut)
        .unwrap_or_else(|| panic!("no object at {pointer} in the example"))
        .insert(key.to_string(), added);
    value
}

/// The example with a key removed from the object at a JSON pointer.
fn without_key(pointer: &str, key: &str) -> Value {
    let mut value = example();
    value
        .pointer_mut(pointer)
        .and_then(Value::as_object_mut)
        .unwrap_or_else(|| panic!("no object at {pointer} in the example"))
        .remove(key)
        .unwrap_or_else(|| panic!("no {key} at {pointer} in the example"));
    value
}

fn first_code(error: &ContractError) -> &str {
    match error {
        ContractError::Report(report) => report
            .get_diagnostics()
            .first()
            .map(|diagnostic| diagnostic.code.as_str())
            .expect("a report holds a diagnostic"),
        other => panic!("expected a report, got {other}"),
    }
}

#[test]
fn the_documented_example_loads() {
    let spec =
        ModelSpec::from_slice_strict(EXAMPLE.as_bytes(), &LoadLimits::default()).expect("loads");
    assert_eq!(spec.terms.len(), 2);
    spec.validate().expect("a loaded spec is valid");
}

#[test]
fn serialize_then_load_gives_equal_bytes() {
    let limits = LoadLimits::default();
    let spec = ModelSpec::from_slice_strict(EXAMPLE.as_bytes(), &limits).expect("loads");
    let first = serde_json::to_vec(&spec).expect("serializes");
    let again = ModelSpec::from_slice_strict(&first, &limits).expect("reloads");
    assert_eq!(spec, again);
    assert_eq!(first, serde_json::to_vec(&again).expect("serializes"));
}

#[test]
fn map_order_in_the_input_does_not_reach_the_output() {
    // One spec written twice as text, with the hyperparameter keys in
    // opposite orders.
    let text = |values: &str| {
        format!(
            r#"{{
              "schema": "finstack_quant.curve_fit_spec/1",
              "cohort": {{ "mode": "pooled", "label": "ALL" }},
              "response": {{ "column": "y", "transform": "identity", "unit": "bp" }},
              "weights": {{ "kind": "raw", "column": "w" }},
              "terms": [
                {{ "kind": "spline", "name": "base", "x": "x", "basis": "natural_cubic",
                   "knots": {{ "kind": "fixed", "values": [1.0, 2.0, 3.0] }},
                   "scope": "per_cohort",
                   "penalties": [{{ "kind": "curvature", "weight": "b" }}] }},
                {{ "kind": "categorical", "name": "group", "column": "g", "unseen": "zero",
                   "scope": "per_cohort",
                   "penalties": [{{ "kind": "ridge", "weight": "a" }}] }}
              ],
              "loss": {{ "kind": "squared" }},
              "search": {{ "kind": "fixed", "values": {{ {values} }} }},
              "control": {{ "tolerance": 1e-8, "max_iterations": 10, "min_pivot": 1e-10,
                           "feasibility_tolerance": 1e-9 }},
              "constraints": []
            }}"#
        )
    };
    let limits = LoadLimits::default();
    let bytes = |values: &str| {
        let spec = ModelSpec::from_slice_strict(text(values).as_bytes(), &limits).expect("loads");
        serde_json::to_vec(&spec).expect("serializes")
    };
    assert_eq!(
        bytes(r#""a": { "scalar": 1.0 }, "b": { "scalar": 2.0 }"#),
        bytes(r#""b": { "scalar": 2.0 }, "a": { "scalar": 1.0 }"#),
    );
}

#[test]
fn a_wrong_or_missing_marker_is_a_version_finding() {
    let newer = load(&with("/schema", json!("finstack_quant.curve_fit_spec/2"))).unwrap_err();
    assert_eq!(first_code(&newer), "contract/version-unsupported");

    let other = load(&with("/schema", json!("finstack_quant.calibration/1"))).unwrap_err();
    assert_eq!(first_code(&other), "contract/schema-malformed");

    let missing = load(&without_key("", "schema")).unwrap_err();
    assert_eq!(first_code(&missing), "contract/version-missing");
}

#[test]
fn an_unknown_field_is_rejected_at_every_level() {
    let cases = [
        ("the root", with_key("", "extra", json!(1))),
        ("a cohort", with_key("/cohort", "extra", json!(1))),
        ("the response", with_key("/response", "extra", json!(1))),
        ("the weights", with_key("/weights", "extra", json!(1))),
        ("a spline term", with_key("/terms/0", "extra", json!(1))),
        (
            "a categorical term",
            with_key("/terms/1", "extra", json!(1)),
        ),
        ("the knots", with_key("/terms/0/knots", "extra", json!(1))),
        (
            "a penalty",
            with_key("/terms/0/penalties/0", "extra", json!(1)),
        ),
        ("the loss", with_key("/loss", "extra", json!(1))),
        ("the search", with_key("/search", "extra", json!(1))),
        (
            "a hyperparameter value",
            with_key("/search/values/lambda_a", "extra", json!(1)),
        ),
        ("the control", with_key("/control", "extra", json!(1))),
        (
            "a squared loss",
            with("/loss", json!({ "kind": "squared", "extra": 1 })),
        ),
    ];
    for (place, value) in cases {
        let error = load(&value).expect_err(place);
        assert_eq!(first_code(&error), "contract/structure-invalid", "{place}");
    }
}

#[test]
fn malformed_and_oversize_input_is_rejected() {
    let limits = LoadLimits::default();
    assert!(matches!(
        ModelSpec::from_slice_strict(b"{ not json", &limits),
        Err(ContractError::Report(_))
    ));
    let tight = limits.with_max_bytes(64);
    assert!(matches!(
        ModelSpec::from_slice_strict(EXAMPLE.as_bytes(), &tight),
        Err(ContractError::LimitExceeded { .. })
    ));
}

/// One case per rule of the spec that does not need the data.
#[test]
fn every_invalid_spec_is_a_validation_error() {
    let spline = example()["terms"][0].clone();
    let mut second_spline = spline.clone();
    second_spline["name"] = json!("second");
    let cases = [
        (
            "no spline",
            with("/terms", json!([example()["terms"][1]])),
            "exactly one spline",
        ),
        (
            "two splines",
            with("/terms", json!([spline, second_spline])),
            "exactly one spline",
        ),
        (
            "a duplicate term name",
            with("/terms/1/name", json!("base")),
            "more than once",
        ),
        (
            "fixed knots that decrease",
            with("/terms/0/knots", fixed_knots(&[1.0, 3.0, 2.0])),
            "fixed knots must be strictly increasing",
        ),
        (
            "fixed knots that repeat",
            with("/terms/0/knots", fixed_knots(&[1.0, 2.0, 2.0])),
            "fixed knots must be strictly increasing",
        ),
        (
            "two fixed knots",
            with("/terms/0/knots", fixed_knots(&[1.0, 2.0])),
            "fixed knots need at least three values, found 2",
        ),
        (
            "candidate knots that decrease",
            with("/terms/0/knots/candidates", json!([1.0, 3.0, 2.0])),
            "candidate knots must be strictly increasing",
        ),
        (
            "two candidate knots",
            with("/terms/0/knots/candidates", json!([1.0, 2.0])),
            "candidate knots need at least three values, found 2",
        ),
        (
            "a support count of zero",
            with("/terms/0/knots/min_count", json!(0)),
            "min_count must be at least 1",
        ),
        (
            "a negative hyperparameter",
            with("/search/values/lambda_a", json!({ "scalar": -1.0 })),
            "not negative",
        ),
        (
            "a negative per-cohort hyperparameter",
            with("/search/values/lambda_s/per_cohort/BB", json!(-0.5)),
            "not negative",
        ),
        (
            "an unused hyperparameter",
            with_key("/search/values", "lambda_x", json!({ "scalar": 1.0 })),
            "no penalty names",
        ),
        (
            "a missing hyperparameter",
            without_key("/search/values", "lambda_a"),
            "does not supply",
        ),
        (
            "a per-cohort value missing a cohort",
            without_key("/search/values/lambda_s/per_cohort", "B"),
            "each declared cohort",
        ),
        (
            "a per-cohort value with an undeclared cohort",
            with_key("/search/values/lambda_s/per_cohort", "CCC", json!(1.0)),
            "each declared cohort",
        ),
        (
            "a burn-in at the budget",
            with("/loss/burn_in", json!(400)),
            "burn_in",
        ),
        (
            "a zero tolerance",
            with("/control/tolerance", json!(0.0)),
            "tolerance",
        ),
        (
            "a tolerance of one",
            with("/control/tolerance", json!(1.0)),
            "tolerance",
        ),
        (
            "a zero pivot threshold",
            with("/control/min_pivot", json!(0.0)),
            "min_pivot",
        ),
        (
            "a pivot threshold of one",
            with("/control/min_pivot", json!(1.0)),
            "min_pivot",
        ),
        (
            "no iterations",
            with("/control/max_iterations", json!(0)),
            "max_iterations",
        ),
        (
            "a zero Huber multiple",
            with("/loss/multiple", json!(0.0)),
            "multiple",
        ),
        (
            "a zero Huber floor",
            with("/loss/floor", json!(0.0)),
            "floor",
        ),
        (
            "a ridge on a spline",
            with(
                "/terms/0/penalties",
                json!([{ "kind": "ridge", "weight": "lambda_s" }]),
            ),
            "curvature penalty",
        ),
        (
            "a curvature penalty on a categorical",
            with(
                "/terms/1/penalties",
                json!([{ "kind": "curvature", "weight": "lambda_a" }]),
            ),
            "ridge penalty",
        ),
        (
            "an empty column name",
            with("/response/column", json!("")),
            "is empty",
        ),
        (
            "a duplicate cohort level",
            with("/cohort/levels", json!(["AAA", "AA", "AAA"])),
            "more than once",
        ),
        (
            "no cohort level",
            with("/cohort/levels", json!([])),
            "no cohort",
        ),
        (
            "a shared term when cohorts are fitted apart",
            with("/terms/1/scope", json!("shared")),
            "needs the cohort mode 'joint'",
        ),
        (
            "a shared spline in a pooled fit",
            {
                let mut value = with("/cohort", json!({ "mode": "pooled", "label": "ALL" }));
                value["terms"][0]["scope"] = json!("shared");
                value["search"]["values"]["lambda_s"] = json!({ "scalar": 3.0 });
                value
            },
            "needs the cohort mode 'joint'",
        ),
        (
            "a per-cohort weight on a shared term",
            {
                // The example gives the spline's weight per cohort. A shared
                // spline has one set of knots, so they are fixed here.
                let mut value = with("/cohort/mode", json!("joint"));
                value["terms"][0]["scope"] = json!("shared");
                value["terms"][0]["knots"] = fixed_knots(&[1.0, 5.0, 10.0]);
                value
            },
            "must be a scalar",
        ),
        (
            "support knots on a shared spline",
            {
                let mut value = with("/cohort/mode", json!("joint"));
                value["terms"][0]["scope"] = json!("shared");
                value["search"]["values"]["lambda_s"] = json!({ "scalar": 3.0 });
                value
            },
            "need the scope 'per_cohort'",
        ),
        (
            "a joint fit with a cohort declared twice",
            {
                let mut value = with("/cohort/mode", json!("joint"));
                value["cohort"]["levels"] = json!(["AAA", "AA", "AAA"]);
                value
            },
            "more than once",
        ),
    ];
    for (name, value, fragment) in cases {
        let spec: ModelSpec = serde_json::from_value(value.clone())
            .unwrap_or_else(|error| panic!("{name}: the case must decode: {error}"));
        let error = spec.validate().expect_err(name);
        assert_eq!(error.kind(), ErrorKind::Validation, "{name}");
        assert!(error.to_string().contains(fragment), "{name}: {error}");

        // The strict loader reports the same failure in its semantic phase.
        let loaded = load(&value).expect_err(name);
        assert_eq!(first_code(&loaded), "contract/semantic-invalid", "{name}");
    }
}

#[test]
fn a_non_finite_hyperparameter_is_a_validation_error() {
    // JSON cannot carry a non-finite number, so this case is built in memory.
    for bad in [f64::NAN, f64::INFINITY] {
        let mut spec: ModelSpec = serde_json::from_value(example()).expect("decodes");
        let Search::Fixed { values } = &mut spec.search;
        values.insert("lambda_a".to_string(), Hyperparameter::Scalar(bad));
        let error = spec.validate().expect_err("non-finite");
        assert_eq!(error.kind(), ErrorKind::Validation);
    }
}

#[test]
fn a_pooled_spec_takes_per_cohort_values_keyed_by_its_label() {
    let mut value = with("/cohort", json!({ "mode": "pooled", "label": "ALL" }));
    value["constraints"][0]["high"]["cohort"] = json!("ALL");
    *value
        .pointer_mut("/search/values/lambda_s")
        .expect("lambda_s") = json!({ "per_cohort": { "ALL": 3.0 } });
    load(&value).expect("a pooled spec loads");

    *value
        .pointer_mut("/search/values/lambda_s")
        .expect("lambda_s") = json!({ "per_cohort": { "AAA": 3.0 } });
    let error = load(&value).expect_err("the label is the only cohort");
    assert_eq!(first_code(&error), "contract/semantic-invalid");
}

#[test]
fn a_joint_spec_shares_a_term_and_keeps_its_own_values_for_the_rest() {
    // The example fitted jointly: the spline per cohort with its weight per
    // cohort, the currency effect shared under its scalar weight.
    let mut value = with("/cohort/mode", json!("joint"));
    value["terms"][1]["scope"] = json!("shared");
    let spec = load(&value).expect("a joint spec loads");
    assert_eq!(
        spec.get_columns(),
        ["rating", "spread", "weight", "duration", "currency"]
    );
    // It serializes back to what was loaded.
    assert_eq!(serde_json::to_value(&spec).expect("serialize"), value);

    // An unknown scope is a shape error, not a default.
    value["terms"][1]["scope"] = json!("global");
    assert!(load(&value).is_err());
    let missing = without_key("/terms/0", "scope");
    assert!(load(&missing).is_err());
}

#[test]
fn get_columns_lists_each_column_the_spec_reads_once() {
    let columns = |value: Value| -> Vec<String> {
        let spec: ModelSpec = serde_json::from_value(value).expect("the wire shape of a spec");
        spec.get_columns().into_iter().map(str::to_string).collect()
    };
    assert_eq!(
        columns(example()),
        ["rating", "spread", "weight", "duration", "currency"]
    );
    // A pooled spec has no cohort column, and a column named twice is
    // listed where it first appears.
    let mut value = with("/cohort", json!({ "mode": "pooled", "label": "ALL" }));
    value["weights"]["column"] = json!("spread");
    assert_eq!(columns(value), ["spread", "duration", "currency"]);
}

#[test]
fn get_prediction_columns_lists_what_a_prediction_reads() {
    let columns = |value: Value| -> Vec<String> {
        let spec: ModelSpec = serde_json::from_value(value).expect("the wire shape of a spec");
        spec.get_prediction_columns()
            .into_iter()
            .map(str::to_string)
            .collect()
    };
    // The cohort column and each term's column; not the response or the
    // weights.
    assert_eq!(columns(example()), ["rating", "duration", "currency"]);
    // A pooled spec has no cohort column.
    let pooled = with("/cohort", json!({ "mode": "pooled", "label": "ALL" }));
    assert_eq!(columns(pooled), ["duration", "currency"]);
    // A column a term reads stays, whatever else the spec reads it as, and
    // is listed once.
    let mut value = example();
    value["weights"]["column"] = json!("duration");
    value["terms"][1]["column"] = json!("rating");
    assert_eq!(columns(value), ["rating", "duration"]);
}
