//! Free-function twins of the Python spec-object constructors and methods.
//!
//! WASM specs are plain objects, so each Rust constructor or method on
//! `ForecastSpec`, `Adjustment`, `NormalizationConfig`, `CheckConfig` and `CheckSuiteSpec`
//! is a function that returns (or takes) the plain object.

use crate::utils::input::{from_js_json, js_currency, js_string};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_statements::adjustments::{Adjustment, NormalizationConfig};
use finstack_quant_statements::capital_structure::WaterfallSpec;
use finstack_quant_statements::checks::{CheckConfig, CheckSuiteSpec};
use finstack_quant_statements::evaluator::StatementResult;
use wasm_bindgen::prelude::*;

/// Insert or replace one literal metadata value on a model copy.
/// @param model - Source model whose nodes and settings are preserved.
/// @param key - Exact metadata key.
/// @param value - JSON-compatible value. Strings are stored verbatim.
/// @returns Independent model with changed metadata.
/// @throws `TypeError` for invalid inputs or `FinstackError` for invalid model or metadata values.
#[wasm_bindgen(js_name = financialModelSpecWithMeta, unchecked_return_type = "generated.statements.FinancialModelSpec")]
pub fn financial_model_spec_with_meta(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.FinancialModelSpec")]
    model: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] key: JsValue,
    #[wasm_bindgen(unchecked_param_type = "unknown")] value: JsValue,
) -> Result<JsValue, JsValue> {
    let model = super::load_model(&model, "model")?;
    let key = js_string(&key, "key")?;
    let value = super::builder::meta_value(&value)?;
    to_js_value(&model.with_meta(key, value))
}

/// Copy a model with updated monetary-unit metadata.
/// @param model - Source model. Existing node currencies are retained.
/// @param currency - ISO currency recorded on the model.
/// @returns Independent model with the new currency metadata.
/// @throws `TypeError` for malformed inputs or `FinstackError` for invalid model or currency.
#[wasm_bindgen(js_name = financialModelSpecWithCurrency, unchecked_return_type = "generated.statements.FinancialModelSpec")]
pub fn financial_model_spec_with_currency(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.FinancialModelSpec")]
    model: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
) -> Result<JsValue, JsValue> {
    let model = super::load_model(&model, "model")?;
    let currency = js_currency(&currency, "currency")?;
    to_js_value(&model.with_currency(currency))
}

/// Copy a model with a different capital-structure reporting currency.
/// @param model - Source model with a capital structure.
/// @param currency - ISO currency for capital-structure reports.
/// @returns Independent specification with the updated reporting currency.
/// @throws `TypeError` for malformed inputs or `FinstackError` for invalid models, currencies, or a missing capital structure.
#[wasm_bindgen(js_name = financialModelSpecWithReportingCurrency, unchecked_return_type = "generated.statements.FinancialModelSpec")]
pub fn financial_model_spec_with_reporting_currency(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.FinancialModelSpec")]
    model: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
) -> Result<JsValue, JsValue> {
    let model = super::load_model(&model, "model")?;
    let currency = js_currency(&currency, "currency")?;
    to_js_value(&model.with_reporting_currency(currency).map_err(to_js_err)?)
}

/// Read whether a normalization adjustment specifies a cap.
/// @param adjustment - Adjustment object or its JSON text.
/// @returns `true` when a fixed or reference-based cap is present.
/// @throws `TypeError` when `adjustment` cannot represent JSON, or `FinstackError` with kind `validation` when its wire fields are malformed.
#[wasm_bindgen(js_name = adjustmentHasCap)]
pub fn adjustment_has_cap(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.Adjustment | string")]
    adjustment: JsValue,
) -> Result<bool, JsValue> {
    let adjustment: Adjustment = from_js_json(&adjustment, "adjustment")?;
    Ok(adjustment.has_cap())
}

/// Count the adjustments declared by a normalization configuration.
/// @param config - NormalizationConfig object or its JSON text.
/// @returns Number of adjustments, including adjustments with no value in a given period.
/// @throws `TypeError` when `config` cannot represent JSON, or `FinstackError` with kind `validation` when its wire fields are malformed.
#[wasm_bindgen(js_name = normalizationConfigAdjustmentCount)]
pub fn normalization_config_adjustment_count(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.NormalizationConfig | string")]
    config: JsValue,
) -> Result<usize, JsValue> {
    let config: NormalizationConfig = from_js_json(&config, "config")?;
    Ok(config.adjustment_count())
}

