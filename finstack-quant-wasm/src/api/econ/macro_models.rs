//! Time-series, input-output and structural model bindings.

use super::input::{check_size, matrix, numbers, object, specification};
use crate::utils::input::{call_sync, invalid_type, js_f64, js_string_seq, js_uint};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use js_sys::{Float64Array, Function};
use wasm_bindgen::prelude::*;

/// Extract static principal components from a complete observation matrix.
/// @param x - At least two complete finite training rows or a flat row-major buffer with one column per named variable.
/// @param spec - Unique names in column order. All fits center the training data. Set standardize to true to divide each column by its sample standard deviation (N minus one divisor). Choose either components from one through numerical rank or threshold in (0, 1] for cumulative explained variance. A threshold of one retains the full numerical rank.
/// @returns Training means and scales, variable-by-component loadings, observation-by-component scores, retained variance shares, eigenvalues and residuals in original units.
/// @throws TypeError - Pass `x` as numeric rows or a flat buffer and `spec` as a plain object.
/// @throws Error - Throws for invalid or constant data, a rank exceeding the available variation, a cutoff splitting a tied subspace, a constant standardized variable or failed decomposition.
/// @see Jolliffe and Cadima (2016). Principal component analysis: a review and recent developments. https://doi.org/10.1098/rsta.2015.0202
/// @see R Core Team. Principal Components Analysis. https://stat.ethz.ch/R-manual/R-devel/library/stats/html/prcomp.html
#[wasm_bindgen(js_name = pca, unchecked_return_type = "generated.econ.PcaFit")]
pub fn pca(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PcaSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::PcaSpec = specification(&spec)?;
    let x = matrix(&x, "x", spec.names.len(), None)?;
    to_js_value(&econ::pca(&x, &spec).map_err(to_js_err)?)
}

/// Project held-out observations using the original PCA means, scales and loadings.
/// @param fit - Complete training fit from pca, including its two-part center, scales and loadings. Projection keeps these fixed.
/// @param x - One or more finite rows or a flat row-major buffer in the original variable order and units.
/// @param names - Exact training variable labels in column order.
/// @returns One row of scores per observation, with columns in retained component order.
/// @throws TypeError - Pass the fit as an object, x as numeric rows or a flat buffer and names as an array of strings.
/// @throws Error - Throws for an inconsistent fit, mismatched names, incomplete rows, nonfinite values or numerical failure.
/// @see Jolliffe and Cadima (2016). Principal component analysis: a review and recent developments. https://doi.org/10.1098/rsta.2015.0202
#[wasm_bindgen(js_name = projectPca, unchecked_return_type = "number[][]")]
pub fn project_pca(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PcaFit")] fit: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly string[]")] names: JsValue,
) -> Result<JsValue, JsValue> {
    let fit = object(&fit, "fit")?;
    let labels = names
        .dyn_ref::<js_sys::Array>()
        .ok_or_else(|| invalid_type("names", "expected an array of variable names"))?;
    check_size::<String>(labels.length() as usize, "names")?;
    let names = js_string_seq(&names, "names")?;
    let x = matrix(&x, "x", names.len(), None)?;
    to_js_value(&econ::project_pca(&fit, &x, &names).map_err(to_js_err)?)
}

/// Reconstruct variables from retained component scores using a stored PCA fit.
/// @param fit - Training fit supplying the loadings, original means and scales.
/// @param scores - One or more finite score rows or a flat row-major buffer with one column per retained component, preserving its fitted orientation.
/// @returns One reconstruction per row in original variable order and units. Omitted directions contribute zero to the centered reconstruction.
/// @throws TypeError - Supply a fit object and numeric scores.
/// @throws Error - Throws for an inconsistent fit, mismatched component count, nonfinite scores or numerical failure.
/// @see Jolliffe and Cadima (2016). Principal component analysis: a review and recent developments. https://doi.org/10.1098/rsta.2015.0202
#[wasm_bindgen(js_name = reconstructPca, unchecked_return_type = "number[][]")]
pub fn reconstruct_pca(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PcaFit")] fit: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] scores: JsValue,
) -> Result<JsValue, JsValue> {
    let fit: econ::PcaFit = object(&fit, "fit")?;
    let scores = matrix(&scores, "scores", fit.components, None)?;
    to_js_value(&econ::reconstruct_pca(&fit, &scores).map_err(to_js_err)?)
}

/// Transform a chronological series using one of the seven stationarity codes.
/// @param values - Finite levels in chronological order, strictly positive for codes 4 through 7. Supply at least one level for codes 1 and 4, two for 2 and 5 or three for 3, 6 and 7.
/// @param code - Codes 1–7 select levels, first differences, second differences, natural logs, first log differences, second log differences or changes in decimal growth. Code 7 returns `(x[t]/x[t-1] - 1) - (x[t-1]/x[t-2] - 1)` without scaling by 100 and loses two leading rows.
/// @returns Chronological Float64Array retaining every date for codes 1 and 4, losing one initial date for 2 and 5 or two for 3, 6 and 7.
/// @throws TypeError - Supply a numeric array and an integer transformation code.
/// @throws Error - Throws for invalid codes or values, too few observations or unrepresentable arithmetic.
/// @see McCracken and Ng (2016). FRED-MD: A Monthly Database for Macroeconomic Research. https://doi.org/10.1080/07350015.2015.1086655
#[wasm_bindgen(js_name = transform)]
pub fn transform(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] values: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] code: JsValue,
) -> Result<Box<[f64]>, JsValue> {
    let code = js_uint(&code, "code")?;
    econ::transform(&numbers(&values, "values")?, code)
        .map(Vec::into_boxed_slice)
        .map_err(to_js_err)
}

