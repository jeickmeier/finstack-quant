//! Closed-form analytic option primitives (Black-Scholes, Black-76, implied vol).
//!
//! Thin wasm-bindgen wrappers around the Rust closed-form formulas in
//! `finstack_quant_models::closed_form`.
//!
//! All rates (`rate`, `divYield`) are continuously compounded decimals; `vol`
//! is annualized lognormal vol (decimal); `normalVol` is an absolute
//! Bachelier vol in the forward's units; `expiry` is time to expiry in years.
//! Black-Scholes vega and both rhos are per percentage point (0.01 absolute
//! change in volatility or rate). Theta is per day under the `thetaDaysPerYear` day-count (ACT/365 by
//! default). `bsGreeks` and the barrier, lookback and quanto prices
//! take the shared `OptionMarketParams` object (`market`: `spot`, `strike`,
//! `rate`, `dividend_yield`, `volatility`, `time_to_expiry`, `option_type`);
//! `asianOptionPrice` takes explicitly dated forwards, observations and payment terms.
//! `hestonPrice` takes an option contract and the Heston variance dynamics.
//!
//! Named-model sources: `docs/REFERENCES.md#black-scholes-1973`,
//! `docs/REFERENCES.md#merton-1973`, `docs/REFERENCES.md#garman-kohlhagen-1983`,
//! `docs/REFERENCES.md#black-1976`.

use crate::utils::input::{from_js_json, js_bool, js_f64, js_opt_f64, js_opt_string, js_string};
use crate::utils::to_js_err;
use crate::utils::wire::js_date;
use finstack_quant_models::closed_form::{
    AsianPriceParams, DEFAULT_LOOKBACK_STRIKE_TYPE, DEFAULT_THETA_DAYS_PER_YEAR, DeltaHedgeLedger,
    OptionCalculation, asian_option_price as asian_option_price_core,
    bachelier_greeks as bachelier_greeks_core, bachelier_price as bachelier_price_core,
    barrier_option_price as barrier_option_price_core,
    black_shifted_greeks as black_shifted_greeks_core,
    black_shifted_price as black_shifted_price_core, black76_greeks as black76_greeks_core,
    black76_price as black76_price_core, bs_greeks as bs_greeks_core, bs_price as bs_price_core,
    delta_hedge as delta_hedge_core, heston_price as heston_price_core,
    implied_vol as implied_vol_core, lookback_option_price as lookback_option_price_core,
    option_calculation as option_calculation_core, quanto_option_price as quanto_option_price_core,
    vanilla_expiry_payoff as vanilla_expiry_payoff_core,
    vanilla_expiry_payoff_curve as vanilla_expiry_payoff_curve_core,
};
use finstack_quant_models::types::{OptionContractParams, OptionMarketParams, OptionType};
use finstack_quant_models::volatility::heston::HestonParams;
use wasm_bindgen::prelude::*;

