//! Synchronous least-squares covariance estimation.
use super::input::{object, specification};
use crate::utils::input::{call_sync, invalid_type};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use js_sys::Function;
use wasm_bindgen::prelude::*;

/// Estimate ordinary or weighted least squares with a fit-local covariance function.
/// @param spec - Supply more finite outcomes y than fitted terms. Align x rows with y in predictor name order and omit the constant. Set intercept to fit a leading constant. For an intercept alone use one empty row per outcome. Positive inverse variance weights default to one. Optional groups run by dimension then row. Supply group IDs as nonblank strings to preserve large integers.
/// @param estimator - Synchronous function called once. Its argument contains labels, dimensions, residual degrees of freedom, weights, groups, and observation-by-coefficient influence scores and error bounds. Scores already incorporate the weights and inverse normal matrix. Return names in the supplied order (intercept first if fitted) and a finite symmetric positive semidefinite rank-by-rank matrix in product coefficient units. Apply all desired corrections in the callback.
/// @returns Coefficients, raw residuals, callback context, unmodified named covariance and standard errors in coefficient units.
/// @throws TypeError - The specification or callback result is not a plain object, or the estimator is not a synchronous function.
/// @throws Error - Throws for invalid labels, dimensions or weights, rank deficiency, asynchronous callbacks, malformed or indefinite covariance, or arithmetic failure. Callback exceptions propagate unchanged.
/// @see White (1980). A Heteroskedasticity-Consistent Covariance Matrix Estimator and a Direct Test for Heteroskedasticity. https://doi.org/10.2307/1912934
#[wasm_bindgen(js_name=customCovariance,unchecked_return_type="generated.econ.CustomCovarianceFit")]
pub fn custom_covariance(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.CustomCovarianceSpec")] spec: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "(context: generated.econ.CovarianceInput) => generated.econ.CovarianceOutput"
    )]
    estimator: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::CustomCovarianceSpec = specification(&spec)?;
    let estimator = estimator
        .dyn_into::<Function>()
        .map_err(|_| invalid_type("estimator", "expected a synchronous function"))?;
    let mut exception = None;
    let fit = econ::custom_covariance(&spec, |context| {
        to_js_value(context)
            .and_then(|argument| call_sync(&estimator, "covariance estimator", Some(&argument)))
            .and_then(|result| object(&result, "CovarianceOutput"))
            .map_err(|e| {
                exception = Some(e);
                finstack_quant_core::Error::Validation("Covariance estimator failed".into())
            })
    })
    .map_err(|e| exception.unwrap_or_else(|| to_js_err(e)))?;
    to_js_value(&fit)
}
