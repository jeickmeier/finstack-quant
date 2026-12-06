//! Canonical JSON serialization and SHA-256 content-hash implementation.

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::InputError;

use super::value_serializer::CanonicalValueError;

/// Canonicalization algorithm version mixed into content-hash preimages.
pub const CANONICAL_VERSION: &str = "c1";

const HASH_DOMAIN: &[u8] = b"finstack-canon/";
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// Serialize a value to deterministic, compact, key-sorted JSON bytes.
///
/// The value is serialized exactly once into a checked JSON stream. Every
/// floating-point value emitted during that pass must be finite.
///
/// # Arguments
///
/// * `value` - Serializable value whose JSON object keys will be sorted
///   recursively while array order and scalar representations remain unchanged.
///
/// # Errors
///
/// Returns [`crate::Error::Input`] when a serialized `f32` or `f64` is not
/// finite, or [`crate::Error::Internal`] when the value's serde implementation
/// cannot produce JSON.
pub fn to_canonical_bytes<T: Serialize>(value: &T) -> crate::Result<Vec<u8>> {
    super::value_serializer::to_canonical_bytes(value).map_err(canonical_value_error)
}

/// Compute a versioned SHA-256 digest over a value's canonical JSON bytes.
///
/// The preimage is `b"finstack-canon/" || CANONICAL_VERSION || b"\0" || bytes`.
/// The returned string embeds the digest algorithm as `"sha256:<64-hex>"`;
/// [`CANONICAL_VERSION`] remains a separate version axis for manifests and
/// cache keys.
///
/// # Arguments
///
/// * `value` - Serializable value to canonicalize and hash, including any
///   extension metadata present in its JSON representation.
///
/// # Errors
///
/// Returns the same serialization and non-finite-number errors as
/// [`to_canonical_bytes`].
pub fn content_hash<T: Serialize>(value: &T) -> crate::Result<String> {
    let mut hasher = Sha256::new();
    hasher.update(HASH_DOMAIN);
    hasher.update(CANONICAL_VERSION.as_bytes());
    hasher.update(b"\0");
    super::value_serializer::hash_canonical(value, &mut hasher).map_err(canonical_value_error)?;
    let digest = hasher.finalize();

    let mut encoded = String::with_capacity("sha256:".len() + digest.len() * 2);
    encoded.push_str("sha256:");
    for byte in digest {
        encoded.push(HEX_DIGITS[usize::from(byte >> 4)] as char);
        encoded.push(HEX_DIGITS[usize::from(byte & 0x0f)] as char);
    }
    Ok(encoded)
}

