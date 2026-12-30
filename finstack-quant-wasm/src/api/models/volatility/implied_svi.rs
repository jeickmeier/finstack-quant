//! ATM volatility conversion, SVI calibration/evaluation, and FX delta math.

//! JS/TS alongside evaluators for the core data-only volatility artifacts.
//!
//! Hagan SABR (2002): see docs/REFERENCES.md#hagan-2002-sabr.

use crate::api::core::surfaces::{JsFxDeltaVolSurface, JsVolCube};
use crate::utils::input::{from_js_json, js_bool, js_f64, js_f64_seq, js_uint};
use crate::utils::wire::js_wire;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_models::volatility as vol;
use finstack_quant_models::volatility::svi::SviParams;
use wasm_bindgen::prelude::*;

/// Convert an ATM volatility quote between normal, lognormal and shifted-lognormal conventions.
///
/// Prices are equated at the money (strike = forward) and the target vol is
/// solved deterministically.
///
/// # Errors
///
/// Throws a JavaScript exception if a convention cannot be decoded, an input
/// is outside its domain, or the price-matching solver fails to converge.
/// @param vol - Input volatility in the source convention: decimal Black vol for `"lognormal"` / shifted-lognormal, absolute vol in the forward's rate units for `"normal"`. Must be nonnegative.
/// @param fromConvention - `"normal"`, `"lognormal"`, or `{"shifted_lognormal": {"shift": s}}` (serde form of `VolatilityConvention`).
/// @param toConvention - Target convention in the same encoding.
/// @param forwardRate - ATM forward rate or price; must satisfy the target convention's domain.
/// @param timeToExpiry - Positive finite time to expiry in years.
/// @param priceAbsTol - Nonnegative absolute tolerance in premium units for the ATM repricing check.
/// @param priceRelTol - Relative error limit strictly between zero and one. ATM repricing must satisfy both limits.
/// @returns Volatility in the target convention (decimal Black vol, or absolute normal vol).
#[wasm_bindgen(js_name = convertAtmVolatility)]
pub fn convert_atm_volatility(
    #[wasm_bindgen(unchecked_param_type = "number")] vol: JsValue,
    #[wasm_bindgen(
        js_name = "fromConvention",
        unchecked_param_type = "VolatilityConvention"
    )]
    from_convention: JsValue,
    #[wasm_bindgen(
        js_name = "toConvention",
        unchecked_param_type = "VolatilityConvention"
    )]
    to_convention: JsValue,
    #[wasm_bindgen(js_name = "forwardRate", unchecked_param_type = "number")] forward_rate: JsValue,
    #[wasm_bindgen(js_name = "timeToExpiry", unchecked_param_type = "number")]
    time_to_expiry: JsValue,
    #[wasm_bindgen(js_name = "priceAbsTol", unchecked_param_type = "number")]
    price_abs_tol: JsValue,
    #[wasm_bindgen(js_name = "priceRelTol", unchecked_param_type = "number")]
    price_rel_tol: JsValue,
) -> Result<f64, JsValue> {
    let vol = js_f64(&vol, "vol")?;
    let forward_rate = js_f64(&forward_rate, "forwardRate")?;
    let time_to_expiry = js_f64(&time_to_expiry, "timeToExpiry")?;
    // `js_wire`, not `from_js_json`: the unit variants are bare wire strings
    // (`"normal"`), which `from_js_json` would parse as JSON text.
    let from: vol::VolatilityConvention = js_wire(&from_convention, "fromConvention")?;
    let to: vol::VolatilityConvention = js_wire(&to_convention, "toConvention")?;
    vol::convert_atm_volatility(
        vol,
        from,
        to,
        forward_rate,
        time_to_expiry,
        js_f64(&price_abs_tol, "priceAbsTol")?,
        js_f64(&price_rel_tol, "priceRelTol")?,
    )
    .map_err(to_js_err)
}

