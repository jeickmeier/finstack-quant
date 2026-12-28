//! Strict JSON admission and canonical serialization helpers for covenant wire types.

use finstack_quant_core::canonical::to_canonical_bytes;
use finstack_quant_core::contract::{LoadLimits, deserialize_json_value, parse_json_value};
use finstack_quant_core::{Error, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Parse UTF-8 JSON into `T` with resource bounds and duplicate-key rejection.
///
/// # Arguments
///
/// * `json` - Complete UTF-8 JSON text representing `T`.
/// * `context` - Label describing the wire type for validation error messages.
///
/// # Errors
///
/// Returns [`Error::Validation`] if `json` violates resource limits, is
/// malformed, contains duplicate object keys at any nesting level, contains
/// unknown fields where denied, or fails target deserialization.
pub(crate) fn parse_strict_json<T: DeserializeOwned>(json: &str, context: &str) -> Result<T> {
    let limits = LoadLimits::default();
    let value = parse_json_value(json.as_bytes(), &limits)
        .map_err(|err| Error::Validation(format!("Invalid {context} JSON: {err}")))?;
    deserialize_json_value(value, &limits)
        .map_err(|err| Error::Validation(format!("Invalid {context} JSON: {err}")))
}

/// Serialize `value` to canonical compact UTF-8 JSON text.
///
/// Object keys are sorted recursively, array order is preserved, and exact
/// `DecimalWire` strings remain exact. Non-finite floats are rejected.
///
/// # Arguments
///
/// * `value` - Value to serialize.
///
/// # Errors
///
/// Returns [`Error::Validation`] or [`Error::Internal`] if canonical encoding fails.
pub(crate) fn to_canonical_json_string<T: Serialize>(value: &T) -> Result<String> {
    let bytes = to_canonical_bytes(value)?;
    String::from_utf8(bytes)
        .map_err(|err| Error::Internal(format!("canonical JSON was not valid UTF-8: {err}")))
}

/// Deserialize a mandatory JSON field whose value may be `null`.
///
/// Paired with a struct-level `#[schemars(extend("required" = [...]))]`
/// attribute, serde rejects omitted keys while still accepting explicit `null`.
pub(crate) fn deserialize_required_option<'de, D, T>(
    deserializer: D,
) -> std::result::Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    <Option<T> as serde::Deserialize>::deserialize(deserializer)
}
