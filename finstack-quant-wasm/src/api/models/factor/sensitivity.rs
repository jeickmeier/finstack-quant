//! WASM bindings for `finstack_quant_factor::SensitivityMatrix`.
//!
//! Mirrors Python `finstack_quant.models.factor.SensitivityMatrix` and Rust
//! `finstack_quant_factor::SensitivityMatrix`.

use crate::utils::input::{from_js_json, js_uint};
use crate::utils::to_js_err;
use finstack_quant_factor::{SensitivityMatrix, SensitivityMatrixJson};
use wasm_bindgen::prelude::*;

/// Rebuild the dense matrix from its wire object, validating its dimensions.
fn sensitivity_matrix(matrix: &JsValue) -> Result<SensitivityMatrix, JsValue> {
    let wire: SensitivityMatrixJson = from_js_json(matrix, "matrix")?;
    SensitivityMatrix::try_from(wire).map_err(to_js_err)
}

/// Read one position-by-factor sensitivity.
///
/// Twin of Python `SensitivityMatrix.delta` (Rust `SensitivityMatrix::delta`).
///
/// # Arguments
///
/// * `matrix` - Sensitivity-matrix object or JSON `{ base_currency, position_ids, factor_ids, sensitivity_units, data }` from `computeFactorSensitivities`.
/// * `position_idx` - Zero-based row index into `position_ids`.
/// * `factor_idx` - Zero-based column index into `factor_ids`.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `matrix` is not a JSON string
/// or plain object or an index is not a non-negative integer, and a
/// `FinstackError` (kind `validation`) if `matrix` does not match the schema,
/// its rows do not match its axes, an ID is blank or repeated, or an index is out of bounds.
/// @param matrix - Sensitivity-matrix object or JSON `{ base_currency, position_ids, factor_ids, sensitivity_units, data }` from `computeFactorSensitivities`.
/// @param positionIdx - Zero-based row index into `position_ids`.
/// @param factorIdx - Zero-based column index into `factor_ids`.
/// @returns The sensitivity in base-currency PV change per factor bump.
/// @throws `TypeError` (kind `invalid_type`) if `matrix` is not a JSON string or plain object or an index is not a non-negative integer, and `FinstackError` (kind `validation`) if `matrix` does not match the schema, its rows do not match its axes, an ID is blank or repeated, or an index is out of bounds.
#[wasm_bindgen(js_name = sensitivityMatrixDelta)]
pub fn sensitivity_matrix_delta(
    #[wasm_bindgen(unchecked_param_type = "SensitivityMatrixJson | string")] matrix: JsValue,
    #[wasm_bindgen(js_name = "positionIdx", unchecked_param_type = "number")] position_idx: JsValue,
    #[wasm_bindgen(js_name = "factorIdx", unchecked_param_type = "number")] factor_idx: JsValue,
) -> Result<f64, JsValue> {
    let position_idx: usize = js_uint(&position_idx, "positionIdx")?;
    let factor_idx: usize = js_uint(&factor_idx, "factorIdx")?;
    sensitivity_matrix(&matrix)?
        .delta(position_idx, factor_idx)
        .map_err(to_js_err)
}

/// Sensitivities of one position to every factor.
///
/// Twin of Python `SensitivityMatrix.position_deltas` (Rust
/// `SensitivityMatrix::position_deltas`).
///
/// # Arguments
///
/// * `matrix` - Sensitivity-matrix object or JSON from `computeFactorSensitivities`.
/// * `position_idx` - Zero-based row index into `position_ids`.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `matrix` is not a JSON string
/// or plain object or `positionIdx` is not a non-negative integer, and a
/// `FinstackError` (kind `validation`) if `matrix` does not match the schema,
/// its rows do not match its axes, an ID is blank or repeated, or `positionIdx` is out of bounds.
/// @param matrix - Sensitivity-matrix object or JSON from `computeFactorSensitivities`.
/// @param positionIdx - Zero-based row index into `position_ids`.
/// @returns One value per factor, in `factor_ids` order.
/// @throws `TypeError` (kind `invalid_type`) if `matrix` is not a JSON string or plain object or `positionIdx` is not a non-negative integer, and `FinstackError` (kind `validation`) if `matrix` does not match the schema, its rows do not match its axes, an ID is blank or repeated, or `positionIdx` is out of bounds.
#[wasm_bindgen(js_name = sensitivityMatrixPositionDeltas)]
pub fn sensitivity_matrix_position_deltas(
    #[wasm_bindgen(unchecked_param_type = "SensitivityMatrixJson | string")] matrix: JsValue,
    #[wasm_bindgen(js_name = "positionIdx", unchecked_param_type = "number")] position_idx: JsValue,
) -> Result<Vec<f64>, JsValue> {
    let position_idx: usize = js_uint(&position_idx, "positionIdx")?;
    sensitivity_matrix(&matrix)?
        .position_deltas(position_idx)
        .map(<[f64]>::to_vec)
        .map_err(to_js_err)
}

/// Sensitivities of every position to one factor.
///
/// Twin of Python `SensitivityMatrix.factor_deltas` (Rust
/// `SensitivityMatrix::factor_deltas`).
///
/// # Arguments
///
/// * `matrix` - Sensitivity-matrix object or JSON from `computeFactorSensitivities`.
/// * `factor_idx` - Zero-based column index into `factor_ids`.
///
/// # Errors
///
/// Throws a `TypeError` (kind `invalid_type`) if `matrix` is not a JSON string
/// or plain object or `factorIdx` is not a non-negative integer, and a
/// `FinstackError` (kind `validation`) if `matrix` does not match the schema,
/// its rows do not match its axes, an ID is blank or repeated, or `factorIdx` is out of bounds.
/// @param matrix - Sensitivity-matrix object or JSON from `computeFactorSensitivities`.
/// @param factorIdx - Zero-based column index into `factor_ids`.
/// @returns One value per position, in `position_ids` order.
/// @throws `TypeError` (kind `invalid_type`) if `matrix` is not a JSON string or plain object or `factorIdx` is not a non-negative integer, and `FinstackError` (kind `validation`) if `matrix` does not match the schema, its rows do not match its axes, an ID is blank or repeated, or `factorIdx` is out of bounds.
#[wasm_bindgen(js_name = sensitivityMatrixFactorDeltas)]
pub fn sensitivity_matrix_factor_deltas(
    #[wasm_bindgen(unchecked_param_type = "SensitivityMatrixJson | string")] matrix: JsValue,
    #[wasm_bindgen(js_name = "factorIdx", unchecked_param_type = "number")] factor_idx: JsValue,
) -> Result<Vec<f64>, JsValue> {
    let factor_idx: usize = js_uint(&factor_idx, "factorIdx")?;
    sensitivity_matrix(&matrix)?
        .factor_deltas(factor_idx)
        .map_err(to_js_err)
}
