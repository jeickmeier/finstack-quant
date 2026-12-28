//! WASM bindings for crate-root factor covariance and configuration helpers.
//!
//! Exposed on `models.factor`. Both `FactorCovarianceMatrix` and
//! `FactorModelConfig` cross the boundary as plain objects, so their Rust
//! methods are free functions here.

use crate::utils::input::{
    from_js_json, js_square_matrix, js_string, js_string_seq, opt_from_js_json,
};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_factor::{FactorCovarianceMatrix, FactorId, FactorModelConfig};
use wasm_bindgen::prelude::*;

/// Build a checked covariance matrix and infer its dimension from the factor IDs.
/// @param factorIds - Unique factor identifiers in row and column order.
/// @param data - Covariance over a common horizon in canonical bump units as nested square rows or flat row-major entries in factor order. Credit calibration uses one year and a forecast covers the requested year fraction.
/// @returns The canonical matrix with factor_ids, inferred dimension n and flat row-major data.
/// @throws TypeError for malformed arrays and FinstackError for invalid dimensions, duplicate IDs, nonfinite entries, asymmetry or failure of positive semidefiniteness.
#[wasm_bindgen(js_name = factorCovarianceMatrix, unchecked_return_type = "FactorCovarianceMatrix")]
pub fn factor_covariance_matrix(
    #[wasm_bindgen(js_name = "factorIds", unchecked_param_type = "string[]")] factor_ids: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericArray[]")] data: JsValue,
) -> Result<JsValue, JsValue> {
    let ids = js_string_seq(&factor_ids, "factorIds")?;
    let data = js_square_matrix(&data, ids.len(), "data")?;
    let ids = ids.into_iter().map(FactorId::new).collect();
    let matrix = FactorCovarianceMatrix::new(ids, data).map_err(to_js_err)?;
    to_js_value(&matrix)
}

/// Assemble and validate a factor-model configuration from its parts.
/// @param factors - `FactorDefinition` objects in covariance order.
/// @param covariance - `FactorCovarianceMatrix` whose factor ids equal the factors' ids in order.
/// @param matching - Matcher in its wire form, e.g. `{ mapping_table: [{ factor_id, attribute_filter: {}, dependency_filter: {} }] }`.
/// @param riskMeasure - Reported risk measure (`"variance"`, `"volatility"`, VaR or ES object); omitted uses variance.
/// @param bumpConfig - Per-asset-class bump sizes; omitted bumps one unit of each factor.
/// @param unmatchedPolicy - `"strict"` or `"warn"` for a dependency no factor matches; omitted is `"strict"`.
/// @returns The validated `FactorModelConfig` as a plain object.
/// @throws FinstackError (kind `validation`) when an input does not decode or the configuration is inconsistent.
///
/// # Arguments
///
/// * `factors` - Factor definitions in covariance order.
/// * `covariance` - Factor covariance matrix.
/// * `matching` - Matcher configuration.
/// * `risk_measure` - Optional risk measure (variance when omitted).
/// * `bump_config` - Optional bump sizes.
/// * `unmatched_policy` - Optional unmatched-dependency policy.
///
/// # Errors
///
/// Throws when an input does not decode or the assembled configuration fails validation.
#[wasm_bindgen(js_name = factorModelConfig, unchecked_return_type = "FactorModelConfig")]
pub fn factor_model_config(
    #[wasm_bindgen(unchecked_param_type = "FactorDefinition[]")] factors: JsValue,
    #[wasm_bindgen(unchecked_param_type = "FactorCovarianceMatrix")] covariance: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.factor.MatchingConfig")] matching: JsValue,
    #[wasm_bindgen(
        js_name = "riskMeasure",
        unchecked_optional_param_type = "generated.factor.RiskMeasure | null"
    )]
    risk_measure: Option<JsValue>,
    #[wasm_bindgen(
        js_name = "bumpConfig",
        unchecked_optional_param_type = "BumpSizeConfig | null"
    )]
    bump_config: Option<JsValue>,
    #[wasm_bindgen(
        js_name = "unmatchedPolicy",
        unchecked_optional_param_type = "generated.factor.UnmatchedPolicy | null"
    )]
    unmatched_policy: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let config = FactorModelConfig::new(
        from_js_json(&factors, "factors")?,
        from_js_json(&covariance, "covariance")?,
        from_js_json(&matching, "matching")?,
        opt_from_js_json(risk_measure.as_ref(), "riskMeasure")?.unwrap_or_default(),
        opt_from_js_json(bump_config.as_ref(), "bumpConfig")?,
        opt_from_js_json(unmatched_policy.as_ref(), "unmatchedPolicy")?,
    )
    .map_err(to_js_err)?;
    to_js_value(&config)
}

