//! Scenario application and horizon-return WASM entry points.

use super::spec::{parse_config, scenario_spec};
use crate::api::core::market_context::load_market_text;
use crate::utils::input::{js_opt_string, js_string, json_text, opt_json_text};
use crate::utils::{parse_iso_date, to_js_err};
use finstack_quant_attribution::PnlBucketShare;
use finstack_quant_core::Error;
use finstack_quant_scenarios::{ApplicationReport, HorizonReport};
use finstack_quant_valuations::instruments::json_loader::instrument_envelopes;
use wasm_bindgen::prelude::*;

fn extract_instruments(
    json: Option<String>,
) -> Result<Option<Vec<Box<dyn finstack_quant_valuations::instruments::Instrument>>>, JsValue> {
    json.as_deref()
        .map(finstack_quant_valuations::pricer::parse_boxed_instruments_from_json)
        .transpose()
        .map_err(to_js_err)
}

/// Apply a scenario to copied market data and an optional financial model.
///
/// Returns a JavaScript object with `market` and `model` (the mutated
/// contexts as objects, not JSON strings), and a canonical `report` with `operations_applied`,
/// `user_operations`, `expanded_operations`, `changes` (a
/// `ScenarioChangeManifest`), `warnings`, `meta` (a `ResultsMeta` audit stamp
/// carrying the numeric profile and known execution facts; omitted when
/// absent), and `time_roll` (a `RollForwardReport`, only present when the
/// scenario contained a `time_roll_forward` operation).
///
/// Optional instrument envelopes are copied and returned in `instruments`, in
/// input order. The Rust engine rejects instrument-scoped operations without
/// an inventory. No holiday calendar is supplied; business-day rolls adjust
/// without holiday information.
/// @param scenarioJson - `ScenarioSpec` object or JSON text to validate and apply.
/// @param marketJson - Canonical market context object or JSON text supplying curves, quotes, and FX data.
/// @param asOf - ISO-8601 valuation date used to resolve date-dependent market data.
/// @param modelJson - Optional `FinancialModelSpec` object or JSON text. A forecast seed is a decimal string. Omit for market-only scenarios.
/// @param instrumentsJson - Optional array (or JSON text array) of canonical instrument envelopes; required for instrument shocks and returned as shocked copies in input order.
/// @param configJson - Optional `FinstackConfig` object or JSON text; requested policies do not establish applied rounding. Omit for the library default.
/// @returns Mutated market and optional model after applying the scenario. Model nodes retain their declaration order.
/// @throws FinstackError for a malformed or invalid scenario (checked before the market is parsed), malformed market, model, instrument, or configuration JSON, instrument-scoped operations without `instrumentsJson`, a model that fails semantic validation (`FinancialModelSpec::from_json`), an invalid ISO `asOf` date, an invalid scenario operation, missing market objects or hierarchy context, a statement operation or rate binding without a model or naming a missing node or curve, a forecast shock with no forecast period to change, or serialization failure. An equity id or instrument filter that resolves to nothing is an `unresolved_target` warning, not an error.
#[wasm_bindgen(js_name = applyScenario, unchecked_return_type = "ApplicationEnvelope")]
pub fn apply_scenario(
    #[wasm_bindgen(js_name = "scenarioJson", unchecked_param_type = "JsonInput")]
    scenario_json: JsValue,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(js_name = "modelJson", unchecked_optional_param_type = "JsonInput")] model_json: Option<JsValue>,
    #[wasm_bindgen(
        js_name = "instrumentsJson",
        unchecked_optional_param_type = "JsonInput"
    )]
    instruments_json: Option<JsValue>,
    #[wasm_bindgen(js_name = "configJson", unchecked_optional_param_type = "JsonInput")]
    config_json: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let spec = scenario_spec(&scenario_json, "scenarioJson")?;
    let market_json: &str = &json_text(&market_json, "marketJson")?;
    let model_json = model_json
        .as_ref()
        .filter(|model| !model.is_null() && !model.is_undefined())
        .map(|model| json_text(model, "modelJson"))
        .transpose()?;
    let as_of: &str = &js_string(&as_of, "asOf")?;
    let instruments_json = opt_json_text(instruments_json.as_ref(), "instrumentsJson")?;
    let config = parse_config(config_json.as_ref())?;
    let market = load_market_text(market_json)?;
    let model = model_json
        .as_deref()
        .map(crate::api::statements::load_model_text)
        .transpose()?;
    let date = parse_iso_date(as_of)?;
    let instruments = extract_instruments(instruments_json)?;
    let result =
        finstack_quant_scenarios::apply_scenario(&spec, market, date, model, instruments, config)
            .map_err(to_js_err)?;
    let out = finstack_quant_scenarios::ApplicationEnvelope::from_contexts(
        result.report,
        &result.market,
        result.model.as_ref(),
        result.instruments.as_deref(),
    )
    .map_err(to_js_err)?;
    crate::utils::to_js_value(&out)
}