/// Calibrate Gatheral SVI parameters `{a, b, rho, m, sigma}` to a market smile.
///
/// Gatheral (2004): see docs/REFERENCES.md#gatheral-2004-svi.
///
/// # Errors
///
/// Throws a JavaScript exception if lengths differ, fewer than five quotes are
/// supplied, an input is outside its domain, the optimizer fails to converge,
/// the fit violates the SVI shape constraints, or any fitted Black volatility
/// misses its quote by more than `maxVolError`. Also throws if the finite
/// Durrleman scan is incomplete or finds a factor below -1e-10. The scan
/// covers the quoted log-moneyness range plus one log unit per wing and is
/// not a certificate for the entire smile.
/// @param strikes - Positive strikes (at least five).
/// @param vols - Black implied vols (decimal) aligned one-for-one with `strikes`.
/// @param forward - Positive forward at `expiry`.
/// @param expiry - Positive time to expiry in years.
/// @param maxVolError - Finite, nonnegative maximum absolute error per quoted strike in annual Black volatility, in decimal units (0.001 is 0.1 volatility points).
/// @returns Validated SVI parameters `{ a, b, rho, m, sigma }`.
#[wasm_bindgen(js_name = calibrateSvi, unchecked_return_type = "SviParams")]
pub fn calibrate_svi(
    #[wasm_bindgen(unchecked_param_type = "number[]")] strikes: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number[]")] vols: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] forward: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] expiry: JsValue,
    #[wasm_bindgen(js_name = "maxVolError", unchecked_param_type = "number")]
    max_vol_error: JsValue,
) -> Result<JsValue, JsValue> {
    let strikes = js_f64_seq(&strikes, "strikes")?;
    let vols = js_f64_seq(&vols, "vols")?;
    let forward = js_f64(&forward, "forward")?;
    let expiry = js_f64(&expiry, "expiry")?;
    let max_vol_error = js_f64(&max_vol_error, "maxVolError")?;
    let params = finstack_quant_models::volatility::svi::calibrate_svi(
        &strikes,
        &vols,
        forward,
        expiry,
        max_vol_error,
    )
    .map_err(to_js_err)?;
    to_js_value(&params)
}

/// Black implied volatility from SVI parameters at log-moneyness `k = ln(K / F)`.
///
/// # Errors
///
/// Throws a JavaScript exception if `params` fails validation, `t` is not
/// positive, or the total variance at `k` is negative.
/// @param params - SVI parameter object `{a, b, rho, m, sigma}` (validated on decode).
/// @param k - Log-moneyness `ln(K / F)`.
/// @param t - Positive time to expiry in years.
/// @returns Annualized Black volatility as a decimal.
#[wasm_bindgen(js_name = sviImpliedVol)]
pub fn svi_implied_vol(
    #[wasm_bindgen(unchecked_param_type = "SviParams")] params: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] k: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] t: JsValue,
) -> Result<f64, JsValue> {
    let k = js_f64(&k, "k")?;
    let t = js_f64(&t, "t")?;
    let params: finstack_quant_models::volatility::svi::SviParams =
        from_js_json(&params, "params")?;
    params.implied_vol(k, t).map_err(to_js_err)
}

/// Evaluate a core SABR cube in the requested quote convention.
///
/// # Errors
///
/// Throws a JavaScript exception for out-of-grid coordinates, invalid SABR
/// model inputs, or a shifted-lognormal or undecodable `convention`.
/// @param cube - Structurally validated data-only volatility cube.
/// @param expiry - Positive option expiry in years within the cube grid.
/// @param tenor - Positive underlying tenor in years within the cube grid.
/// @param strike - Finite strike in the same rate units as the stored forwards.
/// @param convention - Output quote convention: `"lognormal"` (decimal Black, shifted by the cube's own SABR shifts where it stores them) or `"normal"` (absolute Bachelier vol in the forward's rate units). The serde form `{"shifted_lognormal": {"shift": s}}` is rejected because the cube already carries its own shifts.
/// @returns Annualized volatility: decimal Black for `"lognormal"`, absolute rate units for `"normal"`.
#[wasm_bindgen(js_name = getCubeVol)]
pub fn get_cube_vol(
    cube: &JsVolCube,
    #[wasm_bindgen(unchecked_param_type = "number")] expiry: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] tenor: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] strike: JsValue,
    #[wasm_bindgen(unchecked_param_type = "VolatilityConvention")] convention: JsValue,
) -> Result<f64, JsValue> {
    let expiry = js_f64(&expiry, "expiry")?;
    let tenor = js_f64(&tenor, "tenor")?;
    let strike = js_f64(&strike, "strike")?;
    let convention: vol::VolatilityConvention = js_wire(&convention, "convention")?;
    vol::get_cube_vol(&cube.inner, expiry, tenor, strike, convention).map_err(to_js_err)
}