/// Price a closed-form option or invert its price, with Greeks at the
/// resulting volatility.
///
/// One call replaces choosing and sequencing `bsPrice`, `black76Price`,
/// `bachelierPrice`, their implied-volatility inverses and their Greeks.
///
/// # Errors
///
/// Throws a `validation` error for a malformed request, an unknown field or
/// kind, an input outside the model's domain, or a price whose implied
/// volatility cannot be solved; `invalid_type` for a non-finite number.
/// @param request - `OptionCalculation` object or JSON. Use `black_scholes` with a spot and continuous carry rates, or `black76`, `shifted_black` (also supply `shift`) or `bachelier` with a forward. Specify strike, expiry in years and `is_call`. Solve with `{kind: "price", vol}` or `{kind: "implied_vol", price, controls}`. Spot premiums are discounted. Forward premiums are undiscounted.
/// @returns The price, the volatility both are at (the supplied vol, or the solved implied vol) and the model's Greeks tagged by `kind` (`"black_scholes"` or `"forward"`).
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const result = models.optionCalculation({
///   model: { kind: "black76", forward: 100, strike: 100, expiry: 1, is_call: true },
///   solve: { kind: "price", vol: 0.2 },
/// });
/// console.log(result.price, result.greeks?.kind); // ..., "forward"
/// ```
#[wasm_bindgen(js_name = optionCalculation, unchecked_return_type = "OptionCalculationResult")]
pub fn option_calculation(
    #[wasm_bindgen(unchecked_param_type = "OptionCalculation | string")] request: JsValue,
) -> Result<JsValue, JsValue> {
    let request: OptionCalculation = from_js_json(&request, "request")?;
    let result = option_calculation_core(&request).map_err(to_js_err)?;
    crate::utils::to_js_value(&result)
}

/// Validate an option's market inputs and return the canonical object.
/// @param market - Positive spot and strike in matching units; continuous annual decimal rate and carry; nonnegative annualized decimal volatility and expiry in years; and call or put payoff direction.
/// @returns Validated option market object. Individual pricers may require strictly positive volatility or expiry.
/// @throws `TypeError` if market has the wrong host type, or `FinstackError` for invalid or non-finite parameters.
#[wasm_bindgen(js_name = optionMarketParams, unchecked_return_type = "generated.models.OptionMarketParams")]
pub fn option_market_params(
    #[wasm_bindgen(unchecked_param_type = "generated.models.OptionMarketParams")] market: JsValue,
) -> Result<JsValue, JsValue> {
    let market: OptionMarketParams = from_js_json(&market, "market")?;
    market.validate_allow_zero_vol().map_err(to_js_err)?;
    crate::utils::to_js_value(&market)
}

/// Validate model-independent option inputs.
/// @param contract - Positive matching spot and strike, finite annual continuous decimal discount and carry rates, nonnegative expiry in years and payoff direction.
/// @returns Validated model-independent contract.
/// @throws FinstackError if its shape or values fail validation.
#[wasm_bindgen(js_name = optionContractParams, unchecked_return_type = "generated.models.OptionContractParams")]
pub fn option_contract_params(
    #[wasm_bindgen(unchecked_param_type = "generated.models.OptionContractParams")]
    contract: JsValue,
) -> Result<JsValue, JsValue> {
    let contract: finstack_quant_models::types::OptionContractParams =
        from_js_json(&contract, "contract")?;
    contract.validate().map_err(to_js_err)?;
    crate::utils::to_js_value(&contract)
}

/// Read the model-independent portion of constant-volatility option inputs.
/// @param market - Spot, strike, continuous decimal rate and carry, annualized decimal volatility, expiry in years and direction.
/// @returns The same contract inputs without its volatility assumption.
/// @throws FinstackError when the inputs cannot be read as an option market.
#[wasm_bindgen(js_name = optionMarketParamsContract, unchecked_return_type = "generated.models.OptionContractParams")]
pub fn option_market_params_contract(
    #[wasm_bindgen(unchecked_param_type = "generated.models.OptionMarketParams")] market: JsValue,
) -> Result<JsValue, JsValue> {
    let market: OptionMarketParams = from_js_json(&market, "market")?;
    crate::utils::to_js_value(&market.contract())
}

/// Combine a model-independent contract with annualized constant volatility.
/// @param contract - Positive matching spot and strike, continuous decimal carrying rates, expiry in years and payoff direction.
/// @param volatility - Nonnegative finite annualized volatility as a decimal.
/// @returns Validated option inputs for a constant-volatility model.
/// @throws FinstackError when the contract or volatility fail validation.
#[wasm_bindgen(js_name = optionContractParamsWithVolatility, unchecked_return_type = "generated.models.OptionMarketParams")]
pub fn option_contract_params_with_volatility(
    #[wasm_bindgen(unchecked_param_type = "generated.models.OptionContractParams")]
    contract: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] volatility: JsValue,
) -> Result<JsValue, JsValue> {
    let contract: finstack_quant_models::types::OptionContractParams =
        from_js_json(&contract, "contract")?;
    let volatility = js_f64(&volatility, "volatility")?;
    crate::utils::to_js_value(&contract.with_volatility(volatility).map_err(to_js_err)?)
}

/// Per-unit Black-Scholes or Garman-Kohlhagen price of a European option.
/// @param market - Canonical option inputs as an object or JSON text. Spot and strike share units; rate and dividend yield are continuously compounded decimal rates (foreign rate for FX); volatility is annualized decimal; time to expiry is in years; option type is call or put.
/// @returns Price per unit. At zero expiry this is the intrinsic value; at zero volatility it is the discounted deterministic payoff.
/// @throws `TypeError` if the market input is mistyped, or `FinstackError` when the contract is malformed, inputs fail validation or the discounted legs or price are non-finite.
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const price = models.bsPrice({
///   spot: 100, strike: 100, rate: 0.05, dividend_yield: 0,
///   volatility: 0.2, time_to_expiry: 1, option_type: "call",
/// });
/// ```
#[wasm_bindgen(js_name = bsPrice)]
pub fn bs_price(
    #[wasm_bindgen(unchecked_param_type = "generated.models.OptionMarketParams | string")]
    market: JsValue,
) -> Result<f64, JsValue> {
    bs_price_core(&from_js_json(&market, "market")?).map_err(to_js_err)
}

fn option_axis(value: Option<&JsValue>, field: &str) -> Result<Option<Vec<f64>>, JsValue> {
    let Some(value) = value.filter(|value| !value.is_null() && !value.is_undefined()) else {
        return Ok(None);
    };
    if value.as_f64().is_some() {
        return js_f64(value, field).map(|x| Some(vec![x]));
    }
    crate::utils::input::js_f64_seq(value, field).map(Some)
}

/// Price BSM options at paired spot and strike coordinates.
/// @param market - Reference BSM market fields in the same units as bsPrice.
/// @param spots - Positive spot quotes. Scalar and singleton inputs broadcast. Omit to use market.spot.
/// @param strikes - Positive strikes in spot quote units. Omit to use market.strike.
/// @returns Float64Array of prices in quote units and input order.
/// @throws TypeError for invalid input types or FinstackError for invalid or incompatible axes.
#[wasm_bindgen(js_name = bsPriceMany)]
pub fn bs_price_many(
    #[wasm_bindgen(unchecked_param_type = "generated.models.OptionMarketParams | string")]
    market: JsValue,
    #[wasm_bindgen(
        unchecked_optional_param_type = "number | readonly number[] | Float64Array | null"
    )]
    spots: Option<JsValue>,
    #[wasm_bindgen(
        unchecked_optional_param_type = "number | readonly number[] | Float64Array | null"
    )]
    strikes: Option<JsValue>,
) -> Result<js_sys::Float64Array, JsValue> {
    let market = from_js_json(&market, "market")?;
    let spots = option_axis(spots.as_ref(), "spots")?;
    let strikes = option_axis(strikes.as_ref(), "strikes")?;
    let values = finstack_quant_models::closed_form::bs_price_many(
        &market,
        spots.as_deref(),
        strikes.as_deref(),
    )
    .map_err(to_js_err)?;
    Ok(js_sys::Float64Array::from(values.as_slice()))
}

