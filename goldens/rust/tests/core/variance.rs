//! Golden tests for realized variance estimators.
//!
//! These tests load expected values from `core/realized_variance.json` and
//! compare against computed results from the `finstack_quant_core::math::stats` module.

use finstack_quant_core::math::stats::{OhlcParams, RealizedVarMethod, realized_variance_ohlc};
use finstack_quant_goldens::data_path;
use finstack_quant_goldens::suite::{Expectation, GoldenAssert, load_suite_from_path};
use serde::Deserialize;

/// Input data for variance tests.
#[derive(Debug, Deserialize)]
struct VarianceInputs {
    open: Vec<f64>,
    high: Vec<f64>,
    low: Vec<f64>,
    close: Vec<f64>,
    annualization_factor: f64,
    previous_close: Option<f64>,
    method: RealizedVarMethod,
}

/// Expected output for variance tests.
#[derive(Debug, Deserialize)]
struct VarianceExpected {
    annualized_variance: Expectation,
}

/// A test case for variance calculations.
#[derive(Debug, Deserialize)]
struct VarianceCase {
    id: String,
    inputs: VarianceInputs,
    expected: VarianceExpected,
}

#[test]
fn test_realized_variance_golden() {
    let path = data_path("core/realized_variance.json");
    let suite =
        load_suite_from_path::<VarianceCase>(&path).expect("should load realized_variance.json");

    // Verify provenance metadata is present
    assert_eq!(suite.meta.suite_id, "realized_variance");
    assert!(!suite.meta.reference_source.name.is_empty());
    assert!(!suite.meta.generated.at.is_empty());
    assert_eq!(
        suite.meta.generated.by,
        "goldens.generators.academic.realized_variance_reference"
    );
    assert_eq!(
        suite.meta.generated.command.as_deref(),
        Some("uv run --no-sync python -m goldens.generators.academic.realized_variance_reference")
    );
    assert_eq!(suite.meta.status, "certified");
    assert_eq!(suite.cases.len(), 4);

    for case in &suite.cases {
        let method = case.inputs.method;
        let result = realized_variance_ohlc(OhlcParams {
            open: &case.inputs.open,
            high: &case.inputs.high,
            low: &case.inputs.low,
            close: &case.inputs.close,
            method,
            annualization_factor: case.inputs.annualization_factor,
            previous_close: case.inputs.previous_close,
        })
        .expect("realized_variance_ohlc should succeed for certified golden cases")
        .expect("sufficient target bars");

        let assert = GoldenAssert::new(&suite.meta, &case.id);
        assert
            .expected(
                "annualized_variance",
                result,
                &case.expected.annualized_variance,
            )
            .unwrap_or_else(|e| panic!("{}", e));
    }
}
