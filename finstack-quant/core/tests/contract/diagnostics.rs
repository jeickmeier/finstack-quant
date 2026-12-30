use finstack_quant_core::contract::{
    ContractError, Diagnostic, LoadLimits, LoadPhase, Severity, ValidationReport,
};
use schemars::schema_for;
use serde_json::json;

fn diagnostic(code: &str, severity: Severity) -> Diagnostic {
    Diagnostic::new(code, LoadPhase::Semantic, severity, "position is invalid")
        .with_pointer("/positions/0")
        .with_contract("finstack_quant.portfolio")
        .with_expected_version(1)
        .with_actual_version(2)
        .with_artifact_hash("sha256:abc")
        .with_revision_id("rev-1")
        .with_instrument_id("instrument-1")
        .with_position_id("position-1")
}

fn json_roundtrip(report: &ValidationReport) -> ValidationReport {
    serde_json::from_value(serde_json::to_value(report).unwrap()).unwrap()
}

#[test]
fn diagnostics_have_strict_stable_serde_names() {
    let value = serde_json::to_value(diagnostic(
        "contract/version-unsupported",
        Severity::Warning,
    ))
    .unwrap();

    assert_eq!(value["phase"], "semantic");
    assert_eq!(value["severity"], "warning");
    assert_eq!(value["pointer"], "/positions/0");
    assert_eq!(value["contract"], "finstack_quant.portfolio");
    assert_eq!(value["expected_version"], 1);
    assert_eq!(value["actual_version"], 2);
    assert_eq!(value["artifact_hash"], "sha256:abc");
    assert_eq!(value["revision_id"], "rev-1");
    assert_eq!(value["instrument_id"], "instrument-1");
    assert_eq!(value["position_id"], "position-1");

    let mut with_unknown = value;
    with_unknown
        .as_object_mut()
        .unwrap()
        .insert("unexpected".to_string(), json!(true));
    assert!(serde_json::from_value::<Diagnostic>(with_unknown).is_err());
}

#[test]
fn diagnostic_types_publish_json_schemas() {
    let diagnostic_schema = serde_json::to_value(schema_for!(Diagnostic)).unwrap();
    let report_schema = serde_json::to_value(schema_for!(ValidationReport)).unwrap();

    assert_eq!(
        diagnostic_schema["title"],
        serde_json::Value::String("Diagnostic".to_string())
    );
    assert_eq!(
        report_schema["title"],
        serde_json::Value::String("ValidationReport".to_string())
    );
    assert!(report_schema["properties"]["discarded_errors"].is_null());
}

#[test]
fn parse_error_diagnostic_preserves_location_and_pointer() {
    let error = serde_json::from_str::<serde_json::Value>("{\n  \"value\":\n}").unwrap_err();
    let diagnostic = Diagnostic::from_parse_error(&error, Some("/value".to_string()));

    assert_eq!(diagnostic.code, "contract/parse-error");
    assert_eq!(diagnostic.phase, LoadPhase::Parse);
    assert_eq!(diagnostic.severity, Severity::Error);
    assert_eq!(diagnostic.pointer.as_deref(), Some("/value"));
    assert!(diagnostic.message.contains(&format!(
        "line {}, column {}",
        error.line(),
        error.column()
    )));
}

#[test]
fn validation_report_detects_errors_and_bounds_diagnostics() {
    let limits = LoadLimits::default().with_max_diagnostics(2);
    let mut report = ValidationReport::new(&limits);

    report.push(diagnostic("warning/one", Severity::Warning));
    assert!(!report.has_errors());
    assert!(!report.truncated());

    report.push(diagnostic("error/two", Severity::Error));
    assert!(report.has_errors());
    assert!(!report.truncated());

    report.push(diagnostic("error/three", Severity::Error));
    assert_eq!(report.get_diagnostics().len(), 2);
    assert!(report.truncated());
    assert_eq!(
        report.into_error().to_string(),
        "validation failed with 1 retained error(s) (additional diagnostics omitted): position is invalid"
    );
}

#[test]
fn warning_filled_limit_preserves_order_and_fatal_state() {
    let limits = LoadLimits::default().with_max_diagnostics(1);
    let mut report = ValidationReport::new(&limits);

    report.push(diagnostic("warning/one", Severity::Warning));
    report.push(diagnostic("error/two", Severity::Error));

    assert_eq!(report.get_diagnostics().len(), 1);
    assert_eq!(report.get_diagnostics()[0].severity, Severity::Warning);
    assert!(report.truncated());
    let restored = json_roundtrip(&report);
    assert!(restored.has_errors());
    assert_eq!(
        restored.into_error().to_string(),
        "validation failed with 0 retained error(s) (additional diagnostics omitted)"
    );
}

