//! WASM bindings for crate-root factor covariance and configuration helpers.
//!
//! Exposed on `models.factor`. Both `FactorCovarianceMatrix` and
//! `FactorModelConfig` cross the boundary as plain objects, so their Rust
//! methods are free functions here.

use crate::utils::input::{
    from_js_json, js_square_matrix, js_string, js_string_seq, opt_from_js_json,
};
use crate::utils::{keyed_result, to_js_err, to_js_value};
use finstack_quant_factor::{FactorCovarianceMatrix, FactorId, FactorModelConfig};
use wasm_bindgen::prelude::*;

/// Build a checked covariance matrix and infer its dimension from the factor IDs.
/// @param factorIds - Unique nonblank factor identifiers in row and column order.
/// @param data - Covariance over a common horizon in canonical bump units as nested square rows or flat row-major entries in factor order. Credit calibration uses one year and a forecast covers the requested year fraction.
/// @returns The canonical matrix with factor_ids, inferred dimension n and flat row-major data. Supply horizon and units when using this external matrix. Calibrated and forecast matrices carry `origin` with their horizon and ordered covariance units.
/// @throws TypeError for malformed arrays and FinstackError for invalid dimensions, blank or duplicate IDs, nonfinite entries, asymmetry or failure of the zero-tolerance PSD check in correlation units.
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

/// Bind a nonblank factor ID to a compatible market mapping.
/// @param id - Unique, exact identifier in covariance order.
/// @param factorType - Class determining the economic unit of the shock, including explicit units for a custom factor.
/// @param marketMapping - Market targets in the declared coordinate. Credit curve mappings move native hazard rates. Use `{credit_spread:{curve_ids}}` for CDS quote replay or `"assignment_credit"` for issuer loadings.
/// @param description - Optional display text. Omission leaves the definition undescribed.
/// @returns A validated factor definition for a model configuration.
/// @throws TypeError for malformed arguments and FinstackError for incompatible mappings or invalid targets.
#[wasm_bindgen(js_name = factorDefinition, unchecked_return_type = "FactorDefinition")]
pub fn factor_definition(
    #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    #[wasm_bindgen(
        js_name = "factorType",
        unchecked_param_type = "generated.factor.FactorType"
    )]
    factor_type: JsValue,
    #[wasm_bindgen(
        js_name = "marketMapping",
        unchecked_param_type = "generated.factor.MarketMapping"
    )]
    market_mapping: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "string")] description: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let definition = finstack_quant_factor::FactorDefinition {
        id: FactorId::new(js_string(&id, "id")?),
        factor_type: crate::utils::wire::js_wire(&factor_type, "factorType")?,
        market_mapping: crate::utils::wire::js_wire(&market_mapping, "marketMapping")?,
        description: description
            .as_ref()
            .map(|d| js_string(d, "description"))
            .transpose()?,
    };
    definition.validate_mapping().map_err(to_js_err)?;
    to_js_value(&definition)
}

/// Assemble and validate a factor-model configuration from its parts.
/// @param factors - `FactorDefinition` objects in covariance order.
/// @param covariance - `FactorCovarianceMatrix` whose factor ids equal the factors' ids in order.
/// @param matching - Matcher in its wire form, e.g. `{ mapping_table: [{ factor_id, attribute_filter: {}, dependency_filter: {} }] }`.
/// @param riskMeasure - Reported risk measure (`"variance"`, `"volatility"`, VaR or ES object).
/// @param horizonYears - Finite nonnegative year fraction covered by the supplied covariance. Zero horizon requires zero covariance.
/// @param bumpConfig - Explicit positive finite magnitudes by asset class or factor. Required for each active finite difference.
/// @param unmatchedPolicy - `"strict"` or `"warn"` for a dependency no factor matches; omitted is `"strict"`.
/// @returns The validated `FactorModelConfig` as a plain object.
/// @throws FinstackError (kind `validation`) when an input does not decode or the configuration is inconsistent.
///
/// # Arguments
///
/// * `factors` - Factor definitions in covariance order.
/// * `covariance` - Factor covariance matrix.
/// * `matching` - Matcher configuration.
/// * `risk_measure` - Explicit risk measure.
/// * `horizon_years` - Year fraction covered by the covariance.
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
        unchecked_param_type = "generated.factor.RiskMeasure"
    )]
    risk_measure: JsValue,
    #[wasm_bindgen(js_name = "horizonYears", unchecked_param_type = "number")]
    horizon_years: JsValue,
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
        crate::utils::wire::js_wire(&risk_measure, "riskMeasure")?,
        opt_from_js_json(bump_config.as_ref(), "bumpConfig")?,
        crate::utils::wire::js_opt_wire(unmatched_policy.as_ref(), "unmatchedPolicy")?,
        crate::utils::input::js_f64(&horizon_years, "horizonYears")?,
    )
    .map_err(to_js_err)?;
    keyed_result(&config)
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
/// @returns The correlation of the two factors, from -1 through 1, or `undefined` when either has zero variance.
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
) -> Result<Option<f64>, JsValue> {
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
