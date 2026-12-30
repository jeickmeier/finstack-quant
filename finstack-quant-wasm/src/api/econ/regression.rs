//! Regression, panel, instrumental variable and policy study bindings.

use super::input::{bool_vector, matrix, numbers, object, prediction_inputs, specification};
use crate::utils::input::{js_f64, js_uint};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Estimate ordinary or analytically weighted least squares with coefficient inference.
/// @param x - Finite predictor rows or a flat row-major buffer. Supply one column per name and omit the intercept.
/// @param y - Finite outcomes in predictor row order, one per observation.
/// @param spec - Ordered predictor names, intercept flag, covariance rule, confidence level in (0, 1) and optional positive weights. Supply signed 32-bit codes in clusters for cr0 or cr1 and in both clusters and other_clusters for cr0_two_way or cr1_two_way. For HAC use {hac: {bandwidth: 1, kernel: "bartlett"}} or choose parzen, tukey_hanning or quadratic_spectral. Zero bandwidth gives HC0. Positive b sets scale b + 1 with all pairs retained for quadratic spectral. Optional strictly increasing HAC period ordinals preserve calendar gaps.
/// @returns Named estimates, covariance, tests, residuals and diagnostics, including marginal and intersection counts for two-way clustering. For each term with zero or numerically unresolved variance, statistics, p_values, lower and upper contain null and a warning identifies the term. The estimate and standard error remain available.
/// @throws Error - Throws for invalid types, mismatched or nonfinite inputs, rank loss, invalid inference options or numerical failure.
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
/// @param spec - Slope names, intercept flag, signed 32-bit cluster codes (two or more groups), term name, increasing nulls in coefficient units, level in (0, 1) and restricted pilot flag. For exact sign enumeration use weights "exact" and empty draws. For Rademacher or Webb supply at least two draws in ascending cluster order or leave draws empty and specify an unsigned 32-bit seed and at least two replications. Simulations use equiprobable codes with replacement from PCG64 stream zero and reuse draws across nulls. Rademacher codes are ±1. Webb codes ±1, ±2 and ±3 give signed square roots of 0.5, 1 and 1.5.
/// @returns CR1 statistics, inclusive absolute tail counts and fractions without a pseudocount, and membership at each null where p exceeds one minus level. No interpolation.
/// @throws Error - Throws for invalid design, group, schedule or grid, excessive work, rank loss, undefined statistics or numerical failure.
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
/// @returns Ordered log-odds coefficients, fitted probabilities, unpenalized log likelihood and iteration count. Model-based standard errors are available only for zero ridge strength.
/// @throws Error - Throws for invalid labels, shapes, outcomes or penalties, nonfinite data or numerical failure. Unpenalized fitting also requires more rows than coefficients, full rank and no complete or quasi-complete separation.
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
/// @param fit - Result of linear. The fitted covariance, reference degrees of freedom and confidence level determine interval widths.
/// @param x - Finite predictor rows or a flat row-major buffer in the fitted units. Omit the constant. For an intercept-only model, [] or [[]] requests one mean.
/// @param names - Exact ordered slope labels used for estimation, excluding the intercept. Supply [] for an intercept-only model.
/// @returns Mean, standard error and confidence limits per row in the outcome units, plus the stored level. Intervals exclude future observation noise.
/// @throws Error - Throws for malformed or unsupported fits, reordered or mismatched labels, invalid predictors or numerical failure.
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
/// @param spec - Predictor names, aligned entity and period codes, time-effects flag, covariance and interval probability. Choose classical errors, entity clustering (cr0 or cr1), or entity and period clustering (cr0_two_way or cr1_two_way) independently of the time-effects flag.
/// @returns Within regression, retained keys and absolute residual tolerances in outcome units, retained and pruned row indices, absorbed rank and convergence diagnostics.
/// @throws Error - Throws for malformed inputs, repeated panel keys, unsupported inference, rank loss or failure to converge.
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
/// @returns Pairwise overlaps on exact periods, correlations and the Pesaran CD statistic and two-sided probability. Time effects or undefined pairs suppress inference with a reason.
/// @throws Error - Throws for malformed fits, inconsistent row indices, duplicate entity-period keys or numerical failure.
#[wasm_bindgen(js_name = panelDependence, unchecked_return_type = "generated.econ.PanelDependence")]
pub fn panel_dependence(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.FeFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    let fit = object(&fit, "fit")?;
    to_js_value(&econ::panel_dependence(&fit).map_err(to_js_err)?)
}

