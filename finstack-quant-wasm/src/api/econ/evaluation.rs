//! Point-in-time data, forecasting kernels and evaluation adapters.

use super::input::{integers, matrix, nullable_numbers, specification};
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
/// @returns Selected rows, zero-based source positions, the left-out releases in input order as `{ source_row, id, reason }`, presence masks, lags, leads, differences and reasons for unavailable cells. Missing periods remain gaps.
/// @throws Error - Throws for invalid labels, dates, revision order, dimensions or distances, duplicate keys, nonfinite values or arithmetic overflow.
#[wasm_bindgen(js_name = sample, unchecked_return_type = "generated.econ.Sample")]
pub fn sample(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SampleSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::sample(&specification(&spec)?).map_err(to_js_err)?)
}

/// Select and fit a stationary quarterly ARDL equation by BIC on one common sample.
/// @param x - Finite driver matrix rows or flat row-major values matching `spec.names`.
/// @param y - Outcome values aligned with `x`, using `null` for missing quarters.
/// @param periods - Strictly increasing integer fiscal quarter ordinals aligned with `x` and `y` (Q1 divisible by 4).
/// @param spec - Driver names, candidate lag orders `(p, q)`, optional `seasonal` flag and optional `start` quarter ordinal.
/// @returns Selected stable lag order, terms, regression coefficients, design rank, dated residuals, excluded quarters, autoregressive spectral radius and candidate BIC scores.
/// @throws Error - Throws for invalid containers, non-numeric outcomes, non-integer periods, masked or misaligned rows, or if no candidate has stationary dynamics.
#[wasm_bindgen(js_name = ardl, unchecked_return_type = "generated.econ.ArdlFit")]
pub fn ardl(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly (number | null)[] | Float64Array")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly number[] | Int32Array")] periods: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ArdlSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::ArdlSpec = specification(&spec)?;
    let x = matrix(&x, "x", spec.names.len(), None)?;
    let y = nullable_numbers(&y, "y")?;
    let periods = integers(&periods, "periods")?;
    to_js_value(&econ::ardl(&x, &y, &periods, &spec).map_err(to_js_err)?)
}

/// Project deterministic conditional mean forecasts forward from a fitted ARDL equation.
/// @param fit - Frozen ARDL fit returned by `ardl`.
/// @param spec - Observed `(period, value)` history anchoring the recursion, `(period, values)` driver rows in fitted driver order and inclusive terminal quarter ordinal `end`.
/// @returns Chronological projected quarter ordinals and conditional mean forecasts in target units.
/// @throws Error - Throws for malformed inputs, incomplete history or drivers, nonfinite values, invalid terminal period or recursion overflow.
#[wasm_bindgen(js_name = predictArdl, unchecked_return_type = "generated.econ.ArdlPrediction")]
pub fn predict_ardl(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ArdlFit")] fit: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ArdlPredictionSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let fit: econ::ArdlFit = super::input::object(&fit, "fit")?;
    let spec: econ::ArdlPredictionSpec = specification(&spec)?;
    to_js_value(&econ::predict_ardl(&fit, &spec).map_err(to_js_err)?)
}

/// Estimate quarterly bridge equations (or mixed-frequency macro factors) on ragged monthly indicators with vintage matching.
/// @param spec - Target names, quarterly and monthly release archives, bridge aggregation rules (or optional `factor` settings paired with empty `rules`), requested quarter range `first`..`last`, closing day `period_end`, cutoffs in epoch days and minimum history and error counts.
/// @returns Ordered means, optional joint sample covariance, optional fitted `factor` state, per-row equation diagnostics and updates, historical refit `attempts`, matured error counts and excluded error periods.
/// @throws Error - Throws for invalid labels, dates, rules, aggregation weights, sample thresholds or numerical failure.
#[wasm_bindgen(js_name = nowcast, unchecked_return_type = "generated.econ.NowcastFit")]
pub fn nowcast(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.NowcastSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::nowcast(&specification(&spec)?).map_err(to_js_err)?)
}

/// Tabulate a nowcast: one row per quarterly target estimate.
///
/// Free-function twin of Python `econ.nowcast_table` (Rust `NowcastFit::to_table`).
/// @param fit - `NowcastFit` returned by `nowcast`.
/// @returns `TableEnvelope` with columns `period`, `target`, `value`, `observed`, `months_observed` (most visible months among the target's equations), `std_error` (square root of the covariance diagonal) and `reason`; absent values are `null`.
/// @throws Error - Throws if `fit` does not match the `NowcastFit` schema.
#[wasm_bindgen(js_name = nowcastTable, unchecked_return_type = "TableEnvelope")]
pub fn nowcast_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.NowcastFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::NowcastFit::to_table)
}