/// Recover original levels from transformed observations or forecast paths.
/// @param values - Finite chronological transformed observations. For code 7 supply successive differences of decimal growth without multiplying by 100.
/// @param code - Integer matching the forward transform. Codes 1–3 retain levels or use first or second differences. Codes 4–6 apply the same rules to natural logs. Code 7 differences decimal growth.
/// @param anchors - Original levels immediately before the path, oldest first. Pass [] for codes 1 and 4, one level for 2 and 5 or two for 3, 6 and 7. Codes 5 through 7 require positive anchors.
/// @returns Float64Array of reconstructed levels aligned with the transformed path.
/// @throws TypeError - Supply a numeric array and an integer transformation code.
/// @throws Error - Throws for invalid codes, an incorrect anchor count, inadmissible levels or numerical failure.
/// @see McCracken and Ng (2016). FRED-MD: A Monthly Database for Macroeconomic Research. https://doi.org/10.1080/07350015.2015.1086655
#[wasm_bindgen(js_name = inverseTransform)]
pub fn inverse_transform(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] values: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] code: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] anchors: JsValue,
) -> Result<Box<[f64]>, JsValue> {
    let code = js_uint(&code, "code")?;
    let values = numbers(&values, "values")?;
    let anchors = numbers(&anchors, "anchors")?;
    econ::inverse_transform(&values, code, &anchors)
        .map(Vec::into_boxed_slice)
        .map_err(to_js_err)
}

/// Fit an unrestricted vector autoregression and compute recursive shock responses.
/// @param x - Consecutive, equally spaced rows of finite observations, oldest first, or a flat row-major buffer. Supply one column per series in the declared order.
/// @param spec - Unique names in recursive Cholesky shock order, positive lags per equation, intercept flag for equation constants and positive forecast horizon H in periods. After lag trimming each equation needs at least as many residual degrees of freedom as series.
/// @returns Equation-major coefficients with optional intercept then lag blocks, innovation covariance divided by fitted dates, history and Granger tests. Forecasts and decimal variance shares cover 1 through H. Responses use period, response, shock order from 0 through H. Check stable before interpreting long horizons.
/// @throws TypeError - Pass `x` as numeric rows or a flat buffer and `spec` as a plain object.
/// @throws Error - Throws for malformed data, insufficient sample, rank loss, invalid covariance or numerical failure.
/// @see Lütkepohl (2005). New Introduction to Multiple Time Series Analysis. https://doi.org/10.1007/978-3-540-27752-1
#[wasm_bindgen(js_name = econVar, unchecked_return_type = "generated.econ.VarFit")]
pub fn var(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.VarSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::VarSpec = specification(&spec)?;
    let x = matrix(&x, "x", spec.names.len(), None)?;
    to_js_value(&econ::var(&x, &spec).map_err(to_js_err)?)
}

/// Compare candidate VAR orders using the same estimation dates for every lag order.
/// @param x - Finite ordered series as chronological rows or a flat row-major buffer, one column per name.
/// @param spec - Unique names in column order and intercept flag for separate equation constants. Compare orders one through lags after dropping the first lags response dates for every fit. A positive horizon is required but has no effect on selection.
/// @returns Common observation count, AIC, HQ and BIC choices and scores by increasing order. Exact ties favour the smaller order.
/// @throws TypeError - Pass `x` as numeric rows or a flat buffer and `spec` as a plain object.
/// @throws Error - Throws for malformed series, too few dates, singular candidate fits or numerical failure.
/// @see Pfaff (2008). VAR, SVAR and SVEC Models: Implementation Within R Package vars. https://www.jstatsoft.org/article/view/v027i04
#[wasm_bindgen(js_name = selectLags, unchecked_return_type = "generated.econ.LagSelection")]
pub fn select_lags(
    #[wasm_bindgen(unchecked_param_type = "NumericArray | NumericMatrix")] x: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.VarSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::VarSpec = specification(&spec)?;
    let x = matrix(&x, "x", spec.names.len(), None)?;
    to_js_value(&econ::select_lags(&x, &spec).map_err(to_js_err)?)
}