/// Read whether a waterfall configures an excess-cash-flow sweep.
/// @param spec - WaterfallSpec object or its JSON text.
/// @returns `true` when an excess-cash-flow sweep specification is present.
/// @throws `TypeError` when `spec` cannot represent JSON, or `FinstackError` with kind `validation` when its wire fields are malformed.
#[wasm_bindgen(js_name = waterfallSpecHasEcfSweep)]
pub fn waterfall_spec_has_ecf_sweep(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.WaterfallSpec | string")]
    spec: JsValue,
) -> Result<bool, JsValue> {
    let spec: WaterfallSpec = from_js_json(&spec, "spec")?;
    Ok(spec.has_ecf_sweep())
}

/// Read whether a waterfall configures a payment-in-kind toggle.
/// @param spec - WaterfallSpec object or its JSON text.
/// @returns `true` when a payment-in-kind toggle specification is present.
/// @throws `TypeError` when `spec` cannot represent JSON, or `FinstackError` with kind `validation` when its wire fields are malformed.
#[wasm_bindgen(js_name = waterfallSpecHasPikToggle)]
pub fn waterfall_spec_has_pik_toggle(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.WaterfallSpec | string")]
    spec: JsValue,
) -> Result<bool, JsValue> {
    let spec: WaterfallSpec = from_js_json(&spec, "spec")?;
    Ok(spec.has_pik_toggle())
}

/// Copy of a normalization configuration with one more adjustment.
///
/// Free-function twin of Python `NormalizationConfig.add_adjustment` (Rust
/// `NormalizationConfig::add_adjustment`), which rejects a duplicate
/// adjustment identifier.
/// @param config - `NormalizationConfig` (object or JSON).
/// @param adjustment - `Adjustment` to append (object or JSON).
/// @returns New plain `NormalizationConfig` object.
///
/// # Errors
///
/// Throws with kind `validation` if an input is malformed or the adjustment
/// identifier already exists in the configuration.
#[wasm_bindgen(js_name = normalizationConfigAddAdjustment, unchecked_return_type = "generated.statements.NormalizationConfig")]
pub fn normalization_config_add_adjustment(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.NormalizationConfig | string")]
    config: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.statements.Adjustment | string")]
    adjustment: JsValue,
) -> Result<JsValue, JsValue> {
    let config: NormalizationConfig = from_js_json(&config, "config")?;
    let adjustment: Adjustment = from_js_json(&adjustment, "adjustment")?;
    to_js_value(&config.add_adjustment(adjustment).map_err(to_js_err)?)
}

/// Copy of a normalization configuration with one more shared add-back basket cap.
///
/// Free-function twin of Python `NormalizationConfig.add_basket_cap` (Rust
/// `NormalizationConfig::add_basket_cap`), rejecting duplicate basket IDs.
/// @param config - `NormalizationConfig` (object or JSON).
/// @param basketCap - `AdjustmentBasketCap` with `id`, `name`, `selector`, and `cap` (object or JSON).
/// @returns New plain `NormalizationConfig` object including the basket cap.
///
/// # Errors
///
/// Throws with kind `validation` if an input is malformed or the basket identifier
/// already exists in the configuration.
#[wasm_bindgen(
    js_name = normalizationConfigAddBasketCap,
    unchecked_return_type = "generated.statements.NormalizationConfig"
)]
pub fn normalization_config_add_basket_cap(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.NormalizationConfig | string")]
    config: JsValue,
    #[wasm_bindgen(
        js_name = "basketCap",
        unchecked_param_type = "generated.statements.AdjustmentBasketCap | string"
    )]
    basket_cap: JsValue,
) -> Result<JsValue, JsValue> {
    let config: NormalizationConfig = from_js_json(&config, "config")?;
    let basket_cap: finstack_quant_statements::adjustments::AdjustmentBasketCap =
        from_js_json(&basket_cap, "basketCap")?;
    to_js_value(&config.add_basket_cap(basket_cap).map_err(to_js_err)?)
}