/// Apply a scenario and return the shocked pricing inputs for one instrument.
/// @param scenarioJson - `ScenarioSpec` object or JSON text to validate and apply.
/// @param marketJson - Opening v1 market state as an object or canonical JSON text.
/// @param asOf - ISO-8601 opening valuation date used for pricing and time rolls.
/// @param instrumentJson - Canonical v1 instrument JSON. Rust loads it only when the scenario needs instruments.
/// @returns The application report, canonical shocked market JSON, effective date and instrument JSON. Market and time-roll-only applications preserve the supplied instrument text.
/// @throws FinstackError when the scenario, market, date or required instrument is invalid, an operation fails, a statement node or rate-binding curve is missing, or shocked contexts cannot be serialized. An equity id or instrument filter that resolves to nothing is an `unresolved_target` warning, not an error.
#[wasm_bindgen(
    js_name = applyMarketScenario,
    unchecked_return_type = "{ report: ApplicationReport; marketJson: string; asOf: string; instrumentJson: string }"
)]
pub fn apply_market_scenario(
    #[wasm_bindgen(js_name = "scenarioJson", unchecked_param_type = "JsonInput")]
    scenario_json: JsValue,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(js_name = "instrumentJson", unchecked_param_type = "string")]
    instrument_json: JsValue,
) -> Result<JsValue, JsValue> {
    #[derive(serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct PricingInputs {
        report: ApplicationReport,
        market_json: String,
        as_of: String,
        instrument_json: String,
    }

    let spec = scenario_spec(&scenario_json, "scenarioJson")?;
    let market_json = json_text(&market_json, "marketJson")?;
    let as_of = js_string(&as_of, "asOf")?;
    let market = load_market_text(&market_json)?;
    let date = parse_iso_date(&as_of)?;
    let instrument_json = js_string(&instrument_json, "instrumentJson")?;
    let instruments = spec
        .requires_instruments()
        .then(|| {
            finstack_quant_valuations::pricer::parse_boxed_instrument_from_json(
                &instrument_json,
                None,
                None,
            )
            .map(|instrument| vec![instrument.into_boxed()])
        })
        .transpose()
        .map_err(to_js_err)?;
    let result =
        finstack_quant_scenarios::apply_scenario(&spec, market, date, None, instruments, None)
            .map_err(to_js_err)?;

    let market_json = serde_json::to_string(&result.market).map_err(to_js_err)?;
    let instrument_json = if spec.mutates_instruments() {
        let inventory = result.instruments.as_deref().unwrap_or_default();
        let envelopes = instrument_envelopes(inventory).map_err(to_js_err)?;
        let envelope = envelopes.first().ok_or_else(|| {
            to_js_err(Error::Internal(
                "scenario did not return its instrument".into(),
            ))
        })?;
        serde_json::to_string(envelope).map_err(to_js_err)?
    } else {
        instrument_json
    };
    crate::utils::to_js_value(&PricingInputs {
        as_of: result.report.effective_as_of(date).to_string(),
        report: result.report,
        market_json,
        instrument_json,
    })
}

struct ParsedHorizonInputs {
    instrument: std::sync::Arc<dyn finstack_quant_valuations::instruments::Instrument>,
    market: finstack_quant_core::market_data::context::MarketContext,
    as_of: finstack_quant_core::dates::Date,
    scenario: finstack_quant_scenarios::ScenarioSpec,
    config: Option<finstack_quant_core::config::FinstackConfig>,
    calendar_id: Option<String>,
}