/// Fit a quarterly VAR by BIC and condition baseline paths on optional driver scenarios.
/// @param spec - Driver names, consecutive released `(period, values)` history, optional Gaussian prior moments, decision ordinal `current`, terminal ordinal `end`, `max_lags` (default 1) and named scenario restrictions.
/// @returns Baseline `"base"` macro path followed by successfully conditioned scenario paths and warnings for scenarios that could not be conditioned.
/// @throws Error - Throws for gapped or nonfinite history, invalid prior moments, unstable VAR dynamics, duplicate scenario keys or conditioning failure.
#[wasm_bindgen(js_name = conditionalVar, unchecked_return_type = "generated.econ.ConditionalVarFit")]
pub fn conditional_var(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ConditionalVarSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::conditional_var(&specification(&spec)?).map_err(to_js_err)?)
}

/// Select the latest release of each series and quarter visible at a cutoff.
///
/// A revision published on the cutoff day replaces earlier versions. Nothing is
/// carried forward: a quarter with no visible release of any requested series
/// has no row, and a series missing from a quarter is null in that row.
/// @param spec - `ReleasesAsOfSpec`: unsorted dated `releases` of any entity and series, the `entity` to select, distinct series `names` in output column order, inclusive last fiscal quarter ordinal `last` and inclusive information `cutoff` in whole days since 1970-01-01.
/// @returns One row per quarter in increasing order. `values` (in series units), source `ids` and publication days `available` follow `names`, with null where nothing was published by the cutoff.
/// @throws Error - Throws for a blank entity, blank or repeated names, and archives with blank labels, repeated source IDs, nonfinite values, inconsistent quarter ends or two releases of one series and quarter on the same day. Also throws when the table of visible quarters by names exceeds the workspace limit.
/// @example
/// ```ts
/// import { econ } from "finstack-quant-wasm";
/// const first = { id: "first", entity: "macro", name: "output", period: 8101, period_end: 20269, available: 20292, value: 0.010 };
/// const revised = { ...first, id: "revised", available: 20320, value: 0.012 };
/// const [row] = econ.releasesAsOf({ releases: [revised, first], entity: "macro", names: ["output"], last: 8101, cutoff: 20319 });
/// console.log(row.ids); // ["first"]
/// ```
#[wasm_bindgen(js_name = releasesAsOf, unchecked_return_type = "generated.econ.ReleaseRow[]")]
pub fn releases_as_of(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ReleasesAsOfSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::releases_as_of(&specification(&spec)?).map_err(to_js_err)?)
}

/// Append one macro path's mean driver rows to the released driver rows.
///
/// The result is the `drivers` input of `predictArdl` for that scenario: the
/// released rows unchanged, then one row per quarter from `path.first` through
/// `end` holding the path's means, reordered from `path.names` to `names`.
/// @param spec - `DriverSpliceSpec`: output driver `names` (for example a frozen ARDL fit's `spec.names`), released `drivers` rows as `[period, values]` strictly before `path.first`, one `path` from `conditionalVar` and the inclusive last quarter ordinal `end` inside the path.
/// @returns Driver rows as `[period, values]` pairs in `names` order: the released rows, then the path's means through `end`.
/// @throws Error - Throws for unknown or repeated names, released rows of the wrong width, nonfinite values, released periods that do not increase or reach `path.first`, and an `end` outside the path.
/// @example
/// ```ts
/// import { econ } from "finstack-quant-wasm";
/// const fit = econ.conditionalVar({
///   names: ["orders"],
///   history: Array.from({ length: 12 }, (_, i) => [i + 1, [((3 * (i + 1) + 1) % 7) * 0.01]]),
///   current: 12, end: 13, scenarios: [],
/// });
/// // fit.paths[0].first is 12, the pending decision quarter.
/// const rows = econ.spliceDrivers({ names: ["orders"], drivers: [[11, [0.06]]], path: fit.paths[0], end: 13 });
/// console.log(rows.map(([period]) => period)); // [11, 12, 13]
/// ```
#[wasm_bindgen(js_name = spliceDrivers, unchecked_return_type = "Array<[number, number[]]>")]
pub fn splice_drivers(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DriverSpliceSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::splice_drivers(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate forecast combination weights and aggregate point or empirical mixture forecasts.
/// @param spec - Combination rule (`equal`, `inverse_mse` or `granger_ramanathan`, window length), the last fitting nonnegative unit-sum least-squares weights without intercept, historical decisions with realized outcomes and predictions, optional current point forecasts, optional predictive draws and optional quantile probabilities.
/// @returns Estimated weights, model MSEs, retained and excluded decisions, combined point forecast, mixture quantiles and negative-outcome probability when available.
/// @throws Error - Throws for invalid model labels, window lengths, probabilities, decisions, forecasts or numerical overflow.
#[wasm_bindgen(js_name = combineForecasts, unchecked_return_type = "generated.econ.CombinationResult")]
pub fn combine_forecasts(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.CombinationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::combine_forecasts(&specification(&spec)?).map_err(to_js_err)?)
}

/// Simulate predictive ARDL distributions combining Gaussian macro draws and block-bootstrapped shocks.
/// @param spec - Frozen `ardl` fit, observed outcome history, pre-scenario historical drivers, joint `MacroPath` covering `path.first` through `end`, optional macro innovations and simulation settings (`seed`, `replications`, `retain_draws`).
/// @returns Chronological forecast steps with quantiles (`p10`, `p50`, `p90`), negative-outcome frequency, draw diagnostics and optional residual-dependence summary.
/// @throws Error - Throws for invalid fits, incomplete history or path coverage, invalid covariances, missing four-quarter blocks, bad simulation options or numerical failure.
#[wasm_bindgen(js_name = simulateArdl, unchecked_return_type = "generated.econ.ArdlSimulation")]
pub fn simulate_ardl(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ArdlSimulationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::simulate_ardl(&specification(&spec)?).map_err(to_js_err)?)
}

