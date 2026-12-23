//! Analytics semantics for restored generic table envelopes.

use crate::utils::input::js_table;
use crate::utils::to_js_err;
use wasm_bindgen::prelude::*;

/// Validate that a table satisfies the canonical fixed analytics summary contract.
///
/// Structural table validity does not establish the summary's financial metadata.
/// This checks identities, units, required policy inputs, field-specific result
/// availability and sample provenance; it does not recalculate the underlying data.
/// @param table - Native TableEnvelope object preserving numeric NaN/infinity, or canonical JSON text using the established nan/inf/-inf numeric-result sentinels. Inappropriate nulls and inconsistent metadata are rejected. An unknown field is rejected in JSON text and ignored on a native object.
/// @throws A `FinstackError` of kind `validation` when `table` does not have the shape of a table, or has an invalid analytics summary shape, column order, required input, sample provenance or result domain. A `TypeError` (kind `invalid_type`) when `table` is neither an object nor a string.
/// @example
/// ```typescript
/// import init, { analytics } from "finstack-quant-wasm";
/// await init();
/// const p = new analytics.Performance({ dates: ["2025-01-01", "2025-01-02"], series: [[0]], kind: "returns", ticker_names: ["A"], benchmark_ticker: "A", frequency: "daily" });
/// analytics.validateSummary(p.summary(0, 0, 0, 0.95));
/// p.free();
/// ```
#[wasm_bindgen(js_name = validateSummary)]
pub fn validate_summary(
    #[wasm_bindgen(unchecked_param_type = "TableEnvelope | string")] table: JsValue,
) -> Result<(), JsValue> {
    finstack_quant_analytics::validate_summary(&js_table(table, "table")?).map_err(to_js_err)
}
