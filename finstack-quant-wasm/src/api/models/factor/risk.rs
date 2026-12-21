//! WASM bindings for product-independent factor risk: factor-level
//! (`decomposeFactors`) and position-level VaR / ES decomposition, risk
//! budgeting and stress attribution.
//!
//! Exposed through the `models.factor.risk` facade namespace.

use crate::utils::input::{
    from_js_json, js_f64, js_f64_matrix, js_f64_seq, js_opt_bool, js_string, js_string_seq,
};
use crate::utils::{to_js_err, to_js_value};

use finstack_quant_factor::risk::{
    PositionRiskBudget, PositionRiskDecomposition, PositionRiskRequest, PositionRiskSource,
};
use wasm_bindgen::prelude::*;

// Position-level VaR / ES decomposition and risk budgeting

/// Prepare parametric position risk inputs. The report validates dimensions and covariance.
/// @param weights - Signed weights or reporting-currency exposures in position order.
/// @param covariance - Square matrix of return covariances, one row per position.
/// @param computeIncremental - Whether to calculate leave-one-out VaR. Omission means false.
/// @returns A finite parametric source for a position risk request.
/// @throws TypeError for malformed arrays or a non-Boolean switch and FinstackError for invalid numeric inputs.
#[wasm_bindgen(js_name = positionRiskSourceParametric, unchecked_return_type = "generated.models.PositionRiskSource")]
pub fn position_risk_source_parametric(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] weights: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray[]")] covariance: JsValue,
    #[wasm_bindgen(
        js_name = "computeIncremental",
        unchecked_optional_param_type = "boolean"
    )]
    compute_incremental: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let source = PositionRiskSource::parametric(
        js_f64_seq(&weights, "weights")?,
        js_f64_matrix(&covariance, "covariance")?,
        js_opt_bool(compute_incremental.as_ref(), "computeIncremental")?.unwrap_or_default(),
    )
    .map_err(to_js_err)?;
    to_js_value(&source)
}

/// Prepare a historical source. The report checks matrix dimensions and tail coverage.
/// @param pnls - Signed reporting-currency scenario P&Ls, one row per position.
/// @param scenarioIds - Optional nonblank label per scenario column (for example its date), in the column order of `pnls`; the stress attribution carries it onto each tail scenario as `scenario_id`. Omit to identify tail scenarios by index only.
/// @returns The historical position risk source with finite observations.
/// @throws TypeError for malformed inputs and FinstackError for invalid numeric observations, a blank label, or a label count that differs from the scenario count.
#[wasm_bindgen(js_name = positionRiskSourceHistorical, unchecked_return_type = "generated.models.PositionRiskSource")]
pub fn position_risk_source_historical(
    #[wasm_bindgen(unchecked_param_type = "NumericArray[]")] pnls: JsValue,
    #[wasm_bindgen(js_name = scenarioIds, unchecked_optional_param_type = "readonly string[]")]
    scenario_ids: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let scenario_ids =
        crate::utils::input::js_opt_string_seq(scenario_ids.as_ref(), "scenarioIds")?;
    let source = PositionRiskSource::historical(js_f64_matrix(&pnls, "pnls")?, scenario_ids)
        .map_err(to_js_err)?;
    to_js_value(&source)
}

/// Set target shares and the breach ratio for a risk report.
/// @param targets - Fractions of portfolio VaR in position order, summing to one for a nonempty book.
/// @param utilizationThreshold - Positive actual-to-target ratio above which to flag a breach.
/// @returns A finite risk budget. The report checks the economic constraints.
/// @throws TypeError for malformed inputs and FinstackError for invalid numeric values.
#[wasm_bindgen(js_name = positionRiskBudget, unchecked_return_type = "generated.models.PositionRiskBudget")]
pub fn position_risk_budget(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] targets: JsValue,
    #[wasm_bindgen(js_name = "utilizationThreshold", unchecked_param_type = "number")]
    utilization_threshold: JsValue,
) -> Result<JsValue, JsValue> {
    let budget = PositionRiskBudget::new(
        js_f64_seq(&targets, "targets")?,
        js_f64(&utilization_threshold, "utilizationThreshold")?,
    )
    .map_err(to_js_err)?;
    to_js_value(&budget)
}

