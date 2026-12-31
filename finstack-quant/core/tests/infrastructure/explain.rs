//! Trace budgets, diagnostic admission and restoration.

use finstack_quant_core::{
    currency::Currency,
    explain::{CashflowProjection, ExplainOpts, ExplanationTrace, TraceEntry},
};
use serde_json::json;

#[test]
fn published_trace_and_entry_definitions_are_not_self_references() {
    let schema = serde_json::to_value(schemars::schema_for!(Vec<ExplanationTrace>)).unwrap();
    let definitions = &schema["$defs"];
    let trace = &definitions["ExplanationTrace"];
    assert_eq!(trace["properties"]["entries"]["type"], "array");
    assert_eq!(trace["properties"]["max_entries"]["type"], "integer");
    let entry = &definitions["TraceEntry"];
    assert!(entry["oneOf"].is_array() || entry["anyOf"].is_array());
}

#[test]
fn explicit_portable_controls() {
    assert!(!ExplainOpts::default().enabled);
    assert_eq!(
        ExplainOpts::enabled(),
        ExplainOpts {
            enabled: true,
            max_entries: 1000
        }
    );
    for bad in [
        json!({"enabled":true}),
        json!({"enabled":true,"max_entries":null}),
        json!({"enabled":true,"max_entries":4294967296_u64}),
        json!({"enabled":true,"max_entries":1,"unknown":true}),
    ] {
        assert!(serde_json::from_value::<ExplainOpts>(bad).is_err());
    }
}

#[test]
fn restored_false_becomes_true_on_omission_and_propagates_after_merge() {
    let mut child: ExplanationTrace = serde_json::from_value(
        json!({"type":"child","max_entries":0,"truncated":false,"entries":[]}),
    )
    .unwrap();
    child
        .push(|| panic!("full traces must not build optional details"))
        .unwrap();
    assert!(child.is_truncated());
    let mut parent = ExplanationTrace::new("calibration", 1).unwrap();
    parent.merge(&child).unwrap();
    parent
        .push(|| TraceEntry::step("first", "first step", Some(json!({"k":"v"}))))
        .unwrap();
    parent
        .push(|| TraceEntry::step("second", "second step", None))
        .unwrap();
    let restored: ExplanationTrace =
        serde_json::from_str(&serde_json::to_string(&parent).unwrap()).unwrap();
    assert!(restored.is_truncated());
    assert_eq!(restored.get_entries().len(), 1);
    assert!(
        matches!(restored.get_entries()[0].get_step(),Some(("first",_,Some(m))) if m["k"]=="v")
    );
}

#[test]
fn restoration_rejects_overflow_inconsistency_and_invalid_steps() {
    for wire in [
        json!({"type":" ","max_entries":0,"truncated":false,"entries":[]}),
        json!({"type":"pricing","max_entries":0,"truncated":false,"entries":[],"total_entries":1}),
        json!({"type":"pricing","max_entries":1,"truncated":false,"entries":[],"unknown":true}),
        json!({"type":"pricing","max_entries":0,"truncated":true,"entries":[{"kind":"computation_step","name":"x","description":"step"}]}),
        json!({"type":"pricing","max_entries":1,"truncated":false,"entries":[{"kind":"computation_step","name":" ","description":"step"}]}),
    ] {
        assert!(serde_json::from_value::<ExplanationTrace>(wire).is_err());
    }
}

#[test]
fn checked_payment_projection_preserves_currency_and_credit_views() {
    let row = CashflowProjection {
        date: time::macros::date!(2025 - 01 - 15),
        cashflow_amount: 50000.,
        cashflow_currency: Currency::USD,
        discount_factor: Some(0.95),
        pv_amount: 47500.,
        pv_currency: Currency::USD,
        curve_id: "USD_GOVT".into(),
        survival_probability: Some(0.99),
    };
    let entry = TraceEntry::cashflow_pv(row.clone()).unwrap();
    let wire = serde_json::to_value(&entry).unwrap();
    assert_eq!(wire["kind"], "cashflow_pv");
    assert_eq!(wire["date"], "2025-01-15");
    let restored: TraceEntry = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(restored.get_cashflow().unwrap().pv_amount, 47500.);
    for (field, bad) in [
        ("date", json!("2025-02-30")),
        ("cashflow_currency", json!("invalid")),
        ("pv_currency", json!("invalid")),
        ("discount_factor", json!(0.)),
        ("cashflow_amount", json!(null)),
        ("curve_id", json!(" ")),
        ("survival_probability", json!(1.01)),
    ] {
        let mut invalid = wire.clone();
        invalid[field] = bad;
        assert!(
            serde_json::from_value::<TraceEntry>(invalid).is_err(),
            "{field}"
        );
    }
    assert!(
        TraceEntry::cashflow_pv(CashflowProjection {
            pv_amount: f64::NAN,
            ..row
        })
        .is_err()
    );
}
