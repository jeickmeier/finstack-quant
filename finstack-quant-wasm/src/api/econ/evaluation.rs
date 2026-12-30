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
/// @param spec - Supply distinct column names, matching units, unique peer IDs and complete releases with unique IDs. Use signed days since 1970-01-01 for period ends, publication days, inclusive period-end limit `data_cutoff` and inclusive publication cutoff `as_of`. Hold period end fixed and increase revision with publication day per entity and integer period. Use null for missing cells. Lag and lead are positive period counts. Leads can postdate their row, so freeze a separate vintage per historical decision.
/// @returns Latest eligible rows sorted by entity then period. `source_rows` holds their zero-based input indices. `positions` maps each input row to a selected position or null. Exclusions follow input order. Masks, shifts, current minus lagged differences in original units and missing reasons follow selected row and column order. Gaps stay missing.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid labels, dates, revision order, dimensions or distances, duplicate keys, nonfinite values or arithmetic overflow.
/// @see Croushore and Stark (2001). A real-time data set for macroeconomists. https://doi.org/10.1016/S0304-4076(01)00072-0
#[wasm_bindgen(js_name = sample, unchecked_return_type = "generated.econ.Sample")]
pub fn sample(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SampleSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::sample(&specification(&spec)?).map_err(to_js_err)?)
}

/// Select and fit a stationary quarterly ARDL equation by BIC on one common sample.
/// @param x - One finite row per quarter in `spec.names` order, even when the outcome is missing, or equivalent flat row-major values. Keep driver units fixed and omit intercept and lags.
/// @param y - One finite value in target units per row of `x`. Explicit null in an ordinary array removes that outcome and rows requiring it as a lag.
/// @param periods - Distinct signed 32-bit fiscal quarter ordinals aligned with `x` and `y` in any order. Gaps never shorten lags. Q1 is divisible by four.
/// @param spec - Supply distinct driver names and a nonempty list of unique orders. Each order sets `p` previous outcomes and driver lags zero through `q`, both nonnegative. Maximum lags determine the common sample. Optional `start` bounds target and lag quarters inclusively. Set `seasonal` (default false) for Q2–Q4 indicators. Order breaks stable BIC ties.
/// @returns Selected stable lag order, terms, regression coefficients, design rank, dated residuals, excluded quarters, autoregressive spectral radius and candidate BIC scores.
/// @throws TypeError - Supply numeric predictor rows or a flat buffer, numeric or null outcomes, integer periods and a specification object.
/// @throws Error - Throws for invalid containers, nonfinite values, repeated or invalid periods, misaligned rows, invalid orders, rank loss, insufficient common support, unstable candidates only or numerical failure.
/// @see Schwarz (1978). Estimating the Dimension of a Model. https://doi.org/10.1214/aos/1176344136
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
/// @param fit - Frozen ARDL fit returned by `ardl`. Preserve the selected lag orders, coefficient vector and original driver order. Prediction holds them fixed.
/// @param spec - Supply unique quarters in `history` as [period, value] in target units and `drivers` as [period, values] in fitted column order and units. Include the required outcome lags and all driver rows from the earliest lag through inclusive `end`, strictly after the latest observed outcome.
/// @returns Chronological projected quarter ordinals and conditional mean forecasts in target units.
/// @throws TypeError - Both `fit` and `spec` must be plain objects.
/// @throws Error - Throws for malformed inputs, incomplete history or drivers, nonfinite values, invalid terminal period or recursion overflow.
/// @see Hyndman and Athanasopoulos (2021), *Forecasting: Principles and Practice*, 3rd ed. Forecasting with regression. https://otexts.com/fpptr/forecasting-regression.html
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
/// @param spec - Supply entity, ordered quarterly targets, dated quarterly releases and monthly indicators, inclusive quarter ordinals `first` through `last`, and `period_end` for the final quarter. Use whole days since 1970-01-01 for period ends, publication dates, inclusive `cutoff` and optional earlier `previous_cutoff`. Set `first` equal to `last` or its predecessor. Set `min_history` to at least four and `min_errors` to at least two. Omit the quarterly training `window` for expanding history. For bridges, specify aggregation `rules`. For a factor fit, use empty `rules` and `factor` with every quarterly driver, more monthly indicators than factors and at least `factors + 2` visible releases per series.
/// @returns Means in quarter then target order, row diagnostics, historical refit `attempts` and optional fitted factor state. Unsupported bridge means are null. Covariance is zero when all targets are observed. Check `reason` when joint uncertainty is missing. Historical factor convergence or numerical failures withhold covariance even if enough other refits succeed.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid dates, conflicting releases, incompatible rules or thresholds, insufficient current factor history or current EM nonconvergence. Historical refit failures have individual statuses.
/// @see Angelini et al. (2008). Short-term forecasts of euro area GDP growth. https://www.ecb.europa.eu/pub/pdf/scpwps/ecbwp949.pdf
#[wasm_bindgen(js_name = nowcast, unchecked_return_type = "generated.econ.NowcastFit")]
pub fn nowcast(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.NowcastSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::nowcast(&specification(&spec)?).map_err(to_js_err)?)
}

