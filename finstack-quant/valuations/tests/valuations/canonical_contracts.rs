//! Canonical bytes, hashes, and insertion-order invariance for valuation contracts.

use finstack_quant_calibration::api::schema::CalibrationEnvelope;
use finstack_quant_core::canonical::to_canonical_bytes;
use finstack_quant_core::contract::LoadLimits;
use finstack_quant_valuations::instruments::json_loader::InstrumentEnvelope;
use finstack_quant_valuations::pricer::validate_instrument_json;

#[test]
fn instrument_validation_preserves_bond_and_bermudan_swaption_types() {
    for (tag, json) in [
        (
            "bond",
            include_str!("../instruments/json_examples/bond.json"),
        ),
        (
            "bermudan_swaption",
            include_str!("../instruments/json_examples/bermudan_swaption.json"),
        ),
    ] {
        let canonical = validate_instrument_json(json, None, None).expect("valid envelope");
        let value: serde_json::Value = serde_json::from_str(&canonical).expect("JSON");
        assert_eq!(value["instrument"]["type"], tag);
    }
}

#[test]
fn validate_revolving_credit_rejects_invalid_floating_rate_spec() {
    let json = include_str!("../instruments/json_examples/revolving_credit.json");
    validate_instrument_json(json, None, None).expect("valid revolving credit");
    let mut value: serde_json::Value = serde_json::from_str(json).expect("JSON");
    let gearing = &mut value["instrument"]["spec"]["rate"]["floating"]["gearing"];
    assert_eq!(*gearing, "1");
    *gearing = serde_json::json!("0");
    assert!(validate_instrument_json(&value.to_string(), None, None).is_err());
}

fn document_with_replacement(document: &str, from: &str, to: &str) -> Vec<u8> {
    serde_json::to_string(
        &serde_json::from_str::<serde_json::Value>(document).expect("canonical fixture parses"),
    )
    .expect("canonical fixture serializes")
    .replace(from, to)
    .into_bytes()
}

#[test]
fn instrument_envelope_has_golden_canonical_bytes_hash_and_order_invariance() {
    let first_bytes = document_with_replacement(
        include_str!("../data/canonical/instrument.json"),
        r#""attributes":{"meta":{"desk":"rates","source":"golden"}}"#,
        r#""attributes":{"meta":{"desk":"rates","source":"golden"}}"#,
    );
    let second_bytes = document_with_replacement(
        include_str!("../data/canonical/instrument.json"),
        r#""attributes":{"meta":{"desk":"rates","source":"golden"}}"#,
        r#""attributes":{"meta":{"source":"golden","desk":"rates"}}"#,
    );
    InstrumentEnvelope::from_slice_strict(&first_bytes, &LoadLimits::default())
        .expect("first instrument is strictly valid");
    InstrumentEnvelope::from_slice_strict(&second_bytes, &LoadLimits::default())
        .expect("second instrument is strictly valid");
    let first: InstrumentEnvelope =
        serde_json::from_slice(&first_bytes).expect("first envelope parses");
    let second: InstrumentEnvelope =
        serde_json::from_slice(&second_bytes).expect("second envelope parses");

    let canonical = to_canonical_bytes(&first).expect("instrument canonicalizes");
    assert_eq!(
        canonical,
        include_str!("../data/canonical/instrument.json")
            .trim()
            .as_bytes()
    );
    assert_eq!(
        first.content_hash().expect("instrument hashes"),
        include_str!("../data/canonical/instrument.sha256").trim()
    );
    assert_eq!(
        canonical,
        to_canonical_bytes(&second).expect("reverse-order instrument canonicalizes")
    );
}

#[test]
fn calibration_envelope_has_golden_canonical_bytes_hash_and_order_invariance() {
    let first_bytes = document_with_replacement(
        include_str!("../data/canonical/calibration.json"),
        r#""quote_sets":{"eur":[],"usd":[]}"#,
        r#""quote_sets":{"usd":[],"eur":[]}"#,
    );
    let second_bytes = document_with_replacement(
        include_str!("../data/canonical/calibration.json"),
        r#""quote_sets":{"eur":[],"usd":[]}"#,
        r#""quote_sets":{"eur":[],"usd":[]}"#,
    );
    assert_ne!(
        first_bytes, second_bytes,
        "fixture must exercise different key orders"
    );
    let (first, first_report) =
        CalibrationEnvelope::from_slice_strict(&first_bytes, &LoadLimits::default())
            .expect("first calibration is strictly valid");
    let (second, second_report) =
        CalibrationEnvelope::from_slice_strict(&second_bytes, &LoadLimits::default())
            .expect("second calibration is strictly valid");
    assert!(!first_report.has_errors());
    assert!(!second_report.has_errors());

    let canonical = to_canonical_bytes(&first).expect("calibration canonicalizes");
    assert_eq!(
        canonical,
        include_str!("../data/canonical/calibration.json")
            .trim()
            .as_bytes()
    );
    assert_eq!(
        first.content_hash().expect("calibration hashes"),
        include_str!("../data/canonical/calibration.sha256").trim()
    );
    assert_eq!(
        canonical,
        to_canonical_bytes(&second).expect("reverse-order calibration canonicalizes")
    );
}