/// Evaluate BSM Greeks for paired spot and strike coordinates.
/// @param market - Reference BSM market fields in the same units as bsGreeks.
/// @param spots - Positive spot quotes. Scalar and singleton inputs broadcast. Omit to use market.spot.
/// @param strikes - Positive strikes in spot quote units. Omit to use market.strike.
/// @param thetaDaysPerYear - Positive divisor for annual theta. Omitted uses 365 calendar days.
/// @returns One BsGreeks row per pair, in input order. Vega and both rhos are per percentage point
/// (0.01 absolute change). Theta is per day. A zero volatility or expiry returns a null row.
/// @throws TypeError for invalid input types or FinstackError for invalid or incompatible axes.
#[wasm_bindgen(js_name = bsGreeksMany, unchecked_return_type = "(BsGreeks | null)[]")]
pub fn bs_greeks_many(
    #[wasm_bindgen(unchecked_param_type = "generated.models.OptionMarketParams | string")]
    market: JsValue,
    #[wasm_bindgen(
        unchecked_optional_param_type = "number | readonly number[] | Float64Array | null"
    )]
    spots: Option<JsValue>,
    #[wasm_bindgen(
        unchecked_optional_param_type = "number | readonly number[] | Float64Array | null"
    )]
    strikes: Option<JsValue>,
    #[wasm_bindgen(js_name = "thetaDaysPerYear", unchecked_optional_param_type = "number")]
    theta_days_per_year: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let market = from_js_json(&market, "market")?;
    let spots = option_axis(spots.as_ref(), "spots")?;
    let strikes = option_axis(strikes.as_ref(), "strikes")?;
    let theta = js_opt_f64(theta_days_per_year.as_ref(), "thetaDaysPerYear")?
        .unwrap_or(DEFAULT_THETA_DAYS_PER_YEAR);
    let rows = finstack_quant_models::closed_form::bs_greeks_many(
        &market,
        spots.as_deref(),
        strikes.as_deref(),
        theta,
    )
    .map_err(to_js_err)?;
    crate::utils::to_js_value(&rows)
}

/// Run a delta hedge of an option through dated closing levels.
///
/// The position trades at its Black-Scholes value on `asOf` and holds
/// `-quantity * delta` units of the underlying, both financed in one cash
/// account at the option's rate. At each close the option is revalued with the
/// elapsed days off its life and the shares are rebalanced. Volatility, rate
/// and dividend yield stay at their opening values and trading is free.
/// @param market - `OptionMarketParams` object or JSON text for one option unit on `asOf`, with positive volatility and a positive life in years counted ACT/365F.
/// @param quantity - Option units held, nonzero: positive for a long position, negative for a short one.
/// @param asOf - ISO `YYYY-MM-DD` opening trade date, on which the underlying is at `market.spot`.
/// @param closes - `[isoDate, level]` pairs (or their JSON text) after `asOf` in strictly increasing date order, none past the option's expiry, with positive levels in the units of `market.spot`.
/// @returns Ledger with `quantity` and one row for the opening trade and each close. `option_value` and `delta` are per long option unit; `shares`, `cash`, `interest`, `dividends`, `pnl`, `gamma_theta_pnl` and `cumulative_pnl` are for the position. On the expiry date the option is worth its payoff and the hedge is closed.
/// @throws A validation error for an invalid market, a zero quantity, no closes, dates out of order or past expiry, or a nonpositive level.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const ledger = models.deltaHedge(
///   { spot: 100, strike: 100, rate: 0.05, dividend_yield: 0.02, volatility: 0.2, time_to_expiry: 1, option_type: "call" },
///   -1,
///   "2025-01-15",
///   [["2025-01-22", 103]],
/// );
/// console.log(ledger.rows[1].pnl.toFixed(4)); // "-0.0083"
/// ```
#[wasm_bindgen(js_name = deltaHedge, unchecked_return_type = "generated.models.DeltaHedgeLedger")]
pub fn delta_hedge(
    #[wasm_bindgen(unchecked_param_type = "generated.models.OptionMarketParams | string")]
    market: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] quantity: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly (readonly [string, number])[] | string")]
    closes: JsValue,
) -> Result<JsValue, JsValue> {
    let market: OptionMarketParams = from_js_json(&market, "market")?;
    let quantity = js_f64(&quantity, "quantity")?;
    let as_of = js_date(&as_of, "asOf")?;
    let closes = from_js_json::<Vec<(String, f64)>>(&closes, "closes")?
        .into_iter()
        .map(|(date, level)| Ok((crate::utils::parse_iso_date(&date)?, level)))
        .collect::<Result<Vec<_>, JsValue>>()?;
    crate::utils::to_js_value(
        &delta_hedge_core(&market, quantity, as_of, &closes).map_err(to_js_err)?,
    )
}

/// One row per date of a delta-hedge ledger (mirrors Rust `DeltaHedgeLedger::to_table`).
///
/// Python reaches the same table through `DeltaHedgeLedger.to_pandas`.
/// @param ledger - `DeltaHedgeLedger` object or JSON text, as `deltaHedge` returns it.
/// @returns `TableEnvelope` in date order with columns `date` (ISO string), `spot`, `option_value`, `delta`, `shares`, `cash`, `interest`, `dividends`, `pnl`, `gamma_theta_pnl` and `cumulative_pnl`.
/// @throws A validation error if `ledger` does not match the `DeltaHedgeLedger` schema.
#[wasm_bindgen(js_name = deltaHedgeTable, unchecked_return_type = "TableEnvelope")]
pub fn delta_hedge_table(
    #[wasm_bindgen(unchecked_param_type = "generated.models.DeltaHedgeLedger | string")]
    ledger: JsValue,
) -> Result<JsValue, JsValue> {
    let ledger: DeltaHedgeLedger = from_js_json(&ledger, "ledger")?;
    crate::utils::to_js_table_numeric(&ledger.to_table().map_err(to_js_err)?)
}