/// Prepare an explicit position allocation request for positionRiskReport.
/// @param positionIds - Unique nonblank position identifiers in source row order.
/// @param source - Parametric covariance or historical scenario P&Ls in the same order.
/// @param confidence - One-sided loss confidence as a decimal strictly between 0.5 and 1.
/// @param budget - Optional target shares with an explicit breach threshold. Omission skips the budget.
/// @returns A finite report request. The report checks dimensions, confidence and budget constraints.
/// @throws TypeError for malformed arguments and FinstackError for blank or duplicate identifiers, an invalid source, budget or numeric input.
#[wasm_bindgen(js_name = positionRiskRequest, unchecked_return_type = "PositionRiskRequest")]
pub fn position_risk_request(
    #[wasm_bindgen(js_name = "positionIds", unchecked_param_type = "string[]")]
    position_ids: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.models.PositionRiskSource")] source: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] confidence: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "generated.models.PositionRiskBudget")]
    budget: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let request = PositionRiskRequest::new(
        js_string_seq(&position_ids, "positionIds")?,
        from_js_json(&source, "source")?,
        js_f64(&confidence, "confidence")?,
        budget
            .as_ref()
            .map(|value| from_js_json(value, "budget"))
            .transpose()?,
    )
    .map_err(to_js_err)?;
    to_js_value(&request)
}

/// Decompose position VaR/ES from a parametric or historical source, with an
/// optional risk budget and, for scenario P&L, the tail stress attribution.
///
/// Returns the canonical `PositionRiskReport` (the object Python's
/// `position_risk_report` returns): `decomposition` (portfolio and
/// per-position VaR/ES, losses negative), `budget` (`null` without a budget)
/// and `stress` (`null` for a parametric source).
///
/// # Arguments
///
/// * `request` - `PositionRiskRequest` object or JSON text: `position_ids`, a
///   required `confidence` (decimal in `(0.5, 1)`), a `source`
///   tagged by `kind` (`{kind: "parametric", weights, covariance,
///   compute_incremental}` with exposures in portfolio currency, an `n x n`
///   covariance in position order and incremental VaR off by default, or
///   `{kind: "historical", pnls}` with one row of scenario P&L per position,
///   losses negative) and an optional `budget` (`{targets,
///   utilization_threshold}`, target VaR shares in position order summing to
///   ~1).
///
/// # Errors
///
/// Throws a `validation` error for a malformed request, an unknown field or
/// kind, blank or duplicate position identifiers, inconsistent dimensions, an invalid
/// covariance, too few scenarios for the tail, a confidence outside
/// `(0.5, 1)` or a malformed budget; `invalid_type` for a non-finite number.
/// @param request - `PositionRiskRequest` object or JSON text: `position_ids`, a required `confidence` (decimal in `(0.5, 1)`), a `source` tagged by `kind` (`{kind: "parametric", weights, covariance, compute_incremental}` with exposures in portfolio currency, an `n x n` covariance in position order and incremental VaR off by default, or `{kind: "historical", pnls}` with one row of scenario P&L per position, losses negative) and an optional `budget` (`{targets, utilization_threshold}`, target VaR shares in position order summing to ~1).
/// @returns `decomposition` (portfolio and per-position VaR/ES, losses negative), `budget` (`null` without a budget) and `stress` (`null` for a parametric source).
#[wasm_bindgen(js_name = positionRiskReport, unchecked_return_type = "PositionRiskReport")]
pub fn position_risk_report(
    #[wasm_bindgen(unchecked_param_type = "PositionRiskRequest | string")] request: JsValue,
) -> Result<JsValue, JsValue> {
    let request: finstack_quant_factor::risk::PositionRiskRequest =
        from_js_json(&request, "request")?;
    let report = finstack_quant_factor::risk::position_risk_report(&request).map_err(to_js_err)?;
    let js = crate::utils::to_js_value(&report)?;
    if report.budget.is_some() {
        let budget = js_sys::Reflect::get(&js, &JsValue::from("budget"))?;
        restore_budget_non_finite(&budget)?;
    }
    Ok(js)
}

fn restore_budget_non_finite(budget_js: &JsValue) -> Result<(), JsValue> {
    let positions = js_sys::Reflect::get(budget_js, &JsValue::from("positions"))?;
    crate::utils::restore_non_finite_rows::<finstack_quant_factor::risk::PositionBudgetEntry>(
        &positions,
    )
}

