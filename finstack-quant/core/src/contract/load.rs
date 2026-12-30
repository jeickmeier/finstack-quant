//! Shared JSON loading helpers for strict persisted contracts.

use std::fmt::Write as _;

use serde::de::DeserializeOwned;

use super::{ContractError, Diagnostic, LoadLimits, LoadPhase, Severity, ValidationReport};

/// Check encoded-size and JSON nesting-depth limits without building a tree.
///
/// The depth pass is lexical and allocation-free. It counts object and array
/// delimiters outside strings, honors JSON string escapes, and deliberately
/// does not validate JSON syntax. Callers must still parse the document once
/// into their target type after this check succeeds.
///
/// # Arguments
///
/// * `bytes` - Complete JSON document whose encoded size and lexical nesting
///   depth are checked.
/// * `limits` - Resource policy providing the maximum byte length and nesting
///   depth.
///
/// # Errors
///
/// Returns [`ContractError::LimitExceeded`] when the byte or JSON-depth bound
/// is exceeded. Malformed JSON within those bounds is accepted here and must
/// be rejected by the caller's parser.
pub fn check_json_limits(bytes: &[u8], limits: &LoadLimits) -> Result<(), ContractError> {
    limits.validate()?;
    check_limit("bytes", bytes.len(), limits.max_bytes)?;
    scan_json_depth(bytes, limits.max_depth)
}

/// Check the compact UTF-8 JSON size and nesting of an already parsed value.
///
/// # Arguments
///
/// * `value` - Parsed JSON tree to measure without building a serialized buffer.
/// * `limits` - Resource policy providing the maximum compact byte length and
///   nesting depth.
///
/// # Errors
///
/// Returns [`ContractError::LimitExceeded`] when the compact encoding exceeds
/// the byte or depth bound. Serialization failures propagate as core errors.
pub fn check_json_value_limits(
    value: &serde_json::Value,
    limits: &LoadLimits,
) -> Result<(), ContractError> {
    limits.validate()?;
    // Traverse at most 96 ancestors before handing the tree to serde's
    // recursive writer. This bounds scratch work by depth, not array width.
    fn depth(value: &serde_json::Value, level: usize) -> Result<usize, ContractError> {
        let next = level + 1;
        let mut deepest = next;
        match value {
            serde_json::Value::Array(items) => {
                check_limit("JSON depth", next, super::limits::DEFAULT_MAX_DEPTH)?;
                for item in items {
                    deepest = deepest.max(depth(item, next)?);
                }
            }
            serde_json::Value::Object(map) => {
                check_limit("JSON depth", next, super::limits::DEFAULT_MAX_DEPTH)?;
                for item in map.values() {
                    deepest = deepest.max(depth(item, next)?);
                }
            }
            _ => return Ok(level),
        }
        Ok(deepest)
    }
    let max_found = depth(value, 0)?;
    let mut bytes = ByteCount(0);
    serde_json::to_writer(&mut bytes, value).map_err(|error| {
        crate::Error::Internal(format!("failed to measure compact JSON: {error}"))
    })?;
    check_limit("bytes", bytes.0, limits.max_bytes)?;
    check_limit("JSON depth", max_found, limits.max_depth)
}

fn check_limit(what: &'static str, found: usize, limit: usize) -> Result<(), ContractError> {
    if found > limit {
        return Err(ContractError::LimitExceeded { what, found, limit });
    }
    Ok(())
}

struct ByteCount(usize);

impl std::io::Write for ByteCount {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0 = self
            .0
            .checked_add(buf.len())
            .ok_or_else(|| std::io::Error::other("compact JSON length overflow"))?;
        Ok(buf.len())
    }

    #[inline]
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[inline]
const fn has_byte_mask(word: u64, byte: u8) -> u64 {
    let x = word ^ u64::from_le_bytes([byte; 8]);
    x.wrapping_sub(0x0101_0101_0101_0101) & !x & 0x8080_8080_8080_8080
}

