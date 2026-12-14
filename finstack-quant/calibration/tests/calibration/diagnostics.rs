//! Tests for `EnvelopeError` and the static envelope validator.

use super::envelope::{discount_step, empty_envelope};
use finstack_quant_calibration::api::engine::{ExecuteError, calibrate};
use finstack_quant_calibration::api::errors::EnvelopeError;
use finstack_quant_calibration::api::schema::{CalibrationEnvelope, CalibrationSchema};
use finstack_quant_calibration::api::validate::{
    dry_run, parse_envelope, validate, validate_calibration,
};
use finstack_quant_core::contract::LoadLimits;

#[test]
fn envelope_error_display_includes_step_id() {
    let err = EnvelopeError::MissingDependency {
        step_index: 2,
        step_id: "cdx_hazard".to_string(),
        step_kind: "hazard".to_string(),
        missing_id: "USD-OIS".to_string(),
        available: vec!["EUR-OIS".to_string()],
    };
    let s = format!("{err}");
    assert!(s.contains("step[2]"), "missing step index: {s}");
    assert!(s.contains("cdx_hazard"), "missing step id: {s}");
    assert!(s.contains("USD-OIS"), "missing the missing_id: {s}");
    assert!(s.contains("EUR-OIS"), "missing available list: {s}");
}

#[test]
fn envelope_error_serializes_with_kind_tag() {
    let err = EnvelopeError::UndefinedQuoteSet {
        step_index: 1,
        step_id: "test_step".to_string(),
        ref_name: "missing_set".to_string(),
        available: vec!["set_a".to_string(), "set_b".to_string()],
        suggestion: Some("set_a".to_string()),
    };
    let json = serde_json::to_string(&err).expect("error JSON");
    assert!(json.contains("\"kind\":\"undefined_quote_set\""));
    assert!(json.contains("\"ref_name\":\"missing_set\""));
    assert!(json.contains("\"suggestion\":\"set_a\""));
}

#[test]
fn solver_not_converged_includes_worst_quote() {
    let err = EnvelopeError::SolverNotConverged {
        step_id: "discount_step".to_string(),
        max_residual: 1.27e-3,
        tolerance: 1.0e-6,
        iterations: 50,
        worst_quote_id: Some("USD-IRS-30Y".to_string()),
        worst_quote_residual: Some(1.27e-3),
    };
    let s = format!("{err}");
    assert!(s.contains("USD-IRS-30Y"));
    assert!(s.contains("did not converge"));
}

#[test]
fn envelope_error_kind_str_matches_serialized_tag() {
    let err = EnvelopeError::QuoteDataInvalid {
        step_id: "discount".to_string(),
        quote_id: "USD-IRS-2Y".to_string(),
        reason: "rate is NaN".to_string(),
    };
    assert_eq!(err.kind_str(), "quote_data_invalid");
    assert!(
        serde_json::to_string(&err)
            .expect("error JSON")
            .contains("\"kind\":\"quote_data_invalid\"")
    );
}

#[test]
fn envelope_error_step_id_returns_some_for_step_bound_variants() {
    let err = EnvelopeError::SolverNotConverged {
        step_id: "discount_step".to_string(),
        max_residual: 1.0,
        tolerance: 1e-6,
        iterations: 1,
        worst_quote_id: None,
        worst_quote_residual: None,
    };
    assert_eq!(err.step_id(), Some("discount_step"));

    let load = EnvelopeError::StrictLoad {
        message: "x".to_string(),
        diagnostics: Vec::new(),
    };
    assert!(load.step_id().is_none());
}

#[test]
fn obsolete_strict_load_error_kinds_are_rejected() {
    let obsolete = [
        serde_json::json!({
            "kind": "json_parse",
            "message": "bad JSON",
            "line": 1,
            "col": 2,
        }),
        serde_json::json!({
            "kind": "schema_missing",
            "expected": "finstack_quant.calibration/1",
        }),
        serde_json::json!({
            "kind": "malformed_schema",
            "found": "bad",
            "expected": "finstack_quant.calibration/1",
        }),
        serde_json::json!({
            "kind": "unsupported_schema",
            "found": "future-schema",
            "expected": "finstack_quant.calibration/1",
        }),
        serde_json::json!({
            "kind": "unknown_step_kind",
            "step_index": 0,
            "step_id": "s",
            "found": "mystery",
            "expected_one_of": ["discount"],
        }),
        serde_json::json!({
            "kind": "quote_class_mismatch",
            "step_index": 0,
            "step_id": "s",
            "step_kind": "discount",
            "expected_class": "rates",
            "breakdown": [],
        }),
    ];

    for payload in obsolete {
        let error = serde_json::from_value::<EnvelopeError>(payload.clone())
            .expect_err("obsolete load-error kind must not deserialize");
        assert!(
            error.to_string().contains("unknown variant"),
            "unexpected rejection for {payload}: {error}"
        );
    }
}

#[test]
fn validate_empty_envelope_has_no_errors() {
    let json = serde_json::to_string(&empty_envelope("empty")).expect("serialize");
    let env = parse_envelope(&json).expect("parse");
    validate_calibration(&env).expect("validate");
    assert_eq!(env.plan.id, "empty");
    let report = validate(&env);
    assert!(report.errors.is_empty());
    assert!(report.dependency_graph.nodes.is_empty());
}

