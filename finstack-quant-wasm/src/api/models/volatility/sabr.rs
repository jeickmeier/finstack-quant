//! SABR parameters, smile, and calibrator WASM handles.

//! JS/TS alongside evaluators for the core data-only volatility artifacts.
//!
//! Hagan SABR (2002): see docs/REFERENCES.md#hagan-2002-sabr.

use crate::utils::input::{js_bool, js_f64, js_f64_seq, js_opt_f64};
use crate::utils::wire::js_wire;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_models::volatility::sabr::{SabrCalibrator, SabrParameters, SabrSmile};
use wasm_bindgen::prelude::*;

/// SABR model parameters `(alpha, beta, nu, rho)` with optional `shift`.
///
/// Hagan SABR (2002): see docs/REFERENCES.md#hagan-2002-sabr.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const params = new models.volatility.SabrParameters(0.2, 1.0, 0.3, -0.2);
/// console.log(params.alpha, params.rho, params.impliedVol(100, 105, 1, "lognormal"));
/// params.free();
/// ```
#[wasm_bindgen(js_name = SabrParameters)]
pub struct JsSabrParameters {
    pub(crate) inner: SabrParameters,
}

json_round_trip!(JsSabrParameters, SabrParameters);

wasm_getters!(JsSabrParameters, SabrParameters |s| {
    /// SABR `alpha` (ATM volatility level).
    alpha -> f64 = s.inner.alpha();
    /// SABR `beta` (backbone exponent).
    beta -> f64 = s.inner.beta();
    /// SABR `nu` (vol-of-vol).
    nu -> f64 = s.inner.nu();
    /// SABR `rho` (spot/vol correlation).
    rho -> f64 = s.inner.rho();
    /// Displacement applied for shifted SABR, if any.
    shift -> Option<f64> = s.inner.shift();
});

#[wasm_bindgen(js_class = SabrParameters)]
impl JsSabrParameters {
    /// Create SABR parameters from alpha, beta, nu, rho, and optional shift.
    /// @param alpha - Positive SABR initial volatility scale parameter.
    /// @param beta - SABR CEV elasticity parameter from 0 through 1.
    /// @param nu - Finite nonnegative SABR volatility-of-volatility parameter; zero keeps the volatility factor constant.
    /// @param rho - Instantaneous correlation between the asset and variance shocks.
    /// @param shift - Additive SABR rate shift applied to forward and strike before modelling.
    ///
    /// # Errors
    ///
    /// Throws a JavaScript exception if `alpha` is not finite and positive,
    /// `beta` is outside `[0, 1]`, `nu` is negative or non-finite, `rho` is
    /// outside `(-1, 1)`, or a supplied `shift` is non-finite.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "number")] alpha: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] beta: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] nu: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] rho: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "number")] shift: Option<JsValue>,
    ) -> Result<JsSabrParameters, JsValue> {
        let alpha = js_f64(&alpha, "alpha")?;
        let beta = js_f64(&beta, "beta")?;
        let nu = js_f64(&nu, "nu")?;
        let rho = js_f64(&rho, "rho")?;
        let shift = js_opt_f64(shift.as_ref(), "shift")?;
        let inner = SabrParameters::new(alpha, beta, nu, rho, shift).map_err(to_js_err)?;
        Ok(Self::from_inner(inner))
    }

    /// Whether a displacement (shift) is configured.
    /// @returns `true` when a SABR displacement shift is configured.
    #[wasm_bindgen(js_name = isShifted)]
    pub fn is_shifted(&self) -> bool {
        self.inner.is_shifted()
    }

    /// Normal or Black asymptotic quote with exact CEV distance and a Hagan midpoint correction.
    /// @param forward - Forward price or rate in the same quote convention as the strike.
    /// @param strike - Option strike price in the same price units as the underlying.
    /// @param t - Time from the curve base date in years.
    /// @param convention - Annualized Normal, Black, or shifted Black quote type.
    ///
    /// @throws A validation error for invalid inputs or a quote type that conflicts with
    /// the model displacement; a computation error if the time correction or quote is
    /// not resolved as positive and finite.
    /// @returns Annualized Normal volatility in rate units or relative Black volatility, as selected.
    #[wasm_bindgen(js_name = impliedVol)]
    pub fn implied_vol(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] forward: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] strike: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] t: JsValue,
        #[wasm_bindgen(unchecked_param_type = "VolatilityConvention")] convention: JsValue,
    ) -> Result<f64, JsValue> {
        let forward = js_f64(&forward, "forward")?;
        let strike = js_f64(&strike, "strike")?;
        let t = js_f64(&t, "t")?;
        self.inner
            .implied_vol(forward, strike, t, js_wire(&convention, "convention")?)
            .map_err(to_js_err)
    }
}

