//! Public report rows, optional fields and diagnostic serialization.

use finstack_quant_calibration::{
    CalibrationDiagnostics, CalibrationReport, DiagnosticUnavailableReason, QuoteQuality,
    ResidualUnits, SolverMethod,
};
use std::collections::BTreeMap;

#[test]
fn quote_rows_fall_back_to_residual_only_rows() {
    let residuals: BTreeMap<String, f64> =
        [("B".to_string(), -2e-6), ("A".to_string(), 1e-6)].into();
    let mut report = CalibrationReport::new(residuals, 3, true, "converged");
    let rows = report.quote_rows();
    assert_eq!(
        rows.iter()
            .map(|row| row.quote_label.as_str())
            .collect::<Vec<_>>(),
        ["A", "B"]
    );
    assert_eq!(rows[0].residual, 1e-6);
    assert!(rows[0].quote_value.is_none() && rows[0].sensitivity.is_none());
    assert_eq!(
        rows[0].sensitivity_unavailable_reason,
        Some(DiagnosticUnavailableReason::NotComputed)
    );

    let measured = QuoteQuality {
        quote_label: "A".to_string(),
        quote_value: Some(0.05),
        residual: 1e-6,
        sensitivity: Some(-2.0),
        sensitivity_unavailable_reason: None,
    };
    report.diagnostics = Some(CalibrationDiagnostics {
        per_quote: vec![measured],
        condition_number: None,
        numerical_rank: None,
        conditioning_unavailable_reason: Some(DiagnosticUnavailableReason::NotComputed),
        jacobian: None,
        max_residual: 1e-6,
        rms_residual: 1e-6,
    });
    let rows = report.quote_rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].quote_value, Some(0.05));
    assert_eq!(rows[0].sensitivity, Some(-2.0));
}

#[test]
fn omitted_optional_report_fields_round_trip_as_absent_keys() {
    let report = CalibrationReport::new(BTreeMap::new(), 1, true, "converged");
    let value = serde_json::to_value(&report).expect("report serializes");
    for key in ["validation_error", "explanation"] {
        assert!(value.get(key).is_none(), "{key} is omitted, not null");
    }
    let back: CalibrationReport = serde_json::from_value(value).expect("absent keys default");
    assert!(back.validation_error.is_none());
    assert!(back.explanation.is_none());
}

#[test]
fn diagnostics_serde_roundtrip() {
    let diagnostics = CalibrationDiagnostics {
        per_quote: vec![
            QuoteQuality {
                quote_label: "USD-1Y-SWAP".to_string(),
                quote_value: Some(0.05),
                residual: 1e-7,
                sensitivity: Some(12.5),
                sensitivity_unavailable_reason: None,
            },
            QuoteQuality {
                quote_label: "USD-5Y-SWAP".to_string(),
                quote_value: Some(0.06),
                residual: -2e-7,
                sensitivity: Some(-8.3),
                sensitivity_unavailable_reason: None,
            },
        ],
        condition_number: Some(1234.5),
        numerical_rank: Some(2),
        conditioning_unavailable_reason: None,
        jacobian: Some(vec![
            vec![Some(5.2), Some(0.1)],
            vec![Some(0.0), Some(-8.3)],
        ]),
        max_residual: 2e-7,
        rms_residual: 1.58e-7,
    };

    let json = serde_json::to_string(&diagnostics).expect("Serialization should succeed");
    let deser: CalibrationDiagnostics =
        serde_json::from_str(&json).expect("Deserialization should succeed");

    assert_eq!(deser.per_quote.len(), 2);
    assert_eq!(deser.per_quote[0].quote_label, "USD-1Y-SWAP");
    assert_eq!(deser.per_quote[1].quote_label, "USD-5Y-SWAP");
    assert!((deser.per_quote[0].residual - 1e-7).abs() < 1e-15);
    assert!((deser.per_quote[1].sensitivity.expect("signed") + 8.3).abs() < 1e-10);
    assert!((deser.condition_number.expect("condition_number") - 1234.5).abs() < 1e-10);
    assert_eq!(deser.numerical_rank, Some(2));
    assert_eq!(deser.conditioning_unavailable_reason, None);
    assert_eq!(
        deser.jacobian.as_ref().expect("jacobian"),
        &vec![vec![Some(5.2), Some(0.1)], vec![Some(0.0), Some(-8.3)]]
    );
    assert!((deser.max_residual - 2e-7).abs() < 1e-15);
    assert!((deser.rms_residual - 1.58e-7).abs() < 1e-15);
}

