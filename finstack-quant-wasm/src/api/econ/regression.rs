//! Regression, panel, instrumental variable and policy study bindings.

use super::input::{bool_vector, matrix, numbers, object, prediction_inputs, specification};
use crate::utils::input::{js_f64, js_uint};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Estimate ordinary or analytically weighted least squares with coefficient inference.
/// @param x - Finite predictor rows or a flat row-major buffer with one column per name. Omit the constant. Use [] for an intercept-only fit. The full design needs independent columns and more observations than coefficients.
/// @param y - Finite outcomes in predictor row order, one per observation.
/// @param spec - Unique slope names, intercept flag, level in (0, 1) and optional positive inverse variance weights per row. Set covariance to "classical" or "hc0" through "hc3" without clusters. Supply one signed 32-bit group code per row in clusters for "cr0" or "cr1" and in both clusters and other_clusters for "cr0_two_way" or "cr1_two_way". Each axis needs at least two groups. For HAC use {hac: {bandwidth: 1, kernel: "bartlett"}} or choose "parzen", "tukey_hanning" or "quadratic_spectral". Bandwidth must be below sample size. Zero gives HC0. Positive b sets scale b + 1 with all pairs retained for quadratic spectral. Only HAC accepts strictly increasing signed 32-bit periods to preserve gaps. Omit for consecutive observations.
/// @returns Named estimates, covariance, tests, residuals and diagnostics, including marginal and intersection counts for two-way clustering. For each term with zero or numerically unresolved variance, statistics, p_values, lower and upper contain null and a warning identifies the term. The estimate and standard error remain available. A null `cooks_distance` means the whole diagnostic is unavailable. Null cells inside it identify rows with an exact fit, zero scale, near-unit leverage or unrepresentable distance.
/// @throws TypeError - Pass x as numeric rows or a flat buffer, y as a numeric vector and spec as a plain object.
/// @throws Error - Throws for invalid types, mismatched or nonfinite inputs, rank loss, invalid inference options or numerical failure.
/// @see Wooldridge (2010). Econometric Analysis of Cross Section and Panel Data, 2nd ed. https://mitpress.mit.edu/9780262232586/econometric-analysis-of-cross-section-and-panel-data/
/// @see MacKinnon and White (1985). Some Heteroskedasticity-Consistent Covariance Matrix Estimators with Improved Finite Sample Properties. https://doi.org/10.1016/0304-4076(85)90158-7
/// @see Cook (1977). Detection of Influential Observation in Linear Regression. https://doi.org/10.1080/00401706.1977.10489493
#[wasm_bindgen(js_name = linear, unchecked_return_type = "generated.econ.LinearFit")]
pub fn linear(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.LinearSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::LinearSpec = specification(&spec)?;
    let y = numbers(&y, "y")?;
    let x = matrix(&x, "x", spec.names.len(), Some(y.len()))?;
    to_js_value(&econ::linear(&x, &y, &spec).map_err(to_js_err)?)
}

/// Test one OLS coefficient with one-way wild cluster bootstrap inference.
/// @param x - Finite predictor rows or flat row-major values without the constant. Use [] for an intercept alone.
/// @param y - One finite unweighted outcome per row, aligned with the predictors.
/// @param spec - Slope names, intercept flag, signed 32-bit cluster codes (two or more groups), exact term name and a nonempty, strictly increasing grid of nulls in coefficient units. Set level in (0, 1) and restricted to true to impose each null or false to reuse OLS residuals. For exact sign enumeration use weights "exact" and empty draws. For "rademacher" or "webb" supply at least two draws with one code per cluster in ascending ID order or leave draws empty and specify an unsigned 32-bit seed and at least two replications. Omit seed and replications for exact and supplied schedules. Simulations use equiprobable codes with replacement from PCG64 stream zero and reuse draws across nulls. Rademacher codes are ±1. Webb codes ±1, ±2 and ±3 give signed square roots of 0.5, 1 and 1.5.
/// @returns CR1 statistics, inclusive absolute tail counts and fractions without a pseudocount, and membership at each null where p exceeds one minus level. No interpolation.
/// @throws TypeError - Pass x as numeric rows or a flat buffer, y as a numeric vector and spec as a plain object.
/// @throws Error - Throws for invalid design, group, schedule or grid, excessive work, rank loss, undefined statistics or numerical failure.
/// @see MacKinnon, Nielsen and Webb (2023). Cluster-Robust Inference: A Guide to Empirical Practice. https://pure.au.dk/ws/portalfiles/portal/391370322/1-s2.0-S0304407622000781-main.pdf
#[wasm_bindgen(js_name = wildCluster, unchecked_return_type = "generated.econ.WildClusterTest")]
pub fn wild_cluster(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.WildClusterSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::WildClusterSpec = specification(&spec)?;
    let y = numbers(&y, "y")?;
    let x = matrix(&x, "x", spec.names.len(), Some(y.len()))?;
    to_js_value(&econ::wild_cluster(&x, &y, &spec).map_err(to_js_err)?)
}