/// Tabulate a nowcast: one row per quarterly target estimate.
///
/// Free-function twin of Python `econ.nowcast_table` (Rust `NowcastFit::to_table`).
/// @param fit - `NowcastFit` returned by `nowcast`. Keep each target row with its observation status and the covariance entries used for its standard error.
/// @returns `TableEnvelope` with columns `period`, `target`, `value`, `observed`, `months_observed` (most visible months among the target's equations), `std_error` (square root of the covariance diagonal) and `reason`; absent values are `null`.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if `fit` does not match the `NowcastFit` schema.
#[wasm_bindgen(js_name = nowcastTable, unchecked_return_type = "TableEnvelope")]
pub fn nowcast_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.NowcastFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::NowcastFit::to_table)
}

/// Fit a quarterly VAR by BIC and condition baseline paths on optional driver scenarios.
/// @param spec - Supply distinct driver names and consecutive released [period, values] rows in that order ending by `current`. Supply `initial` exactly when history ends early, with joint means by quarter then driver through `current` and row-major covariance. Set inclusive `end >= current` and positive `max_lags` (default 1). Optional scenarios need distinct names other than "base" and unique driver and horizon pairs per scenario. Horizon zero means current. Give a level or additive shift (`relative: true`) in driver units and variance in squared units, zero for hard guidance.
/// @returns Unrestricted "base" path followed by successfully conditioned paths. Paths start with the first pending quarter or the observed current quarter. Covariance axes follow quarter then driver. Restrictions beyond end can affect earlier means. Failed individual conditioning attempts appear in warnings.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for gapped or nonfinite history, inconsistent prior moments, invalid lag limits, unstable VAR dynamics, malformed restrictions, duplicate scenario keys or a failed baseline solve.
/// @see Waggoner and Zha (1998). Conditional forecasts in dynamic multivariate models. https://fraser.stlouisfed.org/title/working-papers-federal-reserve-bank-atlanta-8586/conditional-forecasts-dynamic-multivariate-models-656664/fulltext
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
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for a blank entity, blank or repeated names, and archives with blank labels, repeated source IDs, nonfinite values, inconsistent quarter ends or two releases of one series and quarter on the same day. Also throws when the table of visible quarters by names exceeds the workspace limit.
/// @see Croushore and Stark (2001). A real-time data set for macroeconomists. https://www.sciencedirect.com/science/article/pii/S0304407601000720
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
/// Use the result as `drivers` in `predictArdl` for this scenario. It contains the
/// released rows unchanged, then one row per quarter from `path.first` through
/// `end` holding the path's means, reordered from `path.names` to `names`.
/// @param spec - `DriverSpliceSpec`: output driver `names` (for example a frozen ARDL fit's `spec.names`), released `drivers` rows as `[period, values]` strictly before `path.first`, one `path` from `conditionalVar` and the inclusive last quarter ordinal `end` inside the path.
/// @returns Driver rows as `[period, values]` pairs in `names` order: the released rows, then the path's means through `end`.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for unknown or repeated names, released rows of the wrong width, nonfinite values, released periods that do not increase or reach `path.first`, and an `end` outside the path.
/// @example
/// ```ts
/// import { econ } from "finstack-quant-wasm";
/// const fit = econ.conditionalVar({
///   names: ["orders"],
///   history: Array.from({ length: 12 }, (_, i) => [i + 1, [((3 * (i + 1) + 1) % 7) * 0.01]]),
///   current: 12, end: 13, scenarios: [],
/// });
/// // fit.paths[0].first is 12, the observed decision quarter.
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
/// @param spec - Set `combination` to at least two distinct model names, a positive window of complete decisions (default eight) and method equal, inverse_mse or granger_ramanathan (nonnegative unit-sum least squares without intercept). Use one target, horizon, unit and model order. Optional history records contain unique decision days since 1970-01-01, actual and forecasts with null for unavailable values. Supply all current model forecasts for a point or nonempty finite draws per model for a mixture. Only with draws, supply increasing probabilities in (0, 1), default [0.1, 0.5, 0.9].
/// @returns Weights, MSEs in squared target units, retained and excluded days, optional point and mixture quantiles in target units and probability strictly below zero. Each model spreads its weight evenly over its own draws. Equal weights need no history. Other methods return empty weights and a reason without a full window, leaving point and mixture absent.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid model labels, window lengths, probabilities, decisions, forecasts or numerical overflow.
/// @see Granger and Ramanathan (1984). Improved methods of combining forecasts. https://doi.org/10.1002/for.3980030207
#[wasm_bindgen(js_name = combineForecasts, unchecked_return_type = "generated.econ.CombinationResult")]
pub fn combine_forecasts(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.CombinationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::combine_forecasts(&specification(&spec)?).map_err(to_js_err)?)
}

