//! Direct flat-arena canonical JSON byte serializer that rejects non-finite
//! floats instead of serializing them as `null`.
//!
//! Serializes any `Serialize` value in a single pass into compact, UTF-8,
//! recursively key-sorted JSON bytes without building an intermediate
//! `serde_json::Value` DOM.

use std::fmt::Write as _;
use std::ops::Range;

use serde::ser::{
    self, Impossible, SerializeMap, SerializeSeq, SerializeStruct, SerializeStructVariant,
    SerializeTuple, SerializeTupleStruct, SerializeTupleVariant,
};
use serde::{Serialize, Serializer};

use crate::NonFiniteKind;

const MAX_DEPTH: usize = 96;

pub(super) fn to_canonical_bytes<T: ?Sized + Serialize>(
    value: &T,
) -> Result<Vec<u8>, CanonicalValueError> {
    let mut state = CanonicalState {
        buf: Vec::new(),
        depth: 0,
        tmp: Vec::new(),
        entries: Vec::new(),
        key_buf: String::new(),
        str_scratch: String::new(),
    };
    value.serialize(CanonicalSerializer { state: &mut state })?;
    Ok(state.buf)
}

#[derive(Debug)]
pub(super) enum CanonicalValueError {
    NonFinite(NonFiniteKind),
    Invalid(&'static str),
    Custom(String),
}

impl std::fmt::Display for CanonicalValueError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NonFinite(kind) => write!(formatter, "non-finite value: {kind}"),
            Self::Invalid(message) => formatter.write_str(message),
            Self::Custom(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for CanonicalValueError {}

impl ser::Error for CanonicalValueError {
    fn custom<T: std::fmt::Display>(message: T) -> Self {
        Self::Custom(message.to_string())
    }
}

impl From<std::collections::TryReserveError> for CanonicalValueError {
    fn from(error: std::collections::TryReserveError) -> Self {
        Self::Custom(error.to_string())
    }
}

impl CanonicalState {
    fn enter(&mut self, levels: usize) -> Result<(), CanonicalValueError> {
        if levels > MAX_DEPTH - self.depth {
            return Err(CanonicalValueError::Invalid(
                "canonical JSON depth exceeds 96",
            ));
        }
        self.depth += levels;
        self.buf.try_reserve(4)?;
        Ok(())
    }
}

enum KeyRef {
    Static(&'static str),
    Arena(Range<usize>),
}

impl KeyRef {
    #[inline]
    fn as_str<'a>(&'a self, key_buf: &'a str) -> &'a str {
        match self {
            Self::Static(s) => s,
            Self::Arena(range) => &key_buf[range.start..range.end],
        }
    }
}

struct CanonicalState {
    depth: usize,
    buf: Vec<u8>,
    tmp: Vec<u8>,
    entries: Vec<(KeyRef, Range<usize>)>,
    key_buf: String,
    str_scratch: String,
}

#[inline]
fn write_json_str_vec(buf: &mut Vec<u8>, s: &str) -> Result<(), CanonicalValueError> {
    if !s
        .as_bytes()
        .iter()
        .any(|&b| b < 0x20 || b == b'"' || b == b'\\')
    {
        buf.try_reserve(s.len() + 2)?;
        buf.push(b'"');
        buf.extend_from_slice(s.as_bytes());
        buf.push(b'"');
        Ok(())
    } else {
        // Allow six bytes per escaped control character plus quotes.
        let needed = s
            .len()
            .checked_mul(6)
            .and_then(|n| n.checked_add(2))
            .ok_or(CanonicalValueError::Invalid(
                "canonical string size overflow",
            ))?;
        buf.try_reserve(needed)?;
        serde_json::to_writer(buf, s)
            .map_err(|error| CanonicalValueError::Custom(error.to_string()))
    }
}

struct CanonicalSerializer<'a> {
    state: &'a mut CanonicalState,
}

impl<'a> Serializer for CanonicalSerializer<'a> {
    type Ok = ();
    type Error = CanonicalValueError;
    type SerializeSeq = SequenceSerializer<'a>;
    type SerializeTuple = SequenceSerializer<'a>;
    type SerializeTupleStruct = SequenceSerializer<'a>;
    type SerializeTupleVariant = TupleVariantSerializer<'a>;
    type SerializeMap = MapSerializer<'a>;
    type SerializeStruct = MapSerializer<'a>;
    type SerializeStructVariant = StructVariantSerializer<'a>;

    fn serialize_bool(self, value: bool) -> Result<(), Self::Error> {
        self.state.buf.try_reserve(5)?;
        self.state
            .buf
            .extend_from_slice(if value { b"true" } else { b"false" });
        Ok(())
    }

    fn serialize_i8(self, value: i8) -> Result<(), Self::Error> {
        self.serialize_i64(i64::from(value))
    }

    fn serialize_i16(self, value: i16) -> Result<(), Self::Error> {
        self.serialize_i64(i64::from(value))
    }

    fn serialize_i32(self, value: i32) -> Result<(), Self::Error> {
        self.serialize_i64(i64::from(value))
    }

    fn serialize_i64(self, value: i64) -> Result<(), Self::Error> {
        self.state.buf.try_reserve(32)?;
        serde_json::to_writer(&mut self.state.buf, &value)
            .map_err(|error| CanonicalValueError::Custom(error.to_string()))
    }

    fn serialize_i128(self, value: i128) -> Result<(), Self::Error> {
        if let Ok(unsigned) = u64::try_from(value) {
            self.serialize_u64(unsigned)
        } else if let Ok(signed) = i64::try_from(value) {
            self.serialize_i64(signed)
        } else {
            Err(CanonicalValueError::Invalid(
                "JSON number is outside the supported integer range",
            ))
        }
    }

    fn serialize_u8(self, value: u8) -> Result<(), Self::Error> {
        self.serialize_u64(u64::from(value))
    }

    fn serialize_u16(self, value: u16) -> Result<(), Self::Error> {
        self.serialize_u64(u64::from(value))
    }

    fn serialize_u32(self, value: u32) -> Result<(), Self::Error> {
        self.serialize_u64(u64::from(value))
    }

    fn serialize_u64(self, value: u64) -> Result<(), Self::Error> {
        self.state.buf.try_reserve(32)?;
        serde_json::to_writer(&mut self.state.buf, &value)
            .map_err(|error| CanonicalValueError::Custom(error.to_string()))
    }

    fn serialize_u128(self, value: u128) -> Result<(), Self::Error> {
        u64::try_from(value).map_or_else(
            |_| {
                Err(CanonicalValueError::Invalid(
                    "JSON number is outside the supported integer range",
                ))
            },
            |unsigned| self.serialize_u64(unsigned),
        )
    }

    fn serialize_f32(self, value: f32) -> Result<(), Self::Error> {
        // Widen to f64 first to preserve identical formatting to serde_json::Number::from_f64.
        self.serialize_f64(f64::from(value))
    }

    fn serialize_f64(self, value: f64) -> Result<(), Self::Error> {
        if !value.is_finite() {
            return Err(CanonicalValueError::NonFinite(NonFiniteKind::classify(
                value,
            )));
        }
        self.state.buf.try_reserve(32)?;
        serde_json::to_writer(&mut self.state.buf, &value)
            .map_err(|error| CanonicalValueError::Custom(error.to_string()))
    }

    fn serialize_char(self, value: char) -> Result<(), Self::Error> {
        let mut tmp = [0u8; 4];
        write_json_str_vec(&mut self.state.buf, value.encode_utf8(&mut tmp))
    }

    fn serialize_str(self, value: &str) -> Result<(), Self::Error> {
        write_json_str_vec(&mut self.state.buf, value)
    }

    fn serialize_bytes(self, value: &[u8]) -> Result<(), Self::Error> {
        self.collect_seq(value)
    }

    fn serialize_none(self) -> Result<(), Self::Error> {
        self.serialize_unit()
    }

    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<(), Self::Error> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<(), Self::Error> {
        self.state.buf.try_reserve(4)?;
        self.state.buf.extend_from_slice(b"null");
        Ok(())
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<(), Self::Error> {
        self.serialize_unit()
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
    ) -> Result<(), Self::Error> {
        self.serialize_str(variant)
    }

    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<(), Self::Error> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<(), Self::Error> {
        self.state.enter(1)?;
        self.state.buf.push(b'{');
        write_json_str_vec(&mut self.state.buf, variant)?;
        self.state.buf.try_reserve(2)?;
        self.state.buf.push(b':');
        value.serialize(CanonicalSerializer { state: self.state })?;
        self.state.depth -= 1;
        self.state.buf.try_reserve(1)?;
        self.state.buf.push(b'}');
        Ok(())
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        self.state.enter(1)?;
        self.state.buf.push(b'[');
        Ok(SequenceSerializer {
            state: self.state,
            first: true,
        })
    }

    fn serialize_tuple(self, len: usize) -> Result<Self::SerializeTuple, Self::Error> {
        self.serialize_seq(Some(len))
    }

    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        len: usize,
    ) -> Result<Self::SerializeTupleStruct, Self::Error> {
        self.serialize_seq(Some(len))
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleVariant, Self::Error> {
        self.state.enter(2)?;
        self.state.buf.push(b'{');
        write_json_str_vec(&mut self.state.buf, variant)?;
        self.state.buf.try_reserve(2)?;
        self.state.buf.extend_from_slice(b":[");
        Ok(TupleVariantSerializer {
            state: self.state,
            first: true,
        })
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        MapSerializer::new(self.state)
    }

    fn serialize_struct(
        self,
        name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStruct, Self::Error> {
        if matches!(
            name,
            "$serde_json::private::RawValue" | "$serde_json::private::Number"
        ) {
            return Err(CanonicalValueError::Invalid(
                "reserved serde_json representation",
            ));
        }
        MapSerializer::new(self.state)
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStructVariant, Self::Error> {
        self.state.enter(1)?;
        self.state.buf.push(b'{');
        write_json_str_vec(&mut self.state.buf, variant)?;
        self.state.buf.try_reserve(2)?;
        self.state.buf.push(b':');
        Ok(StructVariantSerializer {
            map: MapSerializer::new(self.state)?,
        })
    }

    fn collect_str<T: ?Sized + std::fmt::Display>(self, value: &T) -> Result<(), Self::Error> {
        self.state.str_scratch.clear();
        write!(self.state.str_scratch, "{value}")
            .map_err(|error| CanonicalValueError::Custom(error.to_string()))?;
        write_json_str_vec(&mut self.state.buf, &self.state.str_scratch)
    }

    fn is_human_readable(&self) -> bool {
        true
    }
}

struct SequenceSerializer<'a> {
    state: &'a mut CanonicalState,
    first: bool,
}

impl SerializeSeq for SequenceSerializer<'_> {
    type Ok = ();
    type Error = CanonicalValueError;

    fn serialize_element<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
        if !self.first {
            self.state.buf.try_reserve(1)?;
            self.state.buf.push(b',');
        }
        self.first = false;
        value.serialize(CanonicalSerializer { state: self.state })
    }

    fn end(self) -> Result<(), Self::Error> {
        self.state.depth -= 1;
        self.state.buf.try_reserve(1)?;
        self.state.buf.push(b']');
        Ok(())
    }
}

impl SerializeTuple for SequenceSerializer<'_> {
    type Ok = ();
    type Error = CanonicalValueError;

    fn serialize_element<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
        SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<(), Self::Error> {
        SerializeSeq::end(self)
    }
}

impl SerializeTupleStruct for SequenceSerializer<'_> {
    type Ok = ();
    type Error = CanonicalValueError;

