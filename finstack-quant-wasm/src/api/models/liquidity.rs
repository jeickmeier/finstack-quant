//! WASM bindings for product-independent liquidity models.

use crate::utils::input::{from_js_json, js_f64, js_f64_seq, js_uint};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_models::liquidity::{
    self, AlmgrenChrissModel, KyleLambdaModel, LiquidityProfile, TradeParams, TradingLiquidity,
};
use wasm_bindgen::prelude::*;

/// Estimate the effective bid-ask spread using Roll's serial-covariance model.
/// @param returns - Contiguous chronological simple decimal returns above −1 on positive transaction prices.
/// @returns Effective spread in return units, or `undefined` for fewer than two returns or nonnegative lag covariance.
///
/// # Errors
///
/// Throws for invalid returns, malformed arrays or unrepresentable results.
#[wasm_bindgen(js_name = rollEffectiveSpread)]
pub fn roll_effective_spread(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] returns: JsValue,
) -> Result<Option<f64>, JsValue> {
    let returns = js_f64_seq(&returns, "returns")?;
    liquidity::roll_effective_spread(&returns).map_err(to_js_err)
}

/// Estimate Amihud illiquidity from daily simple returns and actual cash turnover.
/// @param returns - Daily decimal returns of at least −1 in chronological order.
/// @param cashTurnover - Corresponding positive traded values in one currency.
/// @returns Mean absolute return per unit of currency, or undefined for an empty sample.
/// @throws If either array is malformed, rows are unaligned, or the estimate is out of range.
#[wasm_bindgen(js_name = amihudIlliquidity)]
pub fn amihud_illiquidity(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] returns: JsValue,
    #[wasm_bindgen(js_name = "cashTurnover", unchecked_param_type = "NumericArray")] cash_turnover: JsValue,
) -> Result<Option<f64>, JsValue> {
    liquidity::amihud_illiquidity(
        &js_f64_seq(&returns, "returns")?,
        &js_f64_seq(&cash_turnover, "cashTurnover")?,
    )
    .map_err(to_js_err)
}

/// Calculate the trading days required to liquidate a position.
/// @param positionQuantity - Shares or contracts to liquidate; the absolute value is used.
/// @param adv - Average daily volume in the same quantity units.
/// @param participationRate - Fraction of ADV available for execution each trading day.
/// @returns A tagged finite trading-day horizon or `no_capacity` for nonzero quantity at zero capacity.
/// @throws For nonfinite inputs, negative ADV, participation outside [0,1] or an unrepresentable time.
#[wasm_bindgen(js_name = daysToLiquidate, unchecked_return_type="generated.models.LiquidationHorizon")]
pub fn days_to_liquidate(
    #[wasm_bindgen(js_name = "positionQuantity", unchecked_param_type = "number")]
    position_quantity: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] adv: JsValue,
    #[wasm_bindgen(js_name = "participationRate", unchecked_param_type = "number")]
    participation_rate: JsValue,
) -> Result<JsValue, JsValue> {
    let position_quantity = js_f64(&position_quantity, "positionQuantity")?;
    let adv = js_f64(&adv, "adv")?;
    let participation_rate = js_f64(&participation_rate, "participationRate")?;
    to_js_value(
        &liquidity::days_to_liquidate(position_quantity, adv, participation_rate)
            .map_err(to_js_err)?,
    )
}

/// Read spread, illiquidity and volume measures from a daily close and volume history.
///
/// Simple close-to-close returns are paired with the volume of the day they
/// end on, so the first day's volume enters only the average daily volume.
/// Amihud uses the cash traded each day (close times volume) and the Kyle
/// proxy is taken at the last close.
/// @param closes - Finite positive daily closes in chronological order, currency per share or contract; at least two days.
/// @param volumes - Strictly positive shares or contracts traded on the same days, aligned with `closes`.
/// @returns Roll spread, Amihud illiquidity, Kyle proxy, average daily volume, last close and the day count.
/// @throws For unequal lengths, fewer than two days, a nonpositive or nonfinite price or volume, or an unrepresentable estimate.
#[wasm_bindgen(js_name = tradingLiquidity, unchecked_return_type = "generated.models.TradingLiquidity")]
pub fn trading_liquidity(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] closes: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] volumes: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &liquidity::trading_liquidity(
            &js_f64_seq(&closes, "closes")?,
            &js_f64_seq(&volumes, "volumes")?,
        )
        .map_err(to_js_err)?,
    )
}

