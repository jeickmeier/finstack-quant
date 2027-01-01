//! Exact, hand-worked FEATURES-001 through FEATURES-003 controls.

use finstack_quant_core::ErrorKind;
use finstack_quant_features::{
    PanelTransformColumn, PanelTransformResult, PanelTransformSpec, transform_panel,
    transform_panel_json,
};
use serde_json::{Value, json};

#[test]
fn tied_keys_keep_each_row_and_exact_names_select_the_source() {
    // FEATURES-001 in time order: 2, 4, 8. Two-row means are absent, 3, 6.
    // The masks distinguish the preceding, raw, and explicitly named inputs.
    let request = json!({
        "values": [8, 2, 4],
        "entity": ["a", "a", "a"],
        "order": ["02", "01", "01"],
        "time_key": ["t", "t", "t"],
        "operations": [
            {"name":" A ", "family":"timeseries", "op":"rolling_mean", "params":{"window":2}},
            {"name":"A", "family":"cross_sectional", "op":"nan_mask"},
            {"name":"a", "family":"cross_sectional", "op":"nan_mask", "input":"values"},
            {"name":"last", "family":"cross_sectional", "op":"is_finite", "input":" A "}
        ]
    });
    let expected = json!({"columns":[
        {"name":" A ", "values":[6.0, null, 3.0]},
        {"name":"A", "values":[0.0, 1.0, 0.0]},
        {"name":"a", "values":[0.0, 0.0, 0.0]},
        {"name":"last", "values":[1.0, 0.0, 1.0]}
    ]});
    let spec: PanelTransformSpec = serde_json::from_value(request.clone()).unwrap();
    let result = transform_panel(&spec).unwrap();
    assert_eq!(
        result.get_column(" A ").unwrap(),
        [Some(6.), None, Some(3.)]
    );
    assert_eq!(serde_json::to_value(&result).unwrap(), expected);
    let raw = transform_panel_json(&request.to_string()).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&raw).unwrap(), expected);
}

#[test]
fn repeated_control_cannot_overwrite_an_invalid_parameter() {
    let raw = r#"{"values":[],"entity":[],"order":[],"operations":[
        {"family":"timeseries","name":"d","op":"lag","params":{"periods":null,"periods":1}}
    ]}"#;
    let error = transform_panel_json(raw).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Validation);
    assert!(error.to_string().contains("duplicate"));
}

#[test]
fn every_supplied_key_is_checked_even_without_operations() {
    for key in ["entity", "order", "time_key"] {
        let request = json!({"values":[1], key:[], "operations":[]});
        let spec = serde_json::from_value(request.clone()).unwrap();
        let typed = transform_panel(&spec).unwrap_err();
        let wire = transform_panel_json(&request.to_string()).unwrap_err();
        for error in [typed, wire] {
            assert_eq!(error.kind(), ErrorKind::Validation);
            assert!(error.to_string().contains(key));
        }
    }
}

#[test]
fn manually_supplied_results_must_be_valid_before_export() {
    // Reject the complete set before even a valid sibling can be read.
    // In particular, serialization cannot change nonfinite values to null.
    for (name, values, reason) in [
        ("b", vec![Some(f64::NAN)], "non-finite"),
        ("b", vec![Some(f64::INFINITY)], "non-finite"),
        ("b", vec![Some(f64::NEG_INFINITY)], "non-finite"),
        ("b", vec![], "length"),
        ("values", vec![None], "reserved"),
        ("a", vec![None], "duplicate"),
        ("  ", vec![None], "empty"),
    ] {
        let supplied = vec![
            PanelTransformColumn {
                name: "a".into(),
                values: vec![None],
            },
            PanelTransformColumn {
                name: name.into(),
                values,
            },
        ];
        let err = PanelTransformResult::new(supplied).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains(reason));
    }
}

#[test]
fn negative_zero_is_canonical_at_fill_and_restoration() {
    let spec=serde_json::from_value(json!({"values":[null, -0.0], "time_key":["d","d"],
        "operations":[{"name":"x","family":"cross_sectional","op":"fill_missing","params":{"value":-0.0}}]})).unwrap();
    let restored: PanelTransformResult =
        serde_json::from_value(json!({"columns":[{"name":"x","values":[-0.0,0.0]}]})).unwrap();
    for result in [transform_panel(&spec).unwrap(), restored] {
        let cells = result.get_column("x").unwrap();
        assert_eq!(cells[0].unwrap().to_bits(), 0);
        assert_eq!(cells[1].unwrap().to_bits(), 0);
    }
}