/// Estimate conditional ARIMA dynamics and forecast in the original series units.
/// @param y - Finite, evenly spaced levels, oldest first.
/// @param spec - Nonnegative AR order p and MA order q, differencing order d from zero through two, intercept for the differenced equation and positive forecast horizon in periods. Condition on the first p differenced observations with earlier shocks zero. Set select_p to true with q zero to choose the stationary order from zero through p minimizing BIC on common response dates.
/// @returns Optional constant then AR and positive-sign MA coefficients in lag order, innovations from zero-based row d + requested p, order criteria and stability diagnostics. Forecasts are in levels, with variances in squared original units conditional on fixed parameters.
/// @throws TypeError - Pass `y` as a numeric vector and `spec` as a plain object.
/// @throws Error - Throws for invalid orders or horizon, insufficient residual degrees of freedom, unidentified fits, no stationary invertible solution or failed estimation.
/// @see Hyndman and Athanasopoulos (2021). Forecasting: Principles and Practice. https://otexts.com/fpp3/arima.html
/// @see R Core Team. ARIMA Modelling of Time Series. https://stat.ethz.ch/R-manual/R-devel/library/stats/html/arima.html
#[wasm_bindgen(js_name = arima, unchecked_return_type = "generated.econ.ArimaFit")]
pub fn arima(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ArimaSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let y = numbers(&y, "y")?;
    to_js_value(&econ::arima(&y, &specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate serial dependence using exact calendar pairs when period codes are supplied.
/// @param y - N finite observations in chronological order unless explicit period labels are supplied.
/// @param spec - Set max_lag from one through N minus one, fit_df from zero through max_lag minus one and bandwidth independently from zero through N minus one. Choose bartlett, parzen, tukey_hanning or quadratic_spectral for kernel. Zero bandwidth selects lag zero. Positive b sets scale b + 1, using all pairs for quadratic spectral. Set demean to false for known zero means. Optional periods gives unique signed 32-bit dates used to sort rows and preserve calendar gaps. Supply other for a finite second series aligned in input order.
/// @returns Pair counts, autocovariances divided by N, ACF and partial ACF starting at lag zero and long-run covariance. Cross-correlations pair y at t with other at t minus each signed lag. Calendar gaps suppress the Ljung–Box test. Check unavailable for the reason.
/// @throws TypeError - Pass `y` as a numeric vector and `spec` as a plain object.
/// @throws Error - Throws for invalid lag or bandwidth choices, incompatible series, degenerate variation or numerical failure.
/// @see Ljung and Box (1978). On a measure of lack of fit in time series models. https://doi.org/10.1093/biomet/65.2.297
#[wasm_bindgen(js_name = correlogram, unchecked_return_type = "generated.econ.CorrelogramFit")]
pub fn correlogram(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.CorrelogramSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let y = numbers(&y, "y")?;
    to_js_value(&econ::correlogram(&y, &specification(&spec)?).map_err(to_js_err)?)
}

/// Test a scalar metric or paired difference with a circular block bootstrap.
/// @param a - At least two finite consecutive observations in chronological order, in the units expected by the metric.
/// @param b - A second series aligned with a, resampled using the same indices, or null for a one-sample test.
/// @param metric - Deterministic synchronous function returning one finite number. Each call receives a fresh Float64Array for one series, either the original or a bootstrap sample. Apply any annualization consistently.
/// @param spec - Unsigned 32-bit seed and block_length from one through half the sample size. Optional settings are replications B (at least two, default 999), level in (0, B/(B+1)] (default 0.95) and null_value in metric units (default zero).
/// @returns Original estimates, tested value (a or a minus b), bootstrap standard error and symmetric interval in metric units. The two-sided p-value counts absolute centered deviations at least as large as the observed distance to the null, adding one to the count and denominator.
/// @throws TypeError - Supply numeric observations, a synchronous metric function and a specification object.
/// @throws Error - Throws for invalid data, settings, an asynchronous or invalid callback result, or degenerate bootstrap variation. Exceptions from the metric propagate unchanged.
/// @see Politis and Romano (1992). A Circular Block-Resampling Procedure for Stationary Data. https://statistics.stanford.edu/technical-reports/circular-block-resampling-procedure-stationary-data
#[wasm_bindgen(js_name = metricTest, unchecked_return_type = "generated.econ.MetricTest")]
pub fn metric_test(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] a: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray | null")] b: JsValue,
    #[wasm_bindgen(unchecked_param_type = "(sample: Float64Array) => number")] metric: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.MetricSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let metric = metric
        .dyn_into::<Function>()
        .map_err(|_| invalid_type("metric", "expected a synchronous function"))?;
    let a = numbers(&a, "a")?;
    let b = (!b.is_null()).then(|| numbers(&b, "b")).transpose()?;
    // Keep the thrown JS object intact while unwinding through the Rust estimator.
    let mut exception = None;
    let evaluate = |sample: &[f64]| {
        call_sync(&metric, "metric", Some(&Float64Array::from(sample)))
            .and_then(|value| js_f64(&value, "metric result"))
            .map_err(|error| {
                exception = Some(error);
                finstack_quant_core::Error::Validation("Metric callback failed".into())
            })
    };
    let result = econ::metric_test(&a, b.as_deref(), evaluate, &specification(&spec)?);
    if let Some(error) = exception {
        return Err(error);
    }
    to_js_value(&result.map_err(to_js_err)?)
}

/// Test equality of two Sharpe ratios using paired returns and a Bartlett HAC standard error.
/// @param a - At least three finite decimal excess returns in consecutive periods, oldest first.
/// @param b - Second strategy's finite decimal excess returns for exactly the same periods as a.
/// @param spec - Positive periods_per_year for square-root annualization (one for per-period ratios), Bartlett bandwidth from zero through sample length minus one and level in (0, 1). Zero bandwidth allows contemporaneous dependence only. HAC adjusts the standard error alone.
/// @returns Annualized sample Sharpe ratios, their difference (a minus b), standard error, normal statistic, two-sided p-value and confidence bounds.
/// @throws TypeError - Supply numeric observations and a specification object.
/// @throws Error - Throws for mismatched samples, invalid settings, zero volatility, a degenerate comparison or numerical failure.
/// @see Ledoit and Wolf (2008). Robust performance hypothesis testing with the Sharpe ratio. https://doi.org/10.1016/j.jempfin.2008.03.002
#[wasm_bindgen(js_name = sharpeTest, unchecked_return_type = "generated.econ.SharpeTest")]
pub fn sharpe_test(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] a: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] b: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SharpeSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let a = numbers(&a, "a")?;
    let b = numbers(&b, "b")?;
    to_js_value(&econ::sharpe_test(&a, &b, &specification(&spec)?).map_err(to_js_err)?)
}

/// Test the unit-root null with a fixed-order augmented Dickey–Fuller regression.
/// @param y - Finite, equally spaced levels of one observed series in chronological order without gaps. Estimated cointegrating residuals need a different reference distribution.
/// @param spec - Number of lagged differences (zero for plain Dickey–Fuller) and a regression choice of "none", "constant" or "trend" (constant and linear trend).
/// @returns Effective sample size, test statistic, asymptotic MacKinnon left-tail p-value and finite-sample critical values at 1%, 5% and 10%. Reject below the selected critical value. Critical values extrapolate below 20 regression rows.
/// @throws TypeError - Pass `y` as a numeric vector and `spec` as a plain object.
/// @throws Error - Throws for invalid settings, insufficient observations, a degenerate regression or numerical failure.
/// @see Dickey and Fuller (1979). Distribution of the Estimators for Autoregressive Time Series with a Unit Root. https://doi.org/10.1080/01621459.1979.10482531
/// @see MacKinnon (1994). Approximate Asymptotic Distribution Functions for Unit-Root and Cointegration Tests. https://www.jstor.org/stable/1391481
/// @see MacKinnon (2010). Critical Values for Cointegration Tests. https://www.econ.queensu.ca/sites/econ.queensu.ca/files/wpaper/qed_wp_1227.pdf
#[wasm_bindgen(js_name = adf, unchecked_return_type = "generated.econ.AdfTest")]
pub fn adf(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.AdfSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let y = numbers(&y, "y")?;
    to_js_value(&econ::adf(&y, &specification(&spec)?).map_err(to_js_err)?)
}

/// Estimate the Hurst exponent from the scaling of level differences across lags.
/// @param y - At least four finite, equally spaced levels in chronological order without gaps.
/// @param maxLag - Largest integer lag in periods, from two through the number of levels minus two.
/// @returns Slope of log population standard deviation on log lag and the dispersions of overlapping differences at lags one through maxLag. The slope can fall outside (0, 1) and alone does not establish stationarity.
/// @throws TypeError - Supply a numeric series and an integer maximum lag.
/// @throws Error - Throws for invalid lags, insufficient observations, constant differences at any included lag or numerical failure.
/// @see Di Sciorio, Molero González and Trinidad-Segovia (2026). Identifying market dynamics through the Hurst exponent. https://doi.org/10.3934/DSFE.2026004
#[wasm_bindgen(js_name = hurst, unchecked_return_type = "generated.econ.HurstFit")]
pub fn hurst(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(js_name = "maxLag", unchecked_param_type = "number")] max_lag: JsValue,
) -> Result<JsValue, JsValue> {
    let max_lag = js_uint(&max_lag, "maxLag")?;
    to_js_value(&econ::hurst(&numbers(&y, "y")?, max_lag).map_err(to_js_err)?)
}

