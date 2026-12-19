//! Schema parity tests to ensure JSON schemas stay in sync with Rust types.
//!
//! These tests verify that the schemars-generated JSON schema files in `schemas/`
//! accurately reflect the serializable Rust types. Since schemas are now auto-generated
//! via `cargo run --bin gen_schemas`, these tests serve as a CI safety net to detect
//! when schemas need regeneration.

use serde_json::Value;

fn assert_enum_parity(schema_name: &str, mut actual: Vec<&str>, expected: &[&str]) {
    let mut expected: Vec<&str> = expected.to_vec();
    expected.sort();
    actual.sort();

    if actual != expected {
        let missing: Vec<&&str> = expected.iter().filter(|t| !actual.contains(t)).collect();
        let extra: Vec<&&str> = actual.iter().filter(|t| !expected.contains(t)).collect();
        panic!(
            "{schema_name} schema enum mismatch!\n  Expected: {expected:?}\n  Actual:   {actual:?}\n  Missing:  {missing:?}\n  Extra:    {extra:?}"
        );
    }
}

// Attribution Schema Parity

/// Canonical list of attribution factors.
///
/// Must match `AttributionFactor` enum in `src/attribution/types.rs`.
const CANONICAL_ATTRIBUTION_FACTORS: &[&str] = &[
    "carry",
    "correlations",
    "credit_curves",
    "fx",
    "inflation_curves",
    "market_scalars",
    "model_parameters",
    "rates_curves",
    "volatility",
];

#[test]
fn test_attribution_factors_schema_parity() {
    let schema_json =
        include_str!("../../../../attribution/schemas/attribution/1/attribution.schema.json");
    let schema: Value = serde_json::from_str(schema_json).expect("Schema JSON should be valid");

    let values = schema
        .pointer("/$defs/AttributionFactor/oneOf")
        .and_then(Value::as_array)
        .expect("AttributionFactor definition")
        .iter()
        .map(|item| item["const"].as_str().expect("named attribution factor"))
        .collect();
    assert_enum_parity("AttributionFactor", values, CANONICAL_ATTRIBUTION_FACTORS);
}

// Cashflow Amortization Schema Parity

/// Canonical list of amortization spec variants.
///
/// Must match `AmortizationSpec` enum in cashflows crate.
const CANONICAL_AMORTIZATION_VARIANTS: &[&str] = &[
    "custom_principal",
    "level_payment",
    "linear_between",
    "linear_to",
    "none",
    "percent_of_original_per_period",
    "percent_of_remaining_per_period",
    "sculpted",
    "step_remaining",
    "weighted_schedule",
];

#[test]
fn test_amortization_spec_schema_parity() {
    let schema_json =
        include_str!("../../../../cashflows/schemas/cashflow/1/amortization_spec.schema.json");
    let schema: Value = serde_json::from_str(schema_json).expect("Schema JSON should be valid");

    let variants = schema["oneOf"]
        .as_array()
        .expect("AmortizationSpec variants")
        .iter()
        .map(|variant| {
            if let Some(name) = variant.get("const") {
                return name.as_str().expect("unit variant");
            }
            let required = variant["required"]
                .as_array()
                .expect("required variant name");
            assert_eq!(required.len(), 1);
            required[0].as_str().expect("variant tag")
        })
        .collect();
    assert_enum_parity(
        "AmortizationSpec",
        variants,
        CANONICAL_AMORTIZATION_VARIANTS,
    );
}
