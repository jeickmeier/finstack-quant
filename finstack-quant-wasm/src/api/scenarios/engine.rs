//! Scenario application and horizon-return WASM entry points.

use super::spec::{parse_config, scenario_spec};
use crate::api::core::market_context::load_market_text;
use crate::api::core::money::JsMoney;
use crate::utils::input::{js_string, json_text, opt_json_text};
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
/// Use `applyScenarioJson` for durable archives. JavaScript's object view
/// can lose integer versus float distinctions inside calibration records,
/// making a reserialized snapshot fail its c2 identity checks.
///
/// Returns a JavaScript object with `market` and `model` (the mutated
/// contexts as objects, not JSON strings), and a canonical `report` with `operations_applied`,
/// `user_operations`, `expanded_operations`, `changed_actions`, `unchanged_actions`,
/// `changed_effects`, `actions` (ordered deliveries), `statements` (the checked evaluation when active),
/// `hierarchy_selections` (compatible
/// targets in authored and placement order, including suppressed matches),
/// `changes` (a
/// `ScenarioChangeManifest`), `warnings`, `meta` (a `ResultsMeta` audit stamp
/// carrying the numeric profile and known execution facts; omitted when
/// absent), and `time_roll` (a `RollForwardReport`, only present when the
/// scenario contained a `time_roll_forward` operation).
///
/// When the last payment falls strictly inside the roll window, that
/// instrument's carry uses the last payment date for both the closing mark
/// and the end of the cash window. The scenario remains at the roll horizon.
/// FX forwards and swaps preserve principal exchanges in each leg's currency.
/// Other instruments report period cash in the opening mark currency and may
/// recognize entitlements before payment. `total_carry` excludes failed rows
/// and sums successful rows by currency without further FX conversion.
///
/// Optional instrument envelopes are copied and returned in `instruments`, in
/// input order. The Rust engine rejects instrument-scoped operations without
/// an inventory. Supply a calendar for adjusted rolls unless weekends-only
/// Modified Following is explicitly elected.
/// @param scenarioJson - `ScenarioSpec` object or JSON text to validate and apply.
/// @param marketJson - Canonical market context object or JSON text supplying curves, quotes, and FX data.
/// @param asOf - ISO-8601 valuation date used to resolve date-dependent market data.
/// @param modelJson - Optional `FinancialModelSpec` object or JSON text. A forecast seed is a decimal string. Omit for market-only scenarios.
/// @param instrumentsJson - Optional array (or JSON text array) of canonical instrument envelopes; required for instrument shocks and returned as shocked copies in input order.
/// @param configJson - Optional `FinstackConfig` object or JSON text; requested policies do not establish applied rounding. Omit for the library default.
/// @param options - Optional scenario controls including calendar_id for adjusted rolls and statements with cutoff, ordered bindings and optional checks when evaluating a statement model. Set replay_build_id to the caller-attested immutable deployment identity to archive the exact opening inputs for replay.
/// @returns Checked snapshot with scenario, valuation dates, final market, optional model and instruments, report and c2 identities. Model nodes retain their declaration order. Elected replay archives include the original market and holdings.
/// @throws FinstackError for a malformed or invalid scenario (checked before the market is parsed), malformed market, model, instrument, or configuration JSON, instrument-scoped operations without `instrumentsJson`, a model that fails semantic validation (`FinancialModelSpec::from_json`), an invalid ISO `asOf` date, an invalid scenario operation, missing market objects or hierarchy context, a statement operation or rate binding without a model or naming a missing node or curve, a forecast shock with no forecast period to change, or serialization failure. Unresolved active equity identifiers and instrument filters also abort application.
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
    #[wasm_bindgen(unchecked_optional_param_type = "generated.scenarios.ScenarioOptions | string")]
    options: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let result = run_application(
        &scenario_json,
        &market_json,
        &as_of,
        model_json.as_ref(),
        instruments_json.as_ref(),
        config_json.as_ref(),
        options.as_ref(),
    )?;
    crate::utils::to_js_value(result.to_envelope())
}

