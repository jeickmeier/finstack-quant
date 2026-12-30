//! CDS index and tranche parameter presets, and the finite homogeneous pool loss.

use crate::utils::input::{from_js_json, js_f64, js_string, js_uint};
use crate::utils::wire::js_date;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_valuations::instruments::credit_derivatives::cds_index::CdsIndexParams;
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::{
    self, CdsTrancheParams, PoolLossParams,
};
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

// ---------------------------------------------------------------------------
// Finite homogeneous pool loss
// ---------------------------------------------------------------------------

/// Expected loss of a finite homogeneous credit pool, counted up to a cap (mirrors Rust `expected_pool_loss`).
///
/// Returns `E[min(L, cap)]`, where `L` is the loss on the whole pool and each default loses `1 - recovery_rate` of one name's equal share. The expected loss between two attachment points is the difference of two capped losses. Pass `1 - recovery_rate` as the recovery to get the expected capped recovered amount. The correlation is used exactly as given; tranche pricing smooths a correlation near 0.01 and 0.99 first, so its results differ there.
/// @param params - `PoolLossParams` with every key required: `num_constituents` (at least 1), `default_probability` and `recovery_rate` (decimals in [0, 1]), `correlation` (the effective one, a decimal in [0, 1)) and `copula`, such as `{ type: "gaussian" }`.
/// @param cap - Largest loss counted, as a finite non-negative fraction of pool notional (`0.03` for a 3% equity tranche). A cap at or above `1 - recovery_rate` gives the uncapped expected loss.
/// @returns Expected capped loss as a fraction of pool notional.
/// @throws Error - Throws with kind `validation` for a missing, unknown or out-of-range field or an invalid `cap`, kind `invalid_type` for a wrong argument type, and an error when the factor integration cannot meet its absolute error budget of 1e-10 of pool notional. A Student-t copula with few degrees of freedom often cannot: 6 at a 5% default probability fails.
#[wasm_bindgen(js_name = expectedPoolLoss)]
pub fn expected_pool_loss(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.PoolLossParams")] params: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] cap: JsValue,
) -> Result<f64, JsValue> {
    let params: PoolLossParams = from_js_json(&params, "params")?;
    cds_tranche::expected_pool_loss(&params, js_f64(&cap, "cap")?).map_err(to_js_err)
}

/// Probability of every possible loss on a finite homogeneous credit pool (mirrors Rust `pool_loss_distribution`).
///
/// Entry `k` is the loss after `k` defaults, `(1 - recovery_rate) * k / N`, and its probability. Probabilities are differences of the cumulative default distribution. Each cumulative probability has an absolute error budget of 1e-10, so an entry can be off by 2e-10 and a smaller one can be reported as zero. The cost is one factor integration per name. Random factor loading and two-factor copulas integrate two factors, which takes tens of seconds for an index-sized pool.
/// @param params - `PoolLossParams` as for `expectedPoolLoss`, with every key required.
/// @returns `losses` for 0 to N defaults, as increasing fractions of pool notional, and their `probabilities` as decimals in the same order.
/// @throws Error - Throws with kind `validation` for a missing, unknown or out-of-range field, and an error when the factor integration cannot meet its absolute error budget. A Student-t copula with few degrees of freedom often cannot: 6 at a 5% default probability fails.
#[wasm_bindgen(js_name = poolLossDistribution, unchecked_return_type = "generated.valuations.PoolLossDistribution")]
pub fn pool_loss_distribution(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.PoolLossParams")] params: JsValue,
) -> Result<JsValue, JsValue> {
    let params: PoolLossParams = from_js_json(&params, "params")?;
    to_js_value(&cds_tranche::pool_loss_distribution(&params).map_err(to_js_err)?)
}