/// Vanilla option payoff at expiry: `max(±(spot - strike), 0)`.
///
/// @param spot - Underlying level at expiry, in the same price units as `strike`.
///   Must be finite and non-negative; zero spot is allowed.
/// @param strike - Exercise price; must be finite and strictly positive.
/// @param isCall - `true` for a call (`max(spot - strike, 0)`), `false` for a
/// put (`max(strike - spot, 0)`).
/// @returns Undiscounted expiry payoff in the same units as `spot` and `strike`.
///
/// @example
/// ```javascript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const payoff = models.vanillaExpiryPayoff(110, 100, true);
/// // payoff === 10
/// ```
///
/// @throws If `spot` is non-finite or negative, or `strike` is non-finite or
/// not strictly positive.
#[wasm_bindgen(js_name = vanillaExpiryPayoff)]
pub fn vanilla_expiry_payoff(
    #[wasm_bindgen(unchecked_param_type = "number")] spot: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] strike: JsValue,
    #[wasm_bindgen(js_name = "isCall", unchecked_param_type = "boolean")] is_call: JsValue,
) -> Result<f64, JsValue> {
    let spot = js_f64(&spot, "spot")?;
    let strike = js_f64(&strike, "strike")?;
    let is_call = js_bool(&is_call, "isCall")?;
    vanilla_expiry_payoff_core(spot, strike, OptionType::from(is_call)).map_err(to_js_err)
}

/// Vanilla option expiry payoff across the canonical 21-point spot grid `0.6K..1.4K`.
///
/// @param strike - Exercise price; must be finite and strictly positive.
/// @param isCall - `true` for a call (`max(spot - strike, 0)`), `false` for a
/// put (`max(strike - spot, 0)`).
/// @returns Twenty-one `[spot, payoff]` pairs spanning `0.6 * strike` to
/// `1.4 * strike` in steps of `0.04 * strike`.
/// @throws `FinstackError` (kind `validation`) if `strike` is non-finite or
/// not strictly positive, or `TypeError` (kind `invalid_type`) if an input has
/// the wrong type.
///
/// @example
/// ```javascript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const curve = models.vanillaExpiryPayoffCurve(100, true);
/// // curve.length === 21, curve[20] === [140, 40]
/// ```
#[wasm_bindgen(js_name = vanillaExpiryPayoffCurve, unchecked_return_type = "[number, number][]")]
pub fn vanilla_expiry_payoff_curve(
    #[wasm_bindgen(unchecked_param_type = "number")] strike: JsValue,
    #[wasm_bindgen(js_name = "isCall", unchecked_param_type = "boolean")] is_call: JsValue,
) -> Result<JsValue, JsValue> {
    let strike = js_f64(&strike, "strike")?;
    let is_call = js_bool(&is_call, "isCall")?;
    let curve =
        vanilla_expiry_payoff_curve_core(strike, OptionType::from(is_call)).map_err(to_js_err)?;
    crate::utils::to_js_value(&curve)
}

/// Black-Scholes / Garman-Kohlhagen Greeks as a `{delta, gamma, vega, theta, rho_r, rho_q}` object.
///
/// Black-Scholes (1973): see docs/REFERENCES.md#black-scholes-1973.
/// Merton (1973): see docs/REFERENCES.md#merton-1973.
/// Garman-Kohlhagen (1983): see docs/REFERENCES.md#garman-kohlhagen-1983.
///
/// @param market - `OptionMarketParams` object or JSON text, every key required: `spot` and `strike` in the same price units, `rate` (continuously compounded risk-free rate, decimal), `dividend_yield` (continuous dividend yield or foreign rate, decimal), `volatility` (annualized, decimal), `time_to_expiry` (years) and `option_type` (`"call"` or `"put"`). `volatility` and `time_to_expiry` must be nonnegative.
/// @param thetaDaysPerYear - Day-count denominator for theta. Default `365`.
/// Pass `252` for trading-day theta.
/// @returns Object `{ delta, gamma, vega, theta, rho_r, rho_q }` (snake_case keys
/// matching the Rust/Python canonical `BsGreeks` fields), or null at zero volatility or expiry. `vega` and
/// both rho values are **per percentage point** (0.01 absolute change in
/// volatility or rate). `theta` is **per day** under
/// `thetaDaysPerYear`.
/// @throws `FinstackError` (kind `validation`) if `market` does not match `OptionMarketParams`, any input is non-finite, `spot` or `strike` is not positive, `volatility` or `time_to_expiry` is negative, `thetaDaysPerYear` is not positive, or a computed Greek is non-finite.
///
/// @example
/// ```javascript
/// const g = models.bsGreeks({
///   spot: 100, strike: 100, rate: 0.05, dividend_yield: 0.0,
///   volatility: 0.20, time_to_expiry: 1.0, option_type: "call",
/// });
/// // g.delta ≈ 0.64, g.gamma ≈ 0.019, g.vega ≈ 0.38 (per 1% vol)
/// ```
#[wasm_bindgen(js_name = bsGreeks, unchecked_return_type = "BsGreeks | null")]
pub fn bs_greeks(
    #[wasm_bindgen(unchecked_param_type = "generated.models.OptionMarketParams | string")]
    market: JsValue,
    #[wasm_bindgen(js_name = "thetaDaysPerYear", unchecked_optional_param_type = "number")]
    theta_days_per_year: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let market: OptionMarketParams = from_js_json(&market, "market")?;
    let theta_days_per_year = js_opt_f64(theta_days_per_year.as_ref(), "thetaDaysPerYear")?;
    // theta_days_per_year validation (finite, > 0) lives in canonical `bs_greeks`.
    let theta_days_per_year = theta_days_per_year.unwrap_or(DEFAULT_THETA_DAYS_PER_YEAR);
    let g = bs_greeks_core(&market, theta_days_per_year).map_err(to_js_err)?;
    // Serialize the canonical `BsGreeks` struct so the keys are exactly the
    // Rust / Python field names (`rho_r`, `rho_q`, ...).
    crate::utils::to_js_value(&g)
}