#[test]
fn validated_envelope_preserves_schema_and_content_hash() {
    let original = empty_envelope("empty");
    let expected_hash = original.content_hash().expect("fixture hash");
    let json = serde_json::to_string(&original).expect("serialize");
    let parsed = parse_envelope(&json).expect("parse");
    validate_calibration(&parsed).expect("validate");
    assert_eq!(parsed.content_hash().expect("parsed hash"), expected_hash);
    let canonical = parsed.to_json_pretty().expect("serialize envelope");
    let (reparsed, _) =
        CalibrationEnvelope::from_slice_strict(canonical.as_bytes(), &LoadLimits::default())
            .expect("canonical JSON must round-trip strictly");
    assert_eq!(reparsed.schema, CalibrationSchema::Calibration);
    assert_eq!(
        reparsed.content_hash().expect("round-trip hash"),
        expected_hash
    );
}

#[test]
fn calibrate_empty_plan_succeeds() {
    let json = serde_json::to_string(&empty_envelope("empty")).expect("serialize");
    let parsed = parse_envelope(&json).expect("parse");
    let result = calibrate(&parsed).expect("execute");
    let value = serde_json::to_value(&result).expect("json");
    assert!(value.get("result").is_some());
}

#[test]
fn strict_parse_preserves_diagnostic() {
    let error = ExecuteError::from(parse_envelope("{ not valid json").expect_err("malformed JSON"));
    let details = error.details();
    assert_eq!(details.stage.as_str(), "ingestion");
    assert_eq!(details.category, "strict_load");
    assert!(!details.cause.is_empty());
    let json = details.to_json();
    assert!(json.contains("\"stage\":\"ingestion\""));
    assert!(json.contains("strict_load") && json.contains("cause"));
    assert!(dry_run("not json").is_err());
}

#[test]
fn validate_step_with_undefined_quote_set_errors() {
    let mut env = empty_envelope("test");
    env.plan
        .steps
        .push(discount_step("d", "nonexistent_set", "USD-OIS"));
    let report = validate(&env);
    assert!(report.errors.iter().any(|e| matches!(
        e,
        EnvelopeError::UndefinedQuoteSet { ref_name, .. } if ref_name == "nonexistent_set"
    )));
    let json = serde_json::to_string(&env).expect("serialize");
    let parsed = parse_envelope(&json).expect("parse");
    for error in [
        ExecuteError::from(validate_calibration(&parsed).expect_err("undefined quote set")),
        calibrate(&parsed).expect_err("undefined quote set"),
    ] {
        let details = error.details();
        assert_eq!(details.stage.as_str(), "ingestion");
        assert_eq!(details.category, "undefined_quote_set");
        assert!(details.cause.contains("nonexistent_set"));
    }
}

#[test]
fn dry_run_returns_json_for_minimal_envelope() {
    let env = empty_envelope("smoke");
    let json = serde_json::to_string(&env).expect("serialize");
    let report = dry_run(&json).expect("dry run succeeds");
    assert!(report.errors.is_empty());
    let report_json = report.to_json_pretty().expect("serialize report");
    let parsed: serde_json::Value = serde_json::from_str(&report_json).expect("json");
    assert!(parsed.get("errors").is_some());
    assert!(parsed.get("dependency_graph").is_some());
}

#[test]
fn calibration_report_populates_worst_quote_from_residuals() {
    use finstack_quant_calibration::CalibrationReport;
    use std::collections::BTreeMap;

    let mut residuals = BTreeMap::new();
    residuals.insert("USD-IRS-2Y".to_string(), 1.0e-10);
    residuals.insert("USD-IRS-30Y".to_string(), 1.27e-3);
    residuals.insert("USD-IRS-5Y".to_string(), -3.0e-7);

    let report = CalibrationReport::new(residuals, 50, false, "did not converge");
    assert_eq!(report.worst_quote_id.as_deref(), Some("USD-IRS-30Y"));
    assert!(report.worst_quote_residual.is_some());
    let r = report.worst_quote_residual.expect("residual");
    assert!((r - 1.27e-3).abs() < 1e-15);
}

#[test]
fn worst_quote_prefers_penalty_over_finite_residuals() {
    // A solver that drove one quote to a penalty sentinel (NaN / INFINITY)
    // should surface *that* quote as worst, not the next-largest finite
    // residual. Otherwise diagnostic messages would point at a quote that's
    // probably fine and hide the actually broken one.
    use finstack_quant_calibration::CalibrationReport;
    use std::collections::BTreeMap;

    let mut residuals = BTreeMap::new();
    residuals.insert("USD-IRS-2Y".to_string(), 1.0e-10);
    // Large finite residual — would win without penalty handling.
    residuals.insert("USD-IRS-30Y".to_string(), 1.27e-3);
    // Solver flagged this one as failed.
    residuals.insert("USD-IRS-FAILED".to_string(), f64::NAN);

    let report = CalibrationReport::new(residuals, 50, false, "did not converge");
    assert_eq!(report.worst_quote_id.as_deref(), Some("USD-IRS-FAILED"));
}

#[test]
fn envelope_error_propagates_into_finstack_quant_core_error() {
    let err = EnvelopeError::UndefinedQuoteSet {
        step_index: 0,
        step_id: "s".to_string(),
        ref_name: "missing".to_string(),
        available: Vec::new(),
        suggestion: None,
    };
    let core_err: finstack_quant_core::Error = err.into();
    match core_err {
        finstack_quant_core::Error::Calibration { category, .. } => {
            assert_eq!(category, "undefined_quote_set");
        }
        other => panic!("expected Calibration error, got {other:?}"),
    }
}