#[test]
fn zero_diagnostic_limit_fails_closed_across_json_roundtrip() {
    let limits = LoadLimits::default().with_max_diagnostics(0);
    let mut report = ValidationReport::new(&limits);

    report.push(diagnostic("error/one", Severity::Error));

    assert!(report.get_diagnostics().is_empty());
    assert!(report.truncated());
    assert_eq!(
        serde_json::to_value(&report).unwrap(),
        json!({"max_diagnostics": 0, "has_errors": true, "diagnostics": [], "truncated": true})
    );
    let restored = json_roundtrip(&report);
    assert!(restored.has_errors());
    assert_eq!(
        restored.into_error().to_string(),
        "validation failed with 0 retained error(s) (additional diagnostics omitted)"
    );
}

#[test]
fn zero_diagnostic_limit_warning_only_report_is_nonfatal() {
    let limits = LoadLimits::default().with_max_diagnostics(0);
    let mut report = ValidationReport::new(&limits);

    report.push(diagnostic("warning/one", Severity::Warning));

    let restored = json_roundtrip(&report);
    assert!(restored.get_diagnostics().is_empty());
    assert!(restored.truncated());
    assert!(!restored.has_errors());
    assert_eq!(
        restored.summary(),
        "validation passed (additional diagnostics omitted)"
    );
}

#[test]
fn positive_limit_warning_only_report_remains_non_fatal() {
    let limits = LoadLimits::default().with_max_diagnostics(1);
    let mut report = ValidationReport::new(&limits);

    report.push(diagnostic("warning/one", Severity::Warning));
    report.push(diagnostic("warning/two", Severity::Warning));

    let restored = json_roundtrip(&report);
    assert_eq!(restored.get_diagnostics().len(), 1);
    assert!(restored.truncated());
    assert!(!restored.has_errors());
}

#[test]
fn report_contract_error_counts_only_error_diagnostics() {
    let limits = LoadLimits::default().with_max_diagnostics(3);
    let mut report = ValidationReport::new(&limits);
    report.push(diagnostic("warning/one", Severity::Warning));
    report.push(diagnostic("error/one", Severity::Error));
    report.push(diagnostic("error/two", Severity::Error));

    assert_eq!(
        report.into_error().to_string(),
        "validation failed with 2 error(s): position is invalid"
    );
}

#[test]
fn restore_checks_cap_status_pointer_and_version() {
    let limits = LoadLimits::default().with_max_diagnostics(1);
    let oversized =
        br#"{"max_diagnostics":2,"has_errors":false,"truncated":false,"diagnostics":[]}"#;
    assert!(matches!(
        ValidationReport::from_slice(oversized, &limits),
        Err(ContractError::LimitExceeded {
            what: "diagnostics",
            ..
        })
    ));
    for invalid in [
        json!({"max_diagnostics": 1, "has_errors": true, "truncated": false, "diagnostics": []}),
        json!({"max_diagnostics": 0, "has_errors": true, "truncated": true, "diagnostics": [diagnostic("a", Severity::Error)]}),
        json!({"max_diagnostics": 1, "has_errors": false, "truncated": true, "diagnostics": [diagnostic("b", Severity::Error)]}),
        json!({"max_diagnostics": 1, "has_errors": false, "truncated": false, "diagnostics": [], "extra": true}),
        json!({"truncated": true, "diagnostics": []}),
    ] {
        assert!(serde_json::from_value::<ValidationReport>(invalid).is_err());
    }
    for invalid in ["#/", "/a~", "/a~3", "name"] {
        let mut raw = serde_json::to_value(diagnostic("test", Severity::Error)).unwrap();
        raw["pointer"] = json!(invalid);
        assert!(serde_json::from_value::<Diagnostic>(raw).is_err());
    }
    let mut raw = serde_json::to_value(diagnostic("test", Severity::Error)).unwrap();
    raw["expected_version"] = json!(0);
    assert!(serde_json::from_value::<Diagnostic>(raw).is_err());
}

#[test]
fn merge_preserves_omitted_errors_and_escapes_nested_keys() {
    let mut outer = ValidationReport::default();
    let mut inner = ValidationReport::new(&LoadLimits::default().with_max_diagnostics(0));
    inner.push(diagnostic("lost", Severity::Error));
    outer.merge(inner, &["a"]);
    assert!(outer.truncated());
    assert!(outer.has_errors());
    assert!(outer.get_diagnostics().is_empty());
    let mut second = ValidationReport::default();
    second.push(diagnostic("kept", Severity::Warning));
    outer.merge(second, &["a/b~", ""]);
    assert_eq!(
        outer.get_diagnostics()[0].pointer.as_deref(),
        Some("/a~1b~0//positions/0")
    );
    assert!(json_roundtrip(&outer).has_errors());
}