fn canonical_value_error(error: CanonicalValueError) -> crate::Error {
    match error {
        CanonicalValueError::NonFinite(kind) => {
            crate::Error::from(InputError::NonFiniteValue { kind })
        }
        CanonicalValueError::Custom(message) => {
            crate::Error::Internal(format!("canonical JSON serialization failed: {message}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_nested_object_keys_and_preserves_array_order() {
        let value = serde_json::json!({"z": [{"z": 3, "a": 2}, 1], "a": 0});
        assert_eq!(
            to_canonical_bytes(&value).expect("encodes"),
            br#"{"a":0,"z":[{"a":2,"z":3},1]}"#
        );
    }

    #[test]
    fn root_and_nested_empty_objects_and_first_field_objects() {
        let empty = serde_json::json!({});
        assert_eq!(to_canonical_bytes(&empty).unwrap(), b"{}");
        let expected_empty_hash = {
            let mut h = Sha256::new();
            h.update(HASH_DOMAIN);
            h.update(CANONICAL_VERSION.as_bytes());
            h.update(b"\0{}");
            let d = h.finalize();
            let mut s = String::from("sha256:");
            for b in d {
                s.push(HEX_DIGITS[usize::from(b >> 4)] as char);
                s.push(HEX_DIGITS[usize::from(b & 0x0f)] as char);
            }
            s
        };
        assert_eq!(content_hash(&empty).unwrap(), expected_empty_hash);

        let nested_empty = serde_json::json!({"b": [], "a": {}});
        assert_eq!(
            to_canonical_bytes(&nested_empty).unwrap(),
            br#"{"a":{},"b":[]}"#
        );

        // Object in first field (starts at buf_mark == 0 while not root!)
        #[derive(Serialize)]
        struct Outer {
            z: Inner,
            a: i32,
        }
        #[derive(Serialize)]
        struct Inner {
            b: i32,
            a: i32,
        }
        let outer = Outer {
            z: Inner { b: 1, a: 2 },
            a: 0,
        };
        let bytes = to_canonical_bytes(&outer).unwrap();
        assert_eq!(bytes, br#"{"a":0,"z":{"a":2,"b":1}}"#);
        let h_struct = content_hash(&outer).unwrap();
        let h_val = content_hash(&serde_json::json!({"a": 0, "z": {"a": 2, "b": 1}})).unwrap();
        assert_eq!(h_struct, h_val);
    }

    #[test]
    fn unescaped_key_sort_duplicate_last_wins_variants_and_raw_value() {
        // '"' (0x22) < 'Z' (0x5A) unescaped, whereas escaped '\"' ('\' = 0x5C) > 'Z'.
        let mut map = serde_json::Map::new();
        map.insert("Z".to_string(), serde_json::json!(1));
        map.insert("\"".to_string(), serde_json::json!(2));
        let val = serde_json::Value::Object(map);
        assert_eq!(to_canonical_bytes(&val).unwrap(), br#"{"\"":2,"Z":1}"#);

        // Duplicate map keys use last-wins semantics.
        struct DupMap;
        impl Serialize for DupMap {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                use serde::ser::SerializeMap;
                let mut m = serializer.serialize_map(Some(3))?;
                m.serialize_entry("a", &1)?;
                m.serialize_entry("b", &2)?;
                m.serialize_entry("a", &3)?;
                m.end()
            }
        }
        assert_eq!(to_canonical_bytes(&DupMap).unwrap(), br#"{"a":3,"b":2}"#);
        assert_eq!(
            content_hash(&DupMap).unwrap(),
            content_hash(&serde_json::json!({"a": 3, "b": 2})).unwrap()
        );

        // f32 widening matches f64::from(0.1_f32).
        #[derive(Serialize)]
        struct F32Wrap {
            x: f32,
        }
        let expected_f32 = format!(r#"{{"x":{}}}"#, f64::from(0.1_f32));
        assert_eq!(
            to_canonical_bytes(&F32Wrap { x: 0.1_f32 }).unwrap(),
            expected_f32.as_bytes()
        );

        // Enum variants: Newtype, Tuple, Struct.
        #[derive(Serialize)]
        enum Kind {
            Newtype(i32),
            Tuple(i32, i32),
            Struct { z: i32, a: i32 },
        }
        assert_eq!(
            to_canonical_bytes(&Kind::Newtype(7)).unwrap(),
            br#"{"Newtype":7}"#
        );
        assert_eq!(
            to_canonical_bytes(&Kind::Tuple(1, 2)).unwrap(),
            br#"{"Tuple":[1,2]}"#
        );
        assert_eq!(
            to_canonical_bytes(&Kind::Struct { z: 9, a: 1 }).unwrap(),
            br#"{"Struct":{"a":1,"z":9}}"#
        );
        assert_eq!(
            content_hash(&Kind::Struct { z: 9, a: 1 }).unwrap(),
            content_hash(&serde_json::json!({"Struct": {"a": 1, "z": 9}})).unwrap()
        );

        // RawValue at root and nested.
        let raw_root =
            serde_json::value::RawValue::from_string(r#"{"b":[3,2,1],"a":"value"}"#.to_string())
                .unwrap();
        assert_eq!(
            content_hash(&raw_root).unwrap(),
            "sha256:74915f5f41757ee0504d9b559beabd604bc9a4f92c87a0cbc2119db46fed727d"
        );
        #[derive(Serialize)]
        struct WithRaw<'a> {
            z: &'a serde_json::value::RawValue,
            a: i32,
        }
        let with_raw = WithRaw {
            z: raw_root.as_ref(),
            a: 5,
        };
        assert_eq!(
            to_canonical_bytes(&with_raw).unwrap(),
            br#"{"a":5,"z":{"a":"value","b":[3,2,1]}}"#
        );

        // i128 / u128 boundary checks.
        assert_eq!(
            to_canonical_bytes(&u128::from(u64::MAX)).unwrap(),
            u64::MAX.to_string().as_bytes()
        );
        assert!(to_canonical_bytes(&(u128::from(u64::MAX) + 1)).is_err());
        assert!(to_canonical_bytes(&(i128::from(i64::MIN) - 1)).is_err());
    }
}