/// Shares or contracts a position value buys at the history's last close.
/// @param liquidity - Measures returned by `tradingLiquidity`, as an object or JSON.
/// @param value - Finite position value in the close's currency; a negative value gives negative units.
/// @returns `value / last_close`.
/// @throws If the measures are malformed or the value is not finite.
#[wasm_bindgen(js_name = tradingLiquidityUnitsForValue)]
pub fn trading_liquidity_units_for_value(
    #[wasm_bindgen(unchecked_param_type = "generated.models.TradingLiquidity | string")]
    liquidity: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] value: JsValue,
) -> Result<f64, JsValue> {
    let liquidity: TradingLiquidity = from_js_json(&liquidity, "liquidity")?;
    liquidity
        .units_for_value(js_f64(&value, "value")?)
        .map_err(to_js_err)
}

/// Classify finite trading days using the supplied cutoffs.
/// @param daysToLiquidate - Nonnegative finite estimated trading days.
/// @param thresholds - Four strictly increasing positive trading-day cutoffs.
/// @returns A tier label from `tier1` through `tier5`. Equality enters the next tier.
/// @throws For a malformed cutoff array, invalid day count or invalid threshold.
#[wasm_bindgen(js_name = liquidityTier)]
pub fn liquidity_tier(
    #[wasm_bindgen(js_name="daysToLiquidate",unchecked_param_type="number")] days_to_liquidate:JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] thresholds: JsValue,
) -> Result<String, JsValue> {
    let days = js_f64(&days_to_liquidate, "daysToLiquidate")?;
    let thresholds = js_f64_seq(&thresholds, "thresholds")?
        .try_into()
        .map_err(|_| crate::utils::input::invalid_type("thresholds", "expected four cutoffs"))?;
    liquidity::liquidity_tier(days, thresholds)
        .and_then(|tier| finstack_quant_core::wire::serde_label(&tier))
        .map_err(to_js_err)
}

/// Apply a one-way stressed spread to an existing loss-negative VaR.
/// @param varValue - Finite nonpositive base VaR in currency.
/// @param positionValue - Signed market value in the same currency.
/// @param stressedSpread - Nonnegative stressed full relative spread as a decimal fraction.
/// @returns Base VaR, spread cost, adjusted VaR and unrounded ratio, null only at zero VaR.
/// @throws If any input is invalid or a requested amount or ratio is unrepresentable.
#[wasm_bindgen(js_name=lvarBangia,unchecked_return_type="LvarBangiaScalar")]
pub fn lvar_bangia(
    #[wasm_bindgen(js_name = "varValue", unchecked_param_type = "number")] var: JsValue,
    #[wasm_bindgen(js_name = "positionValue", unchecked_param_type = "number")]
    position_value: JsValue,
    #[wasm_bindgen(js_name = "stressedSpread", unchecked_param_type = "number")]
    stressed_spread: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &liquidity::lvar_bangia(
            js_f64(&var, "varValue")?,
            js_f64(&position_value, "positionValue")?,
            js_f64(&stressed_spread, "stressedSpread")?,
        )
        .map_err(to_js_err)?,
    )
}

/// Charge a stressed spread to a VaR stated as a return of the position's value.
/// @param varReturn - Finite nonpositive VaR of the position's own returns as a decimal fraction of its value.
/// @param positionValue - Signed market value in currency.
/// @param stressedSpread - Nonnegative stressed full relative spread as a decimal fraction.
/// @returns Currency VaR (`varReturn * |positionValue|`), spread cost, adjusted VaR and unrounded ratio.
/// @throws If any input is invalid or a requested amount or ratio is unrepresentable.
#[wasm_bindgen(js_name=lvarBangiaFromReturnVar,unchecked_return_type="LvarBangiaScalar")]
pub fn lvar_bangia_from_return_var(
    #[wasm_bindgen(js_name = "varReturn", unchecked_param_type = "number")] var_return: JsValue,
    #[wasm_bindgen(js_name = "positionValue", unchecked_param_type = "number")]
    position_value: JsValue,
    #[wasm_bindgen(js_name = "stressedSpread", unchecked_param_type = "number")]
    stressed_spread: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(
        &liquidity::lvar_bangia_from_return_var(
            js_f64(&var_return, "varReturn")?,
            js_f64(&position_value, "positionValue")?,
            js_f64(&stressed_spread, "stressedSpread")?,
        )
        .map_err(to_js_err)?,
    )
}