/// Variance of one factor in a factor covariance matrix.
/// @param matrix - `FactorCovarianceMatrix` object or JSON (`factor_ids`, dimension `n`, row-major `data`).
/// @param factorId - Factor whose diagonal variance is requested, exactly as listed in `factor_ids`.
/// @returns The factor's variance.
///
/// # Errors
///
/// Throws a `validation` error if `matrix` is malformed or not a valid
/// covariance matrix, or a `not_found` error if it does not hold `factorId`.
#[wasm_bindgen(js_name = factorVariance)]
pub fn factor_variance(
    #[wasm_bindgen(unchecked_param_type = "FactorCovarianceMatrix | string")] matrix: JsValue,
    #[wasm_bindgen(js_name = "factorId", unchecked_param_type = "string")] factor_id: JsValue,
) -> Result<f64, JsValue> {
    let matrix: FactorCovarianceMatrix = from_js_json(&matrix, "matrix")?;
    matrix
        .variance(&FactorId::new(js_string(&factor_id, "factorId")?))
        .map_err(to_js_err)
}

/// Covariance between two factors in a factor covariance matrix.
/// @param matrix - `FactorCovarianceMatrix` object or JSON (`factor_ids`, dimension `n`, row-major `data`).
/// @param lhs - First factor identifier, exactly as listed in `factor_ids`.
/// @param rhs - Second factor identifier, exactly as listed in `factor_ids`.
/// @returns The covariance of the two factors.
///
/// # Errors
///
/// Throws a `validation` error if `matrix` is malformed or not a valid
/// covariance matrix, or a `not_found` error if it does not hold `lhs` or `rhs`.
#[wasm_bindgen(js_name = factorCovariance)]
pub fn factor_covariance(
    #[wasm_bindgen(unchecked_param_type = "FactorCovarianceMatrix | string")] matrix: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] lhs: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] rhs: JsValue,
) -> Result<f64, JsValue> {
    let matrix: FactorCovarianceMatrix = from_js_json(&matrix, "matrix")?;
    matrix
        .covariance(
            &FactorId::new(js_string(&lhs, "lhs")?),
            &FactorId::new(js_string(&rhs, "rhs")?),
        )
        .map_err(to_js_err)
}

/// Correlation between two factors in a factor covariance matrix.
/// @param matrix - `FactorCovarianceMatrix` object or JSON (`factor_ids`, dimension `n`, row-major `data`).
/// @param lhs - First factor identifier, exactly as listed in `factor_ids`.
/// @param rhs - Second factor identifier, exactly as listed in `factor_ids`.
/// @returns The correlation of the two factors, from -1 through 1; 0 when either has zero variance.
///
/// # Errors
///
/// Throws a `validation` error if `matrix` is malformed or not a valid
/// covariance matrix, or a `not_found` error if it does not hold `lhs` or `rhs`.
#[wasm_bindgen(js_name = factorCorrelation)]
pub fn factor_correlation(
    #[wasm_bindgen(unchecked_param_type = "FactorCovarianceMatrix | string")] matrix: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] lhs: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] rhs: JsValue,
) -> Result<f64, JsValue> {
    let matrix: FactorCovarianceMatrix = from_js_json(&matrix, "matrix")?;
    matrix
        .correlation(
            &FactorId::new(js_string(&lhs, "lhs")?),
            &FactorId::new(js_string(&rhs, "rhs")?),
        )
        .map_err(to_js_err)
}

/// Factor covariance matrix as one row per factor (the twin of Python `to_numpy`).
/// @param matrix - `FactorCovarianceMatrix` object or JSON (`factor_ids`, dimension `n`, row-major `data`).
/// @returns An array of `number[]` rows, `nFactors` by `nFactors`, in `factor_ids` order.
///
/// # Errors
///
/// Throws a `validation` error if `matrix` is malformed or not a valid
/// covariance matrix.
#[wasm_bindgen(js_name = factorCovarianceRows, unchecked_return_type = "number[][]")]
pub fn factor_covariance_rows(
    #[wasm_bindgen(unchecked_param_type = "FactorCovarianceMatrix | string")] matrix: JsValue,
) -> Result<JsValue, JsValue> {
    let matrix: FactorCovarianceMatrix = from_js_json(&matrix, "matrix")?;
    to_js_value(&matrix.to_rows())
}

/// Validate a factor-model configuration: factor ordering, matching rules and the risk measure.
/// @param config - `FactorModelConfig` object or JSON, as returned by the credit factor model `config` getter or `factorModelAt`.
///
/// # Errors
///
/// Throws a `validation` error naming the first inconsistency.
#[wasm_bindgen(js_name = validateFactorModelConfig)]
pub fn validate_factor_model_config(
    #[wasm_bindgen(unchecked_param_type = "FactorModelConfig | string")] config: JsValue,
) -> Result<(), JsValue> {
    let config: FactorModelConfig = from_js_json(&config, "config")?;
    config.validate().map_err(to_js_err)
}
