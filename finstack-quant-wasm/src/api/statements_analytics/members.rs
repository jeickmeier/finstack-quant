//! Free-function twins of the Python analysis entry points and of the
//! methods on plain-object analysis types.

use crate::api::core::market_context::load_optional_market;
use crate::utils::input::{
    from_js_json, js_f64, js_f64_seq, js_set_object_prop, js_string, js_string_seq, js_uint,
};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_statements_analytics::analysis as fa;
use wasm_bindgen::prelude::*;

fn parse_periods(periods: &JsValue) -> Result<Vec<PeriodId>, JsValue> {
    js_string_seq(periods, "periods")?
        .iter()
        .map(|period| period.parse().map_err(to_js_err))
        .collect()
}

/// Run the corporate analysis pipeline: statements, optional DCF equity value and credit metrics.
///
/// Twin of Python `run_corporate_analysis` (Rust `run_corporate_analysis`).
/// @param model - Financial model (object or JSON), with an identified source snapshot for dated analysis.
/// @param options - Rust `CorporateAnalysisOptions` (object or JSON). Optional fields include `dcf` (complete dated request), `cut` (observation/valuation dates and currency, agreeing with `dcf.cut` when supplied), `credit` (explicit borrowing requests), and `check_suite` (including the non-finite check for DCF, credit, or capital structure).
/// @param market - Market prices, curves, fixings and FX (object or JSON). Requires a cut from the options or DCF request.
/// @returns Verified statement results, optional DCF equity valuation, and credit context reports keyed by borrowing.
/// @throws Error for malformed or duplicate requests, missing or conflicting cuts, unidentified source provenance, failed financial checks, missing nodes, or unavailable pricing inputs.
#[wasm_bindgen(js_name = runCorporateAnalysis, unchecked_return_type = "generated.statements_analytics.CorporateAnalysis")]
pub fn run_corporate_analysis(
    #[wasm_bindgen(unchecked_param_type = "JsonInput")] model: JsValue,
    #[wasm_bindgen(
        unchecked_optional_param_type = "generated.statements_analytics.CorporateAnalysisOptions | string | null"
    )]
    options: Option<JsValue>,
    #[wasm_bindgen(unchecked_optional_param_type = "JsonInput | null")] market: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let model = crate::api::statements::load_model(&model, "model")?;
    let options: fa::CorporateAnalysisOptions =
        crate::utils::wire::js_opt_wire(options.as_ref(), "options")?.unwrap_or_default();
    let market = load_optional_market(market.as_ref(), "market")?;
    to_js_value(&fa::run_corporate_analysis(model, options, market).map_err(to_js_err)?)
}

/// Variance between two evaluated scenarios of a scenario set.
///
/// Twin of Python and Rust `scenario_diff`.
/// @param results - Scenario map returned by `evaluateScenarioSet` (object or JSON).
/// @param baseline - Name of the baseline scenario.
/// @param comparison - Name of the comparison scenario.
/// @param metrics - Node identifiers to compare; at least one.
/// @param periods - Period identifiers to compare, e.g. `["2025Q1"]`; at least one.
/// @returns `ScenarioDiff`: the two scenario names and a `variance` report with one row per metric and period (absolute and fractional variance).
/// @throws Error with kind `validation` for malformed inputs, empty metrics or periods, unknown scenarios, or an invalid period identifier. Missing metrics in either scenario produce kind `not_found`.
#[wasm_bindgen(js_name = scenarioDiff, unchecked_return_type = "generated.statements_analytics.ScenarioDiff")]
pub fn scenario_diff(
    #[wasm_bindgen(unchecked_param_type = "ScenarioResults | string")] results: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] baseline: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] comparison: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string[]")] metrics: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string[]")] periods: JsValue,
) -> Result<JsValue, JsValue> {
    let results: fa::ScenarioResults = from_js_json(&results, "results")?;
    let diff = fa::scenario_diff(
        &results,
        &js_string(&baseline, "baseline")?,
        &js_string(&comparison, "comparison")?,
        &js_string_seq(&metrics, "metrics")?,
        &parse_periods(&periods)?,
    )
    .map_err(to_js_err)?;
    to_js_value(&diff)
}

/// Decompose a metric's variance between two results across named drivers.
///
/// Twin of Python `variance_bridge` (Rust
/// `variance_bridge`). Driver contributions are raw
/// deltas in driver units, not sensitivities of the target, so they need not
/// sum to the target variance; the gap is `unexplained`.
/// @param base - Baseline evaluated `StatementResult` (object or JSON).
/// @param comparison - Comparison evaluated `StatementResult` (object or JSON).
/// @param targetMetric - Node whose variance is explained.
/// @param period - Period identifier, e.g. `"2025Q4"`.
/// @param drivers - Node identifiers treated as explanatory drivers.
/// @param baselineLabel - Display label of the baseline column.
/// @param comparisonLabel - Display label of the comparison column.
/// @returns `BridgeChart`: baseline and comparison values, ordered driver `steps` and the `unexplained` residual.
///
/// # Errors
///
/// Throws with kind `validation` if an input is malformed or `period` does
/// not parse, and kind `not_found` if the target or a driver is missing from
/// either result at `period`.
#[wasm_bindgen(js_name = varianceBridge, unchecked_return_type = "generated.statements_analytics.BridgeChart")]
pub fn variance_bridge(
    #[wasm_bindgen(unchecked_param_type = "StatementResult | string")] base: JsValue,
    #[wasm_bindgen(unchecked_param_type = "StatementResult | string")] comparison: JsValue,
    #[wasm_bindgen(js_name = "targetMetric", unchecked_param_type = "string")]
    target_metric: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] period: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string[]")] drivers: JsValue,
    #[wasm_bindgen(js_name = "baselineLabel", unchecked_param_type = "string")]
    baseline_label: JsValue,
    #[wasm_bindgen(js_name = "comparisonLabel", unchecked_param_type = "string")] comparison_label: JsValue,
) -> Result<JsValue, JsValue> {
    let base: StatementResult = from_js_json(&base, "base")?;
    let comparison: StatementResult = from_js_json(&comparison, "comparison")?;
    let period: PeriodId = js_string(&period, "period")?.parse().map_err(to_js_err)?;
    let drivers = js_string_seq(&drivers, "drivers")?;
    let driver_refs: Vec<&str> = drivers.iter().map(String::as_str).collect();
    let chart = fa::variance_bridge(
        &base,
        &comparison,
        &js_string(&target_metric, "targetMetric")?,
        period,
        &driver_refs,
        &js_string(&baseline_label, "baselineLabel")?,
        &js_string(&comparison_label, "comparisonLabel")?,
    )
    .map_err(to_js_err)?;
    to_js_value(&chart)
}

