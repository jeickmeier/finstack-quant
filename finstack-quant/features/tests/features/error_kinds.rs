//! Which error a caller sees when a request has more than one problem.
use finstack_quant_core::ErrorKind;
use finstack_quant_features::*;
use serde_json::{Value, json};

const MAX: f64 = f64::MAX;

#[test]
fn a_pipeline_is_checked_in_full_before_any_operation_runs() {
    // The first operation overflows on this data. A mistake in the request
    // must still be the error the caller sees.
    let run = |second: Value| {
        let spec = json!({
            "values": [MAX, MAX],
            "entity": ["A", "A"],
            "order": ["1", "2"],
            "time_key": ["d", "d"],
            "operations": [
                {"name": "sum", "family": "timeseries", "op": "rolling_sum", "params": {"window": 2}},
                second,
            ],
        });
        transform_panel_json(&spec.to_string()).expect_err("invalid pipeline")
    };
    for (second, expected) in [
        (
            json!({"name": "b", "family": "timeseries", "op": "ewma_mean"}),
            "'span'",
        ),
        (
            json!({"name": "b", "family": "timeseries", "op": "lag", "params": {"window": 2}}),
            "'window'",
        ),
        (
            json!({"name": "b", "family": "cross_sectional", "op": "cap_weights", "params": {"max_abs": 2}}),
            "max_abs",
        ),
        (
            json!({"name": "b", "family": "cross_sectional", "op": "rank", "input": "missing"}),
            "'missing'",
        ),
        (
            json!({"name": "b", "family": "cross_sectional", "op": "rank", "input": "b"}),
            "'b'",
        ),
    ] {
        let err = run(second);
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains(expected), "{expected}: {err}");
    }
    // With a valid second operation, the data error is what remains.
    let err = run(json!({"name": "b", "family": "cross_sectional", "op": "rank"}));
    assert_eq!(err.kind(), ErrorKind::Validation);
    assert!(err.to_string().contains("row 1"), "{err}");
}
