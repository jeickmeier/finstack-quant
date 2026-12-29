//! Covenant evaluation and breach forecasting over evaluated statement results.

use crate::api::covenants::engine::JsCovenantEngine;
use crate::utils::input::from_js_json;
use crate::utils::{to_js_err, to_js_value};
use wasm_bindgen::prelude::*;

/// Assess the selected statement covenant tests on qualified reporting dates.
///
/// @param engine - Covenant engine holding effective terms, windows and waivers.
/// @param model - Statement model with source and publication dates.
/// @param results - Statement evaluation from the supplied model and selected publication cutoff.
/// @param spec - Exact covenant and period IDs, scope, cutoff and metric bindings.
/// @returns Qualified assess results with run provenance and per-period coverage.
/// @throws If inputs are malformed, provenance differs, or dates, scopes or bindings are invalid.
#[wasm_bindgen(js_name = assessStatementCovenants, unchecked_return_type = "generated.statements_analytics.StatementCovenantAssessment")]
pub fn assess_statement_covenants(
    engine: &JsCovenantEngine,
    #[wasm_bindgen(unchecked_param_type = "generated.statements.FinancialModelSpec | string")]
    model: JsValue,
    #[wasm_bindgen(unchecked_param_type = "StatementResult | string")] results: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.StatementCovenantSpec | string"
    )]
    spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &finstack_quant_statements_analytics::analysis::assess_statement_covenants(
            &engine.inner,
            &from_js_json(&model, "model")?,
            &from_js_json(&results, "results")?,
            &from_js_json(&spec, "spec")?,
        )
        .map_err(to_js_err)?,
    )
}

/// Forecast the selected statement covenant tests on qualified reporting dates.
///
/// @param engine - Covenant engine holding effective terms, windows and waivers.
/// @param model - Statement model with source and publication dates.
/// @param results - Statement evaluation from the supplied model and selected publication cutoff.
/// @param spec - Exact covenant and period IDs, scope, cutoff and metric bindings.
/// @param config - Forecast policy with explicit `scope`, `mode` (`deterministic`, `analytic`, or `monte_carlo`), and stochastic cutoff when applicable.
/// @returns Qualified forecast results containing resolved config, optional sampling metadata, optional reference date, coverage assessment, and sorted breaches.
/// @throws If inputs are malformed, provenance differs, actual periods are included, or dates, scopes, or bindings are invalid.
#[wasm_bindgen(js_name = forecastStatementCovenants, unchecked_return_type = "generated.statements_analytics.StatementCovenantForecast")]
pub fn forecast_statement_covenants(
    engine: &JsCovenantEngine,
    #[wasm_bindgen(unchecked_param_type = "generated.statements.FinancialModelSpec | string")]
    model: JsValue,
    #[wasm_bindgen(unchecked_param_type = "StatementResult | string")] results: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.StatementCovenantSpec | string"
    )]
    spec: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.covenants.CovenantForecastConfig | string")]
    config: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &finstack_quant_statements_analytics::analysis::forecast_statement_covenants(
            &engine.inner,
            &from_js_json(&model, "model")?,
            &from_js_json(&results, "results")?,
            &from_js_json(&spec, "spec")?,
            from_js_json(&config, "config")?,
        )
        .map_err(to_js_err)?,
    )
}

/// Export the StatementCovenantAssessment using the Rust table contract.
///
/// @param result - Qualified assessment from the elected statement run and provision terms.
/// @returns Ordered 10-column rows: `period`, `date`, `is_actual`, `covenant_id`, `outcome`, `passed`, `threshold`, `threshold_source`, `headroom_raw`, and `missing_metric`.
/// @throws If the result does not decode or its table is malformed (kind `validation`).
#[wasm_bindgen(js_name = statementCovenantAssessmentTable, unchecked_return_type = "TableEnvelope")]
pub fn statement_covenant_assessment_table(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.StatementCovenantAssessment | string"
    )]
    result: JsValue,
) -> Result<JsValue, JsValue> {
    let result: finstack_quant_statements_analytics::analysis::StatementCovenantAssessment =
        from_js_json(&result, "result")?;
    crate::utils::to_js_table_numeric(&result.to_table().map_err(to_js_err)?)
}

/// Export the StatementCovenantForecast using the Rust table contract.
///
/// @param result - Qualified forecast from the elected statement run and provision terms.
/// @returns Ordered predicted breaches with ISO dates and nullable headroom and observations.
/// @throws If the result does not decode or its table is malformed.
#[wasm_bindgen(js_name = statementCovenantForecastTable, unchecked_return_type = "TableEnvelope")]
pub fn statement_covenant_forecast_table(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.StatementCovenantForecast | string"
    )]
    result: JsValue,
) -> Result<JsValue, JsValue> {
    let result: finstack_quant_statements_analytics::analysis::StatementCovenantForecast =
        from_js_json(&result, "result")?;
    crate::utils::to_js_table_numeric(&result.to_table().map_err(to_js_err)?)
}