/// P&L summary as a table: the requested line items across the requested periods.
///
/// Twin of Python `pl_summary_report(...).to_table()` (Rust
/// `PLSummaryReport::to_table`); `plSummaryReportText` is the formatted-text
/// twin of the same report.
/// @param results - Evaluated `StatementResult` (object or JSON).
/// @param lineItems - Node identifiers to report, in row order.
/// @param periods - Period identifiers to report, in column order, e.g. `["2025Q1", "2025Q2"]`.
/// @returns `TableEnvelope` with one row per `(line item, period)` in the result's own units; a missing value is `null`.
///
/// # Errors
///
/// Throws with kind `validation` if `results` is malformed, a period does not
/// parse, or the table cannot be built.
#[wasm_bindgen(js_name = plSummaryReport, unchecked_return_type = "TableEnvelope")]
pub fn pl_summary_report(
    #[wasm_bindgen(unchecked_param_type = "StatementResult | string")] results: JsValue,
    #[wasm_bindgen(js_name = "lineItems", unchecked_param_type = "string[]")] line_items: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string[]")] periods: JsValue,
) -> Result<JsValue, JsValue> {
    let results: StatementResult = from_js_json(&results, "results")?;
    let report = fa::PLSummaryReport::new(
        &results,
        js_string_seq(&line_items, "lineItems")?,
        parse_periods(&periods)?,
    );
    crate::utils::to_js_table_numeric(&report.to_table().map_err(to_js_err)?)
}

/// Look up one metric of a company by name.
///
/// Free-function twin of Python `CompanyMetrics.get` (Rust
/// `CompanyMetrics::get`): a canonical named field first, then a custom metric.
/// @param companyMetrics - `CompanyMetrics` (object or JSON). Use percent for `yield_pct` (`5` means 5%) and basis points for `oas_bp`.
/// @param name - Canonical snake_case field (e.g. `"ebitda"`, `"leverage"`) or a key of `custom`.
/// @returns The metric value in its own units, or `undefined` when it is absent.
///
/// # Errors
///
/// Throws with kind `validation` if `companyMetrics` is malformed.
#[wasm_bindgen(js_name = companyMetricsGet)]
pub fn company_metrics_get(
    #[wasm_bindgen(
        js_name = "companyMetrics",
        unchecked_param_type = "generated.statements_analytics.CompanyMetrics | string"
    )]
    company_metrics: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] name: JsValue,
) -> Result<Option<f64>, JsValue> {
    let metrics: fa::CompanyMetrics = from_js_json(&company_metrics, "companyMetrics")?;
    Ok(metrics.get(&js_string(&name, "name")?))
}

/// Whether a company passes a peer filter.
///
/// Free-function twin of Python `PeerFilter.accepts` (Rust
/// `PeerFilter::accepts`).
/// @param filter - `PeerFilter`: sector, industry, country, rating, tag and market-cap criteria; an empty criterion accepts every company (object or JSON).
/// @param company - `CompanyMetrics` of the candidate (object or JSON).
/// @returns `true` when the company satisfies every populated criterion.
///
/// # Errors
///
/// Throws with kind `validation` if an input is malformed.
#[wasm_bindgen(js_name = peerFilterAccepts)]
pub fn peer_filter_accepts(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.PeerFilter | string")]
    filter: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.CompanyMetrics | string"
    )]
    company: JsValue,
) -> Result<bool, JsValue> {
    let filter: fa::PeerFilter = from_js_json(&filter, "filter")?;
    let company: fa::CompanyMetrics = from_js_json(&company, "company")?;
    Ok(filter.accepts(&company))
}

/// Build a peer set by filtering a universe of companies.
///
/// Free-function twin of Python `PeerSet.from_universe` (Rust
/// `PeerSet::from_universe`). The subject is never included among the peers.
/// @param subject - `CompanyMetrics` of the company being evaluated (object or JSON).
/// @param universe - Array of candidate `CompanyMetrics` (array or JSON).
/// @param filter - `PeerFilter` applied to the universe (object or JSON).
/// @param periodBasis - `"ltm"`, `"ntm"`, or `{custom: "<label>"}` for another basis such as `"FY2025E"`.
/// @returns `[peerSet, excludedCount]`: the `PeerSet` plain object (`subject`, the accepted `peers` and `period_basis`) and the number of universe members the filter dropped, a member with the subject's id not counted.
///
/// # Errors
///
/// Throws with kind `validation` if an input is malformed, `periodBasis` is
/// not a period basis, or a non-subject candidate ID is repeated.
#[wasm_bindgen(js_name = peerSetFromUniverse, unchecked_return_type = "[generated.statements_analytics.PeerSet, number]")]
pub fn peer_set_from_universe(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.CompanyMetrics | string"
    )]
    subject: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.CompanyMetrics[] | string"
    )]
    universe: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.PeerFilter | string")]
    filter: JsValue,
    #[wasm_bindgen(
        js_name = "periodBasis",
        unchecked_param_type = "generated.statements_analytics.PeriodBasis"
    )]
    period_basis: JsValue,
) -> Result<JsValue, JsValue> {
    let subject: fa::CompanyMetrics = from_js_json(&subject, "subject")?;
    let universe: Vec<fa::CompanyMetrics> = from_js_json(&universe, "universe")?;
    let filter: fa::PeerFilter = from_js_json(&filter, "filter")?;
    let period_basis: fa::PeriodBasis = crate::utils::wire::js_wire(&period_basis, "periodBasis")?;
    to_js_value(
        &fa::PeerSet::from_universe(subject, &universe, &filter, period_basis)
            .map_err(to_js_err)?,
    )
}

/// Statement result of one scenario.
///
/// Free-function twin of Python `ScenarioResults.get`.
/// @param results - Scenario map returned by `evaluateScenarioSet` (object or JSON).
/// @param name - Name of the scenario to read, as keyed in the scenario set (e.g. `"base"`).
/// @returns The scenario's `StatementResult` plain object, or `undefined` when no scenario has that name.
/// @throws Error with kind `validation` if `results` is malformed or `name` is not a string.
#[wasm_bindgen(js_name = scenarioResultsGet, unchecked_return_type = "StatementResult | undefined")]
pub fn scenario_results_get(
    #[wasm_bindgen(unchecked_param_type = "ScenarioResults | string")] results: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] name: JsValue,
) -> Result<JsValue, JsValue> {
    let results: fa::ScenarioResults = from_js_json(&results, "results")?;
    match results.get(&js_string(&name, "name")?) {
        Some(result) => to_js_value(result),
        None => Ok(JsValue::UNDEFINED),
    }
}

/// Inheritance lineage of a scenario, from the root parent to the scenario itself.
///
/// Free-function twin of Python `ScenarioSet.trace` (Rust `ScenarioSet::trace`).
/// @param scenarioSet - `ScenarioSet` (object or JSON).
/// @param scenario - Name of the scenario to trace.
/// @returns Scenario names from the outermost ancestor down to `scenario`.
///
/// # Errors
///
/// Throws with kind `validation` if `scenarioSet` is malformed, the scenario
/// or one of its parents is unknown, or the parent chain is cyclic.
#[wasm_bindgen(js_name = scenarioSetTrace, unchecked_return_type = "string[]")]
pub fn scenario_set_trace(
    #[wasm_bindgen(
        js_name = "scenarioSet",
        unchecked_param_type = "generated.statements_analytics.ScenarioSet | string"
    )]
    scenario_set: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] scenario: JsValue,
) -> Result<JsValue, JsValue> {
    let scenario_set: fa::ScenarioSet = from_js_json(&scenario_set, "scenarioSet")?;
    to_js_value(
        &scenario_set
            .trace(&js_string(&scenario, "scenario")?)
            .map_err(to_js_err)?,
    )
}