/// Fit a binary logistic regression by maximum likelihood with optional ridge regularization.
/// @param x - Finite predictor rows or a flat row-major buffer. Supply one column per slope name, omitting the intercept. Use [] for the intercept alone.
/// @param y - One numeric 0 or 1 per observation in predictor order, with both classes present.
/// @param spec - Ordered slope names, intercept flag and nonnegative ridge strength (default zero). The penalty added to the summed negative log likelihood is half the strength times the sum of squared slopes in their original units. The intercept is unpenalized.
/// @returns Ordered log-odds coefficients, fitted probabilities, unpenalized log likelihood and iteration count. Inverse Fisher standard errors are null when ridge penalizes slopes. An intercept-only fit retains them even with positive ridge.
/// @throws TypeError - Pass x as numeric rows or a flat buffer, y as a numeric vector and spec as a plain object.
/// @throws Error - Throws for invalid labels, shapes, outcomes or penalties, nonfinite data or numerical failure. Unpenalized fitting also requires more rows than coefficients, full rank and no complete or quasi-complete separation.
/// @see Friedman, Hastie and Tibshirani (2010). Regularization Paths for Generalized Linear Models via Coordinate Descent. https://doi.org/10.18637/jss.v033.i01
#[wasm_bindgen(js_name = logit, unchecked_return_type = "generated.econ.LogitFit")]
pub fn logit(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.LogitSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::LogitSpec = specification(&spec)?;
    let y = numbers(&y, "y")?;
    let x = matrix(&x, "x", spec.names.len(), Some(y.len()))?;
    to_js_value(&econ::logit(&x, &y, &spec).map_err(to_js_err)?)
}

/// Predict the probability of outcome 1 from a fitted binary logistic regression.
/// @param fit - The fitted logit record, including its coefficient order and intercept flag.
/// @param x - Finite predictor rows or a flat row-major buffer in the original units. Omit the constant. For an intercept-only fit, [] or [[]] requests one probability.
/// @param names - Exact ordered slope labels from estimation. Supply [] when the fit has only an intercept.
/// @returns A Float64Array with one probability in [0, 1] per input row in the supplied order.
/// @throws TypeError - Pass the fit as an object, x as numeric rows or a flat buffer and names as an array of strings.
/// @throws Error - Throws for malformed fits, mismatched names or dimensions, nonfinite predictors or numerical failure.
#[wasm_bindgen(js_name = predictLogit)]
pub fn predict_logit(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.LogitFit")] fit: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly string[]")] names: JsValue,
) -> Result<Box<[f64]>, JsValue> {
    let fit = object(&fit, "fit")?;
    let (x, names) = prediction_inputs(&x, &names)?;
    econ::predict_logit(&fit, &x, &names)
        .map(Vec::into_boxed_slice)
        .map_err(to_js_err)
}

/// Predict conditional means and pointwise confidence intervals from an ordinary or weighted linear fit.
/// @param fit - Ordinary or weighted result of linear with resolved residual variation. Its covariance, reference degrees of freedom and level determine interval widths. Nested fixedEffects and iv fits are unsupported.
/// @param x - Finite predictor rows or a flat row-major buffer in the fitted units. Omit the constant. For an intercept-only model, [] or [[]] requests one mean.
/// @param names - Exact ordered slope labels used for estimation, excluding the intercept. Supply [] for an intercept-only model.
/// @returns Mean, standard error and confidence limits per row in the outcome units, plus the stored level. Intervals exclude future observation noise.
/// @throws TypeError - Pass the fit as an object, x as numeric rows or a flat buffer and names as an array of strings.
/// @throws Error - Throws for exact or unsupported fits, mismatched labels or rows, nonfinite predictors or unresolved projected variance. A nonzero loading on a term without valid inference rejects the batch.
#[wasm_bindgen(js_name = predict, unchecked_return_type = "generated.econ.Prediction")]
pub fn predict(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.LinearFit")] fit: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly string[]")] names: JsValue,
) -> Result<JsValue, JsValue> {
    let fit = object(&fit, "fit")?;
    let (x, names) = prediction_inputs(&x, &names)?;
    to_js_value(&econ::predict(&fit, &x, &names).map_err(to_js_err)?)
}