/// Solve for annualized volatility and verify that the model reprices the premium.
///
/// @param model - Option terms as an `OptionModel` object or JSON text. Use `black_scholes` with spot and continuous rates, or a forward with `black76`, `shifted_black` or `bachelier`. Expiry is in years.
/// @param price - Nonnegative premium in underlying units, discounted only for Black-Scholes.
/// @param controls - `IvControls` object or JSON text. Supply a positive `max_vol`, `vol_tol` and integer `max_iterations`. Nonnegative `price_abs_tol` (premium units) and `price_rel_tol` (fraction) cannot both be zero.
/// @returns Annual volatility in absolute forward units for Bachelier or a decimal for the Black models.
/// @throws A validation error for an invalid quote, model or solver controls. A computation error indicates the solver cannot resolve or reprice the premium.
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const vol = models.impliedVol(
///   {kind: "black76", forward: 100, strike: 100, expiry: 1, is_call: true},
///   7.9655674554058,
///   {max_vol: 5, vol_tol: 1e-13, max_iterations: 100, price_abs_tol: 0, price_rel_tol: 1e-9}
/// );
/// console.log(vol);
/// ```
#[wasm_bindgen(js_name = impliedVol)]
pub fn implied_vol(
    #[wasm_bindgen(unchecked_param_type = "OptionModel | string")] model: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] price: JsValue,
    #[wasm_bindgen(unchecked_param_type = "IvControls | string")] controls: JsValue,
) -> Result<f64, JsValue> {
    let model = from_js_json(&model, "model")?;
    let price = js_f64(&price, "price")?;
    let controls = from_js_json(&controls, "controls")?;
    implied_vol_core(&model, price, &controls).map_err(to_js_err)
}

/// Black-76 undiscounted price per unit of a European option on a forward.
/// @param forward - Positive finite forward price or rate at expiry.
/// @param strike - Positive strike in the same units as `forward`.
/// @param vol - Nonnegative annualized lognormal volatility in decimals.
/// @param expiry - Nonnegative time to expiry in years.
/// @param isCall - True for a call, false for a put.
/// @returns Undiscounted forward premium in the same units as the forward.
/// @throws A validation error for invalid inputs or a computation error for an unrepresentable price.
#[wasm_bindgen(js_name = black76Price)]
pub fn black76_price(
    #[wasm_bindgen(unchecked_param_type = "number")] forward: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] strike: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] vol: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] expiry: JsValue,
    #[wasm_bindgen(js_name = "isCall", unchecked_param_type = "boolean")] is_call: JsValue,
) -> Result<f64, JsValue> {
    let forward = js_f64(&forward, "forward")?;
    let strike = js_f64(&strike, "strike")?;
    let vol = js_f64(&vol, "vol")?;
    let expiry = js_f64(&expiry, "expiry")?;
    let is_call = js_bool(&is_call, "isCall")?;
    black76_price_core(forward, strike, vol, expiry, OptionType::from(is_call)).map_err(to_js_err)
}

/// Black-76 undiscounted forward Greeks as a `{delta, gamma, vega}` object.
///
/// `delta` / `gamma` are with respect to the forward; `vega` is per unit
/// (1.0) change in `vol`. Multiply by the discount factor for present-value
/// sensitivities. Black (1976): see docs/REFERENCES.md#black-1976.
/// @param forward - Forward price or rate at expiry.
/// @param strike - Strike in the same units as `forward`.
/// @param vol - Annualized lognormal (Black) volatility, decimal; non-negative.
/// @param expiry - Time to expiry in years; non-negative.
/// @param isCall - Whether to value a call (`true`) or put (`false`).
/// @returns The Rust `ForwardGreeks` object `{ delta, gamma, vega }`, or null at zero volatility or expiry.
///
/// # Errors
///
/// Throws a `FinstackError` (`kind: "validation"`) if an input is non-finite,
/// `forward` or `strike` is not positive, `vol` or `expiry` is negative, or a
/// Greek is non-finite.
#[wasm_bindgen(js_name = black76Greeks, unchecked_return_type = "ForwardGreeks | null")]
pub fn black76_greeks(
    #[wasm_bindgen(unchecked_param_type = "number")] forward: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] strike: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] vol: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] expiry: JsValue,
    #[wasm_bindgen(js_name = "isCall", unchecked_param_type = "boolean")] is_call: JsValue,
) -> Result<JsValue, JsValue> {
    let forward = js_f64(&forward, "forward")?;
    let strike = js_f64(&strike, "strike")?;
    let vol = js_f64(&vol, "vol")?;
    let expiry = js_f64(&expiry, "expiry")?;
    let is_call = js_bool(&is_call, "isCall")?;
    let greeks = black76_greeks_core(forward, strike, vol, expiry, OptionType::from(is_call))
        .map_err(to_js_err)?;
    crate::utils::to_js_value(&greeks)
}

/// Bachelier (normal-model) undiscounted per-unit option price.
///
/// Bachelier (1900): see docs/REFERENCES.md#bachelier-1900.
/// @param forward - Forward price or rate at expiry (may be negative).
/// @param strike - Strike in the same units as `forward`.
/// @param normalVol - Annualized **absolute** (normal) volatility in the
/// units of `forward` (e.g. `0.0075` for 75 bp on decimal rates).
/// @param expiry - Time to expiry in years; non-negative.
/// @param isCall - Whether to value a call (`true`) or put (`false`).
///
/// # Errors
///
/// Throws a `FinstackError` (`kind: "validation"`) if an input is non-finite,
/// `normalVol` or `expiry` is negative, or the price is non-finite.
/// @returns Undiscounted per-unit option value in the units of `forward`.
#[wasm_bindgen(js_name = bachelierPrice)]
pub fn bachelier_price(
    #[wasm_bindgen(unchecked_param_type = "number")] forward: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] strike: JsValue,
    #[wasm_bindgen(js_name = "normalVol", unchecked_param_type = "number")] normal_vol: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] expiry: JsValue,
    #[wasm_bindgen(js_name = "isCall", unchecked_param_type = "boolean")] is_call: JsValue,
) -> Result<f64, JsValue> {
    let forward = js_f64(&forward, "forward")?;
    let strike = js_f64(&strike, "strike")?;
    let normal_vol = js_f64(&normal_vol, "normalVol")?;
    let expiry = js_f64(&expiry, "expiry")?;
    let is_call = js_bool(&is_call, "isCall")?;
    bachelier_price_core(
        forward,
        strike,
        normal_vol,
        expiry,
        OptionType::from(is_call),
    )
    .map_err(to_js_err)
}

/// Bachelier (normal-model) undiscounted forward Greeks as a `{delta, gamma, vega}` object.
///
/// `vega` is per unit (1.0) change in `normalVol` (absolute units).
/// Bachelier (1900): see docs/REFERENCES.md#bachelier-1900.
/// @param forward - Forward price or rate at expiry (may be negative).
/// @param strike - Strike in the same units as `forward`.
/// @param normalVol - Annualized absolute (normal) volatility in the units of `forward`; non-negative.
/// @param expiry - Time to expiry in years; non-negative.
/// @param isCall - Whether to value a call (`true`) or put (`false`).
/// @returns The Rust `ForwardGreeks` object `{ delta, gamma, vega }`, or null at zero volatility or expiry.
///
/// # Errors
///
/// Throws a `FinstackError` (`kind: "validation"`) if an input is non-finite,
/// `normalVol` or `expiry` is negative, or a Greek is non-finite.
#[wasm_bindgen(js_name = bachelierGreeks, unchecked_return_type = "ForwardGreeks | null")]
pub fn bachelier_greeks(
    #[wasm_bindgen(unchecked_param_type = "number")] forward: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] strike: JsValue,
    #[wasm_bindgen(js_name = "normalVol", unchecked_param_type = "number")] normal_vol: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] expiry: JsValue,
    #[wasm_bindgen(js_name = "isCall", unchecked_param_type = "boolean")] is_call: JsValue,
) -> Result<JsValue, JsValue> {
    let forward = js_f64(&forward, "forward")?;
    let strike = js_f64(&strike, "strike")?;
    let normal_vol = js_f64(&normal_vol, "normalVol")?;
    let expiry = js_f64(&expiry, "expiry")?;
    let is_call = js_bool(&is_call, "isCall")?;
    let greeks = bachelier_greeks_core(
        forward,
        strike,
        normal_vol,
        expiry,
        OptionType::from(is_call),
    )
    .map_err(to_js_err)?;
    crate::utils::to_js_value(&greeks)
}

/// Shifted (displaced) Black undiscounted per-unit price for negative-rate markets.
///
/// Prices `Black(forward + shift, strike + shift, vol, expiry)`.
/// @param forward - Forward rate at expiry (decimal; may be negative).
/// @param strike - Strike (decimal, same units as `forward`).
/// @param vol - Annualized shifted-lognormal volatility, decimal.
/// @param expiry - Time to expiry in years.
/// @param shift - Displacement added to forward and strike, in rate units
/// (e.g. `0.03` for a 3% shift); both shifted values must be positive.
/// @param isCall - Whether to value a call (`true`) or put (`false`).
///
/// # Errors
///
/// Throws a `FinstackError` (`kind: "validation"`) if an input is non-finite,
/// `forward + shift` or `strike + shift` is not positive, `vol` or `expiry` is
/// negative, or the price is non-finite.
/// @returns Undiscounted per-unit option value in the units of `forward`.
#[wasm_bindgen(js_name = blackShiftedPrice)]
pub fn black_shifted_price(
    #[wasm_bindgen(unchecked_param_type = "number")] forward: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] strike: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] vol: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] expiry: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] shift: JsValue,
    #[wasm_bindgen(js_name = "isCall", unchecked_param_type = "boolean")] is_call: JsValue,
) -> Result<f64, JsValue> {
    let forward = js_f64(&forward, "forward")?;
    let strike = js_f64(&strike, "strike")?;
    let vol = js_f64(&vol, "vol")?;
    let expiry = js_f64(&expiry, "expiry")?;
    let shift = js_f64(&shift, "shift")?;
    let is_call = js_bool(&is_call, "isCall")?;
    black_shifted_price_core(
        forward,
        strike,
        vol,
        expiry,
        shift,
        OptionType::from(is_call),
    )
    .map_err(to_js_err)
}

/// Undiscounted shifted Black forward delta, gamma and vega per unit volatility.
/// @param forward - Forward price or rate at expiry. Its sum with `shift` must be positive.
/// @param strike - Strike in forward units. Its sum with `shift` must be positive.
/// @param vol - Nonnegative annualized shifted-lognormal volatility in decimals.
/// @param expiry - Nonnegative time to expiry in years.
/// @param shift - Finite displacement added to both forward and strike in their original units.
/// @param isCall - True for a call, false for a put.
/// @returns The forward Greek bundle or null at zero volatility or expiry.
/// @throws A validation error for invalid model inputs or a computation error for unresolved Greeks.
#[wasm_bindgen(js_name = blackShiftedGreeks, unchecked_return_type = "ForwardGreeks | null")]
pub fn black_shifted_greeks(
    #[wasm_bindgen(unchecked_param_type = "number")] forward: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] strike: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] vol: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] expiry: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] shift: JsValue,
    #[wasm_bindgen(js_name = "isCall", unchecked_param_type = "boolean")] is_call: JsValue,
) -> Result<JsValue, JsValue> {
    let greeks = black_shifted_greeks_core(
        js_f64(&forward, "forward")?,
        js_f64(&strike, "strike")?,
        js_f64(&vol, "vol")?,
        js_f64(&expiry, "expiry")?,
        js_f64(&shift, "shift")?,
        OptionType::from(js_bool(&is_call, "isCall")?),
    )
    .map_err(to_js_err)?;
    crate::utils::to_js_value(&greeks)
}

/// Reiner-Rubinstein continuous-monitoring barrier option price.
///
/// `direction` is `"up"` or `"down"`, `knock` is `"in"` or `"out"`.
/// Reiner-Rubinstein (1991): see docs/REFERENCES.md#reiner-rubinstein-1991.
/// @param market - `OptionMarketParams` object or JSON text, every key required: `spot` and `strike` in the same price units, `rate` (continuously compounded risk-free rate, decimal), `dividend_yield` (continuous dividend yield or foreign rate, decimal), `volatility` (annualized, decimal), `time_to_expiry` (years) and `option_type` (`"call"` or `"put"`).
/// @param barrier - Continuously monitored barrier level in the same price units as spot.
/// @param direction - Barrier direction: `"up"` for an upper barrier or `"down"` for a lower barrier.
/// @param knock - Barrier activation: `"in"` for knock-in or `"out"` for knock-out.
///
/// # Errors
///
/// Throws a JavaScript exception if `market` does not match
/// `OptionMarketParams`, `direction` or `knock` is unsupported, or the
/// supplied model inputs produce a non-finite barrier price.
/// @returns Discounted barrier option price in the same units as `spot`.
#[wasm_bindgen(js_name = barrierOptionPrice)]
pub fn barrier_option_price(
    #[wasm_bindgen(unchecked_param_type = "generated.models.OptionMarketParams | string")]
    market: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] barrier: JsValue,
    #[wasm_bindgen(unchecked_param_type = "'up' | 'down'")] direction: JsValue,
    #[wasm_bindgen(unchecked_param_type = "'in' | 'out'")] knock: JsValue,
) -> Result<f64, JsValue> {
    let market: OptionMarketParams = from_js_json(&market, "market")?;
    let barrier = js_f64(&barrier, "barrier")?;
    let direction: &str = &js_string(&direction, "direction")?;
    let knock: &str = &js_string(&knock, "knock")?;
    barrier_option_price_core(&market, barrier, direction, knock).map_err(to_js_err)
}