/// Estimate mean reversion by fitting an AR(1) with an intercept.
/// @param y - At least three finite, equally spaced levels in chronological order without gaps.
/// @returns Transition count, intercept, slope phi, equilibrium level and half-life of the deviation magnitude in observation periods. Half-life is zero for phi equal to zero. Both equilibrium and half-life are null when the magnitude of phi is at least one.
/// @throws TypeError - Supply a number array or Float64Array.
/// @throws Error - Throws for insufficient observations, constant lagged levels or numerical failure.
/// @see Lee, Park and Zachariadis (2023). Non-linearities in international prices. https://doi.org/10.1111/caje.12672
#[wasm_bindgen(js_name = meanReversion, unchecked_return_type = "generated.econ.MeanReversion")]
pub fn mean_reversion(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::mean_reversion(&numbers(&y, "y")?).map_err(to_js_err)?)
}

/// Balance a transaction table by nonnegative RAS or sign-preserving GRAS.
/// @param spec - Supply sectors in supplier row order and columns in purchaser order (default sectors). For rectangular transactions give row_targets and column_targets in table units. For square transactions in common order, alternatively set accounts with output, final_demand and value_added and omit targets. Choose ras (default) for nonnegative flows or gras to preserve signs. Zeros stay zero. Relative tolerance in (0, 1) defaults to 1e-10 and positive max_iterations to 1,000 complete sweeps.
/// @returns Balanced transactions and convergence diagnostics in sector order. With fixed accounts, table contains an IoSpec with the adjusted transactions and supplied margins. Direct row and column targets leave table null. Subsequent analyses apply their own sign restrictions.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid dimensions, inconsistent totals, infeasible margins or an unsuccessful iteration.
/// @see Robinson, Cattaneo and El-Said (2001). Updating and Estimating a Social Accounting Matrix Using Cross Entropy Methods. https://doi.org/10.1080/09535310120026247
/// @see Lenzen, Wood and Gallego (2007). Some Comments on the GRAS Method. https://doi.org/10.1080/09535310701698613
/// @see Temurshoev, Miller and Bouwmeester (2013). A Note on the GRAS Method. https://doi.org/10.1080/09535314.2012.746645
#[wasm_bindgen(js_name = balance, unchecked_return_type = "generated.econ.BalanceFit")]
pub fn balance(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.BalanceSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::balance(&specification(&spec)?).map_err(to_js_err)?)
}

/// Split changes in sector output into technology and final-demand contributions.
/// @param spec - Balanced base and current tables matched by sector label. Supply metadata for both or neither, with matching region, units, valuation and account labels and increasing years. The additive method switches technology and final_demand by default. To split spending and product mix replace final_demand in factors with level and mix. For a destination split include destination and supply breakdown with matching sector-by-use demand matrices. The multiplicative method requires unsplit demand and positive output at each switch.
/// @returns Gross output levels, change and contributions in base sector order from the forward and reverse switches. Additive effects sum in table units. Multiplicative effects multiply to the current-to-base ratio. The residual reports change less this sum or product.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for incompatible accounts, invalid factor sets, inconsistent demand breakdowns, nonpositive ratio paths or failed reconciliation.
/// @see Dietzenbacher and Los (1998). Structural Decomposition Techniques: Sense and Sensitivity. https://doi.org/10.1080/09535319800000023
#[wasm_bindgen(js_name = decompose, unchecked_return_type = "generated.econ.DecompositionFit")]
pub fn decompose(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DecompositionSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::decompose(&specification(&spec)?).map_err(to_js_err)?)
}

/// Solve a finite discounted Markov decision problem by policy, value or Anderson-accelerated value iteration.
/// @param spec - Unique state and action labels, finite one-period rewards and feasible flags flattened by state then action. Order transitions by state, action and next state. Feasible rows must sum to one within 1e-12 and remain contractive after discounting. Infeasible rows must be zero. Supply discount in [0, 1), positive residual tolerance in reward units and positive max_iterations. Choose policy_iteration, value_iteration or anderson. Anderson accepts extrapolation only if the Bellman residual improves.
/// @returns Discounted values, zero-based greedy action indices by state, induced row-major transition matrix, iteration count and maximum absolute Bellman residual. Exact ties favour the first available maximizing action.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid dimensions, infeasible states, invalid transition probabilities or convergence failure.
/// @see QuantEcon. Discrete Dynamic Programming. https://quanteconpy.readthedocs.io/en/stable/markov/ddp.html
/// @see Walker and Ni (2011). Anderson Acceleration for Fixed-Point Iterations. https://doi.org/10.1137/10078356X
/// @example
/// ```ts
/// const fit = econ.bellman({
///   states: ["empty", "stocked"], actions: ["hold", "sell"],
///   rewards: [0, 0, 0, 2], feasible: [true, false, true, true],
///   transitions: [0, 1, 0, 0, 0, 1, 1, 0],
///   discount: 0.5, method: "anderson", tolerance: 1e-10, max_iterations: 100
/// });
/// console.log(fit.values, fit.policy);
/// ```
#[wasm_bindgen(js_name = bellman, unchecked_return_type = "generated.econ.BellmanFit")]
pub fn bellman(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.BellmanSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::bellman(&specification(&spec)?).map_err(to_js_err)?)
}

