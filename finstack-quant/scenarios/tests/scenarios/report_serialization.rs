//! Report serialization tests for scenarios.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_scenarios::RollForwardReport;
use indexmap::IndexMap;
use time::macros::date;

fn roundtrip_json<T>(value: &T) -> T
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let json = serde_json::to_string(value).expect("serialization should succeed");
    serde_json::from_str(&json).expect("deserialization should succeed")
}

fn assert_roundtrip_value<T>(value: &T)
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let restored = roundtrip_json(value);
    assert_eq!(
        serde_json::to_value(value).expect("value serialization should succeed"),
        serde_json::to_value(&restored).expect("value reserialization should succeed")
    );
}

#[test]
fn test_roll_forward_report_roundtrip() {
    let mut total_carry = IndexMap::new();
    total_carry.insert(
        Currency::USD,
        Money::new(1250.0, Currency::USD).expect("valid money fixture"),
    );

    let instrument_carry = Money::new(500.0, Currency::USD).expect("valid money fixture");

    assert_roundtrip_value(&RollForwardReport {
        old_date: date!(2025 - 01 - 01),
        new_date: date!(2025 - 02 - 01),
        days: 31,
        instrument_carry: vec![("BOND_A".to_string(), instrument_carry)],
        total_carry,
        failed_instruments: vec![("LOAN_B".to_string(), "missing carry inputs".to_string())],
    });
}

#[test]
fn test_roll_forward_report_rejects_unknown_fields() {
    let mut value = serde_json::to_value(RollForwardReport {
        old_date: date!(2025 - 01 - 01),
        new_date: date!(2025 - 02 - 01),
        days: 31,
        instrument_carry: vec![],
        total_carry: IndexMap::new(),
        failed_instruments: vec![],
    })
    .expect("serialization should succeed");
    value
        .as_object_mut()
        .expect("object")
        .insert("unexpected".into(), serde_json::json!(1));
    let err = serde_json::from_value::<RollForwardReport>(value)
        .expect_err("unknown field must be rejected");
    assert!(err.to_string().contains("unexpected"), "{err}");
}
