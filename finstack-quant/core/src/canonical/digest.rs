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
/// The value is serialized exactly once into a checked JSON tree. Every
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
    let mut json_value = super::value_serializer::to_value(value).map_err(canonical_value_error)?;
    // A downstream crate may enable serde_json's preserve_order feature.
    json_value.sort_all_objects();
    serde_json::to_vec(&json_value)
        .map_err(|error| crate::Error::Internal(format!("canonical JSON encoding failed: {error}")))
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
    let canonical = to_canonical_bytes(value)?;
    let mut hasher = Sha256::new();
    hasher.update(HASH_DOMAIN);
    hasher.update(CANONICAL_VERSION.as_bytes());
    hasher.update(b"\0");
    hasher.update(canonical);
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
}
