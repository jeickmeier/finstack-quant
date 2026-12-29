//! SA-CCR Exposure at Default: netting-set configuration, engine and charge.
//!
//! `SaCcrEngine` is a WASM class mirroring the Python class.
//! `SaCcrNettingSetConfig`, `SaCcrTrade` and `EadResult` are plain JSON values
//! typed by the generated TypeScript.

use crate::utils::input::{from_js_json, js_f64, js_opt_f64, js_uint};
use crate::utils::wire::js_date;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_margin::regulatory::sa_ccr::{SaCcrEngine, SaCcrNettingSetConfig, SaCcrTrade};
use finstack_quant_margin::types::NettingSetId;
use wasm_bindgen::prelude::*;

// ---------------------------------------------------------------------------
// SaCcrNettingSetConfig
// ---------------------------------------------------------------------------

/// Unmargined SA-CCR netting-set configuration.
///
/// Threshold, MTA and NICA are zero and `mpor_days` is the 10-business-day
/// bilateral default (used only for the reporting maturity factor).
/// @param nettingSetId - `NettingSetId` (object or JSON), bilateral or cleared.
/// @param collateral - Net variation margin held, excluding NICA, in the reporting currency; positive means the bank holds collateral.
/// @param asOf - ISO-8601 valuation date for forward-start and remaining-maturity calculations.
/// @returns The `SaCcrNettingSetConfig` as a plain object.
/// @throws FinstackError if `nettingSetId` is malformed, `collateral` is non-finite, or the date is not ISO 8601.
#[wasm_bindgen(js_name = saCcrNettingSetConfigUnmargined, unchecked_return_type = "SaCcrNettingSetConfig")]
pub fn sa_ccr_netting_set_config_unmargined(
    #[wasm_bindgen(
        js_name = "nettingSetId",
        unchecked_param_type = "NettingSetId | string"
    )]
    netting_set_id: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] collateral: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
) -> Result<JsValue, JsValue> {
    let netting_set_id: NettingSetId = from_js_json(&netting_set_id, "nettingSetId")?;
    let config = SaCcrNettingSetConfig::unmargined(
        netting_set_id,
        js_f64(&collateral, "collateral")?,
        js_date(&as_of, "asOf")?,
    );
    config.validate().map_err(to_js_err)?;
    to_js_value(&config)
}

/// Margined SA-CCR netting-set configuration.
/// @param nettingSetId - `NettingSetId` (object or JSON), bilateral or cleared.
/// @param collateral - Net variation margin held, excluding NICA, in the reporting currency; positive means the bank holds collateral.
/// @param threshold - CSA threshold (TH), non-negative.
/// @param mta - Minimum transfer amount, non-negative.
/// @param nica - Net independent collateral amount, signed.
/// @param mporDays - Margin period of risk in business days; at least 10 bilateral or 5 cleared.
/// @param asOf - ISO-8601 valuation date for forward-start and remaining-maturity calculations.
/// @returns The `SaCcrNettingSetConfig` as a plain object.
/// @throws FinstackError if `nettingSetId` is malformed, an amount is non-finite, the threshold or MTA is negative, `mporDays` is below the applicable floor, or the date is not ISO 8601.
#[wasm_bindgen(js_name = saCcrNettingSetConfigMargined, unchecked_return_type = "SaCcrNettingSetConfig")]
pub fn sa_ccr_netting_set_config_margined(
    #[wasm_bindgen(
        js_name = "nettingSetId",
        unchecked_param_type = "NettingSetId | string"
    )]
    netting_set_id: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] collateral: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] threshold: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] mta: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] nica: JsValue,
    #[wasm_bindgen(js_name = "mporDays", unchecked_param_type = "number")] mpor_days: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
) -> Result<JsValue, JsValue> {
    let netting_set_id: NettingSetId = from_js_json(&netting_set_id, "nettingSetId")?;
    let config = SaCcrNettingSetConfig::margined(
        netting_set_id,
        js_f64(&collateral, "collateral")?,
        js_f64(&threshold, "threshold")?,
        js_f64(&mta, "mta")?,
        js_f64(&nica, "nica")?,
        js_uint(&mpor_days, "mporDays")?,
        js_date(&as_of, "asOf")?,
    );
    config.validate().map_err(to_js_err)?;
    to_js_value(&config)
}

/// Validate an SA-CCR netting-set configuration.
/// @param config - `SaCcrNettingSetConfig` (object or JSON).
/// @throws FinstackError if `config` is malformed, an amount is non-finite, the threshold or MTA is negative, or a margined `mpor_days` is below the applicable floor.
#[wasm_bindgen(js_name = saCcrNettingSetConfigValidate)]
pub fn sa_ccr_netting_set_config_validate(
    #[wasm_bindgen(unchecked_param_type = "SaCcrNettingSetConfig | string")] config: JsValue,
) -> Result<(), JsValue> {
    let config: SaCcrNettingSetConfig = from_js_json(&config, "config")?;
    config.validate().map_err(to_js_err)
}