impl JsSabrParameters {
    pub(crate) fn from_inner(inner: SabrParameters) -> Self {
        Self { inner }
    }
}

/// Volatility smile generator for a fixed `(forward, t)` pair.
///
/// Hagan SABR (2002): see docs/REFERENCES.md#hagan-2002-sabr.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const params = new models.volatility.SabrParameters(0.02,0.5,0.3,0.0);
/// const smile = new models.volatility.SabrSmile(params, 0.03, 2, "lognormal");
/// console.log(smile.generateSmile([0.02, 0.03, 0.04]));
/// smile.free();
/// params.free();
/// ```
#[wasm_bindgen(js_name = SabrSmile)]
pub struct JsSabrSmile {
    inner: SabrSmile,
}

wasm_getters!(JsSabrSmile, SabrSmile |s| {
    /// Forward price or rate the smile is built around.
    forward -> f64 = s.inner.forward();
    /// Time to expiry of the smile, in years.
    time_to_expiry as timeToExpiry -> f64 = s.inner.time_to_expiry();
});

#[wasm_bindgen(js_class = SabrSmile)]
impl JsSabrSmile {
    /// Create a SABR smile for a fixed forward and expiry.
    /// @param params - SABR parameter object containing alpha, beta, nu, rho, and optional shift.
    /// @param forward - Forward price or rate in the same quote convention as the strike.
    /// @param t - Time from the curve base date in years.
    /// @param convention - Annualized Normal, Black, or shifted Black quote type.
    #[wasm_bindgen(constructor)]
    pub fn new(
        params: &JsSabrParameters,
        #[wasm_bindgen(unchecked_param_type = "number")] forward: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] t: JsValue,
        #[wasm_bindgen(unchecked_param_type = "VolatilityConvention")] convention: JsValue,
    ) -> Result<JsSabrSmile, JsValue> {
        let forward = js_f64(&forward, "forward")?;
        let t = js_f64(&t, "t")?;
        Ok(Self {
            inner: SabrSmile::new(
                params.inner.clone(),
                forward,
                t,
                js_wire(&convention, "convention")?,
            )
            .map_err(to_js_err)?,
        })
    }

    /// At-the-money implied volatility.
    ///
    /// # Errors
    ///
    /// Throws a JavaScript exception if the smile's expiry or effective forward
    /// is outside the model domain, or the ATM calculation produces an invalid
    /// volatility.
    /// @returns ATM implied volatility for this smile's `(forward, t)`: Normal vol in absolute rate units or Black decimal vol, as selected.
    #[wasm_bindgen(js_name = atmVol)]
    pub fn atm_vol(&self) -> Result<f64, JsValue> {
        self.inner.atm_vol().map_err(to_js_err)
    }