/// Explain a weighted forecast error or change between two borrower decisions.
/// @param spec - Target, fiscal period ordinal, decision day and named contributions with nonnegative weights summing to one. Supply actual releases, a later update or both. Express forecasts, realized-driver reruns and intermediate revised, news and assumption levels in the same target units. Use signed days since 1970-01-01, with each decision before the first release.
/// @returns Weighted forecast and per-model contributions, plus grouped `update` (later forecast and sequential revisions, news, assumptions, refit, reweight and membership changes) and `error` (`first_error`, optional `latest_error`, `driver_error`, `residual_error`, `unattributed` and release `revision`) breakdowns when requested.
/// @throws Error - Throws for invalid weights, inconsistent model labels, incomplete releases, invalid timing, nonfinite values or arithmetic overflow.
#[wasm_bindgen(js_name = explainForecast, unchecked_return_type = "generated.econ.ForecastExplanation")]
pub fn explain_forecast(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ExplanationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::explain_forecast(&specification(&spec)?).map_err(to_js_err)?)
}

/// Compare scheduled forecasts from named models using the same decisions and realized outcomes.
/// @param spec - Two or more ordered model names (unique, nonblank, excluding "__proto__"), a consecutive integer fiscal schedule, predictions and actual releases. Use fiscal period ordinals and days since 1970-01-01 for dates including origin_end, period_end and as_of. Issue by the cutoff before the decision. Forward decisions must fall on or before origin_end. Supply a value in target units or a failure reason. Keep crossed true if retaining only the median of crossed forecasts. For inference supply base_period before origin, base_id of the matching release in actuals available by issue and steps equal to target period minus base_period. Select first or latest (default) release and absolute (default) or squared loss. Optional moving-block bootstrap takes a seed, at least two replications and a positive block length in periods.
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

/// Tabulate conditional VAR driver means: one row per path and fiscal quarter.
///
/// Free-function twin of Python `econ.conditional_var_table` (Rust `ConditionalVarFit::to_table`).
/// @param fit - `ConditionalVarFit` returned by `conditionalVar`.
/// @returns `TableEnvelope` with columns `path` (scenario name, `"base"` first), `period` (fiscal quarter ordinal from each path's `first`) and one column per driver label holding its mean in original units; rows run in path order, then ascending quarter.
/// @throws Error - Throws if `fit` does not match the `ConditionalVarFit` schema, the paths disagree on drivers, a path's means are not whole quarters, or a driver is named `path` or `period`.
#[wasm_bindgen(js_name = conditionalVarTable, unchecked_return_type = "TableEnvelope")]
pub fn conditional_var_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ConditionalVarFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::ConditionalVarFit::to_table)
}