/// Apply a scenario and preserve the checked application envelope as original Rust JSON text.
/// Pass this text directly to `parseApplicationResult` or `applicationResultReplay`.
/// Parsing and reserializing through JavaScript can change numeric tokens
/// inside calibration records covered by the c2 digest.
/// Carry uses the same cash currencies and last-payment cutoffs as `applyScenario`.
/// @param scenarioJson - Scenario specification object or JSON text to validate and execute.
/// @param marketJson - Opening market state object or JSON text containing the required curves and quotes.
/// @param asOf - ISO-8601 opening valuation date for pricing and rolls.
/// @param modelJson - Optional statement model object or JSON text, required by statement actions.
/// @param instrumentsJson - Optional inventory of instrument envelopes as an array or JSON text, required by instrument actions.
/// @param configJson - Optional pricing configuration object or JSON text. Omission selects Rust defaults.
/// @param options - Optional calendar, statement controls and replay_build_id. Set replay_build_id to an independently attested deployment identity to capture replay inputs.
/// @returns Original JSON text containing the checked final state, application report, c2 identities and any elected replay inputs.
/// @throws FinstackError for invalid inputs, missing market data, failed execution or serialization, or inconsistent evidence.
#[wasm_bindgen(js_name = applyScenarioJson)]
pub fn apply_scenario_json(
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
    #[wasm_bindgen(unchecked_optional_param_type = "generated.scenarios.ScenarioOptions | string")]
    options: Option<JsValue>,
) -> Result<String, JsValue> {
    let result = run_application(
        &scenario_json,
        &market_json,
        &as_of,
        model_json.as_ref(),
        instruments_json.as_ref(),
        config_json.as_ref(),
        options.as_ref(),
    )?;
    serde_json::to_string(result.to_envelope()).map_err(to_js_err)
}

fn run_application(
    scenario_json: &JsValue,
    market_json: &JsValue,
    as_of: &JsValue,
    model_json: Option<&JsValue>,
    instruments_json: Option<&JsValue>,
    config_json: Option<&JsValue>,
    options: Option<&JsValue>,
) -> Result<finstack_quant_scenarios::ApplicationResult, JsValue> {
    let spec = scenario_spec(scenario_json, "scenarioJson")?;
    let market_json: &str = &json_text(market_json, "marketJson")?;
    let model_json = model_json
        .filter(|model| !model.is_null() && !model.is_undefined())
        .map(|model| json_text(model, "modelJson"))
        .transpose()?;
    let as_of: &str = &js_string(as_of, "asOf")?;
    let instruments_json = opt_json_text(instruments_json, "instrumentsJson")?;
    let config = parse_config(config_json)?;
    let options = options
        .map(|value| crate::utils::input::from_js_json(value, "options"))
        .transpose()?;
    let market = load_market_text(market_json)?;
    let model = model_json
        .as_deref()
        .map(crate::api::statements::load_model_text)
        .transpose()?;
    let date = parse_iso_date(as_of)?;
    let instruments = extract_instruments(instruments_json)?;
    finstack_quant_scenarios::apply_scenario(
        &spec,
        market,
        date,
        model,
        instruments,
        config,
        options,
    )
    .map_err(to_js_err)
}

fn restore_application(
    value: &JsValue,
) -> Result<finstack_quant_scenarios::ApplicationResult, JsValue> {
    let json = json_text(value, "applicationJson")?;
    use finstack_quant_scenarios::ApplicationEnvelopeError;
    finstack_quant_scenarios::ApplicationResult::from_json(&json).map_err(|error| match error {
        ApplicationEnvelopeError::Json(e) => to_js_err(e),
        ApplicationEnvelopeError::Model(e) => to_js_err(e),
        ApplicationEnvelopeError::Instrument(e) => to_js_err(e),
        ApplicationEnvelopeError::Evidence(e) => to_js_err(e),
    })
}

/// Restore an applied snapshot through the bounded Rust loader.
/// @param applicationJson - Original `applyScenarioJson` text or an application envelope object preserving all c2 identities and number forms.
/// @returns Checked application snapshot with its optional executable manifest.
/// @throws FinstackError for malformed or unbounded inputs, invalid state, or inconsistent evidence.
#[wasm_bindgen(js_name = parseApplicationResult, unchecked_return_type = "ApplicationEnvelope")]
pub fn parse_application_result(
    #[wasm_bindgen(
        js_name = "applicationJson",
        unchecked_param_type = "ApplicationEnvelope | string"
    )]
    application_json: JsValue,
) -> Result<JsValue, JsValue> {
    let result = restore_application(&application_json)?;
    crate::utils::to_js_value(result.to_envelope())
}