/// Value a parameter took in one sensitivity scenario.
///
/// Free-function twin of Python `SensitivityResult.get_parameter_value` (Rust
/// `SensitivityResult::get_parameter_value`).
/// @param result - `SensitivityResult` returned by `runSensitivity` (object or JSON).
/// @param scenarioIndex - Zero-based position of the scenario in `scenarios`.
/// @param parameter - Parameter key as `node_id@period_id`, e.g. `"revenue@2025Q1"`.
/// @returns The perturbed value in the node's own units, or `undefined` when the scenario did not vary that parameter.
///
/// # Errors
///
/// Throws with kind `validation` if `result` is malformed or `scenarioIndex`
/// is out of range, and kind `invalid_type` if `scenarioIndex` is not a
/// non-negative integer.
#[wasm_bindgen(js_name = sensitivityResultGetParameterValue)]
pub fn sensitivity_result_get_parameter_value(
    #[wasm_bindgen(unchecked_param_type = "SensitivityResult | string")] result: JsValue,
    #[wasm_bindgen(js_name = "scenarioIndex", unchecked_param_type = "number")]
    scenario_index: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] parameter: JsValue,
) -> Result<Option<f64>, JsValue> {
    let result: fa::SensitivityResult = from_js_json(&result, "result")?;
    result
        .get_parameter_value(
            js_uint(&scenario_index, "scenarioIndex")?,
            &js_string(&parameter, "parameter")?,
        )
        .map_err(to_js_err)
}

/// Evaluated node value in one sensitivity scenario.
///
/// Free-function twin of Python `SensitivityResult.get_value` (Rust
/// `SensitivityResult::get_value`).
/// @param result - `SensitivityResult` returned by `runSensitivity` (object or JSON).
/// @param scenarioIndex - Zero-based position of the scenario in `scenarios`.
/// @param nodeId - Node identifier to read.
/// @param period - Period identifier, e.g. `"2025Q1"`.
/// @returns The node value in its own units, or `undefined` when the node or period is absent from the scenario.
///
/// # Errors
///
/// Throws with kind `validation` if `result` is malformed, `period` does not
/// parse or `scenarioIndex` is out of range, kind `invalid_type` if
/// `scenarioIndex` is not a non-negative integer, and kind `not_found` if the
/// cell is present without a value (missing, masked or unavailable).
#[wasm_bindgen(js_name = sensitivityResultGetValue)]
pub fn sensitivity_result_get_value(
    #[wasm_bindgen(unchecked_param_type = "SensitivityResult | string")] result: JsValue,
    #[wasm_bindgen(js_name = "scenarioIndex", unchecked_param_type = "number")]
    scenario_index: JsValue,
    #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] period: JsValue,
) -> Result<Option<f64>, JsValue> {
    let result: fa::SensitivityResult = from_js_json(&result, "result")?;
    let period: PeriodId = js_string(&period, "period")?.parse().map_err(to_js_err)?;
    result
        .get_value(
            js_uint(&scenario_index, "scenarioIndex")?,
            &js_string(&node_id, "nodeId")?,
            &period,
        )
        .map_err(to_js_err)
}

/// Detailed text rendering of a formula explanation.
///
/// Free-function twin of Python `Explanation.to_text` (Rust
/// `Explanation::to_text`).
/// @param explanation - `Explanation` returned by `explainFormula`. Pass the JSON form (non-finite values as `"nan"`, `"inf"`, `"-inf"`) when a value is not finite; a plain object holding `NaN` is rejected at the boundary.
/// @returns Multi-line text: the node, period, final value, formula and each component with its value.
///
/// # Errors
///
/// Throws with kind `validation` if `explanation` is malformed.
#[wasm_bindgen(js_name = explanationToText)]
pub fn explanation_to_text(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.Explanation | string")]
    explanation: JsValue,
) -> Result<String, JsValue> {
    let explanation: fa::Explanation = from_js_json(&explanation, "explanation")?;
    Ok(explanation.to_text())
}

/// One-line summary of forecast accuracy metrics.
///
/// Free-function twin of Python `ForecastMetrics.summary` (Rust
/// `ForecastMetrics::summary`).
/// @param metrics - `ForecastMetrics` returned by `backtestForecast`. MAPE and sMAPE are percentages (`5` means 5%) or `null` when unavailable.
/// @returns Text such as `"MAE: 2.00, MAPE: 1.91% (eff_n=2), sMAPE: 1.91%, RMSE: 2.00 (n=2)"`.
///
/// # Errors
///
/// Throws with kind `validation` if `metrics` is malformed.
#[wasm_bindgen(js_name = forecastMetricsSummaryText)]
pub fn forecast_metrics_summary_text(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.ForecastMetrics | string"
    )]
    metrics: JsValue,
) -> Result<String, JsValue> {
    let metrics: fa::ForecastMetrics = from_js_json(&metrics, "metrics")?;
    Ok(metrics.summary())
}

/// Decode and validate a set of standalone DCF assumptions.
/// @param inputs - Named cashflow, terminal specification and WACC as an annual decimal rate.
/// @returns Validated assumptions in the canonical wire shape, with Rust defaults.
/// @throws If a field is malformed, the WACC is outside the supported range, or the cashflow node is empty.
#[wasm_bindgen(js_name = dcfInputs, unchecked_return_type = "generated.statements_analytics.DcfInputs")]
pub fn dcf_inputs(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.DcfInputs | string")]
    inputs: JsValue,
) -> Result<JsValue, JsValue> {
    let inputs: fa::DcfInputs = from_js_json(&inputs, "inputs")?;
    inputs.validate().map_err(to_js_err)?;
    to_js_value(&inputs)
}

/// Resolve optional DCF controls to their canonical settings.
/// @param options - DCF options object with optional bridge, timing and discount terms.
/// @returns Canonical DCF options with all Rust defaults applied.
/// @throws If any field is malformed or unknown.
#[wasm_bindgen(js_name = dcfOptions, unchecked_return_type = "generated.statements_analytics.DcfOptions")]
pub fn dcf_options(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.DcfOptions | string")]
    options: JsValue,
) -> Result<JsValue, JsValue> {
    let options: fa::DcfOptions = from_js_json(&options, "options")?;
    to_js_value(&options)
}

/// Value a company's named forecast cashflows on an explicit observation cutoff.
/// @param model - Identified model with publication dates and a reporting currency.
/// @param request - Statement valuation date and closed observation cutoff, WACC, authored terminal horizon and basis.
/// @param market - Optional market state for statements with linked capital-structure instruments.
/// @returns Enterprise and common-equity values with the exact period and terminal timing.
/// @throws If required statement evidence is missing, the currency is inconsistent, or the DCF assumptions cannot be valued.
#[wasm_bindgen(js_name = evaluateDcf, unchecked_return_type = "generated.statements_analytics.CorporateValuationResult")]
pub fn evaluate_dcf(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.FinancialModelSpec | string")]
    model: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.CorporateDcfRequest | string"
    )]
    request: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "JsonInput | null")] market: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let model = crate::api::statements::load_model(&model, "model")?;
    let request: fa::CorporateDcfRequest = from_js_json(&request, "request")?;
    let market = load_optional_market(market.as_ref(), "market")?;
    to_js_value(&fa::evaluate_dcf(&model, &request, market.as_ref()).map_err(to_js_err)?)
}