/// Validate a `NormalizationConfig` and return its canonical JSON.
///
/// JSON wire twin of Python `NormalizationConfig.from_json` followed by
/// `validate` (Rust `NormalizationConfig::validate`).
/// @param json - `NormalizationConfig` (object or JSON).
/// @returns Canonical normalization-configuration JSON.
///
/// # Errors
///
/// Throws with kind `validation` if `json` is malformed or holds duplicate
/// adjustment identifiers.
#[wasm_bindgen(js_name = validateNormalizationConfigJson)]
pub fn validate_normalization_config_json(
    #[wasm_bindgen(unchecked_param_type = "JsonInput")] json: JsValue,
) -> Result<String, JsValue> {
    crate::utils::input::validated_json(&json, NormalizationConfig::validate)
}

/// Build the ordered bridge from a reported node to its adjusted value for every period.
///
/// Twin of Python `normalize` (Rust `adjustments::normalize`). The whole
/// configuration is validated before any period is calculated. Each period
/// starts from the reported target value and applies the adjustments in
/// declaration order: a signed fixed amount (zero for a period not listed)
/// or a signed decimal percentage of a reference node's reported value. Each
/// cap limits its own adjustment's magnitude and keeps its sign. Money is
/// exact and nothing is converted between currencies. Nothing is written to
/// the results.
/// @param results - Evaluated or rolled-up `StatementResult` holding the target node and any reference nodes, with its period plan (object or JSON).
/// @param config - `NormalizationConfig`: the reported `target_node`, the new `output_node` and the ordered adjustments. A fixed amount and an absolute cap are in the target's units: a number for a scalar target, `{amount, currency}` for a monetary one (object or JSON).
/// @returns One `NormalizationResult` per period of the plan, in timeline order: the reported `base_value`, each row (raw amount, cap base and limit, applied amount and `adjusted_value`, the target through that row) and the `final_value`. A period whose target, percentage reference or cap base has no value carries `unavailable` with the reason and no rows.
///
/// # Errors
///
/// Throws with kind `validation` if an input is malformed, the results carry
/// no period plan, the output node is empty or equals the target, an
/// adjustment id repeats, the target or a referenced node is absent or has no
/// recorded units, units or currencies differ, a fixed amount names a period
/// outside the plan, a number is non-finite or a cap negative, or any row's
/// arithmetic cannot be represented.
#[wasm_bindgen(js_name = normalize, unchecked_return_type = "generated.statements.NormalizationResult[]")]
pub fn normalize(
    #[wasm_bindgen(unchecked_param_type = "StatementResult | string")] results: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.statements.NormalizationConfig | string")]
    config: JsValue,
) -> Result<JsValue, JsValue> {
    let results: StatementResult = from_js_json(&results, "results")?;
    let config: NormalizationConfig = from_js_json(&config, "config")?;
    to_js_value(
        &finstack_quant_statements::adjustments::normalize(&results, &config).map_err(to_js_err)?,
    )
}

/// Tabulate a normalization bridge: one row per period.
///
/// Free-function twin of Python `normalization_table` (Rust
/// `adjustments::normalization_table`).
/// @param walk - `NormalizationResult[]` returned by `normalize` (array or JSON), in timeline order.
/// @returns `TableEnvelope` with columns `period`, `base_value`, `total_raw_adjustments`, `total_applied_adjustments`, `total_cap_haircut`, `final_value`, `currency` (null for a scalar bridge) and `unavailable` (the reason a period has no adjusted value). Amounts are in the target's units; an unavailable period has null amounts.
/// @throws Error with kind `validation` if `walk` is not an array of normalization results.
#[wasm_bindgen(js_name = normalizationTable, unchecked_return_type = "TableEnvelope")]
pub fn normalization_table(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.NormalizationResult[] | string")]
    walk: JsValue,
) -> Result<JsValue, JsValue> {
    let walk: Vec<finstack_quant_statements::adjustments::NormalizationResult> =
        from_js_json(&walk, "walk")?;
    crate::utils::to_js_table_numeric(
        &finstack_quant_statements::adjustments::normalization_table(&walk).map_err(to_js_err)?,
    )
}