/// Estimate an unsigned-volume proxy for Kyle's permanent price impact.
/// @param returns - Daily simple decimal returns of at least −1 in chronological order.
/// @param shareVolumes - Aligned positive quantities traded, in shares or contracts.
/// @param referencePrice - Positive currency price per corresponding share or contract.
/// @returns Impact in currency per squared traded unit, or undefined for an empty sample.
/// @throws If the samples or price are invalid, or the estimate is out of range.
#[wasm_bindgen(js_name = kyleVolumeProxy)]
pub fn kyle_volume_proxy(
    #[wasm_bindgen(unchecked_param_type = "NumericArray")] returns: JsValue,
    #[wasm_bindgen(js_name = "shareVolumes", unchecked_param_type = "NumericArray")] share_volumes: JsValue,
    #[wasm_bindgen(js_name = "referencePrice", unchecked_param_type = "number")]
    reference_price: JsValue,
) -> Result<Option<f64>, JsValue> {
    liquidity::kyle_volume_proxy(
        &js_f64_seq(&returns, "returns")?,
        &js_f64_seq(&share_volumes, "shareVolumes")?,
        js_f64(&reference_price, "referencePrice")?,
    )
    .map_err(to_js_err)
}

/// Validate the quote and historical statistics with Rust.
/// @param profile - Object or JSON with trimmed ID, positive bid and ask, nonnegative ADV, positive observation days and full-spread SD as null or {kind, value}.
/// @returns The validated source fields, excluding computed mid and spreads.
/// @throws For invalid quotes, historical statistics, labels or extra fields.
#[wasm_bindgen(js_name=liquidityProfile,unchecked_return_type="generated.models.LiquidityProfile")]
pub fn liquidity_profile(
    #[wasm_bindgen(unchecked_param_type = "generated.models.LiquidityProfile | string")]
    profile: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&from_js_json::<LiquidityProfile>(&profile, "profile")?)
}

/// Validate signed trade size, trading clock and arrival price.
/// @param params - Trade object or JSON with finite quantity, positive horizon in trading days, nonnegative daily decimal volatility and positive price per unit.
/// @returns The validated trade source fields.
/// @throws If the input is malformed, invalid or includes a retired profile.
#[wasm_bindgen(js_name=tradeParams,unchecked_return_type="generated.models.TradeParams")]
pub fn trade_params(
    #[wasm_bindgen(unchecked_param_type = "generated.models.TradeParams | string")] params: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&from_js_json::<TradeParams>(&params, "params")?)
}

/// Derive the arithmetic quote midpoint.
/// @param profile - Quote and historical statistics as a LiquidityProfile object or JSON.
/// @returns Midpoint in currency per traded unit.
/// @throws If the profile is malformed or invalid, or the result is unrepresentable.
#[wasm_bindgen(js_name=liquidityProfileMid)]
pub fn liquidity_profile_mid(
    #[wasm_bindgen(unchecked_param_type = "generated.models.LiquidityProfile | string")]
    profile: JsValue,
) -> Result<f64, JsValue> {
    let profile: LiquidityProfile = from_js_json(&profile, "profile")?;
    Ok(profile.mid())
}

/// Measure the full absolute bid-ask spread.
/// @param profile - Quote and historical statistics as a LiquidityProfile object or JSON.
/// @returns Ask minus bid in currency per traded unit.
/// @throws If the profile is malformed or invalid, or the result is unrepresentable.
#[wasm_bindgen(js_name=liquidityProfileSpread)]
pub fn liquidity_profile_spread(
    #[wasm_bindgen(unchecked_param_type = "generated.models.LiquidityProfile | string")]
    profile: JsValue,
) -> Result<f64, JsValue> {
    let profile: LiquidityProfile = from_js_json(&profile, "profile")?;
    Ok(profile.spread())
}

/// Measure the full relative spread.
/// @param profile - Quote and historical statistics as a LiquidityProfile object or JSON.
/// @returns Spread divided by the unrounded quote midpoint.
/// @throws If the profile is malformed or invalid, or the result is unrepresentable.
#[wasm_bindgen(js_name=liquidityProfileRelativeSpread)]
pub fn liquidity_profile_relative_spread(
    #[wasm_bindgen(unchecked_param_type = "generated.models.LiquidityProfile | string")]
    profile: JsValue,
) -> Result<f64, JsValue> {
    let profile: LiquidityProfile = from_js_json(&profile, "profile")?;
    profile.relative_spread().map_err(to_js_err)
}

