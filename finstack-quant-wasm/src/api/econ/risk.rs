//! Distribution and volatility estimates and risk forecast validation.

use super::input::{numbers, object, specification};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Test for serial dependence of squared innovations using Engle's ARCH LM statistic.
/// @param residuals - Finite residuals at consecutive equally spaced periods, oldest first.
/// @param spec - Positive lag order lags and nonnegative mean-model parameter count fit_df (default zero). After lagging, the row count must exceed both lags + 1 and fit_df.
/// @returns Auxiliary row count, R-squared, LM statistic (row count less fit_df, multiplied by R-squared) and chi-squared upper-tail probability with lags degrees of freedom under the null of no ARCH effects.
/// @throws TypeError - The specification is not a plain object or a numeric series is neither a number array nor a Float64Array.
/// @throws Error - Throws for invalid lag or degrees-of-freedom settings, insufficient observations, unidentified regressions or numerical failure.
/// @see Engle (1982). Autoregressive Conditional Heteroscedasticity with Estimates of the Variance of United Kingdom Inflation. https://doi.org/10.2307/1912773
#[wasm_bindgen(js_name = archLm, unchecked_return_type = "generated.econ.ArchLmTest")]
pub fn arch_lm(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] residuals: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.ArchLmSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &econ::arch_lm(&numbers(&residuals, "residuals")?, &specification(&spec)?)
            .map_err(to_js_err)?,
    )
}

/// Fit a marginal return distribution and bootstrap its goodness of fit with parameter refitting.
/// @param y - At least four finite nonconstant observations in one common unit, treated as independent draws from the fitted family.
/// @param spec - Distribution family "normal" or "student_t", unsigned 32-bit seed and at least two replications (default 999). The sample size times replications must not exceed 100 million for normal or 5 million for Student-t.
/// @returns Location and scale, Student-t degrees of freedom in [2.01, 200] (null for normal), log likelihood, AIC, BIC, and Kolmogorov–Smirnov and Anderson–Darling statistics with bootstrap probabilities. Student-t scale differs from standard deviation.
/// @throws TypeError - The specification is not a plain object or a numeric series is neither a number array nor a Float64Array.
/// @throws Error - Throws for unsupported samples, invalid settings, failed estimation or refitting, excessive work or numerical failure.
/// @see Anderson and Darling (1952). Asymptotic Theory of Certain “Goodness of Fit” Criteria Based on Stochastic Processes. https://doi.org/10.1214/aoms/1177729437
#[wasm_bindgen(js_name = distributionFit, unchecked_return_type = "generated.econ.DistributionFit")]
pub fn distribution_fit(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.DistributionSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &econ::distribution_fit(&numbers(&y, "y")?, &specification(&spec)?).map_err(to_js_err)?,
    )
}

/// Estimate a conditional GARCH(1,1), GJR-GARCH or asymmetric EGARCH(1,1,1) variance model.
/// @param y - From twelve to one million nonconstant finite returns or innovations at consecutive periods, oldest first, such as daily decimal returns. With zero mean, GARCH and GJR-GARCH require varying absolute shocks. Zero-mean GJR-GARCH requires both signs before the final return.
/// @param spec - Variance model "garch" (default), "gjr_garch" for asymmetric variance or "egarch", shock distribution "normal" (default) or standardized "student_t" with fitted degrees of freedom in (2, 500], and mean "zero" (default) or "constant".
/// @returns Fitted coefficients, standard errors (null at active constraints or unresolved curvature), one-period variance history in squared input units, standardized residuals, likelihood and next-period variance.
/// @throws TypeError - The specification is not a plain object or a numeric series is neither a number array nor a Float64Array.
/// @throws Error - Throws for invalid settings, insufficient data, nonfinite observations, failed optimization or numerical failure.
/// @see Bollerslev (1986). Generalized autoregressive conditional heteroskedasticity. https://doi.org/10.1016/0304-4076(86)90063-1
/// @see Glosten, Jagannathan and Runkle (1993). On the Relation between the Expected Value and the Volatility of the Nominal Excess Return on Stocks. https://doi.org/10.1111/j.1540-6261.1993.tb05128.x
/// @see Nelson (1991). Conditional Heteroskedasticity in Asset Returns: A New Approach. https://doi.org/10.2307/2938260
#[wasm_bindgen(js_name = garch, unchecked_return_type = "generated.econ.GarchFit")]
pub fn garch(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.GarchSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::garch(&numbers(&y, "y")?, &specification(&spec)?).map_err(to_js_err)?)
}

/// Forecast expected conditional variance and its square root at fixed fitted parameters.
/// @param fit - Complete result of garch through the forecast origin for GARCH, GJR-GARCH or EGARCH. Variances use squared return units.
/// @param spec - Positive horizon in observation periods, unsigned 32-bit seed including zero and `simulations` of at least two (default 999), even for analytic forecasts. Only multi-step EGARCH uses the requested paths, with at most 100 million period-path pairs. For Student-t EGARCH, multi-step forecasts require alpha + abs(gamma) at most zero.
/// @returns One variance and unannualized volatility per future period, with the simulation path count (zero for analytical forecasts).
/// @throws TypeError - The fit and forecast specification must both be plain objects.
/// @throws Error - Throws for inconsistent fits, invalid settings, nonexistent requested moments, excessive work or numerical failure.
/// @see Bollerslev (1986). Generalized autoregressive conditional heteroskedasticity. https://doi.org/10.1016/0304-4076(86)90063-1
/// @see Nelson (1991). Conditional Heteroskedasticity in Asset Returns: A New Approach. https://doi.org/10.2307/2938260
#[wasm_bindgen(js_name = volatilityForecast, unchecked_return_type = "generated.econ.VolatilityForecast")]
pub fn volatility_forecast(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.GarchFit")] fit: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.VolatilitySpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &econ::volatility_forecast(&object(&fit, "fit")?, &specification(&spec)?)
            .map_err(to_js_err)?,
    )
}

