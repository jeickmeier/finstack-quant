//! WASM bindings for the Hull-White one-factor short-rate kernels.
//!
//! Mirrors `finstack-quant-py/src/bindings/models/rates/hull_white.rs`. The JS
//! facade nests these exports under `models.rates.hullWhite`.

use std::sync::Arc;

use crate::api::core::market_discount::JsDiscountCurve;
use crate::utils::input::{from_js_json, js_bool, js_f64, js_f64_seq};
use crate::utils::to_js_err;
use finstack_quant_models::rates::clock::ModelDiscountCurve;
use finstack_quant_models::rates::hull_white::{self, HullWhiteParams};
use wasm_bindgen::prelude::*;

/// Hull-White one-factor parameters: constant mean reversion and a
/// piecewise-constant volatility schedule.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const params = models.rates.hullWhite.HullWhiteParams.piecewise(0.05, [0, 2.5], [0.01, 0.012]);
/// console.log(params.getSigma(3), params.stateVariance(2), params.bondVol(0, 1, 5));
/// params.free();
/// ```
#[wasm_bindgen(js_name = HullWhiteParams)]
pub struct JsHullWhiteParams {
    pub(crate) inner: HullWhiteParams,
}

json_round_trip!(JsHullWhiteParams, HullWhiteParams);

#[wasm_bindgen(js_class = HullWhiteParams)]
impl JsHullWhiteParams {
    /// Parameters with a constant volatility.
    /// @param kappa - Non-negative mean-reversion speed per year.
    /// @param sigma - Short-rate volatility per square-root year, as a decimal; non-negative.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if either parameter is negative or non-finite.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "number")] kappa: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] sigma: JsValue,
    ) -> Result<JsHullWhiteParams, JsValue> {
        HullWhiteParams::constant(js_f64(&kappa, "kappa")?, js_f64(&sigma, "sigma")?)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Parameters with a piecewise-constant volatility schedule.
    /// @param kappa - Non-negative mean-reversion speed per year.
    /// @param times - Segment start times in years: the first must be 0 and the rest strictly increasing; the last segment extends to infinity.
    /// @param values - Short-rate volatility on each segment, as decimals; same length as `times`, non-negative.
    /// @returns The piecewise-volatility parameters.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if the schedule is empty, the lengths
    /// differ, the first time is not 0, the times are not increasing, or a
    /// value is out of range.
    pub fn piecewise(
        #[wasm_bindgen(unchecked_param_type = "number")] kappa: JsValue,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] times: JsValue,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] values: JsValue,
    ) -> Result<JsHullWhiteParams, JsValue> {
        HullWhiteParams::piecewise(
            js_f64(&kappa, "kappa")?,
            js_f64_seq(&times, "times")?,
            js_f64_seq(&values, "values")?,
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }

    /// Mean-reversion speed per year.
    #[wasm_bindgen(getter)]
    pub fn kappa(&self) -> f64 {
        self.inner.kappa()
    }

    /// Segment start times of the volatility schedule, in years.
    /// @returns A copy of the strictly increasing knots, starting at zero.
    /// @throws Never throws; reads the validated schedule.
    #[wasm_bindgen(js_name = getTimes)]
    pub fn get_times(&self) -> Box<[f64]> {
        self.inner.get_times().into()
    }

    /// Volatility on each schedule segment, in absolute rate units per square-root year.
    /// @returns A copy of the non-negative volatility values aligned with `getTimes()`.
    /// @throws Never throws; reads the validated schedule.
    #[wasm_bindgen(js_name = getValues)]
    pub fn get_values(&self) -> Box<[f64]> {
        self.inner.get_values().into()
    }

    /// Short-rate volatility in force at a time.
    /// @param t - Time in years from the valuation date.
    /// @returns The volatility of the segment containing `t`.
    ///
    /// # Errors
    ///
    /// Throws a `TypeError` if `t` is not a number, or a validation error for a negative or non-finite time.
    #[wasm_bindgen(js_name = getSigma)]
    pub fn get_sigma(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] t: JsValue,
    ) -> Result<f64, JsValue> {
        self.inner.get_sigma(js_f64(&t, "t")?).map_err(to_js_err)
    }

    /// Variance of the short-rate state variable at a time.
    /// @param t - Time in years from the valuation date; non-negative.
    /// @returns `Var[x(t)]`.
    ///
    /// # Errors
    ///
    /// @throws `TypeError` for a non-number, a validation error for a negative or non-finite model time,
    /// or a computation error when the integrated state variance is outside the representable range.
    #[wasm_bindgen(js_name = stateVariance)]
    pub fn state_variance(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] t: JsValue,
    ) -> Result<f64, JsValue> {
        self.inner
            .state_variance(js_f64(&t, "t")?)
            .map_err(to_js_err)
    }

    /// Covariance of the short-rate state variable at two times.
    /// @param leftTime - First time in years; non-negative.
    /// @param rightTime - Second time in years; non-negative.
    /// @returns `Cov[x(leftTime), x(rightTime)]`.
    ///
    /// # Errors
    ///
    /// @throws `TypeError` for a non-number, a validation error for a negative or non-finite model time,
    /// or a computation error when the requested covariance is outside the representable range.
    #[wasm_bindgen(js_name = stateCovariance)]
    pub fn state_covariance(
        &self,
        #[wasm_bindgen(js_name = "leftTime", unchecked_param_type = "number")] left_time: JsValue,
        #[wasm_bindgen(js_name = "rightTime", unchecked_param_type = "number")] right_time: JsValue,
    ) -> Result<f64, JsValue> {
        self.inner
            .state_covariance(
                js_f64(&left_time, "leftTime")?,
                js_f64(&right_time, "rightTime")?,
            )
            .map_err(to_js_err)
    }

    /// Volatility of the forward zero-coupon bond price under the volatility schedule.
    /// @param t - Valuation time in years.
    /// @param expiry - Option expiry in years; at or after `t`.
    /// @param maturity - Bond maturity in years; at or after `expiry`.
    /// @returns The integrated bond-price volatility (total standard deviation of the log bond price).
    ///
    /// # Errors
    ///
    /// @throws `TypeError` for a non-number, a validation error for negative, non-finite or unordered times,
    /// or a computation error when the requested bond volatility is outside the representable range.
    #[wasm_bindgen(js_name = bondVol)]
    pub fn bond_vol(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] t: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] expiry: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] maturity: JsValue,
    ) -> Result<f64, JsValue> {
        self.inner
            .bond_vol(
                js_f64(&t, "t")?,
                js_f64(&expiry, "expiry")?,
                js_f64(&maturity, "maturity")?,
            )
            .map_err(to_js_err)
    }
}

