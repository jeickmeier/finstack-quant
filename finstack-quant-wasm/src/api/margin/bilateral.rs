//! Bilateral XVA WASM entry point.

use crate::api::core::market_discount::JsDiscountCurve;
use crate::api::core::market_hazard::JsHazardCurve;
use crate::utils::input::{js_f64, opt_json_text};
use crate::utils::{to_js_err, to_js_value};
use wasm_bindgen::prelude::*;

/// Compute bilateral XVA: CVA, DVA, FVA, MVA, and the all-in adjustment.
///
/// All legs are weighted by joint (first-to-default) survival. MVA is computed
/// only when `fundingJson` carries an `im_profile`. Bilateral DVA uses the
/// supplied ENE measured under the elected collateral and close-out terms.
///
/// The returned object reports the required all-in amount as
/// `total_xva = CVA - DVA + FVA + MVA`. Optional funding legs are absent from
/// the payload when they were not computed.
///
/// @param exposureProfile - Strict `ExposureProfile` JSON with `times`,
/// `mtm_values`, `epe`, and `ene` arrays of equal length and an optional
/// `diagnostics` object (`market_roll_failures`, `valuation_failures`,
/// `total_time_points`); unknown fields are rejected.
/// @param counterpartyHazardCurve - Hazard curve for the counterparty's credit.
/// @param ownHazardCurve - Hazard curve for the institution's own credit.
/// @param discountCurve - Risk-free discount curve for present-valuing.
/// @param counterpartyRecoveryRate - Recovery on counterparty default, in `[0, 1]`.
/// @param ownRecoveryRate - Recovery on own default, in `[0, 1]`.
/// @param fundingJson - Optional strict `FundingConfig` JSON driving FVA and,
/// when it carries `im_profile`, MVA; unknown fields are rejected. Omit for
/// credit legs only.
/// @returns The `XvaResult` as a plain object.
/// @throws Error - If JSON is malformed or has unknown profile or funding fields, a recovery rate
/// is outside `[0, 1]`, a profile is invalid or has a mismatched IM horizon,
/// or a curve evaluation is non-finite.
///
/// @example
/// ```javascript
/// import init, { core, margin } from "finstack-quant-wasm";
/// await init();
/// const df = new core.DiscountCurve({
///   id: "USD-OIS",
///   baseDate: "2025-01-01",
///   knots: [0.0, 1.0, 5.0, 1.0],
///   interp: "log_linear",
///   extrapolation: "extend",
///   dayCount: "act_365f",
/// });
/// const hz = core.HazardCurve.flat("CPTY", "2025-01-01", 0.02, 0.4, "act_365f");
/// const result = margin.computeBilateralXva(
///   {
///     as_of: "2025-01-01", currency: "USD",
///     basis: { kind: "external", source_id: "complete-grid", policy_id: "unsecured" },
///     dates: ["2025-01-01", "2026-01-01", "2027-01-01"], times: [0, 1, 2],
///     mtm_values: [1e6, 1e6, 1e6], epe: [1e6, 1e6, 1e6], ene: [0, 0, 0],
///     diagnostics: { market_roll_failures: 0, valuation_failures: 0, total_time_points: 3 },
///   },
///   hz, hz, df, 0.4, 0.4,
///   JSON.stringify({ funding_spread_bp: 50.0 }),
/// );
/// // Annual default increments, average endpoint discount and survival
/// // factors, 60% LGD and 50bp funding. Allow one microdollar for roundoff.
/// if (!(Math.abs(result.cva - 23065.096084009285) < 1e-6 && result.dva === 0 &&
///       result.fva != null && Math.abs(result.fva - 9610.777048091612) < 1e-6 &&
///       result.mva === undefined && Math.abs(result.total_xva - 32675.873132100896) < 1e-6)) {
///   throw new Error("Unexpected bilateral adjustments in USD");
/// }
/// ```
///
/// @example
/// ```typescript
/// import init, { core, margin } from "finstack-quant-wasm";
/// await init();
/// const df = core.DiscountCurve.flat("USD-OIS", "2025-01-01", 0.03, "act_365f");
/// const hz = core.HazardCurve.flat("CPTY", "2025-01-01", 0.02, 0.4, "act_365f");
/// const result = margin.computeBilateralXva(
///   {
///     as_of: "2025-01-01", currency: "USD",
///     basis: { kind: "external", source_id: "complete-grid", policy_id: "unsecured" },
///     dates: ["2025-01-01", "2026-01-01", "2027-01-01"], times: [0, 1, 2],
///     mtm_values: [1e6, 1e6, 1e6], epe: [1e6, 1e6, 1e6], ene: [0, 0, 0],
///     diagnostics: { market_roll_failures: 0, valuation_failures: 0, total_time_points: 3 },
///   },
///   hz, hz, df, 0.4, 0.4,
///   JSON.stringify({ funding_spread_bp: 50.0 }),
/// );
/// // Annual default increments, average endpoint discount and survival
/// // factors, 60% LGD and 50bp funding. Allow one microdollar for roundoff.
/// if (!(Math.abs(result.cva - 22395.17126052159) < 1e-6 && result.dva === 0 &&
///       result.fva != null && Math.abs(result.fva - 9331.632400522332) < 1e-6 &&
///       result.mva === undefined && Math.abs(result.total_xva - 31726.803661043923) < 1e-6)) {
///   throw new Error("Unexpected bilateral adjustments in USD");
/// }
/// ```
#[wasm_bindgen(js_name = computeBilateralXva, unchecked_return_type = "XvaResult")]
pub fn compute_bilateral_xva(
    #[wasm_bindgen(
        js_name = "exposureProfile",
        unchecked_param_type = "generated.margin.ExposureProfile | string"
    )]
    exposure_profile: JsValue,
    #[wasm_bindgen(js_name = "counterpartyHazardCurve")] counterparty_hazard_curve: &JsHazardCurve,
    #[wasm_bindgen(js_name = "ownHazardCurve")] own_hazard_curve: &JsHazardCurve,
    #[wasm_bindgen(js_name = "discountCurve")] discount_curve: &JsDiscountCurve,
    #[wasm_bindgen(js_name = "counterpartyRecoveryRate", unchecked_param_type = "number")]
    counterparty_recovery_rate: JsValue,
    #[wasm_bindgen(js_name = "ownRecoveryRate", unchecked_param_type = "number")] own_recovery_rate: JsValue,
    #[wasm_bindgen(
        js_name = "fundingJson",
        unchecked_optional_param_type = "JsonInput | null"
    )]
    funding_json: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let counterparty_recovery_rate =
        js_f64(&counterparty_recovery_rate, "counterpartyRecoveryRate")?;
    let own_recovery_rate = js_f64(&own_recovery_rate, "ownRecoveryRate")?;
    let funding_json = opt_json_text(funding_json.as_ref(), "fundingJson")?;
    let exposure: finstack_quant_margin::xva::types::ExposureProfile =
        crate::utils::input::from_js_json(&exposure_profile, "exposureProfile")?;
    let funding: Option<finstack_quant_margin::xva::types::FundingConfig> = funding_json
        .as_deref()
        .map(serde_json::from_str)
        .transpose()
        .map_err(to_js_err)?;

    let result = finstack_quant_margin::xva::cva::compute_bilateral_xva(
        &exposure,
        &counterparty_hazard_curve.inner,
        &own_hazard_curve.inner,
        &discount_curve.inner,
        counterparty_recovery_rate,
        own_recovery_rate,
        funding.as_ref(),
    )
    .map_err(to_js_err)?;

    to_js_value(&result)
}