/// Evaluate a core SABR cube in the requested convention with flat coordinate
/// clamping; throws on undefined volatility.
///
/// # Errors
///
/// Throws a JavaScript exception for a non-numeric coordinate or an
/// unsupported `convention` or failed SABR expansion.
/// @param cube - Structurally validated data-only volatility cube.
/// @param expiry - Finite option expiry in years; clamped to the stored grid.
/// @param tenor - Finite underlying tenor in years; clamped to the stored grid.
/// @param strike - Finite strike in the same rate units as the stored forwards.
/// @param convention - Output quote convention: `"lognormal"` (decimal Black, shifted by the cube's own SABR shifts where it stores them) or `"normal"` (absolute Bachelier vol in the forward's rate units). The serde form `{"shifted_lognormal": {"shift": s}}` is rejected because the cube already carries its own shifts.
/// @returns Annualized volatility in the selected convention.
#[wasm_bindgen(js_name = getCubeVolClamped)]
pub fn get_cube_vol_clamped(
    cube: &JsVolCube,
    #[wasm_bindgen(unchecked_param_type = "number")] expiry: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] tenor: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] strike: JsValue,
    #[wasm_bindgen(unchecked_param_type = "VolatilityConvention")] convention: JsValue,
) -> Result<f64, JsValue> {
    let expiry = js_f64(&expiry, "expiry")?;
    let tenor = js_f64(&tenor, "tenor")?;
    let strike = js_f64(&strike, "strike")?;
    let convention: vol::VolatilityConvention = js_wire(&convention, "convention")?;
    vol::get_cube_vol_clamped(&cube.inner, expiry, tenor, strike, convention).map_err(to_js_err)
}

/// Return ATM, 25-delta put/call, and optional 10-delta put/call vols at a stored FX expiry.
///
/// # Errors
///
/// Throws a JavaScript exception when `expiry_index` is non-finite, fractional,
/// negative, exceeds the wasm32 integer range, or is outside the surface.
/// @param surface - Structurally validated data-only FX delta surface.
/// @param expiryIndex - Zero-based stored expiry index.
/// @returns Three `[atm, put25d, call25d]` annualized decimal volatilities, or five `[atm, put25d, call25d, put10d, call10d]` values when 10-delta wings are present.
/// @throws Error - Throws `invalid_type` for a non-integer `expiryIndex` or `validation` if out of range.
#[wasm_bindgen(js_name = getFxDeltaPillarVols)]
pub fn get_fx_delta_pillar_vols(
    surface: &JsFxDeltaVolSurface,
    #[wasm_bindgen(js_name = "expiryIndex", unchecked_param_type = "number")] expiry_index: JsValue,
) -> Result<Box<[f64]>, JsValue> {
    let expiry_index: usize = js_uint(&expiry_index, "expiryIndex")?;
    vol::get_fx_delta_pillar_vols(&surface.inner, expiry_index)
        .map(Vec::into_boxed_slice)
        .map_err(to_js_err)
}

