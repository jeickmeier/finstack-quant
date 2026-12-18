use super::*;
use crate::constants::PENALTY;

#[test]
fn test_for_type_with_tolerance_success() {
    // All residuals within tolerance
    let mut residuals = BTreeMap::new();
    residuals.insert("quote_1Y".to_string(), 1e-10);
    residuals.insert("quote_2Y".to_string(), 5e-11);
    residuals.insert("quote_5Y".to_string(), 2e-10);

    let report = CalibrationReport::for_type_with_tolerance("yield_curve", residuals, 10, 1e-8);

    assert!(
        report.success,
        "Should succeed when all residuals within tolerance"
    );
    assert!(
        report.convergence_reason.contains("converged"),
        "Reason should indicate convergence: {}",
        report.convergence_reason
    );
    assert!(
        report.max_residual < 1e-8,
        "Max residual should be computed correctly"
    );
}

#[test]
fn test_for_type_with_tolerance_fails_exceeds_tolerance() {
    // One residual exceeds tolerance
    let mut residuals = BTreeMap::new();
    residuals.insert("quote_1Y".to_string(), 1e-10);
    residuals.insert("quote_2Y".to_string(), 1e-6); // Exceeds 1e-8 tolerance
    residuals.insert("quote_5Y".to_string(), 2e-10);

    let report = CalibrationReport::for_type_with_tolerance("yield_curve", residuals, 10, 1e-8);

    assert!(
        !report.success,
        "Should fail when residual exceeds tolerance"
    );
    assert!(
        report.convergence_reason.contains("failed"),
        "Reason should indicate failure: {}",
        report.convergence_reason
    );
    assert!(
        report.convergence_reason.contains("exceeds tolerance"),
        "Reason should explain the tolerance breach: {}",
        report.convergence_reason
    );
}

#[test]
fn test_for_type_with_tolerance_fails_penalty_values() {
    // One residual contains PENALTY value indicating solver failure
    let penalty = PENALTY;
    let mut residuals = BTreeMap::new();
    residuals.insert("quote_1Y".to_string(), 1e-10);
    residuals.insert("quote_2Y_failed".to_string(), penalty); // PENALTY value
    residuals.insert("quote_5Y".to_string(), 2e-10);

    let report = CalibrationReport::for_type_with_tolerance("yield_curve", residuals, 10, 1e-8);

    assert!(!report.success, "Should fail when PENALTY value present");
    assert!(
        report.convergence_reason.contains("failed"),
        "Reason should indicate failure: {}",
        report.convergence_reason
    );
    assert!(
        report.convergence_reason.contains("penalty"),
        "Reason should mention penalty values: {}",
        report.convergence_reason
    );
    assert!(
        report.convergence_reason.contains("quote_2Y_failed"),
        "Reason should identify the failing instrument: {}",
        report.convergence_reason
    );
}

#[test]
fn test_for_type_with_tolerance_fails_non_finite() {
    // Non-finite residual (infinity)
    let mut residuals = BTreeMap::new();
    residuals.insert("quote_1Y".to_string(), 1e-10);
    residuals.insert("quote_2Y_inf".to_string(), f64::INFINITY);
    residuals.insert("quote_5Y".to_string(), 2e-10);

    let report = CalibrationReport::for_type_with_tolerance("yield_curve", residuals, 10, 1e-8);

    assert!(!report.success, "Should fail when infinity present");
    assert!(
        report.convergence_reason.contains("penalty"),
        "Non-finite values should be treated as penalty failures: {}",
        report.convergence_reason
    );
}

#[test]
fn test_for_type_with_tolerance_serialization() {
    let mut residuals = BTreeMap::new();
    residuals.insert("quote_1Y".to_string(), 1e-10);

    let report = CalibrationReport::for_type_with_tolerance("yield_curve", residuals, 10, 1e-8);

    // Test JSON round-trip
    let json = serde_json::to_string(&report).expect("Serialization should succeed");
    let deserialized: CalibrationReport =
        serde_json::from_str(&json).expect("Deserialization should succeed");

    assert_eq!(report.success, deserialized.success);
    assert_eq!(report.convergence_reason, deserialized.convergence_reason);
    assert_eq!(report.success_tolerance, deserialized.success_tolerance);
}

#[test]
fn rms_residual_computation_is_correct() {
    let residuals = vec![3.0, 4.0];
    let diag = CalibrationDiagnostics::from_residuals(&residuals);

    // RMS of [3.0, 4.0] = sqrt((9 + 16) / 2) = sqrt(12.5) = 3.5355...
    let expected_rms = (12.5_f64).sqrt();
    assert!(
        (diag.rms_residual - expected_rms).abs() < 1e-12,
        "Expected RMS {expected_rms}, got {}",
        diag.rms_residual
    );
    assert!((diag.max_residual - 4.0).abs() < 1e-12);
}

