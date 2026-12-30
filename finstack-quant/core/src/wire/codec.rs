//! Schema version and serde label/tag parsing helpers.

use serde::de::value::{Error as DeValueError, StrDeserializer};
use serde::{Deserialize, Serialize};

/// Numeric schema revision for contracts whose sole supported revision is v1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(transparent)]
#[schemars(transparent)]
pub struct SchemaVersion(#[schemars(range(min = 1, max = 1))] u32);

impl SchemaVersion {
    /// Canonical numeric revision used by every v1-only wire contract.
    pub const CURRENT: Self = Self(1);

    /// Canonical numeric revision as a primitive integer.
    pub const VALUE: u32 = 1;
}

impl<'de> Deserialize<'de> for SchemaVersion {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let version = u32::deserialize(deserializer)?;
        if version == Self::VALUE {
            Ok(Self(version))
        } else {
            Err(serde::de::Error::custom(format!(
                "unsupported schema_version {version}; expected 1"
            )))
        }
    }
}

impl From<SchemaVersion> for u32 {
    fn from(value: SchemaVersion) -> Self {
        value.0
    }
}

/// Parse a serde label, reporting a failure as `context`, the caller's quoted
/// input, and serde's own message (which names every accepted label).
///
/// # Arguments
///
/// * `context` - What is being parsed, such as `"unknown period kind"`.
/// * `input` - Text the caller supplied, quoted unchanged in the error.
/// * `label` - Candidate label, read exactly as serde reads it; callers that
///   accept surrounding whitespace or case pass `input` trimmed and folded.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] when serde rejects `label`.
pub fn serde_parse_with_context<T: serde::de::DeserializeOwned>(
    context: &str,
    input: &str,
    label: &str,
) -> crate::Result<T> {
    T::deserialize(StrDeserializer::<DeValueError>::new(label))
        .map_err(|e| crate::Error::Validation(format!("{context} '{input}': {e}")))
}

/// Parse a serde label after trimming outer whitespace and folding ASCII case
/// without heap allocation for labels up to 64 bytes.
pub(crate) fn serde_parse_ascii_lowercase_with_context<T: serde::de::DeserializeOwned>(
    context: &str,
    input: &str,
) -> crate::Result<T> {
    with_lowercase_label(input, |label| {
        serde_parse_with_context(context, input, label)
    })
}

/// Parse a serde label after trimming outer whitespace and folding ASCII case,
/// using [`serde_parse`]'s error format.
pub(crate) fn serde_parse_ascii_lowercase<T: serde::de::DeserializeOwned>(
    input: &str,
) -> crate::Result<T> {
    with_lowercase_label(input, serde_parse)
}

fn with_lowercase_label<T>(input: &str, parse: impl FnOnce(&str) -> T) -> T {
    let trimmed = input.trim();
    if !trimmed.bytes().any(|b| b.is_ascii_uppercase()) {
        return parse(trimmed);
    }
    let mut buf = [0u8; 64];
    if let Some(bytes) = buf.get_mut(..trimmed.len()) {
        bytes.copy_from_slice(trimmed.as_bytes());
        bytes.make_ascii_lowercase();
        if let Ok(lower) = std::str::from_utf8(bytes) {
            return parse(lower);
        }
    }
    parse(&trimmed.to_ascii_lowercase())
}

/// Serde name of a unit-variant enum value (the `rename_all` form).
///
/// Lets hosts label enums with the exact string serde owns instead of keeping
/// a second table of variant names.
///
/// # Arguments
///
/// * `value` - Unit-variant enum (or any type) whose serde form is a JSON string.
///
/// # Errors
///
/// Returns [`crate::Error::Internal`] when `value` does not serialize to a
/// JSON string.
pub fn serde_label<T: Serialize>(value: &T) -> crate::Result<String> {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(label)) => Ok(label),
        Ok(other) => Err(crate::Error::Internal(format!(
            "expected a string serde form, got {other}"
        ))),
        Err(e) => Err(crate::Error::Internal(e.to_string())),
    }
}