/// Exact simple-rate futures bias for an index fixing at settlement.
/// @param params - Gaussian model including its absolute volatility schedule.
/// @param valuationTime - Nonnegative observation time in model years.
/// @param tSettle - Index start in model years at or after observation.
/// @param tEnd - Index maturity in model years after settlement.
/// @param accrual - Positive contractual index year fraction.
/// @param futuresRate - Signed decimal quote with positive gross accumulation.
/// @returns Decimal adjustment to subtract from the futures rate.
/// @throws TypeError for incompatible arguments, validation for invalid inputs, computation for numerical range loss.
#[wasm_bindgen(js_name = hw1fConvexityAdjustment)]
pub fn hw1f_convexity_adjustment(
    params: &JsHullWhiteParams,
    #[wasm_bindgen(js_name = "valuationTime", unchecked_param_type = "number")]
    valuation_time: JsValue,
    #[wasm_bindgen(js_name = "tSettle", unchecked_param_type = "number")] t_settle: JsValue,
    #[wasm_bindgen(js_name = "tEnd", unchecked_param_type = "number")] t_end: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] accrual: JsValue,
    #[wasm_bindgen(js_name = "futuresRate", unchecked_param_type = "number")] futures_rate: JsValue,
) -> Result<f64, JsValue> {
    hull_white::hw1f_convexity_adjustment(
        &params.inner,
        js_f64(&valuation_time, "valuationTime")?,
        js_f64(&t_settle, "tSettle")?,
        js_f64(&t_end, "tEnd")?,
        js_f64(&accrual, "accrual")?,
        js_f64(&futures_rate, "futuresRate")?,
    )
    .map_err(to_js_err)
}

/// Price of a European option on a zero-coupon bond (Jamshidian 1989).
/// @param p0Expiry - Positive finite discount factor to the option expiry.
/// @param p0Maturity - Positive finite discount factor to the bond maturity.
/// @param strike - Positive finite strike price of the bond per unit of face value.
/// @param bondVol - Finite nonnegative total bond-price volatility, as returned by `HullWhiteParams.bondVol`.
/// @param isCall - `true` for a call on the bond, `false` for a put.
/// @returns The option price per unit of face value.
///
/// # Errors
///
/// Throws a `TypeError` for incompatible JavaScript arguments, a `validation`
/// error for invalid inputs or a `computation` error for out-of-range results.
#[wasm_bindgen(js_name = hw1fZcbOptionPrice)]
pub fn hw1f_zcb_option_price(
    #[wasm_bindgen(js_name = "p0Expiry", unchecked_param_type = "number")] p0_expiry: JsValue,
    #[wasm_bindgen(js_name = "p0Maturity", unchecked_param_type = "number")] p0_maturity: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] strike: JsValue,
    #[wasm_bindgen(js_name = "bondVol", unchecked_param_type = "number")] bond_vol: JsValue,
    #[wasm_bindgen(js_name = "isCall", unchecked_param_type = "boolean")] is_call: JsValue,
) -> Result<f64, JsValue> {
    hull_white::hw1f_zcb_option_price(
        js_f64(&p0_expiry, "p0Expiry")?,
        js_f64(&p0_maturity, "p0Maturity")?,
        js_f64(&strike, "strike")?,
        js_f64(&bond_vol, "bondVol")?,
        js_bool(&is_call, "isCall")?,
    )
    .map_err(to_js_err)
}