/// Measure the one-way spread cost per traded unit.
/// @param profile - Quote and historical statistics as a LiquidityProfile object or JSON.
/// @returns Half the full spread in currency per unit.
/// @throws If the profile is malformed or invalid, or the result is unrepresentable.
#[wasm_bindgen(js_name=liquidityProfileHalfSpread)]
pub fn liquidity_profile_half_spread(
    #[wasm_bindgen(unchecked_param_type = "generated.models.LiquidityProfile | string")]
    profile: JsValue,
) -> Result<f64, JsValue> {
    let profile: LiquidityProfile = from_js_json(&profile, "profile")?;
    profile.half_spread().map_err(to_js_err)
}

/// Express observed full-spread volatility relative to a fixed quote midpoint.
/// @param profile - Quote and historical statistics as a LiquidityProfile object or JSON.
/// @returns Standard deviation in relative units or null if unobserved.
/// @throws If the profile is malformed or invalid, or the result is unrepresentable.
#[wasm_bindgen(js_name=liquidityProfileRelativeSpreadVolatility,unchecked_return_type="number | null")]
pub fn liquidity_profile_relative_spread_volatility(
    #[wasm_bindgen(unchecked_param_type = "generated.models.LiquidityProfile | string")]
    profile: JsValue,
) -> Result<JsValue, JsValue> {
    let profile: LiquidityProfile = from_js_json(&profile, "profile")?;
    to_js_value(&profile.relative_spread_volatility().map_err(to_js_err)?)
}

/// Almgren-Chriss market-impact model with linear permanent impact and
/// power-law temporary impact.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const model = new models.liquidity.AlmgrenChrissModel(1e-7, 1e-6, 1.0);
/// const params = { quantity: 50000, horizon_days: 5, daily_volatility: 0.02, reference_price: 100 };
/// console.log(model.estimateCost(params).total_cost, model.optimalTrajectory(params, 5, 1e-6).quantities);
/// model.free();
/// ```
#[wasm_bindgen(js_name = AlmgrenChrissModel)]
pub struct JsAlmgrenChrissModel {
    pub(crate) inner: AlmgrenChrissModel,
}

json_round_trip!(JsAlmgrenChrissModel, AlmgrenChrissModel);

wasm_getters!(JsAlmgrenChrissModel, AlmgrenChrissModel |s| {
    /// Permanent-impact coefficient.
    gamma -> f64 = s.inner.gamma();
    /// Temporary-impact coefficient.
    eta -> f64 = s.inner.eta();
    /// Temporary-impact exponent on the trading rate.
    delta -> f64 = s.inner.delta();
});

macro_rules! impact_estimate_cost {
    ($js:ident, $class:ident) => {
        #[finstack_quant_wasm_macros::plain_docs]
        #[wasm_bindgen(js_class = $class)]
        impl $js {
            /// Expected cost and risk of executing a trade at a uniform rate.
            /// @param params - `TradeParams` object or JSON: `quantity` (signed, in units), `horizon_days`, `daily_volatility` (decimal), and positive `reference_price` in currency per unit.
            /// @returns The `ImpactEstimate` object (`permanent_impact`, `temporary_impact`, `total_cost`, `cost_bp` (null for zero quantity), `execution_risk`).
            ///
            /// # Errors
            ///
            /// Throws a `validation` error if the parameters are malformed or out of range.
            #[wasm_bindgen(js_name = estimateCost, unchecked_return_type = "ImpactEstimate")]
            pub fn estimate_cost(
                &self,
                #[wasm_bindgen(unchecked_param_type = "generated.models.TradeParams | string")]
                params: JsValue,
            ) -> Result<JsValue, JsValue> {
                let params: TradeParams = from_js_json(&params, "params")?;
                to_js_value(&self.inner.estimate_cost(&params).map_err(to_js_err)?)
            }
        }
    };
}
impact_estimate_cost!(JsAlmgrenChrissModel, AlmgrenChrissModel);
impact_estimate_cost!(JsKyleLambdaModel, KyleLambdaModel);