    /// Implied volatility in the smile’s selected quote convention.
    /// @param strike - Option strike price in the same price units as the underlying.
    /// @returns Normal volatility in absolute rate units or relative Black volatility, as selected.
    ///
    /// @throws A validation error for coordinates outside the model domain or
    /// a computation error for an unresolved time correction or out-of-range quote.
    #[wasm_bindgen(js_name = impliedVol)]
    pub fn implied_vol(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] strike: JsValue,
    ) -> Result<f64, JsValue> {
        let strike = js_f64(&strike, "strike")?;
        self.inner.implied_vol(strike).map_err(to_js_err)
    }

    /// Implied volatilities for a strike grid.
    /// @param strikes - Option strikes at which to evaluate the SABR volatility smile.
    ///
    /// # Errors
    ///
    /// Throws a JavaScript exception if the smile's expiry or forward, or any
    /// supplied strike, is outside the model domain, or the Hagan expansion
    /// produces an invalid volatility.
    /// @returns One implied vol per strike, in the same order as `strikes` in the smile's selected annualized Normal, Black, or shifted Black units.
    #[wasm_bindgen(js_name = generateSmile)]
    pub fn generate_smile(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number[]")] strikes: JsValue,
    ) -> Result<Box<[f64]>, JsValue> {
        let strikes = js_f64_seq(&strikes, "strikes")?;
        self.inner
            .generate_smile(&strikes)
            .map(Vec::into_boxed_slice)
            .map_err(to_js_err)
    }

    /// Check forward call premiums for price, vertical spread and convexity violations.
    /// @param strikes - At least two finite increasing strikes in quote units.
    /// @param priceAbsTol - Nonnegative absolute tolerance in unit-forward premium.
    /// @returns All sampled violations and the coverage verdict.
    /// @throws If the grid or tolerance is invalid, or pricing fails.
    #[wasm_bindgen(js_name = validateNoArbitrage, unchecked_return_type = "generated.models.ArbitrageReport")]
    pub fn validate_no_arbitrage(
        &self,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] strikes: JsValue,
        #[wasm_bindgen(js_name = "priceAbsTol", unchecked_param_type = "number")]
        price_abs_tol: JsValue,
    ) -> Result<JsValue, JsValue> {
        let price_abs_tol = js_f64(&price_abs_tol, "priceAbsTol")?;
        let strikes = js_f64_seq(&strikes, "strikes")?;
        let result = self
            .inner
            .validate_no_arbitrage(&strikes, price_abs_tol)
            .map_err(to_js_err)?;
        to_js_value(&result)
    }

    /// Strike for an absolute forward delta, using the smile's ATM volatility.
    ///
    /// Uses Bachelier delta for Normal quotes and Black delta for Black quotes,
    /// applying the displacement for shifted Black. The inversion uses ATM volatility.
    ///
    /// @returns Strike in the forward's units.
    ///
    /// # Errors
    ///
    /// Throws a validation error if delta or deltaRelTol is outside (0, 1),
    /// the strike is outside the model domain or it misses the requested tolerance.
    /// @param delta - Absolute undiscounted forward delta strictly between 0 and 1.
    /// @param isCall - `true` for call delta, `false` for absolute put delta.
    /// @param deltaRelTol - Relative tolerance in (0, 1) for the smaller delta tail at the returned strike.
    #[wasm_bindgen(js_name = strikeFromAtmDelta)]
    pub fn strike_from_atm_delta(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] delta: JsValue,
        #[wasm_bindgen(js_name = "isCall", unchecked_param_type = "boolean")] is_call: JsValue,
        #[wasm_bindgen(js_name = "deltaRelTol", unchecked_param_type = "number")]
        delta_rel_tol: JsValue,
    ) -> Result<f64, JsValue> {
        let delta_rel_tol = js_f64(&delta_rel_tol, "deltaRelTol")?;
        let delta = js_f64(&delta, "delta")?;
        let is_call = js_bool(&is_call, "isCall")?;
        self.inner
            .strike_from_atm_delta(delta, is_call, delta_rel_tol)
            .map_err(to_js_err)
    }

    /// Repair sampled call premiums subject to intrinsic, vertical and convexity bounds.
    /// @param strikes - At least two finite increasing strikes in the model domain.
    /// @param priceAbsTol - Nonnegative tolerance for the actual repriced unit-forward premiums.
    /// @param maxAbsReduction - Maximum allowed decrease per strike in unit-forward premium.
    /// @param controls - Required IV bracket, tolerances and Brent iteration limit.
    /// @returns Annual vols, target prices, realized prices, reductions, exact changes and post-repair diagnostics.
    /// @throws If the grid or controls are invalid, or repair exceeds its price tolerance or move limit.
    #[wasm_bindgen(js_name = repairArbitrage,unchecked_return_type="{ strikes: number[], convention: VolatilityConvention, shift: number | null, vols: number[], changed: boolean[], targets: number[], prices: number[], reductions: number[], report: generated.models.ArbitrageReport }")]
    pub fn repair_arbitrage(
        &self,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] strikes: JsValue,
        #[wasm_bindgen(js_name = "priceAbsTol", unchecked_param_type = "number")]
        price_abs_tol: JsValue,
        #[wasm_bindgen(js_name = "maxAbsReduction", unchecked_param_type = "number")]
        max_abs_reduction: JsValue,
        #[wasm_bindgen(unchecked_param_type = "IvControls | string")] controls: JsValue,
    ) -> Result<JsValue, JsValue> {
        let strikes = js_f64_seq(&strikes, "strikes")?;
        let price_abs_tol = js_f64(&price_abs_tol, "priceAbsTol")?;
        let max_abs_reduction = js_f64(&max_abs_reduction, "maxAbsReduction")?;
        let result = self
            .inner
            .repair_arbitrage(
                &strikes,
                price_abs_tol,
                max_abs_reduction,
                &js_wire(&controls, "controls")?,
            )
            .map_err(to_js_err)?;
        to_js_value(&result)
    }
}

