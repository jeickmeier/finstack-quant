//! Fitted values can differ by a few ULPs across native and WASM targets.
//! Deserialize the fixed example as its owner type before publishing it.
pub(super) fn example<T: serde::de::DeserializeOwned + serde::Serialize>(
    text: &str,
) -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    let value: T = serde_json::from_str(text).map_err(|e| {
        finstack_quant_core::Error::Internal(format!("{} example: {e}", std::any::type_name::<T>()))
    })?;
    finstack_quant_core::schema::example(&value)
}