fn scan_json_depth(bytes: &[u8], max_depth: usize) -> Result<(), ContractError> {
    let mut i = 0usize;
    let mut depth = 0usize;
    let mut max_found = 0usize;
    let mut in_string = false;

    while i < bytes.len() {
        if in_string {
            while let Some(chunk) = bytes.get(i..).and_then(|s| s.first_chunk::<8>()) {
                let word = u64::from_le_bytes(*chunk);
                let mask = has_byte_mask(word, b'"') | has_byte_mask(word, b'\\');
                if mask == 0 {
                    i += 8;
                } else {
                    i += (mask.trailing_zeros() >> 3) as usize;
                    break;
                }
            }
            if i >= bytes.len() {
                break;
            }
            match bytes[i] {
                b'\\' => i = i.saturating_add(2),
                b'"' => {
                    in_string = false;
                    i += 1;
                }
                _ => i += 1,
            }
        } else {
            while let Some(chunk) = bytes.get(i..).and_then(|s| s.first_chunk::<8>()) {
                let word = u64::from_le_bytes(*chunk);
                // (b | 0x20) == b'{' matches ONLY '[' (0x5B) and '{' (0x7B);
                // (b | 0x20) == b'}' matches ONLY ']' (0x5D) and '}' (0x7D).
                let lower = word | 0x2020_2020_2020_2020;
                let mask = has_byte_mask(word, b'"')
                    | has_byte_mask(lower, b'{')
                    | has_byte_mask(lower, b'}');
                if mask == 0 {
                    i += 8;
                } else {
                    i += (mask.trailing_zeros() >> 3) as usize;
                    break;
                }
            }
            if i >= bytes.len() {
                break;
            }
            match bytes[i] {
                b'"' => {
                    in_string = true;
                    i += 1;
                }
                b'{' | b'[' => {
                    depth = depth.saturating_add(1);
                    max_found = max_found.max(depth);
                    i += 1;
                }
                b'}' | b']' => {
                    depth = depth.saturating_sub(1);
                    i += 1;
                }
                _ => i += 1,
            }
        }
    }
    check_limit("JSON depth", max_found, max_depth)
}

enum PathSegment {
    Index(usize),
    Key(String),
}

/// Parse bounded UTF-8 JSON bytes as a [`serde_json::Value`] under explicit
/// resource bounds, rejecting duplicate object keys at any nesting level.
///
/// The encoded byte length and resulting container depth are checked against
/// `limits`. JSON syntax failures are returned as structured parse diagnostics
/// with their source line and column.
///
/// # Arguments
///
/// * `bytes` - Complete UTF-8 JSON document to parse.
/// * `limits` - Resource policy bounding encoded bytes, nesting depth, and
///   retained diagnostics.
///
/// # Errors
///
/// Returns [`ContractError::LimitExceeded`] when the byte or depth bound is
/// exceeded, or [`ContractError::Report`] when JSON parsing fails or an object
/// contains duplicate keys.
pub fn parse_json_value(
    bytes: &[u8],
    limits: &LoadLimits,
) -> Result<serde_json::Value, ContractError> {
    parse_document(bytes, limits, None)
}

/// Validate a complete document before direct typed deserialization without
/// retaining an intermediate tree. Objects retain their keys for duplicate
/// detection, and arrays count every supplied entry, including invalid ones.
///
/// # Arguments
///
/// * `bytes` - Complete source document, before any lossy JSON conversion.
/// * `limits` - Enclosing byte, depth and diagnostic policy.
/// * `collections` - Exact RFC 6901 location, resource label and maximum number
///   of array items or object members for each owner-selected collection.
pub fn check_json_collections(
    bytes: &[u8],
    limits: &LoadLimits,
    collections: &[(&str, &'static str, usize)],
) -> Result<(), ContractError> {
    let mut checks = CollectionChecks {
        bounds: collections,
        pointer: String::new(),
        exceeded: None,
    };
    parse_document(bytes, limits, Some(&mut checks)).map(drop)
}

struct CollectionChecks<'a> {
    bounds: &'a [(&'a str, &'static str, usize)],
    pointer: String,
    exceeded: Option<ContractError>,
}

impl CollectionChecks<'_> {
    fn check<E: serde::de::Error>(&mut self, found: usize) -> Result<(), E> {
        for &(pointer, what, limit) in self.bounds {
            if self.pointer == pointer && found > limit {
                self.exceeded = Some(ContractError::LimitExceeded { what, found, limit });
                return Err(E::custom("collection exceeds owner limit"));
            }
        }
        Ok(())
    }
}