/// Evaluate an FX delta-quoted surface at an expiry, strike, and forward.
///
/// # Errors
///
/// Throws a JavaScript exception for invalid coordinates or a non-positive
/// reconstructed wing volatility.
/// @param surface - Structurally validated data-only FX delta surface.
/// @param expiry - Positive option expiry in years.
/// @param strike - Positive strike in the FX quote currency.
/// @param forward - Positive FX forward in quote currency per base currency.
/// @returns Annualized Black volatility as a decimal.
#[wasm_bindgen(js_name = getFxDeltaVol)]
pub fn get_fx_delta_vol(
    surface: &JsFxDeltaVolSurface,
    #[wasm_bindgen(unchecked_param_type = "number")] expiry: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] strike: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] forward: JsValue,
) -> Result<f64, JsValue> {
    let expiry = js_f64(&expiry, "expiry")?;
    let strike = js_f64(&strike, "strike")?;
    let forward = js_f64(&forward, "forward")?;
    vol::get_fx_delta_vol(&surface.inner, expiry, strike, forward).map_err(to_js_err)
}

/// Convert premium-unadjusted forward delta magnitude to strike.
///
/// # Errors
///
/// Throws a `TypeError` for mistyped arguments or a `FinstackError` (kind `validation`)
/// when `delta_abs` is outside `(0, 1)` or `forward`, `vol`, or `expiry` is not finite and positive.
/// @param isCall - `true` for a call option, `false` for a put option.
/// @param deltaAbs - Forward delta magnitude as a decimal probability strictly in `(0, 1)`.
/// @param forward - Positive forward in the same units as the returned strike.
/// @param vol - Positive annualized Black volatility as a decimal.
/// @param expiry - Positive option expiry in years.
/// @returns Strike in the same units as `forward`.
/// @throws Error - Throws `invalid_type` for mistyped arguments or `validation` when an input is out of domain.
#[wasm_bindgen(js_name = deltaToStrike)]
pub fn delta_to_strike(
    #[wasm_bindgen(js_name = "isCall", unchecked_param_type = "boolean")] is_call: JsValue,
    #[wasm_bindgen(js_name = "deltaAbs", unchecked_param_type = "number")] delta_abs: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] forward: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] vol: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] expiry: JsValue,
) -> Result<f64, JsValue> {
    let is_call = js_bool(&is_call, "isCall")?;
    let delta_abs = js_f64(&delta_abs, "deltaAbs")?;
    let forward = js_f64(&forward, "forward")?;
    let vol = js_f64(&vol, "vol")?;
    let expiry = js_f64(&expiry, "expiry")?;
    vol::delta_to_strike(is_call, delta_abs, forward, vol, expiry).map_err(to_js_err)
}

/// Convert strike to premium-unadjusted forward delta magnitude.
///
/// # Errors
///
/// Throws a `TypeError` for mistyped arguments or a `FinstackError` (kind `validation`)
/// when any numeric input is non-finite or non-positive.
/// @param isCall - `true` for a call option, `false` for a put option.
/// @param strike - Positive strike in the same units as `forward`.
/// @param forward - Positive forward in the same units as `strike`.
/// @param vol - Positive annualized Black volatility as a decimal.
/// @param expiry - Positive option expiry in years.
/// @returns Unsigned forward delta magnitude in `(0, 1)`.
/// @throws Error - Throws `invalid_type` for mistyped arguments or `validation` when an input is non-finite or non-positive.
#[wasm_bindgen(js_name = strikeToDelta)]
pub fn strike_to_delta(
    #[wasm_bindgen(js_name = "isCall", unchecked_param_type = "boolean")] is_call: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] strike: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] forward: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] vol: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] expiry: JsValue,
) -> Result<f64, JsValue> {
    let is_call = js_bool(&is_call, "isCall")?;
    let strike = js_f64(&strike, "strike")?;
    let forward = js_f64(&forward, "forward")?;
    let vol = js_f64(&vol, "vol")?;
    let expiry = js_f64(&expiry, "expiry")?;
    vol::strike_to_delta(is_call, strike, forward, vol, expiry).map_err(to_js_err)
}

