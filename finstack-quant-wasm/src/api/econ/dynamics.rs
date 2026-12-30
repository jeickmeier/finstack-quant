//! Shock responses, mixed-frequency estimation and multivariate forecasts.

use super::input::specification;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Forecast a vector autoregression with conjugate shrinkage and posterior simulation.
/// @param spec - Flatten finite, consecutive training rows `x` by date, oldest first, in `model.names` order. Set the intercept flag, positive lag count and positive horizon H in periods. Give one first own-lag prior mean per series in `own_lag`, a nonempty grid of positive `tightness` multipliers and nonnegative lag decay. Omit `scales` to estimate innovation standard deviations from training AR(1) residuals, or give positive scales in series units. Supply an unsigned 32-bit seed and at least two draws. Set `retain_draws` to keep paths (default false). Optional `actuals` contains H subsequent rows flattened in the same order for scoring only.
/// @returns Posterior moments at the first evidence-maximizing tightness, stability counts, optional draws, horizon-major forecasts and 10th, 50th and 90th percentiles in series units. Mean cells are null from posterior degrees of freedom minus series count plus one onward. See `forecast_unavailable` for the reason at each unsupported step. Quantiles, retained paths and optional holdout log score and coverage remain available.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if fields are malformed or training rows do not exceed the lag count, dimensions or priors are invalid, a scale estimate degenerates or the simulation exceeds its budget. Also throws if posterior factorization, predictive simulation or scoring fails numerically.
/// @see Litterman (1986). Forecasting With Bayesian Vector Autoregressions—Five Years of Experience. https://doi.org/10.1080/07350015.1986.10509491
/// @see Bank of England. BVAR framework. https://bank-of-england.github.io/bvar/methods/bvar_framework/
#[wasm_bindgen(js_name = bvar, unchecked_return_type = "generated.econ.BvarFit")]
pub fn bvar(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.BvarSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::bvar(&specification(&spec)?).map_err(to_js_err)?)
}