/// Value every scenario of a set with one corporate DCF request.
///
/// Twin of Python `evaluate_dcf_scenarios` (Rust `evaluate_dcf_scenarios`).
/// Each scenario is the base model with its merged overrides applied, valued
/// at the request's cut; a scenario with market shocks is valued on the
/// shocked market.
/// @param model - Identified model with publication dates and a reporting currency.
/// @param scenarioSet - `ScenarioSet` of named scenarios (object or JSON); must not be empty.
/// @param request - Valuation cut, WACC and terminal terms shared by every scenario.
/// @param market - Optional market state; required when a scenario carries market shocks.
/// @returns Map of scenario name to `CorporateValuationResult`, in set order.
/// @throws Error for an empty set, an invalid parent chain or market shock, market shocks without a market, or any scenario that `evaluateDcf` rejects.
#[wasm_bindgen(js_name = evaluateDcfScenarios, unchecked_return_type = "generated.statements_analytics.DcfScenarioResults")]
pub fn evaluate_dcf_scenarios(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.FinancialModelSpec | string")]
    model: JsValue,
    #[wasm_bindgen(
        js_name = "scenarioSet",
        unchecked_param_type = "generated.statements_analytics.ScenarioSet | string"
    )]
    scenario_set: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.CorporateDcfRequest | string"
    )]
    request: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "JsonInput | null")] market: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let model = crate::api::statements::load_model(&model, "model")?;
    let scenario_set: fa::ScenarioSet = from_js_json(&scenario_set, "scenarioSet")?;
    let request: fa::CorporateDcfRequest = from_js_json(&request, "request")?;
    let market = load_optional_market(market.as_ref(), "market")?;
    to_js_value(
        &fa::evaluate_dcf_scenarios(&model, &scenario_set, &request, market.as_ref())
            .map_err(to_js_err)?,
    )
}

/// Tabulate DCF scenario valuations: one row per scenario, in set order.
///
/// Free-function twin of Python `DcfScenarioResults.to_arrow` / `to_pandas` (Rust `DcfScenarioResults::to_table`).
/// @param results - Scenario map returned by `evaluateDcfScenarios` (object or JSON).
/// @returns `TableEnvelope` with columns `scenario`, `enterprise_value`, `terminal_value_pv`, `net_debt`, `other_equity_claims`, `valuation_discount`, `equity_value`, `equity_value_per_share` (null without shares), `wacc` and `currency`.
/// @throws Error if `results` does not match the `DcfScenarioResults` schema.
#[wasm_bindgen(js_name = dcfScenarioResultsTable, unchecked_return_type = "TableEnvelope")]
pub fn dcf_scenario_results_table(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.DcfScenarioResults | string"
    )]
    results: JsValue,
) -> Result<JsValue, JsValue> {
    let results: fa::DcfScenarioResults = from_js_json(&results, "results")?;
    crate::utils::to_js_table_numeric(&results.to_table().map_err(to_js_err)?)
}

/// Value a company and reprice its low and high DCF shocks in one native call.
///
/// @param model - Identified financial model with publication dates and a reporting currency.
/// @param request - Valuation date, closed observation cutoff, WACC, and authored terminal horizon and basis.
/// @param shocks - Positive independent decimal WACC and terminal-parameter shock distances, supplied as an object or JSON text.
/// @param market - Optional market state for linked capital-structure instruments.
/// @returns The baseline valuation and either the sensitivity report or its structured exception.
/// @throws Error if the model, request, or market cannot be loaded or the baseline cannot be priced. Shock input and pricing failures are returned in `sensitivity`.
#[wasm_bindgen(
    js_name = evaluateDcfWithSensitivity,
    unchecked_return_type = "{ valuation: generated.statements_analytics.CorporateValuationResult; sensitivity: { ok: true; value: generated.statements_analytics.DcfShockReport } | { ok: false; error: unknown } }"
)]
pub fn evaluate_dcf_with_sensitivity(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.FinancialModelSpec | string")]
    model: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.CorporateDcfRequest | string"
    )]
    request: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.DcfSensitivityShocks | string"
    )]
    shocks: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "JsonInput | null")] market: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let model = crate::api::statements::load_model(&model, "model")?;
    let request: fa::CorporateDcfRequest = from_js_json(&request, "request")?;
    let market = load_optional_market(market.as_ref(), "market")?;
    let (valuation, sensitivity) = match from_js_json(&shocks, "shocks") {
        Ok(shocks) => {
            let (valuation, sensitivity) =
                fa::evaluate_dcf_with_sensitivity(&model, &request, &shocks, market.as_ref())
                    .map_err(to_js_err)?;
            (valuation, sensitivity.map_err(to_js_err))
        }
        Err(error) => (
            fa::evaluate_dcf(&model, &request, market.as_ref()).map_err(to_js_err)?,
            Err(error),
        ),
    };

    let response = js_sys::Object::new();
    js_set_object_prop(&response, "valuation", &to_js_value(&valuation)?)?;
    let outcome = js_sys::Object::new();
    let (ok, key, value) = match sensitivity.and_then(|report| to_js_value(&report)) {
        Ok(report) => (true, "value", report),
        Err(error) => (false, "error", error),
    };
    js_set_object_prop(&outcome, "ok", &JsValue::from_bool(ok))?;
    js_set_object_prop(&outcome, key, &value)?;
    js_set_object_prop(&response, "sensitivity", &outcome)?;
    Ok(response.into())
}

/// Value a company using an already evaluated statement snapshot.
/// @param model - Unchanged model that produced the supplied results.
/// @param results - Verified statement result on the requested publication cutoff and effective valuation date.
/// @param request - Identified DCF assumptions, currency, date and terminal basis.
/// @returns Enterprise and common-equity values from the reused statement run.
/// @throws If the run identity or valuation cut differs from the request, or the DCF assumptions fail validation.
#[wasm_bindgen(js_name = evaluateDcfFromResults, unchecked_return_type = "generated.statements_analytics.CorporateValuationResult")]
pub fn evaluate_dcf_from_results(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.FinancialModelSpec | string")]
    model: JsValue,
    #[wasm_bindgen(unchecked_param_type = "StatementResult | string")] results: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.CorporateDcfRequest | string"
    )]
    request: JsValue,
) -> Result<JsValue, JsValue> {
    let model = crate::api::statements::load_model(&model, "model")?;
    let results: StatementResult = from_js_json(&results, "results")?;
    let request: fa::CorporateDcfRequest = from_js_json(&request, "request")?;
    to_js_value(&fa::evaluate_dcf_from_results(&model, &results, &request).map_err(to_js_err)?)
}

/// Validate a DCF goal-seek request.
/// @param spec - DCF input to solve (`terminal_growth`, `wacc` or `exit_multiple`), target output and value, absolute tolerances, iteration budget and optional search range.
/// @returns The canonical request; an omitted search range is `null` and selects the default range.
/// @throws If the target value does not fit the target, or a tolerance or the search range is invalid.
#[wasm_bindgen(js_name = dcfGoalSeekSpec, unchecked_return_type = "generated.statements_analytics.DcfGoalSeekSpec")]
pub fn dcf_goal_seek_spec(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.DcfGoalSeekSpec | string"
    )]
    spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: fa::DcfGoalSeekSpec = from_js_json(&spec, "spec")?;
    spec.validate().map_err(to_js_err)?;
    to_js_value(&spec)
}