/// Fit linear conditional quantiles by minimizing asymmetric absolute loss.
/// @param x - Finite predictor rows or a flat row-major buffer, omitting any intercept. Pass [] for an intercept-only fit.
/// @param y - Finite outcomes in the same row order, in the original target units.
/// @param spec - Ordered predictor names, intercept choice and strictly increasing quantiles in (0, 1). Optional bootstrap requires a seed and defaults to 999 draws and 95% pointwise intervals. Supply clusters to resample whole groups instead of individual rows.
/// @returns Coefficients, fits, residuals and solver diagnostics per quantile, adjacent crossing count and optional uncertainty flattened in quantile then coefficient order.
/// @throws Error - Throws for malformed data, invalid quantiles or resampling options, rank loss, solver failure or unrepresentable results.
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
/// @param y - One finite outcome in the original target units per predictor row.
/// @param spec - Ordered slope names, intercept choice, positive tuning constant (default 1.345), tolerance (default 1e-8) and iteration limit (default 100). Optional bootstrap requires a seed and defaults to 999 draws and 95% pointwise intervals. Supply clusters to resample whole groups instead of individual rows.
/// @returns Named coefficients, fitted values, residuals, final weights, scale in target units, iteration count and optional bootstrap uncertainty.
/// @throws Error - Throws for malformed inputs, invalid controls, rank loss, unresolved scale, nonconvergence or numerical failure.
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
/// @param instruments - Excluded instrument rows or a flat row-major buffer aligned with the outcomes.
/// @param spec - Control, treatment and instrument names, intercept flag, covariance and confidence level. Omit panel keys for cross sections, or set intercept to false, choose cr0 or cr1 covariance and supply panel keys for panel IV.
/// @returns Structural estimates, optional panel provenance, covariance and first-stage identification diagnostics.
/// @throws Error - Throws for malformed data, invalid covariance options, insufficient instrument rank, panel identification collapse or numerical failure.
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
/// @param instruments - Excluded instrument rows or flat row-major values aligned with outcomes.
/// @param spec - Variable names, covariance, confidence level, intercept choice and optional panel keys.
/// @param nullValue - Finite hypothesized coefficient, in outcome units per unit of treatment.
/// @returns Joint instrument test on the null-adjusted outcome, with its reference law and tail probability.
/// @throws Error - Throws for invalid inputs, an unidentified reduced form or numerical failure. Singular test covariance marks the test unavailable.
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
/// @param spec - Predictor and instrument names, shared intercept flag and identity, two-stage or two-step weighting.
/// @returns Named estimates, residuals, covariance and the overidentification test or its reason for unavailability.
/// @throws Error - Throws for malformed inputs, insufficient instruments, rank loss or numerical failure.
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
/// @param treated - Boolean status per row. Adoption is absorbing and at least one unit must remain untreated.
/// @param spec - Entity and period codes aligned with outcomes and a confidence level strictly between zero and one.
/// @returns Cohort-time effects, event-time aggregates, support and raw joint influence covariance. With one control or any contributing single-entity cohort, standard errors and bounds are null and `unavailable` explains why. The normalized reference at event time −1 keeps known zero bounds.
/// @throws Error - Throws for invalid data types, incomplete panels, treatment reversals, missing controls or numerical failure.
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
/// @param spec - Cutoff, positive estimation and bias bandwidths in score units, and interval probability.
/// @returns Conventional and bias-corrected estimates, uncertainty, local row indices and support diagnostics.
/// @throws Error - Throws for invalid inputs, too few distinct local scores, an undefined fuzzy ratio or numerical failure.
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
/// @param spec - Independent restriction rows in coefficient order and a target for each row. Include the intercept column first if present in the fit.
/// @returns Wald statistic, reference degrees of freedom and p-value under classical F or robust chi-squared inference.
/// @throws Error - Throws for a malformed fit, incompatible or redundant restrictions, unsupported covariance or numerical failure.
#[wasm_bindgen(js_name = waldTest, unchecked_return_type = "generated.econ.WaldTest")]
pub fn wald_test(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.LinearFit")] fit: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.WaldSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::wald_test(&object(&fit, "fit")?, &specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate time-varying exposures with trailing regressions and HAC uncertainty.
/// @param x - Finite predictor rows or a flat row-major buffer in chronological order with one column per slope label.
/// @param y - Finite observed outcomes aligned to the predictor rows in the original outcome units.
/// @param spec - Slope labels, intercept flag, observation window, confidence level, lag bandwidth and kernel. Optional strictly increasing period ordinals preserve gaps.
/// @returns Coefficients and pointwise intervals in each complete window, labelled by its last period.
/// @throws Error - Throws for invalid dimensions, dates, window or covariance settings, loss of rank or numerical failure.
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
/// @param spec - Column labels, intercept flag, confidence level and classical covariance for unweighted least squares.
/// @returns Chow F statistic and upper-tail probability for a joint change in the fitted coefficients.
/// @throws Error - Throws for invalid observations, unsupported fit settings, invalid split, unidentified regressions or numerical failure.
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
/// @param fit - Unweighted ordinary least-squares fit with an intercept and residuals in chronological order.
/// @returns Maximum absolute standardized cumulative deviation and its asymptotic probability under parameter stability.
/// @throws Error - Throws for invalid or unsupported fits, unresolved residual variance or numerical failure.
#[wasm_bindgen(js_name = cusumTest, unchecked_return_type = "generated.econ.CusumTest")]
pub fn cusum_test(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.LinearFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::cusum_test(&object(&fit, "fit")?).map_err(to_js_err)?)
}