/// Filter and smooth a linear Gaussian state-space model with fixed parameters.
/// @param y - One or more flat chronological blocks of m measurements, finite when present. Use explicit nulls for missing entries, retaining a whole block of nulls for an unobserved date. A Float64Array requires complete observations.
/// @param spec - initial_mean at the first observation defines k states and observation_offset defines m series. Supply k state offsets, a k by k transition and m by k observation loadings. Initial and process covariances are k by k, measurement covariance is m by m. Use symmetric positive semidefinite covariances in products of coordinate units. Flatten matrices by row. Set horizon to the number of future periods, or zero for no forecasts.
/// @returns Date-major predictions, filtered states and full-sample smoothed states, with covariance blocks, observation forecasts including measurement noise and observed-data log likelihood. Only observed cells enter the update. Entirely missing dates still advance the clock.
/// @throws TypeError - Pass `y` as a numeric vector and `spec` as a plain object.
/// @throws Error - Throws for invalid dimensions, nonfinite observations or parameters, invalid model covariances, singular observed innovation covariance or failed conditioning.
/// @see Kalman (1960). A New Approach to Linear Filtering and Prediction Problems. https://doi.org/10.1115/1.3662552
/// @see Rauch, Tung and Striebel (1965). Maximum likelihood estimates of linear dynamic systems. https://doi.org/10.2514/3.3166
#[wasm_bindgen(js_name = kalman, unchecked_return_type = "generated.econ.KalmanFit")]
pub fn kalman(
    #[wasm_bindgen(unchecked_param_type = "readonly (number | null)[] | Float64Array")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.KalmanSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let y = super::input::nullable_numbers(&y, "y")?;
    to_js_value(&econ::kalman(&y, &specification(&spec)?).map_err(to_js_err)?)
}

/// Solve a sector input-output system and trace demand and cost shocks.
/// @param spec - Supply unique sectors, nonnegative transactions with suppliers in rows and purchasers in columns, and final_demand by supplier in the same monetary unit. Omitted output and value_added are derived from the margins. Use demand_shock or named_demand_shock for changes in table units. Fixed output changes replace the corresponding demand equations and exclude a demand shock for those sectors. Omitted shocks are zero. Supply cost_shock and tax_shock as additive decimal changes per unit of output. Optional household_consumption requires income and requests closed multipliers.
/// @returns Sector accounts, multipliers and quantity changes in sector order. leontief_price_change applies the transposed Leontief inverse to the combined cost and tax shock. ghosh_price_change applies the Ghosh inverse to that same vector. Both are changes from unit prices. ghosh_value_change is in monetary units. network.domar_weights divide sector sales by total value added. network.domar_concentration sums their squares and can exceed one. network.downstreamness gives the open output multiplier, zero for inactive sectors.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid labels, shapes, flows or shocks, inconsistent margins, activity in a zero-output sector, nonpositive aggregate value added, an unproductive system, excessive workspace or numerical failure.
/// @see Miller and Blair (2022). Input–Output Analysis: Foundations and Extensions. https://doi.org/10.1017/9781108676212
/// @example
/// ```ts
/// const prices = econ.leontief({
///   sectors: ["Energy", "Industry"],
///   transactions: [[0, 4], [0, 0]],
///   final_demand: [28, 16],
///   demand_shock: [0, 4],
///   cost_shock: [0.125, 0]
/// });
/// console.log(prices.leontief_price_change, prices.ghosh_price_change);
/// console.log(prices.network.domar_weights);
/// ```
#[wasm_bindgen(js_name = leontief, unchecked_return_type = "generated.econ.IoFit")]
pub fn leontief(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.IoSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::leontief(&specification(&spec)?).map_err(to_js_err)?)
}

/// Aggregate regional accounts and split intermediate and final trade by origin and destination.
/// @param spec - Supply table with supplier rows, purchaser columns and final-use columns by destination and category in one monetary unit. Optional region_map and industry_map apply once before coefficients are computed. Unmapped labels stay unchanged. Optional extraction names post-aggregation regions, mode complete, backward, forward or partial and removal share in (0, 1]. Complete extraction requires one.
/// @returns Aggregated table, global accounts including requested extraction losses, and source-major blocks with zero-based sector and use indices. Trade matrices have source rows, destination columns and zero domestic trade. Domestic sales remain in the diagonal blocks. Regions follow first producer appearance.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for inconsistent margins, unknown labels, inactive extraction regions, invalid shares, an unproductive system, excessive workspace or numerical failure.
/// @see Miller and Blair (2022). Input–Output Analysis: Foundations and Extensions. https://doi.org/10.1017/9781108676212
/// @example
/// ```ts
/// const table = {
///   sectors: [{region: "A", industry: "goods"}, {region: "B", industry: "services"}],
///   uses: [{region: "A", category: "households"}, {region: "B", category: "households"}],
///   transactions: [[20, 5], [20, 0]], demand: [[70, 5], [10, 20]],
///   output: [100, 50], value_added: [60, 45],
///   metadata: {
///     region: "A and B", year: 2020, unit: "million CAD", valuation: "basic prices",
///     source: "Two-region synthetic example", final_demand_label: "Final sales",
///     primary_input_label: "Value added"
///   }
/// };
/// const flows = econ.regional({ table });
/// const emissions = econ.footprint({
///   table,
///   satellites: [{ name: "emissions", unit: "t CO2", production: [10, 10], direct: [1, 1] }],
///   demand_shock: [[7.8, 0], [0, 0]]
/// });
/// const exportsB = econ.valueChain({ table, exporter: "B" });
/// console.log(flows.trade, emissions.accounts[0].impact, exportsB.vs_share);
/// ```
#[wasm_bindgen(js_name = regional, unchecked_return_type = "generated.econ.RegionalFit")]
pub fn regional(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RegionalSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::regional(&specification(&spec)?).map_err(to_js_err)?)
}

/// Trace physical flows through production and final consumption across regions.
/// @param spec - Supply a balanced regional table and one or more named satellites. Each satellite has its own physical unit, signed production flows by sector and direct flows by final use. Optional region_map and industry_map aggregate flows before computing intensities. Optional demand_shock adds monetary changes by supplier row and final-use column with direct flows fixed. For a later period supply current with matching labels and units. The default polar decomposition switches intensity, technology and final_demand. To split final demand, replace it with level, mix and destination in the requested factors order. This requires positive spending for each use.
/// @returns Aggregated table, region and industry labels and accounts in satellite order. Each account gives physical intensities and multipliers per monetary unit, embodied flows, territorial and consumption totals including direct use, and any demand impact and two-period contributions.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for incompatible dimensions, labels or units, invalid aggregation, production flows at inactive sectors, negative shocked demand, unsupported factor orders, excessive workspace or failed reconciliation.
/// @see Stadler (2021). Pymrio – A Python Based Multi-Regional Input-Output Analysis Toolbox. https://doi.org/10.5334/jors.251
/// @see Pymrio. account equations. https://pymrio.readthedocs.io/en/latest/math.html
/// @see Dietzenbacher and Los (1998). Structural Decomposition Techniques: Sense and Sensitivity. https://doi.org/10.1080/09535319800000023
#[wasm_bindgen(js_name = footprint, unchecked_return_type = "generated.econ.FootprintFit")]
pub fn footprint(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.FootprintSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::footprint(&specification(&spec)?).map_err(to_js_err)?)
}