/// Fit a single SABR smile with explicit search intervals and local solver controls.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const fit = new models.volatility.SabrCalibrator({nu_bounds:[0.001,2],rho_bounds:[-0.99,0.99],residual_tolerance:1e-12,step_tolerance:1e-12,max_iterations:2000});
/// fit.free();
/// ```
#[wasm_bindgen(js_name = SabrCalibrator)]
pub struct JsSabrCalibrator {
    inner: SabrCalibrator,
}

#[wasm_bindgen(js_class = SabrCalibrator)]
impl JsSabrCalibrator {
    /// Validate numerical budgets and open physical search intervals.
    /// @param controls - Positive residual and transformed step thresholds, positive attempted steps per start, nonnegative nu bounds and correlation bounds within [-1,1].
    /// @throws A validation error for malformed or unresolved controls.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(
            unchecked_param_type = "{ residual_tolerance:number, step_tolerance:number, max_iterations:number, nu_bounds:[number,number], rho_bounds:[number,number] }"
        )]
        controls: JsValue,
    ) -> Result<JsSabrCalibrator, JsValue> {
        Ok(Self {
            inner: SabrCalibrator::new(js_wire(&controls, "controls")?).map_err(to_js_err)?,
        })
    }
    /// Fit a single expiry and reprice every observation in its original units.
    /// @param request - Original forward, paired strikes and annual volatilities, years to expiry, fixed beta, quote convention and signed model shift. Choose free alpha or an observed ATM pin, and supply the native absolute error cap.
    /// @returns The accepted parameters, caller-ordered errors, controls and actual work diagnostics.
    /// @throws A validation or calibration error for invalid requests or if all nine starts fail the quote checks.
    #[wasm_bindgen(unchecked_return_type = "SabrCalibrationOutcome")]
    pub fn calibrate(
        &self,
        #[wasm_bindgen(
            unchecked_param_type = "{forward:number,strikes:number[],market_vols:number[],time_to_expiry:number,beta:number,convention:VolatilityConvention,shift:number|null,mode:'free'|{pinned:{alpha_bracket:[number,number],alpha_tolerance:number,max_updates:number,quote_tolerance:number}},max_abs_quote_error:number,companion_quotes?:[number,number][]}"
        )]
        request: JsValue,
    ) -> Result<JsValue, JsValue> {
        self.inner
            .calibrate(&js_wire(&request, "request")?)
            .map_err(to_js_err)
            .and_then(|fit| to_js_value(&fit))
    }
}
