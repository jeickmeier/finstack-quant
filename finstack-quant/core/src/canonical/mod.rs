//! Deterministic canonical JSON bytes and versioned content hashes.
//!
//! Canonical JSON objects are sorted recursively by key in UTF-8 code-unit
//! order and encoded without insignificant whitespace. Array order is preserved:
//! positions, scenario operations, statement periods, curve knots, and other
//! arrays remain in producer-defined semantic order. Integers retain their JSON
//! integer form and finite floating-point values use `serde_json`/zmij's shortest
//! representation. Non-finite floating-point values are rejected rather than
//! silently encoded as `null`.
//!
//! The c2 profile distinguishes integer and floating tokens, preserves
//! floating signed zero, and widens f32 to f64. It rejects duplicate keys
//! after conversion, floating keys, raw JSON, private number encodings,
//! integers outside i64::MIN through u64::MAX, and container depth above 96.
//! A prebuilt JSON value cannot prove the original text contained no duplicate
//! keys or rounded integer tokens. Use [`crate::contract::parse_json_value`]
//! on untrusted JSON before it enters the canonical writer.
//!
//! Strings are otherwise untouched. Dates use their producer's ISO string
//! representation, decimals use their producer's string representation, enums
//! follow their serde attributes, and skipped `None` fields remain absent.
//! Producers own any semantic normalization required before canonicalization.
//! Unknown or extension `meta` maps participate in the digest because they are
//! part of the persisted artifact.

mod digest;
mod value_serializer;

pub use digest::{CANONICAL_VERSION, content_hash, to_canonical_bytes};