/// Execute a captured application and require exact financial agreement on the producing build and target.
/// @param applicationJson - Original `applyScenarioJson` text or an identity-preserving application envelope object containing the elected opening inputs.
/// @param buildId - Independently attested immutable deployment identity covering the executable, dependencies, features, execution settings and data editions. Never copy this from the saved snapshot.
/// @returns Verified fresh result. Statement execution time may differ.
/// @throws FinstackError for an invalid snapshot, missing replay manifest, mismatched inputs or build, or an irreproducible result.
#[wasm_bindgen(js_name = applicationResultReplay, unchecked_return_type = "ApplicationEnvelope")]
pub fn application_result_replay(
    #[wasm_bindgen(
        js_name = "applicationJson",
        unchecked_param_type = "ApplicationEnvelope | string"
    )]
    application_json: JsValue,
    #[wasm_bindgen(js_name = "buildId", unchecked_param_type = "string")] build_id: JsValue,
) -> Result<JsValue, JsValue> {
    let result = restore_application(&application_json)?;
    let replayed = result
        .replay(&js_string(&build_id, "buildId")?)
        .map_err(to_js_err)?;
    crate::utils::to_js_value(replayed.to_envelope())
}

/// Apply a scenario and return the shocked pricing inputs for one instrument.
/// @param scenarioJson - `ScenarioSpec` object or JSON text to validate and apply.
/// @param marketJson - Opening v1 market state as an object or canonical JSON text.
/// @param asOf - ISO-8601 opening valuation date used for pricing and time rolls.
/// @param instrumentJson - Canonical v1 instrument JSON. Rust loads it only when the scenario needs instruments.
/// @returns The application report, canonical shocked market JSON, effective date and instrument JSON. Market and time-roll-only applications preserve the supplied instrument text.
/// @throws FinstackError when the scenario, market, date or required instrument is invalid, an operation fails, a statement node or rate-binding curve is missing, or shocked contexts cannot be serialized. Unresolved active equity identifiers and instrument filters also abort application.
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
    let result = finstack_quant_scenarios::apply_scenario(
        &spec,
        market,
        date,
        None,
        instruments,
        None,
        None,
    )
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
    controls: finstack_quant_scenarios::HorizonControls,
}

fn parse_horizon_inputs(
    instrument_json: &JsValue,
    market_json: &JsValue,
    as_of: &JsValue,
    scenario_json: &JsValue,
    config_json: Option<&JsValue>,
    controls: &JsValue,
) -> Result<ParsedHorizonInputs, JsValue> {
    let instrument_json = json_text(instrument_json, "instrumentJson")?;
    let market_json = json_text(market_json, "marketJson")?;
    let as_of = js_string(as_of, "asOf")?;
    let scenario = scenario_spec(scenario_json, "scenarioJson")?;
    let config = parse_config(config_json)?;
    let controls = crate::utils::input::from_js_json(controls, "controls")?;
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
        controls,
    })
}

/// Normalize cash-inclusive holder P&L into holding-period and ACT/365F annual returns.
///
/// @param initialValue - Exact opening holder mark in major currency units. Nonpositive marks make both returns unavailable.
/// @param totalPnl - Signed profit or loss including eligible settlements in the same currency and units as the opening mark.
/// @param start - Opening civil date in ISO YYYY-MM-DD format.
/// @param end - Closing civil date on or after the opening date in ISO YYYY-MM-DD format.
/// @returns Decimal fractions or null when unavailable. Same-day and excess-loss returns have no annual equivalent. Exact wipeout over positive days annualizes to -1.
/// @throws TypeError for non-string endpoints. FinstackError for invalid or reversed dates, mixed currencies, or an annual return that cannot be represented without overflow or a false wipeout.
#[wasm_bindgen(js_name = normalizeHorizonReturn, unchecked_return_type = "generated.scenarios.HorizonReturns")]
pub fn normalize_horizon_return(
    #[wasm_bindgen(js_name = "initialValue")] initial_value: &JsMoney,
    #[wasm_bindgen(js_name = "totalPnl")] total_pnl: &JsMoney,
    #[wasm_bindgen(unchecked_param_type = "string")] start: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] end: JsValue,
) -> Result<JsValue, JsValue> {
    let returns = finstack_quant_scenarios::normalize_horizon_return(
        initial_value.inner,
        total_pnl.inner,
        parse_iso_date(&js_string(&start, "start")?)?,
        parse_iso_date(&js_string(&end, "end")?)?,
    )
    .map_err(to_js_err)?;
    crate::utils::to_js_value(&returns)
}