#[test]
fn diagnostics_serde_roundtrip_with_none_fields() {
    let diagnostics = CalibrationDiagnostics {
        per_quote: vec![],
        condition_number: None,
        numerical_rank: None,
        conditioning_unavailable_reason: None,
        jacobian: None,
        max_residual: 0.0,
        rms_residual: 0.0,
    };

    let json = serde_json::to_string(&diagnostics).expect("Serialization should succeed");
    // Verify that None fields are skipped in JSON.
    assert!(!json.contains("condition_number"));
    assert!(!json.contains("numerical_rank"));
    assert!(!json.contains("conditioning_unavailable_reason"));
    assert!(!json.contains("jacobian"));

    let deser: CalibrationDiagnostics =
        serde_json::from_str(&json).expect("Deserialization should succeed");
    assert!(deser.condition_number.is_none());
    assert!(deser.numerical_rank.is_none());
    assert!(deser.conditioning_unavailable_reason.is_none());
    assert!(deser.jacobian.is_none());
}

#[test]
fn diagnostics_none_when_compute_diagnostics_false() {
    // Default CalibrationReport should have diagnostics = None.
    let mut residuals = BTreeMap::new();
    residuals.insert("1Y".to_string(), 1e-12);
    let report = CalibrationReport::new(residuals, 10, true, "Converged");
    assert!(
        report.diagnostics.is_none(),
        "Diagnostics should be None by default (compute_diagnostics = false)"
    );
}

#[test]
fn quote_quality_struct_construction_and_access() {
    let qq = QuoteQuality {
        quote_label: "EUR-3M-DEPOSIT".to_string(),
        quote_value: Some(0.025),
        residual: 3e-7,
        sensitivity: Some(15.2),
        sensitivity_unavailable_reason: None,
    };

    assert_eq!(qq.quote_label, "EUR-3M-DEPOSIT");
    assert_eq!(qq.quote_value, Some(0.025));
    assert!((qq.residual - 3e-7).abs() < 1e-15);
    assert!((qq.sensitivity.expect("sens") - 15.2).abs() < 1e-10);

    // Verify Clone works.
    let cloned = qq.clone();
    assert_eq!(cloned.quote_label, qq.quote_label);
    assert!((cloned.residual - qq.residual).abs() < 1e-15);
}

#[test]
fn solver_method_and_residual_units_wire_names_match_serde() {
    for method in [
        SolverMethod::SequentialBootstrap,
        SolverMethod::GlobalFitLmWeightedLsq,
        SolverMethod::PerSliceLeastSquares,
        SolverMethod::ScalarRootFind,
        SolverMethod::ScalarMinimization,
        SolverMethod::PlanExecution,
    ] {
        let json = serde_json::to_string(&method).expect("serialize method");
        assert_eq!(json, format!("\"{}\"", method.as_str()));
    }
    for units in [
        ResidualUnits::PvPerUnitNotional,
        ResidualUnits::QuotedVolatility,
        ResidualUnits::DiscountedUpfrontFraction,
        ResidualUnits::AbsoluteResidualOverStepTolerance,
    ] {
        let json = serde_json::to_string(&units).expect("serialize units");
        assert_eq!(json, format!("\"{}\"", units.as_str()));
    }
}
