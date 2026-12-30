//! Dated signal, return and announcement studies.

use super::input::specification;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Measure signal decay against benchmark returns across holding horizons.
/// @param spec - Supply dated signals in names order, including membership as known at each decision. Select one signal for sorting. Use simple decimal returns of at least -1 for securities, benchmark and cash, including exit proceeds in the last security return. The latest return revisions and exits available by as_of determine outcomes. Specify distinct positive horizons and distinct nonnegative entry delays in periods, at least two quantiles and level in (0, 1). Missing returns leave outcomes unavailable and never imply an exit.
/// @returns Correlations, bucket returns and slopes by horizon. Terminal proceeds earn cash after exit. Arithmetic excess returns can fall below -1. Automatic Parzen inference uses a Student approximation and requires 16 disjoint holding windows, six effective date blocks and more dates than the bandwidth. Unsupported tests are null with a reason.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws when names, release dates or vintages conflict, an exit repeats, a return is below -1 or the horizons, delays, quantiles or confidence level are invalid. Also throws if compounding or cross-sectional estimates exceed numerical range.
/// @see Fama and MacBeth (1973). Risk, Return, and Equilibrium: Empirical Tests. https://doi.org/10.1086/260061
#[wasm_bindgen(js_name = evaluateSignals, unchecked_return_type = "generated.econ.EvaluateSignalsFit")]
pub fn evaluate_signals(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EvaluateSignalsSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::evaluate_signals(&specification(&spec)?).map_err(to_js_err)?)
}

/// Tabulate a signal evaluation: one row per holding period and entry delay.
///
/// Free-function twin of Python `EvaluateSignalsFit.to_arrow` (Rust
/// `EvaluateSignalsFit::to_table`).
/// @param fit - `EvaluateSignalsFit` returned by `evaluateSignals`. Keep the horizon summaries with their original entry delays and missing estimates.
/// @returns `TableEnvelope` with columns `horizon`, `delay`, `dates`, `ic`, `rank_ic`, `bottom`, `top`, `spread` (decimal returns per holding period) and `spread_p_value`; missing estimates are `null`. Rows follow requested horizon order, then ascending delay.
/// @throws TypeError - The fit must be a plain object. Arrays and JSON strings are invalid.
/// @throws Error - Throws if `fit` does not match the `EvaluateSignalsFit` schema.
#[wasm_bindgen(js_name = signalsTable, unchecked_return_type = "TableEnvelope")]
pub fn signals_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EvaluateSignalsFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::EvaluateSignalsFit::to_table)
}

/// Measure abnormal returns around issuer announcements.
/// @param spec - Supply strictly increasing trading sessions and aligned market and issuer simple decimal total returns of at least -1. Use null for a missing issuer return. Map each announcement to the first affected session, moving after-close news to the next session. Use at least three estimation sessions, a nonnegative gap before the event window, nonnegative before and after counts around the announcement and level in (0, 1).
/// @returns Daily abnormal returns and their sums in decimals by issuer and announcement. The mean includes overlapping complete windows. Missing observations invalidate affected windows. If issuer and session clusters or return precision cannot resolve variance, inference fields are null and unavailable gives the reason.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws when issuers or announcements within an issuer repeat, a session is unknown, no event is supplied or the returns, windows or confidence level are invalid. Also throws if market-model fitting or cumulative abnormal returns exceed numerical range.
/// @see MacKinlay (1997). Event Studies in Economics and Finance. https://ideas.repec.org/a/aea/jeclit/v35y1997i1p13-39.html
#[wasm_bindgen(js_name = eventStudy, unchecked_return_type = "generated.econ.EventStudyFit")]
pub fn event_study(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EventStudySpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::event_study(&specification(&spec)?).map_err(to_js_err)?)
}

/// Test return predictability with persistent predictors and evaluate historical forecasts.
/// @param spec - For N additive decimal returns supply N+1 consecutive integer periods and finite x rows with p named columns (p >= 1). Row i is frozen before return i. Use log returns for multi-period growth. For positive horizon h in periods choose the zero-based first_forecast origin from h + p + 1 through N - h.
/// @returns Full-sample IVX estimates for inference and expanding-window direct OLS forecasts against historical means. The unavailable field explains missing IVX uncertainty. A perfect or unresolved benchmark leaves out_of_sample_r2 as null with a separate reason in comparison_unavailable.
/// @throws TypeError - The specification is an array, JSON string or other non-object input.
/// @throws Error - Throws when the calendar has gaps, predictor rows or names are invalid, forecast windows lack support or the instruments or training design lose rank. Also throws if IVX estimation or forecast error calculations exceed numerical range.
/// @see Kostakis, Magdalinos and Stamatogiannis (2023). Taking Stock of Long-Horizon Predictability Tests: Are Factor Returns Predictable?. https://doi.org/10.1016/j.jeconom.2022.10.009
#[wasm_bindgen(js_name = predictive, unchecked_return_type = "generated.econ.PredictiveFit")]
pub fn predictive(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PredictiveSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::predictive(&specification(&spec)?).map_err(to_js_err)?)
}

/// Tabulate the walk-forward forecasts of a predictive test: one row per origin.
///
/// Free-function twin of Python `econ.predictive_table` (Rust `PredictiveFit::to_table`).
/// @param fit - `PredictiveFit` returned by `predictive`. Keep the stored forecasts and expanding historical benchmarks paired by forecast origin.
/// @returns `TableEnvelope` with columns `origin`, `target`, `training`, `forecast` (direct OLS), `benchmark` (expanding historical mean) and `actual` (realized sum), oldest origin first. The last three columns use additive return units.
/// @throws TypeError - The fit must be a plain object. Arrays and JSON strings are invalid.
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
/// @param fit - `EventStudyFit` returned by `eventStudy`. Include announcements without an estimate so their exclusion reasons remain visible.
/// @returns `TableEnvelope` with columns `issuer`, `session`, `overlaps`, `alpha` and `beta` (market model), `car` (cumulative abnormal return, decimal) and `unavailable` (reason for exclusion from the mean). Rows follow asset and announcement order. Missing estimates are `null`.
/// @throws TypeError - The fit must be a plain object. Arrays and JSON strings are invalid.
/// @throws Error - Throws if `fit` does not match the `EventStudyFit` schema.
#[wasm_bindgen(js_name = eventStudyTable, unchecked_return_type = "TableEnvelope")]
pub fn event_study_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EventStudyFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::EventStudyFit::to_table)
}
