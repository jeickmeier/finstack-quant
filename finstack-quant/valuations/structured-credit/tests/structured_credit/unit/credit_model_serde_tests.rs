//! Serde contract of `CreditModelConfig`: closed when read on its own, and
//! still read key by key where it is flattened into an instrument.
//!
//! serde documents `deny_unknown_fields` as unsupported together with
//! `flatten`, on the outer struct and on the flattened field alike. Both
//! instruments that carry the model use exactly that combination, so these
//! tests are the evidence that it behaves: every credit key reaches the model,
//! omitting the required deterministic keys is refused, and a misspelt key is
//! refused by the instrument and by the model alike.

use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_models::correlation::RecoverySpec;
use finstack_quant_models::credit::pool::{
    CorrelationStructure, StochasticDefaultSpec, StochasticPrepaySpec,
};
use finstack_quant_valuations_structured_credit::asset_backed_facility::AssetBackedFacility;
use finstack_quant_valuations_structured_credit::structured_credit::{
    CardPortfolioSpec, CreditModelConfig, DelinquencyModel, StructuredCredit,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// Every key of `CreditModelConfig`, in declaration order.
const CREDIT_KEYS: [&str; 10] = [
    "prepayment_spec",
    "default_spec",
    "recovery_spec",
    "stochastic_prepay_spec",
    "stochastic_default_spec",
    "stochastic_recovery_spec",
    "correlation_structure",
    "factor_mean_reversion",
    "delinquency",
    "card",
];

/// A model with all nine keys present and none of them at its default.
fn full_credit_model() -> CreditModelConfig {
    let prepayment_spec = PrepaymentModelSpec::constant_cpr(0.12).expect("valid model");
    let default_spec = DefaultModelSpec::constant_cdr(0.03).expect("valid model");
    CreditModelConfig {
        stochastic_prepay_spec: Some(StochasticPrepaySpec::Deterministic(prepayment_spec.clone())),
        stochastic_default_spec: Some(StochasticDefaultSpec::factor_correlated(
            default_spec.clone(),
            0.5,
            0.5,
        )),
        stochastic_recovery_spec: Some(
            RecoverySpec::logistic_normal(0.4, 1.0416666666666667, 0.4)
                .expect("correlated recovery"),
        ),
        correlation_structure: Some(CorrelationStructure::flat(0.3).expect("correlation")),
        factor_mean_reversion: Some(0.25),
        delinquency: Some(DelinquencyModel::new(
            vec![0.5, 0.5, 0.5],
            vec![0.2, 0.2, 0.2],
        )),
        card: Some(CardPortfolioSpec::new(0.15, 0.18, 0.05)),
        prepayment_spec,
        default_spec,
        recovery_spec: RecoveryModelSpec::constant(0.7, 3).expect("valid model"),
    }
}

fn to_object<T: Serialize>(value: &T) -> Map<String, Value> {
    match serde_json::to_value(value).expect("serializes") {
        Value::Object(object) => object,
        other => panic!("expected a JSON object, got {other}"),
    }
}

/// The instrument's wire form with `model` written over its credit keys.
fn document_with<T: Serialize>(instrument: &T, model: &CreditModelConfig) -> Map<String, Value> {
    let mut document = to_object(instrument);
    for key in CREDIT_KEYS {
        document.remove(key);
    }
    document.extend(to_object(model));
    document
}

/// The credit keys of an instrument's wire form, as the model's own object.
fn credit_keys_of<T: Serialize>(instrument: &T) -> Map<String, Value> {
    let document = to_object(instrument);
    assert!(
        !document.contains_key("credit_model"),
        "the model is flattened; it has no key of its own"
    );
    document
        .into_iter()
        .filter(|(key, _)| CREDIT_KEYS.contains(&key.as_str()))
        .collect()
}

fn read<T: DeserializeOwned>(document: Map<String, Value>) -> Result<T, serde_json::Error> {
    serde_json::from_value(Value::Object(document))
}

fn assert_refuses(error: &serde_json::Error, key: &str) {
    let message = error.to_string();
    assert!(
        message.contains(&format!("unknown field `{key}`")),
        "expected an unknown-field error naming `{key}`, got: {message}"
    );
}

/// All nine keys reach the model through the flatten, and come back unchanged.
fn assert_every_credit_key_is_read<T: Serialize + DeserializeOwned>(instrument: &T) {
    let model = full_credit_model();

    let loaded: T = read(document_with(instrument, &model)).expect("loads with all nine keys");

    assert_eq!(credit_keys_of(&loaded), to_object(&model));
}

/// With no credit key at all the instrument fails deserialization.
fn assert_refuses_missing_credit_keys<T: Serialize + DeserializeOwned>(instrument: &T) {
    let mut document = to_object(instrument);
    for key in CREDIT_KEYS {
        document.remove(key);
    }

    let error = read::<T>(document)
        .err()
        .unwrap_or_else(|| panic!("missing required credit keys must be refused"));
    let message = error.to_string();
    assert!(
        message.contains("missing field `prepayment_spec`")
            || message.contains("missing field `default_spec`")
            || message.contains("missing field `recovery_spec`"),
        "expected missing required credit-model field error, got: {message}"
    );
}

/// A misspelt credit key and an unrelated key are both refused by name.
fn assert_refuses_unknown_keys<T: Serialize + DeserializeOwned>(instrument: &T) {
    for key in ["prepayment_spce", "__probe__"] {
        let mut document = document_with(instrument, &full_credit_model());
        document.insert(key.to_owned(), json!({"curve": "constant", "cpr": 0.2}));

        let error = read::<T>(document)
            .err()
            .unwrap_or_else(|| panic!("`{key}` must be refused"));

        assert_refuses(&error, key);
    }
}

#[test]
fn credit_model_alone_refuses_an_unknown_key() {
    for key in ["prepayment_spce", "__probe__"] {
        let mut document = to_object(&full_credit_model());
        document.insert(key.to_owned(), json!({"curve": "constant", "cpr": 0.2}));

        let error = read::<CreditModelConfig>(document)
            .err()
            .unwrap_or_else(|| panic!("`{key}` must be refused"));

        assert_refuses(&error, key);
    }
}

#[test]
fn credit_model_alone_refuses_an_empty_object() {
    let error = read::<CreditModelConfig>(Map::new()).expect_err("an empty object must be refused");
    assert!(
        error
            .to_string()
            .contains("missing field `prepayment_spec`"),
        "unexpected error: {error}"
    );
}

#[test]
fn credit_model_alone_round_trips_all_nine_keys() {
    let expected = to_object(&full_credit_model());
    assert_eq!(
        expected.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        BTreeSet::from(CREDIT_KEYS),
        "the full model writes exactly the nine keys"
    );

    let model: CreditModelConfig = read(expected.clone()).expect("reads its own wire form");

    assert_eq!(to_object(&model), expected);
}

#[test]
fn structured_credit_reads_every_flattened_credit_key() {
    assert_every_credit_key_is_read(&StructuredCredit::example().expect("example deal"));
}

#[test]
fn structured_credit_refuses_missing_credit_keys() {
    assert_refuses_missing_credit_keys(&StructuredCredit::example().expect("example deal"));
}

#[test]
fn structured_credit_refuses_unknown_keys() {
    assert_refuses_unknown_keys(&StructuredCredit::example().expect("example deal"));
}

#[test]
fn asset_backed_facility_reads_every_flattened_credit_key() {
    assert_every_credit_key_is_read(&AssetBackedFacility::example().expect("example facility"));
}

#[test]
fn asset_backed_facility_refuses_missing_credit_keys() {
    assert_refuses_missing_credit_keys(&AssetBackedFacility::example().expect("example facility"));
}

#[test]
fn asset_backed_facility_refuses_unknown_keys() {
    assert_refuses_unknown_keys(&AssetBackedFacility::example().expect("example facility"));
}
