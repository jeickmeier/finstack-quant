//! IFRS 9 staging and expected-credit-loss bindings.

use crate::utils::input::{from_js_json, js_f64};
use crate::utils::wire::js_wire;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_statements_analytics::analysis as ecl;
use wasm_bindgen::prelude::*;

/// Classify an exposure into an IFRS 9 stage from directly supplied lifetime PDs.
///
/// Twin of Python and Rust `classify_stage`. Runs the full
/// staging waterfall: days-past-due backstops, the SICR test on the two PDs,
/// the rating-downgrade notch test, qualitative flags and curing. The Python
/// `Exposure` carries the two PDs itself; here they are arguments.
/// @param exposure - `Exposure` whose days past due, qualitative flags, rating labels and cure state drive the waterfall (object or JSON).
/// @param currentPd - Current lifetime probability of default as a decimal in `[0, 1]`.
/// @param originationPd - Initial-recognition PD for the same remaining window, conditional on survival, as a decimal in `[0, 1]`. Zero disables only the relative test.
/// @param config - Complete `StagingConfig` thresholds, backstops and curing rules (object or JSON); omit the whole argument or pass null to select the embedded Rust policy. Missing required fields in a supplied policy are rejected.
/// @returns `StageResult`: the assigned `stage`, the ordered `triggers` audit trail and whether the exposure `cured`.
///
/// # Errors
///
/// Throws with kind `validation` if an input is malformed, a supplied policy
/// is incomplete, a PD, maturity or threshold is non-finite or out of range,
/// the DPD backstops are not strictly ordered, or an applicable relative PD
/// ratio is not representable. With the notch trigger enabled and no other
/// SICR trigger active, a lone rating or a rating absent from the scale also
/// throws with kind `validation`. Throws with kind `invalid_type` if a PD is
/// not a number.
#[wasm_bindgen(js_name = classifyStage, unchecked_return_type = "generated.statements_analytics.StageResult")]
pub fn classify_stage(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.Exposure | string")]
    exposure: JsValue,
    #[wasm_bindgen(js_name = "currentPd", unchecked_param_type = "number")] current_pd: JsValue,
    #[wasm_bindgen(js_name = "originationPd", unchecked_param_type = "number")]
    origination_pd: JsValue,
    #[wasm_bindgen(
        unchecked_optional_param_type = "generated.statements_analytics.StagingConfig | string | null"
    )]
    config: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let exposure: ecl::Exposure = from_js_json(&exposure, "exposure")?;
    let config: ecl::StagingConfig = match config.filter(|c| !c.is_null() && !c.is_undefined()) {
        Some(config) => from_js_json(&config, "config")?,
        None => ecl::StagingConfig::default(),
    };
    let result = ecl::classify_stage(
        &exposure,
        js_f64(&current_pd, "currentPd")?,
        js_f64(&origination_pd, "originationPd")?,
        &config,
    )
    .map_err(to_js_err)?;
    to_js_value(&result)
}

