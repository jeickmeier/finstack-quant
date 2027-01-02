//! Free-function twins of the Python `ScenarioSpec` and `HorizonResult`
//! methods.
//!
//! WASM scenario specs and horizon results are plain objects, so each Python
//! method is a function taking that object (or its JSON) first.

use crate::utils::input::{from_js_json, js_string};
use crate::utils::to_js_err;
use finstack_quant_scenarios::{ApplicationReport, HorizonResult};
use wasm_bindgen::prelude::*;

fn horizon_result(value: &JsValue) -> Result<HorizonResult, JsValue> {
    from_js_json(value, "result")
}

/// Report whether applying a scenario needs instruments in the context.
///
/// Free-function twin of Python `ScenarioSpec.requires_instruments` (Rust
/// `ScenarioSpec::requires_instruments`).
/// @param spec - `ScenarioSpec` object or JSON; it is validated first.
/// @returns `true` when the scenario holds an instrument-scoped shock or a `time_roll_forward`.
/// @throws TypeError when `spec` is not an object or JSON string, or `FinstackError` of kind `validation` when it is not a valid `ScenarioSpec`.
#[wasm_bindgen(js_name = scenarioSpecRequiresInstruments)]
pub fn scenario_spec_requires_instruments(
    #[wasm_bindgen(unchecked_param_type = "ScenarioSpec | string")] spec: JsValue,
) -> Result<bool, JsValue> {
    Ok(super::spec::scenario_spec(&spec, "spec")?.requires_instruments())
}

/// Report whether applying a scenario can replace or mutate instruments.
///
/// Free-function twin of Python `ScenarioSpec.mutates_instruments` (Rust
/// `ScenarioSpec::mutates_instruments`).
/// @param spec - `ScenarioSpec` object or JSON; it is validated first.
/// @returns `true` for instrument price, spread or structured-credit correlation shocks; a time roll alone is `false`.
/// @throws TypeError when `spec` is not an object or JSON string, or `FinstackError` of kind `validation` when it is not a valid `ScenarioSpec`.
#[wasm_bindgen(js_name = scenarioSpecMutatesInstruments)]
pub fn scenario_spec_mutates_instruments(
    #[wasm_bindgen(unchecked_param_type = "ScenarioSpec | string")] spec: JsValue,
) -> Result<bool, JsValue> {
    Ok(super::spec::scenario_spec(&spec, "spec")?.mutates_instruments())
}

/// Bind a scenario's market-data identifiers to another market's identifiers.
///
/// Free-function twin of Python `ScenarioSpec.retarget` (Rust
/// `ScenarioSpec::retarget`). Built-in stress templates name placeholder
/// targets (`USD-SOFR`, `USD-HY`, `SPX`, `SPX_VOL`, ...); every curve, discount
/// curve, commodity curve, volatility index, base-correlation, volatility
/// surface and equity identifier, and the curve of a rate binding, found in
/// `bindings` is replaced. Identifiers without a binding are kept, and a key
/// naming nothing in the scenario is ignored.
/// @param spec - `ScenarioSpec` object or JSON; it is validated first.
/// @param bindings - Object mapping an identifier used in the scenario to the identifier of the object in your market; several placeholders may map to one identifier.
/// @returns The retargeted, validated scenario specification.
/// @throws TypeError when an argument is not an object or JSON string, or `FinstackError` of kind `validation` when `spec` is invalid, `bindings` is not an object of strings, or the retargeted scenario fails validation (for example a blank target).
#[wasm_bindgen(js_name = scenarioSpecRetarget, unchecked_return_type = "ScenarioSpec")]
pub fn scenario_spec_retarget(
    #[wasm_bindgen(unchecked_param_type = "ScenarioSpec | string")] spec: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Record<string, string>")] bindings: JsValue,
) -> Result<JsValue, JsValue> {
    let bindings: indexmap::IndexMap<String, String> = from_js_json(&bindings, "bindings")?;
    let retargeted = super::spec::scenario_spec(&spec, "spec")?
        .retarget(&bindings)
        .map_err(to_js_err)?;
    crate::utils::to_js_value(&retargeted)
}

/// Total horizon P&L divided by the initial capital base.
/// @param result - Horizon report returned by `computeHorizonReturn`, bare `HorizonResult`, or JSON text for either. Derived report fields are ignored.
/// @returns Total return as a decimal fraction (0.01 = 1%), or `null` when the opening mark is zero or negative. A loss beyond 100% retains its signed return.
/// @throws TypeError when the argument cannot be encoded as JSON, or `FinstackError` with kind `validation` for malformed data, inconsistent dates, marks or attribution, or an unrepresentable return.
#[wasm_bindgen(js_name = horizonResultTotalReturn, unchecked_return_type = "number | null")]
pub fn horizon_result_total_return(
    #[wasm_bindgen(unchecked_param_type = "HorizonReport | HorizonResult | string")]
    result: JsValue,
) -> Result<JsValue, JsValue> {
    crate::utils::to_js_value(&horizon_result(&result)?.total_return())
}