/// Construct a validated SA-CCR trade record for EAD aggregation.
/// @param trade - `SaCcrTrade` (object or JSON) with trade id, asset class, notional, start/end dates, underlier, hedging set, direction, supervisory delta, MTM, and option fields.
/// @returns The validated `SaCcrTrade` as a plain object.
/// @throws Error if `trade` is malformed, has unknown fields, has `start_date > end_date`, or fails SA-CCR validation (inconsistent option type, invalid direction or supervisory delta, or non-finite amounts).
#[wasm_bindgen(js_name = saCcrTrade, unchecked_return_type = "SaCcrTrade")]
pub fn sa_ccr_trade(
    #[wasm_bindgen(unchecked_param_type = "SaCcrTrade | string")] trade: JsValue,
) -> Result<JsValue, JsValue> {
    let trade: SaCcrTrade = from_js_json(&trade, "trade")?;
    trade.validate().map_err(to_js_err)?;
    to_js_value(&trade)
}

// ---------------------------------------------------------------------------
// SaCcrEngine
// ---------------------------------------------------------------------------

/// SA-CCR Exposure at Default engine (BCBS 279): `EAD = alpha * (RC + PFE)`.
///
/// Monetary values in one calculation must already use one consistent
/// currency; the engine performs no currency conversion.
///
/// @example
/// ```javascript
/// import init, { margin } from "finstack-quant-wasm";
/// await init();
/// const config = margin.saCcrNettingSetConfigUnmargined(
///   { kind: "bilateral", counterparty_id: "CPTY", csa_id: "CSA" }, 0, "2025-01-15");
/// const result = new margin.SaCcrEngine().calculateEad([{
///   trade_id: "t1", asset_class: "interest_rate", notional: 1_000_000,
///   start_date: "2025-01-15", end_date: "2030-01-15", underlier: "USD",
///   hedging_set: "USD", direction: 1, supervisory_delta: 1, mtm: 0, is_option: false,
/// }], config);
/// // CRE52, ACT/365F over 1826 days, 0.5% IR factor, zero RC and alpha 1.4.
/// if (!(Math.abs(result.ead - 30982.82525247158) < 1e-6)) throw new Error("Unexpected EAD");
/// ```
#[wasm_bindgen(js_name = SaCcrEngine)]
pub struct JsSaCcrEngine {
    inner: SaCcrEngine,
}

#[wasm_bindgen(js_class = SaCcrEngine)]
impl JsSaCcrEngine {
    /// Configure the supervisory multiplier for SA-CCR.
    /// @param alpha - Supervisory alpha multiplier, finite and at least `1.0`; omitted uses the regulatory `1.4`.
    /// @throws FinstackError if a supplied `alpha` is non-finite or below `1.0`.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_optional_param_type = "number | null")] alpha: Option<JsValue>,
    ) -> Result<JsSaCcrEngine, JsValue> {
        let inner = match js_opt_f64(alpha.as_ref(), "alpha")? {
            Some(alpha) => SaCcrEngine::with_alpha(alpha).map_err(to_js_err)?,
            None => SaCcrEngine::default(),
        };
        Ok(Self { inner })
    }

    /// Alpha multiplier applied to `RC + PFE` (1.4 unless overridden).
    #[wasm_bindgen(getter)]
    pub fn alpha(&self) -> f64 {
        self.inner.alpha()
    }

    /// Calculate SA-CCR EAD for a netting set and its trades.
    /// @param trades - Array (or JSON) of `SaCcrTrade` objects in the netting set; empty gives zero EAD.
    /// @param config - `SaCcrNettingSetConfig` (object or JSON) with the valuation date and collateral terms.
    /// @returns The `EadResult` as a plain object: `ead`, pre-cap `rc`, `pfe`, `multiplier`, the aggregate and per-asset-class add-ons, `alpha`, `maturity_factor`, `pre_cap_ead`, `unmargined_cap` (when margined), and `is_capped`.
    /// @throws FinstackError if `config` or a trade is malformed or fails validation: a non-finite amount, a negative threshold or MTA, a trade with `start_date > end_date`, a matured trade (`end_date < as_of`), an expired option (`option_maturity_date < as_of`), or inconsistent direction, supervisory delta and option type.
    #[wasm_bindgen(js_name = calculateEad, unchecked_return_type = "EadResult")]
    pub fn calculate_ead(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly SaCcrTrade[] | string")] trades: JsValue,
        #[wasm_bindgen(unchecked_param_type = "SaCcrNettingSetConfig | string")] config: JsValue,
    ) -> Result<JsValue, JsValue> {
        let config: SaCcrNettingSetConfig = from_js_json(&config, "config")?;
        let trades: Vec<SaCcrTrade> = from_js_json(&trades, "trades")?;
        to_js_value(
            &self
                .inner
                .calculate_ead(&trades, &config)
                .map_err(to_js_err)?,
        )
    }
}