/// Trace domestic and foreign content in one region's gross exports.
/// @param spec - Supply a balanced regional table with nonnegative supplier-by-purchaser transactions and destination-labelled final sales in one monetary unit. Set exporter to an exact production region label, including for a region without exports.
/// @returns Gross exports, domestic and foreign content, returning value, pure double counting and the nine Koopman–Wang–Wei terms in equation (36) order, with industry contributions in input order. Amounts use table units. Shares are decimals or null for zero exports. Combined forward and backward participation can exceed one.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for an unknown exporter, invalid accounts, an unproductive system, excessive workspace or failed export reconciliation.
/// @see Koopman, Wang and Wei (2012). Tracing Value-Added and Double Counting in Gross Exports. https://www.nber.org/papers/w18579
#[wasm_bindgen(js_name = valueChain, unchecked_return_type = "generated.econ.ValueChainFit")]
pub fn value_chain(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ValueChainSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::value_chain(&specification(&spec)?).map_err(to_js_err)?)
}

/// Solve selected unit demand or unit cost responses from sparse technical coefficients.
/// @param spec - Supply distinct sectors and positive coefficients per unit of purchaser output, each with zero-based supplier and purchaser indices. Omit zero entries. Select distinct zero-based columns or omit for all. Set transpose for the price dual and aggregate_only to omit sector values. Supply block_size from 1 through 4,294,967,295 for simultaneous solves. Optional groups label sectors for summation and default to one total.
/// @returns Responses in requested column order, each with group totals in first-appearance order. Sector values follow the input order and form an empty array for aggregate_only. Residuals are per group for dual aggregation and per column otherwise. Diagnostics include factor entries, fill and estimated workspace bytes.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid labels, duplicate coordinates, invalid indices, nonpositive entries, an unproductive system, excessive work or storage, or failed residual checks.
/// @see Berman and Plemmons (1994). Nonnegative Matrices in the Mathematical Sciences. https://doi.org/10.1137/1.9781611971262
/// @example
/// ```ts
/// const requirements = econ.sparseIo({
///   sectors: ["A", "B"],
///   coefficients: [
///     { supplier: 0, purchaser: 0, value: 0.2 },
///     { supplier: 0, purchaser: 1, value: 0.1 },
///     { supplier: 1, purchaser: 0, value: 0.2 }
///   ],
///   columns: [0], transpose: false, aggregate_only: false, block_size: 1
/// });
/// console.log(requirements.values[0], requirements.residuals);
/// ```
#[wasm_bindgen(js_name = sparseIo, unchecked_return_type = "generated.econ.SparseIoFit")]
pub fn sparse_io(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SparseIoSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::sparse_io(&specification(&spec)?).map_err(to_js_err)?)
}

/// List official input-output releases or verify supplied files against pinned digests.
/// @param spec - Filter by provider (oecd_icio, wiod, exiobase_pxp, exiobase_ixi or gloria), release string and calendar year. Supply all three for file verification. Each file needs a safe name, bytes as integers from 0 to 255, a lowercase SHA-256 digest in sha256, source and licence. Pass existing manifests as cache. Set replace to true to allow changed content or provenance for the same provider, release, year and name. Use empty files and cache arrays and replace false for a catalogue query.
/// @returns Matching releases with year ranges and URLs, the complete updated manifest and names reused without changes. This call performs no network requests or filesystem writes.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for unavailable releases or years, unsafe names, invalid metadata, digest mismatches or conflicting cache entries.
/// @see Yamano, Alsamawi, Webb, Cimper, Zürcher and Chiapin Pechansky (2023). Development of the OECD Inter Country Input-Output Database 2023. https://doi.org/10.1787/5a5d0665-en
/// @example
/// ```ts
/// const catalogue = econ.ioCatalogue({
///   provider: "oecd_icio", release: "2023", year: 2020,
///   files: [], cache: [], replace: false
/// });
/// console.log(catalogue.releases);
/// ```
#[wasm_bindgen(js_name = ioCatalogue, unchecked_return_type = "generated.econ.IoCatalogueFit")]
pub fn io_catalogue(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.IoCatalogueSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::io_catalogue(&specification(&spec)?).map_err(to_js_err)?)
}

/// Inspect signed flows and inconsistent margins before repairing an input-output table.
/// @param spec - Supply up to 128 MiB of original bytes as integers from 0 to 255, optional 64-digit hexadecimal sha256, metadata including year and monetary units and format csv, tsv, text, xls or xlsx. Select a ZIP member by exact path and a worksheet by name or zero-based index. Layout generic needs sectors in supplier and purchaser order and uses for the final columns. Only a generic workbook permits zero_non_numeric substitution. Layouts wiod2013 and oecd_icio infer labels. Set merge_subdivisions to false to retain the original OECD axes.
/// @returns Regional table in source units, digest, selections, applied layout and substitutions. The output vector uses the reported sales column, then the bottom output row, then total sales. Value added is reported or derived without clipping. sales_rounding subtracts sales from output. purchase_rounding subtracts purchases and primary inputs from the separate purchase_output row when present, otherwise from output. Missing purchase_output is null. Use readIo for validated accounts.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for malformed or excessive inputs, digest mismatch, ambiguous selection, invalid years, labels, dimensions or numeric fields, subdivision merging or numerical overflow.
/// @see United Nations (2018). Handbook on Supply, Use and Input-Output Tables with Extensions and Applications. https://unstats.un.org/unsd/nationalaccount/capdev/resources/details?resourceid=36&resourcetype=handbook
/// @example
/// ```ts
/// const inspection = econ.inspectIo({
///   bytes: Array.from(new TextEncoder().encode("-2,12")),
///   format: "csv", layout: "generic",
///   sectors: [{ region: "A", industry: "goods" }],
///   uses: [{ region: "A", category: "households" }],
///   metadata: {
///     region: "A", year: 2020, unit: "million CAD", valuation: "basic prices",
///     source: "Synthetic CSV", final_demand_label: "Final sales",
///     primary_input_label: "Value added"
///   }
/// });
/// console.log(inspection.table.transactions, inspection.purchase_rounding);
/// ```
#[wasm_bindgen(js_name = inspectIo, unchecked_return_type = "generated.econ.IoInspection")]
pub fn inspect_io(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.IoReadSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::inspect_io(&specification(&spec)?).map_err(to_js_err)?)
}