/// Serde tag of an externally tagged enum value.
///
/// A unit variant serializes to a bare string (`"constant"`) and a data
/// variant to a single-key object (`{"inverse_power": {...}}`); the tag is that
/// string or that key. Lets hosts report which variant a value carries with
/// the exact name serde owns.
///
/// # Arguments
///
/// * `value` - Externally tagged enum (or any type) whose serde form is a JSON
///   string or a JSON object with exactly one key.
///
/// # Errors
///
/// Returns [`crate::Error::Internal`] when `value` does not serialize to a
/// JSON string or a single-key JSON object.
pub fn serde_tag<T: Serialize>(value: &T) -> crate::Result<String> {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(tag)) => Ok(tag),
        Ok(serde_json::Value::Object(map)) if map.len() == 1 => map
            .into_iter()
            .next()
            .map(|(tag, _)| tag)
            .ok_or_else(|| crate::Error::Internal("empty serde tag object".to_string())),
        Ok(other) => Err(crate::Error::Internal(format!(
            "expected an externally tagged enum value, got {other}"
        ))),
        Err(e) => Err(crate::Error::Internal(e.to_string())),
    }
}

/// Parse a unit-variant enum from its serde name (the inverse of [`serde_label`]).
///
/// # Arguments
///
/// * `label` - Serde string form of the variant, e.g. `"snake_case_name"`.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] when `label` is not one of the
/// type's serde names; the message carries serde's list of expected values.
pub fn serde_parse<T: serde::de::DeserializeOwned>(label: &str) -> crate::Result<T> {
    T::deserialize(StrDeserializer::<DeValueError>::new(label))
        .map_err(|e| crate::Error::Validation(format!("invalid value {label:?}: {e}")))
}

/// Serde default helper returning `true`.
#[must_use]
pub fn default_true() -> bool {
    true
}

/// Serde default helper returning [`crate::dates::StubKind::ShortFront`].
#[must_use]
pub fn stub_short_front() -> crate::dates::StubKind {
    crate::dates::StubKind::ShortFront
}

/// Deserialize a UTF-8 JSON document as `T`, formatting parse failures as
/// [`crate::Error::Validation`] prefixed with `context`.
///
/// # Arguments
///
/// * `json` - UTF-8 JSON string to deserialize into `T`.
/// * `context` - Human-readable prefix naming the expected document kind
///   (e.g., `"Invalid covenant JSON"`).
///
/// # Errors
///
/// Rejects duplicate keys, integers outside i64::MIN through u64::MAX,
/// documents exceeding the default loader limits and invalid typed input.
pub fn parse_json<T: serde::de::DeserializeOwned>(json: &str, context: &str) -> crate::Result<T> {
    let limits = crate::contract::LoadLimits::default();
    // Validate the original tokens, then preserve declaration order for typed maps.
    crate::contract::check_json_collections(json.as_bytes(), &limits, &[]).map_err(|error| {
        let detail = match &error {
            crate::contract::ContractError::Report(report) => report
                .get_diagnostics()
                .first()
                .map(|finding| finding.message.clone()),
            _ => None,
        }
        .unwrap_or_else(|| error.to_string());
        crate::Error::Validation(format!("{context}: {detail}"))
    })?;
    serde_json::from_str(json).map_err(|e| crate::Error::Validation(format!("{context}: {e}")))
}

/// Recursively merge JSON object keys from `overlay` into `base`.
///
/// Nested objects merge key-by-key; arrays, scalars, and `null` in `overlay`
/// replace the corresponding slot in `base`.
///
/// # Arguments
///
/// * `base` - Destination JSON value mutated in place.
/// * `overlay` - Source JSON value whose object entries overlay `base`.
pub fn merge_json(base: &mut serde_json::Value, overlay: &serde_json::Value) {
    match (base, overlay) {
        (serde_json::Value::Object(base_map), serde_json::Value::Object(overlay_map)) => {
            for (key, value) in overlay_map {
                match base_map.get_mut(key) {
                    Some(existing) => merge_json(existing, value),
                    None => {
                        base_map.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        (base_slot, overlay_value) => {
            *base_slot = overlay_value.clone();
        }
    }
}