/// Compute per-period EBITDA cushions as decimal fractions, dollar EBITDA cushions, equity cures, and debt paydowns.
///
/// Twin of Python `compute_covenant_cushions` (Rust `compute_covenant_cushions`).
/// @param assessment - `StatementCovenantAssessment` returned by `assessStatementCovenants` (object or JSON).
/// @param results - Evaluated `StatementResult` (object or JSON) holding any monetary numerator/denominator nodes referenced in `bindings`.
/// @param bindings - Optional array of `CovenantCushionBinding` objects (`covenant_id`, optional `numerator_node`, optional `denominator_node`); omitted computes fractional cushions only.
/// @returns Array of `CovenantCushionRow` objects in period and covenant order.
/// @throws Error with kind `validation` if inputs are malformed, `bindings` duplicates a covenant ID, or bound nodes have mismatched currencies.
#[wasm_bindgen(
    js_name = computeCovenantCushions,
    unchecked_return_type = "generated.statements_analytics.CovenantCushionRow[]"
)]
pub fn compute_covenant_cushions(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.StatementCovenantAssessment | string"
    )]
    assessment: JsValue,
    #[wasm_bindgen(unchecked_param_type = "StatementResult | string")] results: JsValue,
    #[wasm_bindgen(
        unchecked_optional_param_type = "generated.statements_analytics.CovenantCushionBinding[] | string | null"
    )]
    bindings: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let assessment: finstack_quant_statements_analytics::analysis::StatementCovenantAssessment =
        from_js_json(&assessment, "assessment")?;
    let results: finstack_quant_statements::evaluator::StatementResult =
        from_js_json(&results, "results")?;
    let bindings: Vec<finstack_quant_statements_analytics::analysis::CovenantCushionBinding> =
        crate::utils::wire::js_opt_wire(bindings.as_ref(), "bindings")?.unwrap_or_default();
    let rows = finstack_quant_statements_analytics::analysis::compute_covenant_cushions(
        &assessment,
        &results,
        &bindings,
    )
    .map_err(to_js_err)?;
    to_js_value(&rows)
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct BridgeSide {
    assessment: finstack_quant_statements_analytics::analysis::StatementCovenantAssessment,
    results: finstack_quant_statements::evaluator::StatementResult,
    period: finstack_quant_core::dates::PeriodId,
}

impl BridgeSide {
    fn point(&self) -> finstack_quant_statements_analytics::analysis::CovenantBridgePoint<'_> {
        finstack_quant_statements_analytics::analysis::CovenantBridgePoint {
            assessment: &self.assessment,
            results: &self.results,
            period: self.period,
        }
    }
}

/// Split the change in one covenant ratio between two assessments.
///
/// Compare two quarters of one statement run, or one quarter as first filed and
/// as restated by running the statement at two publication cutoffs. With
/// numerator `n` and denominator `d`, the numerator effect is `(n1 - n0) / d0`,
/// the denominator effect is `n0 * (1/d1 - 1/d0)` and the interaction is
/// `(n1 - n0) * (1/d1 - 1/d0)`.
/// @param before - Earlier side: the assessment from `assessStatementCovenants`, the statement results behind it and the assessed period label, for example `2025Q3`.
/// @param after - Later side in the same form.
/// @param binding - Covenant ID with both `numerator_node` and `denominator_node`, monetary nodes in one currency whose quotient is the tested ratio.
/// @returns Both tests with components, thresholds and headroom, and the change with its numerator, denominator and interaction effects in turns of the ratio. The effects sum to the change.
/// @throws Error with kind `validation` if an input is malformed, the two sides have different model IDs, a side has no numeric test, its results come from another run, a component is missing, currencies differ, a denominator is not positive or the bound nodes do not give the tested ratio.
#[wasm_bindgen(js_name = covenantBridge, unchecked_return_type = "generated.statements_analytics.CovenantBridge")]
pub fn covenant_bridge(
    #[wasm_bindgen(
        unchecked_param_type = "{ assessment: generated.statements_analytics.StatementCovenantAssessment; results: StatementResult; period: string }"
    )]
    before: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "{ assessment: generated.statements_analytics.StatementCovenantAssessment; results: StatementResult; period: string }"
    )]
    after: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.CovenantCushionBinding | string"
    )]
    binding: JsValue,
) -> Result<JsValue, JsValue> {
    let before: BridgeSide = from_js_json(&before, "before")?;
    let after: BridgeSide = from_js_json(&after, "after")?;
    let binding = from_js_json(&binding, "binding")?;
    let bridge = finstack_quant_statements_analytics::analysis::covenant_bridge(
        before.point(),
        after.point(),
        &binding,
    )
    .map_err(to_js_err)?;
    to_js_value(&bridge)
}

/// Export covenant cushion rows using the Rust `CovenantCushionRow::to_table` contract.
///
/// @param rows - Array of `CovenantCushionRow` objects returned by `computeCovenantCushions` (or JSON).
/// @returns `TableEnvelope` with period, date, covenant_id, passed, actual_value, threshold, ebitda_cushion_fraction, dollar cushion, cure, paydown, and currency columns.
/// @throws Error with kind `validation` if `rows` does not decode or table construction fails.
#[wasm_bindgen(js_name = covenantCushionsTable, unchecked_return_type = "TableEnvelope")]
pub fn covenant_cushions_table(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.CovenantCushionRow[] | string"
    )]
    rows: JsValue,
) -> Result<JsValue, JsValue> {
    let rows: Vec<finstack_quant_statements_analytics::analysis::CovenantCushionRow> =
        from_js_json(&rows, "rows")?;
    crate::utils::to_js_table_numeric(
        &finstack_quant_statements_analytics::analysis::CovenantCushionRow::to_table(&rows)
            .map_err(to_js_err)?,
    )
}