#[test]
fn rms_residual_computation_single_value() {
    let residuals = vec![5.0];
    let diag = CalibrationDiagnostics::from_residuals(&residuals);
    assert!((diag.rms_residual - 5.0).abs() < 1e-12);
    assert!((diag.max_residual - 5.0).abs() < 1e-12);
}

#[test]
fn rms_residual_computation_empty() {
    let residuals: Vec<f64> = vec![];
    let diag = CalibrationDiagnostics::from_residuals(&residuals);
    assert!((diag.rms_residual - 0.0).abs() < 1e-12);
    assert!((diag.max_residual - 0.0).abs() < 1e-12);
}

#[test]
fn diagnostics_none_when_compute_diagnostics_false_for_type() {
    let mut residuals = BTreeMap::new();
    residuals.insert("quote_1Y".to_string(), 1e-10);
    let report = CalibrationReport::for_type_with_tolerance("yield_curve", residuals, 10, 1e-8);
    assert!(
        report.diagnostics.is_none(),
        "for_type_with_tolerance should not produce diagnostics"
    );
}

#[test]
fn report_with_diagnostics_roundtrip() {
    let mut residuals = BTreeMap::new();
    residuals.insert("1Y".to_string(), 1e-10);

    let diagnostics = CalibrationDiagnostics {
        per_quote: vec![QuoteQuality {
            quote_label: "1Y".to_string(),
            quote_value: Some(0.0),
            residual: 1e-10,
            sensitivity: Some(-1.0),
            sensitivity_unavailable_reason: None,
        }],
        condition_number: Some(42.0),
        numerical_rank: Some(1),
        conditioning_unavailable_reason: None,
        jacobian: None,
        max_residual: 1e-10,
        rms_residual: 1e-10,
    };

    let report =
        CalibrationReport::new(residuals, 10, true, "Converged").with_diagnostics(diagnostics);

    let json = serde_json::to_string(&report).expect("Serialization should succeed");
    let deser: CalibrationReport =
        serde_json::from_str(&json).expect("Deserialization should succeed");

    assert!(deser.diagnostics.is_some());
    let d = deser.diagnostics.expect("diagnostics");
    assert_eq!(d.per_quote.len(), 1);
    assert_eq!(d.per_quote[0].quote_label, "1Y");
    assert!((d.condition_number.expect("condition_number") - 42.0).abs() < 1e-10);
}

// Penalty-flag regression tests.
//
// `fill_penalty` in `global.rs` computes `PENALTY * (d/(1+d))` for a small
// bound violation `d`. For tiny `d`, this value can be much less than
// `RESIDUAL_PENALTY_ABS_MIN = PENALTY * 0.5 = 5e5`. The threshold-only
// detection in `compute_residual_diagnostics` then misses these "small penalty"
// residuals and reports a successful calibration with a misleading RMSE.
//
// The fix adds `CalibrationReport::with_has_penalty_residuals(bool)` so that
// callers who KNOW bounds were violated can mark the report explicitly, without
// relying on magnitude alone. The report honors this flag over the threshold.

/// A residual smaller than `RESIDUAL_PENALTY_ABS_MIN` but produced by
/// `fill_penalty` is not recognized by the threshold check alone.
#[test]
fn small_penalty_residual_not_recognized_without_explicit_flag() {
    // Simulate a tiny bound violation: d=1e-4, penalty = PENALTY * d/(1+d) ≈ 100.
    let d = 1e-4_f64;
    let small_penalty = PENALTY * (d / (1.0 + d));

    // Verify this value is below the threshold (confirming the gap exists).
    assert!(
        small_penalty < crate::constants::RESIDUAL_PENALTY_ABS_MIN,
        "test setup: small_penalty={small_penalty} should be below RESIDUAL_PENALTY_ABS_MIN={}",
        crate::constants::RESIDUAL_PENALTY_ABS_MIN
    );

    let mut residuals = BTreeMap::new();
    residuals.insert("quote_1Y".to_string(), 1e-10); // normal
    residuals.insert("quote_2Y_penalty".to_string(), small_penalty); // small penalty

    // Without the fix: report does NOT flag this as a penalty; it shows a
    // "large residual" failure but the convergence_reason says "exceeds tolerance",
    // not "penalty values detected". The user cannot distinguish a genuine bad fit
    // from a bound violation.
    let report = CalibrationReport::for_type_with_tolerance(
        "global_fit",
        residuals,
        10,
        1e-8, // small_penalty (≈100) >> tolerance (1e-8)
    );

    // Post-fix (threshold path): still fails (residual > tolerance), but the
    // convergence_reason should NOT say "penalty" for the threshold-only path.
    // This confirms the threshold gap still exists (it requires explicit flagging).
    assert!(
        !report.success,
        "report should fail since small_penalty >> tolerance"
    );
    // The gap: without an explicit flag, the report doesn't say "penalty".
    assert!(
        !report.convergence_reason.contains("penalty"),
        "threshold-based detection missed small penalty residual; \
         convergence_reason says: {}",
        report.convergence_reason
    );
}

