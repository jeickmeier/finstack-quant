//! Wire format of the bond future and its deliverables.

use super::fixtures::{create_test_bond_future, treasury};
use finstack_quant_valuations_core::instruments::Position;
use finstack_quant_valuations_fixed_income::bond_future::{BondFuture, DeliverableBond};
use serde_json::{Value, json};
use time::macros::date;

fn deliverable() -> DeliverableBond {
    DeliverableBond {
        bond: treasury(
            "91282CJJ1",
            0.045,
            date!(2023 - 11 - 15),
            date!(2033 - 11 - 15),
        ),
        conversion_factor: 0.9013,
    }
}

fn wire() -> Value {
    let future = create_test_bond_future(10.0, 110.515_625, Position::Short, vec![deliverable()]);
    serde_json::to_value(future).expect("serialize")
}

fn rejection(document: Value) -> String {
    serde_json::from_value::<BondFuture>(document)
        .expect_err("invalid document")
        .to_string()
}

#[test]
fn round_trip_preserves_the_contract_and_its_bonds() {
    let document = wire();
    assert_eq!(document["deliverable_basket"][0]["bond"]["id"], "91282CJJ1");
    assert_eq!(document["repo_day_count"], "act_360");
    let restored: BondFuture = serde_json::from_value(document.clone()).expect("deserialize");
    assert_eq!(restored.terms.entry_price, 110.515_625);
    assert_eq!(restored.terms.position, Position::Short);
    assert_eq!(
        serde_json::to_value(restored).expect("serialize again"),
        document
    );
}

// schema-rejection-test: BondFuture root `ctd_bond_id`, `ctd_bond`, `contract_specs`; DeliverableBond `bond_id`
#[test]
fn manual_ctd_and_contract_spec_keys_are_rejected() {
    for (key, value) in [
        ("ctd_bond_id", json!("91282CJJ1")),
        ("ctd_bond", wire()["deliverable_basket"][0]["bond"].clone()),
        ("contract_specs", json!({"standard_coupon": 0.06})),
    ] {
        let mut document = wire();
        document[key] = value;
        assert!(rejection(document).contains(key), "{key}");
    }
    let mut document = wire();
    document["deliverable_basket"][0]["bond_id"] = json!("91282CJJ1");
    assert!(rejection(document).contains("bond_id"));
}

#[test]
fn wire_requires_a_supported_repo_day_count() {
    for value in ["act_360", "act_365f"] {
        let mut document = wire();
        document["repo_day_count"] = json!(value);
        assert!(serde_json::from_value::<BondFuture>(document).is_ok());
    }
    for value in [json!("act360"), json!("30_360"), Value::Null] {
        let mut document = wire();
        document["repo_day_count"] = value;
        assert!(serde_json::from_value::<BondFuture>(document).is_err());
    }
    let mut document = wire();
    document
        .as_object_mut()
        .expect("object")
        .remove("repo_day_count");
    assert!(rejection(document).contains("repo_day_count"));
}

#[test]
fn wire_enforces_validation() {
    let mut document = wire();
    document["deliverable_basket"] = json!([]);
    assert!(rejection(document).contains("deliverable_basket cannot be empty"));

    let mut document = wire();
    document["terms"]["last_trading_date"] = json!("2030-01-01");
    assert!(serde_json::from_value::<BondFuture>(document).is_err());

    let mut invalid = deliverable();
    invalid.conversion_factor = -1.0;
    assert!(serde_json::to_value(invalid).is_err());
    let mut document = serde_json::to_value(deliverable()).expect("serialize");
    document["conversion_factor"] = json!(0.0);
    assert!(serde_json::from_value::<DeliverableBond>(document).is_err());

    let mut empty = create_test_bond_future(10.0, 110.0, Position::Long, vec![deliverable()]);
    empty.deliverable_basket.clear();
    assert!(serde_json::to_value(empty).is_err());
}
