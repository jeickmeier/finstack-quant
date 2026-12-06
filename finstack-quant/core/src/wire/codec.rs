//! Schema version and serde label/tag parsing helpers.

use std::borrow::Cow;
use std::fmt;

use serde::de::value::{Error as DeValueError, StrDeserializer};
use serde::ser::Impossible;
use serde::{Deserialize, Serialize, Serializer};

/// Numeric schema revision for contracts whose sole supported revision is v1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(transparent)]
#[cfg_attr(feature = "json-schema", schemars(transparent))]
pub struct SchemaVersion(
    #[cfg_attr(feature = "json-schema", schemars(range(min = 1, max = 1)))] u32,
);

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
    let trimmed = input.trim();
    if !trimmed.bytes().any(|b| b.is_ascii_uppercase()) {
        return serde_parse_with_context(context, input, trimmed);
    }
    if trimmed.len() <= 64 {
        let mut buf = [0u8; 64];
        for (dst, &src) in buf.iter_mut().zip(trimmed.as_bytes()) {
            *dst = src.to_ascii_lowercase();
        }
        if let Ok(lower) = std::str::from_utf8(&buf[..trimmed.len()]) {
            return serde_parse_with_context(context, input, lower);
        }
    }
    let lower = trimmed.to_ascii_lowercase();
    serde_parse_with_context(context, input, &lower)
}

/// Parse a serde label after trimming outer whitespace and folding ASCII case,
/// using [`serde_parse`]'s error format.
pub(crate) fn serde_parse_ascii_lowercase<T: serde::de::DeserializeOwned>(
    input: &str,
) -> crate::Result<T> {
    let trimmed = input.trim();
    if !trimmed.bytes().any(|b| b.is_ascii_uppercase()) {
        return serde_parse(trimmed);
    }
    if trimmed.len() <= 64 {
        let mut buf = [0u8; 64];
        for (dst, &src) in buf.iter_mut().zip(trimmed.as_bytes()) {
            *dst = src.to_ascii_lowercase();
        }
        if let Ok(lower) = std::str::from_utf8(&buf[..trimmed.len()]) {
            return serde_parse(lower);
        }
    }
    let lower = trimmed.to_ascii_lowercase();
    serde_parse(&lower)
}

#[derive(Debug)]
enum LabelError {
    NotString,
    Custom(String),
}

impl fmt::Display for LabelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotString => f.write_str("expected a string serde form"),
            Self::Custom(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for LabelError {}

impl serde::ser::Error for LabelError {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        Self::Custom(msg.to_string())
    }
}

struct LabelSerializer;

impl Serializer for LabelSerializer {
    type Ok = Cow<'static, str>;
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
        Ok(Cow::Owned(v.to_string()))
    }

    fn serialize_str(self, v: &str) -> Result<Self::Ok, Self::Error> {
        Ok(Cow::Owned(v.to_owned()))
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
        Ok(Cow::Borrowed(variant))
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
        Ok(Cow::Owned(value.to_string()))
    }
}

#[derive(Debug)]
struct FmtLabelError;

impl fmt::Display for FmtLabelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("failed to format serde label")
    }
}

impl std::error::Error for FmtLabelError {}

impl serde::ser::Error for FmtLabelError {
    fn custom<T: fmt::Display>(_msg: T) -> Self {
        Self
    }
}

struct FmtLabelSerializer<'a, 'b>(&'a mut fmt::Formatter<'b>);

impl Serializer for FmtLabelSerializer<'_, '_> {
    type Ok = ();
    type Error = FmtLabelError;
    type SerializeSeq = Impossible<(), FmtLabelError>;
    type SerializeTuple = Impossible<(), FmtLabelError>;
    type SerializeTupleStruct = Impossible<(), FmtLabelError>;
    type SerializeTupleVariant = Impossible<(), FmtLabelError>;
    type SerializeMap = Impossible<(), FmtLabelError>;
    type SerializeStruct = Impossible<(), FmtLabelError>;
    type SerializeStructVariant = Impossible<(), FmtLabelError>;

    fn serialize_bool(self, _v: bool) -> Result<(), FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_i8(self, _v: i8) -> Result<(), FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_i16(self, _v: i16) -> Result<(), FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_i32(self, _v: i32) -> Result<(), FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_i64(self, _v: i64) -> Result<(), FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_i128(self, _v: i128) -> Result<(), FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_u8(self, _v: u8) -> Result<(), FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_u16(self, _v: u16) -> Result<(), FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_u32(self, _v: u32) -> Result<(), FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_u64(self, _v: u64) -> Result<(), FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_u128(self, _v: u128) -> Result<(), FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_f32(self, _v: f32) -> Result<(), FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_f64(self, _v: f64) -> Result<(), FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_char(self, v: char) -> Result<(), FmtLabelError> {
        fmt::Write::write_char(self.0, v).map_err(|_| FmtLabelError)
    }

    fn serialize_str(self, v: &str) -> Result<(), FmtLabelError> {
        self.0.write_str(v).map_err(|_| FmtLabelError)
    }

    fn serialize_bytes(self, _v: &[u8]) -> Result<(), FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_none(self) -> Result<(), FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<(), FmtLabelError> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<(), FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<(), FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
    ) -> Result<(), FmtLabelError> {
        self.0.write_str(variant).map_err(|_| FmtLabelError)
    }

    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<(), FmtLabelError> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _value: &T,
    ) -> Result<(), FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<Self::SerializeSeq, FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_tuple(self, _len: usize) -> Result<Self::SerializeTuple, FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleStruct, FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleVariant, FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<Self::SerializeMap, FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStruct, FmtLabelError> {
        Err(FmtLabelError)
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStructVariant, FmtLabelError> {
        Err(FmtLabelError)
    }

    fn collect_str<T: ?Sized + fmt::Display>(self, value: &T) -> Result<(), FmtLabelError> {
        fmt::Display::fmt(value, self.0).map_err(|_| FmtLabelError)
    }
}

/// Write a unit-variant enum's serde label directly into a formatter without allocation.
pub(crate) fn write_serde_label<T: Serialize>(
    value: &T,
    f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    value
        .serialize(FmtLabelSerializer(f))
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
    match value.serialize(LabelSerializer) {
        Ok(label) => Ok(label.into_owned()),
        Err(LabelError::NotString) => match serde_json::to_value(value) {
            Ok(serde_json::Value::String(label)) => Ok(label),
            Ok(other) => Err(crate::Error::Internal(format!(
                "expected a string serde form, got {other}"
            ))),
            Err(e) => Err(crate::Error::Internal(e.to_string())),
        },
        Err(LabelError::Custom(msg)) => Err(crate::Error::Internal(msg)),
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