/// Test one-period lower-tail VaR coverage, breach independence and joint expected-shortfall calibration.
/// @param actual - Consecutive nonoverlapping realized decimal returns or currency P&L, oldest first, with losses negative.
/// @param valueAtRisk - Signed lower quantile forecasts frozen before each corresponding outcome, in the same units. Only outcomes strictly below the forecast count as breaches.
/// @param es - Matching signed expected shortfalls at or below each VaR, or null to omit joint calibration.
/// @param spec - Confidence strictly between 0.5 and 1 and nonnegative Bartlett bandwidth below sample size for joint calibration (default zero).
/// @returns Breach and transition counts, severity, Kupiec and Christoffersen tests and joint calibration. Unidentified tests report a reason and null probability.
/// @throws TypeError - The specification is not a plain object or a numeric series is neither a number array nor a Float64Array.
/// @throws Error - Throws for nonfinite or mismatched data, inconsistent tail forecasts, invalid settings or numerical failure.
/// @see Kupiec (1995). Techniques for Verifying the Accuracy of Risk Measurement Models. https://doi.org/10.3905/jod.1995.407942
/// @see Christoffersen (1998). Evaluating Interval Forecasts. https://doi.org/10.2307/2527341
/// @see Nolde and Ziegel (2017). Elicitability and backtesting: Perspectives for banking regulation. https://doi.org/10.1214/17-AOAS1041
#[wasm_bindgen(js_name = riskBacktest, unchecked_return_type = "generated.econ.RiskBacktest")]
pub fn risk_backtest(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] actual: JsValue,
    #[wasm_bindgen(js_name = "valueAtRisk", unchecked_param_type = "NumericArray")]
    value_at_risk: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray | null")] es: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RiskSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let actual = numbers(&actual, "actual")?;
    let var = numbers(&value_at_risk, "valueAtRisk")?;
    let es = (!es.is_null()).then(|| numbers(&es, "es")).transpose()?;
    to_js_value(
        &econ::risk_backtest(&actual, &var, es.as_deref(), &specification(&spec)?)
            .map_err(to_js_err)?,
    )
}

/// Replay rolling, expanding or externally supplied one-period risk forecasts and backtest them.
/// @param actual - Signed decimal returns or currency P&L in chronological period order with losses negative, including the initial estimation window.
/// @param spec - Consecutive period ordinals, confidence in (0.5, 1) and first target periods[window]. Set model to "historical" with window at least one, {garch: GarchSpec} with at least twelve, or {external: forecasts} with zero or more warm-up rows. Leave at least one target. Set expanding to grow the window (default false and required false for external forecasts). External submissions require unique targets, issued before period, signed var and es at or below var for all forecasts or none. Missing submissions count as failures. Bartlett bandwidth defaults to zero and must be below the target count.
/// @returns Dated attempts with a breached flag (true strictly below VaR, false for ties or higher outcomes, absent or null on failure), failure reasons and backtest results without bridging failed dates. The backtest is null if every attempt fails.
/// @throws TypeError - The specification is not a plain object or a numeric series is neither a number array nor a Float64Array.
/// @throws Error - Throws for invalid calendars, look-ahead forecasts, nonfinite observations, incompatible settings, excessive work or numerical failure.
/// @see Christoffersen (1998). Evaluating Interval Forecasts. https://doi.org/10.2307/2527341
/// @see Bollerslev (1986). Generalized autoregressive conditional heteroskedasticity. https://doi.org/10.1016/0304-4076(86)90063-1
#[wasm_bindgen(js_name = riskReplay, unchecked_return_type = "generated.econ.RiskReplay")]
pub fn risk_replay(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] actual: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RiskReplaySpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &econ::risk_replay(&numbers(&actual, "actual")?, &specification(&spec)?)
            .map_err(to_js_err)?,
    )
}

/// Tabulate conditional variances in squared input units and standardized residuals by observation.
/// @param fit - Complete result of `garch`. Keep the conditional variances and standardized residuals aligned by observation.
/// @returns A TableEnvelope in input order with zero-based row, variance in squared return units and dimensionless standardized_residual.
/// @throws TypeError - The fit must be a plain object. Arrays and JSON strings are invalid.
/// @throws Error - Throws for a malformed GarchFit or incompatible table dimensions.
#[wasm_bindgen(js_name = garchTable, unchecked_return_type = "TableEnvelope")]
pub fn garch_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.GarchFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::GarchFit::to_table)
}

/// Tabulate realized returns or P&L, tail forecasts, breaches and failures by period.
/// @param fit - Complete result of `riskReplay`. Include failed forecasts alongside successful ones so every target period retains its original position.
/// @returns A TableEnvelope in target period order. The actual, var and es columns share signed return or P&L units. A missing forecast leaves breached null and records the reason in failure.
/// @throws TypeError - The fit must be a plain object. Arrays and JSON strings are invalid.
/// @throws Error - Throws for a malformed RiskReplay or incompatible table dimensions.
#[wasm_bindgen(js_name = riskReplayTable, unchecked_return_type = "TableEnvelope")]
pub fn risk_replay_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RiskReplay")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::RiskReplay::to_table)
}