/// Compute horizon total return under a scenario.
///
/// Applies a scenario specification to project an instrument forward, then
/// decomposes the resulting P&L using factor-based attribution.
/// `settlement_cash` reports period cash in the opening mark currency.
/// The instrument may recognize an entitlement before payment. Use settlement
/// records to confirm actual payments.
/// @param instrumentJson - Canonical `finstack_quant.instrument/1` envelope object or JSON text.
/// @param marketJson - Market context object or JSON text.
/// @param asOf - Valuation date (ISO 8601).
/// @param scenarioJson - `ScenarioSpec` object or JSON text.
/// @param controls - Supply method, execution_policy, full_cross_attribution, residual_abs (native currency) and residual_fraction (decimal fraction of absolute P&L). All five must be present and non-null. Both budgets must be nonnegative. Select scheduling independently. Only Parallel admits pairwise effects. Set calendar_id for a named adjustment calendar. An optional model selects the registered pricer for both marks and all factor repricings. Omission uses the instrument's own model. A residual exceeding both limits fails.
/// @param configJson - Optional `FinstackConfig` object or JSON text for horizon analysis; omit to use defaults.
/// @returns The `HorizonReport` with exact-decimal Money objects and Rust's summary of total, annualized and factor returns. `explain` is the Rust display text, and `attributionBuckets` lists the money buckets in result order with signed percentage-point shares of total P&L. Undefined returns and shares are null. Total return and factor contributions require positive initial value and matching P&L currency; annualization also requires a positive horizon and total return at or above -100%.
/// @throws TypeError when controls is omitted or null. FinstackError for missing or null elections, a malformed or invalid scenario, malformed instrument, market, or configuration JSON, an invalid ISO `asOf` date, an unsupported attribution `method`, an unknown `calendar_id`, invalid, unsupported, or unresolved scenario operations, missing market data, pricing or attribution failures, or serialization failure.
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
    #[wasm_bindgen(unchecked_param_type = "generated.scenarios.HorizonControls | string")] controls: JsValue,
    #[wasm_bindgen(js_name = "configJson", unchecked_optional_param_type = "JsonInput")]
    config_json: Option<JsValue>,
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
        &controls,
    )?;

    let result = finstack_quant_scenarios::compute_horizon_return(
        &inputs.instrument,
        &inputs.market,
        inputs.as_of,
        &inputs.scenario,
        inputs.controls,
        inputs.config,
    )
    .map_err(to_js_err)?;

    crate::utils::to_js_value(&ReportProjection {
        report: result.report(),
        explain: result.to_string(),
        attribution_buckets: result.get_attribution().pct_of_total_by_bucket(),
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
/// @param scenarioJson - The horizon without the move, usually a `time_roll_forward` holding period, as a `ScenarioSpec` object or JSON. It must not already contain a `curve_parallel_bp` of the curve `shiftJson` names, directly or through the hierarchy, and its roll must apply shocks. First pass any catalogue template or component through `composeScenarios("trial_id", [component])` to give the trial and result their own ID while retaining the source blocks.
/// @param shiftJson - A `curve_parallel_bp` operation naming the curve to move; its `bp` is the far end of the search (the breakeven is sought between 0 bp and `bp`).
/// @param controls - Supply method, execution_policy, full_cross_attribution, residual_abs (native currency) and residual_fraction (decimal fraction of absolute P&L). All five must be present and non-null. Both budgets must be nonnegative. Select scheduling independently. Only Parallel admits pairwise effects. Set calendar_id for a named adjustment calendar. An optional model selects the registered pricer for both marks and all factor repricings. Omission uses the instrument's own model. A residual exceeding both limits fails.
/// @param configJson - Optional FinstackConfig JSON; omit to use defaults.
/// @returns `shift_bp`, the breakeven size in basis points, and `result`, the horizon result there.
/// @throws TypeError when controls is omitted or null. FinstackError for missing or null elections, malformed inputs, a shift that is not a nonzero `curve_parallel_bp`, a scenario that retains a registered ID, already moves the same curve in parallel or rolls with `apply_shocks` false, no sign change of the horizon P&L between 0 bp and `bp`, an unknown calendar, missing market data, or pricing failures.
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
    #[wasm_bindgen(unchecked_param_type = "generated.scenarios.HorizonControls | string")] controls: JsValue,
    #[wasm_bindgen(js_name = "configJson", unchecked_optional_param_type = "JsonInput")]
    config_json: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let inputs = parse_horizon_inputs(
        &instrument_json,
        &market_json,
        &as_of,
        &scenario_json,
        config_json.as_ref(),
        &controls,
    )?;
    let shift: finstack_quant_scenarios::OperationSpec =
        crate::utils::input::from_js_json(&shift_json, "shiftJson")?;
    let breakeven = finstack_quant_scenarios::horizon_breakeven(
        &inputs.instrument,
        &inputs.market,
        inputs.as_of,
        &inputs.scenario,
        &shift,
        inputs.controls,
        inputs.config,
    )
    .map_err(to_js_err)?;
    crate::utils::to_js_value(&breakeven)
}