/// Export the fitted coefficient estimates and inference as a column-oriented table.
/// @param fit - Result of linear or the nested fit field from fixedEffects or iv. Coefficient order and the stored confidence level are preserved.
/// @returns One row per term with estimate, standard error, test statistic, p-value, interval endpoints and coverage level. A term without support for inference has null cells for its statistic, p-value and both endpoints.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for a malformed fit, inconsistent coefficient columns or an invalid output table.
#[wasm_bindgen(js_name = coefficientTable, unchecked_return_type = "TableEnvelope")]
pub fn coefficient_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.LinearFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::coefficient_table)
}

/// Estimate within slopes after absorbing entity and optional period effects.
/// @param x - Finite predictor rows or a flat row-major buffer, without an intercept or absorbed columns.
/// @param y - Finite outcomes in the original panel row order.
/// @param spec - One or more unique predictor names excluding "intercept", level in (0, 1) and a panel with one distinct pair of signed 32-bit entity and period codes per row. Set time_effects to absorb periods as well as entities. Choose "classical" errors, entity clustering ("cr0" or "cr1"), or entity and period clustering ("cr0_two_way" or "cr1_two_way") independently of time_effects.
/// @returns Within slopes, retained keys and residual tolerances in outcome units, zero-based retained and recursively pruned singleton row indices, absorbed rank and convergence diagnostics. Absorbed effects have no coefficient rows.
/// @throws TypeError - Pass x as numeric rows or a flat buffer, y as a numeric vector and spec as a plain object.
/// @throws Error - Throws for repeated keys, unsupported inference, insufficient residual degrees of freedom after pruning, rank loss, indefinite two-way covariance or failure to converge.
/// @see Gaure (2013). OLS with multiple high dimensional category variables. https://doi.org/10.1016/j.csda.2013.03.024
#[wasm_bindgen(js_name = fixedEffects, unchecked_return_type = "generated.econ.FeFit")]
pub fn fixed_effects(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.FeSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::FeSpec = specification(&spec)?;
    let y = numbers(&y, "y")?;
    let x = matrix(&x, "x", spec.names.len(), Some(y.len()))?;
    to_js_value(&econ::fixed_effects(&x, &y, &spec).map_err(to_js_err)?)
}

/// Measure cross-sectional dependence in the retained fixed-effects residuals.
/// @param fit - Complete fixedEffects result, including retained entity and period keys and absolute roundoff tolerances in outcome units. Pairs with unresolved variation on shared dates are excluded.
/// @returns Pairwise overlaps on exact periods, correlations and the Pesaran CD statistic and two-sided probability. Time effects, too few entities or an undefined pair suppress CD inference with a reason. Correlations use at least two shared periods with resolved variation on each side.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for malformed fits, inconsistent row indices, duplicate entity-period keys or numerical failure.
/// @see Pesaran (2004). General Diagnostic Tests for Cross Section Dependence in Panels. https://docs.iza.org/dp1240.pdf
#[wasm_bindgen(js_name = panelDependence, unchecked_return_type = "generated.econ.PanelDependence")]
pub fn panel_dependence(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.FeFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    let fit = object(&fit, "fit")?;
    to_js_value(&econ::panel_dependence(&fit).map_err(to_js_err)?)
}

/// Fit linear conditional quantiles by minimizing asymmetric absolute loss.
/// @param x - Finite predictor rows or a flat row-major buffer, omitting any intercept. Pass [] for an intercept-only fit.
/// @param y - Finite outcomes in predictor row order and original target units. Supply more observations than coefficients.
/// @param spec - Ordered predictor names, intercept choice and strictly increasing quantiles in (0, 1). Optional bootstrap requires an unsigned 32-bit seed and defaults to 999 draws (minimum two) and level 0.95 in (0, 1) for pointwise percentile intervals. Supply clusters to resample whole groups instead of individual rows. Supply one signed 32-bit code per row for at least two distinct groups.
/// @returns Coefficients, fits, residuals and solver diagnostics per quantile, adjacent crossing count and optional uncertainty flattened in quantile then coefficient order. A failed replication drops every term in the draw. Standard errors and intervals are null if fewer than two draws succeed or more than 5% fail.
/// @throws TypeError - Pass x as numeric rows or a flat buffer, y as a numeric vector and spec as a plain object.
/// @throws Error - Throws for malformed data, invalid quantiles or resampling options, rank loss, solver failure or unrepresentable results.
/// @see Koenker and Bassett (1978). Regression Quantiles. https://doi.org/10.2307/1913643
/// @see Portnoy and Koenker (1997). The Gaussian Hare and the Laplacian Tortoise: Computability of Squared-Error Versus Absolute-Error Estimators. https://doi.org/10.1214/ss/1030037960
#[wasm_bindgen(js_name = econQuantile, unchecked_return_type = "generated.econ.QuantileFit")]
pub fn quantile(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.QuantileSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::QuantileSpec = specification(&spec)?;
    let y = numbers(&y, "y")?;
    let x = matrix(&x, "x", spec.names.len(), Some(y.len()))?;
    to_js_value(&econ::quantile(&x, &y, &spec).map_err(to_js_err)?)
}