fn parse_horizon_inputs(
    instrument_json: &JsValue,
    market_json: &JsValue,
    as_of: &JsValue,
    scenario_json: &JsValue,
    config_json: Option<&JsValue>,
    calendar_id: Option<&JsValue>,
) -> Result<ParsedHorizonInputs, JsValue> {
    let instrument_json = json_text(instrument_json, "instrumentJson")?;
    let market_json = json_text(market_json, "marketJson")?;
    let as_of = js_string(as_of, "asOf")?;
    let scenario = scenario_spec(scenario_json, "scenarioJson")?;
    let config = parse_config(config_json)?;
    let calendar_id = js_opt_string(calendar_id, "calendarId")?;
    let boxed = finstack_quant_valuations::pricer::parse_boxed_instrument_from_json(
        &instrument_json,
        None,
        None,
    )
    .map_err(to_js_err)?;
    Ok(ParsedHorizonInputs {
        instrument: std::sync::Arc::from(boxed.into_boxed()),
        market: load_market_text(&market_json)?,
        as_of: parse_iso_date(&as_of)?,
        scenario,
        config,
        calendar_id,
    })
}

/// Compute horizon total return under a scenario.
///
/// Applies a scenario specification to project an instrument forward, then
/// decomposes the resulting P&L using factor-based attribution.
/// @param instrumentJson - Canonical `finstack_quant.instrument/1` envelope object or JSON text.
/// @param marketJson - Market context object or JSON text.
/// @param asOf - Valuation date (ISO 8601).
/// @param scenarioJson - `ScenarioSpec` object or JSON text.
/// @param method - `AttributionMethod` wire value: a unit variant name such as `"parallel"` or `"metrics_based"`, an object such as `{ waterfall: ["carry", "rates_curves"] }` or `{ taylor: {} }`, or the same value as JSON text. Omit for the Rust default (`AttributionMethod::default()`, currently "parallel"). "metrics_based" calculates the canonical registry's applicable subset of default attribution metrics at the opening snapshot; metrics unsupported by the instrument type are omitted, and when a hazard curve of the instrument has no calibration recipe and that menu fails, the quote-space credit metrics are dropped with a note and credit-curve P&L flows to residual; any other failure calculating selected metrics throws.
/// @param configJson - Optional `FinstackConfig` object or JSON text for horizon analysis; omit to use defaults.
/// @param calendarId - Optional built-in holiday calendar (e.g. "nyse", "target") used to business-day adjust `time_roll_forward` targets under `business_days` mode. Omit for a weekends-only calendar; unknown identifiers throw.
/// @returns The `HorizonReport` with exact-decimal Money objects and Rust's summary of total, annualized and factor returns. `explain` is the Rust display text, and `attributionBuckets` lists the money buckets in result order with signed percentage-point shares of total P&L. Undefined returns and shares are null. Total return and factor contributions require positive initial value and matching P&L currency; annualization also requires a positive horizon and total return at or above -100%.
/// @throws FinstackError for a malformed or invalid scenario, malformed instrument, market, or configuration JSON, an invalid ISO `asOf` date, an unsupported attribution `method`, an unknown `calendarId`, invalid, unsupported, or unresolved scenario operations, missing market data, pricing or attribution failures, or serialization failure.
#[wasm_bindgen(
    js_name = computeHorizonReturn,
    unchecked_return_type = "HorizonReport & { explain: string; attributionBuckets: PnlBucketShare[] }"
)]
pub fn compute_horizon_return(
    #[wasm_bindgen(js_name = "instrumentJson", unchecked_param_type = "JsonInput")] instrument_json: JsValue,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(js_name = "scenarioJson", unchecked_param_type = "JsonInput")]
    scenario_json: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "JsonInput")] method: Option<JsValue>,
    #[wasm_bindgen(js_name = "configJson", unchecked_optional_param_type = "JsonInput")]
    config_json: Option<JsValue>,
    #[wasm_bindgen(js_name = "calendarId", unchecked_optional_param_type = "string")]
    calendar_id: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    // Intentional camelCase wrapper (`attributionBuckets`) matching
    // `attribution::PnlReportDetails` and `portfolio::PortfolioPnlReport`.
    #[derive(serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct ReportProjection<'a> {
        #[serde(flatten)]
        report: HorizonReport<'a>,
        explain: String,
        attribution_buckets: Vec<PnlBucketShare>,
    }

    let inputs = parse_horizon_inputs(
        &instrument_json,
        &market_json,
        &as_of,
        &scenario_json,
        config_json.as_ref(),
        calendar_id.as_ref(),
    )?;
    let attribution_method = crate::utils::wire::js_opt_wire(method.as_ref(), "method")?;

    let result = finstack_quant_scenarios::compute_horizon_return(
        &inputs.instrument,
        &inputs.market,
        inputs.as_of,
        &inputs.scenario,
        attribution_method,
        inputs.config,
        inputs.calendar_id.as_deref(),
    )
    .map_err(to_js_err)?;

    crate::utils::to_js_value(&ReportProjection {
        report: result.report(),
        explain: result.to_string(),
        attribution_buckets: result.attribution.pct_of_total_by_bucket(),
    })
}

