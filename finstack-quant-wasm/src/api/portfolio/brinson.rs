//! WASM bindings for Brinson-Fachler attribution and Carino linking.

use crate::utils::input::from_js_json;
use crate::utils::{to_js_err, to_js_value};
use wasm_bindgen::prelude::*;

/// Compute a single-period Brinson-Fachler attribution from sector JSON.
///
/// Accepts an array of `SectorPeriod` objects and an `AttributionPeriodConfig`
/// reporting window/basis, and returns a structured `BrinsonPeriodResult`.
/// @param sectors - Array (or JSON text) of `SectorPeriod` objects with decimal-string weights summing exactly to `"1"` on each side.
/// @param config - `AttributionPeriodConfig` (`start`, `end`, `currency`, `basis`) as a JS object or JSON string.
///
/// # Errors
///
/// Throws a JavaScript exception if `sectors` or `config` is malformed, dates or
/// basis are invalid, weights do not sum to exact `"1"`, active-side returns
/// disagree with zero/nonzero weights, or the result cannot be serialized.
/// @returns Returns a plain structured JavaScript object (`BrinsonPeriodResult`).
#[wasm_bindgen(js_name = brinsonFachler, unchecked_return_type = "BrinsonPeriodResult")]
pub fn brinson_fachler(
    #[wasm_bindgen(unchecked_param_type = "generated.portfolio.SectorPeriod[] | string")]
    sectors: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.portfolio.AttributionPeriodConfig | string")]
    config: JsValue,
) -> Result<JsValue, JsValue> {
    let sectors: Vec<finstack_quant_portfolio::brinson::SectorPeriod> =
        from_js_json(&sectors, "sectors")?;
    let config: finstack_quant_portfolio::attribution::AttributionPeriodConfig =
        from_js_json(&config, "config")?;
    let result =
        finstack_quant_portfolio::brinson::brinson_fachler(&sectors, &config).map_err(to_js_err)?;
    to_js_value(&result)
}

/// Carino-link already-computed single-period Brinson-Fachler results.
///
/// Binds Rust `carino_link`: accepts a chronological JSON array of
/// `BrinsonPeriodResult` objects (for example `brinsonFachler` outputs) and
/// returns a structured `CarinoLinkedAttribution` object whose linked effects
/// reconstruct the geometrically compounded active return. To link raw sector
/// inputs, attribute each period with `brinsonFachler` first.
/// @param periods - Chronological JSON array of `BrinsonPeriodResult` objects with identical sector ordering in every period.
///
/// # Errors
///
/// Throws a JavaScript exception if `periods` is malformed, the sequence is
/// empty or changes sector ordering, or a period return is non-finite or at
/// most `-1`.
/// @returns Returns a plain structured JavaScript object; `JSON.stringify` it for a JSON string (integer-like map keys enumerate in numeric order, so it is not byte-identical to the Rust wire JSON).
#[wasm_bindgen(js_name = carinoLink, unchecked_return_type = "CarinoLinkedAttribution")]
pub fn carino_link(
    #[wasm_bindgen(unchecked_param_type = "BrinsonPeriodResult[] | string")] periods: JsValue,
) -> Result<JsValue, JsValue> {
    let periods: Vec<finstack_quant_portfolio::brinson::BrinsonPeriodResult> =
        from_js_json(&periods, "periods")?;
    let result = finstack_quant_portfolio::brinson::carino_link(&periods).map_err(to_js_err)?;
    to_js_value(&result)
}

/// Attribute each period with Brinson-Fachler and Carino-link the results.
///
/// Binds Rust `brinson_linked`: returns a structured `CarinoLinkedAttribution`
/// object with every period's decomposition (`periods`), compounded portfolio,
/// benchmark and active returns, and linked effects.
/// @param periods - Chronological, contiguous array of `BrinsonAttributionSource` objects (`{ config, sectors }`, or JSON text) with matching currency, basis, and ordered sector labels.
///
/// # Errors
///
/// Throws a JavaScript exception if `periods` is malformed or empty, dates have
/// gaps/overlaps, currency or basis differs, sector weights fail exact `1`
/// sums, sector ordering changes, or any period return is at or below `-1`.
/// @returns Returns a plain structured JavaScript object (`CarinoLinkedAttribution`).
#[wasm_bindgen(js_name = brinsonLinked, unchecked_return_type = "CarinoLinkedAttribution")]
pub fn brinson_linked(
    #[wasm_bindgen(
        unchecked_param_type = "generated.portfolio.BrinsonAttributionSource[] | string"
    )]
    periods: JsValue,
) -> Result<JsValue, JsValue> {
    let periods: Vec<finstack_quant_portfolio::brinson::BrinsonAttributionSource> =
        from_js_json(&periods, "periods")?;
    let result = finstack_quant_portfolio::brinson::brinson_linked(&periods).map_err(to_js_err)?;
    to_js_value(&result)
}