/// Predict conditional quantiles in the original outcome units without rearranging crossings.
/// @param fit - Stored quantile regression fit, including the estimated slopes in quantile order.
/// @param x - Finite predictor rows or a flat row-major buffer in the training units. Omit the intercept. Supply [] for one intercept-only prediction.
/// @param names - Original ordered slope labels excluding the intercept.
/// @returns One prediction vector per quantile in input row order, plus the number of adjacent quantile crossings across rows.
/// @throws TypeError - Pass the fit as an object, x as numeric rows or a flat buffer and names as an array of strings.
/// @throws Error - Throws for invalid fits, reordered columns, partial rows, nonfinite predictors or numerical failure.
#[wasm_bindgen(js_name = predictQuantile, unchecked_return_type = "generated.econ.QuantilePrediction")]
pub fn predict_quantile(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.QuantileFit")] fit: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly string[]")] names: JsValue,
) -> Result<JsValue, JsValue> {
    let fit = object(&fit, "fit")?;
    let (x, names) = prediction_inputs(&x, &names)?;
    to_js_value(&econ::predict_quantile(&fit, &x, &names).map_err(to_js_err)?)
}

/// Fit a Huber regression with iterative observation weights and a robust residual scale.
/// @param x - Finite predictor rows or a flat row-major buffer in specification order. Omit the intercept and pass [] for an intercept-only fit.
/// @param y - One finite outcome in the original target units per predictor row. Supply more observations than coefficients.
/// @param spec - Ordered slope names, intercept choice, positive tuning constant in residual scale units (default 1.345), tolerance in (0, 1) for fitted values and scale relative to the previous scale (default 1e-8) and positive max_iterations (default 100). Optional bootstrap requires an unsigned 32-bit seed and defaults to 999 draws (minimum two) and level 0.95 in (0, 1) for pointwise percentile intervals. Supply clusters to resample whole groups instead of individual rows. Supply one signed 32-bit code per row for at least two distinct groups.
/// @returns Named coefficients, fitted values, residuals, final weights, scale in target units, iteration count and optional bootstrap uncertainty. Bootstrap vectors follow the single coefficient order, with the intercept first when fitted. Standard errors and intervals are null if fewer than two draws succeed or more than 5% fail.
/// @throws TypeError - Pass x as numeric rows or a flat buffer, y as a numeric vector and spec as a plain object.
/// @throws Error - Throws for malformed inputs, invalid controls, rank loss, unresolved scale, nonconvergence or numerical failure.
/// @see Huber (1964). Robust Estimation of a Location Parameter. https://doi.org/10.1214/aoms/1177703732
#[wasm_bindgen(js_name = robust, unchecked_return_type = "generated.econ.RobustFit")]
pub fn robust(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RobustSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::RobustSpec = specification(&spec)?;
    let y = numbers(&y, "y")?;
    let x = matrix(&x, "x", spec.names.len(), Some(y.len()))?;
    to_js_value(&econ::robust(&x, &y, &spec).map_err(to_js_err)?)
}

/// Apply the fitted Huber regression coefficients to new observations.
/// @param fit - Stored robust fit with its original coefficient order and intercept choice.
/// @param x - Finite predictor rows or a flat row-major buffer on the original scale. Omit the intercept. Pass [] for one intercept-only prediction.
/// @param names - Exact original slope labels in column order, excluding the intercept.
/// @returns A Float64Array of predictions in target units, one per input row.
/// @throws TypeError - Pass the fit as an object, x as numeric rows or a flat buffer and names as an array of strings.
/// @throws Error - Throws for inconsistent fits, reordered columns, invalid predictors or numerical failure.
#[wasm_bindgen(js_name = predictRobust)]
pub fn predict_robust(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RobustFit")] fit: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly string[]")] names: JsValue,
) -> Result<Box<[f64]>, JsValue> {
    let fit = object(&fit, "fit")?;
    let (x, names) = prediction_inputs(&x, &names)?;
    econ::predict_robust(&fit, &x, &names)
        .map(Vec::into_boxed_slice)
        .map_err(to_js_err)
}