/// Solve the terminal growth, WACC or exit multiple at which a DCF gives a target value.
///
/// Every other input of the request stays fixed, and the value the request gives
/// for the solved input is not used. The result comes from a fresh valuation at
/// the solved input.
/// @param model - Identified statement model with the forecast cash flow and a reporting currency.
/// @param request - Valuation cut, WACC, terminal method, equity bridge and share count held fixed.
/// @param spec - DCF input to solve, target enterprise value, equity value or equity value per share, absolute tolerances and optional search range. The default range is -10% up to WACC less 10 bp for growth (or the stable-growth ceiling or H-model high growth if lower), 10 bp above the larger of zero and stable growth up to 50% for WACC, and 0 to 100 turns for a multiple.
/// @param market - Optional market state for statements with linked capital-structure instruments.
/// @returns Solved input (decimal rate or turns), achieved output, residual, range searched, and the full valuation at the solution.
/// @throws If the terminal method does not use the input, the target currency differs, a per-share target has no `shares_outstanding`, the range leaves the valuation domain, or no value in the range gives the target (the message states the output at both ends).
#[wasm_bindgen(js_name = dcfGoalSeek, unchecked_return_type = "generated.statements_analytics.DcfGoalSeekResult")]
pub fn dcf_goal_seek(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.FinancialModelSpec | string")]
    model: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.CorporateDcfRequest | string"
    )]
    request: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.DcfGoalSeekSpec | string"
    )]
    spec: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "JsonInput | null")] market: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let model = crate::api::statements::load_model(&model, "model")?;
    let request: fa::CorporateDcfRequest = from_js_json(&request, "request")?;
    let spec: fa::DcfGoalSeekSpec = from_js_json(&spec, "spec")?;
    let market = load_optional_market(market.as_ref(), "market")?;
    to_js_value(&fa::dcf_goal_seek(&model, &request, &spec, market.as_ref()).map_err(to_js_err)?)
}

/// Validate a rectangular grid's ordered axes.
/// @param axes - Lists of unique, nonempty finite WACC rates and growth rates or exit multiples.
/// @returns Grid axes in their original ordering.
/// @throws If either axis is empty, repeats a level, or contains a non-finite level.
#[wasm_bindgen(js_name = dcfSensitivityGridSpec, unchecked_return_type = "generated.statements_analytics.DcfSensitivityGridSpec")]
pub fn dcf_sensitivity_grid_spec(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.DcfSensitivityGridSpec | string"
    )]
    axes: JsValue,
) -> Result<JsValue, JsValue> {
    let axes: fa::DcfSensitivityGridSpec = from_js_json(&axes, "axes")?;
    axes.validate().map_err(to_js_err)?;
    to_js_value(&axes)
}

/// Reprice independent low and high WACC and terminal shocks from an admitted statement run.
/// @param model - Unchanged model identified by the admitted statement result.
/// @param results - Statements at the requested valuation and information dates.
/// @param request - Baseline corporate DCF valuation assumptions.
/// @param shocks - Positive independent decimal shock distances in the elected parameter dimensions.
/// @returns Baseline enterprise value and signed deltas or unavailability for each requested endpoint.
/// @throws If the inputs or baseline are invalid, the shock dimensions disagree, or an admissible endpoint fails to price.
#[wasm_bindgen(js_name = dcfSensitivityOnResults, unchecked_return_type = "generated.statements_analytics.DcfShockReport")]
pub fn dcf_sensitivity_on_results(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.FinancialModelSpec | string")]
    model: JsValue,
    #[wasm_bindgen(unchecked_param_type = "StatementResult | string")] results: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.CorporateDcfRequest | string"
    )]
    request: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.DcfSensitivityShocks | string"
    )]
    shocks: JsValue,
) -> Result<JsValue, JsValue> {
    let model = crate::api::statements::load_model(&model, "model")?;
    let results: StatementResult = from_js_json(&results, "results")?;
    let request = from_js_json(&request, "request")?;
    let shocks = from_js_json(&shocks, "shocks")?;
    to_js_value(
        &fa::dcf_sensitivity_on_results(&model, &results, &request, &shocks).map_err(to_js_err)?,
    )
}

/// Export the requested low and high sensitivity endpoints in native ranked order.
/// @param report - DCF shock report with its baseline and signed changes in a single currency.
/// @returns Table with parameter, direction, requested level, status, enterprise value and signed change as floats in major units of the baseline currency (null when unavailable), and unavailability reason.
/// @throws Error if the report's typed fields cannot be decoded or its table cannot be serialized.
#[wasm_bindgen(js_name = dcfShockReportToTable, unchecked_return_type = "TableEnvelope")]
pub fn dcf_shock_report_to_table(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.DcfShockReport | string"
    )]
    report: JsValue,
) -> Result<JsValue, JsValue> {
    let report: fa::DcfShockReport = from_js_json(&report, "report")?;
    crate::utils::to_js_table_numeric(&report.to_table().map_err(to_js_err)?)
}

/// Reprice a rectangular grid of DCF assumptions on the same statement run.
/// @param model - Unchanged source statement model identified in the results.
/// @param results - Statement result at the requested cutoff and valuation date.
/// @param request - Corporate DCF inputs at the baseline WACC and terminal assumption.
/// @param axes - WACC decimal rates in row order and terminal rates or multiples in column order.
/// @returns Rectangular grid with same-currency values and reasons for unavailable endpoints.
/// @throws If the baseline or axes are invalid or pricing an admissible cell fails.
#[wasm_bindgen(js_name = dcfSensitivityGrid, unchecked_return_type = "generated.statements_analytics.DcfSensitivityGridResult")]
pub fn dcf_sensitivity_grid(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.FinancialModelSpec | string")]
    model: JsValue,
    #[wasm_bindgen(unchecked_param_type = "StatementResult | string")] results: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.CorporateDcfRequest | string"
    )]
    request: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.DcfSensitivityGridSpec | string"
    )]
    axes: JsValue,
) -> Result<JsValue, JsValue> {
    let model = crate::api::statements::load_model(&model, "model")?;
    let results: StatementResult = from_js_json(&results, "results")?;
    let request: fa::CorporateDcfRequest = from_js_json(&request, "request")?;
    let axes: fa::DcfSensitivityGridSpec = from_js_json(&axes, "axes")?;
    to_js_value(&fa::dcf_sensitivity_grid(&model, &results, &request, &axes).map_err(to_js_err)?)
}

/// Reprice retained, coherent statement forecast paths as one valuation distribution.
/// @param model - Original statement model supplying the model identity and reporting calendar.
/// @param results - Verified baseline observations and opening balances on the matching information cutoff.
/// @param paths - Complete Monte Carlo results retaining the selected monetary forecast samples and path identities.
/// @param request - Common WACC, dated cash-flow terms and terminal assumptions.
/// @returns Same-currency values per path and R-7 sample quantiles at the elected probabilities.
/// @throws If verified provenance differs, the retained paths are incomplete, or a sampled path cannot price.
#[wasm_bindgen(js_name = evaluateDcfMonteCarlo, unchecked_return_type = "generated.statements_analytics.DcfDistributionResult")]
pub fn evaluate_dcf_monte_carlo(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.FinancialModelSpec | string")]
    model: JsValue,
    #[wasm_bindgen(unchecked_param_type = "StatementResult | string")] results: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.statements.MonteCarloResults | string")]
    paths: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.CorporateDcfRequest | string"
    )]
    request: JsValue,
) -> Result<JsValue, JsValue> {
    let model = crate::api::statements::load_model(&model, "model")?;
    let results: StatementResult = from_js_json(&results, "results")?;
    let paths: finstack_quant_statements::evaluator::MonteCarloResults =
        from_js_json(&paths, "paths")?;
    let request: fa::CorporateDcfRequest = from_js_json(&request, "request")?;
    to_js_value(
        &fa::evaluate_dcf_monte_carlo(&model, &results, &paths, &request).map_err(to_js_err)?,
    )
}

