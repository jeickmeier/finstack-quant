//! WASM bindings for duration-cell credit excess returns.

use crate::utils::input::{js_f64, js_string};

use crate::api::core::market_discount::JsDiscountCurve;
use crate::utils::input::from_js_json;
use crate::utils::{to_js_err, to_js_value};
use wasm_bindgen::prelude::*;

/// Build a duration-cell base-return table from a reference universe.
///
/// Binds Rust `cell_returns_from_reference` (Dynkin, Hyman & Vankudre 1998,
/// Appendix B): buckets `reference` into fixed-width duration cells and
/// averages each cell's member total returns, interpolating interior gaps
/// and flat-extrapolating leading/trailing gaps. Returns a structured
/// `DurationCellTable` object; `JSON.stringify` it to chain into
/// `excessReturns`.
/// @param reference - Canonical JSON array of `ReferenceReturn` objects (`duration`, `total_return`, both decimals with duration in years); must be non-empty.
/// @param baseLabel - Label identifying the resulting curve (e.g. `"UST"`), carried through to the output's `base_label` for policy visibility.
/// @param config - Canonical JSON `CellConfig`; `width` is its only field (cell width in years, finite and positive) and is required, with no default.
///
/// # Errors
///
/// Throws a JavaScript exception if either JSON input is malformed, the
/// reference universe is empty or contains an invalid duration or return, the
/// cell width is not finite and positive, labels collide, the grid exceeds its
/// safety bound or its upper bound overflows finite `f64` (`FinstackError`,
/// kind `validation`), a cell's compensated sum or mean return overflows
/// finite `f64` (`FinstackError`, kind `computation`), or the result cannot be
/// converted to a JavaScript value.
/// @returns Returns a plain structured JavaScript object; `JSON.stringify` it for a JSON string (integer-like map keys enumerate in numeric order, so it is not byte-identical to the Rust wire JSON).
#[wasm_bindgen(js_name = cellReturnsFromReference, unchecked_return_type = "DurationCellTable")]
pub fn cell_returns_from_reference(
    #[wasm_bindgen(unchecked_param_type = "generated.portfolio.ReferenceReturn[] | string")]
    reference: JsValue,
    #[wasm_bindgen(js_name = "baseLabel", unchecked_param_type = "string")] base_label: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.portfolio.CellConfig | string")]
    config: JsValue,
) -> Result<JsValue, JsValue> {
    let base_label: &str = &js_string(&base_label, "baseLabel")?;
    let reference: Vec<finstack_quant_portfolio::excess_return::ReferenceReturn> =
        from_js_json(&reference, "reference")?;
    let config: finstack_quant_portfolio::excess_return::CellConfig =
        from_js_json(&config, "config")?;
    let table = finstack_quant_portfolio::excess_return::cell_returns_from_reference(
        &reference, base_label, &config,
    )
    .map_err(to_js_err)?;
    to_js_value(&table)
}