/// `with_has_penalty_residuals(true)` must override threshold detection
/// and flag the calibration as having penalty residuals.
#[test]
fn explicit_has_penalty_flag_overrides_threshold_detection() {
    let d = 1e-4_f64;
    let small_penalty = PENALTY * (d / (1.0 + d));

    let mut residuals = BTreeMap::new();
    residuals.insert("quote_1Y".to_string(), 1e-10);
    residuals.insert("quote_2Y_penalty".to_string(), small_penalty);

    // With explicit flag: report must mark success=false and explain penalty.
    let report = CalibrationReport::for_type_with_tolerance("global_fit", residuals, 10, 1e-8)
        .with_has_penalty_residuals(true);

    assert!(
        !report.success,
        "with_has_penalty_residuals(true) should mark calibration as failed"
    );
    assert!(
        report.convergence_reason.contains("penalty"),
        "with_has_penalty_residuals(true) should produce a penalty-mentioning reason; got: {}",
        report.convergence_reason
    );
}

/// `with_has_penalty_residuals(false)` must not change the outcome for
/// a normal calibration (no regression on clean path).
#[test]
fn explicit_no_penalty_flag_does_not_regress_clean_calibration() {
    let mut residuals = BTreeMap::new();
    residuals.insert("quote_1Y".to_string(), 1e-10);
    residuals.insert("quote_5Y".to_string(), 2e-10);

    let report = CalibrationReport::for_type_with_tolerance("yield_curve", residuals, 10, 1e-8)
        .with_has_penalty_residuals(false);

    assert!(
        report.success,
        "with_has_penalty_residuals(false) should not break a clean calibration"
    );
    assert!(
        report.convergence_reason.contains("converged"),
        "clean calibration should still converge: {}",
        report.convergence_reason
    );
}

#[test]
fn test_for_type_with_tolerance_preserves_typed_tolerance() {
    let residuals = BTreeMap::new();
    let tolerance = 1e-8;

    let report = CalibrationReport::for_type_with_tolerance("yield_curve", residuals, 0, tolerance);

    assert_eq!(report.success_tolerance, Some(tolerance));
    assert!(!report.metadata.contains_key("tolerance"));
    assert!(!report.metadata.contains_key("success_tolerance"));
    assert!(
        report.metadata.contains_key("type"),
        "Metadata should include type"
    );
    assert_eq!(
        report.metadata.get("type"),
        Some(&"yield_curve".to_string())
    );
}

#[test]
fn typed_method_and_units_round_trip_without_metadata_mirror() {
    let residuals = BTreeMap::from([("Q1".to_string(), 1e-10)]);
    let report = CalibrationReport::for_type_with_tolerance("yield_curve", residuals, 3, 1e-8)
        .with_solver_method(SolverMethod::SequentialBootstrap)
        .with_residual_units(ResidualUnits::PvPerUnitNotional);
    assert!(!report.metadata.contains_key("residual_units"));

    let json = serde_json::to_value(&report).expect("serialize report");
    assert_eq!(json["solver_method"], "sequential_bootstrap");
    assert_eq!(json["residual_units"], "pv_per_unit_notional");
    let restored: CalibrationReport = serde_json::from_value(json).expect("deserialize");
    assert_eq!(
        restored.solver_method,
        Some(SolverMethod::SequentialBootstrap)
    );
    assert_eq!(
        restored.residual_units,
        Some(ResidualUnits::PvPerUnitNotional)
    );

    let manual = CalibrationReport::new(BTreeMap::new(), 0, true, "Manually authored report");
    let json = serde_json::to_value(&manual).expect("serialize manual report");
    assert!(json.get("solver_method").is_none());
    assert!(json.get("residual_units").is_none());
    let restored: CalibrationReport = serde_json::from_value(json).expect("manual report");
    assert!(restored.solver_method.is_none());
    assert!(restored.residual_units.is_none());
}

#[test]
fn scaled_report_rmse_preserves_tiny_and_huge_residual_magnitudes() {
    for mag in [1.0e-240, 2.0e-240, 1.0e-200, 1.0e200, 1.0e240] {
        let diag = CalibrationDiagnostics::from_residuals(&[mag]);
        assert_eq!(diag.max_residual, mag);
        assert_eq!(diag.rms_residual, mag);

        let report = CalibrationReport::for_type_with_tolerance(
            "test",
            BTreeMap::from([("Q1".to_string(), mag)]),
            1,
            1.0e250,
        );
        assert_eq!(report.max_residual, mag);
        assert_eq!(report.rmse, mag);
    }
    let small_a = finstack_quant_core::math::summation::scaled_norm(&[1.0e-240]).unwrap();
    let small_b = finstack_quant_core::math::summation::scaled_norm(&[2.0e-240]).unwrap();
    assert!(small_a < small_b);
    assert_eq!(small_a, 1.0e-240);
    assert_eq!(small_b, 2.0e-240);
}