/// Find the parallel curve move that makes an instrument's horizon P&L zero.
///
/// Adds `shift`, with its size replaced by the trial size, to the operations
/// of the scenario and solves (Brent, to 1e-6 bp) for the size at which the
/// horizon P&L of `computeHorizonReturn` is zero. A `par_cds` shift moves the
/// CDS quotes and recalibrates the hazard curve, so the breakeven is a spread
/// widening on the quote basis. The P&L, not the return, is solved.
/// @param instrumentJson - Canonical `finstack_quant.instrument/1` envelope.
/// @param marketJson - JSON-serialized `MarketContext`.
/// @param asOf - Opening valuation date (ISO 8601).
/// @param scenarioJson - The horizon without the move, usually a `time_roll_forward` holding period, as a `ScenarioSpec` object or JSON. It must not already contain a `curve_parallel_bp` of the curve `shiftJson` names, directly or through the hierarchy, and its roll must apply shocks.
/// @param shiftJson - A `curve_parallel_bp` operation naming the curve to move; its `bp` is the far end of the search (the breakeven is sought between 0 bp and `bp`).
/// @param configJson - Optional FinstackConfig JSON; omit to use defaults.
/// @param calendarId - Optional built-in holiday calendar for business-day roll adjustment; omit for weekends only.
/// @returns `shift_bp`, the breakeven size in basis points, and `result`, the horizon result there.
/// @throws For malformed inputs, a shift that is not a nonzero `curve_parallel_bp`, a scenario that already moves the same curve in parallel or rolls with `apply_shocks` false, no sign change of the horizon P&L between 0 bp and `bp`, an unknown calendar, missing market data, or pricing failures.
#[wasm_bindgen(
    js_name = horizonBreakeven,
    unchecked_return_type = "generated.scenarios.HorizonBreakeven"
)]
pub fn horizon_breakeven(
    #[wasm_bindgen(js_name = "instrumentJson", unchecked_param_type = "JsonInput")] instrument_json: JsValue,
    #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
    market_json: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(js_name = "scenarioJson", unchecked_param_type = "JsonInput")]
    scenario_json: JsValue,
    #[wasm_bindgen(js_name = "shiftJson", unchecked_param_type = "OperationSpec | string")]
    shift_json: JsValue,
    #[wasm_bindgen(js_name = "configJson", unchecked_optional_param_type = "JsonInput")]
    config_json: Option<JsValue>,
    #[wasm_bindgen(js_name = "calendarId", unchecked_optional_param_type = "string")]
    calendar_id: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let inputs = parse_horizon_inputs(
        &instrument_json,
        &market_json,
        &as_of,
        &scenario_json,
        config_json.as_ref(),
        calendar_id.as_ref(),
    )?;
    let shift: finstack_quant_scenarios::OperationSpec =
        crate::utils::input::from_js_json(&shift_json, "shiftJson")?;
    let breakeven = finstack_quant_scenarios::horizon_breakeven(
        &inputs.instrument,
        &inputs.market,
        inputs.as_of,
        &inputs.scenario,
        &shift,
        inputs.config,
        inputs.calendar_id.as_deref(),
    )
    .map_err(to_js_err)?;
    crate::utils::to_js_value(&breakeven)
}