/// Read an input-output table from supplied file bytes and derive balanced sector accounts.
/// @param spec - Supply the entire file (up to 128 MiB) in bytes as an array of integers from 0 to 255, optional 64-digit hexadecimal sha256, metadata with year, source, unit and valuation, and format csv, tsv, text, xlsx or xls. Select an outer ZIP member by safe path. A workbook with multiple sheets requires a sheet selector with kind "name" or "index" and the exact name or zero-based position in value. Layout generic expects a headerless rectangle with sectors labelling supplier rows and purchaser columns and uses labelling the final columns. Set zero_non_numeric only for a generic workbook to replace nonnumeric cells. Layout wiod2013 or an oecd_icio object with release 2016, 2018, 2021 or 2023 and merge_subdivisions reads labels from the file.
/// @returns Regional table, national accounts with final uses combined, digest of the original bytes, selected member and sheet, applied layout, substitutions with one-based cell addresses and sector residuals in table units. sales_rounding subtracts intermediate and final sales from output. purchase_rounding subtracts purchases and primary inputs from output.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for empty or excessive inputs, unsafe or ambiguous selections, digest mismatch, malformed files, unsupported layouts or inconsistent labels, dimensions or margins.
/// @see Yamano, Alsamawi, Webb, Cimper, Zürcher and Chiapin Pechansky (2023). Development of the OECD Inter Country Input-Output Database 2023. https://doi.org/10.1787/5a5d0665-en
/// @example
/// ```ts
/// const file = econ.readIo({
///   bytes: Array.from(new TextEncoder().encode("0,100")),
///   format: "csv", layout: "generic",
///   sectors: [{ region: "A", industry: "goods" }],
///   uses: [{ region: "A", category: "households" }],
///   metadata: {
///     region: "A", year: 2020, unit: "million CAD", valuation: "basic prices",
///     source: "Synthetic CSV", final_demand_label: "Final sales",
///     primary_input_label: "Value added"
///   }
/// });
/// console.log(file.sha256, econ.leontief(file.national).output);
/// ```
#[wasm_bindgen(js_name = readIo, unchecked_return_type = "generated.econ.IoReadFit")]
pub fn read_io(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.IoReadSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::read_io(&specification(&spec)?).map_err(to_js_err)?)
}

/// Clear product and factor markets in a CES production network at fixed nominal GDP.
/// @param spec - Supply a balanced table with positive sector outputs and positive aggregate final expenditure. Omit shocks in the table, extraction and household_consumption. Sector and household elasticities are nonnegative and default to one. Optional intermediate_elasticity adds an inner CES nest by sector. Benchmark markups are price over cost ratios of at least one, default one. Factors default to a single input. Use categories for common factor shares summing to one or payments for sector-by-factor amounts excluding profits. Supply natural log changes in productivity and markup_shocks by sector and endowments by factor, default zero. Set adjust_negative to true to replace negative transactions and final sales with zero before balance checks. Choose newton (default) or fixed_point for prices. Log tolerance must be positive and at most 1e-4 (default 1e-10). Each loop defaults to 200 iterations.
/// @returns Relative prices and wages, sales, quantities at benchmark prices, profits, cost and spending shares, nominal and real GDP in table units, the price index, factor residuals, accepted iterations and any flow adjustments.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for incompatible accounts, invalid elasticities or factor payments, an unproductive network, excessive work, singular systems or failed market clearing.
/// @see Baqaee and Farhi (2017). Productivity and Misallocation in General Equilibrium. https://www.nber.org/papers/w24007
/// @example
/// ```ts
/// const network = {
///   table: { sectors: ["A"], transactions: [[0]], final_demand: [100] },
///   productivity: [0.09531017980432493]
/// };
/// const economy = econ.networkEquilibrium(network);
/// const effects = econ.incidence({ network, scales: [0, 0.5, 1], full: false, step: 0.001 });
/// console.log(economy.real_gdp, effects.curves);
/// ```
#[wasm_bindgen(js_name = networkEquilibrium, unchecked_return_type = "generated.econ.NetworkFit")]
pub fn network_equilibrium(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.NetworkSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::network_equilibrium(&specification(&spec)?).map_err(to_js_err)?)
}

/// Measure price incidence, aggregate output responses and the cost of benchmark markups.
/// @param spec - Supply a CES network with natural log shocks and one or more finite scales multiplying all shocks together. Zero recovers the benchmark and negative scales reverse all shocks. For the central difference check supply a positive step whose square is finite and at least Number.EPSILON. Central checks clear markets to at most 1e-13 and small steps amplify roundoff in curvature. Set full to true to include derivatives by primitive, ordered by sector productivity, factor endowment and sector markup.
/// @returns Revenue and cost Domar weights, price and wage responses, technology, supply and allocation effects, directional derivatives and solved log real GDP changes in scale order. The adjustments list records replacements of negative benchmark flows at calibration. The output gap compares efficient and observed log real GDP. The Harberger approximation uses efficient-point curvature. Full results add the gradient, analytical and central difference Hessians and price and wage Jacobians.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for invalid accounts or shock settings, excessive work or storage, singular derivatives or failed equilibrium solves.
/// @see Baqaee and Farhi (2017). The Macroeconomic Impact of Microeconomic Shocks: Beyond Hulten’s Theorem. https://www.nber.org/papers/w23145
/// @see Baqaee and Farhi (2017). Productivity and Misallocation in General Equilibrium. https://www.nber.org/papers/w24007
#[wasm_bindgen(js_name = incidence, unchecked_return_type = "generated.econ.IncidenceFit")]
pub fn incidence(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.IncidenceSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::incidence(&specification(&spec)?).map_err(to_js_err)?)
}

