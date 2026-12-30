//! Distribution, regime and volatility estimates and risk forecast validation.

use super::input::{numbers, object, specification};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use wasm_bindgen::prelude::*;

/// Test for serial dependence of squared innovations using Engle's ARCH LM statistic.
/// @param residuals - Finite residuals at consecutive equally spaced periods, oldest first.
/// @param spec - Positive lag order and the fitted parameter count fit_df to subtract from the effective sample size (default zero).
/// @returns Auxiliary regression sample size, LM statistic and upper-tail probability under the null of no ARCH effects.
/// @throws Error - Throws for invalid lag or degrees-of-freedom settings, insufficient observations, unidentified regressions or numerical failure.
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
/// @param y - Finite nonconstant observations in one common unit, treated as independent draws from the fitted family.
/// @param spec - Distribution family "normal" or "student_t", unsigned 32-bit seed and optional number of parametric refits (default 999).
/// @returns Location and scale, optional degrees of freedom, log likelihood, AIC, BIC, and Kolmogorov–Smirnov and Anderson–Darling statistics with bootstrap probabilities.
/// @throws Error - Throws for unsupported samples, invalid settings, failed estimation or refitting, excessive work or numerical failure.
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
/// @param y - At least twelve nonconstant finite returns or innovations at consecutive periods, oldest first, such as daily decimal returns. Zero-mean GARCH also requires variation in absolute shock sizes.
/// @param spec - Variance model "garch" (default), "gjr_garch" for asymmetric variance or "egarch", shock distribution "normal" (default) or "student_t" and mean "zero" (default) or "constant".
/// @returns Fitted coefficients, standard errors (null at active constraints or unresolved curvature), one-period variance history in squared input units, standardized residuals, likelihood and next-period variance.
/// @throws Error - Throws for invalid settings, insufficient data, nonfinite observations, failed optimization or numerical failure.
#[wasm_bindgen(js_name = garch, unchecked_return_type = "generated.econ.GarchFit")]
pub fn garch(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] y: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.econ.GarchSpec")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&econ::garch(&numbers(&y, "y")?, &specification(&spec)?).map_err(to_js_err)?)
}

/// Forecast expected conditional variance and its square root at fixed fitted parameters.
/// @param fit - Stored GARCH or EGARCH result through the forecast origin, in the desired observation units.
/// @param spec - Positive horizon in observation periods and unsigned 32-bit seed. Multi-step EGARCH uses 999 simulated forward paths unless simulations specifies another count of at least two.
/// @returns One variance and unannualized volatility per future period, with the simulation path count (zero for analytical forecasts).
/// @throws Error - Throws for inconsistent fits, invalid settings, nonexistent requested moments, excessive work or numerical failure.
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
/// @param spec - Confidence strictly between 0.5 and 1 and optional Bartlett bandwidth in periods for joint calibration (default zero).
/// @returns Breach and transition counts, severity, Kupiec and Christoffersen tests and joint calibration. Unidentified tests report a reason and null probability.
/// @throws Error - Throws for nonfinite or mismatched data, inconsistent tail forecasts, invalid settings or numerical failure.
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
/// @param spec - Consecutive period ordinals, initial window size, optional expanding flag (default false), confidence in (0.5, 1), calibration bandwidth (default zero) and historical, GARCH or external forecasts. External issue periods must precede their targets.
/// @returns Dated attempts with a breached flag (true strictly below VaR, false for ties or higher outcomes, absent or null on failure), failure reasons and backtest results without bridging failed dates.
/// @throws Error - Throws for invalid calendars, look-ahead forecasts, nonfinite observations, incompatible settings, excessive work or numerical failure.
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
/// @param fit - Complete GarchFit record with the original ordering and units.
/// @returns A TableEnvelope of conditional variances in squared input units and standardized residuals by observation.
/// @throws Error - Throws for a malformed GarchFit or incompatible table dimensions.
#[wasm_bindgen(js_name = garchTable, unchecked_return_type = "TableEnvelope")]
pub fn garch_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.GarchFit")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::GarchFit::to_table)
}

/// Tabulate realized returns or P&L, tail forecasts, breaches and failures by period.
/// @param fit - Complete RiskReplay record with the original ordering and units.
/// @returns A TableEnvelope of realized returns or P&L, tail forecasts, breaches and failures by period.
/// @throws Error - Throws for a malformed RiskReplay or incompatible table dimensions.
#[wasm_bindgen(js_name = riskReplayTable, unchecked_return_type = "TableEnvelope")]
pub fn risk_replay_table(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.RiskReplay")] fit: JsValue,
) -> Result<JsValue, JsValue> {
    super::input::table(&fit, "fit", econ::RiskReplay::to_table)
}
