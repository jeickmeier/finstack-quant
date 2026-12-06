//! Direct flat-arena canonical JSON byte serializer that rejects non-finite
//! floats instead of serializing them as `null`.
//!
//! Serializes any `Serialize` value in a single pass into compact, UTF-8,
//! recursively key-sorted JSON bytes (or streams the root object directly into
//! a SHA-256 hasher) without building an intermediate `serde_json::Value` DOM.

use std::fmt::Write as _;
use std::ops::Range;

use serde::ser::{
    self, Impossible, SerializeMap, SerializeSeq, SerializeStruct, SerializeStructVariant,
    SerializeTuple, SerializeTupleStruct, SerializeTupleVariant,
};
use serde::{Serialize, Serializer};
use sha2::{Digest, Sha256};

use crate::NonFiniteKind;

// RawValue advertises this pseudo-struct to serializers. Delegate that complete
// pseudo-struct to serde_json's public Value serializer so serde_json, rather
// than this module, owns the embedded-JSON decoding behavior.
const SERDE_JSON_RAW_VALUE_TOKEN: &str = "$serde_json::private::RawValue";

pub(super) fn to_canonical_bytes<T: ?Sized + Serialize>(
    value: &T,
) -> Result<Vec<u8>, CanonicalValueError> {
    let mut state = CanonicalState::new(None);
    value.serialize(CanonicalSerializer {
        state: &mut state,
        is_root: true,
    })?;
    Ok(state.buf)
}

pub(super) fn hash_canonical<T: ?Sized + Serialize>(
    value: &T,
    hasher: &mut Sha256,
) -> Result<(), CanonicalValueError> {
    let mut state = CanonicalState::new(Some(hasher));
    value.serialize(CanonicalSerializer {
        state: &mut state,
        is_root: true,
    })?;
    if !state.root_hashed
        && let Some(hasher) = state.root_hasher.take()
    {
        hasher.update(&state.buf);
    }
    Ok(())
}

#[derive(Debug)]
pub(super) enum CanonicalValueError {
    NonFinite(NonFiniteKind),
    Custom(String),
}

impl std::fmt::Display for CanonicalValueError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NonFinite(kind) => write!(formatter, "non-finite value: {kind}"),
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

#[derive(Clone)]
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

struct CanonicalState<'h> {
    buf: Vec<u8>,
    tmp: Vec<u8>,
    entries: Vec<(KeyRef, Range<usize>)>,
    key_buf: String,
    str_scratch: String,
    root_hasher: Option<&'h mut Sha256>,
    root_hashed: bool,
}

impl<'h> CanonicalState<'h> {
    fn new(root_hasher: Option<&'h mut Sha256>) -> Self {
        Self {
            buf: Vec::with_capacity(256),
            tmp: Vec::new(),
            entries: Vec::new(),
            key_buf: String::new(),
            str_scratch: String::new(),
            root_hasher,
            root_hashed: false,
        }
    }
}

struct Sha256Writer<'a>(&'a mut Sha256);

impl std::io::Write for Sha256Writer<'_> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.update(buf);
        Ok(buf.len())
    }

    #[inline]
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[inline]
fn write_json_str_vec(buf: &mut Vec<u8>, s: &str) -> Result<(), CanonicalValueError> {
    if !s
        .as_bytes()
        .iter()
        .any(|&b| b < 0x20 || b == b'"' || b == b'\\')
    {
        buf.reserve(s.len() + 2);
        buf.push(b'"');
        buf.extend_from_slice(s.as_bytes());
        buf.push(b'"');
        Ok(())
    } else {
        serde_json::to_writer(buf, s)
            .map_err(|error| CanonicalValueError::Custom(error.to_string()))
    }
}

#[inline]
fn write_json_str_hasher(hasher: &mut Sha256, s: &str) -> Result<(), CanonicalValueError> {
    if !s
        .as_bytes()
        .iter()
        .any(|&b| b < 0x20 || b == b'"' || b == b'\\')
    {
        hasher.update(b"\"");
        hasher.update(s.as_bytes());
        hasher.update(b"\"");
        Ok(())
    } else {
        let mut writer = Sha256Writer(hasher);
        serde_json::to_writer(&mut writer, s)
            .map_err(|error| CanonicalValueError::Custom(error.to_string()))
    }
}