/// Solve a linear backward-looking equilibrium and simulate its shock paths.
/// @param spec - For n named variables and k named shocks supply the invertible n by n current matrix on the left and lagged (n by n), constant (n entries) and loadings (n by k) on the right. Flatten matrices by row. Initial levels default to steady state. Supply chronological innovations in blocks of k or [] to skip simulation. The positive response horizon includes impact and is independent of the simulation length.
/// @returns Steady state, transition and impact matrices, unit-shock deviations in period, variable, shock order and simulated levels excluding the initial state.
/// @throws TypeError - Pass `spec` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws for conflicting shapes or labels, nonfinite inputs, singular current coefficients, transition radius at least 1 minus 1e-10 or an unresolved solution.
/// @see Sargent and Stachurski. Linear State Space Models. https://python.quantecon.org/linear_models.html
#[wasm_bindgen(js_name = equilibrium, unchecked_return_type = "generated.econ.EquilibriumFit")]
pub fn equilibrium(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EconomySpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::equilibrium(&specification(&spec)?).map_err(to_js_err)?)
}

/// Tabulate a VAR variance decomposition: one row per horizon and response.
///
/// Free-function twin of Python `VarFit.to_arrow` (Rust `VarFit::to_fevd_table`).
/// @param fit - Complete result of `econ.var` with decimal variance shares in horizon, response, shock order.
/// @returns `TableEnvelope` with columns `horizon` (from one), `response` and one column per shock in `spec.names` order holding its decimal share of the response's forecast error variance.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if `fit` does not match the `VarFit` schema, the shares are not whole horizons, or a series is named `horizon` or `response`.
#[wasm_bindgen(js_name = varFevdTable, unchecked_return_type = "TableEnvelope")]
pub fn var_fevd_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.VarFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::VarFit::to_fevd_table)
}

/// Tabulate principal component loadings: one row per original series.
///
/// Free-function twin of Python `PcaFit.to_arrow` (Rust `PcaFit::to_table`).
/// @param fit - Complete result of `pca`, with one loading row per variable in the original column order.
/// @returns `TableEnvelope` with `name` and `pc1` through `pcK` loadings in decreasing variance order.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if `fit` does not match the `PcaFit` schema or a loading row does not hold one value per component.
#[wasm_bindgen(js_name = pcaTable, unchecked_return_type = "TableEnvelope")]
pub fn pca_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.PcaFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::PcaFit::to_table)
}

/// Tabulate a simulated equilibrium path: one row per period.
///
/// Free-function twin of Python `econ.equilibrium_table` (Rust `EquilibriumFit::to_table`).
/// @param fit - Complete result of `equilibrium`, with one simulation level per variable per period in chronological order.
/// @returns `TableEnvelope` with `period` (zero on impact) and one column per variable holding its simulated level in original units. Empty innovations give zero rows.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if `fit` does not match the `EquilibriumFit` schema, the simulation is not whole periods, or a variable is named `period`.
#[wasm_bindgen(js_name = equilibriumTable, unchecked_return_type = "TableEnvelope")]
pub fn equilibrium_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.EquilibriumFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::EquilibriumFit::to_table)
}

/// Tabulate a balanced flow matrix: one row per supplier.
///
/// Free-function twin of Python `econ.balance_table` (Rust `BalanceFit::to_table`).
/// @param fit - Complete result of `balance`, with a transaction row, sales target and residual for each supplier.
/// @returns `TableEnvelope` with `sector`, one column per purchaser holding the balanced flow, `row_target` for required sales and `row_residual` for achieved minus targeted sales, all in table units.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if `fit` does not match the `BalanceFit` schema, a row does not hold one flow per purchaser, or a purchaser repeats a key column.
#[wasm_bindgen(js_name = balanceTable, unchecked_return_type = "TableEnvelope")]
pub fn balance_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.BalanceFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::BalanceFit::to_table)
}

/// Tabulate autocorrelations, covariances and pair counts by lag, starting at zero.
/// @param fit - Complete result of correlogram with aligned pair counts, correlations and autocovariances starting at lag zero.
/// @returns One TableEnvelope row per lag with columns lag, pairs, acf, pacf and autocovariance. The correlations are dimensionless and covariance uses squared series units.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if the CorrelogramFit is malformed or the lag vectors have different lengths.
#[wasm_bindgen(js_name = correlogramTable, unchecked_return_type = "TableEnvelope")]
pub fn correlogram_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.CorrelogramFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::CorrelogramFit::to_table)
}

/// Tabulate predicted, filtered and smoothed means in state units by period and state.
/// @param fit - Complete result of kalman with one predicted, filtered and smoothed mean per date and state, including dates without observations.
/// @returns A TableEnvelope ordered by zero-based period then state, with filtered, smoothed and predicted columns in state units. Only smoothing uses future observations.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if the KalmanFit is malformed, the state count is zero or the mean vectors disagree with the declared dimensions.
#[wasm_bindgen(js_name = kalmanTable, unchecked_return_type = "TableEnvelope")]
pub fn kalman_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.KalmanFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::KalmanFit::to_table)
}

/// Tabulate conditional means and variances by forecast horizon, starting at one.
/// @param fit - Complete result of arima with one forecast and corresponding forecast error variance for each step ahead.
/// @returns A TableEnvelope with horizon starting at one, forecast in original series units and variance in squared original units.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if the ArimaFit is malformed or the forecast and variance vectors differ in length.
#[wasm_bindgen(js_name = arimaTable, unchecked_return_type = "TableEnvelope")]
pub fn arima_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ArimaFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::ArimaFit::to_table)
}

/// Tabulate sector output changes split into demand and technology effects.
/// @param fit - Complete result of decompose, with both periods and all main effects in base sector order.
/// @returns One TableEnvelope row per sector with base_output and current_output in table units. The change, technology, final_demand and residual columns use table units for additive effects or dimensionless ratios for multiplicative effects.
/// @throws TypeError - Pass `fit` as a plain object. Arrays and JSON strings are rejected.
/// @throws Error - Throws if the DecompositionFit is malformed or an output or effect vector has the wrong sector count.
#[wasm_bindgen(js_name = decomposeTable, unchecked_return_type = "TableEnvelope")]
pub fn decompose_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DecompositionFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::DecompositionFit::to_table)
}
