//! CDS index and tranche parameter presets.

use crate::utils::input::{from_js_json, js_f64, js_string, js_uint};
use crate::utils::wire::js_date;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_valuations::instruments::credit_derivatives::cds_index::CdsIndexParams;
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTrancheParams;
use wasm_bindgen::prelude::*;

// ---------------------------------------------------------------------------
// CDS index and tranche presets
// ---------------------------------------------------------------------------

/// One `CdsIndexParams` preset factory `(series, version, couponBp)`.
macro_rules! index_preset {
    ($(#[$doc:meta])* $name:ident as $js_name:ident => $preset:ident) => {
        #[finstack_quant_wasm_macros::plain_docs]
        $(#[$doc])*
        /// @param series - Published series number of the index.
        /// @param version - Index version within the series after credit events (1 at launch).
        /// @param couponBp - Running fixed coupon in basis points.
        /// @returns The `CdsIndexParams` plain object for `CdsIndex.fromPreset`.
        /// @throws Error - Throws with kind `invalid_type` if `series` or `version` is not a whole number in `0..=65535` or `couponBp` is not a number.
        #[wasm_bindgen(js_name = $js_name, unchecked_return_type = "generated.valuations.CdsIndexParams")]
        pub fn $name(
            #[wasm_bindgen(unchecked_param_type = "number")] series: JsValue,
            #[wasm_bindgen(unchecked_param_type = "number")] version: JsValue,
            #[wasm_bindgen(js_name = "couponBp", unchecked_param_type = "number")] coupon_bp: JsValue,
        ) -> Result<JsValue, JsValue> {
            to_js_value(&CdsIndexParams::$preset(
                js_uint(&series, "series")?,
                js_uint(&version, "version")?,
                js_f64(&coupon_bp, "couponBp")?,
            ))
        }
    };
}

index_preset!(
    /// CDX North America Investment Grade preset (mirrors Rust `CdsIndexParams::cdx_na_ig`).
    cds_index_params_cdx_na_ig as cdsIndexParamsCdxNaIg => cdx_na_ig
);
index_preset!(
    /// CDX North America High Yield preset (mirrors Rust `CdsIndexParams::cdx_na_hy`).
    cds_index_params_cdx_na_hy as cdsIndexParamsCdxNaHy => cdx_na_hy
);
index_preset!(
    /// iTraxx Europe preset (mirrors Rust `CdsIndexParams::itraxx_europe`).
    cds_index_params_itraxx_europe as cdsIndexParamsItraxxEurope => itraxx_europe
);

/// Construct validated CDS tranche parameters from their named wire fields.
/// @param fields - Tranche terms, with attachment and detachment in percent points, a positive Money notional, ISO-8601 maturity, and a finite running coupon in basis points. Supply the index version, dated pool credit events, and copula selection.
/// @returns The validated `CdsTrancheParams` object, including its credit history and dependence law.
/// @throws Error - Throws with kind `invalid_type` if the argument cannot be represented as JSON, and kind `validation` for invalid fields or tranche bounds.
#[wasm_bindgen(js_name = cdsTrancheParams, unchecked_return_type = "generated.valuations.CdsTrancheParams")]
pub fn cds_tranche_params(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.CdsTrancheParams")] fields: JsValue,
) -> Result<JsValue, JsValue> {
    let params: CdsTrancheParams = from_js_json(&fields, "fields")?;
    to_js_value(&params)
}

/// One `CdsTrancheParams` factory `(indexName, series, notional, maturity, couponBp)`.
macro_rules! tranche_preset {
    ($(#[$doc:meta])* $name:ident as $js_name:ident => $preset:ident) => {
        #[finstack_quant_wasm_macros::plain_docs]
        $(#[$doc])*
        /// @param indexName - Index family name, e.g. `"CDX.NA.IG"`.
        /// @param series - Published series number of the index.
        /// @param notional - Positive tranche notional as a `Money` plain object.
        /// @param maturity - Maturity date as an ISO-8601 string.
        /// @param couponBp - Finite running coupon in basis points.
        /// @returns The `CdsTrancheParams` plain object for `CdsTranche.standard`.
        /// @throws Error - Throws with kind `validation` for malformed market terms or a nonpositive `notional`, and kind `invalid_type` for a wrong argument type.
        #[wasm_bindgen(js_name = $js_name, unchecked_return_type = "generated.valuations.CdsTrancheParams")]
        pub fn $name(
            #[wasm_bindgen(js_name = "indexName", unchecked_param_type = "string")] index_name: JsValue,
            #[wasm_bindgen(unchecked_param_type = "number")] series: JsValue,
            #[wasm_bindgen(unchecked_param_type = "MoneyValue")] notional: JsValue,
            #[wasm_bindgen(unchecked_param_type = "string")] maturity: JsValue,
            #[wasm_bindgen(js_name = "couponBp", unchecked_param_type = "number")] coupon_bp: JsValue,
        ) -> Result<JsValue, JsValue> {
            let params = CdsTrancheParams::$preset(
                js_string(&index_name, "indexName")?,
                js_uint(&series, "series")?,
                from_js_json(&notional, "notional")?,
                js_date(&maturity, "maturity")?,
                js_f64(&coupon_bp, "couponBp")?,
            )
            .map_err(to_js_err)?;
            to_js_value(&params)
        }
    };
}

tranche_preset!(
    /// Equity tranche, 0% to 3% (mirrors Rust `CdsTrancheParams::gaussian_equity_tranche`).
    cds_tranche_params_gaussian_equity_tranche as cdsTrancheParamsGaussianEquityTranche => gaussian_equity_tranche
);
tranche_preset!(
    /// Mezzanine tranche, 3% to 7% (mirrors Rust `CdsTrancheParams::gaussian_mezzanine_tranche`).
    cds_tranche_params_gaussian_mezzanine_tranche as cdsTrancheParamsGaussianMezzanineTranche => gaussian_mezzanine_tranche
);