/// Reconstruct a dated leveraged acquisition and calculate qualified exit returns.
/// @param model - Identified statement model containing admitted actuals and projected exit observations.
/// @param request - Closing uses, cash sources, exit assumptions and elected check suite. The entry date is `cut.as_of`; the entry earnings come from an actual period that closed on or before it and was published by `cut.observed_through`, with no limit on the gap. The exit earnings come from the projected period closing on the exit date.
/// @param market - Market data for any instruments linked to statement observations.
/// @returns Reconciled sources and uses, signed exit bridge and any supportable sponsor returns.
/// @throws If dates, dates of observation, monetary inputs, source data or required checks are invalid: among them an entry period that is not an actual period closed on or before the entry date, entry figures published after the observation cutoff, an exit period that does not close on the exit date, a model with no `total_debt` or `cash` at the exit period, waterfall distributions with an entry date that is not a period's last day, and an LBO check suite whose two policies state different `config` values.
#[wasm_bindgen(js_name = evaluateLbo, unchecked_return_type = "generated.statements_analytics.LboResult")]
pub fn evaluate_lbo(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.FinancialModelSpec | string")]
    model: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.LboRequest | string")]
    request: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "JsonInput | null")] market: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let model = crate::api::statements::load_model(&model, "model")?;
    let request = from_js_json(&request, "request")?;
    let market = load_optional_market(market.as_ref(), "market")?;
    to_js_value(&fa::evaluate_lbo(&model, &request, market.as_ref()).map_err(to_js_err)?)
}

/// Measure qualified same-currency credit ratios for one borrowing in a dated statement run.
/// @param results - Statement run and capital cash flows with verified observation metadata.
/// @param spec - Explicit borrowing, expected run identity, currency, periods and selected credit measures.
/// @returns Dated measurements with numerator and denominator or explicit availability, and coverage by measure.
/// @throws If source provenance, dates, borrowing scope, monetary units or requested measures are invalid.
#[wasm_bindgen(js_name = evaluateCreditContext, unchecked_return_type = "generated.statements_analytics.CreditContextReport")]
pub fn evaluate_credit_context(
    #[wasm_bindgen(unchecked_param_type = "StatementResult | string")] results: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.CreditContextSpec | string"
    )]
    spec: JsValue,
) -> Result<JsValue, JsValue> {
    let results = from_js_json(&results, "results")?;
    let spec = from_js_json(&spec, "spec")?;
    to_js_value(&fa::evaluate_credit_context(&results, &spec).map_err(to_js_err)?)
}

/// Calculate the elected credit score from admitted annual monetary statement observations.
///
/// The inputs are standard taxonomy items read from the results by id. Every
/// model reads `total_assets`. Zmijewski uses `total_debt` while the other
/// models use `total_liabilities`. The Altman models add
/// `working_capital`, `retained_earnings` and `ebit`; the original Z-score
/// and Z-prime add `revenue`; every Altman model but the original Z-score
/// adds `total_equity` as book equity. Zmijewski adds `net_income`,
/// `current_assets` and `current_liabilities`. Ohlson (`{"model": "ohlson_o",
/// "price_level_index": ...}`) adds `working_capital`, `current_assets`,
/// `current_liabilities`, `funds_from_operations` and `net_income` for the
/// prior twelve months too; its size predictor is
/// `ln(total_assets / price_level_index)`.
/// @param results - Evaluated statements and reporting periods.
/// @param period - Exact full-year period label with matched stocks and flows.
/// @param model - Scoring model, including dated market equity where required.
/// @returns Canonical score, classification zone and model probability when present.
/// @throws If observations, units, dates, model inputs or resulting ratios are inadmissible.
#[wasm_bindgen(js_name = scoreStatement, unchecked_return_type = "generated.models.ScoringResult")]
pub fn score_statement(
    #[wasm_bindgen(unchecked_param_type = "StatementResult | string")] results: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] period: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.CreditScoringModel | string"
    )]
    model: JsValue,
) -> Result<JsValue, JsValue> {
    let results: StatementResult = from_js_json(&results, "results")?;
    let period = crate::utils::input::js_string(&period, "period")?
        .parse()
        .map_err(to_js_err)?;
    let model = from_js_json(&model, "model")?;
    to_js_value(&fa::score_statement(&results, &period, &model).map_err(to_js_err)?)
}

/// Calculate one credit score for each explicitly elected annual reporting period.
///
/// Each score reads the standard taxonomy items of its model from the
/// results by id, as `scoreStatement` does.
/// @param results - Evaluated statements and their authoritative period plan.
/// @param rows - Distinct full-year labels and the selected score model for each.
/// @returns Fiscal periods and corresponding credit scores in request order.
/// @throws If any selected year repeats or lacks an admissible scoring observation.
#[wasm_bindgen(js_name = scoreStatementSeries, unchecked_return_type = "generated.statements_analytics.ScoreSeries")]
pub fn score_statement_series(
    #[wasm_bindgen(unchecked_param_type = "StatementResult | string")] results: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "readonly [string, generated.statements_analytics.CreditScoringModel][] | string"
    )]
    rows: JsValue,
) -> Result<JsValue, JsValue> {
    let results: StatementResult = from_js_json(&results, "results")?;
    let rows = from_js_json::<Vec<(PeriodId, fa::CreditScoringModel)>>(&rows, "rows")?;
    to_js_value(&fa::score_statement_series(&results, &rows).map_err(to_js_err)?)
}

/// Pair individual credit scores with their fiscal periods without rescoring.
/// @param periods - Distinct fiscal labels such as "2025" or "2025Q2" in display order.
/// @param scores - One native scoring result per fiscal period, in matching order.
/// @returns The ordered periods and their scores.
/// @throws If a label fails to parse, a period repeats, a score is malformed or the counts differ.
#[wasm_bindgen(js_name = scoreSeries, unchecked_return_type = "generated.statements_analytics.ScoreSeries")]
pub fn score_series(
    #[wasm_bindgen(unchecked_param_type = "readonly string[]")] periods: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly generated.models.ScoringResult[]")]
    scores: JsValue,
) -> Result<JsValue, JsValue> {
    let periods = from_js_json(&periods, "periods")?;
    let scores = from_js_json(&scores, "scores")?;
    to_js_value(&fa::ScoreSeries::new(periods, scores).map_err(to_js_err)?)
}