/// The reduced form and both structural estimators use the same observation layout.
struct IvInputs {
    controls: Vec<f64>,
    y: Vec<f64>,
    treatment: Vec<f64>,
    instruments: Vec<f64>,
    spec: econ::IvSpec,
}

impl IvInputs {
    fn read(
        controls: JsValue,
        y: JsValue,
        treatment: JsValue,
        instruments: JsValue,
        spec: JsValue,
    ) -> Result<Self, JsValue> {
        let spec: econ::IvSpec = specification(&spec)?;
        let y = numbers(&y, "y")?;
        let n = Some(y.len());
        Ok(Self {
            controls: matrix(&controls, "controls", spec.controls.len(), n)?,
            y,
            treatment: numbers(&treatment, "treatment")?,
            instruments: matrix(&instruments, "instruments", spec.instruments.len(), n)?,
            spec,
        })
    }
}

/// Estimate a cross-sectional or panel two-stage least-squares model with one endogenous regressor.
/// @param controls - Exogenous predictor rows or flat row-major values, excluding the intercept. Pass [] for no controls.
/// @param y - Finite outcomes, one per observation.
/// @param treatment - Finite values of the endogenous regressor in outcome order.
/// @param instruments - Finite rows or a flat row-major buffer with at least one excluded instrument in spec.instruments order per outcome. Controls and any intercept enter automatically.
/// @param spec - Distinct control, treatment and instrument names and level in (0, 1). For cross sections choose "classical" or "hc1" covariance and set intercept as needed. For panel IV supply aligned signed 32-bit entities and periods and a time_effects flag inside panel, disable the intercept and choose entity-clustered "cr0" or "cr1".
/// @returns Structural fit with treatment last, optional panel sample details, partial first-stage R² and joint excluded-instrument test. A singular test covariance leaves the statistic and probability null with a reason.
/// @throws TypeError - Supply numeric design and instrument arrays, numeric observations and a plain specification object.
/// @throws Error - Throws for malformed data, invalid covariance options, insufficient instrument rank, panel identification collapse or numerical failure.
/// @see Basmann (1957). A Generalized Classical Method of Linear Estimation of Coefficients in a Structural Equation. https://www.jstor.org/stable/i332608
/// @see linearmodels. linear IV covariance formulas. https://bashtage.github.io/linearmodels/iv/mathematical-formula.html
#[wasm_bindgen(js_name = iv, unchecked_return_type = "generated.econ.IvFit")]
pub fn iv(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] controls: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] treatment: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] instruments: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.IvSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let data = IvInputs::read(controls, y, treatment, instruments, spec)?;
    to_js_value(
        &econ::iv(
            &data.controls,
            &data.y,
            &data.treatment,
            &data.instruments,
            &data.spec,
        )
        .map_err(to_js_err)?,
    )
}

/// Test a specified structural effect using the Anderson–Rubin reduced form.
/// @param controls - Exogenous predictor rows or flat row-major values, excluding the constant. Pass [] for no controls.
/// @param y - Finite outcomes in observation order.
/// @param treatment - One finite endogenous regressor value per outcome.
/// @param instruments - Finite rows or a flat row-major buffer with at least one excluded instrument in spec.instruments order per outcome. Controls and any intercept enter automatically.
/// @param spec - Distinct control, treatment and instrument names and level in (0, 1). For cross sections choose "classical" or "hc1" covariance and set intercept as needed. For panel IV supply aligned signed 32-bit entities and periods and a time_effects flag inside panel, disable the intercept and choose entity-clustered "cr0" or "cr1".
/// @param nullValue - Finite hypothesized coefficient, in outcome units per unit of treatment.
/// @returns Joint excluded-instrument test on the null-adjusted outcome with F or chi-square reference and upper-tail probability. A singular test covariance leaves the statistic and probability null with a reason.
/// @throws TypeError - Supply numeric design and instrument arrays, numeric observations and a plain specification object.
/// @throws Error - Throws for invalid panel keys, covariance or null, an unidentified reduced form or numerical failure.
/// @see Anderson and Rubin (1949). Estimation of the Parameters of a Single Equation in a Complete System of Stochastic Equations. https://www.jstor.org/stable/2236803
#[wasm_bindgen(js_name = andersonRubin, unchecked_return_type = "generated.econ.InstrumentTest")]
pub fn anderson_rubin(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] controls: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] treatment: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] instruments: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.IvSpec")] spec: JsValue,
    #[wasm_bindgen(js_name = "nullValue", unchecked_param_type = "number")] null_value: JsValue,
) -> Result<JsValue, JsValue> {
    let null_value = js_f64(&null_value, "nullValue")?;
    let data = IvInputs::read(controls, y, treatment, instruments, spec)?;
    to_js_value(
        &econ::anderson_rubin(
            &data.controls,
            &data.y,
            &data.treatment,
            &data.instruments,
            &data.spec,
            null_value,
        )
        .map_err(to_js_err)?,
    )
}