    fn serialize_field<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
        SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<(), Self::Error> {
        SerializeSeq::end(self)
    }
}

struct TupleVariantSerializer<'a> {
    state: &'a mut CanonicalState,
    first: bool,
}

impl SerializeTupleVariant for TupleVariantSerializer<'_> {
    type Ok = ();
    type Error = CanonicalValueError;

    fn serialize_field<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
        if !self.first {
            self.state.buf.try_reserve(1)?;
            self.state.buf.push(b',');
        }
        self.first = false;
        value.serialize(CanonicalSerializer { state: self.state })
    }

    fn end(self) -> Result<(), Self::Error> {
        self.state.depth -= 2;
        self.state.buf.try_reserve(2)?;
        self.state.buf.extend_from_slice(b"]}");
        Ok(())
    }
}

struct MapSerializer<'a> {
    state: &'a mut CanonicalState,
    buf_mark: usize,
    entries_mark: usize,
    key_mark: usize,
    next_key: Option<KeyRef>,
}

impl<'a> MapSerializer<'a> {
    fn new(state: &'a mut CanonicalState) -> Result<Self, CanonicalValueError> {
        state.enter(1)?;
        let buf_mark = state.buf.len();
        let entries_mark = state.entries.len();
        let key_mark = state.key_buf.len();
        Ok(Self {
            state,
            buf_mark,
            entries_mark,
            key_mark,
            next_key: None,
        })
    }