/// Expected credit loss of one exposure under a single cumulative-PD schedule.
///
/// Twin of Python and Rust `compute_ecl` (one scenario of weight `1.0`). The
/// priced exposure at default is `ead + undrawn * ccf`; the schedule is
/// anchored at `(0, 0)` when that knot is absent. Classify with
/// `classifyStage` first and pass its `stage`.
/// @param exposure - `Exposure` supplying EAD, undrawn amount and CCF, LGD, EIR, remaining maturity and any EAD schedule (object or JSON).
/// @param pdSchedule - Cumulative PD knots as `[timeYears, cumulativePd]` pairs, ascending in time and non-decreasing in PD (decimals).
/// @param stage - `"stage1"` (12-month horizon), `"stage2"` (lifetime).
/// @param config - Optional `EclConfig`: integration `bucket_width_years` and the LGD methodology (`lgd_type` `"point_in_time"`, `"through_the_cycle"` with `ttc_lgd`, or `"downturn"` with `downturn_lgd`). A supplied config must state `bucket_width_years` and `lgd_type`; omit the whole argument or pass null to select the embedded Rust policy (quarterly, point-in-time) (object or JSON).
/// @returns `WeightedEclResult`: the ECL in the exposure's currency units, the stage and the per-scenario bucket audit trail.
///
/// # Errors
///
/// Throws with kind `validation` if an input is malformed, `stage` is not a
/// stage name, the schedule violates the cumulative-PD invariants, the
/// config is invalid, or the exposure fails validation.
#[wasm_bindgen(js_name = computeEcl, unchecked_return_type = "generated.statements_analytics.WeightedEclResult")]
pub fn compute_ecl(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.Exposure | string")]
    exposure: JsValue,
    #[wasm_bindgen(
        js_name = "pdSchedule",
        unchecked_param_type = "[number, number][] | string"
    )]
    pd_schedule: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.Stage")] stage: JsValue,
    #[wasm_bindgen(
        unchecked_optional_param_type = "generated.statements_analytics.EclConfig | string | null"
    )]
    config: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let exposure: ecl::Exposure = from_js_json(&exposure, "exposure")?;
    let pd_schedule: Vec<(f64, f64)> = from_js_json(&pd_schedule, "pdSchedule")?;
    let result = ecl::compute_ecl(
        &exposure,
        js_wire::<ecl::Stage>(&stage, "stage")?,
        pd_schedule,
        &ecl_config(config)?,
    )
    .map_err(to_js_err)?;
    to_js_value(&result)
}

/// Measure ECL under named, jointly weighted macroeconomic scenarios.
/// @param exposure - Credit exposure whose allowance will be calculated.
/// @param scenarios - Unique scenario identifiers, exact decimal weights summing to one,
///   optional cumulative-PD schedules anchored at (0,0), and optional LGD fractions.
/// @param stage - Already resolved IFRS 9 impairment stage.
/// @param config - Optional `EclConfig` with the integration width and LGD methodology; a `"through_the_cycle"` config pins every scenario to `ttc_lgd`, a `"downturn"` config stresses each scenario's base LGD. A supplied config must state `bucket_width_years` and `lgd_type`; omit the whole argument or pass null to select the embedded Rust policy (object or JSON).
/// @returns Scenario evidence and total allowance. The total is null if required evidence is unavailable.
/// @throws Validation error for invalid exposure, stage, config, scenario weights, or supplied PD or LGD data, or a `"through_the_cycle"` config combined with a scenario `lgd_override`.
#[wasm_bindgen(js_name = computeEclWeighted, unchecked_return_type = "generated.statements_analytics.WeightedEclResult")]
pub fn compute_ecl_weighted(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.Exposure | string")]
    exposure: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "readonly generated.statements_analytics.EclScenario[] | string"
    )]
    scenarios: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.Stage")] stage: JsValue,
    #[wasm_bindgen(
        unchecked_optional_param_type = "generated.statements_analytics.EclConfig | string | null"
    )]
    config: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let exposure: ecl::Exposure = from_js_json(&exposure, "exposure")?;
    let scenarios: Vec<ecl::EclScenario> = from_js_json(&scenarios, "scenarios")?;
    let result = ecl::compute_ecl_weighted(
        &exposure,
        js_wire::<ecl::Stage>(&stage, "stage")?,
        &scenarios,
        &ecl_config(config)?,
    )
    .map_err(to_js_err)?;
    to_js_value(&result)
}

fn ecl_config(config: Option<JsValue>) -> Result<ecl::EclConfig, JsValue> {
    match config.filter(|c| !c.is_null() && !c.is_undefined()) {
        Some(config) => from_js_json(&config, "config"),
        None => Ok(ecl::EclConfig::default()),
    }
}