/// Estimate a linear generalized method of moments model with a declared instrument matrix.
/// @param x - Finite predictor rows or flat row-major values, in coefficient-name order. Omit the intercept.
/// @param y - Finite outcome per observation in predictor row order.
/// @param instruments - Rows or a flat row-major buffer containing all instruments, including any exogenous controls, excluding the intercept.
/// @param spec - Regressor and instrument names, unique within each matrix. The intercept flag adds a leading constant to both. Including it, require at least as many instruments as coefficients and fewer than rows. Choose weighting "identity" in original instrument units, "two_stage" for two-stage least squares or "two_step" to reweight by the inverse moment covariance at the two-stage fit.
/// @returns Coefficients and HC0 covariance in name order and residuals in input order. Only overidentified "two_step" fits report Hansen J and its p-value. Otherwise both are null with a reason.
/// @throws TypeError - Supply numeric design and instrument arrays, numeric observations and a plain specification object.
/// @throws Error - Throws for malformed inputs, insufficient instruments, rank loss or numerical failure.
/// @see Hansen (1982). Large Sample Properties of Generalized Method of Moments Estimators. https://larspeterhansen.org/wp-content/uploads/2016/11/Hansen-econometrica-GMM.pdf
#[wasm_bindgen(js_name = gmm, unchecked_return_type = "generated.econ.GmmFit")]
pub fn gmm(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] instruments: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.GmmSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::GmmSpec = specification(&spec)?;
    let y = numbers(&y, "y")?;
    let x = matrix(&x, "x", spec.names.len(), Some(y.len()))?;
    let instruments = matrix(
        &instruments,
        "instruments",
        spec.instruments.len(),
        Some(y.len()),
    )?;
    to_js_value(&econ::gmm(&x, &y, &instruments, &spec).map_err(to_js_err)?)
}