/// Evaluate a per-position risk budget against actual component VaRs.
///
/// Returns the canonical `RiskBudgetResult` (the object Python's
/// `evaluate_risk_budget` returns): per-position `positions` rows,
/// `total_overbudget` and `has_breach`. Validation (array-length agreement,
/// unique nonblank position identifiers and finite controls) is shared with Python.
/// @param positionIds - Position identifiers, one per budget row.
/// @param actualVar - Actual component VaR per position, in portfolio currency (loss-signed as the engine reports it).
/// @param targetVarShare - Target share of portfolio VaR per position; non-empty targets must sum to one.
/// @param portfolioVar - Total portfolio VaR used to convert risk-budget shares into absolute amounts.
/// @param utilizationThreshold - Positive actual-to-target risk ratio above which to flag a budget breach.
///
/// # Errors
///
/// Throws a `TypeError` if an argument has the wrong JavaScript type, and a
/// `validation` error if actual or target arrays do not match the identifier
/// count, a position ID is blank or duplicated, target shares are non-finite or outside
/// [0, 1], non-empty target shares do not sum to one within 0.05, risk inputs
/// are non-finite, the utilization threshold is non-finite or non-positive, or
/// nonzero component risk is paired with zero `portfolioVar`.
/// @returns The canonical `RiskBudgetResult` with per-position utilization, excess and threshold breach status.
#[wasm_bindgen(js_name = evaluateRiskBudget, unchecked_return_type = "RiskBudgetResult")]
pub fn evaluate_risk_budget(
    #[wasm_bindgen(js_name = "positionIds", unchecked_param_type = "string[]")]
    position_ids: JsValue,
    #[wasm_bindgen(js_name = "actualVar", unchecked_param_type = "NumericArray")]
    actual_var: JsValue,
    #[wasm_bindgen(js_name = "targetVarShare", unchecked_param_type = "NumericArray")]
    target_var_share: JsValue,
    #[wasm_bindgen(js_name = "portfolioVar", unchecked_param_type = "number")]
    portfolio_var: JsValue,
    #[wasm_bindgen(js_name = "utilizationThreshold", unchecked_param_type = "number")]
    utilization_threshold: JsValue,
) -> Result<JsValue, JsValue> {
    let portfolio_var = js_f64(&portfolio_var, "portfolioVar")?;
    let utilization_threshold = js_f64(&utilization_threshold, "utilizationThreshold")?;
    use finstack_quant_factor::risk::evaluate_risk_budget as eval_risk_budget;
    let ids = js_string_seq(&position_ids, "positionIds")?;
    let actual_var = js_f64_seq(&actual_var, "actualVar")?;
    let target_var_share = js_f64_seq(&target_var_share, "targetVarShare")?;

    let result = eval_risk_budget(
        ids,
        &actual_var,
        &target_var_share,
        portfolio_var,
        utilization_threshold,
    )
    .map_err(to_js_err)?;
    let js = crate::utils::to_js_value(&result)?;
    restore_budget_non_finite(&js)?;
    Ok(js)
}

/// Evaluate a risk budget against a position risk decomposition.
///
/// Twin of Python `evaluate_risk_budget_from_decomposition` (Rust
/// `evaluate_risk_budget_from_decomposition`): reads each position's component
/// VaR and the portfolio VaR from `decomp`. Rows keep the decomposition's order.
/// @param decomp - `PositionRiskDecomposition` object or JSON, such as a `positionRiskReport` result's `decomposition`.
/// @param targetVarShare - Target fraction of portfolio VaR in `[0, 1]` per position, aligned with `decomp.var_contributions`; non-empty targets must sum to one within 0.05.
/// @param utilizationThreshold - Positive actual-to-target ratio above which to flag a budget breach.
/// @returns The `RiskBudgetResult` with each position's threshold breach status, total excess and aggregate breach flag.
///
/// # Errors
///
/// Throws a `TypeError` if an argument has the wrong JavaScript type, and a
/// `validation` error if `decomp` is malformed, `targetVarShare` does not have one
/// entry per position, targets are non-finite, outside [0, 1] or do not sum to
/// one, the threshold is non-positive, or nonzero component VaR is paired with
/// zero portfolio VaR.
#[wasm_bindgen(js_name = evaluateRiskBudgetFromDecomposition, unchecked_return_type = "RiskBudgetResult")]
pub fn evaluate_risk_budget_from_decomposition(
    #[wasm_bindgen(unchecked_param_type = "PositionRiskDecomposition | string")] decomp: JsValue,
    #[wasm_bindgen(js_name = "targetVarShare", unchecked_param_type = "NumericArray")]
    target_var_share: JsValue,
    #[wasm_bindgen(js_name = "utilizationThreshold", unchecked_param_type = "number")]
    utilization_threshold: JsValue,
) -> Result<JsValue, JsValue> {
    let decomp: PositionRiskDecomposition = from_js_json(&decomp, "decomp")?;
    let target_var_share = js_f64_seq(&target_var_share, "targetVarShare")?;
    let utilization_threshold = js_f64(&utilization_threshold, "utilizationThreshold")?;
    let result = finstack_quant_factor::risk::evaluate_risk_budget_from_decomposition(
        &decomp,
        &target_var_share,
        utilization_threshold,
    )
    .map_err(to_js_err)?;
    let js = crate::utils::to_js_value(&result)?;
    restore_budget_non_finite(&js)?;
    Ok(js)
}