/// Export a credit score series in request order.
/// @param series - Fiscal periods and their native scores from scoreStatementSeries or scoreSeries.
/// @returns One row per period with model, raw score, risk zone and decimal model probability (null if unavailable).
/// @throws If the series is malformed, periods repeat or the counts differ.
#[wasm_bindgen(js_name = scoreSeriesTable, unchecked_return_type = "TableEnvelope")]
pub fn score_series_table(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.ScoreSeries")]
    series: JsValue,
) -> Result<JsValue, JsValue> {
    let series = from_js_json::<fa::ScoreSeries>(&series, "series")?;
    crate::utils::to_js_table_numeric(&series.to_table().map_err(to_js_err)?)
}

/// Export the LboResult using the Rust table contract.
///
/// @param result - Dated LBO result containing the reconciled entry and exit bridge.
/// @returns Ordered table of dated measures with exact decimal amounts, currencies, and MOIC in turns.
/// @throws If the result does not decode or its table is malformed.
#[wasm_bindgen(js_name = lboResultTable, unchecked_return_type = "TableEnvelope")]
pub fn lbo_result_table(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.LboResult")]
    result: JsValue,
) -> Result<JsValue, JsValue> {
    let result: finstack_quant_statements_analytics::analysis::LboResult =
        from_js_json(&result, "result")?;
    crate::utils::to_js_table_numeric(&result.to_table().map_err(to_js_err)?)
}

/// Calculate the adjustment that reconciles enterprise value to common equity.
///
/// @param bridge - Equity bridge including debt, cash, other claims, assets and signed adjustments (object or JSON).
/// @returns Amount to subtract from enterprise value, in the bridge's currency units.
/// @throws If `bridge` cannot be decoded as `EquityBridge`.
#[wasm_bindgen(js_name = equityBridgeNetAdjustment)]
pub fn equity_bridge_net_adjustment(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.EquityBridge | string")]
    bridge: JsValue,
) -> Result<f64, JsValue> {
    let bridge: finstack_quant_valuations::instruments::equity::dcf_equity::EquityBridge =
        from_js_json(&bridge, "bridge")?;
    Ok(bridge.net_adjustment())
}

/// Count comparable companies retained in the peer set.
///
/// @param peerSet - Peer set containing the subject separately from the included peer companies (object or JSON).
/// @returns Number of retained peers, excluding the subject.
/// @throws If `peerSet` cannot be decoded as `PeerSet`.
#[wasm_bindgen(js_name = peerSetPeerCount)]
pub fn peer_set_peer_count(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.PeerSet | string",
        js_name = "peerSet"
    )]
    peer_set: JsValue,
) -> Result<usize, JsValue> {
    let peer_set: fa::PeerSet = from_js_json(&peer_set, "peerSet")?;
    Ok(peer_set.peer_count())
}

/// List the active Stage 2 indicators of significant increase in credit risk.
///
/// @param flags - Standard and custom SICR flags with any distinct objective default evidence (object or JSON).
/// @returns Active standard flag names in policy order, followed by authored custom labels.
/// @throws If `flags` cannot be decoded as `QualitativeFlags`.
#[wasm_bindgen(js_name = qualitativeFlagsActiveFlags, unchecked_return_type = "string[]")]
pub fn qualitative_flags_active_flags(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.QualitativeFlags | string"
    )]
    flags: JsValue,
) -> Result<JsValue, JsValue> {
    let flags: fa::QualitativeFlags = from_js_json(&flags, "flags")?;
    to_js_value(&flags.active_flags())
}

/// List evidence supporting Stage 3 credit impairment.
///
/// @param flags - Objective default evidence and other qualitative flags (object or JSON).
/// @returns Active standard default-evidence names in policy order, followed by authored additional labels.
/// @throws If `flags` cannot be decoded as `QualitativeFlags`.
#[wasm_bindgen(js_name = qualitativeFlagsActiveDefaultEvidence, unchecked_return_type = "string[]")]
pub fn qualitative_flags_active_default_evidence(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.QualitativeFlags | string"
    )]
    flags: JsValue,
) -> Result<JsValue, JsValue> {
    let flags: fa::QualitativeFlags = from_js_json(&flags, "flags")?;
    to_js_value(&flags.active_default_evidence())
}

/// Describe the explanatory metric used by a relative-value scoring dimension.
///
/// @param dimension - Scoring dimension with the optional regression input and required dependent metric (object or JSON).
/// @returns Metric reference as a `CompanyMetrics` field name, `multiple:<name>` or `custom:<key>`, or undefined when the dimension scores a distribution.
/// @throws If `dimension` cannot be decoded as `ScoringDimension`.
#[wasm_bindgen(js_name = scoringDimensionX)]
pub fn scoring_dimension_x(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.ScoringDimension | string"
    )]
    dimension: JsValue,
) -> Result<Option<String>, JsValue> {
    let dimension: fa::ScoringDimension = from_js_json(&dimension, "dimension")?;
    Ok(dimension.x())
}

/// Describe the dependent metric used by a relative-value scoring dimension.
///
/// @param dimension - Scoring dimension that selects the dependent metric for relative-value scoring (object or JSON).
/// @returns Dependent metric reference as a `CompanyMetrics` field name, `multiple:<name>` or `custom:<key>`.
/// @throws If `dimension` cannot be decoded as `ScoringDimension`.
#[wasm_bindgen(js_name = scoringDimensionY)]
pub fn scoring_dimension_y(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.ScoringDimension | string"
    )]
    dimension: JsValue,
) -> Result<String, JsValue> {
    let dimension: fa::ScoringDimension = from_js_json(&dimension, "dimension")?;
    Ok(dimension.y())
}

/// Count the authored parameters of a statement sensitivity sweep.
///
/// @param config - Sensitivity configuration with ordered parameter specs, sweep mode, and target metrics (object or JSON).
/// @returns Number of parameter specs, independent of the number of resulting scenarios.
/// @throws If `config` cannot be decoded as `SensitivityConfig`.
#[wasm_bindgen(js_name = sensitivityConfigParameterCount)]
pub fn sensitivity_config_parameter_count(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.SensitivityConfig | string"
    )]
    config: JsValue,
) -> Result<usize, JsValue> {
    let config: fa::SensitivityConfig = from_js_json(&config, "config")?;
    Ok(config.parameter_count())
}

/// Build a sensitivity parameter specification from percentage perturbations around a base value.
///
/// Twin of Python `ParameterSpec.with_percentages` (Rust `ParameterSpec::with_percentages`).
/// Each percentage move `pct` is converted to `baseValue * (1 + pct / 100)`.
///
/// @param nodeId - Exact statement node identifier whose input is shocked.
/// @param period - Forecast period identifier such as `"2025Q2"`.
/// @param baseValue - Finite, nonzero value in node units. Each run checks it against the evaluated forecast cell.
/// @param pctRange - Nonempty relative percentage shocks. A move of `10` takes `100` to `110` and a decimal rate of `0.05` to `0.055`.
/// @returns Single-cell `ParameterSpec` retaining `pct_range` for `runSensitivity`.
/// @throws Error with kind `invalid_type` for a wrong JS type, or `validation` for an invalid period, zero base, empty range, non-finite input or overflow.
#[wasm_bindgen(
    js_name = parameterSpecWithPercentages,
    unchecked_return_type = "generated.statements_analytics.ParameterSpec"
)]
pub fn parameter_spec_with_percentages(
    #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] period: JsValue,
    #[wasm_bindgen(js_name = "baseValue", unchecked_param_type = "number")] base_value: JsValue,
    #[wasm_bindgen(js_name = "pctRange", unchecked_param_type = "number[]")] pct_range: JsValue,
) -> Result<JsValue, JsValue> {
    let node_id = js_string(&node_id, "nodeId")?;
    let period: PeriodId = js_string(&period, "period")?.parse().map_err(to_js_err)?;
    let base_value = js_f64(&base_value, "baseValue")?;
    let pct_range = js_f64_seq(&pct_range, "pctRange")?;
    let spec = fa::ParameterSpec::with_percentages(node_id, period, base_value, pct_range)
        .map_err(to_js_err)?;
    to_js_value(&spec)
}