fn parse_document(
    bytes: &[u8],
    limits: &LoadLimits,
    mut checks: Option<&mut CollectionChecks<'_>>,
) -> Result<serde_json::Value, ContractError> {
    check_json_limits(bytes, limits)?;
    check_integer_tokens(bytes, limits)?;
    let mut duplicate_segments = Vec::new();
    let mut de = serde_json::Deserializer::from_slice(bytes);
    let result = serde::de::DeserializeSeed::deserialize(
        UniqueKeyValueSeed {
            duplicate_segments: &mut duplicate_segments,
            checks: checks.as_deref_mut(),
        },
        &mut de,
    )
    .and_then(|value| {
        de.end()?;
        Ok(value)
    });
    result.map_err(|error| {
        if let Some(limit) = checks.and_then(|c| c.exceeded.take()) {
            return limit;
        }
        let duplicate_pointer = if duplicate_segments.is_empty() {
            None
        } else {
            let mut pointer = String::new();
            for segment in duplicate_segments.iter().rev() {
                match segment {
                    PathSegment::Index(idx) => {
                        let _ = write!(pointer, "/{idx}");
                    }
                    PathSegment::Key(key) => append_json_pointer_segment(&mut pointer, key),
                }
            }
            Some(pointer)
        };
        let mut report = ValidationReport::new(limits);
        report.push(Diagnostic::from_parse_error(&error, duplicate_pointer));
        report.into_error()
    })
}

// serde_json can silently demote an out-of-range integer token to f64.
// Examine only bare integers, leaving grammar, fractions and exponents to serde.
fn check_integer_tokens(bytes: &[u8], limits: &LoadLimits) -> Result<(), ContractError> {
    let mut offset = 0;
    while let Some(&byte) = bytes.get(offset) {
        match byte {
            b'"' => {
                offset += 1;
                while let Some(&next) = bytes.get(offset) {
                    offset += 1;
                    match next {
                        b'\\' => offset += 1,
                        b'"' => break,
                        _ => {}
                    }
                }
            }
            b'-' | b'0'..=b'9' => {
                let start = offset;
                let mut integer = true;
                while let Some(&next) = bytes.get(offset) {
                    match next {
                        b'.' | b'e' | b'E' => integer = false,
                        b'+' | b'-' | b'0'..=b'9' => {}
                        _ => break,
                    }
                    offset += 1;
                }
                let token = &bytes[start..offset];
                if integer && token.len() >= 20 {
                    let bound = if byte == b'-' {
                        b"-9223372036854775808"
                    } else {
                        b"18446744073709551615"
                    };
                    if token.len() > bound.len() || token > bound.as_slice() {
                        let mut report = ValidationReport::new(limits);
                        report.push(Diagnostic::new(
                            "contract/parse-error",
                            LoadPhase::Parse,
                            Severity::Error,
                            format!("JSON integer outside i64/u64 range at byte {start}"),
                        ));
                        return Err(report.into_error());
                    }
                }
            }
            _ => offset += 1,
        }
    }
    Ok(())
}

struct UniqueKeyValueSeed<'a, 'b> {
    checks: Option<&'a mut CollectionChecks<'b>>,
    duplicate_segments: &'a mut Vec<PathSegment>,
}

impl<'de> serde::de::DeserializeSeed<'de> for UniqueKeyValueSeed<'_, '_> {
    type Value = serde_json::Value;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_any(self)
    }
}

