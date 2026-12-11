//! Random-seed wire form: `seed`, `optional_seed` and `SeedWire`.

use serde::{Deserialize, Deserializer, Serializer};

/// Schema of a random seed on the wire: the canonical decimal string of an
/// unsigned 64-bit integer.
///
/// A seed spans the full `u64` range, and an integer above 2^53 does not
/// survive a JSON number in every host: JavaScript rounds it, and a rounded
/// seed replays a different simulation. A string carries all 64 bits
/// everywhere. Pair it with the [`seed`] or [`optional_seed`] adapter:
///
/// ```rust
/// use serde::{Deserialize, Serialize};
///
/// #[derive(Serialize, Deserialize, schemars::JsonSchema)]
/// struct Run {
///     #[serde(with = "finstack_quant_core::wire::seed")]
///     #[schemars(with = "finstack_quant_core::wire::SeedWire")]
///     seed: u64,
/// }
///
/// let json = serde_json::to_string(&Run { seed: u64::MAX })?;
/// assert_eq!(json, r#"{"seed":"18446744073709551615"}"#);
/// assert_eq!(serde_json::from_str::<Run>(&json)?.seed, u64::MAX);
/// assert!(serde_json::from_str::<Run>(r#"{"seed":42}"#).is_err());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, schemars::JsonSchema)]
#[schemars(transparent)]
pub struct SeedWire(
    #[schemars(with = "String", regex(pattern = r"^(?:0|[1-9][0-9]{0,19})$"))] pub u64,
);

fn parse<E: serde::de::Error>(text: &str) -> Result<u64, E> {
    let canonical = !text.is_empty()
        && text.bytes().all(|byte| byte.is_ascii_digit())
        && (text == "0" || !text.starts_with('0'));
    text.parse::<u64>()
        .ok()
        .filter(|_| canonical)
        .ok_or_else(|| {
            E::custom(format!(
                "'{text}' is not a canonical decimal unsigned 64-bit integer"
            ))
        })
}

/// Serde adapter for a `u64` random seed written as a canonical decimal
/// string (`"42"`, never the number `42`).
pub mod seed {
    use super::{Deserialize, Deserializer, Serializer, parse};

    /// Serialize a seed as its decimal string.
    ///
    /// # Arguments
    ///
    /// * `seed` - Seed to encode; every `u64` value is representable.
    /// * `serializer` - Serde serializer receiving the string.
    ///
    /// # Errors
    ///
    /// Returns the serializer's own error.
    pub fn serialize<S: Serializer>(seed: &u64, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(seed)
    }

    /// Deserialize a seed from its canonical decimal string.
    ///
    /// # Arguments
    ///
    /// * `deserializer` - Serde deserializer supplying a string of ASCII
    ///   digits with no sign, leading zero, whitespace or exponent, whose
    ///   value fits `u64`.
    ///
    /// # Errors
    ///
    /// Returns a deserializer error when the value is not a string, such as
    /// a JSON number, or is not the canonical decimal text of a `u64`.
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
        let text = String::deserialize(deserializer).map_err(|_| {
            serde::de::Error::custom("a seed is a decimal string of an unsigned 64-bit integer")
        })?;
        parse(&text)
    }
}

/// Serde adapter for an optional `u64` random seed: `null` for `None`, the
/// canonical decimal string of [`seed`] otherwise.
///
/// Serde treats a missing key as an error for a field with an adapter, so a
/// field that may be omitted also takes `#[serde(default)]`.
pub mod optional_seed {
    use super::{Deserialize, Deserializer, Serializer, parse};

    /// Serialize an optional seed as `null` or its decimal string.
    ///
    /// # Arguments
    ///
    /// * `seed` - Seed to encode, or `None` for an absent seed.
    /// * `serializer` - Serde serializer receiving `null` or the string.
    ///
    /// # Errors
    ///
    /// Returns the serializer's own error.
    pub fn serialize<S: Serializer>(seed: &Option<u64>, serializer: S) -> Result<S::Ok, S::Error> {
        match seed {
            Some(seed) => serializer.collect_str(seed),
            None => serializer.serialize_none(),
        }
    }

    /// Deserialize an optional seed from `null` or its canonical decimal
    /// string.
    ///
    /// # Arguments
    ///
    /// * `deserializer` - Serde deserializer supplying `null` or a string
    ///   accepted by [`seed::deserialize`](super::seed::deserialize).
    ///
    /// # Errors
    ///
    /// Returns a deserializer error when the value is neither `null` nor the
    /// canonical decimal text of a `u64`.
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<u64>, D::Error> {
        let text = Option::<String>::deserialize(deserializer).map_err(|_| {
            serde::de::Error::custom(
                "a seed is null or a decimal string of an unsigned 64-bit integer",
            )
        })?;
        text.as_deref().map(parse).transpose()
    }
}