/// Estimate cohort-time differences in differences against never-treated units.
/// @param y - Finite outcomes on a balanced panel, one per entity-period key.
/// @param treated - One boolean status per outcome. At least one entity must adopt permanently and at least one must remain untreated throughout.
/// @param spec - One unique signed 32-bit entity and period pair per row, the same dates for all entities and level in (0, 1). Include the calendar period immediately before each adoption.
/// @returns Cohort-time effects, event-time aggregates, support and raw joint influence covariance. With one control or any contributing single-entity cohort, standard errors and bounds are null and `unavailable` explains why. The normalized reference at event time −1 keeps known zero bounds.
/// @throws TypeError - Supply numeric outcomes, boolean indicators and a specification object.
/// @throws Error - Throws for invalid data types, incomplete panels, treatment reversals, missing controls or numerical failure.
/// @see Callaway and Sant’Anna (2021). Difference-in-Differences with Multiple Time Periods. https://doi.org/10.1016/j.jeconom.2020.12.001
#[wasm_bindgen(js_name = did, unchecked_return_type = "generated.econ.DidFit")]
pub fn did(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly boolean[]")] treated: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DidSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let y = numbers(&y, "y")?;
    let treated = bool_vector(&treated, "treated")?;
    to_js_value(&econ::did(&y, &treated, &specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate a sharp or fuzzy regression discontinuity with robust bias correction.
/// @param score - Finite running variable in the same units as the cutoff. Ties enter the right side.
/// @param y - Finite outcomes in score order, one per input observation.
/// @param treatment - Take-up values aligned with the scores for a fuzzy design, or null for a sharp design.
/// @param spec - Cutoff and positive bandwidth and bias_bandwidth in score units, with level in (0, 1). On each side, require at least three rows with two distinct scores strictly inside the estimation half-width and four rows with three distinct scores inside the quadratic pilot half-width.
/// @returns Right-minus-left conventional and bias-corrected estimates with HC0 uncertainty and zero-based local row indices. Fuzzy effects use outcome units per treatment unit. Check weak_treatment for a treatment interval containing zero.
/// @throws TypeError - Supply numeric scores and outcomes, a compatible treatment vector if present and a specification object.
/// @throws Error - Throws for invalid inputs, too few distinct local scores, an undefined fuzzy ratio or numerical failure.
/// @see Calonico, Cattaneo and Titiunik (2014). Robust Nonparametric Confidence Intervals for Regression-Discontinuity Designs. https://rdpackages.github.io/references/Calonico-Cattaneo-Titiunik_2014_ECMA.pdf
#[wasm_bindgen(js_name = rd, unchecked_return_type = "generated.econ.RdFit")]
pub fn rd(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] score: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray | null")] treatment: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RdSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let score = numbers(&score, "score")?;
    let y = numbers(&y, "y")?;
    let treatment = (!treatment.is_null())
        .then(|| numbers(&treatment, "treatment"))
        .transpose()?;
    to_js_value(
        &econ::rd(&score, &y, treatment.as_deref(), &specification(&spec)?).map_err(to_js_err)?,
    )
}

/// Test one or more joint linear restrictions on a fitted coefficient vector.
/// @param fit - Stored linear result with coefficient names and covariance in the same order.
/// @param spec - One to K independent rows in restrictions with K finite weights each in coefficient order, any intercept first. Supply one finite target in the units of each weighted sum. Use zero weights on terms with undefined inference.
/// @returns Wald statistic, reference degrees of freedom and p-value under classical F or robust chi-squared inference.
/// @throws TypeError - Both `fit` and `spec` must be plain objects.
/// @throws Error - Throws for a malformed fit, incompatible or redundant restrictions, unsupported covariance or numerical failure.
/// @see Wald (1943). Tests of Statistical Hypotheses Concerning Several Parameters When the Number of Observations Is Large. https://doi.org/10.1090/S0002-9947-1943-0012401-3
#[wasm_bindgen(js_name = waldTest, unchecked_return_type = "generated.econ.WaldTest")]
pub fn wald_test(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.LinearFit")] fit: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.WaldSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::wald_test(&object(&fit, "fit")?, &specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate time-varying exposures with trailing regressions and HAC uncertainty.
/// @param x - Finite chronological predictor rows or a flat row-major buffer with one column per slope label. Omit the constant. Use [] for an intercept-only fit.
/// @param y - Finite observed outcomes aligned to the predictor rows in the original outcome units.
/// @param spec - Unique slope names, intercept flag and level in (0, 1). Set window in observations above the coefficient count and at most the sample size. Choose "bartlett", "parzen", "tukey_hanning" or "quadratic_spectral" with bandwidth in periods below window. Zero gives HC0. Positive b sets scale b + 1, retaining all pairs for quadratic spectral. Strictly increasing signed 32-bit periods preserve gaps in lag distances. Omit periods for consecutive zero-based dates.
/// @returns One row per complete window labelled by its ending period, with coefficients, HAC standard errors and pointwise bounds in name order, intercept first if present. Bounds are null for unresolved variance.
/// @throws TypeError - Pass x as numeric rows or a flat buffer, y as a numeric vector and spec as a plain object.
/// @throws Error - Throws for invalid dimensions, dates, window or covariance settings, loss of rank or numerical failure.
/// @see Newey and West (1987). A Simple, Positive Semi-Definite, Heteroskedasticity and Autocorrelation Consistent Covariance Matrix. https://doi.org/10.2307/1913610
#[wasm_bindgen(js_name = rollingLinear, unchecked_return_type = "generated.econ.RollingFit")]
pub fn rolling_linear(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RollingSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::RollingSpec = specification(&spec)?;
    let y = numbers(&y, "y")?;
    let x = matrix(&x, "x", spec.names.len(), Some(y.len()))?;
    to_js_value(&econ::rolling_linear(&x, &y, &spec).map_err(to_js_err)?)
}

/// Test equality of regression coefficients before and after one prespecified date.
/// @param x - Finite chronological predictor rows or a flat row-major buffer, omitting the intercept.
/// @param y - One finite observed outcome per predictor row in the same order.
/// @param split - Predetermined zero-based row at which the second segment begins. Leave residual degrees of freedom in each segment.
/// @param spec - Slope labels, intercept flag, level in (0, 1) and "classical" covariance. Omit weights, periods and cluster codes.
/// @returns Chow F statistic and upper-tail probability for a joint change in the fitted coefficients.
/// @throws TypeError - Supply numeric predictors and outcomes, an integer split and a specification object.
/// @throws Error - Throws for invalid observations, unsupported settings, insufficient segment length, rank loss, unresolved residual variation or numerical failure.
/// @see Chow (1960). Tests of Equality Between Sets of Coefficients in Two Linear Regressions. https://doi.org/10.2307/1910133
#[wasm_bindgen(js_name = chowTest, unchecked_return_type = "generated.econ.ChowTest")]
pub fn chow_test(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] split: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.LinearSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::LinearSpec = specification(&spec)?;
    let y = numbers(&y, "y")?;
    let x = matrix(&x, "x", spec.names.len(), Some(y.len()))?;
    to_js_value(&econ::chow_test(&x, &y, js_uint(&split, "split")?, &spec).map_err(to_js_err)?)
}

/// Assess regression stability from the cumulative sum of OLS residuals.
/// @param fit - Unweighted result of linear with an intercept and at least three chronologically ordered observations. The statistic uses the fitted residual degrees of freedom regardless of covariance choice.
/// @returns Maximum absolute standardized cumulative deviation and its asymptotic probability under parameter stability.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid or unsupported fits, unresolved residual variance or numerical failure.
/// @see Ploberger and Krämer (1992). The CUSUM Test with OLS Residuals. https://doi.org/10.2307/2951597
#[wasm_bindgen(js_name = cusumTest, unchecked_return_type = "generated.econ.CusumTest")]
pub fn cusum_test(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.LinearFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::cusum_test(&object(&fit, "fit")?).map_err(to_js_err)?)
}

/// Tabulate binary logit coefficients and their stored Fisher standard errors.
/// @param fit - Complete result of `logit` with its original labels, ridge setting and training diagnostics.
/// @returns A `TableEnvelope` with one row per `term` in fitted order. The optional intercept `estimate` is in log odds and slopes measure log-odds changes per predictor unit. The `std_error` column uses the same units and is null when ridge penalizes slopes. An intercept-only fit retains its error.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for a malformed LogitFit, inconsistent coefficient labels, invalid training diagnostics or standard errors inconsistent with the ridge setting.
#[wasm_bindgen(js_name = logitTable, unchecked_return_type = "TableEnvelope")]
pub fn logit_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.LogitFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::LogitFit::to_table)
}