/// Tabulate quantile regression coefficients and bootstrap errors.
///
/// Free-function twin of Python `econ.quantile_table` (Rust `QuantileFit::to_table`).
/// @param fit - `QuantileFit` returned by `quantile`.
/// @returns `TableEnvelope` with one row per quantile and term: `quantile`, `term`, `estimate`, and the bootstrap `std_error`, `lower` and `upper` (null without a bootstrap).
/// @throws Error - Throws if `fit` does not match the `QuantileFit` schema or the coefficients are not one value per term and quantile.
#[wasm_bindgen(js_name = quantileTable, unchecked_return_type = "TableEnvelope")]
pub fn quantile_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.QuantileFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::QuantileFit::to_table)
}

/// Tabulate coefficient estimates in original units by window end period.
/// @param fit - Complete RollingFit record with the original ordering and units.
/// @returns A TableEnvelope of coefficient estimates in original units by window end period.
/// @throws Error - Throws for a malformed RollingFit or incompatible table dimensions.
#[wasm_bindgen(js_name = rollingLinearTable, unchecked_return_type = "TableEnvelope")]
pub fn rolling_linear_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RollingFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::RollingFit::to_table)
}

/// Tabulate event-time effects and nullable intervals in outcome units.
/// @param fit - Complete DidFit record with the original ordering and units.
/// @returns A TableEnvelope of event-time effects and nullable intervals in outcome units.
/// @throws Error - Throws for a malformed DidFit or incompatible table dimensions.
#[wasm_bindgen(js_name = didTable, unchecked_return_type = "TableEnvelope")]
pub fn did_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DidFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::DidFit::to_table)
}