// Stress attribution and lookups

/// Attribute the portfolio loss in tail scenarios to positions.
///
/// Returns the canonical `StressAttribution` (the object Python's
/// `build_stress_attribution` returns): the VaR threshold, the tail scenarios
/// and each position's average tail P&L and share of the tail loss.
/// @param positionIds - Unique nonblank position identifiers, one per row of `positionPnls`.
/// @param positionPnls - Position-major P&L matrix as nested rows: one row per position, one column per scenario, in reporting-currency amounts.
/// @param confidence - Required decimal tail confidence in `(0.5, 1)`.
/// @returns Stress attribution with tail_mass in observations and each scenario weight, sharing fractional mass equally across boundary ties.
///
/// # Errors
///
/// Throws a `TypeError` if an argument has the wrong JavaScript type, and a
/// `validation` error if position IDs repeat, dimensions disagree, a P&L is non-finite,
/// `confidence` is outside `(0.5, 1)`, or a nonempty book has less than two observations of tail mass.
#[wasm_bindgen(js_name = buildStressAttribution, unchecked_return_type = "generated.models.StressAttribution")]
pub fn build_stress_attribution(
    #[wasm_bindgen(js_name = "positionIds", unchecked_param_type = "string[]")]
    position_ids: JsValue,
    #[wasm_bindgen(js_name = "positionPnls", unchecked_param_type = "NumericArray[]")]
    position_pnls: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] confidence: JsValue,
) -> Result<JsValue, JsValue> {
    use finstack_quant_factor::risk::{build_stress_attribution, flatten_position_pnls};
    let ids = js_string_seq(&position_ids, "positionIds")?;
    let position_pnls = js_f64_matrix(&position_pnls, "positionPnls")?;
    let confidence = js_f64(&confidence, "confidence")?;
    let (flat, n_scenarios) =
        flatten_position_pnls(&position_pnls, ids.len()).map_err(to_js_err)?;
    let result =
        build_stress_attribution(&ids, &flat, n_scenarios, confidence).map_err(to_js_err)?;
    to_js_value(&result)
}

/// One position's component VaR from a position risk decomposition.
/// @param decomp - `PositionRiskDecomposition` object or JSON, such as a `positionRiskReport` result's `decomposition`.
/// @param positionId - Position identifier exactly as it appears in the decomposition.
/// @returns The position's Euler-allocated component VaR (losses negative).
///
/// # Errors
///
/// Throws a `validation` error if `decomp` is malformed, and a `not_found`
/// error if the position is absent, or a validation error for blank, duplicate or mismatched identifiers.
#[wasm_bindgen(js_name = positionComponentVar)]
pub fn position_component_var(
    #[wasm_bindgen(unchecked_param_type = "PositionRiskDecomposition | string")] decomp: JsValue,
    #[wasm_bindgen(js_name = "positionId", unchecked_param_type = "string")] position_id: JsValue,
) -> Result<f64, JsValue> {
    let decomp: PositionRiskDecomposition = from_js_json(&decomp, "decomp")?;
    let position_id = js_string(&position_id, "positionId")?;
    decomp.component_var(&position_id).map_err(to_js_err)
}

// Factor-level risk decomposition

