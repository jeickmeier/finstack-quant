//! WASM bindings for duration-cell x sector grid attribution.

use crate::utils::input::from_js_json;
use crate::utils::{to_js_err, to_js_value};
use wasm_bindgen::prelude::*;

/// Compute a single-period hierarchical duration-cell x sector grid attribution.
///
/// Binds Rust `grid_attribution` (Dynkin, Hyman & Vankudre 1998, Appendix A):
/// decomposes active return into a per-cell curve (positioning) effect, a
/// within-cell sector allocation effect, and a security-selection residual
/// per (cell, sector) in widened rational arithmetic.
/// @param portfolio - Canonical JSON array of `GridPosition` objects (`cell`, `sector`, `weight`, `total_return`) with decimal-string weights summing exactly to `"1"`.
/// @param benchmark - Canonical JSON array of `GridPosition` objects for the benchmark side; same exact weight-sum requirement.
/// @param config - `AttributionPeriodConfig` (`start`, `end`, `currency`, `basis`) as a JS object or JSON string.
///
/// # Errors
///
/// Throws a JavaScript exception if any input is malformed, dates or basis are
/// invalid, a return is non-finite, weights do not sum to exact `"1"`, a
/// bucket nets to zero or near zero relative to gross weight, or outputs fail bounds.
/// @returns Returns a plain structured JavaScript object (`GridAttributionResult`).
#[wasm_bindgen(js_name = gridAttribution, unchecked_return_type = "GridAttributionResult")]
pub fn grid_attribution(
    #[wasm_bindgen(unchecked_param_type = "generated.portfolio.GridPosition[] | string")]
    portfolio: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.portfolio.GridPosition[] | string")]
    benchmark: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.portfolio.AttributionPeriodConfig | string")]
    config: JsValue,
) -> Result<JsValue, JsValue> {
    let portfolio: Vec<finstack_quant_portfolio::grid_attribution::GridPosition> =
        from_js_json(&portfolio, "portfolio")?;
    let benchmark: Vec<finstack_quant_portfolio::grid_attribution::GridPosition> =
        from_js_json(&benchmark, "benchmark")?;
    let config: finstack_quant_portfolio::attribution::AttributionPeriodConfig =
        from_js_json(&config, "config")?;
    let result = finstack_quant_portfolio::grid_attribution::grid_attribution(
        &portfolio, &benchmark, &config,
    )
    .map_err(to_js_err)?;
    to_js_value(&result)
}

/// Carino-link multi-period hierarchical grid attribution results.
///
/// Binds Rust `grid_carino_link` (Carino 1999): applies Carino smoothing to
/// a chronological sequence of single-period `gridAttribution` results so
/// the three top-level effects (`linked_curve`, `linked_sector`,
/// `linked_selection`) sum exactly to the geometrically compounded active
/// return. Only the three top-level effects are linked; per-cell /
/// per-(cell, sector) multi-period linking is out of scope. Returns a structured
/// `GridCarinoLinkedResult` object.
/// @param periods - Canonical JSON array of `GridAttributionResult` objects, in chronological order; `JSON.stringify` the structured results returned by `gridAttribution`.
///
/// # Errors
///
/// Throws a JavaScript exception if `periods` is malformed, the sequence is
/// empty, a consumed value is non-finite or inconsistent, a return is at most
/// `-1`, or the linked result cannot be converted to a JavaScript value.
/// @returns Returns a plain structured JavaScript object; `JSON.stringify` it for a JSON string (integer-like map keys enumerate in numeric order, so it is not byte-identical to the Rust wire JSON).
#[wasm_bindgen(js_name = gridCarinoLink, unchecked_return_type = "GridCarinoLinkedResult")]
pub fn grid_carino_link(
    #[wasm_bindgen(unchecked_param_type = "GridAttributionResult[] | string")] periods: JsValue,
) -> Result<JsValue, JsValue> {
    let periods: Vec<finstack_quant_portfolio::grid_attribution::GridAttributionResult> =
        from_js_json(&periods, "periods")?;
    let result = finstack_quant_portfolio::grid_attribution::grid_carino_link(&periods)
        .map_err(to_js_err)?;
    to_js_value(&result)
}
