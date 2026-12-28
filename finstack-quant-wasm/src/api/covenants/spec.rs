//! Covenant definitions: constructors and modifiers over wire values.
//!
//! `CovenantType`, `CovenantConsequence`, `Covenant`, `CovenantSpec` and
//! `ThresholdSchedule` cross the boundary as the plain objects their serde
//! contracts describe, typed by the generated `covenants` TypeScript
//! declarations. The Rust constructors and methods are free functions here.

use crate::utils::input::{js_bool, js_int, js_string, json_text};
use crate::utils::to_js_value;
use crate::utils::wire::{js_date, js_wire};
use finstack_quant_core::dates::Tenor;
use finstack_quant_covenants::{
    Covenant, CovenantScope, CovenantSpec, CovenantType, ThresholdSchedule,
};
use wasm_bindgen::prelude::*;

// --- Covenant ----------------------------------------------------------------

/// Create a covenant with all operative agreement terms stated explicitly.
///
/// Mirrors Rust `Covenant::new` (the Python `Covenant(...)` constructor). No
/// scope, cadence, activation flag, or cure period is defaulted.
///
/// @param covenantType - `CovenantType` wire value, for example `{ kind: "max_debt_to_ebitda", threshold: 4.5 }`.
/// @param label - Non-blank instance label used as the report, waiver, and history key.
/// @param scope - `"maintenance"` or `"incurrence"`.
/// @param testFrequency - Agreement test cadence (`Tenor` wire object, e.g. `{ count: 3, unit: "months" }`).
/// @param isActive - Whether the covenant is active in the agreement.
/// @param curePeriodDays - Explicit calendar-day cure window (`>= 0`), or `null` for no cure period.
/// @returns `Covenant` wire object.
/// @throws If an argument does not match its wire type (kind `invalid_type` or `validation`).
#[wasm_bindgen(js_name = covenantNew, unchecked_return_type = "generated.covenants.Covenant")]
pub fn covenant_new(
    #[wasm_bindgen(
        js_name = "covenantType",
        unchecked_param_type = "generated.covenants.CovenantType"
    )]
    covenant_type: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] label: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.covenants.CovenantScope")] scope: JsValue,
    #[wasm_bindgen(
        js_name = "testFrequency",
        unchecked_param_type = "generated.core.Tenor"
    )]
    test_frequency: JsValue,
    #[wasm_bindgen(js_name = "isActive", unchecked_param_type = "boolean")] is_active: JsValue,
    #[wasm_bindgen(js_name = "curePeriodDays", unchecked_param_type = "number | null")]
    cure_period_days: JsValue,
) -> Result<JsValue, JsValue> {
    let covenant_type = CovenantType::from_json(&json_text(&covenant_type, "covenantType")?)
        .map_err(crate::utils::to_js_err)?;
    let label = js_string(&label, "label")?;
    let scope = js_wire::<CovenantScope>(&scope, "scope")?;
    let test_frequency = js_wire::<Tenor>(&test_frequency, "testFrequency")?;
    let is_active = js_bool(&is_active, "isActive")?;
    let cure_period_days = if cure_period_days.is_null() {
        None
    } else {
        Some(js_int::<i32>(&cure_period_days, "curePeriodDays")?)
    };
    let covenant = Covenant::new(
        covenant_type,
        label,
        scope,
        test_frequency,
        is_active,
        cure_period_days,
    );
    covenant.validate().map_err(crate::utils::to_js_err)?;
    to_js_value(&covenant)
}

/// Render the covenant type as a human-readable condition.
///
/// Python exposes this text on the type and on covenants holding that type.
/// @param covenantType - Canonical covenant type with its threshold or requirement.
/// @returns The Rust display text, including the bound where present.
/// @throws If `covenantType` does not match the covenant wire type (kind `validation`).
#[wasm_bindgen(js_name = covenantTypeDescriptionText)]
pub fn covenant_type_description(
    #[wasm_bindgen(
        js_name = "covenantType",
        unchecked_param_type = "generated.covenants.CovenantType"
    )]
    covenant_type: JsValue,
) -> Result<String, JsValue> {
    Ok(
        CovenantType::from_json(&json_text(&covenant_type, "covenantType")?)
            .map_err(crate::utils::to_js_err)?
            .to_string(),
    )
}

/// Read the stable covenant identifier used by the Rust engine.
///
/// @param covenantType - Canonical covenant type whose variant selects the identifier.
/// @returns A stable identifier independent of thresholds or a covenant instance label.
/// @throws If `covenantType` does not match the covenant wire type (kind `validation`).
#[wasm_bindgen(js_name = covenantTypeId)]
pub fn covenant_type_id(
    #[wasm_bindgen(
        js_name = "covenantType",
        unchecked_param_type = "generated.covenants.CovenantType"
    )]
    covenant_type: JsValue,
) -> Result<String, JsValue> {
    Ok(
        CovenantType::from_json(&json_text(&covenant_type, "covenantType")?)
            .map_err(crate::utils::to_js_err)?
            .covenant_id()
            .to_string(),
    )
}

