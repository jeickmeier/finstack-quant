//! WASM bindings for factor-Brinson attribution.

use crate::utils::input::js_f64_seq;

use crate::utils::input::from_js_json;
use crate::utils::{to_js_err, to_js_value};
use wasm_bindgen::prelude::*;

/// Compute Jeet-Partani (2023) factor-Brinson unified attribution.
///
/// Binds Rust `factor_brinson_attribution`: generalizes classical
/// Brinson-Fachler allocation/selection to continuous factor exposures by
/// replacing the sector partition with a factor-exposure matrix and a
/// caller-supplied benchmark factor-return vector. Returns a structured
/// `FactorBrinsonResult` object with `allocation`, `selection`, and their
/// per-factor / per-asset breakdowns.
/// @param input - Canonical JSON `FactorBrinsonInput` with `asset_ids`, `asset_returns`, `exposures` (row-major n_assets x n_factors), `factor_names`, `portfolio_weights` and `benchmark_weights`; each weight vector holds exact decimal strings summing to `"1"`.
/// @param factorReturns - Caller-supplied benchmark factor returns `f_b` as a `number[]` or `Float64Array`, length `input.factor_names`; the `Float64Array` returned by `analytics.constrainedLeastSquares` can be passed directly.
///
/// # Errors
///
/// Throws a `FinstackError` (kind `validation`) if `input` is malformed, the
/// asset or factor sets are empty, `asset_ids` or `factor_names` contain blank
/// or duplicate labels, dimensions disagree or `n_assets * n_factors`
/// overflows, any return or exposure is non-finite, either decimal weight
/// vector does not sum exactly to `"1"`, or benchmark factor completeness is
/// outside tolerance; a
/// `FinstackError` (kind `computation`) if finite inputs overflow intermediate
/// or output quantities or benchmark/active-return closure exceeds tolerance;
/// or a JavaScript exception if the result cannot be converted to a JavaScript
/// value.
/// @returns Returns a plain structured JavaScript object; `JSON.stringify` it for a JSON string (integer-like map keys enumerate in numeric order, so it is not byte-identical to the Rust wire JSON).
#[wasm_bindgen(js_name = factorBrinsonAttribution, unchecked_return_type = "FactorBrinsonResult")]
pub fn factor_brinson_attribution(
    #[wasm_bindgen(unchecked_param_type = "generated.portfolio.FactorBrinsonInput | string")]
    input: JsValue,
    #[wasm_bindgen(js_name = "factorReturns", unchecked_param_type = "NumericArray")]
    factor_returns: JsValue,
) -> Result<JsValue, JsValue> {
    let factor_returns = js_f64_seq(&factor_returns, "factorReturns")?;
    let input: finstack_quant_portfolio::factor_brinson::FactorBrinsonInput =
        from_js_json(&input, "input")?;
    let result = finstack_quant_portfolio::factor_brinson::factor_brinson_attribution(
        &input,
        &factor_returns,
    )
    .map_err(to_js_err)?;
    to_js_value(&result)
}