#[wasm_bindgen(js_class = AlmgrenChrissModel)]
impl JsAlmgrenChrissModel {
    /// Sample the continuous optimum at exactly unit delta and score the actual bucketed inventory.
    /// @param params - Trade size, horizon, price and volatility as a TradeParams object or JSON.
    /// @param numBuckets - Positive number of intervals within the 512,000,000 byte workspace.
    /// @param riskAversion - Nonnegative weight on inventory variance, in inverse currency.
    /// @returns Per-bucket trades, remaining inventory, expected cost and variance.
    /// @throws If the trade, bucket count or risk weight is invalid, or temporary impact is nonlinear.
    #[wasm_bindgen(js_name = optimalTrajectory, unchecked_return_type = "generated.models.ExecutionTrajectory")]
    pub fn optimal_trajectory(
        &self,
        #[wasm_bindgen(unchecked_param_type = "generated.models.TradeParams | string")]
        params: JsValue,
        #[wasm_bindgen(js_name = "numBuckets", unchecked_param_type = "number")]
        num_buckets: JsValue,
        #[wasm_bindgen(js_name = "riskAversion", unchecked_param_type = "number")]
        risk_aversion: JsValue,
    ) -> Result<JsValue, JsValue> {
        let params = from_js_json(&params, "params")?;
        to_js_value(
            &self
                .inner
                .optimal_trajectory(
                    &params,
                    js_uint(&num_buckets, "numBuckets")?,
                    js_f64(&risk_aversion, "riskAversion")?,
                )
                .map_err(to_js_err)?,
        )
    }

    /// Model from explicit impact coefficients.
    /// @param gamma - Permanent-impact coefficient: price move per unit traded; non-negative.
    /// @param eta - Positive temporary coefficient in price per (units per trading day)^delta.
    /// @param delta - Temporary-impact exponent on the trading rate, in `(0, 1]`; 1 is the linear model.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if eta is zero, a coefficient is negative or non-finite, or
    /// `delta` is outside `(0, 1]`.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "number")] gamma: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] eta: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] delta: JsValue,
    ) -> Result<JsAlmgrenChrissModel, JsValue> {
        AlmgrenChrissModel::new(
            js_f64(&gamma, "gamma")?,
            js_f64(&eta, "eta")?,
            js_f64(&delta, "delta")?,
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }
}

/// Kyle (1985) linear price-impact model.
///
/// @example
/// ```typescript
/// import init, { models } from "finstack-quant-wasm";
/// await init();
/// const model = new models.liquidity.KyleLambdaModel(0.0001);
/// console.log(model.lambda);
/// model.free();
/// ```
#[wasm_bindgen(js_name = KyleLambdaModel)]
pub struct JsKyleLambdaModel {
    pub(crate) inner: KyleLambdaModel,
}

json_round_trip!(JsKyleLambdaModel, KyleLambdaModel);

#[wasm_bindgen(js_class = KyleLambdaModel)]
impl JsKyleLambdaModel {
    /// Model from an explicit price-impact slope.
    /// @param lambda - Kyle's lambda: price change per unit of signed order flow; non-negative.
    ///
    /// # Errors
    ///
    /// Throws a `validation` error if `lambda` is negative or non-finite.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "number")] lambda: JsValue,
    ) -> Result<JsKyleLambdaModel, JsValue> {
        KyleLambdaModel::new(js_f64(&lambda, "lambda")?)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Split the signed trade equally across the execution horizon and score its risk.
    /// @param params - Trade size, horizon, price and volatility as a TradeParams object or JSON.
    /// @param numBuckets - Positive number of intervals within the 512,000,000 byte workspace.
    /// @returns The uniform trajectory, its expected impact cost and inventory variance.
    /// @throws If the trade inputs or bucket count are invalid.
    #[wasm_bindgen(js_name = uniformTrajectory, unchecked_return_type = "generated.models.ExecutionTrajectory")]
    pub fn uniform_trajectory(
        &self,
        #[wasm_bindgen(unchecked_param_type = "generated.models.TradeParams | string")]
        params: JsValue,
        #[wasm_bindgen(js_name = "numBuckets", unchecked_param_type = "number")]
        num_buckets: JsValue,
    ) -> Result<JsValue, JsValue> {
        let params = from_js_json(&params, "params")?;
        to_js_value(
            &self
                .inner
                .uniform_trajectory(&params, js_uint(&num_buckets, "numBuckets")?)
                .map_err(to_js_err)?,
        )
    }

    /// Kyle's lambda: price change per unit of signed order flow (Python `lambda_`).
    #[wasm_bindgen(getter)]
    pub fn lambda(&self) -> f64 {
        self.inner.lambda()
    }
}
