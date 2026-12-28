//! Which error a caller sees: numerical failures are validation errors on every
//! entry point, and a pipeline is checked in full before any of it runs.
use finstack_quant_core::{Error, ErrorKind};
use finstack_quant_features::*;
use serde_json::{Value, json};

const MAX: f64 = f64::MAX;

fn labels(n: usize) -> (Vec<String>, Vec<String>) {
    (vec!["A".into(); n], (0..n).map(|i| i.to_string()).collect())
}

fn assert_validation<T: std::fmt::Debug>(
    what: &str,
    result: finstack_quant_core::Result<T>,
) -> Error {
    let err = result.expect_err(what);
    assert_eq!(err.kind(), ErrorKind::Validation, "{what}: {err}");
    err
}

#[test]
fn unrepresentable_timeseries_results_are_validation_errors() {
    let swing = [Some(-MAX), Some(MAX)];
    let flat = [Some(MAX), Some(MAX)];
    let (entity, order) = labels(2);
    for (op, values, params) in [
        (TimeSeriesOp::Diff, swing, json!({})),
        (TimeSeriesOp::RollingSum, flat, json!({"window": 2})),
        (TimeSeriesOp::RollingStd, swing, json!({"window": 2})),
        (TimeSeriesOp::RollingSlope, swing, json!({"window": 2})),
    ] {
        let err = assert_validation(
            &op.name(),
            transform_timeseries(&values, &entity, &order, op, Some(&params)),
        );
        assert!(err.to_string().contains("row 1"), "{err}");
    }
}

#[test]
fn unrepresentable_pairwise_results_are_validation_errors() {
    let values = [Some(-MAX), Some(MAX), Some(-MAX), Some(MAX)];
    let small = [Some(-1e-300), Some(1e-300), Some(-1e-300), Some(1e-300)];
    let (entity, order) = labels(values.len());
    let window = json!({"window": 2});
    let run = |other: &[Option<f64>], op| {
        transform_timeseries_pairwise(&values, other, &entity, &order, op, Some(&window))
    };
    let cov = assert_validation("rolling_cov", run(&values, PairwiseOp::RollingCov));
    let beta = assert_validation("rolling_beta", run(&small, PairwiseOp::RollingBeta));
    for err in [cov, beta] {
        assert!(err.to_string().contains("row 1"), "{err}");
    }
}

#[test]
fn unrepresentable_cross_sectional_results_are_validation_errors() {
    // The mean is MAX / 3, so the first deviation is -4/3 MAX.
    let values = [Some(-MAX), Some(MAX), Some(MAX)];
    let (date, _) = labels(values.len());
    let err = assert_validation(
        "demean",
        transform_cross_sectional(&values, &date, CrossSectionalOp::Demean, None, None),
    );
    assert!(err.to_string().contains("row 0"), "{err}");
}

#[test]
fn unrepresentable_ols_residuals_are_validation_errors() {
    let values = [Some(-MAX), Some(MAX), Some(MAX)];
    let (label, order) = labels(values.len());
    let err = assert_validation(
        "neutralize",
        neutralize(&values, &label, &[], None, None, None),
    );
    assert!(err.to_string().contains("row 0"), "{err}");

    // The last row is the current row, so its residual is the one that overflows.
    let values = [Some(MAX), Some(MAX), Some(-MAX)];
    let err = assert_validation(
        "rolling_regression",
        rolling_regression(&values, &[], &label, &order, Some(&json!({"window": 3}))),
    );
    assert!(err.to_string().contains("row 2"), "{err}");
}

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
