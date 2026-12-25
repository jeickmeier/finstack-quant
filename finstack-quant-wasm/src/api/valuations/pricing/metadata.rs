//! Standard metric, model, and field-unit metadata WASM implementations.

use crate::utils::input::{js_string, js_string_seq};
use crate::utils::{to_js_err, to_js_value};
use wasm_bindgen::prelude::*;

/// List all metric IDs in the standard metric registry.
/// @returns Canonical metric identifiers, sorted alphabetically.
/// @throws Error - Throws with kind `internal` if the metric identifier list cannot be converted to a JavaScript value.
#[wasm_bindgen(js_name = listStandardMetrics, unchecked_return_type = "string[]")]
pub fn list_standard_metrics() -> Result<JsValue, JsValue> {
    let ids = finstack_quant_valuations::pricer::list_standard_metrics();
    to_js_value(&ids)
}

/// List all standard metrics organized by group.
///
/// Returns a JSON object `{ group_name: [metric_id, ...], ... }` where
/// each key is a human-readable group name (e.g. "Pricing", "Greeks",
/// "Sensitivity") and the value is a sorted array of metric ID strings.
/// @returns Metric identifiers grouped by human-readable group name.
/// @throws Error - Throws with kind `internal` if the grouped metric registry cannot be converted to a JavaScript value.
#[wasm_bindgen(js_name = listStandardMetricsGrouped, unchecked_return_type = "Record<string, string[]>")]
pub fn list_standard_metrics_grouped() -> Result<JsValue, JsValue> {
    let map = finstack_quant_valuations::pricer::list_standard_metrics_grouped();
    to_js_value(&map)
}

/// List every metric the standard registry holds for one instrument type,
/// grouped by display category.
///
/// The per-instrument counterpart to `listStandardMetricsGrouped`: each group
/// keeps only the metrics the standard registry applies to `instrumentType`,
/// and groups left empty are omitted. Applicable metrics outside every display
/// group, such as `all_in_rate` or `parity`, are listed under
/// `"Instrument Specific"`. A listed metric is registered for the type; whether
/// it computes under a given pricing model or market still depends on that
/// model and market.
/// @param instrumentType - Canonical instrument-type tag, matched exactly in snake case (for example `"bond"`, `"fx_option"` or `"structured_credit"`); the same tag an instrument envelope carries in its `type` field.
/// @returns Applicable metric identifiers keyed by human-readable group name, each array sorted ascending.
/// @throws Error - Throws with kind `invalid_type` when `instrumentType` is not a string, and kind `validation` when it is not a known instrument type.
///
/// @example
/// ```typescript
/// import init, { valuations } from "finstack-quant-wasm";
/// await init();
/// const grouped = valuations.instruments.metricsForInstrument('structured_credit');
/// const offersWal = Object.values(grouped).some((ids) => ids.includes('wal'));
/// console.log(offersWal); // true
/// ```
#[wasm_bindgen(js_name = metricsForInstrument, unchecked_return_type = "Record<string, string[]>")]
pub fn metrics_for_instrument(
    #[wasm_bindgen(js_name = "instrumentType", unchecked_param_type = "string")]
    instrument_type: JsValue,
) -> Result<JsValue, JsValue> {
    let instrument_type = js_string(&instrument_type, "instrumentType")?;
    let map = finstack_quant_valuations::pricer::metrics_for_instrument(&instrument_type)
        .map_err(to_js_err)?;
    to_js_value(&map)
}

/// Describe canonical metric identifiers using Rust-owned units and coordinates.
/// @param keys - Canonical scalar or qualified wire keys in output order. A custom key has a unit only when Rust declares one; one the standard registry holds gets the group `"Instrument Specific"`, any other gets no group; malformed or obsolete encodings are rejected.
/// @returns Ordered records with original keys, decoded components, ordering coordinates, unit, display group and bucket eligibility. Optional normalization and denominator specify the economic scale. For futures_price, by_instrument supplies the quote convention by contract type.
/// @throws Error - Throws with kind `validation` for malformed canonical metric keys, kind `invalid_type` if `keys` is not a string array, or kind `internal` when serialization fails.
///
/// @example
/// ```typescript
/// import init, { valuations } from "finstack-quant-wasm";
/// await init();
/// const [ytm, bucket] = valuations.instruments.metricMetadata([
///   'ytm',
///   'bucketed_dv01::USD-OIS::10y',
/// ]);
/// console.log(ytm.unit, bucket.components, bucket.bucketed);
/// ```
#[wasm_bindgen(js_name = metricMetadata, unchecked_return_type = "MetricMetadata[]")]
pub fn metric_metadata(
    #[wasm_bindgen(unchecked_param_type = "string[]")] keys: JsValue,
) -> Result<JsValue, JsValue> {
    let keys = js_string_seq(&keys, "keys")?;
    let metadata = finstack_quant_valuations::pricer::metric_metadata(&keys).map_err(to_js_err)?;
    to_js_value(&metadata)
}

