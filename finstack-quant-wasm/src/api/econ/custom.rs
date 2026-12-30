//! Synchronous least-squares covariance estimation.
use super::input::{object, specification};
use crate::utils::input::{call_sync, invalid_type};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use js_sys::Function;
use wasm_bindgen::prelude::*;

/// Estimate ordinary or weighted least squares with a fit-local covariance function.
/// @param spec - Complete rows x in predictor name order, outcomes y, intercept flag, optional positive inverse variance weights, and optional groups by dimension then row. Supply group IDs as nonblank strings to preserve large integers.
/// @param estimator - Synchronous function called once. Its argument contains labels, dimensions, residual degrees of freedom, weights, groups, and observation-by-coefficient influence scores and error bounds. Scores already incorporate the weights and inverse normal matrix. Return names in the supplied order and a finite symmetric positive semidefinite matrix in product coefficient units.
/// @returns Coefficients, raw residuals, callback context, unmodified named covariance and standard errors in coefficient units.
/// @throws Error - Throws for invalid labels, dimensions or weights, rank deficiency, asynchronous callbacks, malformed or indefinite covariance, or arithmetic failure. Callback exceptions propagate unchanged.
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