/// Compute US GAAP CECL (ASC 326) lifetime expected credit loss for one exposure.
///
/// Twin of Python and Rust `compute_cecl`. Each positive-weight scenario's
/// cumulative-PD schedule drives the forecast period; past
/// `forecast_horizon_years` conditional PDs revert to `historical_annual_pd`
/// (immediately or linearly). Credit-impaired exposures are measured as
/// `EAD - (1 - LGD) * EAD * DF(time_to_recovery)`; the `"warm"` methodology
/// applies `warm_annual_loss_rate` to the EAD-years of a performing exposure
/// and reads no scenario.
/// @param exposure - `Exposure` supplying EAD (drawn plus `undrawn * ccf`), LGD, EIR, remaining maturity (the lifetime horizon), days past due and flags (object or JSON).
/// @param scenarios - Uniquely named `EclScenario`s with exact decimal weights summing to one; every positive-weight scenario needs a `[timeYears, cumulativePd]` schedule from `(0, 0)` covering `min(maturity, forecast_horizon_years)`. May be empty under `"warm"`.
/// @param config - Complete `CeclConfig` policy (object or JSON); omit the whole argument or pass null to select the embedded Rust policy. Missing required fields in a supplied policy are rejected.
/// @returns `CeclResult`: the lifetime allowance in the exposure's currency units, the horizon in years and the methodology.
/// @throws Error with kind `validation` if an input is malformed, the config is invalid, the weights do not sum to one, a positive-weight scenario lacks a valid covering schedule, the exposure fails validation, or WARM is requested for a credit-impaired exposure.
#[wasm_bindgen(js_name = computeCecl, unchecked_return_type = "generated.statements_analytics.CeclResult")]
pub fn compute_cecl(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.Exposure | string")]
    exposure: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "readonly generated.statements_analytics.EclScenario[] | string"
    )]
    scenarios: JsValue,
    #[wasm_bindgen(
        unchecked_optional_param_type = "generated.statements_analytics.CeclConfig | string | null"
    )]
    config: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let exposure: ecl::Exposure = from_js_json(&exposure, "exposure")?;
    let scenarios: Vec<ecl::EclScenario> = from_js_json(&scenarios, "scenarios")?;
    let config: ecl::CeclConfig = match config.filter(|c| !c.is_null() && !c.is_undefined()) {
        Some(config) => from_js_json(&config, "config")?,
        None => ecl::CeclConfig::default(),
    };
    let result = ecl::compute_cecl(&exposure, &scenarios, &config).map_err(to_js_err)?;
    to_js_value(&result)
}

/// Measure Stage 3 allowance from an approved dated recovery.
///
/// @param exposure - Sourced carrying amount, reporting date, annual effective original interest rate and recovery day count.
/// @param recovery - Approved expected recovery cash and receipt date in the exposure currency.
/// @returns Dated recovery evidence, present value, signed shortfall and nonnegative allowance.
/// @throws If amounts, source, date, rate, day count or currency are invalid.
#[wasm_bindgen(js_name = computeImpairedEcl, unchecked_return_type = "generated.statements_analytics.ImpairedEclResult")]
pub fn compute_impaired_ecl(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.ImpairedExposure | string"
    )]
    exposure: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.RecoveryEvidence | string"
    )]
    recovery: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &ecl::compute_impaired_ecl(
            &from_js_json(&exposure, "exposure")?,
            &from_js_json(&recovery, "recovery")?,
        )
        .map_err(to_js_err)?,
    )
}

/// Export one credit-impaired allowance and its dated recovery bridge.
/// @param result - Result produced by `computeImpairedEcl`, as an object or JSON string.
/// @returns One-row table with exposure and recovery provenance, ISO dates, the year fraction and discount factor, and exact decimal strings for money and the annual effective rate. All money shares the stated currency.
/// @throws If the result cannot be decoded or its money fields use mixed currencies.
#[wasm_bindgen(js_name = impairedEclResultTable, unchecked_return_type = "TableEnvelope")]
pub fn impaired_ecl_result_table(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.ImpairedEclResult | string"
    )]
    result: JsValue,
) -> Result<JsValue, JsValue> {
    let result: ecl::ImpairedEclResult = from_js_json(&result, "result")?;
    let table = result.to_table().map_err(to_js_err)?;
    crate::utils::to_js_table_numeric(&table)
}