/// Match the payment-measure ATM term caplet premium with a Normal quote.
/// @param params - Gaussian model including its absolute volatility schedule.
/// @param period - Ordered fixing, start, end, payment in model years and contractual accrual. Fixing and accrual must be positive. Payment may precede end but must be at or after start.
/// @param factors - Positive projection factors to start and end, followed by the payment discount factor.
/// @param priceAbsTol - Nonnegative premium tolerance per unit notional before discount.
/// @param priceRelTol - Relative tolerance strictly between zero and one against that same premium.
/// @returns Price-equivalent annual Normal volatility in absolute decimal rate units.
/// @throws TypeError for incompatible arguments, validation for invalid inputs, computation for failed replay or numerical range loss.
#[wasm_bindgen(js_name = hw1fCapletForwardRateNormalVol)]
pub fn hw1f_caplet_forward_rate_normal_vol(
    params: &JsHullWhiteParams,
    #[wasm_bindgen(
        unchecked_param_type = "readonly [fixing: number, start: number, end: number, payment: number, accrual: number] | string"
    )]
    period: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "readonly [projectionStart: number, projectionEnd: number, discountPay: number] | string"
    )]
    factors: JsValue,
    #[wasm_bindgen(js_name = "priceAbsTol", unchecked_param_type = "number")]
    price_abs_tol: JsValue,
    #[wasm_bindgen(js_name = "priceRelTol", unchecked_param_type = "number")]
    price_rel_tol: JsValue,
) -> Result<f64, JsValue> {
    let (t_fix, t_start, t_end, t_pay, accrual) = from_js_json(&period, "period")?;
    let (pf_start, pf_end, pd_pay) = from_js_json(&factors, "factors")?;
    let period = hull_white::TermCapletPeriod {
        t_fix,
        t_start,
        t_end,
        t_pay,
        accrual,
        pf_start,
        pf_end,
        pd_pay,
    };
    hull_white::hw1f_caplet_forward_rate_normal_vol(
        &params.inner,
        &period,
        js_f64(&price_abs_tol, "priceAbsTol")?,
        js_f64(&price_rel_tol, "priceRelTol")?,
    )
    .map_err(to_js_err)
}

/// Price of a cap or floor under Hull-White one-factor, per unit notional.
///
/// @param params - Hull–White mean reversion and piecewise constant short-rate volatility schedule.
/// @param periods - Ordered `[fixing, start, end, payment, accrual]` periods. The four times use ACT/365F years from the discount curve base date. Accrual is the index day-count fraction.
/// @param strike - Cap or floor strike rate, as a decimal.
/// @param isCap - `true` for a cap, `false` for a floor.
/// @param discountCurve - `core.DiscountCurve` handle used to discount the payoffs.
/// @param forwardCurve - `core.DiscountCurve` handle projecting forward rates; pass the discount curve explicitly for single-curve pricing.
/// @returns The cap or floor price per unit notional.
///
/// # Errors
///
/// Throws an error if either required curve handle is missing or has the wrong type.
/// Throws a `validation` error if a period, strike, or curve value is invalid.
/// Throws a computation error for a nonfinite premium or lost positive intrinsic value.
/// Pure time value below the binary64 rounding threshold returns zero.
#[wasm_bindgen(js_name = hw1fCapFloorPrice)]
pub fn hw1f_cap_floor_price(
    params: &JsHullWhiteParams,
    #[wasm_bindgen(
        unchecked_param_type = "readonly (readonly [fixing: number, start: number, end: number, payment: number, accrual: number])[] | string"
    )]
    periods: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] strike: JsValue,
    #[wasm_bindgen(js_name = "isCap", unchecked_param_type = "boolean")] is_cap: JsValue,
    #[wasm_bindgen(js_name = "discountCurve")] discount_curve: &JsDiscountCurve,
    #[wasm_bindgen(js_name = "forwardCurve")] forward_curve: &JsDiscountCurve,
) -> Result<f64, JsValue> {
    let periods: Vec<(f64, f64, f64, f64, f64)> = from_js_json(&periods, "periods")?;
    let strike = js_f64(&strike, "strike")?;
    let is_cap = js_bool(&is_cap, "isCap")?;
    let discount = Arc::clone(&discount_curve.inner);
    let forward = Arc::clone(&forward_curve.inner);
    let as_of = discount.base_date();
    let projection = ModelDiscountCurve::new(forward.as_ref(), as_of).map_err(to_js_err)?;
    let payment = ModelDiscountCurve::new(discount.as_ref(), as_of).map_err(to_js_err)?;
    hull_white::hw1f_cap_floor_price(
        &params.inner,
        &|t| payment.get_df(t),
        &|t| projection.get_df(t),
        &periods,
        strike,
        is_cap,
    )
    .map_err(to_js_err)
}