    fn finish(self) -> Result<&'a mut CanonicalState, CanonicalValueError> {
        let state = self.state;
        state.depth -= 1;
        let entries_mark = self.entries_mark;
        let key_mark = self.key_mark;
        let buf_mark = self.buf_mark;
        let entries = &mut state.entries[entries_mark..];

        if entries.is_empty() {
            state.buf.extend_from_slice(b"{}");
            state.entries.truncate(entries_mark);
            state.key_buf.truncate(key_mark);
            return Ok(state);
        }

        let key_buf = &state.key_buf;
        // Sort the decoded UTF-8 keys directly, independently of serde_json map features.
        entries.sort_unstable_by(|a, b| a.0.as_str(key_buf).cmp(b.0.as_str(key_buf)));
        state.tmp.clear();
        state.tmp.try_reserve(state.buf.len() - buf_mark + 2)?;
        state.tmp.push(b'{');
        let mut previous = None;
        for (key_ref, range) in entries {
            let key = key_ref.as_str(key_buf);
            if previous == Some(key) {
                return Err(CanonicalValueError::Invalid("duplicate canonical JSON key"));
            }
            state.tmp.try_reserve(1)?;
            if previous.is_some() {
                state.tmp.push(b',');
            }
            previous = Some(key);
            write_json_str_vec(&mut state.tmp, key)?;
            state.tmp.try_reserve(range.len() + 1)?;
            state.tmp.push(b':');
            state.tmp.extend_from_slice(&state.buf[range.clone()]);
        }
        state.tmp.try_reserve(1)?;
        state.tmp.push(b'}');
        state.buf.truncate(buf_mark);
        state.buf.try_reserve(state.tmp.len())?;
        state.buf.extend_from_slice(&state.tmp);

