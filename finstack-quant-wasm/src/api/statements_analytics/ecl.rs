//! IFRS 9 staging and expected-credit-loss bindings.

use crate::utils::input::{from_js_json, js_f64, js_opt_f64};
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
/// @param originationPd - Lifetime probability of default at initial recognition as a decimal in `[0, 1]`.
/// @param config - Optional `StagingConfig` thresholds, backstops and curing rules; omitted uses the Rust defaults (object or JSON).
/// @returns `StageResult`: the assigned `stage`, the ordered `triggers` audit trail and whether the exposure `cured`.
///
/// # Errors
///
/// Throws with kind `validation` if an input is malformed or a PD, maturity
/// or threshold is non-finite or out of range, and kind `invalid_type` if a
/// PD is not a number.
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
/// @param bucketWidthYears - Integration bucket width in years (`0.25` = quarterly); omitted uses the Rust policy default.
/// @returns `WeightedEclResult`: the ECL in the exposure's currency units, the stage and the per-scenario bucket audit trail.
///
/// # Errors
///
/// Throws with kind `validation` if an input is malformed, `stage` is not a
/// stage name, the schedule violates the cumulative-PD invariants, or the
/// exposure fails validation.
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
        js_name = "bucketWidthYears",
        unchecked_optional_param_type = "number | null"
    )]
    bucket_width_years: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let exposure: ecl::Exposure = from_js_json(&exposure, "exposure")?;
    let pd_schedule: Vec<(f64, f64)> = from_js_json(&pd_schedule, "pdSchedule")?;
    let result = ecl::compute_ecl(
        &exposure,
        js_wire::<ecl::Stage>(&stage, "stage")?,
        pd_schedule,
        js_opt_f64(bucket_width_years.as_ref(), "bucketWidthYears")?,
    )
    .map_err(to_js_err)?;
    to_js_value(&result)
}

/// Measure ECL under named, jointly weighted macroeconomic scenarios.
/// @param exposure - Credit exposure whose allowance will be calculated.
/// @param scenarios - Unique scenario identifiers, exact decimal weights summing to one,
///   optional cumulative-PD schedules anchored at (0,0), and optional LGD fractions.
/// @param stage - Already resolved IFRS 9 impairment stage.
/// @param bucketWidthYears - Integration width in years, defaulting to the Rust policy.
/// @returns Scenario evidence and total allowance. The total is null if required evidence is unavailable.
/// @throws Validation error for invalid exposure, stage, scenario weights, or supplied PD or LGD data.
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
        js_name = "bucketWidthYears",
        unchecked_optional_param_type = "number | null"
    )]
    bucket_width_years: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let exposure: ecl::Exposure = from_js_json(&exposure, "exposure")?;
    let scenarios: Vec<ecl::EclScenario> = from_js_json(&scenarios, "scenarios")?;
    let result = ecl::compute_ecl_weighted(
        &exposure,
        js_wire::<ecl::Stage>(&stage, "stage")?,
        &scenarios,
        js_opt_f64(bucket_width_years.as_ref(), "bucketWidthYears")?,
    )
    .map_err(to_js_err)?;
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
