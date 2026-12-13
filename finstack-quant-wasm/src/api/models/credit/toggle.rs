//! PIK toggle exercise model WASM handle.

use crate::utils::input::{from_js_json, js_f64, js_opt_f64, js_string};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_core::wire::{serde_parse, serde_tag};
use finstack_quant_models::credit::{
    CreditState, CreditStateVariable, ThresholdDirection, ToggleExerciseModel,
};
use wasm_bindgen::prelude::*;

/// Validate one observed credit feature or two eligible coupon actions.
/// @param params - A tagged feature with its nonempty basis and observed value, or positive assets and debt with separate nonnegative cash and PIK amounts in one currency.
/// @returns The validated credit state in canonical wire form.
/// @throws Error - Throws with kind `validation` for missing, unexpected or invalid inputs, and `TypeError` for malformed host data.
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const state = models.credit.creditState({ type: "feature", variable: "leverage", value: 0.8, basis: "debt / assets" });
/// console.log(state.type);
/// ```
#[wasm_bindgen(js_name = creditState,unchecked_return_type = "generated.models.CreditState")]
pub fn credit_state(
    #[wasm_bindgen(unchecked_param_type = "generated.models.CreditState | string")] params: JsValue,
) -> Result<JsValue, JsValue> {
    let state: CreditState = from_js_json(&params, "params")?;
    to_js_value(&state)
}

/// PIK election using a strict threshold, logistic draw or paired equity comparison.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const rule = models.credit.ToggleExerciseModel.threshold("leverage", 0.7, "above");
/// const state = models.credit.creditState({ type: "feature", variable: "leverage", value: 0.8, basis: "debt / assets" });
/// console.log(rule.kind, rule.shouldPik(state));
/// rule.free();
/// ```
#[wasm_bindgen(js_name = ToggleExerciseModel)]
pub struct JsToggleExerciseModel {
    pub(crate) inner: ToggleExerciseModel,
}

json_round_trip!(JsToggleExerciseModel, ToggleExerciseModel);

#[wasm_bindgen(js_class = ToggleExerciseModel)]
impl JsToggleExerciseModel {
    /// Deterministic rule: PIK when `variable` is `direction` the threshold.
    /// @param variable - Credit-state variable observed: `"hazard_rate"`, `"distance_to_default"` or `"leverage"`.
    /// @param threshold - Trigger level in the variable's own units (annualized decimal hazard, standard deviations, or leverage ratio).
    /// @param direction - `"above"` to PIK when the variable exceeds the threshold, `"below"` when it falls under it.
    /// @returns The threshold rule.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error for an unknown variable or direction, or a
    /// non-finite threshold.
    pub fn threshold(
        #[wasm_bindgen(unchecked_param_type = "string")] variable: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] threshold: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] direction: JsValue,
    ) -> Result<JsToggleExerciseModel, JsValue> {
        let variable = serde_parse::<CreditStateVariable>(&js_string(&variable, "variable")?)
            .map_err(to_js_err)?;
        let threshold = js_f64(&threshold, "threshold")?;
        let direction = serde_parse::<ThresholdDirection>(&js_string(&direction, "direction")?)
            .map_err(to_js_err)?;
        ToggleExerciseModel::threshold(variable, threshold, direction)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Stochastic rule: PIK with probability `logistic(intercept + sensitivity * x)`.
    /// @param variable - Credit-state variable `x` observed: `"hazard_rate"`, `"distance_to_default"` or `"leverage"`.
    /// @param intercept - Logit intercept (dimensionless).
    /// @param sensitivity - Logit slope per unit of the variable.
    /// @returns The stochastic rule.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error for an unknown variable or a non-finite
    /// intercept or sensitivity.
    pub fn stochastic(
        #[wasm_bindgen(unchecked_param_type = "string")] variable: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] intercept: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] sensitivity: JsValue,
    ) -> Result<JsToggleExerciseModel, JsValue> {
        let variable = serde_parse::<CreditStateVariable>(&js_string(&variable, "variable")?)
            .map_err(to_js_err)?;
        ToggleExerciseModel::stochastic(
            variable,
            js_f64(&intercept, "intercept")?,
            js_f64(&sensitivity, "sensitivity")?,
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }

    /// Compare two eligible actions on a shared discretely monitored GBM.
    /// @param params - Positive paths, steps, horizon in years and work_budget, finite annual decimal risk_free_rate and nonnegative asset_vol. Supply seed and stream as exact unsigned 64-bit decimal strings.
    /// @returns A paired single-election rule using one PCG stream.
    /// @throws Error - Throws with kind `validation` for invalid controls, paths times steps exceeding work_budget or more than 512,000,000 bytes of grid storage, or `TypeError` for malformed host data.
    #[wasm_bindgen(js_name = equityComparison)]
    pub fn equity_comparison(
        #[wasm_bindgen(unchecked_param_type = "generated.models.EquityComparisonParams | string")]
        params: JsValue,
    ) -> Result<JsToggleExerciseModel, JsValue> {
        ToggleExerciseModel::equity_comparison(from_js_json(&params, "params")?)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Report the paired outcomes for one eligible decision.
    /// @param state - Equity-comparison state with positive assets and debt and both nonnegative action amounts on the same monetary basis.
    /// @returns The election, mean undiscounted PIK minus cash equity, origin flags and replay controls.
    /// @throws Error - Throws with kind `validation` for a mismatched rule or state, failed arithmetic or invalid controls, and `TypeError` for malformed host data.
    #[wasm_bindgen(js_name = compareEquity,unchecked_return_type = "generated.models.EquityDecision")]
    pub fn compare_equity(
        &self,
        #[wasm_bindgen(unchecked_param_type = "generated.models.CreditState | string")]
        state: JsValue,
    ) -> Result<JsValue, JsValue> {
        let state: CreditState = from_js_json(&state, "state")?;
        to_js_value(&self.inner.compare_equity(&state).map_err(to_js_err)?)
    }

    /// Whether the selected rule elects PIK.
    /// @param state - The selected feature and its basis, or both eligible equity actions.
    /// @param u - Explicit uniform draw in [0,1) for stochastic decisions. Threshold rules ignore it. Omit for equity comparisons.
    /// @returns True when the coupon is paid in kind. Ties elect cash.
    /// @throws Error - Throws with kind `validation` for incompatible inputs, invalid draws or unresolved arithmetic, and `TypeError` for malformed host data.
    #[wasm_bindgen(js_name = shouldPik)]
    pub fn should_pik(
        &self,
        #[wasm_bindgen(unchecked_param_type = "generated.models.CreditState | string")]
        state: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "number | null")] u: Option<JsValue>,
    ) -> Result<bool, JsValue> {
        let state: CreditState = from_js_json(&state, "state")?;
        self.inner
            .should_pik(&state, js_opt_f64(u.as_ref(), "u")?)
            .map_err(to_js_err)
    }
}

wasm_getters!(JsToggleExerciseModel, ToggleExerciseModel |s| {
    /// Which rule this model carries: `"threshold"`, `"stochastic"` or
    /// `"equity_comparison"` (the canonical serde tag).
    kind -> Result<String, JsValue> = serde_tag(&s.inner).map_err(to_js_err);
    /// Parameters of the active rule as a plain object in canonical JSON form.
    params returns "Record<string, unknown>" -> Result<JsValue, JsValue> = match &s.inner {
        ToggleExerciseModel::Threshold(spec) => to_js_value(spec),
        ToggleExerciseModel::Stochastic(spec) => to_js_value(spec),
        ToggleExerciseModel::EquityComparison(spec) => to_js_value(spec),
    };
});
