//! Dated signal, return and announcement studies.

use super::input::specification;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Measure signal decay against benchmark returns across holding horizons.
/// @param spec - Dated security signals and decimal returns, benchmark and exit information, and holding horizons in periods.
/// @returns Correlations, bucket returns and slopes by horizon. Terminal proceeds earn cash after exit. Arithmetic excess returns can fall below -1. Automatic Parzen inference uses a Student approximation and requires 16 disjoint holding windows, six effective date blocks and more dates than the bandwidth. Unsupported tests are null with a reason.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = evaluateSignals, unchecked_return_type = "generated.econ.EvaluateSignalsFit")]
pub fn evaluate_signals(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EvaluateSignalsSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::evaluate_signals(&specification(&spec)?).map_err(to_js_err)?)
}

/// Tabulate a signal evaluation: one row per holding period and entry delay.
///
/// Free-function twin of Python `econ.signals_table` (Rust
/// `EvaluateSignalsFit::to_table`).
/// @param fit - `EvaluateSignalsFit` returned by `evaluateSignals`.
/// @returns `TableEnvelope` with columns `horizon`, `delay`, `dates`, `ic`, `rank_ic`, `bottom`, `top`, `spread` (decimal returns per holding period) and `spread_p_value`; absent estimates are `null`.
/// @throws Error - Throws if `fit` does not match the `EvaluateSignalsFit` schema.
#[wasm_bindgen(js_name = signalsTable, unchecked_return_type = "TableEnvelope")]
pub fn signals_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EvaluateSignalsFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    let fit: econ::EvaluateSignalsFit = crate::utils::input::from_js_json(&fit, "fit")?;
    crate::utils::to_js_table_numeric(&fit.to_table().map_err(to_js_err)?)
}

/// Measure abnormal returns around issuer announcements.
/// @param spec - Ordered trading sessions, aligned decimal market and issuer returns, announcement dates and estimation and event windows in sessions.
/// @returns Daily and cumulative abnormal returns, their mean and overlap diagnostics. The mean test, standard error and bounds are null with a reason in unavailable when issuer and date clusters or the original return precision cannot resolve the variance.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = eventStudy, unchecked_return_type = "generated.econ.EventStudyFit")]
pub fn event_study(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EventStudySpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::event_study(&specification(&spec)?).map_err(to_js_err)?)
}

/// Test return predictability with persistent predictors and evaluate historical forecasts.
/// @param spec - N additive decimal returns, N+1 consecutive predictor rows, holding horizon in periods and zero-based first_forecast origin. Use log returns for multi-period growth.
/// @returns Full-sample IVX estimates, direct OLS forecasts and historical means. A perfect or numerically unresolved historical-mean benchmark leaves out_of_sample_r2 null with a reason in comparison_unavailable. Dated forecasts remain available.
/// @throws Error - Throws for malformed inputs, incompatible samples, nonfinite arithmetic or an unresolved fit.
#[wasm_bindgen(js_name = predictive, unchecked_return_type = "generated.econ.PredictiveFit")]
pub fn predictive(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PredictiveSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::predictive(&specification(&spec)?).map_err(to_js_err)?)
}

/// Tabulate the walk-forward forecasts of a predictive test: one row per origin.
///
/// Free-function twin of Python `econ.predictive_table` (Rust `PredictiveFit::to_table`).
/// @param fit - `PredictiveFit` returned by `predictive`.
/// @returns `TableEnvelope` with columns `origin`, `target`, `training`, `forecast` (direct OLS), `benchmark` (expanding historical mean) and `actual` (realized sum), in additive return units, oldest origin first.
/// @throws Error - Throws if `fit` does not match the `PredictiveFit` schema.
#[wasm_bindgen(js_name = predictiveTable, unchecked_return_type = "TableEnvelope")]
pub fn predictive_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PredictiveFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::PredictiveFit::to_table)
}

/// Tabulate an event study: one row per announcement.
///
/// Free-function twin of Python `econ.event_study_table` (Rust `EventStudyFit::to_table`).
/// @param fit - `EventStudyFit` returned by `eventStudy`.
/// @returns `TableEnvelope` with columns `issuer`, `session`, `overlaps`, `alpha` and `beta` (market model), `car` (cumulative abnormal return, decimal) and `unavailable`; absent estimates are `null`.
/// @throws Error - Throws if `fit` does not match the `EventStudyFit` schema.
#[wasm_bindgen(js_name = eventStudyTable, unchecked_return_type = "TableEnvelope")]
pub fn event_study_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EventStudyFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::EventStudyFit::to_table)
}