/// Discounted European option on an equally weighted discrete average.
///
/// Geometric averaging uses the exact lognormal law. Arithmetic averaging
/// keeps observed levels fixed and matches two moments of the projected
/// contribution. The arithmetic price is generally approximate when
/// projections span multiple stochastic times.
/// @param params - Object or JSON text with positive strike, call or put direction, arithmetic or geometric averaging, nonnegative annual decimal volatility, nonnegative payment time in years and positive payment discount factor. Include both fixing arrays and at least one observation overall. Observed levels may be signed for arithmetic and must be positive for geometric averaging. Each projected row requires a positive forward and a positive model time in years, in nondecreasing order through payment. Tied rows count separately.
/// @returns Premium per unit in strike units, discounted once by the supplied payment factor.
/// @throws TypeError for non-JSON inputs. FinstackError has kind `validation` for malformed requests or invalid schedules and `computation` for unresolved numerical results.
#[wasm_bindgen(js_name = asianOptionPrice)]
pub fn asian_option_price(
    #[wasm_bindgen(unchecked_param_type = "generated.models.AsianPriceParams | string")]
    params: JsValue,
) -> Result<f64, JsValue> {
    let params: AsianPriceParams = from_js_json(&params, "params")?;
    asian_option_price_core(&params).map_err(to_js_err)
}