/// Compound the total horizon return over a 365-day year.
/// @param result - Horizon report returned by `computeHorizonReturn`, bare `HorizonResult`, or JSON text for either. Derived report fields are ignored.
/// @returns Annualized decimal return on ACT/365F. Returns `null` without positive opening capital and elapsed days or for losses beyond 100%. Exact wipeout over positive days returns -1.
/// @throws TypeError when the argument cannot be encoded as JSON, or `FinstackError` with kind `validation` for malformed data, inconsistent dates, marks or attribution, or an unrepresentable return.
#[wasm_bindgen(js_name = horizonResultAnnualizedReturn, unchecked_return_type = "number | null")]
pub fn horizon_result_annualized_return(
    #[wasm_bindgen(unchecked_param_type = "HorizonReport | HorizonResult | string")]
    result: JsValue,
) -> Result<JsValue, JsValue> {
    crate::utils::to_js_value(&horizon_result(&result)?.annualized_return())
}

/// Render a horizon result as a multi-line text summary.
///
/// Free-function twin of Python `HorizonResult.explain` (Rust
/// `Display for HorizonResult`): total and annualized return, horizon length,
/// initial and terminal values, then the attribution tree of every bucket that
/// is not zero at the currency's output precision (factors, FX translation,
/// cross-factor and residual), whose lines add up to the total P&L.
/// @param result - Object returned by `computeHorizonReturn`, bare `HorizonResult`, or JSON text for either. Derived report fields are ignored.
/// @returns Multi-line human-readable text.
/// @throws TypeError when `result` is not an object or JSON string, or `FinstackError` with kind `validation` when it is not a `HorizonResult`.
#[wasm_bindgen(js_name = horizonResultExplainText)]
pub fn horizon_result_explain(
    #[wasm_bindgen(unchecked_param_type = "HorizonReport | HorizonResult | string")]
    result: JsValue,
) -> Result<String, JsValue> {
    Ok(horizon_result(&result)?.to_string())
}

/// Count nonfatal warnings from applying a scenario.
/// @param report - Application report returned by `applyScenario`, as an object or JSON text.
/// @returns Number of warning entries in the report.
/// @throws TypeError when the argument cannot be encoded as JSON, or `FinstackError` with kind `validation` for a malformed application report or inconsistent action evidence.
#[wasm_bindgen(js_name = applicationReportWarningCount)]
pub fn application_report_warning_count(
    #[wasm_bindgen(unchecked_param_type = "ApplicationReport | string")] report: JsValue,
) -> Result<usize, JsValue> {
    let report: ApplicationReport = from_js_json(&report, "report")?;
    Ok(report.warning_count())
}

/// The valuation date that holds after a scenario.
///
/// Free-function twin of Python `ApplicationReport.effective_as_of` (Rust
/// `ApplicationReport::effective_as_of`). A time roll rebases the market, so a
/// re-valuation of the shocked market must use the rolled date.
/// @param report - `ApplicationReport` returned by `applyScenario`, as an object or JSON.
/// @param asOf - ISO-8601 valuation date the scenario was applied at, returned unchanged without a roll.
/// @returns ISO-8601 date: the roll's new date, else `asOf`.
/// @throws TypeError when an argument has the wrong type, or `FinstackError` with kind `validation` when `report` is malformed, its action evidence is inconsistent or `asOf` is not an ISO date.
#[wasm_bindgen(js_name = applicationReportEffectiveAsOf)]
pub fn application_report_effective_as_of(
    #[wasm_bindgen(unchecked_param_type = "ApplicationReport | string")] report: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
) -> Result<String, JsValue> {
    let report: ApplicationReport = from_js_json(&report, "report")?;
    let as_of = crate::utils::wire::js_date(&as_of, "asOf")?;
    Ok(crate::utils::date::date_to_iso(
        report.effective_as_of(as_of),
    ))
}

/// One attribution factor's P&L as a fraction of the initial value.
///
/// Free-function twin of Python `HorizonResult.factor_contribution` (Rust
/// `HorizonResult::factor_contribution`).
/// @param result - Object returned by `computeHorizonReturn`, bare `HorizonResult`, or JSON text for either. Derived report fields are ignored.
/// @param factor - Attribution factor serde name: `"carry"`, `"rates_curves"`, `"credit_curves"`, `"inflation_curves"`, `"correlations"`, `"fx"`, `"volatility"`, `"market_scalars"` or `"model_parameters"`.
/// @returns Factor P&L divided by the opening mark as a decimal fraction (`0.01` = 1%), or `null` when that mark is zero or negative.
/// @throws TypeError for wrongly typed arguments, or `FinstackError` with kind `validation` when `result` fails horizon validation of the dates, marks, cash and attribution or `factor` is not an accepted name.
#[wasm_bindgen(js_name = horizonResultFactorContribution, unchecked_return_type = "number | null")]
pub fn horizon_result_factor_contribution(
    #[wasm_bindgen(unchecked_param_type = "HorizonReport | HorizonResult | string")]
    result: JsValue,
    #[wasm_bindgen(unchecked_param_type = "AttributionFactor")] factor: JsValue,
) -> Result<JsValue, JsValue> {
    let factor = js_string(&factor, "factor")?;
    let factor =
        finstack_quant_core::wire::serde_parse_with_context("invalid factor", &factor, &factor)
            .map_err(to_js_err)?;
    crate::utils::to_js_value(&horizon_result(&result)?.factor_contribution(&factor))
}
