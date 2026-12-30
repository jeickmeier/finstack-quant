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
/// @param spec - Chronological observed rows, unique parameter and moment labels, initial coefficients, optional open bounds, weighting ("identity", "supplied" with a positive definite weight, "optimal" at a consistent pilot, "two_step", "iterated" or "cue"), optional center (false) and Bartlett bandwidth (zero).
/// @param model - Deterministic function of a fresh vector of structural parameters. Return one finite implied row per observation in moment order, up to one million cells. Rust subtracts these rows from observed.
/// @returns Coefficients, derivatives, criterion, weight updates, sandwich covariance and, for overidentified efficient estimates, Hansen J and Andrews–Lu criteria.
/// @throws Error - Throws for invalid inputs, asynchronous or malformed outputs, singular systems or failed convergence. Callback exceptions propagate unchanged.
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
/// @param spec - Nested model with identity or two_step weighting, positive retained simulation_length, burn_in count and either an unsigned 32-bit seed for standard normal draws or explicit innovations including burn-in.
/// @param simulator - Synchronous function receiving fresh copies of structural parameters and the fixed path. Return one finite simulated row per innovation, including burn-in, with columns in moment order and at most one million cells.
/// @returns Coefficients, retained length ratio, weight diagnostics and centered sandwich with the 1 + n / simulation_length noise adjustment for independent paths of the same stationary process.
/// @throws Error - Throws for invalid paths, asynchronous or malformed outputs, singular systems or failed convergence. Callback exceptions propagate unchanged.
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
