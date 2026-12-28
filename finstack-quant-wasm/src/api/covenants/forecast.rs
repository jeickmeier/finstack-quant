//! Covenant forecasting over dated metric rows.

use super::engine::JsCovenantEngine;
use crate::utils::input::json_text;
use crate::utils::wire::js_wire;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_covenants::{
    CovenantForecastConfig, CovenantSpec, DatedMetricSeries, DatedMetrics,
};
use wasm_bindgen::prelude::*;

/// Read `DatedMetrics` rows as a Rust dated metric series.
fn metric_series(metrics: &JsValue) -> Result<DatedMetricSeries, JsValue> {
    DatedMetricSeries::new(js_wire::<Vec<DatedMetrics>>(metrics, "metrics")?).map_err(to_js_err)
}

/// Forecast one covenant over the projected dates of dated metric projections.
///
/// @param spec - `CovenantSpec` wire object.
/// @param metrics - `DatedMetrics` rows (`{ date, is_actual?, metrics }`), in any order with unique dates. (Python takes a date-indexed DataFrame or Arrow table.)
/// @param config - Explicit `CovenantForecastConfig` wire object specifying `scope`, `mode`, and stochastic cutoff when applicable.
/// @returns `CovenantForecast` wire object with per-date outcomes, values, thresholds, headroom, probabilities, and sampling metadata.
/// @throws If `metrics` is empty, has no projected dates, repeats a date, or `spec`/`config` fails validation (kind `validation`).
#[wasm_bindgen(js_name = forecastCovenant, unchecked_return_type = "generated.covenants.CovenantForecast")]
pub fn forecast_covenant(
    #[wasm_bindgen(unchecked_param_type = "generated.covenants.CovenantSpec")] spec: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly generated.covenants.DatedMetrics[]")]
    metrics: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.covenants.CovenantForecastConfig | string")]
    config: JsValue,
) -> Result<JsValue, JsValue> {
    let spec = CovenantSpec::from_json(&json_text(&spec, "spec")?).map_err(to_js_err)?;
    let series = metric_series(&metrics)?;
    let config =
        CovenantForecastConfig::from_json(&json_text(&config, "config")?).map_err(to_js_err)?;
    to_js_value(
        &finstack_quant_covenants::forecast_covenant(&spec, &series, config).map_err(to_js_err)?,
    )
}

/// Forecast every covenant in `config.scope` over projected dates of dated metric projections.
///
/// Returns full per-date coverage alongside sorted base-case breaches and
/// stochastic probability alerts (`p > 0 && p >= breach_probability_cutoff`).
///
/// @param engine - `CovenantEngine` handle.
/// @param metrics - `DatedMetrics` rows (`{ date, is_actual?, metrics }`), in any order with unique dates. (Python takes a date-indexed DataFrame or Arrow table.)
/// @param config - Explicit `CovenantForecastConfig` wire object specifying `scope`, `mode`, and stochastic cutoff when applicable.
/// @returns `BatchCovenantForecast` wire object containing `config`, `sampling_meta`, `test_dates`, `coverage`, and `breaches`.
/// @throws If `metrics` is empty, has no projected dates, repeats a date, or the engine/configuration fails validation (kind `validation`).
#[wasm_bindgen(js_name = forecastBreaches, unchecked_return_type = "generated.covenants.BatchCovenantForecast")]
pub fn forecast_breaches(
    engine: &JsCovenantEngine,
    #[wasm_bindgen(unchecked_param_type = "readonly generated.covenants.DatedMetrics[]")]
    metrics: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.covenants.CovenantForecastConfig | string")]
    config: JsValue,
) -> Result<JsValue, JsValue> {
    let series = metric_series(&metrics)?;
    let config =
        CovenantForecastConfig::from_json(&json_text(&config, "config")?).map_err(to_js_err)?;
    to_js_value(
        &finstack_quant_covenants::forecast_breaches(&engine.inner, &series, config)
            .map_err(to_js_err)?,
    )
}
