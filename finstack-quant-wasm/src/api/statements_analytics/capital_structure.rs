//! Debt stack by seniority over an evaluated capital structure.

use crate::utils::input::from_js_json;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_statements_analytics::analysis::{
    CapitalStructureSummary, CapitalStructureSummaryConfig, RecoveryWaterfallReport,
    RecoveryWaterfallSpec,
};
use wasm_bindgen::prelude::*;

/// Summarize the debt stack by seniority at one period (mirrors Rust `capital_structure_summary`).
///
/// Only bonds, convertible bonds, term loans, revolvers, and any configured
/// `other_claims` enter the debt stack; swaps, cap/floors, and swaptions are
/// left out of balances and interest (active pay-fixed swaps and caps are
/// measured separately in `rate_mix`). Seniority is the rank of the waterfall's
/// payment classes; a model with no waterfall or no payment classes has one
/// implicit class, every tranche at rank `0` with a null class.
///
/// Multi-currency stacks are consolidated into `config.reporting_currency` (or
/// `cs_cashflows.reporting_currency`) using only the audited FX rates recorded
/// in `cs_cashflows.fx_conversions`.
///
/// LTM EBITDA, LTM CapEx, and LTM interest sum the trailing periods of one year
/// ending at the reporting period (4 quarters, 12 months), the slots `ttm()`
/// reads in a formula. A window with a slot missing from the model or a slot
/// where the EBITDA node has no value is never annualised or partially summed:
/// LTM EBITDA and every ratio are null and `ltm_periods_found` says how many
/// slots held. A zero or negative LTM EBITDA also gives null ratios, not a
/// negative multiple. Total interest is cash plus PIK, while cash interest
/// coverage uses cash interest alone.
///
/// @param results - Evaluated `StatementResult` (object or JSON) holding `cs_cashflows` and all configured nodes. A scalar EBITDA, cash, or CapEx node is read as an amount in the reporting currency.
/// @param model - `FinancialModelSpec` (object or JSON) whose capital structure gives the instruments, their declaration order, hedges, and payment classes, and whose periods bound the LTM window and scheduled maturity wall.
/// @param config - `CapitalStructureSummaryConfig` (object or JSON): `period` (such as `"2025Q4"`), `ebitda_node` (required), optional `cash_node`, optional `capex_node`, optional `reporting_currency`, and optional `other_claims` (debt-like claims such as leases, preferred equity, or pension liabilities).
/// @returns `CapitalStructureSummary` plain object containing debt/cash/net-debt/liquidity totals, LTM EBITDA, gross/net leverage, total/cash/(EBITDA-CapEx) coverage, WAM, WACD, `rate_mix`, 12m/24m near-term maturities, ordered `tranches`, contractual `maturity_wall`, amortization-aware `scheduled_maturity_wall`, and applied `fx_conversions`.
/// @throws If an argument is malformed, the model has no capital structure or no debt instruments once hedges are excluded, `cs_cashflows` is absent, the period is not in the model, a configured node is missing or non-finite, an instrument has no cashflows at the period or is in no class while payment classes are declared, an `other_claims` entry is invalid or duplicated, or foreign currency conversion is needed without a matching `fx_conversions` entry (kind `validation`).
#[wasm_bindgen(js_name = capitalStructureSummary, unchecked_return_type = "generated.statements_analytics.CapitalStructureSummary")]
pub fn capital_structure_summary(
    #[wasm_bindgen(unchecked_param_type = "StatementResult | string")] results: JsValue,
    #[wasm_bindgen(unchecked_param_type = "JsonInput")] model: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.CapitalStructureSummaryConfig | string"
    )]
    config: JsValue,
) -> Result<JsValue, JsValue> {
    let results: StatementResult = from_js_json(&results, "results")?;
    let model = crate::api::statements::load_model(&model, "model")?;
    let config: CapitalStructureSummaryConfig = from_js_json(&config, "config")?;
    to_js_value(
        &finstack_quant_statements_analytics::analysis::capital_structure_summary(
            &results, &model, &config,
        )
        .map_err(to_js_err)?,
    )
}

/// One row per tranche of a capital structure summary (mirrors Rust `CapitalStructureSummary::to_table`).
///
/// Python reaches the same table through `CapitalStructureSummary.to_pandas` / `to_arrow`.
/// @param summary - `CapitalStructureSummary` plain object or JSON string, as `capitalStructureSummary` returns it.
/// @returns `TableEnvelope` in tranche order (rank, then model declaration order) with 23 columns: `id`, `kind`, `rank`, `payment_class`, `native_currency`, `native_balance`, `balance`, `share_of_debt`, `maturity`, `rate_kind`, `effective_rate`, `cumulative_debt`, `leverage`, `net_leverage`, `interest_coverage`, `cash_interest_coverage`, `ltm_interest`, `ltm_cash_interest`, `ltm_pik_interest`, `commitment`, `lc_outstanding`, `undrawn_capacity`, and `utilization`. Reporting-currency amounts are floats in `summary.currency`. The columns remain when there are no tranches.
/// @throws Error - Throws with kind `validation` if `summary` does not match the `CapitalStructureSummary` schema.
#[wasm_bindgen(js_name = capitalStructureSummaryTable, unchecked_return_type = "TableEnvelope")]
pub fn capital_structure_summary_table(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.CapitalStructureSummary | string"
    )]
    summary: JsValue,
) -> Result<JsValue, JsValue> {
    let summary: CapitalStructureSummary = from_js_json(&summary, "summary")?;
    crate::utils::to_js_table_numeric(&summary.to_table().map_err(to_js_err)?)
}