/// Tabulate an ARDL simulation: one row per simulated forecast quarter.
///
/// Uses the same Rust projection as Python `ArdlSimulation.to_arrow()`.
/// @param simulation - `ArdlSimulation` returned by `simulateArdl`.
/// @returns `TableEnvelope` with columns `period`, `p10`, `p50` and `p90` (simulated percentiles in target units, `null` when a replication failed), `negative_frequency` (share of draws below zero), `replications` and `successful`.
/// @throws Error - Throws if `simulation` does not match the `ArdlSimulation` schema.
#[wasm_bindgen(js_name = ardlSimulationTable, unchecked_return_type = "TableEnvelope")]
pub fn ardl_simulation_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ArdlSimulation")] simulation: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&simulation, "simulation", econ::ArdlSimulation::to_table)
}

/// Tabulate forecast accuracy: one row per comparison summary and model.
///
/// Free-function twin of Python `ForecastEvaluation.to_arrow` (Rust `ForecastEvaluation::to_scores_table`).
/// @param evaluation - `ForecastEvaluation` returned by `evaluateForecasts`.
/// @returns `TableEnvelope` with columns `issuer`, `target`, `unit`, `slot`, `scenario`, `horizon`, `matched`, `model`, `bias` (mean forecast minus actual), `mae`, `rmse` (target units) and `coverage` (`null` without intervals); rows follow the summaries, then model order.
/// @throws Error - Throws if `evaluation` does not match the `ForecastEvaluation` schema.
#[wasm_bindgen(js_name = forecastScoresTable, unchecked_return_type = "TableEnvelope")]
pub fn forecast_scores_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ForecastEvaluation")] evaluation: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(
        &evaluation,
        "evaluation",
        econ::ForecastEvaluation::to_scores_table,
    )
}

/// Tabulate forecast errors: one row per scheduled comparison and model.
///
/// Free-function twin of Python `ForecastEvaluation.to_errors_table` (Rust `ForecastEvaluation::to_errors_table`).
/// @param evaluation - `ForecastEvaluation` returned by `evaluateForecasts`.
/// @returns `TableEnvelope` with columns `schedule`, `issuer`, `target`, `period`, `horizon`, `model`, `error` (prediction minus the actual chosen by the release policy, target units; `null` when not scored), `reason`, `actual` (scored actual id) and `exclusion` (`null` when scored).
/// @throws Error - Throws if `evaluation` does not match the `ForecastEvaluation` schema.
#[wasm_bindgen(js_name = forecastErrorsTable, unchecked_return_type = "TableEnvelope")]
pub fn forecast_errors_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ForecastEvaluation")] evaluation: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(
        &evaluation,
        "evaluation",
        econ::ForecastEvaluation::to_errors_table,
    )
}

/// Tabulate review outcomes of an event evaluation: one row per group and selection rule.
///
/// Free-function twin of Python `econ.event_reviews_table` (Rust `EventEvaluation::to_table`).
/// @param evaluation - `EventEvaluation` returned by `evaluateEvents`.
/// @returns `TableEnvelope` with columns `dimension` (`overall`, `segment`, `vintage` or `grade`), `group` (`all` for overall), `rule` (`model`, `policy` or `overridden`), `reviewed`, `hits`, `false_alerts`, `missed`, `precision`, `recall` and `mean_lead_days` (`null` without hits).
/// @throws Error - Throws if `evaluation` does not match the `EventEvaluation` schema.
#[wasm_bindgen(js_name = eventReviewsTable, unchecked_return_type = "TableEnvelope")]
pub fn event_reviews_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EventEvaluation")] evaluation: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&evaluation, "evaluation", econ::EventEvaluation::to_table)
}

/// Tabulate a forecast explanation's update and error breakdowns.
///
/// Free-function twin of Python `ForecastExplanation.to_arrow` (Rust `ForecastExplanation::to_table`).
/// @param fit - `ForecastExplanation` returned by `explainForecast`.
/// @returns Long `TableEnvelope` with `section` (`update` or `error`), `component` and `value` (target units, null when absent).
/// @throws Error - Throws if `fit` does not match the `ForecastExplanation` schema.
#[wasm_bindgen(js_name = explainForecastTable, unchecked_return_type = "TableEnvelope")]
pub fn explain_forecast_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ForecastExplanation")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::ForecastExplanation::to_table)
}

/// Tabulate model errors in target units and fractional interval coverage.
/// @param fit - Complete ForecastSummary record with the original ordering and units.
/// @returns A TableEnvelope of model errors in target units and fractional interval coverage.
/// @throws Error - Throws for a malformed ForecastSummary or incompatible table dimensions.
#[wasm_bindgen(js_name = forecastSummaryTable, unchecked_return_type = "TableEnvelope")]
pub fn forecast_summary_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ForecastSummary")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::ForecastSummary::to_table)
}