        state.entries.truncate(entries_mark);
        state.key_buf.truncate(key_mark);
        Ok(state)
    }
}

impl SerializeMap for MapSerializer<'_> {
    type Ok = ();
    type Error = CanonicalValueError;

    fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<(), Self::Error> {
        if self.next_key.is_some() {
            return Err(CanonicalValueError::Custom(
                "serialize_key called twice without a value".into(),
            ));
        }
        let key_ref = key.serialize(MapKeySerializer {
            key_buf: &mut self.state.key_buf,
        })?;
        self.next_key = Some(key_ref);
        Ok(())
    }

    fn serialize_value<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
        let key = self.next_key.take().ok_or_else(|| {
            CanonicalValueError::Custom(
                "serialize_value was called before serialize_key".to_string(),
            )
        })?;
        let val_start = self.state.buf.len();
        value.serialize(CanonicalSerializer { state: self.state })?;
        let val_end = self.state.buf.len();
        self.state.entries.try_reserve(1)?;
        self.state.entries.push((key, val_start..val_end));
        Ok(())
    }

    fn end(self) -> Result<(), Self::Error> {
        if self.next_key.is_some() {
            return Err(CanonicalValueError::Custom(
                "serialize_map ended before serializing a value".to_string(),
            ));
        }
        let _ = self.finish()?;
        Ok(())
    }
}

impl SerializeStruct for MapSerializer<'_> {
    type Ok = ();
    type Error = CanonicalValueError;

    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Self::Error> {
        let val_start = self.state.buf.len();
        value.serialize(CanonicalSerializer { state: self.state })?;
        let val_end = self.state.buf.len();
        self.state.entries.try_reserve(1)?;
        self.state
            .entries
            .push((KeyRef::Static(key), val_start..val_end));
        Ok(())
    }

    fn end(self) -> Result<(), Self::Error> {
        let _ = self.finish()?;
        Ok(())
    }
}

struct StructVariantSerializer<'a> {
    map: MapSerializer<'a>,
}

impl SerializeStructVariant for StructVariantSerializer<'_> {
    type Ok = ();
    type Error = CanonicalValueError;

    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Self::Error> {
        self.map.serialize_field(key, value)
    }

    fn end(self) -> Result<(), Self::Error> {
        let state = self.map.finish()?;
        state.depth -= 1;
        state.buf.try_reserve(1)?;
        state.buf.push(b'}');
        Ok(())
    }
}

struct MapKeySerializer<'a> {
    key_buf: &'a mut String,
}

impl MapKeySerializer<'_> {
    fn write_display<T: ?Sized + std::fmt::Display>(
        self,
        value: &T,
    ) -> Result<KeyRef, CanonicalValueError> {
        let start = self.key_buf.len();
        self.key_buf.try_reserve(40)?;
        write!(self.key_buf, "{value}")
            .map_err(|error| CanonicalValueError::Custom(error.to_string()))?;
        let end = self.key_buf.len();
        Ok(KeyRef::Arena(start..end))
    }
}