/// Run an absolute-priority (APR) EV-to-tranche recovery waterfall (mirrors Rust `recovery_waterfall`).
///
/// Sizes default claims (balance plus optional accrued/arrears and revolver default draw policy),
/// deducts administrative/restructuring fees, adds eligible estate cash, pays by payment-class rank
/// and pro rata within a class (or by the liens and obligors of `spec.group`), detects fulcrum securities, and computes market-implied creation multiples when
/// secondary prices are provided.
/// @param results - Evaluated `StatementResult` (object or JSON) containing `cs_cashflows` and configured EBITDA/cash nodes.
/// @param model - `FinancialModelSpec` (object or JSON) defining the capital structure, payment classes, and period plan.
/// @param spec - `RecoveryWaterfallSpec` (object or JSON) naming `summary_config`, valuation `cases`, `admin_cost_fraction`, `include_cash`, `include_accrued_interest`, `revolver_default_draw`, and optional `market_prices_pct`. An optional `group` states the legal entities, collateral pools, each tranche's liens and obligors, intercompany loans and `cash_entity`; every case then uses `group_values`.
/// @returns `RecoveryWaterfallReport` plain object with sized `claims` and per-case APR recovery `cases`.
/// @throws Error with kind `validation` if inputs are malformed, `cases` is empty, `admin_cost_fraction` is outside `[0, 1]`, EBITDA-multiple cases lack positive LTM EBITDA, or `group` and the case values do not fit each other.
#[wasm_bindgen(
    js_name = recoveryWaterfall,
    unchecked_return_type = "generated.statements_analytics.RecoveryWaterfallReport"
)]
pub fn recovery_waterfall(
    #[wasm_bindgen(unchecked_param_type = "StatementResult | string")] results: JsValue,
    #[wasm_bindgen(unchecked_param_type = "JsonInput")] model: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.RecoveryWaterfallSpec | string"
    )]
    spec: JsValue,
) -> Result<JsValue, JsValue> {
    let results: StatementResult = from_js_json(&results, "results")?;
    let model = crate::api::statements::load_model(&model, "model")?;
    let spec: RecoveryWaterfallSpec = from_js_json(&spec, "spec")?;
    to_js_value(
        &finstack_quant_statements_analytics::analysis::recovery_waterfall(&results, &model, &spec)
            .map_err(to_js_err)?,
    )
}

/// One row per recovery valuation case (mirrors Rust `RecoveryWaterfallReport::cases_table`).
///
/// Twin of Python `RecoveryWaterfallReport.cases_table`.
/// @param report - `RecoveryWaterfallReport` plain object or JSON string returned by `recoveryWaterfall`.
/// @returns `TableEnvelope` with columns `case`, `enterprise_value`, `admin_costs`, `eligible_cash`, `distributable_value`, `total_claims`, `total_recovered`, `total_recovery_fraction` (null without claims), `residual_equity_value` (amounts in the report currency) and `fulcrum` (fulcrum tranche ids joined by `", "`).
/// @throws Error with kind `validation` if `report` does not match the `RecoveryWaterfallReport` schema.
#[wasm_bindgen(js_name = recoveryWaterfallCasesTable, unchecked_return_type = "TableEnvelope")]
pub fn recovery_waterfall_cases_table(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.RecoveryWaterfallReport | string"
    )]
    report: JsValue,
) -> Result<JsValue, JsValue> {
    let report: RecoveryWaterfallReport = from_js_json(&report, "report")?;
    crate::utils::to_js_table_numeric(&report.cases_table().map_err(to_js_err)?)
}

/// Long-format recovery waterfall table across all cases and tranches (mirrors Rust `RecoveryWaterfallReport::to_table`).
///
/// Twin of Python `RecoveryWaterfallReport.to_arrow` / `to_pandas`.
/// @param report - `RecoveryWaterfallReport` plain object or JSON string returned by `recoveryWaterfall`.
/// @returns `TableEnvelope` with columns `case`, `id`, `rank`, `payment_class`, `claim`, `recovered`, `recovery_fraction`, `shortfall`, `is_fulcrum`, `attachment_multiple`, `detachment_multiple`, and `equity_cushion_before_impairment`.
/// @throws Error with kind `validation` if `report` does not match the `RecoveryWaterfallReport` schema.
#[wasm_bindgen(js_name = recoveryWaterfallTable, unchecked_return_type = "TableEnvelope")]
pub fn recovery_waterfall_table(
    #[wasm_bindgen(
        unchecked_param_type = "generated.statements_analytics.RecoveryWaterfallReport | string"
    )]
    report: JsValue,
) -> Result<JsValue, JsValue> {
    let report: RecoveryWaterfallReport = from_js_json(&report, "report")?;
    crate::utils::to_js_table_numeric(&report.to_table().map_err(to_js_err)?)
}