/// Wire names of the mutually exclusive price-driving market quotes.
///
/// Validation rejects more than one of these on a
/// `instrument_pricing_overrides.market_quotes` object, so a host editor can
/// clear the others when one is entered. Other quotes, such as
/// `implied_volatility`, are not in the set.
/// @returns Field names as they appear on the wire, in precedence order.
/// @throws Error - Throws a `computation` error only if the names cannot cross the boundary.
#[wasm_bindgen(js_name = priceDriverFields, unchecked_return_type = "string[]")]
pub fn price_driver_fields() -> Result<JsValue, JsValue> {
    to_js_value(&finstack_quant_valuations::instruments::pricing_overrides::price_driver_fields())
}

/// Units of the tranche break-even CDR, discount margin and OAS results.
///
/// Those solvers document their units in prose and do not state them on the wire.
/// Values are never rescaled.
/// @returns `TrancheSolveFieldUnits`: `breakeven_cdr` and `discount_margin`, each one `MetricFieldUnit`, and `oas`, one `MetricFieldUnit` per `OasResult` field in struct order.
#[wasm_bindgen(js_name = trancheSolveFieldUnits, unchecked_return_type = "TrancheSolveFieldUnits")]
pub fn tranche_solve_field_units() -> Result<JsValue, JsValue> {
    to_js_value(&finstack_quant_valuations::results::tranche_solve_field_units())
}