/// Simulate predictive ARDL distributions combining Gaussian macro draws and block-bootstrapped shocks.
/// @param spec - Supply a frozen `ardl` fit, [quarter, outcome] history and [quarter, values] driver rows in fitted order before `path.first`. Match the Gaussian path to fitted drivers by name and cover inclusive `end` after the latest outcome. Optional dated macro innovations affect only dependence diagnostics. Set `simulation` to an unsigned 32-bit seed, at least two replications and optional `retain_draws` (default false). Supply at least one complete four-quarter residual block. Gaps may separate blocks. Centering counts each supported date once.
/// @returns Chronological P10, median and P90 in target units, share below zero, diagnostics and optional historical dependence. A failed recursion counts against every step, suppressing quantiles, negative frequencies and retained draws across the path.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid fits, incomplete history or path coverage, invalid covariances, missing four-quarter blocks, bad simulation options or numerical failure.
/// @see Künsch (1989). The Jackknife and the Bootstrap for General Stationary Observations. https://doi.org/10.1214/aos/1176347265
#[wasm_bindgen(js_name = simulateArdl, unchecked_return_type = "generated.econ.ArdlSimulation")]
pub fn simulate_ardl(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ArdlSimulationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::simulate_ardl(&specification(&spec)?).map_err(to_js_err)?)
}

/// Explain a weighted forecast error or change between two borrower decisions.
/// @param spec - Target, fiscal period ordinal, decision day and named contributions with nonnegative weights summing to one. Supply actual releases, a later update or both. Express forecasts, realized-driver reruns and intermediate revised, news and assumption levels in the same target units. Use signed days since 1970-01-01, with each decision before the first release. For a dynamic model supply `projection` with contiguous history and ordered drivers, then `paths` for intermediate levels. Realized drivers start at the first unreported quarter.
/// @returns Weighted forecast and per-model contributions, plus grouped `update` (later forecast and sequential revisions, news, assumptions, refit, reweight and membership changes) and `error` (`first_error`, optional `latest_error`, `driver_error`, `residual_error`, `unattributed` and release `revision`) breakdowns when requested.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid weights, inconsistent model labels, incomplete releases, invalid timing, nonfinite values or arithmetic overflow.
/// @see Hyndman and Athanasopoulos (2021), *Forecasting: Principles and Practice*, 3rd ed. Forecasting with regression. https://otexts.com/fpptr/forecasting-regression.html
#[wasm_bindgen(js_name = explainForecast, unchecked_return_type = "generated.econ.ForecastExplanation")]
pub fn explain_forecast(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ExplanationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::explain_forecast(&specification(&spec)?).map_err(to_js_err)?)
}