impl<'de> serde::de::Visitor<'de> for UniqueKeyValueSeed<'_, '_> {
    type Value = serde_json::Value;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("any valid JSON value without duplicate object keys")
    }

    fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Bool(v))
    }

    fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Number(v.into()))
    }

    fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Number(v.into()))
    }

    fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E>
    where
        E: serde::de::Error,
    {
        serde_json::Number::from_f64(v)
            .map(serde_json::Value::Number)
            .ok_or_else(|| serde::de::Error::custom("non-finite JSON number"))
    }

    fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
        if self.checks.is_some() {
            return Ok(serde_json::Value::Null);
        }
        Ok(serde_json::Value::String(v.to_owned()))
    }

    fn visit_string<E>(self, v: String) -> Result<Self::Value, E> {
        Ok(serde_json::Value::String(v))
    }

    fn visit_none<E>(self) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Null)
    }

    fn visit_some<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        serde::de::DeserializeSeed::deserialize(self, deserializer)
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Null)
    }

    fn visit_seq<A>(mut self, mut seq: A) -> Result<Self::Value, A::Error>
    where
        A: serde::de::SeqAccess<'de>,
    {
        let mut items = Vec::new();
        let mut count = 0usize;
        loop {
            let len = self
                .checks
                .as_deref_mut()
                .filter(|checks| !checks.bounds.is_empty())
                .map(|checks| {
                    let len = checks.pointer.len();
                    let _ = write!(checks.pointer, "/{count}");
                    len
                });
            let result = seq.next_element_seed(UniqueKeyValueSeed {
                duplicate_segments: self.duplicate_segments,
                checks: self.checks.as_deref_mut(),
            });
            if let (Some(checks), Some(len)) = (self.checks.as_deref_mut(), len) {
                checks.pointer.truncate(len);
            }
            match result {
                Ok(Some(value)) => {
                    count = count
                        .checked_add(1)
                        .ok_or_else(|| serde::de::Error::custom("array cardinality overflow"))?;
                    if let Some(checks) = self.checks.as_deref_mut() {
                        checks.check(count)?;
                    } else {
                        items.push(value);
                    }
                }
                Ok(None) => break,
                Err(err) => {
                    if !self.duplicate_segments.is_empty() {
                        self.duplicate_segments.push(PathSegment::Index(count));
                    }
                    return Err(err);
                }
            }
        }
        Ok(serde_json::Value::Array(items))
    }

    fn visit_map<A>(mut self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: serde::de::MapAccess<'de>,
    {
        let mut entries = serde_json::Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if let Some(checks) = self.checks.as_deref_mut() {
                checks.check(
                    entries
                        .len()
                        .checked_add(1)
                        .ok_or_else(|| serde::de::Error::custom("object cardinality overflow"))?,
                )?;
            }
            match entries.entry(key) {
                serde_json::map::Entry::Occupied(occ) => {
                    let msg = format!("duplicate JSON object key {:?}", occ.key());
                    self.duplicate_segments
                        .push(PathSegment::Key(occ.key().clone()));
                    return Err(serde::de::Error::custom(msg));
                }
                serde_json::map::Entry::Vacant(vac) => {
                    let len = self
                        .checks
                        .as_deref_mut()
                        .filter(|checks| !checks.bounds.is_empty())
                        .map(|checks| {
                            let len = checks.pointer.len();
                            append_json_pointer_segment(&mut checks.pointer, vac.key());
                            len
                        });
                    let result = map.next_value_seed(UniqueKeyValueSeed {
                        duplicate_segments: self.duplicate_segments,
                        checks: self.checks.as_deref_mut(),
                    });
                    if let (Some(checks), Some(len)) = (self.checks.as_deref_mut(), len) {
                        checks.pointer.truncate(len);
                    }
                    match result {
                        Ok(value) => {
                            vac.insert(value);
                        }
                        Err(err) => {
                            if !self.duplicate_segments.is_empty() {
                                self.duplicate_segments
                                    .push(PathSegment::Key(vac.key().clone()));
                            }
                            return Err(err);
                        }
                    }
                }
            }
        }
        if self.checks.is_some() {
            return Ok(serde_json::Value::Null);
        }
        Ok(serde_json::Value::Object(entries))
    }
}

pub(super) fn append_json_pointer_segment(pointer: &mut String, segment: &str) {
    pointer.push('/');
    for ch in segment.chars() {
        match ch {
            '~' => pointer.push_str("~0"),
            '/' => pointer.push_str("~1"),
            _ => pointer.push(ch),
        }
    }
}

/// Deserialize a parsed JSON value with a structured shape diagnostic.
///
/// # Arguments
///
/// * `value` - Parsed JSON document to deserialize into `T`.
/// * `limits` - Resource policy bounding retained diagnostics.
///
/// # Errors
///
/// Returns [`ContractError::Report`] with code
/// `"contract/structure-invalid"` when the document does not match `T`.
pub fn deserialize_json_value<T>(
    value: serde_json::Value,
    limits: &LoadLimits,
) -> Result<T, ContractError>
where
    T: DeserializeOwned,
{
    check_json_value_limits(&value, limits)?;
    serde_json::from_value(value).map_err(|error| {
        let mut report = ValidationReport::new(limits);
        report.push(Diagnostic::new(
            "contract/structure-invalid",
            LoadPhase::Structure,
            Severity::Error,
            error.to_string(),
        ));
        report.into_error()
    })
}

