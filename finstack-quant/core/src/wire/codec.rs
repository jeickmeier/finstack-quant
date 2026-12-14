//! Schema version and serde label/tag parsing helpers.

use std::fmt;

use serde::de::value::{Error as DeValueError, StrDeserializer};
use serde::ser::Impossible;
use serde::{Deserialize, Serialize, Serializer};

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

#[derive(Debug, thiserror::Error)]
enum LabelError {
    #[error("expected a string serde form")]
    NotString,
    #[error("{0}")]
    Custom(String),
    #[error(transparent)]
    Format(#[from] fmt::Error),
}

impl serde::ser::Error for LabelError {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        Self::Custom(msg.to_string())
    }
}

// Both destinations accept the same serde forms. Display writes directly to
// the caller's formatter, while serde_label takes ownership of the string.
enum LabelSerializer<'a, 'b> {
    Owned(&'a mut String),
    Format(&'a mut fmt::Formatter<'b>),
}

impl Serializer for LabelSerializer<'_, '_> {
    type Ok = ();
    type Error = LabelError;
    type SerializeSeq = Impossible<Self::Ok, Self::Error>;
    type SerializeTuple = Impossible<Self::Ok, Self::Error>;
    type SerializeTupleStruct = Impossible<Self::Ok, Self::Error>;
    type SerializeTupleVariant = Impossible<Self::Ok, Self::Error>;
    type SerializeMap = Impossible<Self::Ok, Self::Error>;
    type SerializeStruct = Impossible<Self::Ok, Self::Error>;
    type SerializeStructVariant = Impossible<Self::Ok, Self::Error>;

    fn serialize_bool(self, _v: bool) -> Result<Self::Ok, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_i8(self, _v: i8) -> Result<Self::Ok, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_i16(self, _v: i16) -> Result<Self::Ok, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_i32(self, _v: i32) -> Result<Self::Ok, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_i64(self, _v: i64) -> Result<Self::Ok, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_i128(self, _v: i128) -> Result<Self::Ok, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_u8(self, _v: u8) -> Result<Self::Ok, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_u16(self, _v: u16) -> Result<Self::Ok, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_u32(self, _v: u32) -> Result<Self::Ok, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_u64(self, _v: u64) -> Result<Self::Ok, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_u128(self, _v: u128) -> Result<Self::Ok, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_f32(self, _v: f32) -> Result<Self::Ok, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_f64(self, _v: f64) -> Result<Self::Ok, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_char(self, v: char) -> Result<Self::Ok, Self::Error> {
        self.serialize_str(v.encode_utf8(&mut [0; 4]))
    }

    fn serialize_str(self, v: &str) -> Result<Self::Ok, Self::Error> {
        match self {
            Self::Owned(out) => *out = v.to_owned(),
            Self::Format(f) => f.write_str(v)?,
        }
        Ok(())
    }

    fn serialize_bytes(self, _v: &[u8]) -> Result<Self::Ok, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_none(self) -> Result<Self::Ok, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<Self::Ok, Self::Error> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<Self::Ok, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<Self::Ok, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
    ) -> Result<Self::Ok, Self::Error> {
        self.serialize_str(variant)
    }

    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<Self::Ok, Self::Error> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _value: &T,
    ) -> Result<Self::Ok, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_tuple(self, _len: usize) -> Result<Self::SerializeTuple, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleStruct, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleVariant, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStruct, Self::Error> {
        Err(LabelError::NotString)
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStructVariant, Self::Error> {
        Err(LabelError::NotString)
    }

    fn collect_str<T: ?Sized + fmt::Display>(self, value: &T) -> Result<Self::Ok, Self::Error> {
        match self {
            Self::Owned(out) => *out = value.to_string(),
            Self::Format(f) => fmt::Display::fmt(value, f)?,
        }
        Ok(())
    }
}

/// Write a unit-variant enum's serde label directly into a formatter without allocation.
pub(crate) fn write_serde_label<T: Serialize>(
    value: &T,
    f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    value
        .serialize(LabelSerializer::Format(f))
        .map_err(|_| fmt::Error)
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
    let mut label = String::new();
    match value.serialize(LabelSerializer::Owned(&mut label)) {
        Ok(()) => Ok(label),
        Err(LabelError::NotString) => match serde_json::to_value(value) {
            Ok(serde_json::Value::String(label)) => Ok(label),
            Ok(other) => Err(crate::Error::Internal(format!(
                "expected a string serde form, got {other}"
            ))),
            Err(e) => Err(crate::Error::Internal(e.to_string())),
        },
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
/// Returns [`crate::Error::Validation`] if `json` is malformed or does not
/// match `T`'s wire schema.
pub fn parse_json<T: serde::de::DeserializeOwned>(json: &str, context: &str) -> crate::Result<T> {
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