/// Compare scheduled forecasts from named models using the same decisions and realized outcomes.
/// @param spec - Two or more ordered model names (unique, nonblank, excluding "__proto__"), a consecutive integer fiscal schedule, predictions and actual releases. Use fiscal period ordinals and days since 1970-01-01 for dates including origin_end, period_end and as_of. Issue by the cutoff before the decision. Forward decisions must fall on or before origin_end. Supply a value in target units or a failure reason. Keep crossed true if retaining only the median of crossed forecasts. For inference supply base_period before origin, base_id of the matching release in actuals available by issue and steps equal to target period minus base_period. Select first or latest (default) release and absolute (default) or squared loss. Optional moving-block bootstrap takes a seed, at least two replications and a positive block length in periods.
/// @returns Scheduled coverage, exclusions, source rows, quantile scores, calibration tests, pairwise comparisons and equal-issuer cohort summaries. Errors are forecast minus actual. A negative Diebold–Mariano loss difference favours the first model. Bartlett covariance includes calendar lags through tested_depth minus one. Nowcasts, post-close estimates and samples without a common verified depth receive descriptive scores only.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid schedule keys, model names, dates, predictions, inconsistent depth or release references, duplicate releases, malformed intervals, nonfinite values or arithmetic overflow.
/// @see Diebold and Mariano (1995). Comparing Predictive Accuracy. https://doi.org/10.1080/07350015.1995.10524599
/// @see Harvey, Leybourne and Newbold (1997). Testing the Equality of Prediction Mean Squared Errors. https://doi.org/10.1016/S0169-2070%2896%2900719-4
#[wasm_bindgen(js_name = evaluateForecasts, unchecked_return_type = "generated.econ.ForecastEvaluation")]
pub fn evaluate_forecasts(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ForecastEvaluationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::evaluate_forecasts(&specification(&spec)?).map_err(to_js_err)?)
}

/// Evaluate event probabilities and review decisions on outcomes known by the cutoff.
/// @param spec - Outcome label, positive capacity per decision date and inclusive `as_of` cutoff. Supply one row per entity and decision day with probability in [0, 1], maturity, segment, vintage and policy flag. Pair overrides with a reason. Training must precede the decision. Use YYYY-MM-DD dates. Outcome availability defaults to maturity and censored defaults to false.
/// @returns Overall, segment, vintage and grade scores and decisions. Group labels are own enumerable object keys. Highest probabilities win, with ties and policy flags ordered by entity. Pending outcomes retain capacity but are excluded from scores. Lead times are in days. Unavailable metrics are null.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid labels, dates, probability, capacity, duplicate decisions, undocumented overrides or arithmetic overflow.
/// @see Basel Committee on Banking Supervision (2005). Studies on the Validation of Internal Rating Systems. https://www.bis.org/publications/studies-validation-internal-rating-systems-revised
#[wasm_bindgen(js_name = evaluateEvents, unchecked_return_type = "generated.econ.EventEvaluation")]
pub fn evaluate_events(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EventEvaluationSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    keyed_result(&econ::evaluate_events(&specification(&spec)?).map_err(to_js_err)?)
}

