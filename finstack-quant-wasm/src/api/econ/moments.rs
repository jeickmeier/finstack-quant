//! Synchronous user models for generalized and simulated moments.

use super::input::{matrix, specification};
use crate::utils::input::{call_sync, invalid_type};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_econ as econ;
use js_sys::{Array, Float64Array, Function, Object, Reflect};
use wasm_bindgen::prelude::*;

fn batch(
    callback: &Function,
    argument: &JsValue,
    n: usize,
    q: usize,
) -> Result<Vec<Vec<f64>>, JsValue> {
    let result = call_sync(callback, "moment callback", Some(argument))?;
    let outer = result
        .dyn_ref::<Array>()
        .ok_or_else(|| invalid_type("moment callback", "expected an array of rows"))?;
    if !outer.get(0).is_object() {
        return Err(invalid_type(
            "moment callback",
            "expected an array of numeric rows",
        ));
    }
    let values = matrix(&result, "moment callback", q, Some(n))?;
    Ok(values.chunks_exact(q).map(<[f64]>::to_vec).collect())
}

/// Estimate smooth generalized moments with a synchronous model.
/// @param spec - Chronological observed rows, unique parameter and moment labels, initial coefficients strictly inside any open bounds, weighting ("identity", "supplied" with a symmetric positive definite square weight in moment order, "optimal" at a consistent pilot, "two_step", "iterated" or "cue"), optional center (false) and Bartlett bandwidth (zero). For n observations, p parameters and q moments require 1 ≤ p ≤ 32, p ≤ q ≤ 128, n > p and bandwidth below n.
/// @param model - Deterministic function of a fresh Float64Array in parameter order. Return one finite implied row per observation in observed moment order and units, up to one million cells. Rust subtracts these rows from observed. For a callback computing moment contributions directly, supply an n by q matrix of zeros as the observations and return the negated contributions.
/// @returns Coefficients, derivatives, criterion, weight updates, sandwich covariance and, for overidentified efficient estimates, Hansen J and Andrews–Lu criteria.
/// @throws TypeError - The specification is not a plain object, the callback is not synchronous or its result is not an array of numeric rows.
/// @throws Error - Throws for invalid inputs, asynchronous or malformed outputs, singular systems or failed convergence. Callback exceptions propagate unchanged.
/// @see Hansen (1982). Large Sample Properties of Generalized Method of Moments Estimators. https://larspeterhansen.org/wp-content/uploads/2016/11/Hansen-econometrica-GMM.pdf
/// @see Hansen, Heaton and Yaron (1996). Finite-Sample Properties of Some Alternative GMM Estimators. https://doi.org/10.1080/07350015.1996.10524656
#[wasm_bindgen(js_name = nonlinearGmm, unchecked_return_type = "generated.econ.MomentFit")]
pub fn nonlinear_gmm(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.MomentSpec")] spec: JsValue,
    #[wasm_bindgen(unchecked_param_type = "(parameters: Float64Array) => NumericMatrix")]
    model: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::MomentSpec = specification(&spec)?;
    let model = model
        .dyn_into::<Function>()
        .map_err(|_| invalid_type("model", "expected a synchronous function"))?;
    let mut exception = None;
    let fit = econ::nonlinear_gmm(&spec, |theta| {
        batch(
            &model,
            &Float64Array::from(theta),
            spec.observed.len(),
            spec.moments.len(),
        )
        .map_err(|e| {
            exception = Some(e);
            finstack_quant_core::Error::Validation("Moment callback failed".into())
        })
    })
    .map_err(|e| exception.unwrap_or_else(|| to_js_err(e)))?;
    to_js_value(&fit)
}

fn simulate(
    callback: &Function,
    theta: &[f64],
    draws: &[f64],
    q: usize,
) -> Result<Vec<Vec<f64>>, JsValue> {
    let argument = Object::new();
    Reflect::set(&argument, &"parameters".into(), &Float64Array::from(theta))?;
    Reflect::set(&argument, &"innovations".into(), &Float64Array::from(draws))?;
    batch(callback, &argument, draws.len(), q)
}

/// Estimate simulated moments with a common innovation path.
/// @param spec - Nested model with identity or two_step weighting, positive retained simulation_length, burn_in count and either an unsigned 32-bit seed for standard normal draws or an explicit finite innovations vector of length burn_in + simulation_length. Omit the unused source. The nested center setting is ignored because SMM always centers scores.
/// @param simulator - Synchronous deterministic function receiving one object with fresh Float64Array copies of parameters and innovations. Return one finite simulated row per innovation, including burn-in, with columns in moment order and at most one million cells.
/// @returns Coefficients, retained length ratio, weight diagnostics and centered sandwich with the 1 + n / simulation_length noise adjustment for independent paths of the same stationary process.
/// @throws TypeError - The specification is not a plain object, the callback is not synchronous or its result is not an array of numeric rows.
/// @throws Error - Throws for invalid paths, asynchronous or malformed outputs, singular systems or failed convergence. Callback exceptions propagate unchanged.
/// @see Duffie and Singleton (1993). Simulated Moments Estimation of Markov Models of Asset Prices. https://doi.org/10.2307/2951768
#[wasm_bindgen(js_name = smm, unchecked_return_type = "generated.econ.MomentFit")]
pub fn smm(
    #[wasm_bindgen(unchecked_param_type = "generated.econ.SmmSpec")] spec: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "(input: { parameters: Float64Array; innovations: Float64Array }) => NumericMatrix"
    )]
    simulator: JsValue,
) -> Result<JsValue, JsValue> {
    let spec: econ::SmmSpec = specification(&spec)?;
    let simulator = simulator
        .dyn_into::<Function>()
        .map_err(|_| invalid_type("simulator", "expected a synchronous function"))?;
    let mut exception = None;
    let fit = econ::smm(&spec, |theta, draws| {
        simulate(&simulator, theta, draws, spec.model.moments.len()).map_err(|e| {
            exception = Some(e);
            finstack_quant_core::Error::Validation("Simulator callback failed".into())
        })
    })
    .map_err(|e| exception.unwrap_or_else(|| to_js_err(e)))?;
    to_js_value(&fit)
}