/// Tabulate every applied adjustment of a normalization bridge, in period and then declaration order.
///
/// Free-function twin of Python `normalization_adjustments_table` (Rust
/// `adjustments::normalization_adjustments_table`).
/// @param walk - `NormalizationResult[]` returned by `normalize` (array or JSON), in timeline order.
/// @returns `TableEnvelope` with columns `period`, `adjustment_id`, `name`, `raw_amount`, `cap_base` and `cap_limit` (null without a cap), `capped_amount`, `is_capped`, `adjusted_value` and `currency` (null for a scalar bridge). An unavailable period has no rows.
/// @throws Error with kind `validation` if `walk` is not an array of normalization results.
#[wasm_bindgen(js_name = normalizationAdjustmentsTable, unchecked_return_type = "TableEnvelope")]
pub fn normalization_adjustments_table(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.NormalizationResult[] | string")]
    walk: JsValue,
) -> Result<JsValue, JsValue> {
    let walk: Vec<finstack_quant_statements::adjustments::NormalizationResult> =
        from_js_json(&walk, "walk")?;
    crate::utils::to_js_table_numeric(
        &finstack_quant_statements::adjustments::normalization_adjustments_table(&walk)
            .map_err(to_js_err)?,
    )
}

/// Publish the adjusted metric of a normalization configuration as a new node.
///
/// Twin of Python `merge_into_results` (Rust
/// `adjustments::merge_into_results`). The bridge is calculated from
/// `config`, so the published values always agree with the configuration
/// recorded for them in the result's `normalizations`. The new node is
/// `config.output_node`; a period without an adjusted value is published as
/// an unavailable cell. The reported target, every other node and the check
/// report are left as they are. Rust updates its argument in place; here the
/// updated copy is returned.
/// @param results - `StatementResult` of an evaluation run, or a rollup of one (object or JSON); left unchanged.
/// @param config - `NormalizationConfig` to calculate and publish (object or JSON).
/// @returns The `StatementResult` holding the new node, its units and the configuration under `normalizations`.
///
/// # Errors
///
/// Throws with kind `validation` if an input is malformed, the results record
/// no source run, they already hold a node named `config.output_node`, or
/// `normalize` rejects the configuration. Nothing is published on error.
#[wasm_bindgen(js_name = mergeIntoResults, unchecked_return_type = "StatementResult")]
pub fn merge_into_results(
    #[wasm_bindgen(unchecked_param_type = "StatementResult | string")] results: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.statements.NormalizationConfig | string")]
    config: JsValue,
) -> Result<JsValue, JsValue> {
    let mut results: StatementResult = from_js_json(&results, "results")?;
    let config: NormalizationConfig = from_js_json(&config, "config")?;
    finstack_quant_statements::adjustments::merge_into_results(&mut results, &config)
        .map_err(to_js_err)?;
    to_js_value(&results)
}

/// Build the tie-outs of a model imported through a source mapping.
///
/// Every check compares a reported figure with what it should equal, within
/// the tolerance the mapping stated (one reported unit by default): an item
/// that is both reported and derivable against its derivation
/// (`tie_out.derived.<item>`; a difference is a warning finding and does not
/// fail the suite, because a derivation is the standard definition and not
/// an identity every filer's subtotal meets), a row the mapping marks
/// `total_of` against the signed sum of its children
/// (`tie_out.total.<row node>`, and `.ytd` or `.ltm` in a cumulative
/// column), a
/// year-to-date or twelve-month column against the discrete series
/// (`tie_out.ytd.<row node>`, `tie_out.ltm.<row node>`), and the
/// balance-sheet identity and cash roll-forward when the model has their
/// items (on actual periods only). Those are errors. A period whose other side has no value
/// is incomplete, never a pass. Run the suite with `statements_analytics.runChecks`.
/// @param model - Built model. The checks are read from what `importMapped` and the taxonomy recorded in the nodes' `meta`, so a model that was not imported through a mapping gets the two identities at most.
/// @returns Check-suite specification named `taxonomy_tie_outs`; its description lists every row the mapping exempts with `no_tie_out` and its reason, and each cumulative figure it could not compare.
/// @throws `TypeError` when `model` cannot represent JSON, or `FinstackError` with kind `validation` when the model is malformed or a recorded row is no longer a node of it.
/// @example
/// ```typescript
/// import { statements, statements_analytics } from "finstack-quant-wasm";
///
/// const builder = new statements.ModelBuilder("borrower");
/// builder.periods("2024..2024", "2024");
/// builder.taxonomy(statements.taxonomyLoad("corporate"));
/// builder.importMapped(
///   {
///     sections: [{
///       id: "balance",
///       headers: ["FY2024"],
///       rows: [
///         { label: "Cash", cells: [40] },
///         { label: "Receivables", cells: [60] },
///         { label: "Total current assets", cells: [180] },
///       ],
///     }],
///   },
///   {
///     taxonomy: "corporate",
///     columns: [{ header: "FY2024", period: "2024" }],
///     rows: [
///       { source: "Cash", section: "balance", to: "cash" },
///       { source: "Receivables", section: "balance", to: "accounts_receivable" },
///       { source: "Total current assets", section: "balance", to: "current_assets",
///         total_of: ["Cash", "Receivables"] },
///     ],
///   },
/// );
/// const model = builder.build();
/// const report = statements_analytics.runChecks(model, "full_snapshot", statements.taxonomyChecks(model));
/// console.log(report.results[0]?.outcome); // "fail"
/// ```
#[wasm_bindgen(js_name = taxonomyChecks, unchecked_return_type = "generated.statements.CheckSuiteSpec")]
pub fn taxonomy_checks(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.FinancialModelSpec")]
    model: JsValue,
) -> Result<JsValue, JsValue> {
    let model = super::load_model(&model, "model")?;
    let suite = finstack_quant_statements::checks::taxonomy_checks(&model).map_err(to_js_err)?;
    to_js_value(&suite)
}