/// Tabulate conditional VAR driver means: one row per path and fiscal quarter.
///
/// Free-function twin of Python `econ.conditional_var_table` (Rust `ConditionalVarFit::to_table`).
/// @param fit - `ConditionalVarFit` returned by `conditionalVar`. Include the base path and scenario paths with quarterly means in the same driver order. Each path starts at its own `first` quarter.
/// @returns `TableEnvelope` with columns `path` (scenario name, `"base"` first), `period` (fiscal quarter ordinal from each path's `first`) and one column per driver label holding its mean in original units; rows run in path order, then ascending quarter.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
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
/// @param simulation - `ArdlSimulation` returned by `simulateArdl`. Keep the full sequence of quarterly steps, including those with missing percentiles after a failed draw.
/// @returns `TableEnvelope` with columns `period`, `p10`, `p50` and `p90` (simulated percentiles in target units, `null` when a replication failed), `negative_frequency` (share of draws below zero), `replications` and `successful`.
/// @throws TypeError - Pass `simulation` as a plain object. Arrays and JSON strings are rejected.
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
/// @param evaluation - `ForecastEvaluation` returned by `evaluateForecasts`. Keep the full comparison archive with its original release policy, model order and matched sample.
/// @returns `TableEnvelope` with columns `issuer`, `target`, `unit`, `slot`, `scenario`, `horizon`, `matched`, `model`, `bias` (mean forecast minus actual), `mae`, `rmse` (target units) and `coverage` (`null` without intervals); rows follow the summaries, then model order. Unmatched summaries have no rows.
/// @throws TypeError - Pass `evaluation` as a plain object. Arrays and JSON strings are rejected.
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

/// Tabulate forecasts, selected releases and errors by schedule ID and model.
///
/// Free-function twin of Python `ForecastEvaluation.to_errors_table` (Rust `ForecastEvaluation::to_errors_table`).
/// @param evaluation - `ForecastEvaluation` returned by `evaluateForecasts`. Keep the full comparison archive with its original release policy, model order and matched sample.
/// @returns `TableEnvelope` with one row per visible `schedule` and `model`. The `issued` and `actual_available` days count from 1970-01-01. Missing and failed attempts have a `reason` and null `prediction`. The `policy` determines the release ID in `actual` and the value in `actual_value`. The `error` is prediction minus actual in target units when both exist. Only rows with null `exclusion` enter the scores.
/// @throws TypeError - Pass `evaluation` as a plain object. Arrays and JSON strings are rejected.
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
/// @param evaluation - `EventEvaluation` returned by `evaluateEvents`. Keep the overall, segment, vintage and grade summaries together so each review rule uses the same decision cutoff.
/// @returns `TableEnvelope` with columns `dimension` (`overall`, `segment`, `vintage` or `grade`), `group` (`all` for overall), `rule` (`model`, `policy` or `overridden`), `reviewed`, `hits`, `false_alerts`, `missed`, `precision`, `recall` and `mean_lead_days` (`null` without hits).
/// @throws TypeError - Pass `evaluation` as a plain object. Arrays and JSON strings are rejected.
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
/// @param fit - `ForecastExplanation` returned by `explainForecast`. The optional update and error breakdowns determine which sections appear.
/// @returns Long `TableEnvelope` with `section` (`update` or `error`), `component` and `value` (target units, null when absent).
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if `fit` does not match the `ForecastExplanation` schema.
#[wasm_bindgen(js_name = explainForecastTable, unchecked_return_type = "TableEnvelope")]
pub fn explain_forecast_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ForecastExplanation")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::ForecastExplanation::to_table)
}

/// Tabulate model errors in target units and fractional interval coverage.
/// @param fit - One entry from `evaluateForecasts` summaries, preserving its model score map.
/// @returns One `TableEnvelope` row per model in score-map order with `model`, `bias` (forecast minus actual), `mae` and `rmse` in target units and fractional `coverage` (null without interval scores).
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for a malformed ForecastSummary or incompatible table dimensions.
#[wasm_bindgen(js_name = forecastSummaryTable, unchecked_return_type = "TableEnvelope")]
pub fn forecast_summary_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ForecastSummary")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::ForecastSummary::to_table)
}