/// Tabulate a weighted ECL result: one row per elected scenario, in caller order.
///
/// Free-function twin of Python `WeightedEclResult.to_scenarios_table` (Rust `WeightedEclResult::to_scenarios_table`).
/// @param result - `WeightedEclResult` returned by `computeEcl` or `computeEclWeighted` (object or JSON).
/// @returns `TableEnvelope` with columns `scenario`, `weight` (decimal), `lgd_override`, `status` (`measured`, `zero_weight` or `unavailable`), `ecl` (the scenario alone, null unless measured), `weighted_allowance` (its contribution) and `reason`.
/// @throws Error if `result` cannot be decoded or a weight is not a finite number.
#[wasm_bindgen(js_name = weightedEclResultScenariosTable, unchecked_return_type = "TableEnvelope")]
pub fn weighted_ecl_result_scenarios_table(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.WeightedEclResult | string"
    )]
    result: JsValue,
) -> Result<JsValue, JsValue> {
    let result: ecl::WeightedEclResult = from_js_json(&result, "result")?;
    crate::utils::to_js_table_numeric(&result.to_scenarios_table().map_err(to_js_err)?)
}

/// Tabulate a weighted credit-impaired result: one row per recovery scenario, in caller order.
///
/// Free-function twin of Python `WeightedImpairedEclResult.to_arrow` / `to_pandas` (Rust `WeightedImpairedEclResult::to_table`).
/// @param result - `WeightedImpairedEclResult` returned by `computeImpairedEclWeighted` (object or JSON).
/// @returns `TableEnvelope` with columns `scenario`, `weight` (decimal), `status`, `recovery_date`, `recovery_amount`, `present_value_recovery`, `allowance`, `weighted_allowance` (exact decimal strings, null where not measured), `reason` and `currency`.
/// @throws Error if `result` cannot be decoded or a weight is not a finite number.
#[wasm_bindgen(js_name = weightedImpairedEclResultTable, unchecked_return_type = "TableEnvelope")]
pub fn weighted_impaired_ecl_result_table(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.WeightedImpairedEclResult | string"
    )]
    result: JsValue,
) -> Result<JsValue, JsValue> {
    let result: ecl::WeightedImpairedEclResult = from_js_json(&result, "result")?;
    crate::utils::to_js_table_numeric(&result.to_table().map_err(to_js_err)?)
}

/// Weight named credit-impaired recoveries on one dated carrying basis.
/// @param exposure - Common sourced carrying exposure, report date and original EIR convention.
/// @param scenarios - Unique named recovery scenarios with exact decimal string weights, summing to one.
/// @returns Dated same-currency allowance and every credit-impaired scenario outcome. The total is absent when any positive-weight recovery is unavailable.
/// @throws If the scenario IDs, weights or evidence are invalid, or if the monetary calculations overflow.
#[wasm_bindgen(js_name = computeImpairedEclWeighted, unchecked_return_type = "generated.statements_analytics.WeightedImpairedEclResult")]
pub fn compute_impaired_ecl_weighted(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.ImpairedExposure | string"
    )]
    exposure: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "readonly generated.statements_analytics.ImpairedEclScenario[] | string"
    )]
    scenarios: JsValue,
) -> Result<JsValue, JsValue> {
    let scenarios: Vec<ecl::ImpairedEclScenario> = from_js_json(&scenarios, "scenarios")?;
    to_js_value(
        &ecl::compute_impaired_ecl_weighted(&from_js_json(&exposure, "exposure")?, &scenarios)
            .map_err(to_js_err)?,
    )
}

/// Return the probability-weighted allowance contribution of a single ECL scenario outcome.
///
/// Returns the measured weighted allowance when the scenario was measured, `0`
/// for an exact zero-weight scenario, and `undefined` when a positive-weight
/// scenario's measurement evidence was unavailable.
///
/// @param outcome - Scenario outcome record from `WeightedEclResult.scenario_breakdown` (object or JSON).
/// @returns Probability-weighted allowance in the exposure's currency units, or `undefined` when unavailable.
/// @throws If `outcome` cannot be decoded as `EclScenarioOutcome`.
#[wasm_bindgen(js_name = eclScenarioOutcomeWeightedAllowance)]
pub fn ecl_scenario_outcome_weighted_allowance(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.EclScenarioOutcome | string"
    )]
    outcome: JsValue,
) -> Result<Option<f64>, JsValue> {
    let outcome: ecl::EclScenarioOutcome = from_js_json(&outcome, "outcome")?;
    Ok(outcome.weighted_allowance())
}