/// Build a forecast-path sensitivity parameter shocking every forecast period of `nodeId`.
///
/// Twin of Python `ParameterSpec.forecast_path` (Rust `ParameterSpec::forecast_path`).
/// @param nodeId - Statement node identifier whose forecast path is shocked.
/// @param mode - Shock mode: `"absolute"`, `"additive"`, or `"multiplicative_pct"`.
/// @param perturbations - Direct shocks in node units for absolute and additive modes (`0.01` adds one percentage point to a decimal rate in additive mode). In multiplicative mode `10` scales each level by `1.10`.
/// @returns `ParameterSpec` ready for `runSensitivity`.
/// @throws Error with kind `invalid_type` or `validation` when arguments are invalid.
#[wasm_bindgen(
    js_name = parameterSpecForecastPath,
    unchecked_return_type = "generated.statements_analytics.ParameterSpec"
)]
pub fn parameter_spec_forecast_path(
    #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
    #[wasm_bindgen(unchecked_param_type = "'absolute' | 'additive' | 'multiplicative_pct'")]
    mode: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number[]")] perturbations: JsValue,
) -> Result<JsValue, JsValue> {
    let node_id = js_string(&node_id, "nodeId")?;
    let mode_label = js_string(&mode, "mode")?;
    let mode: fa::PathShockMode =
        serde_json::from_value(serde_json::Value::String(mode_label)).map_err(to_js_err)?;
    let perturbations = js_f64_seq(&perturbations, "perturbations")?;
    let spec = fa::ParameterSpec::forecast_path(node_id, mode, perturbations);
    to_js_value(&spec)
}

/// Build a parallel interest-rate curve shift sensitivity parameter in basis points.
///
/// Twin of Python `ParameterSpec.curve_parallel_bp` (Rust `ParameterSpec::curve_parallel_bp`).
/// @param curveId - Forward or discount curve identifier in `MarketContext`.
/// @param curveKind - Curve target kind: `"forward"` or `"discount"`.
/// @param perturbations - Parallel shifts in basis points. A shift of `100` adds one percentage point (`0.01` in decimal rates).
/// @returns `ParameterSpec` ready for `runSensitivity` with a `market` context.
/// @throws Error with kind `invalid_type` or `validation` when arguments are invalid.
#[wasm_bindgen(
    js_name = parameterSpecCurveParallelBp,
    unchecked_return_type = "generated.statements_analytics.ParameterSpec"
)]
pub fn parameter_spec_curve_parallel_bp(
    #[wasm_bindgen(js_name = "curveId", unchecked_param_type = "string")] curve_id: JsValue,
    #[wasm_bindgen(js_name = "curveKind", unchecked_param_type = "'forward' | 'discount'")]
    curve_kind: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number[]")] perturbations: JsValue,
) -> Result<JsValue, JsValue> {
    let curve_id = js_string(&curve_id, "curveId")?;
    let curve_kind_label = js_string(&curve_kind, "curveKind")?;
    let curve_kind: fa::RateShockCurveKind =
        serde_json::from_value(serde_json::Value::String(curve_kind_label)).map_err(to_js_err)?;
    let perturbations = js_f64_seq(&perturbations, "perturbations")?;
    let spec = fa::ParameterSpec::curve_parallel_bp(curve_id, curve_kind, perturbations);
    to_js_value(&spec)
}

/// Return the canonical parameter key recorded in `SensitivityResult` and tornado entries.
///
/// Twin of Python `ParameterSpec.parameter_key` (Rust `ParameterSpec::parameter_key`).
/// @param spec - `ParameterSpec` object or JSON text.
/// @returns Canonical key (`"{node}@{period}"`, `"{node}@forecast"`, or `"curve:{kind}:{id}"`).
/// @throws Error with kind `validation` if `spec` cannot be decoded as `ParameterSpec`.
#[wasm_bindgen(js_name = parameterSpecParameterKey)]
pub fn parameter_spec_parameter_key(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.ParameterSpec | string")]
    spec: JsValue,
) -> Result<String, JsValue> {
    let spec: fa::ParameterSpec = from_js_json(&spec, "spec")?;
    Ok(spec.parameter_key())
}

/// Calculate the signed swing of a sensitivity tornado entry.
///
/// @param entry - Parameter identifier and the downside and upside impacts in the metric's units (object or JSON).
/// @returns Upside minus downside, in the input metric's units.
/// @throws If `entry` cannot be decoded as `TornadoEntry`.
#[wasm_bindgen(js_name = tornadoEntrySwing)]
pub fn tornado_entry_swing(
    #[wasm_bindgen(unchecked_param_type = "generated.statements_analytics.TornadoEntry | string")]
    entry: JsValue,
) -> Result<f64, JsValue> {
    let entry: fa::TornadoEntry = from_js_json(&entry, "entry")?;
    Ok(entry.swing())
}

/// Read scenario names in the order declared in the scenario set.
///
/// @param scenarioSetJson - Original `ScenarioSet` JSON text; string keys are read in text order,
///   including integer-like names. Keep the original text before JavaScript parses it,
///   because plain object key enumeration can reorder these names.
/// @returns Scenario names in the insertion order of the supplied JSON record.
/// @throws If the supplied value is not text or does not match the `ScenarioSet` schema.
#[wasm_bindgen(js_name = scenarioSetNames, unchecked_return_type = "string[]")]
pub fn scenario_set_names(
    #[wasm_bindgen(js_name = "scenarioSetJson", unchecked_param_type = "string")]
    scenario_set_json: JsValue,
) -> Result<JsValue, JsValue> {
    let json = js_string(&scenario_set_json, "scenarioSetJson")?;
    let value: fa::ScenarioSet = serde_json::from_str(&json).map_err(to_js_err)?;
    to_js_value(&value.names())
}

/// Read scenario names in the order recorded in the evaluated results.
///
/// @param scenarioResultsJson - Original `ScenarioResults` JSON text; string keys are read in text order,
///   including integer-like names. Keep the original text before JavaScript parses it,
///   because plain object key enumeration can reorder these names.
/// @returns Scenario names in the insertion order of the supplied JSON record.
/// @throws If the supplied value is not text or does not match the `ScenarioResults` schema.
#[wasm_bindgen(js_name = scenarioResultsNames, unchecked_return_type = "string[]")]
pub fn scenario_results_names(
    #[wasm_bindgen(js_name = "scenarioResultsJson", unchecked_param_type = "string")]
    scenario_results_json: JsValue,
) -> Result<JsValue, JsValue> {
    let json = js_string(&scenario_results_json, "scenarioResultsJson")?;
    let value: fa::ScenarioResults = serde_json::from_str(&json).map_err(to_js_err)?;
    to_js_value(&value.names())
}
