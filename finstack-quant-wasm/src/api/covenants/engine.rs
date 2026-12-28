//! `CovenantEngine` handle and the covenant package templates.

use crate::utils::input::{invalid_type, js_string, json_text};
use crate::utils::wire::{js_date, js_wire};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_covenants::{
    CovenantEngine, CovenantScope, CovenantSpec, CovenantWaiver, CovenantWindow, CureRecord,
    DatedMetrics, HashMapMetricSource, TrackingScope, templates,
};
use wasm_bindgen::prelude::*;

/// Parse a metric map (plain object or JSON) with the Rust strict metric-map parser.
fn metric_source(metrics: &JsValue) -> Result<HashMapMetricSource, JsValue> {
    HashMapMetricSource::from_json(&json_text(metrics, "metrics")?).map_err(to_js_err)
}

/// Covenant package: specifications, windows, waivers, tracking log, and breach history.
///
/// Add specifications, windows, and waivers, then evaluate metric values on a test
/// date with an explicit scope. `evaluate` and `evaluateSeries` are read-only;
/// `evaluateAndTrack` and `recordCure` update breach history atomically.
///
/// @example
/// ```typescript
/// import init, { covenants } from "finstack-quant-wasm";
/// await init();
/// const terms = (label: string) => ({
///   label,
///   scope: "maintenance" as const,
///   test_frequency: { count: 3, unit: "months" as const },
///   is_active: true,
///   cure_period_days: 30,
///   consequences: [],
/// });
/// const policy = {
///   rate_increase: "max_rate" as const,
///   cash_sweep: "max_fraction" as const,
///   cash_trap: "max_fraction" as const,
///   accelerate_maturity: "earliest_date" as const,
/// };
/// const specs = covenants.covenantTemplate({
///   kind: "cov_lite",
///   total_leverage: { terms: terms("max_total_leverage"), threshold: 7.0, metric_id: "total_leverage", denominator_metric_id: "ebitda" },
///   senior_leverage: { terms: terms("max_senior_leverage"), threshold: 4.5, metric_id: "senior_leverage", denominator_metric_id: "ebitda" },
///   negative_restriction: { terms: terms("negative"), description: "No additional liens" },
///   conflict_policy: policy,
/// });
/// const engine = new covenants.CovenantEngine(specs);
/// const reports = engine.evaluate({ total_leverage: 5.0, senior_leverage: 3.0, ebitda: 100 }, "2026-03-31", "maintenance");
/// if (reports.max_total_leverage?.outcome !== "passed") throw new Error("expected passed");
/// if (reports.negative?.outcome !== "requires_external_assessment") throw new Error("expected external");
/// engine.free();
/// ```
#[wasm_bindgen(js_name = CovenantEngine)]
#[derive(Clone, Debug, Default)]
pub struct JsCovenantEngine {
    pub(crate) inner: CovenantEngine,
}