/// Decompose portfolio risk into factor and position contributions.
///
/// Uses the parametric (covariance-based) Euler decomposition.  Accepts
/// the canonical sensitivity-matrix wire object (the output of
/// `portfolio.computeFactorSensitivities`, or the Python `SensitivityMatrix.to_json`),
/// a `FactorCovarianceMatrix` JSON, and an optional `RiskMeasure` JSON.
///
/// Returns a structured object with `total_risk`, `measure`, `residual_risk`,
/// `factor_contributions` (array), `position_factor_contributions` (array),
/// and `position_residual_contributions` (array; empty for the parametric
/// decomposer — populated only by credit-aware position decomposers).
///
/// `measure` is the risk measure in its canonical serde form, the same shape
/// as the `riskMeasure` input: `"variance"` or `"volatility"`, or an
/// object carrying `confidence` for `var` / `expected_shortfall`. The Python
/// `RiskDecomposition.measure` getter returns the same value.
/// @param sensitivities - Structured sensitivity matrix as returned by `computeFactorSensitivities`, or its JSON text. Rows follow position order and columns follow factor order.
/// @param covariance - Factor covariance matrix or its JSON text. Factor identifiers and their order must match sensitivities.
/// @param riskMeasure - `RiskMeasure` wire value selecting the decomposition metric: `"variance"`, `"volatility"`, an object such as `{ var: { confidence: 0.99 } }`, or the same value as JSON text; omit for `"variance"`.
///
/// # Errors
///
/// Throws a JavaScript exception (`kind` `validation`) if any JSON input is
/// malformed or has unknown keys; `base_currency` is not an ISO-4217 code; the
/// sensitivity rows do not match `position_ids` / `factor_ids`; sensitivity and
/// covariance factor axes disagree; the covariance matrix or risk measure is
/// invalid; or decomposition produces invalid variance or another non-finite
/// value.
/// @returns Returns a structured `RiskDecomposition` object.
#[wasm_bindgen(js_name = decomposeFactors, unchecked_return_type = "RiskDecomposition")]
pub fn decompose_factors(
    #[wasm_bindgen(unchecked_param_type = "generated.portfolio.SensitivityMatrixJson | string")]
    sensitivities: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.models.FactorCovarianceMatrix | string")]
    covariance: JsValue,
    #[wasm_bindgen(
        js_name = "riskMeasure",
        unchecked_optional_param_type = "generated.models.RiskMeasure | string | null"
    )]
    risk_measure: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let wire: finstack_quant_portfolio::sensitivity::SensitivityMatrixJson =
        from_js_json(&sensitivities, "sensitivities")?;
    let matrix = finstack_quant_factor::SensitivityMatrix::try_from(wire).map_err(to_js_err)?;
    let covariance: finstack_quant_factor::FactorCovarianceMatrix =
        from_js_json(&covariance, "covariance")?;
    // `js_opt_wire`: the unit variants are bare wire strings (`"variance"`),
    // which are not JSON text.
    let measure: finstack_quant_factor::RiskMeasure =
        crate::utils::wire::js_opt_wire(risk_measure.as_ref(), "riskMeasure")?.unwrap_or_default();
    let result = finstack_quant_factor::risk::decompose_factors(&matrix, &covariance, &measure)
        .map_err(to_js_err)?;
    to_js_value(&result)
}

/// Create a parametric value at risk measure for signed factor P&L.
/// @param confidence - One-sided loss confidence strictly between 0.5 and 1.
/// @returns The tagged RiskMeasure literal with its validated confidence.
/// @throws TypeError for mistyped input and FinstackError for invalid confidence.
#[wasm_bindgen(js_name = riskMeasureVar, unchecked_return_type = "generated.models.RiskMeasure")]
pub fn risk_measure_var(
    #[wasm_bindgen(unchecked_param_type = "number")] confidence: JsValue,
) -> Result<JsValue, JsValue> {
    let confidence = crate::utils::input::js_f64(&confidence, "confidence")?;
    let measure = finstack_quant_factor::RiskMeasure::var(confidence).map_err(to_js_err)?;
    crate::utils::to_js_value(&measure)
}

/// Create a parametric expected shortfall measure for signed factor P&L.
/// @param confidence - One-sided loss confidence strictly between 0.5 and 1.
/// @returns The tagged RiskMeasure literal with its validated confidence.
/// @throws TypeError for mistyped input and FinstackError for invalid confidence.
#[wasm_bindgen(js_name = riskMeasureExpectedShortfall, unchecked_return_type = "generated.models.RiskMeasure")]
pub fn risk_measure_expected_shortfall(
    #[wasm_bindgen(unchecked_param_type = "number")] confidence: JsValue,
) -> Result<JsValue, JsValue> {
    let confidence = crate::utils::input::js_f64(&confidence, "confidence")?;
    let measure =
        finstack_quant_factor::RiskMeasure::expected_shortfall(confidence).map_err(to_js_err)?;
    crate::utils::to_js_value(&measure)
}