impl Serializer for MapKeySerializer<'_> {
    type Ok = KeyRef;
    type Error = CanonicalValueError;
    type SerializeSeq = Impossible<KeyRef, CanonicalValueError>;
    type SerializeTuple = Impossible<KeyRef, CanonicalValueError>;
    type SerializeTupleStruct = Impossible<KeyRef, CanonicalValueError>;
    type SerializeTupleVariant = Impossible<KeyRef, CanonicalValueError>;
    type SerializeMap = Impossible<KeyRef, CanonicalValueError>;
    type SerializeStruct = Impossible<KeyRef, CanonicalValueError>;
    type SerializeStructVariant = Impossible<KeyRef, CanonicalValueError>;

    fn serialize_bool(self, value: bool) -> Result<Self::Ok, Self::Error> {
        Ok(KeyRef::Static(if value { "true" } else { "false" }))
    }

    fn serialize_i8(self, value: i8) -> Result<Self::Ok, Self::Error> {
        self.write_display(&value)
    }

    fn serialize_i16(self, value: i16) -> Result<Self::Ok, Self::Error> {
        self.write_display(&value)
    }

    fn serialize_i32(self, value: i32) -> Result<Self::Ok, Self::Error> {
        self.write_display(&value)
    }

    fn serialize_i64(self, value: i64) -> Result<Self::Ok, Self::Error> {
        self.write_display(&value)
    }

    fn serialize_i128(self, value: i128) -> Result<Self::Ok, Self::Error> {
        self.write_display(&value)
    }

    fn serialize_u8(self, value: u8) -> Result<Self::Ok, Self::Error> {
        self.write_display(&value)
    }

    fn serialize_u16(self, value: u16) -> Result<Self::Ok, Self::Error> {
        self.write_display(&value)
    }

    fn serialize_u32(self, value: u32) -> Result<Self::Ok, Self::Error> {
        self.write_display(&value)
    }

    fn serialize_u64(self, value: u64) -> Result<Self::Ok, Self::Error> {
        self.write_display(&value)
    }

    fn serialize_u128(self, value: u128) -> Result<Self::Ok, Self::Error> {
        self.write_display(&value)
    }

    fn serialize_f32(self, value: f32) -> Result<Self::Ok, Self::Error> {
        if value.is_finite() {
            Err(key_must_be_string())
        } else {
            Err(CanonicalValueError::NonFinite(NonFiniteKind::classify(
                f64::from(value),
            )))
        }
    }

    fn serialize_f64(self, value: f64) -> Result<Self::Ok, Self::Error> {
        if value.is_finite() {
            Err(key_must_be_string())
        } else {
            Err(CanonicalValueError::NonFinite(NonFiniteKind::classify(
                value,
            )))
        }
    }

    fn serialize_char(self, value: char) -> Result<Self::Ok, Self::Error> {
        let start = self.key_buf.len();
        self.key_buf.try_reserve(value.len_utf8())?;
        self.key_buf.push(value);
        let end = self.key_buf.len();
        Ok(KeyRef::Arena(start..end))
    }

    fn serialize_str(self, value: &str) -> Result<Self::Ok, Self::Error> {
        let start = self.key_buf.len();
        self.key_buf.try_reserve(value.len())?;
        self.key_buf.push_str(value);
        let end = self.key_buf.len();
        Ok(KeyRef::Arena(start..end))
    }

    fn serialize_bytes(self, _value: &[u8]) -> Result<Self::Ok, Self::Error> {
        Err(key_must_be_string())
    }

    fn serialize_none(self) -> Result<Self::Ok, Self::Error> {
        Err(key_must_be_string())
    }

    fn serialize_some<T: ?Sized + Serialize>(self, _value: &T) -> Result<Self::Ok, Self::Error> {
        Err(key_must_be_string())
    }

    fn serialize_unit(self) -> Result<Self::Ok, Self::Error> {
        Err(key_must_be_string())
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Result<Self::Ok, Self::Error> {
        Err(key_must_be_string())
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
    ) -> Result<Self::Ok, Self::Error> {
        Ok(KeyRef::Static(variant))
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
        Err(key_must_be_string())
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        Err(key_must_be_string())
    }

    fn serialize_tuple(self, _len: usize) -> Result<Self::SerializeTuple, Self::Error> {
        Err(key_must_be_string())
    }

    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleStruct, Self::Error> {
        Err(key_must_be_string())
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleVariant, Self::Error> {
        Err(key_must_be_string())
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        Err(key_must_be_string())
    }

    fn serialize_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStruct, Self::Error> {
        Err(key_must_be_string())
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStructVariant, Self::Error> {
        Err(key_must_be_string())
    }

    fn collect_str<T: ?Sized + std::fmt::Display>(
        self,
        value: &T,
    ) -> Result<Self::Ok, Self::Error> {
        self.write_display(value)
    }

    fn is_human_readable(&self) -> bool {
        true
    }
}

fn key_must_be_string() -> CanonicalValueError {
    CanonicalValueError::Invalid("unsupported canonical JSON object key")
}
