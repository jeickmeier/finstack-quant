//! Preserve the original tokens of directly deserialized scenario documents.

use finstack_quant_core::contract::{ContractError, LoadLimits, check_json_collections};
use serde::{Deserialize, de::Error as _};
use serde_json::value::RawValue;

/// Check all nested keys, integer tokens, depth and collection bounds before
/// a typed map can silently replace an earlier value. Decode the original
/// text afterwards so insertion order is retained. A serde_json::Value
/// supplied by the caller can only be checked as received.
pub(crate) fn checked_document<'de, D: serde::Deserializer<'de>, const N: usize>(
    deserializer: D,
    collections: [(&str, &'static str); N],
) -> Result<Box<RawValue>, D::Error> {
    let raw = Box::<RawValue>::deserialize(deserializer)?;
    let limits = LoadLimits::default();
    let bounds = collections.map(|(path, label)| (path, label, limits.max_artifacts));
    check_json_collections(raw.get().as_bytes(), &limits, &bounds).map_err(|error| {
        // The contract parser supplies an RFC 6901 pointer for duplicate
        // keys. Include both the key label and its exact nested location.
        if let ContractError::Report(report) = &error
            && let [finding] = report.get_diagnostics()
            && let Some(pointer) = &finding.pointer
            && let Some((_, token)) = pointer.rsplit_once('/')
        {
            let key = token.replace("~1", "/").replace("~0", "~");
            return D::Error::custom(format!("duplicate key '{key}' at {pointer}: {error}"));
        }
        D::Error::custom(error)
    })?;
    Ok(raw)
}