#[wasm_bindgen(js_class = CovenantEngine)]
impl JsCovenantEngine {
    /// Create an engine with authored specifications and empty history.
    ///
    /// @param specs - Covenant specification wire objects in evaluation order. Omit them or pass null to start with an empty engine.
    /// @returns An engine containing the specifications and no windows, waivers, or breach history.
    /// @throws Error if a supplied value is not an array of covenant specifications.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(
            unchecked_optional_param_type = "readonly generated.covenants.CovenantSpec[] | null"
        )]
        specs: Option<JsValue>,
    ) -> Result<JsCovenantEngine, JsValue> {
        let specs = specs
            .filter(|value| !value.is_null() && !value.is_undefined())
            .map(|value| {
                if !js_sys::Array::is_array(&value) {
                    return Err(invalid_type(
                        "specs",
                        "expected an array of covenant specifications",
                    ));
                }
                js_wire::<Vec<CovenantSpec>>(&value, "specs")
            })
            .transpose()?
            .unwrap_or_default();
        Ok(Self {
            inner: CovenantEngine::new(specs),
        })
    }

    /// Build a covenant engine from a validated standard template.
    /// @param template - Standard template with explicit agreement terms and conflict policy.
    /// @returns An engine containing the authored covenant specifications.
    /// @throws Error if the template is malformed, omits operative fields, or contains an invalid threshold.
    #[wasm_bindgen(js_name = fromTemplate)]
    pub fn from_template(
        #[wasm_bindgen(unchecked_param_type = "generated.covenants.CovenantTemplate | string")]
        template: JsValue,
    ) -> Result<JsCovenantEngine, JsValue> {
        let template = templates::CovenantTemplate::from_json(&json_text(&template, "template")?)
            .map_err(to_js_err)?;
        Ok(Self {
            inner: CovenantEngine::from_template(&template).map_err(to_js_err)?,
        })
    }

    /// Add a covenant specification in place.
    ///
    /// @param spec - `CovenantSpec` wire object. Its covenant label is the report key and must be unique among specifications applicable on a test date.
    /// @throws If `spec` is not a valid `CovenantSpec` (kind `validation`).
    #[wasm_bindgen(js_name = addSpec)]
    pub fn add_spec(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "generated.covenants.CovenantSpec")] spec: JsValue,
    ) -> Result<(), JsValue> {
        self.inner.add_spec(js_wire::<CovenantSpec>(&spec, "spec")?);
        Ok(())
    }

    /// Add an inclusive replacement window overriding top-level specifications.
    ///
    /// @param window - `CovenantWindow` wire object with inclusive `start`, `end`, and replacement `covenants`.
    /// @throws If `window` is not a valid `CovenantWindow` (kind `validation`).
    #[wasm_bindgen(js_name = addWindow)]
    pub fn add_window(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "generated.covenants.CovenantWindow")]
        window: JsValue,
    ) -> Result<(), JsValue> {
        self.inner
            .add_window(js_wire::<CovenantWindow>(&window, "window")?);
        Ok(())
    }

    /// Add a waiver or threshold amendment in place.
    ///
    /// @param waiver - `CovenantWaiver` wire object: covenant id, effective and optional expiry dates, and an optional amended threshold (`null` means a full waiver).
    /// @throws If `waiver` is not a valid `CovenantWaiver` (kind `validation`).
    #[wasm_bindgen(js_name = addWaiver)]
    pub fn add_waiver(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "generated.covenants.CovenantWaiver")]
        waiver: JsValue,
    ) -> Result<(), JsValue> {
        self.inner
            .add_waiver(js_wire::<CovenantWaiver>(&waiver, "waiver")?);
        Ok(())
    }

    /// Check the engine configuration, windows, waivers, tracking log, and breach history.
    ///
    /// @throws If any specification, window, waiver, log entry, or breach record is invalid (kind `validation`).
    #[wasm_bindgen]
    pub fn validate(&self) -> Result<(), JsValue> {
        self.inner.validate().map_err(to_js_err)
    }

    /// Return every currently uncured breach episode in history order.
    ///
    /// @returns Array of uncured `CovenantBreach` wire objects.
    /// @throws If breach records cannot be serialized.
    #[wasm_bindgen(js_name = activeBreaches, unchecked_return_type = "generated.covenants.CovenantBreach[]")]
    pub fn active_breaches(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.active_breaches())
    }

    /// Record dated cure evidence against an uncured breach episode.
    ///
    /// @param episodeId - Stable breach episode identifier to close.
    /// @param record - `CureRecord` wire object with `cured_date`, `basis`, `evidence`, and optional `observed_value`.
    /// @throws If the episode is unknown or already cured, `cured_date` precedes the watermark, or evidence fails validation (kind `validation`).
    #[wasm_bindgen(js_name = recordCure)]
    pub fn record_cure(
        &mut self,
        #[wasm_bindgen(js_name = "episodeId", unchecked_param_type = "string")] episode_id: JsValue,
        #[wasm_bindgen(unchecked_param_type = "generated.covenants.CureRecord")] record: JsValue,
    ) -> Result<(), JsValue> {
        let episode_id = js_string(&episode_id, "episodeId")?;
        let record = js_wire::<CureRecord>(&record, "record")?;
        self.inner
            .record_cure(&episode_id, record)
            .map_err(to_js_err)
    }

    /// Evaluate every applicable covenant in `scope` on a test date (read-only).
    ///
    /// Missing observations are returned as `outcome: "incomplete"` rather than thrown.
    ///
    /// @param metrics - Metric values keyed by covenant metric identifier (plain object or JSON). Ratios use turns (`4.5` means 4.5x); monetary covenants require exact `Money` objects or decimal strings.
    /// @param asOf - ISO-8601 test date; selects active windows, waivers, schedules, and cure-period context.
    /// @param scope - Explicit `"maintenance"` or `"incurrence"` scope.
    /// @returns Covenant reports keyed by stable covenant instance key, in engine order.
    /// @throws If the engine is invalid, `scope` is invalid, or a read metric value is invalid (kind `validation`).
    #[wasm_bindgen(unchecked_return_type = "Record<string, generated.covenants.CovenantReport>")]
    pub fn evaluate(
        &self,
        #[wasm_bindgen(
            unchecked_param_type = "Record<string, generated.covenants.CovenantValue> | string"
        )]
        metrics: JsValue,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
        #[wasm_bindgen(unchecked_param_type = "generated.covenants.CovenantScope")] scope: JsValue,
    ) -> Result<JsValue, JsValue> {
        let source = metric_source(&metrics)?;
        let scope = js_wire::<CovenantScope>(&scope, "scope")?;
        let reports = self
            .inner
            .evaluate(&source, js_date(&as_of, "asOf")?, scope)
            .map_err(to_js_err)?;
        to_js_value(&reports)
    }

    /// Evaluate covenants in `tracking` scope and atomically update breach history.
    ///
    /// Identical replays are idempotent; conflicting replays and backdated
    /// mutations throw without modifying history.
    ///
    /// @param metrics - Metric values keyed by covenant metric identifier (plain object or JSON).
    /// @param asOf - ISO-8601 test date; also stamps new breach episodes.
    /// @param tracking - `TrackingScope` wire object: `{ kind: "maintenance" }` or `{ kind: "incurrence", action_id, occurrence_date }`.
    /// @returns Covenant reports keyed by stable covenant instance key, in engine order.
    /// @throws If the engine, `tracking`, or metric values are invalid, or history ordering/replay checks fail (kind `validation`).
    #[wasm_bindgen(js_name = evaluateAndTrack, unchecked_return_type = "Record<string, generated.covenants.CovenantReport>")]
    pub fn evaluate_and_track(
        &mut self,
        #[wasm_bindgen(
            unchecked_param_type = "Record<string, generated.covenants.CovenantValue> | string"
        )]
        metrics: JsValue,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
        #[wasm_bindgen(unchecked_param_type = "generated.covenants.TrackingScope")]
        tracking: JsValue,
    ) -> Result<JsValue, JsValue> {
        let tracking = js_wire::<TrackingScope>(&tracking, "tracking")?;
        let source = metric_source(&metrics)?;
        let reports = self
            .inner
            .evaluate_and_track(&source, js_date(&as_of, "asOf")?, tracking)
            .map_err(to_js_err)?;
        to_js_value(&reports)
    }

    /// Evaluate the engine in `scope` on each dated row of metric values (read-only).
    ///
    /// Rows are sorted chronologically by date; duplicate dates are rejected.
    ///
    /// @param metrics - `DatedMetrics` rows (`{ date, is_actual?, metrics }`).
    /// @param scope - Explicit `"maintenance"` or `"incurrence"` scope.
    /// @returns `DatedCovenantReports` rows (`{ as_of, is_actual?, reports }`), sorted ascending by date.
    /// @throws If the engine or `metrics` rows are invalid, or dates repeat (kind `validation`).
    #[wasm_bindgen(js_name = evaluateSeries, unchecked_return_type = "generated.covenants.DatedCovenantReports[]")]
    pub fn evaluate_series(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly generated.covenants.DatedMetrics[]")]
        metrics: JsValue,
        #[wasm_bindgen(unchecked_param_type = "generated.covenants.CovenantScope")] scope: JsValue,
    ) -> Result<JsValue, JsValue> {
        let rows = js_wire::<Vec<DatedMetrics>>(&metrics, "metrics")?;
        let scope = js_wire::<CovenantScope>(&scope, "scope")?;
        to_js_value(
            &self
                .inner
                .evaluate_series(&rows, scope)
                .map_err(to_js_err)?,
        )
    }

    /// Covenant specifications, in the order they were added.
    ///
    /// @returns `CovenantSpec` wire objects.
    /// @throws If the specifications cannot be serialized.
    #[wasm_bindgen(getter, unchecked_return_type = "generated.covenants.CovenantSpec[]")]
    pub fn specs(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.specs)
    }

    /// Inclusive replacement covenant windows.
    ///
    /// @returns `CovenantWindow` wire objects.
    /// @throws If the windows cannot be serialized.
    #[wasm_bindgen(getter, unchecked_return_type = "generated.covenants.CovenantWindow[]")]
    pub fn windows(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.windows)
    }

    /// Waivers and threshold amendments.
    ///
    /// @returns `CovenantWaiver` wire objects.
    /// @throws If the waivers cannot be serialized.
    #[wasm_bindgen(getter, unchecked_return_type = "generated.covenants.CovenantWaiver[]")]
    pub fn waivers(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.waivers)
    }

    /// Breach episodes written by `evaluateAndTrack`.
    ///
    /// @returns `CovenantBreach` wire objects, oldest first; each retains captured terms, cure rule/record, and applied consequence prefix.
    /// @throws If the breach history cannot be serialized.
    #[wasm_bindgen(getter, js_name = breachHistory, unchecked_return_type = "generated.covenants.CovenantBreach[]")]
    pub fn breach_history(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.breach_history)
    }

    /// Chronological tracking replay log recorded by `evaluateAndTrack`.
    ///
    /// @returns `TrackingRecord` wire objects in tracking order.
    /// @throws If the tracking log cannot be serialized.
    #[wasm_bindgen(getter, js_name = trackingLog, unchecked_return_type = "generated.covenants.TrackingRecord[]")]
    pub fn tracking_log(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.tracking_log)
    }
}

json_round_trip!(JsCovenantEngine, CovenantEngine, rust_json CovenantEngine);

/// Build the covenant specs of one standard package from explicit agreement terms.
///
/// @param template - `CovenantTemplate` object or JSON text with explicit terms, bindings, and `conflict_policy`.
/// @returns `CovenantSpec` wire objects in the package's documented order, ready for the `CovenantEngine` constructor.
/// @throws If the template is malformed, has duplicate keys or unknown fields, omits required terms, or violates DSCR tier ordering (kind `validation`).
#[wasm_bindgen(js_name = covenantTemplate, unchecked_return_type = "generated.covenants.CovenantSpec[]")]
pub fn covenant_template(
    #[wasm_bindgen(unchecked_param_type = "generated.covenants.CovenantTemplate | string")]
    template: JsValue,
) -> Result<JsValue, JsValue> {
    let template = templates::CovenantTemplate::from_json(&json_text(&template, "template")?)
        .map_err(to_js_err)?;
    to_js_value(&templates::covenant_template(&template).map_err(to_js_err)?)
}