/// Read the comparison direction required by a monetary or ratio covenant.
///
/// @param covenantType - Canonical covenant type whose variant and test determine the comparison direction.
/// @returns `"at_most"`, `"at_least"`, or `null` for a covenant without a numeric bound.
/// @throws If `covenantType` does not match the covenant wire type (kind `validation`).
#[wasm_bindgen(js_name = covenantTypeBoundKind, unchecked_return_type = "generated.covenants.BoundKind | null")]
pub fn covenant_type_bound_kind(
    #[wasm_bindgen(
        js_name = "covenantType",
        unchecked_param_type = "generated.covenants.CovenantType"
    )]
    covenant_type: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &CovenantType::from_json(&json_text(&covenant_type, "covenantType")?)
            .map_err(crate::utils::to_js_err)?
            .bound_kind(),
    )
}

/// Read the typed bound configured by a financial, monetary, custom, or basket covenant.
///
/// @param covenantType - Covenant type as a tagged wire object. Ratios are
/// expressed in turns and monetary limits as exact `Money` or `Decimal` wire values.
/// @returns The configured `CovenantValue` (`number`, decimal `string`, or `Money` object), or
/// `null` for affirmative and negative qualitative covenants.
/// @throws If `covenantType` cannot be decoded or fails validation (kind `invalid_type` or `validation`).
#[wasm_bindgen(js_name = covenantTypeGetThreshold, unchecked_return_type = "generated.covenants.CovenantValue | null")]
pub fn covenant_type_get_threshold(
    #[wasm_bindgen(
        js_name = "covenantType",
        unchecked_param_type = "generated.covenants.CovenantType"
    )]
    covenant_type: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &CovenantType::from_json(&json_text(&covenant_type, "covenantType")?)
            .map_err(crate::utils::to_js_err)?
            .get_threshold(),
    )
}

// --- CovenantSpec / ThresholdSchedule ----------------------------------------------

/// Covenant specification for a numeric covenant with an explicit metric ID.
///
/// Mirrors Rust `CovenantSpec::with_metric`. Built-in leverage and coverage
/// ratios also require an explicit `denominator_metric_id` before evaluation.
///
/// @param covenant - `Covenant` wire object.
/// @param metricId - Exact identifier of the metric the covenant tests in the metric map.
/// @returns `CovenantSpec` wire object.
/// @throws If `covenant` is invalid (kind `validation`) or `metricId` is not a string (kind `invalid_type`).
#[wasm_bindgen(js_name = covenantSpecWithMetric, unchecked_return_type = "generated.covenants.CovenantSpec")]
pub fn covenant_spec_with_metric(
    #[wasm_bindgen(unchecked_param_type = "generated.covenants.Covenant")] covenant: JsValue,
    #[wasm_bindgen(js_name = "metricId", unchecked_param_type = "string")] metric_id: JsValue,
) -> Result<JsValue, JsValue> {
    let covenant =
        Covenant::from_json(&json_text(&covenant, "covenant")?).map_err(crate::utils::to_js_err)?;
    to_js_value(&CovenantSpec::with_metric(
        covenant,
        js_string(&metric_id, "metricId")?,
    ))
}

/// Covenant specification for a qualitative (`negative` or `affirmative`) covenant.
///
/// Mirrors Rust `CovenantSpec::qualitative` with no metric, denominator, or threshold schedule.
///
/// @param covenant - Qualitative `Covenant` wire object.
/// @returns `CovenantSpec` wire object.
/// @throws If `covenant` is invalid or fails validation (kind `validation`).
#[wasm_bindgen(js_name = covenantSpecQualitative, unchecked_return_type = "generated.covenants.CovenantSpec")]
pub fn covenant_spec_qualitative(
    #[wasm_bindgen(unchecked_param_type = "generated.covenants.Covenant")] covenant: JsValue,
) -> Result<JsValue, JsValue> {
    let covenant =
        Covenant::from_json(&json_text(&covenant, "covenant")?).map_err(crate::utils::to_js_err)?;
    let spec = CovenantSpec::qualitative(covenant);
    spec.validate().map_err(crate::utils::to_js_err)?;
    to_js_value(&spec)
}

/// Threshold in force on a test date.
///
/// @param schedule - `ThresholdSchedule` wire value: `[isoDate, CovenantValue]` pairs.
/// @param testDate - ISO-8601 covenant test date.
/// @returns The effective `CovenantValue` on or before `testDate`, or `null` when the schedule starts later.
/// @throws If `schedule` has invalid/mixed domains or repeats a date (kind `validation`), or `testDate` is not an ISO-8601 string (kind `invalid_type` or `validation`).
#[wasm_bindgen(js_name = thresholdScheduleThresholdFor, unchecked_return_type = "generated.covenants.CovenantValue | null")]
pub fn threshold_schedule_threshold_for(
    #[wasm_bindgen(unchecked_param_type = "generated.covenants.ThresholdSchedule")]
    schedule: JsValue,
    #[wasm_bindgen(js_name = "testDate", unchecked_param_type = "string")] test_date: JsValue,
) -> Result<JsValue, JsValue> {
    let schedule = ThresholdSchedule::from_json(&json_text(&schedule, "schedule")?)
        .map_err(crate::utils::to_js_err)?;
    to_js_value(&schedule.threshold_for(js_date(&test_date, "testDate")?))
}