#[cfg(test)]
mod tests {
    use super::{
        ContractError, LoadLimits, check_json_limits, check_json_value_limits, parse_json_value,
    };

    #[test]
    fn parsed_json_uses_the_same_compact_size_and_depth_limits() {
        let value = serde_json::json!({"é\\\"[": [1.25e-20, {"[{}]": "\\\"[é"}], "bool": false});
        let compact = serde_json::to_vec(&value).expect("valid JSON encoding");
        for limits in [
            LoadLimits::default().with_max_bytes(compact.len()),
            LoadLimits::default()
                .with_max_bytes(compact.len() - 1)
                .with_max_depth(2),
            LoadLimits::default().with_max_depth(2),
        ] {
            assert_eq!(
                check_json_value_limits(&value, &limits)
                    .err()
                    .map(|error| error.to_string()),
                check_json_limits(&compact, &limits)
                    .err()
                    .map(|error| error.to_string()),
            );
        }
    }

    #[test]
    fn swar_chunk_boundary_escapes_and_duplicate_array_pointer() {
        // Backslash landing at indices 7, 8, 15 (crossing 8-byte SWAR boundaries).
        for pad in 0..16 {
            let prefix = "a".repeat(pad);
            let doc = format!(r#"{{"{prefix}\"[{{}}":"ok","n":[]}}"#);
            check_json_limits(doc.as_bytes(), &LoadLimits::default().with_max_depth(2))
                .expect("escaped quote and brackets inside string must not increase depth");
        }

        // Duplicate key nested inside an array reports exact RFC 6901 pointer.
        let err = parse_json_value(
            br#"{"items":[{"x":1},{"k":1,"k":2}]}"#,
            &LoadLimits::default(),
        )
        .expect_err("duplicate key inside array must fail");
        match err {
            ContractError::Report(report) => {
                assert_eq!(
                    report.get_diagnostics()[0].pointer.as_deref(),
                    Some("/items/1/k")
                );
            }
            other => panic!("expected Report, got {other:?}"),
        }

        // Depth 96 passes, depth 97 reports found == 97.
        let d96 = format!("{}{}", "[".repeat(96), "]".repeat(96));
        let d97 = format!("{}{}", "[".repeat(97), "]".repeat(97));
        check_json_limits(d96.as_bytes(), &LoadLimits::default()).expect("depth 96");
        assert!(matches!(
            check_json_limits(d97.as_bytes(), &LoadLimits::default()),
            Err(ContractError::LimitExceeded {
                what: "JSON depth",
                found: 97,
                limit: 96,
            })
        ));
    }

    #[test]
    fn limit_exceeded_reports_full_compact_bytes_and_true_max_depth() {
        let value = serde_json::json!({"a": "hello world", "b": "goodbye world"});
        let compact = serde_json::to_vec(&value).expect("valid JSON encoding");
        assert_eq!(compact.len(), 39);

        let byte_limits = LoadLimits::default().with_max_bytes(10);
        let value_byte_err = check_json_value_limits(&value, &byte_limits);
        let raw_byte_err = check_json_limits(&compact, &byte_limits);
        assert!(matches!(
            value_byte_err,
            Err(ContractError::LimitExceeded {
                what: "bytes",
                found: 39,
                limit: 10,
            })
        ));
        assert!(matches!(
            raw_byte_err,
            Err(ContractError::LimitExceeded {
                what: "bytes",
                found: 39,
                limit: 10,
            })
        ));

        let deep_bytes = b"[[[[[]]]]]";
        let deep_value: serde_json::Value =
            serde_json::from_slice(deep_bytes).expect("valid nested array");
        let depth_limits = LoadLimits::default().with_max_depth(2);
        assert!(matches!(
            check_json_limits(deep_bytes, &depth_limits),
            Err(ContractError::LimitExceeded {
                what: "JSON depth",
                found: 5,
                limit: 2,
            })
        ));
        assert!(matches!(
            check_json_value_limits(&deep_value, &depth_limits),
            Err(ContractError::LimitExceeded {
                what: "JSON depth",
                found: 5,
                limit: 2,
            })
        ));
    }
}