/// Conze-Viswanathan lookback option.
///
/// `strike_type` is `"fixed"` (default) or `"floating"`. For `"floating"`,
/// `strike` is ignored and `extremum` is the observed min/max to date.
/// Conze-Viswanathan (1991): see docs/REFERENCES.md#conze-viswanathan-1991.
/// @param market - `OptionMarketParams` object or JSON text, every key required: `spot` and `strike` in the same price units, `rate` (continuously compounded risk-free rate, decimal), `dividend_yield` (continuous dividend yield or foreign rate, decimal), `volatility` (annualized, decimal), `time_to_expiry` (years) and `option_type` (`"call"` or `"put"`). `strike` is ignored (but must be finite) for `"floating"`.
/// @param extremum - Observed maximum for fixed calls or floating puts, minimum for fixed puts or floating calls, including current spot; in spot-price units.
/// @param strikeType - Lookback payoff convention: `"fixed"` (default) or `"floating"`.
///
/// # Errors
///
/// Throws a JavaScript exception if `market` does not match
/// `OptionMarketParams`, `strikeType` is not `"fixed"` or `"floating"`, or
/// the supplied model inputs produce a non-finite option price.
/// @returns Discounted lookback option price in the same units as `spot`.
#[wasm_bindgen(js_name = lookbackOptionPrice)]
pub fn lookback_option_price(
    #[wasm_bindgen(unchecked_param_type = "generated.models.OptionMarketParams | string")]
    market: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] extremum: JsValue,
    #[wasm_bindgen(
        js_name = "strikeType",
        unchecked_optional_param_type = "'fixed' | 'floating'"
    )]
    strike_type: Option<JsValue>,
) -> Result<f64, JsValue> {
    let market: OptionMarketParams = from_js_json(&market, "market")?;
    let extremum = js_f64(&extremum, "extremum")?;
    let strike_type = js_opt_string(strike_type.as_ref(), "strikeType")?;
    let strike_type = strike_type
        .as_deref()
        .unwrap_or(DEFAULT_LOOKBACK_STRIKE_TYPE);
    lookback_option_price_core(&market, extremum, strike_type).map_err(to_js_err)
}

