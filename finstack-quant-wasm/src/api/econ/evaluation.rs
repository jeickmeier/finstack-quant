//! Point-in-time data and evaluation adapters.

use super::input::specification;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

// The default JS object serializer assigns through inherited setters, which
// drops "__proto__" in issuer and event dictionaries. JSON.parse defines
// own data properties for every key, including on nested result objects.
pub(super) fn keyed_result(value: &impl serde::Serialize) -> Result<JsValue, JsValue> {
    let json = serde_json::to_string(value).map_err(to_js_err)?;
    js_sys::JSON::parse(&json)
}

/// Select the latest available revision per entity and period and compute exact-period changes.
/// @param spec - Named columns, matching units, peers, positive lag and lead distances, and complete row revisions. Use signed days since 1970-01-01 for period ends, release dates and inclusive cutoffs. Periods are integer ordinals. Missing cells are null.
/// @returns Selected rows, zero-based source positions and exclusions, presence masks, lags, leads, differences and reasons for unavailable cells. Missing periods remain gaps.
/// @throws Error - Throws for invalid labels, dates, revision order, dimensions or distances, duplicate keys, nonfinite values or arithmetic overflow.
#[wasm_bindgen(js_name = sample, unchecked_return_type = "generated.econ.Sample")]
pub fn sample(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SampleSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::sample(&specification(&spec)?).map_err(to_js_err)?)
}

/// Generate quarterly borrower forecasts from the information available at each decision.
/// A decision's source_ids cover its latest snapshot. Each fit's evidence.kind selects
/// a dynamic equation, panel estimates or a direct quantile fit. For direct quantiles,
/// evidence.lineage records features, labels and current as zero-based positions in
/// its release_ids. Look up these IDs in the supplied release archive.
/// Historical exclusion reasons follow the input calendar order.
/// @param spec - Issuers, targets with units, model names, quarterly decisions and dated releases. Use fiscal quarter ordinals, nonnegative quarter horizons and signed days since 1970-01-01. Each cutoff precedes its decision. Supply a fiscal calendar for forward horizons. Select seasonal, arima, dynamic, pooled, mixed, nardl, within, quantile or a named external model. The training window expands by default. Use nowcast.factor with named series and empty bridge rules to estimate joint macro factors. Optional driver scenarios, combinations and simulations use the same information cutoff.
/// @returns Scheduled rows, decisions and actual releases. Each row.point holds the schedule ID, model, issue day, prediction in target units, quantiles and crossing flag. Unavailable points have a null value and an explanatory reason. The row records source_available separately from issue day and reserves distribution for simulation diagnostics. Pass selected points as forecasts to evaluateForecasts and keep base releases in actuals. Inspect nowcast.attempts for historical cutoffs, first-release IDs, statuses and reasons. Comparable refit failures withhold covariance and dependent simulation without changing current nowcasts. With previous_cutoff, each pending row reports revision, news and refit effects or an update_reason. Issuer names are own enumerable keys in intercept and excluded-peer objects.
/// @throws Error - Throws for malformed inputs, invalid timing, duplicate identifiers, unsupported model settings, nonfinite values or excessive workspace.
#[wasm_bindgen(js_name = forecast, unchecked_return_type = "generated.econ.ForecastRun")]
pub fn forecast(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.QuarterlyForecastSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    keyed_result(&econ::forecast(&specification(&spec)?).map_err(to_js_err)?)
}

/// Explain a weighted forecast error or change between two borrower decisions.
/// @param spec - Target, fiscal period ordinal, decision day and named contributions with nonnegative weights summing to one. Supply actual releases, a later update or both. Express forecasts, realized-driver reruns and intermediate revised, news and assumption levels in the same target units. Use signed days since 1970-01-01, with each decision before the first release.
/// @returns Weighted forecast and per-model contributions. Available error decompositions use forecast minus actual and separate driver, borrower, unattributed and revision effects. Updates measure the later forecast minus the original.
/// @throws Error - Throws for invalid weights, inconsistent model labels, incomplete releases, invalid timing, nonfinite values or arithmetic overflow.
#[wasm_bindgen(js_name = explainForecast, unchecked_return_type = "generated.econ.ForecastExplanation")]
pub fn explain_forecast(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ExplanationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::explain_forecast(&specification(&spec)?).map_err(to_js_err)?)
}

/// Compare scheduled forecasts from named models using the same decisions and realized outcomes.
/// @param spec - Two or more ordered model names (unique, nonblank, excluding "__proto__"), a quarterly (default) or monthly schedule, predictions and actual releases. Use fiscal period ordinals and days since 1970-01-01 for dates including origin_end, period_end and as_of. Issue by the cutoff before the decision. Forward decisions must fall on or before origin_end. Supply a value in target units or a failure reason. Keep crossed true if retaining only the median of crossed forecasts. For inference supply base_period before origin, base_id of the matching release in actuals available by issue and steps equal to target period minus base_period. Select first or latest (default) release and absolute (default) or squared loss. Optional moving-block bootstrap takes a seed, at least two replications and a positive block length in periods.
/// @returns Scheduled coverage, exclusions, source rows, quantile scores, calibration tests, pairwise comparisons and equal-issuer cohort summaries. Errors are forecast minus actual. A negative Diebold–Mariano loss difference favours the first model. Bartlett covariance includes calendar lags through tested_depth minus one. Nowcasts, post-close estimates and samples without a common verified depth receive descriptive scores only.
/// @throws Error - Throws for invalid schedule keys, model names, dates, predictions, inconsistent depth or release references, duplicate releases, malformed intervals, nonfinite values or arithmetic overflow.
#[wasm_bindgen(js_name = evaluateForecasts, unchecked_return_type = "generated.econ.ForecastEvaluation")]
pub fn evaluate_forecasts(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ForecastEvaluationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::evaluate_forecasts(&specification(&spec)?).map_err(to_js_err)?)
}

/// Evaluate event probabilities and review decisions on outcomes known by the cutoff.
/// @param spec - Outcome label, positive capacity per decision date and entity decisions with probabilities in [0, 1], policy flags and documented overrides. Use YYYY-MM-DD dates. Outcome availability defaults to maturity and censored defaults to false.
/// @returns Overall, segment, vintage and grade scores and decisions. Group labels are own enumerable object keys. Highest probabilities win, with ties and policy flags ordered by entity. Pending outcomes retain capacity but are excluded from scores. Lead times are in days. Unavailable metrics are null.
/// @throws Error - Throws for invalid labels, dates, probability, capacity, duplicate decisions, undocumented overrides or arithmetic overflow.
#[wasm_bindgen(js_name = evaluateEvents, unchecked_return_type = "generated.econ.EventEvaluation")]
pub fn evaluate_events(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EventEvaluationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    keyed_result(&econ::evaluate_events(&specification(&spec)?).map_err(to_js_err)?)
}