/// Forecast conditional covariance using fitted volatility margins and constant or dynamic correlation.
/// @param spec - Give distinct asset names, a frequency label and a row of finite simple decimal returns in name order for each consecutive integer period. Use at least two assets. Apply the same `marginal` settings separately to each asset. Set `constant` for CCC or `corrected` for Aielli's DCC. Both default to false and are mutually exclusive. In `forecast`, specify a positive horizon in observation periods, an unsigned 32-bit seed and at least two simulations (default 999). The exact one-step result uses zero paths. Longer horizons require Gaussian margins. Optional `evaluation` reserves a positive trailing `holdout` count and sets EWMA decay in (0, 1). Keep at least 12 training rows and more rows than assets.
/// @returns Margins, persistence, target matrix, training history, forecasts and optional one-step holdout scores. Matrices are row-major. Covariances use squared decimal returns without annualization. Holdout observations update states only after scoring and do not enter parameter estimation or initialization.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if fields are malformed or the return panel, horizon, margins, holdout or correlation settings are incompatible, required matrices lack positive definiteness or the workload is excessive. Also throws if volatility or correlation estimation fails to find a feasible optimum.
/// @see Engle (2002). Dynamic Conditional Correlation: A Simple Class of Multivariate Generalized Autoregressive Conditional Heteroskedasticity Models. https://doi.org/10.1198/073500102288618487
/// @see Aielli (2013). Dynamic Conditional Correlation: On Properties and Estimation. https://doi.org/10.1080/07350015.2013.771027
#[wasm_bindgen(js_name = dcc, unchecked_return_type = "generated.econ.DccFit")]
pub fn dcc(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DccSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::dcc(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate monthly latent factors from staggered monthly and quarterly releases.
/// @param spec - Supply ordered series with distinct names and aggregation monthly, stock, sum, average or growth. Quarterly observations use month 3q + 2 for quarter q. Growth uses unannualized decimal log changes. Include pending months on the inclusive `first_month` to `last_month` grid of at least three months. Each release has a unique ID, series name, month, finite value and publication day `available` since 1970-01-01. The latest release through the inclusive cutoff wins. Require a positive factor count below the monthly indicator count, at least `factors + 2` visible cells per series, positive `max_iterations` and relative likelihood tolerance in (0, 1).
/// @returns Loadings, persistence, residual variances and monthly filtered and smoothed states at the selected vintage. The flat `source_ids` array follows month then series order, with null for missing cells. Smoothing uses later observations visible at the cutoff.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if fields are malformed or a release ID or dated revision repeats, a series or quarter end is invalid, the grid or rank lacks support, or a visible series is constant. Also throws if EM exhausts its iteration budget or the measurement variance is numerically unresolved.
/// @see Bańbura and Modugno (2014). Maximum likelihood estimation of factor models on datasets with arbitrary pattern of missing data. https://doi.org/10.1002/jae.2306
/// @see Mariano and Murasawa (2003). A new coincident index of business cycles based on monthly and quarterly series. https://doi.org/10.1002/jae.695
#[wasm_bindgen(js_name = dynamicFactor, unchecked_return_type = "generated.econ.DynamicFactorFit")]
pub fn dynamic_factor(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DynamicFactorSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::dynamic_factor(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate changing factor exposures with random-walk coefficients.
/// @param spec - Supply one `y` per consecutive period, oldest first. Null skips the update. Flatten known finite `x` by date in `names` order, including missing-response dates. Supply a constant explicitly for an intercept. Give one initial mean and nonnegative process variance per coefficient, a flat row-major positive semidefinite initial covariance and a positive measurement variance in squared response units. Omit `train_rows` to use these variances or give a prefix length to estimate them by likelihood. Zero process variance fixes the latent coefficient over time, though its estimate may update. Positive starts allow an optimum at zero.
/// @returns Filtered and retrospective smoothed exposures, one-step predictions in response units and predictive variances including measurement noise. Estimated variances remain fixed after training.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if fields are malformed or the design, priors or variances are invalid, or variance fitting has over 31 changing terms, insufficient observed rows or unidentified effects. Also throws if the variance optimum or a forecast variance cannot be resolved.
/// @see Kalman (1960). A New Approach to Linear Filtering and Prediction Problems. https://doi.org/10.1115/1.3662552
#[wasm_bindgen(js_name = dynamicRegression, unchecked_return_type = "generated.econ.DynamicRegressionFit")]
pub fn dynamic_regression(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DynamicRegressionSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::dynamic_regression(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate error correction around a fitted pairwise long-run relationship.
/// @param spec - Align finite dependent levels `y` and hedge levels `x` on equally spaced consecutive dates, oldest first. Use `relation.regression` of constant or trend and set `relation.lags` for the residual unit-root test. Separately set `lags` to the nonnegative number q of past changes of each series, requiring more than 3q + 4 pairs. Supply one future hedge level per step in `future_x` in the original units or an empty list for estimation only. Conditional forecasts assume weak exogeneity of the hedge.
/// @returns Fitted relation, adjustment speed, impact of the current hedge change, lagged responses and conditional level forecasts. Forecasts are null with a reason in `unavailable` if the 5% Engle–Granger test fails to reject no cointegration or adjustment is unstable.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if fields are malformed or the history or scenario is invalid, the relation has no intercept, lag support is insufficient or the design lacks rank. Also throws if the stability calculation or recursive level forecast fails numerically.
/// @see Engle and Granger (1987). Co-Integration and Error Correction: Representation, Estimation, and Testing. https://doi.org/10.2307/1913236
#[wasm_bindgen(js_name = ecm, unchecked_return_type = "generated.econ.EcmFit")]
pub fn ecm(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EcmSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::ecm(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate a target from the information available at a supplied cutoff.
/// @param spec - Use a `dynamicFactor` specification as `model` with the pending period included. Give the exact declared series name as `target` and its reference `month` within the grid, using month 3q + 2 for quarter q. The inclusive `model.cutoff` is a publication day since 1970-01-01.
/// @returns Target estimate and conditional variance in original and squared units, plus the fitted model. If already published by the cutoff, the target uses its observed value with zero variance and the release ID in `observed_id`. Otherwise that ID is null.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if fields are malformed or the model has invalid releases or insufficient support, the target is unknown, or the month is outside the grid or incompatible with its aggregation. Also throws if factor fitting fails to converge or the conditional variance cannot be resolved.
/// @see Giannone, Reichlin and Small (2008). Nowcasting: The real-time informational content of macroeconomic data. https://doi.org/10.1016/j.jmoneco.2008.05.010
#[wasm_bindgen(js_name = factorNowcast, unchecked_return_type = "generated.econ.FactorNowcastFit")]
pub fn factor_nowcast(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.FactorNowcastSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::factor_nowcast(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate responses at successive horizons after a dated shock.
/// @param spec - Give one row per observed integer period in any order, using consistent units throughout. Each row needs a finite shock and outcome. Keep predetermined controls in the same order, excluding intercept and automatic lags. Supply an instrument for every row for IV or omit throughout. Optional current states on every row split responses by the preceding period’s state. In the nested `spec`, choose distinct nonnegative calendar horizons, past shock and outcome lag count, level in (0, 1) and Bartlett bandwidth below row count. Set `cumulative` to sum outcome increments from impact through each horizon. Gaps exclude incomplete paths. For simultaneous bands, request circular bootstrap blocks longer than every horizon with at least two draws. Keep blocks at most half the date range and level at most B / (B + 1) for B draws.
/// @returns Responses in outcome units per unit shock, conditional on the controls. Each horizon and state reports retained rows and pointwise inference. Unsupported estimates and bands carry reasons. Failure of joint support preserves marginal results.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if fields are malformed or periods repeat, data columns are inconsistent, or horizon, lag, confidence or bootstrap settings are invalid. Also throws if the cumulative outcome or a simultaneous confidence bound overflows.
/// @see Jordà (2005). Estimation and Inference of Impulse Responses by Local Projections. https://doi.org/10.1257/0002828053828518
#[wasm_bindgen(js_name = localProjection, unchecked_return_type = "generated.econ.ProjectionFit")]
pub fn local_projection(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.LocalProjectionSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::local_projection(&specification(&spec)?).map_err(to_js_err)?)
}

/// Explain a factor nowcast revision between two vintages.
/// @param spec - Give a `nowcast` request containing the target, reference month, archive and current cutoff. Set `previous_cutoff` to a strictly earlier day since 1970-01-01. Both inclusive cutoffs must support factor estimation on the same archive.
/// @returns Prior and current estimates, revisions at fixed parameters, news from newly visible observations and the remaining refit effect in target units. Contributions follow reference month then series order.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if fields are malformed or cutoffs are reversed or equal, the target or archive is invalid, or either vintage lacks enough observations. Also throws if factor estimation fails to converge or the contributions cannot be reconciled numerically.
/// @see Bańbura and Modugno (2014). Maximum likelihood estimation of factor models on datasets with arbitrary pattern of missing data. https://doi.org/10.1002/jae.2306
#[wasm_bindgen(js_name = news, unchecked_return_type = "generated.econ.NewsFit")]
pub fn news(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.NewsSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::news(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate responses to shocks across issuers with fixed effects.
/// @param spec - Supply one integer code in `entities` for each input row. Use unique entity-period pairs in any order and consistent units across issuers. Each row needs a finite shock and outcome. Keep predetermined controls in the same order, excluding intercept and automatic lags. Supply an instrument for every row for IV or omit throughout. Optional current states on every row split responses by the preceding period’s state. In the nested `spec`, choose distinct nonnegative calendar horizons, past shock and outcome lag count, level in (0, 1) and Bartlett bandwidth below row count. Set `cumulative` to sum outcome increments from impact through each horizon. Gaps exclude incomplete paths. For simultaneous bands, request circular bootstrap blocks longer than every horizon with at least two draws. Keep blocks at most half the date range and level at most B / (B + 1) for B draws.
/// @returns Issuer fixed-effects responses in outcome units per unit shock. Scores are pooled by date before HAC estimation. Each horizon and state reports retained rows and pointwise inference. Unsupported estimates and bands carry reasons. Failure of joint support preserves marginal results.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if fields are malformed or entity codes are misaligned, entity-period keys repeat, data columns are inconsistent, or horizon, lag, confidence or bootstrap settings are invalid. Also throws if the cumulative outcome or a simultaneous confidence bound overflows.
/// @see Driscoll and Kraay (1998). Consistent Covariance Matrix Estimation with Spatially Dependent Panel Data. https://doi.org/10.1162/003465398557825
#[wasm_bindgen(js_name = panelProjection, unchecked_return_type = "generated.econ.ProjectionFit")]
pub fn panel_projection(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PanelProjectionSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::panel_projection(&specification(&spec)?).map_err(to_js_err)?)
}

/// Fit a two-state Markov switching regression with changing means and variances.
/// @param spec - Supply consecutive finite outcomes `y`, oldest first, and flatten known `x` by date in `names` order including initial lag dates. Exclude the automatic intercept and outcome lags. Use empty names and predictors for a pure autoregression, with zero lags for an intercept alone. For p predictors plus lags combined (at most 13), `train_rows` includes lag history and must leave between `max(8, 2*p + 6)` and 100,000 training observations after lags.
/// @returns State coefficients, conditional variances, transitions and expected durations in periods. States are ordered by increasing mean at training-average predictors, breaking ties by variance. After training, predicted and filtered probabilities update with parameters fixed. Smoothed probabilities use all observations, including the holdout.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if fields are malformed or predictors are misaligned, training support is insufficient, a training column is constant or the slope or row limit is exceeded. Also throws if the switching likelihood has no resolved optimum or the probability recursion fails numerically.
/// @see Hamilton (1989). A New Approach to the Economic Analysis of Nonstationary Time Series and the Business Cycle. https://doi.org/10.2307/1912559
#[wasm_bindgen(js_name = regime, unchecked_return_type = "generated.econ.RegimeFit")]
pub fn regime(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RegimeSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::regime(&specification(&spec)?).map_err(to_js_err)?)
}

/// Fit a threshold regression by searching admissible sample splits.
/// @param spec - Supply consecutive finite `y`, oldest first, and flat row-major `x` including lag history in `names` order. Exclude the automatic intercept and outcome lags. Use empty predictors and names without controls. Set `lags` to zero for static regression or a positive autoregressive order. Supply either a full-length finite external driver with empty delays or distinct positive outcome delays without a driver. Set `trim` strictly between zero and one half for the minimum fitted fraction in each regime.
/// @returns Minimum-loss cutoff in driver units, selected delay (null for an external driver), lower and upper coefficients, counts and residual sum of squares. State zero covers values at or below the cutoff and one covers values above it.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if fields are malformed or driver and delay choices conflict, trimming is invalid, no full-rank split retains enough observations or the search exceeds the work limit. Also throws if the split loss overflows.
/// @see Hansen (2000). Sample Splitting and Threshold Estimation. https://doi.org/10.1111/1468-0262.00124
#[wasm_bindgen(js_name = threshold, unchecked_return_type = "generated.econ.ThresholdFit")]
pub fn threshold(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ThresholdSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::threshold(&specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate a reduced-rank vector error correction model.
/// @param spec - Give finite `levels` with one row per consecutive date, oldest first, in `system.names` order (2 to 12 distinct labels). Set `system.lags` to positive levels order p for p − 1 lagged changes. Choose `system.regression` of none, constant or trend for unrestricted deterministic terms. Set rank strictly between zero and series count and horizon in periods, zero for estimation only.
/// @returns Cointegrating relations, adjustment coefficients, short-run dynamics and level forecasts flattened by step then series. Forecasts are null with a reason in `unavailable` if imposed rank differs from the sequential 5% trace rank or transitory dynamics are unstable.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if fields are malformed or the rank or lag order is invalid, levels lack support, equations are rank deficient or residual covariance is not positive definite. Also throws if the eigensystem, stability calculation or forecast path cannot be resolved numerically.
/// @see Johansen (1991). Estimation and Hypothesis Testing of Cointegration Vectors in Gaussian Vector Autoregressive Models. https://doi.org/10.2307/2938278
#[wasm_bindgen(js_name = vecm, unchecked_return_type = "generated.econ.VecmFit")]
pub fn vecm(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.VecmSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::vecm(&specification(&spec)?).map_err(to_js_err)?)
}

/// Tabulate VECM level forecasts: one row per step ahead.
///
/// Free-function twin of Python `econ.vecm_table` (Rust `VecmFit::to_table`).
/// @param fit - `VecmFit` returned by `vecm`. Keep the level forecasts in complete steps with one value per series in `relation.spec.names` order. Missing forecasts give no rows.
/// @returns `TableEnvelope` with columns `step` (from one) and one column per series label holding the forecast level in original units; no rows when the forecast is withheld.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if `fit` does not match the `VecmFit` schema, the forecasts are not whole rows of the series, or a series is named `step`.
#[wasm_bindgen(js_name = vecmTable, unchecked_return_type = "TableEnvelope")]
pub fn vecm_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.VecmFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::VecmFit::to_table)
}

/// Tabulate the release contributions of a nowcast news decomposition.
///
/// Free-function twin of Python `econ.news_table` (Rust `NewsFit::to_table`).
/// @param fit - `NewsFit` returned by `news`. Each entry in `contributions` identifies a changed cell and its previous release, if any. Preserve chronological and series order.
/// @returns `TableEnvelope` with one row per changed cell: `id`, `previous_id` (null for a new observation), `surprise`, `weight` and `impact` (target units).
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if `fit` does not match the `NewsFit` schema.
#[wasm_bindgen(js_name = newsTable, unchecked_return_type = "TableEnvelope")]
pub fn news_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.NewsFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::NewsFit::to_table)
}

/// Tabulate the release used for each month and series of a dynamic factor fit.
///
/// Free-function twin of Python `econ.dynamic_factor_table` (Rust `DynamicFactorFit::to_table`).
/// @param fit - `DynamicFactorFit` returned by `dynamicFactor`. Keep the monthly `source_ids` grid aligned with `first_month` and `names`, including empty cells for unpublished values.
/// @returns `TableEnvelope` with `month` (monthly ordinal from `first_month`) and one nullable text column per series in `names` order holding the release id.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if `fit` does not match the `DynamicFactorFit` schema, the ids are not whole months, or a series is named `month`.
#[wasm_bindgen(js_name = dynamicFactorTable, unchecked_return_type = "TableEnvelope")]
pub fn dynamic_factor_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DynamicFactorFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::DynamicFactorFit::to_table)
}

/// Tabulate mean holdout losses of a DCC fit against its benchmarks.
///
/// Free-function twin of Python `econ.dcc_scores_table` (Rust `DccFit::to_scores_table`).
/// @param fit - `DccFit` returned by `dcc`. The table averages the stored one-step losses in `scores` for the fitted model and three benchmarks. Without a holdout the means are unavailable.
/// @returns `TableEnvelope` with one row per covariance model (`model`, `ewma`, `shrinkage`, `historical`): `model`, `periods`, mean `qlike` and mean `negative_log_score` (null without a holdout).
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if `fit` does not match the `DccFit` schema or a loss is nonfinite.
#[wasm_bindgen(js_name = dccScoresTable, unchecked_return_type = "TableEnvelope")]
pub fn dcc_scores_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DccFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::DccFit::to_scores_table)
}

/// Tabulate two-state probabilities by modeled row, starting after the lag history.
/// @param fit - Complete result of `regime`. Keep the predicted, filtered and smoothed probabilities aligned from the first modeled row.
/// @returns A TableEnvelope with zero-based `row` starting at `first`. Columns `predicted_0`, `filtered_0` and `smoothed_0` give state-zero probabilities before, after and including later readings. Matching `_1` columns cover state one.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for a malformed RegimeFit or incompatible table dimensions.
#[wasm_bindgen(js_name = regimeTable, unchecked_return_type = "TableEnvelope")]
pub fn regime_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RegimeFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::RegimeFit::to_table)
}