/// Build a duration-cell base-return table from start/end discount curves.
///
/// Binds Rust `cell_returns_from_curves`: each cell's base return is the
/// holding-period return of a hypothetical zero-coupon position bought at
/// the cell midpoint off `start` and revalued off `end` after
/// `horizonYears` have elapsed. Every resulting cell is observed, unlike the
/// reference-universe path in `cellReturnsFromReference`. Returns a structured
/// `DurationCellTable` object; `JSON.stringify` it to chain into
/// `excessReturns`.
/// @param start - Discount curve observed at the start of the holding period.
/// @param end - Discount curve observed `horizonYears` later, at period end.
/// @param horizonYears - Length of the holding period, in years; must be finite and positive.
/// @param maxDuration - Upper bound of the duration grid, in years; must be finite and strictly greater than `horizonYears`.
/// @param baseLabel - Label identifying the base curve (e.g. `"UST"`, `"USD-SOFR"`), stamped into the result purely for policy visibility.
/// @param config - Canonical JSON `CellConfig`; `width` is its only field and is required, with no default.
///
/// # Errors
///
/// Throws a JavaScript exception if `config` is malformed; the width,
/// horizon, or maximum duration is invalid; `start` and `end` use different
/// `day_count` conventions or `end.base_date()` precedes `start.base_date()`;
/// the grid upper bound or a cell midpoint overflows finite `f64`; a cell
/// matures within the holding period; the grid is too large or has duplicate
/// labels (`FinstackError`, kind `validation`); a required discount factor is
/// not finite and positive; or the result cannot be converted to a JavaScript
/// value.
/// @returns Returns a plain structured JavaScript object; `JSON.stringify` it for a JSON string (integer-like map keys enumerate in numeric order, so it is not byte-identical to the Rust wire JSON).
#[wasm_bindgen(js_name = cellReturnsFromCurves, unchecked_return_type = "DurationCellTable")]
pub fn cell_returns_from_curves(
    start: &JsDiscountCurve,
    end: &JsDiscountCurve,
    #[wasm_bindgen(js_name = "horizonYears", unchecked_param_type = "number")]
    horizon_years: JsValue,
    #[wasm_bindgen(js_name = "maxDuration", unchecked_param_type = "number")] max_duration: JsValue,
    #[wasm_bindgen(js_name = "baseLabel", unchecked_param_type = "string")] base_label: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.portfolio.CellConfig | string")]
    config: JsValue,
) -> Result<JsValue, JsValue> {
    let horizon_years = js_f64(&horizon_years, "horizonYears")?;
    let max_duration = js_f64(&max_duration, "maxDuration")?;
    let base_label: &str = &js_string(&base_label, "baseLabel")?;
    let config: finstack_quant_portfolio::excess_return::CellConfig =
        from_js_json(&config, "config")?;
    let table = finstack_quant_portfolio::excess_return::cell_returns_from_curves(
        &start.inner,
        &end.inner,
        horizon_years,
        max_duration,
        base_label,
        &config,
    )
    .map_err(to_js_err)?;
    to_js_value(&table)
}

/// Compute duration-matched credit excess returns against a base-return table.
///
/// Binds Rust `excess_returns` (Dynkin, Hyman & Vankudre 1998, Appendix B):
/// each position's `duration` is matched to its duration cell in
/// `table` and the position's excess return is `total_return -
/// cell.base_return`, the credit-specific component of performance isolated
/// from the general level/shape move of the base curve. Returns a structured
/// `ExcessReturnResult` object with per-position and portfolio-level totals.
///
/// @param positions - Canonical JSON array of `ExcessReturnPosition` objects (`id`, `weight`, `duration`, `total_return`); `weight` is an exact decimal string and weights must sum exactly to `"1"`.
/// @param table - Canonical JSON `DurationCellTable`; `JSON.stringify` the structured table returned by `cellReturnsFromReference` or `cellReturnsFromCurves`.
///
/// # Errors
///
/// Throws a JavaScript exception if either JSON input is malformed, the cell
/// table is invalid, a position is invalid or falls in no cell, position
/// weights do not sum exactly to `"1"`, or the result cannot be converted to a
/// JavaScript value.
/// @returns Returns a plain structured JavaScript object; `JSON.stringify` it for a JSON string (integer-like map keys enumerate in numeric order, so it is not byte-identical to the Rust wire JSON).
#[wasm_bindgen(js_name = excessReturns, unchecked_return_type = "ExcessReturnResult")]
pub fn excess_returns(
    #[wasm_bindgen(unchecked_param_type = "generated.portfolio.ExcessReturnPosition[] | string")]
    positions: JsValue,
    #[wasm_bindgen(unchecked_param_type = "DurationCellTable | string")] table: JsValue,
) -> Result<JsValue, JsValue> {
    let positions: Vec<finstack_quant_portfolio::excess_return::ExcessReturnPosition> =
        from_js_json(&positions, "positions")?;
    let table: finstack_quant_portfolio::excess_return::DurationCellTable =
        from_js_json(&table, "table")?;
    let result = finstack_quant_portfolio::excess_return::excess_returns(&positions, &table)
        .map_err(to_js_err)?;
    to_js_value(&result)
}