/// Price a quanto option per unit of the underlying at unit fixed conversion.
///
/// Garman-Kohlhagen (1983): see docs/REFERENCES.md#garman-kohlhagen-1983.
/// Brigo-Mercurio (2006): see docs/REFERENCES.md#brigo-mercurio-2006-interest-rate-models.
///
/// @throws If `market` does not match `OptionMarketParams` or the market or FX inputs are invalid, or the drift, strike comparison or premium cannot be resolved.
/// @param market - `OptionMarketParams` object or JSON text for the foreign asset, every key required: `spot` and `strike` in foreign currency, `rate` (the **domestic** continuously compounded risk-free rate, decimal), `dividend_yield` (the asset's continuous dividend yield, decimal), `volatility` (annualized asset-price volatility, decimal), `time_to_expiry` (years) and `option_type` (`"call"` or `"put"`).
/// @param rateForeign - Foreign continuously compounded risk-free rate, expressed as a decimal.
/// @param volFx - Annualized FX-rate volatility expressed as a decimal.
/// @param correlation - Correlation of asset returns with returns on the FX quote in domestic currency per foreign unit, from -1 to 1.
/// @returns Foreign payoff per underlying unit discounted at the domestic rate. Apply contractual fixed FX conversion and quantity once for the domestic position value.
#[wasm_bindgen(js_name = quantoOptionPrice)]
pub fn quanto_option_price(
    #[wasm_bindgen(unchecked_param_type = "generated.models.OptionMarketParams | string")]
    market: JsValue,
    #[wasm_bindgen(js_name = "rateForeign", unchecked_param_type = "number")] rate_foreign: JsValue,
    #[wasm_bindgen(js_name = "volFx", unchecked_param_type = "number")] vol_fx: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] correlation: JsValue,
) -> Result<f64, JsValue> {
    let market: OptionMarketParams = from_js_json(&market, "market")?;
    let rate_foreign = js_f64(&rate_foreign, "rateForeign")?;
    let vol_fx = js_f64(&vol_fx, "volFx")?;
    let correlation = js_f64(&correlation, "correlation")?;
    quanto_option_price_core(&market, rate_foreign, vol_fx, correlation).map_err(to_js_err)
}

/// Construct checked Heston stochastic variance dynamics.
/// @param heston - Non-negative opening variance v0, positive mean-reversion speed kappa per year, positive long-run variance theta, non-negative annualized vol_of_vol, and spot/variance correlation rho in (-1, 1).
/// @returns Canonical validated variance parameters usable by Heston pricing.
/// @throws TypeError for a non-JSON host argument and FinstackError for invalid dynamics.
#[wasm_bindgen(js_name = hestonParams, unchecked_return_type = "generated.models.HestonParams")]
pub fn heston_params(
    #[wasm_bindgen(unchecked_param_type = "generated.models.HestonParams")] heston: JsValue,
) -> Result<JsValue, JsValue> {
    let heston: HestonParams = from_js_json(&heston, "heston")?;
    crate::utils::to_js_value(&heston)
}

/// Check the inclusive Feller condition for canonical Heston dynamics.
/// @param heston - Validated variance dynamics or the corresponding JSON document.
/// @returns Whether twice kappa times theta is at least vol-of-vol squared.
/// @throws TypeError for a non-JSON host argument and FinstackError for invalid dynamics.
#[wasm_bindgen(js_name = hestonParamsSatisfiesFeller)]
pub fn heston_params_satisfies_feller(
    #[wasm_bindgen(unchecked_param_type = "generated.models.HestonParams | string")]
    heston: JsValue,
) -> Result<bool, JsValue> {
    let heston: HestonParams = from_js_json(&heston, "heston")?;
    Ok(heston.satisfies_feller())
}

/// Price a European option by Heston Fourier inversion.
/// @param contract - Positive spot and strike in quote units, finite annual continuous rates, nonnegative expiry in years, and call or put payoff. A zero expiry returns intrinsic value.
/// @param heston - Checked opening variance, mean reversion, long-run variance, vol-of-vol and spot/variance correlation.
/// @returns Present value per unit of the underlying in its quote currency.
/// @throws TypeError for non-JSON inputs and FinstackError for invalid inputs, an unrepresentable price or a time value unresolved within 1,048,576 cumulative quadrature nodes, including deep in-the-money and out-of-the-money options.
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const contract = models.optionContractParams({ spot: 100, strike: 100, rate: 0.03, dividend_yield: 0, time_to_expiry: 1, option_type: "call" });
/// const heston = models.hestonParams({ v0: 0.04, kappa: 2, theta: 0.04, vol_of_vol: 0.3, rho: -0.7 });
/// console.log(models.hestonPrice(contract, heston));
/// ```
#[wasm_bindgen(js_name = hestonPrice)]
pub fn heston_price(
    #[wasm_bindgen(unchecked_param_type = "generated.models.OptionContractParams | string")]
    contract: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.models.HestonParams | string")]
    heston: JsValue,
) -> Result<f64, JsValue> {
    let contract: OptionContractParams = from_js_json(&contract, "contract")?;
    let heston: HestonParams = from_js_json(&heston, "heston")?;
    heston_price_core(&contract, &heston).map_err(to_js_err)
}

/// Validate a finite Black-Scholes Greek bundle with positive gamma and vega.
/// Delta and the rate rho share the option direction. Dividend rho has the
/// opposite sign. The delta bound depends on the carry.
/// @param greeks - `BsGreeks` object or JSON, as returned by `bsGreeks`.
/// @returns `true` when the Greeks pass the consistency checks.
///
/// # Errors
///
/// Throws a `TypeError` if `greeks` is neither a string nor a plain object,
/// and a `validation` error if it is malformed.
#[wasm_bindgen(js_name = bsGreeksIsValid)]
pub fn bs_greeks_is_valid(
    #[wasm_bindgen(unchecked_param_type = "BsGreeks | string")] greeks: JsValue,
) -> Result<bool, JsValue> {
    let greeks: finstack_quant_models::closed_form::BsGreeks =
        crate::utils::input::from_js_json(&greeks, "greeks")?;
    Ok(greeks.is_valid())
}