/// Tabulate Huber regression coefficients and stored pointwise bootstrap intervals.
/// @param fit - Complete result of `robust` with its original term order and optional bootstrap summaries.
/// @returns A `TableEnvelope` with one row per `term`, intercept first if fitted. Each `estimate` is in original coefficient units, as are the bootstrap `std_error`, `lower` and `upper`. These three columns are null without resampling or when inference was suppressed.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for a malformed RobustFit or when term labels, estimates or bootstrap summaries are misaligned.
#[wasm_bindgen(js_name = robustTable, unchecked_return_type = "TableEnvelope")]
pub fn robust_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RobustFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::RobustFit::to_table)
}

/// Tabulate quantile regression coefficients and bootstrap errors.
///
/// The corresponding Python method is `QuantileFit.to_arrow()`.
/// @param fit - Complete quantile result with matching quantile and term order in coefficients and any flattened bootstrap summaries.
/// @returns `TableEnvelope` with one row per quantile and term: `quantile`, `term`, `estimate`, and the bootstrap `std_error`, `lower` and `upper` (null without a bootstrap or when inference is suppressed).
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for a malformed QuantileFit, incomplete bootstrap summaries or a mismatch between the coefficient and quantile axes.
#[wasm_bindgen(js_name = quantileTable, unchecked_return_type = "TableEnvelope")]
pub fn quantile_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.QuantileFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::QuantileFit::to_table)
}

/// Tabulate coefficient estimates in original units by window end period.
/// @param fit - Result of rollingLinear with one coefficient row for each entry of end_periods and one column per name.
/// @returns One row per completed window, with end_period followed by one coefficient column per name in original units.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for a malformed RollingFit or incompatible table dimensions.
#[wasm_bindgen(js_name = rollingLinearTable, unchecked_return_type = "TableEnvelope")]
pub fn rolling_linear_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RollingFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::RollingFit::to_table)
}

/// Tabulate event-time effects and nullable intervals in outcome units.
/// @param fit - Result of did containing event-time aggregates relative to each cohort’s adoption date.
/// @returns One row per event_time with estimate, std_error, lower and upper in outcome units. Unavailable uncertainties are null.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for a malformed DidFit or incompatible table dimensions.
#[wasm_bindgen(js_name = didTable, unchecked_return_type = "TableEnvelope")]
pub fn did_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DidFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::DidFit::to_table)
}