macro_rules! currency_field_units {
    ($($(#[$doc:meta])* $fn_name:ident as $js_name:ident => $ret:literal),+ $(,)?) => {
        $(
            #[finstack_quant_wasm_macros::plain_docs]
            $(#[$doc])*
            #[wasm_bindgen(js_name = $js_name, unchecked_return_type = $ret)]
            pub fn $fn_name(
                #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
            ) -> Result<JsValue, JsValue> {
                let currency = crate::utils::input::js_currency(&currency, "currency")?;
                to_js_value(&finstack_quant_valuations::results::$fn_name(currency))
            }
        )+
    };
}

currency_field_units!(
    /// Units of the scalar `TrancheMetrics` fields, in struct order.
    ///
    /// `TrancheMetrics` documents these units in prose and does not state them on
    /// the wire. Values are never rescaled.
    /// @param currency - ISO-4217 code of the result's `TrancheMetrics.currency`, in any ASCII case; it names the unit of `pv`, `accrued` and `cs01`.
    /// @returns One `MetricFieldUnit` per scalar field: the wire field name, its unit text and the Rust field that documents it. `tranche_id`, `currency` and the `metrics` map are not listed.
    /// @throws Error - Throws a `validation` error if `currency` is not a recognized ISO-4217 code.
    tranche_metric_field_units as trancheMetricFieldUnits => "MetricFieldUnit[]",
    /// Units of the `ScenarioCell` fields, the one place a host reads them from.
    ///
    /// Rates are decimals, the price is a clean percent of the tranche's current balance and
    /// the writedown is in currency units. Values are never rescaled.
    /// @param currency - ISO-4217 code of the result's `ScenarioTable.currency`, in any ASCII case; it names the unit of `writedown`.
    /// @returns `ScenarioTableFieldUnits`: `axes`, one `MetricFieldUnit` per swept input (`cpr`, `cdr`, `severity`), and `measures`, one per reported measure (`price`, `wal`, `writedown`), each in struct order.
    /// @throws Error - Throws a `validation` error if `currency` is not a recognized ISO-4217 code.
    scenario_table_field_units as scenarioTableFieldUnits => "ScenarioTableFieldUnits",
    /// Units of a structured-credit simulation's charted series, the one place a host reads them from.
    ///
    /// Coverage ratios, triggers and cushions are in times covered, credit enhancement
    /// is a decimal share of the collateral and excess spread an annual decimal of the opening pool
    /// balance. Values are never rescaled.
    /// @param currency - ISO-4217 code of the simulation's deal currency, in any ASCII case; it names the unit of `diverted_cash`.
    /// @returns `SimulationFieldUnits`: `coverage_tests`, one `MetricFieldUnit` per numeric coverage-test field (`ratio`, `trigger_level`, `cushion`) in struct order, and one each for `diverted_cash`, `credit_enhancement` and `excess_spread`.
    /// @throws Error - Throws a `validation` error if `currency` is not a recognized ISO-4217 code.
    simulation_field_units as simulationFieldUnits => "SimulationFieldUnits",
    /// Units of the `EquityMetrics` fields, the one place a host reads them from.
    ///
    /// The IRR is an annual decimal, the MOIC a multiple of the invested amount, the NAV a percent of the
    /// equity's current balance and cash-on-cash a decimal share of the invested amount. Values are never rescaled.
    /// @param currency - ISO-4217 code of the result's `currency`, in any ASCII case; it names the unit of `invested`.
    /// @returns `EquityMetricsFieldUnits`: one `MetricFieldUnit` each for `invested`, `irr`, `moic`, `nav_pct` and `cash_on_cash`, and `purchase_price` for the `purchasePricePct` argument of `equityMetrics`: percent of current balance, omitted means par.
    /// @throws Error - Throws a `validation` error if `currency` is not a recognized ISO-4217 code.
    equity_metrics_field_units as equityMetricsFieldUnits => "EquityMetricsFieldUnits",
    /// Units of the `BondQuoteSet` fields, in struct order, the one place a host reads them from.
    ///
    /// The set mixes currency prices, a percent-of-par price and decimal yields and spreads. Each field with a metric states that metric's unit, and `clean_price_pct`, which has none, states its quote convention. Values are never rescaled.
    /// @param currency - ISO-4217 code of the bond whose set is being labelled, in any ASCII case; it names the unit of `clean_price_currency` and `dirty_price_currency`.
    /// @returns One `MetricFieldUnit` per `BondQuoteSet` field in struct order: the wire field name, its unit text and the Rust field the unit is documented on.
    /// @throws Error - Throws a `validation` error if `currency` is not a recognized ISO-4217 code.
    bond_quote_set_field_units as bondQuoteSetFieldUnits => "MetricFieldUnit[]",
    /// Units of the `PoolReport` fields, the one place a host reads them from.
    ///
    /// `PoolStats` mixes a decimal coupon, a basis-point spread and a percent-point
    /// defaulted share. Values are never rescaled.
    /// @param currency - ISO-4217 code of the pool's base currency, in any ASCII case; it names the unit of `total_balance`, `undrawn_commitment` and each row's `balance`.
    /// @returns `PoolReportFieldUnits`: `total_balance` and `warf`, each one `MetricFieldUnit`; `stats`, one per `PoolStats` field in struct order; and `concentration`, one per numeric `PoolConcentrationEntry` field in struct order.
    /// @throws Error - Throws a `validation` error if `currency` is not a recognized ISO-4217 code.
    pool_report_field_units as poolReportFieldUnits => "PoolReportFieldUnits",
);

/// Deal families `StructuredCredit.newStandard` accepts, the one place a host reads them from.
///
/// @returns `StandardDealFamily[]` in `abs`, `clo`, `cmbs`, `rmbs` order: `deal_type`, the `newStandard` argument; `profile_id`, the registry profile supplying the family's frequency and credit assumptions; and `example`, complete `StandardDealParams` that `newStandard` accepts for the family, with its id, tranche ids and `pool.deal_type` naming the family.
/// @throws Error - Throws a `validation` error if an example cannot be constructed, which its fixed inputs do not trigger.
#[wasm_bindgen(js_name = standardDealFamilies, unchecked_return_type = "StandardDealFamily[]")]
pub fn standard_deal_families() -> Result<JsValue, JsValue> {
    to_js_value(&finstack_quant_valuations::instruments::fixed_income::structured_credit::standard_deal_families().map_err(crate::utils::to_js_err)?)
}

/// List every pricing model key registered in the standard pricer registry.
///
/// The list is registry-derived rather than enum-derived, so it reflects real
/// dispatch coverage: a model with no registered pricer is omitted. Returns a
/// sorted array of canonical keys (`"discounting"`, `"rates_credit"`, …)
/// accepted by the `model` argument of `priceInstrument`.
/// @returns Returns the resulting `string[]` collection in ascending model-key order.
/// @throws Error - Throws with kind `internal` if the model key list cannot be converted to a JavaScript value.
#[wasm_bindgen(js_name = listModels, unchecked_return_type = "string[]")]
pub fn list_models() -> Result<JsValue, JsValue> {
    let models = finstack_quant_valuations::pricer::list_models();
    to_js_value(&models)
}

/// List the standard registry's pricing models grouped by instrument type.
///
/// Returns a JSON object `{ instrument_type: [model_key, ...], ... }`. Only
/// instrument types with at least one registered pricer appear, and each entry
/// lists only the models that can actually price that instrument. The
/// `"bond"` entry includes `"discounting"`, `"hazard_rate"`, `"tree"`, and
/// `"rates_credit"`.
/// @returns Returns the resulting `Record<string, string[]>` value keyed by instrument type.
/// @throws Error - Throws with kind `internal` if the grouped model registry cannot be converted to a JavaScript value.
#[wasm_bindgen(js_name = listModelsGrouped, unchecked_return_type = "Record<string, string[]>")]
pub fn list_models_grouped() -> Result<JsValue, JsValue> {
    let grouped = finstack_quant_valuations::pricer::list_models_grouped();
    to_js_value(&grouped)
}