struct CanonicalSerializer<'a, 'h> {
    state: &'a mut CanonicalState<'h>,
    is_root: bool,
}

impl<'a, 'h> Serializer for CanonicalSerializer<'a, 'h> {
    type Ok = ();
    type Error = CanonicalValueError;
    type SerializeSeq = SequenceSerializer<'a, 'h>;
    type SerializeTuple = SequenceSerializer<'a, 'h>;
    type SerializeTupleStruct = SequenceSerializer<'a, 'h>;
    type SerializeTupleVariant = TupleVariantSerializer<'a, 'h>;
    type SerializeMap = MapSerializer<'a, 'h>;
    type SerializeStruct = StructSerializer<'a, 'h>;
    type SerializeStructVariant = StructVariantSerializer<'a, 'h>;

    fn serialize_bool(self, value: bool) -> Result<(), Self::Error> {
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
        serde_json::to_writer(&mut self.state.buf, &value)
            .map_err(|error| CanonicalValueError::Custom(error.to_string()))
    }

    fn serialize_i128(self, value: i128) -> Result<(), Self::Error> {
        if let Ok(unsigned) = u64::try_from(value) {
            self.serialize_u64(unsigned)
        } else if let Ok(signed) = i64::try_from(value) {
            self.serialize_i64(signed)
        } else {
            Err(CanonicalValueError::Custom(
                "JSON number is outside the supported integer range".to_string(),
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
        serde_json::to_writer(&mut self.state.buf, &value)
            .map_err(|error| CanonicalValueError::Custom(error.to_string()))
    }

    fn serialize_u128(self, value: u128) -> Result<(), Self::Error> {
        u64::try_from(value).map_or_else(
            |_| {
                Err(CanonicalValueError::Custom(
                    "JSON number is outside the supported integer range".to_string(),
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
        self.state.buf.push(b'[');
        for (i, &byte) in value.iter().enumerate() {
            if i > 0 {
                self.state.buf.push(b',');
            }
            serde_json::to_writer(&mut self.state.buf, &byte)
                .map_err(|error| CanonicalValueError::Custom(error.to_string()))?;
        }
        self.state.buf.push(b']');
        Ok(())
    }

    fn serialize_none(self) -> Result<(), Self::Error> {
        self.serialize_unit()
    }

    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<(), Self::Error> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<(), Self::Error> {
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
        self.state.buf.push(b'{');
        write_json_str_vec(&mut self.state.buf, variant)?;
        self.state.buf.push(b':');
        value.serialize(CanonicalSerializer {
            state: self.state,
            is_root: false,
        })?;
        self.state.buf.push(b'}');
        Ok(())
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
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
        self.state.buf.push(b'{');
        write_json_str_vec(&mut self.state.buf, variant)?;
        self.state.buf.extend_from_slice(b":[");
        Ok(TupleVariantSerializer {
            state: self.state,
            first: true,
        })
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        Ok(MapSerializer::new(self.state, self.is_root))
    }

    fn serialize_struct(
        self,
        name: &'static str,
        len: usize,
    ) -> Result<Self::SerializeStruct, Self::Error> {
        if name == SERDE_JSON_RAW_VALUE_TOKEN {
            let inner = serde_json::value::Serializer
                .serialize_struct(name, len)
                .map_err(|error| CanonicalValueError::Custom(error.to_string()))?;
            Ok(StructSerializer::RawValue {
                state: self.state,
                inner,
            })
        } else {
            Ok(StructSerializer::Canonical(MapSerializer::new(
                self.state,
                self.is_root,
            )))
        }
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStructVariant, Self::Error> {
        self.state.buf.push(b'{');
        write_json_str_vec(&mut self.state.buf, variant)?;
        self.state.buf.push(b':');
        Ok(StructVariantSerializer {
            map: MapSerializer::new(self.state, false),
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

struct SequenceSerializer<'a, 'h> {
    state: &'a mut CanonicalState<'h>,
    first: bool,
}

impl SerializeSeq for SequenceSerializer<'_, '_> {
    type Ok = ();
    type Error = CanonicalValueError;

    fn serialize_element<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
        if !self.first {
            self.state.buf.push(b',');
        }
        self.first = false;
        value.serialize(CanonicalSerializer {
            state: self.state,
            is_root: false,
        })
    }

    fn end(self) -> Result<(), Self::Error> {
        self.state.buf.push(b']');
        Ok(())
    }
}

impl SerializeTuple for SequenceSerializer<'_, '_> {
    type Ok = ();
    type Error = CanonicalValueError;

    fn serialize_element<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
        SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<(), Self::Error> {
        SerializeSeq::end(self)
    }
}

impl SerializeTupleStruct for SequenceSerializer<'_, '_> {
    type Ok = ();
    type Error = CanonicalValueError;

    fn serialize_field<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
        SerializeSeq::serialize_element(self, value)
    }

    fn end(self) -> Result<(), Self::Error> {
        SerializeSeq::end(self)
    }
}

struct TupleVariantSerializer<'a, 'h> {
    state: &'a mut CanonicalState<'h>,
    first: bool,
}

impl SerializeTupleVariant for TupleVariantSerializer<'_, '_> {
    type Ok = ();
    type Error = CanonicalValueError;

    fn serialize_field<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
        if !self.first {
            self.state.buf.push(b',');
        }
        self.first = false;
        value.serialize(CanonicalSerializer {
            state: self.state,
            is_root: false,
        })
    }

    fn end(self) -> Result<(), Self::Error> {
        self.state.buf.extend_from_slice(b"]}");
        Ok(())
    }
}

struct MapSerializer<'a, 'h> {
    state: &'a mut CanonicalState<'h>,
    buf_mark: usize,
    entries_mark: usize,
    key_mark: usize,
    is_root: bool,
    next_key: Option<KeyRef>,
}

impl<'a, 'h> MapSerializer<'a, 'h> {
    fn new(state: &'a mut CanonicalState<'h>, is_root: bool) -> Self {
        let buf_mark = state.buf.len();
        let entries_mark = state.entries.len();
        let key_mark = state.key_buf.len();
        Self {
            state,
            buf_mark,
            entries_mark,
            key_mark,
            is_root,
            next_key: None,
        }
    }

    fn finish(self) -> Result<&'a mut CanonicalState<'h>, CanonicalValueError> {
        let state = self.state;
        let entries_mark = self.entries_mark;
        let key_mark = self.key_mark;
        let buf_mark = self.buf_mark;
        let entries = &mut state.entries[entries_mark..];

        if entries.is_empty() {
            if self.is_root
                && let Some(hasher) = state.root_hasher.take()
            {
                hasher.update(b"{}");
                state.root_hashed = true;
            } else {
                state.buf.extend_from_slice(b"{}");
            }
            state.entries.truncate(entries_mark);
            state.key_buf.truncate(key_mark);
            return Ok(state);
        }

        let key_buf = &state.key_buf;
        if entries.len() > 1
            && entries
                .windows(2)
                .any(|w| w[0].0.as_str(key_buf) > w[1].0.as_str(key_buf))
        {
            // Stable sort preserves emission order so last-wins deduplication matches BTreeMap::insert.
            entries.sort_by(|a, b| a.0.as_str(key_buf).cmp(b.0.as_str(key_buf)));
        }

        let len = entries.len();
        if self.is_root
            && let Some(hasher) = state.root_hasher.take()
        {
            debug_assert_eq!(buf_mark, 0);
            hasher.update(b"{");
            let mut emitted = false;
            for i in 0..len {
                let key = entries[i].0.as_str(key_buf);
                if i + 1 < len && key == entries[i + 1].0.as_str(key_buf) {
                    continue;
                }
                if emitted {
                    hasher.update(b",");
                }
                emitted = true;
                write_json_str_hasher(hasher, key)?;
                hasher.update(b":");
                let range = &entries[i].1;
                hasher.update(&state.buf[range.start..range.end]);
            }
            hasher.update(b"}");
            state.root_hashed = true;
            state.buf.truncate(buf_mark);
        } else {
            state.tmp.clear();
            let val_bytes = state.buf.len().saturating_sub(buf_mark);
            state.tmp.reserve(val_bytes + len * 16 + 2);
            state.tmp.push(b'{');
            let mut emitted = false;
            for i in 0..len {
                let key = entries[i].0.as_str(key_buf);
                if i + 1 < len && key == entries[i + 1].0.as_str(key_buf) {
                    continue;
                }
                if emitted {
                    state.tmp.push(b',');
                }
                emitted = true;
                write_json_str_vec(&mut state.tmp, key)?;
                state.tmp.push(b':');
                let range = &entries[i].1;
                state
                    .tmp
                    .extend_from_slice(&state.buf[range.start..range.end]);
            }
            state.tmp.push(b'}');

            if self.is_root {
                debug_assert_eq!(buf_mark, 0);
                std::mem::swap(&mut state.buf, &mut state.tmp);
            } else {
                state.buf.truncate(buf_mark);
                state.buf.extend_from_slice(&state.tmp);
            }
        }

        state.entries.truncate(entries_mark);
        state.key_buf.truncate(key_mark);
        Ok(state)
    }
}

type SerdeJsonStructSerializer = <serde_json::value::Serializer as Serializer>::SerializeStruct;

enum StructSerializer<'a, 'h> {
    Canonical(MapSerializer<'a, 'h>),
    RawValue {
        state: &'a mut CanonicalState<'h>,
        inner: SerdeJsonStructSerializer,
    },
}

impl SerializeStruct for StructSerializer<'_, '_> {
    type Ok = ();
    type Error = CanonicalValueError;

    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Self::Error> {
        match self {
            Self::Canonical(serializer) => serializer.serialize_field(key, value),
            Self::RawValue { inner, .. } => inner
                .serialize_field(key, value)
                .map_err(|error| CanonicalValueError::Custom(error.to_string())),
        }
    }

    fn end(self) -> Result<(), Self::Error> {
        match self {
            Self::Canonical(serializer) => SerializeStruct::end(serializer),
            Self::RawValue { state, inner } => {
                let mut val = SerializeStruct::end(inner)
                    .map_err(|error| CanonicalValueError::Custom(error.to_string()))?;
                val.sort_all_objects();
                serde_json::to_writer(&mut state.buf, &val)
                    .map_err(|error| CanonicalValueError::Custom(error.to_string()))
            }
        }
    }
}

impl SerializeMap for MapSerializer<'_, '_> {
    type Ok = ();
    type Error = CanonicalValueError;

    fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<(), Self::Error> {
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
        value.serialize(CanonicalSerializer {
            state: self.state,
            is_root: false,
        })?;
        let val_end = self.state.buf.len();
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

impl SerializeStruct for MapSerializer<'_, '_> {
    type Ok = ();
    type Error = CanonicalValueError;

    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Self::Error> {
        let val_start = self.state.buf.len();
        value.serialize(CanonicalSerializer {
            state: self.state,
            is_root: false,
        })?;
        let val_end = self.state.buf.len();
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

struct StructVariantSerializer<'a, 'h> {
    map: MapSerializer<'a, 'h>,
}

impl SerializeStructVariant for StructVariantSerializer<'_, '_> {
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
            self.write_display(&value)
        } else {
            Err(CanonicalValueError::NonFinite(NonFiniteKind::classify(
                f64::from(value),
            )))
        }
    }

    fn serialize_f64(self, value: f64) -> Result<Self::Ok, Self::Error> {
        if value.is_finite() {
            self.write_display(&value)
        } else {
            Err(CanonicalValueError::NonFinite(NonFiniteKind::classify(
                value,
            )))
        }
    }

    fn serialize_char(self, value: char) -> Result<Self::Ok, Self::Error> {
        let start = self.key_buf.len();
        self.key_buf.push(value);
        let end = self.key_buf.len();
        Ok(KeyRef::Arena(start..end))
    }

    fn serialize_str(self, value: &str) -> Result<Self::Ok, Self::Error> {
        let start = self.key_buf.len();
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
    CanonicalValueError::Custom("JSON object key must serialize as a string".to_string())
}