/// SVI total implied variance `w(k)` at a log-moneyness.
///
/// Twin of the Rust and Python `SviParams.total_variance`.
/// @param params - `SviParams` object or JSON (`a`, `b`, `rho`, `m`, `sigma`).
/// @param k - Log-moneyness `ln(K / F)`.
/// @returns Total variance `sigma^2 * T` at `k`.
///
/// # Errors
///
/// Throws a `validation` error if `params` is malformed or fails validation.
#[wasm_bindgen(js_name = sviTotalVariance)]
pub fn svi_total_variance(
    #[wasm_bindgen(unchecked_param_type = "SviParams")] params: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] k: JsValue,
) -> Result<f64, JsValue> {
    let params: SviParams = from_js_json(&params, "params")?;
    Ok(params.total_variance(js_f64(&k, "k")?))
}

/// Sample Durrleman's function `g(k)` on an SVI slice.
/// A negative value at positive variance indicates negative implied density.
///
/// Twin of the Rust and Python `SviParams.durrleman_g`.
/// @param params - `SviParams` object or JSON (`a`, `b`, `rho`, `m`, `sigma`).
/// @param k - Log-moneyness `ln(K / F)`.
/// @returns `g(k)`; `-Infinity` where the total variance is not positive.
///
/// # Errors
///
/// Throws a `validation` error if `params` is malformed or fails validation.
#[wasm_bindgen(js_name = sviDurrlemanG)]
pub fn svi_durrleman_g(
    #[wasm_bindgen(unchecked_param_type = "SviParams")] params: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] k: JsValue,
) -> Result<f64, JsValue> {
    let params: SviParams = from_js_json(&params, "params")?;
    Ok(params.durrleman_g(js_f64(&k, "k")?))
}

/// Evaluate an SVI slice by strike: log-moneyness, implied volatility and Durrleman's `g`.
///
/// Twin of the Rust and Python `SviParams.smile_table`.
/// @param params - `SviParams` object or JSON (`a`, `b`, `rho`, `m`, `sigma`).
/// @param strikes - Positive strikes in the forward's price units, in row order.
/// @param forward - Positive forward at the slice's expiry; `k = ln(K / F)`.
/// @param t - Positive time to expiry in years.
/// @returns `TableEnvelope` with columns `strike`, `log_moneyness`, `vol` (annualized Black volatility as a decimal) and `durrleman_g`.
/// @throws A `validation` error if `params` is malformed, a strike or the forward is not positive, `t` is not positive, or a total variance is negative.
#[wasm_bindgen(js_name = sviSmileTable, unchecked_return_type = "TableEnvelope")]
pub fn svi_smile_table(
    #[wasm_bindgen(unchecked_param_type = "SviParams")] params: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number[]")] strikes: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] forward: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] t: JsValue,
) -> Result<JsValue, JsValue> {
    let params: SviParams = from_js_json(&params, "params")?;
    let table = params
        .smile_table(
            &js_f64_seq(&strikes, "strikes")?,
            js_f64(&forward, "forward")?,
            js_f64(&t, "t")?,
        )
        .map_err(to_js_err)?;
    crate::utils::to_js_table_numeric(&table)
}

/// Construct a checked raw SVI slice for one expiry.
/// @param a - Total variance intercept, subject to a nonnegative global minimum.
/// @param b - Nonnegative variance slope with left wing at most two and right wing strictly below two.
/// @param rho - Dimensionless skew parameter strictly between minus and plus one.
/// @param m - Horizontal translation in log-forward moneyness.
/// @param sigma - Strictly positive smoothing width in log-forward moneyness.
/// @returns Validated raw SVI parameters. Density requires a separate check.
/// @throws A type error for nonnumeric inputs or a validation error for nonfinite inputs or inadmissible slice geometry.
#[wasm_bindgen(js_name = sviParamsNew, unchecked_return_type = "SviParams")]
pub fn svi_params_new(
    #[wasm_bindgen(unchecked_param_type = "number")] a: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] b: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] rho: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] m: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] sigma: JsValue,
) -> Result<JsValue, JsValue> {
    let params = SviParams::new(
        js_f64(&a, "a")?,
        js_f64(&b, "b")?,
        js_f64(&rho, "rho")?,
        js_f64(&m, "m")?,
        js_f64(&sigma, "sigma")?,
    )
    .map_err(to_js_err)?;
    to_js_value(&params)
}