/// Serde `type` tags of every built-in check a suite spec accepts.
///
/// Free-function twin of Python `CheckSuiteSpec.builtin_check_names` (Rust
/// `CheckSuiteSpec::builtin_check_names`).
/// @returns Tags accepted by `builtin_checks[].type`, in declaration order.
///
/// # Errors
///
/// Throws only if the list cannot be converted to a JavaScript array.
#[wasm_bindgen(js_name = checkSuiteSpecBuiltinCheckNames, unchecked_return_type = "string[]")]
pub fn check_suite_spec_builtin_check_names() -> Result<JsValue, JsValue> {
    to_js_value(&CheckSuiteSpec::builtin_check_names())
}

/// Count the built-in checks declared by a suite.
/// @param suite - CheckSuiteSpec object or its JSON text.
/// @returns Number of built-in checks, or zero when the list is omitted.
/// @throws `TypeError` when `suite` cannot represent JSON, or `FinstackError` with kind `validation` when its wire fields are malformed.
#[wasm_bindgen(js_name = checkSuiteSpecBuiltinCheckCount)]
pub fn check_suite_spec_builtin_check_count(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.CheckSuiteSpec | string")]
    suite: JsValue,
) -> Result<usize, JsValue> {
    let suite: CheckSuiteSpec = from_js_json(&suite, "suite")?;
    Ok(suite.builtin_check_count())
}

/// Count the formula checks declared by a suite.
/// @param suite - CheckSuiteSpec object or its JSON text.
/// @returns Number of formula checks, or zero when the list is omitted.
/// @throws `TypeError` when `suite` cannot represent JSON, or `FinstackError` with kind `validation` when its wire fields are malformed.
#[wasm_bindgen(js_name = checkSuiteSpecFormulaCheckCount)]
pub fn check_suite_spec_formula_check_count(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.CheckSuiteSpec | string")]
    suite: JsValue,
) -> Result<usize, JsValue> {
    let suite: CheckSuiteSpec = from_js_json(&suite, "suite")?;
    Ok(suite.formula_check_count())
}

/// Validate the tolerances and materiality thresholds of a check configuration.
///
/// Free-function twin of Python `CheckConfig.validate` (Rust
/// `CheckConfig::validate`). Returns `undefined` when valid.
/// @param config - `CheckConfig` object or JSON: `default_tolerance`, `default_relative_tolerance`, `materiality_threshold` and `min_severity`; omitted fields take the Rust defaults.
///
/// # Errors
///
/// Throws a `TypeError` when `config` is not an object or JSON string, and a
/// `validation` error when it does not match the `CheckConfig` contract or a
/// tolerance or materiality threshold is negative or non-finite.
#[wasm_bindgen(js_name = checkConfigValidate)]
pub fn check_config_validate(
    #[wasm_bindgen(unchecked_param_type = "generated.statements.CheckConfig | string")]
    config: JsValue,
) -> Result<(), JsValue> {
    from_js_json::<CheckConfig>(&config, "config")?
        .validate()
        .map_err(to_js_err)
}
