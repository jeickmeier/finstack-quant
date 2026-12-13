//! Black–Scholes/Garman–Kohlhagen vanilla option pricing and Greeks.
//!
//! This module provides closed-form pricing and Greeks for European vanilla options
//! using the Black-Scholes-Merton (equity) or Garman-Kohlhagen (FX) framework.
//!
//! # Features
//!
//! - **[`bs_price`]**: Computes the fair value of a European call or put
//! - **[`bs_greeks`]**: Computes all first-order Greeks
//!   (delta, gamma, vega, theta, rho_r, rho_q)
//! - **`BsGreeks`**: Struct holding per-unit Greeks with both domestic and foreign rho
//!
//! [`bs_greeks`] computes every Greek in one pass and takes an explicit
//! `theta_days_per_year` for day-count control. Vega and rho are per percentage point
//! (0.01 absolute change in volatility or rate).
//!
//! # Model
//!
//! The pricing formula uses continuous compounding with dividend yield (or foreign rate for FX):
//! ```text
//! Call = S·e^(-qT)·N(d₁) - K·e^(-rT)·N(d₂)
//! Put  = K·e^(-rT)·N(-d₂) - S·e^(-qT)·N(-d₁)
//! ```
//!
//! where:
//! - `r` is the domestic (risk-free) rate
//! - `q` is the dividend yield (or foreign rate for FX options)
//!
//! # Conventions
//!
//! | Parameter | Convention | Units |
//! |-----------|-----------|-------|
//! | Rates (r, q) | Continuously compounded | Decimal (0.05 = 5%) |
//! | Volatility (σ) | Annualized | Decimal (0.20 = 20%) |
//! | Time (T) | Model clock | Years from valuation to expiry |
//! | Prices | Per unit of underlying | Currency units |
//! | Greeks (vega, rho) | Per percentage point | Scaled by 0.01 |
//!
//! # References
//!
//! - Black, F., & Scholes, M. (1973). "The Pricing of Options and Corporate Liabilities." `docs/REFERENCES.md#black-scholes-1973`
//!
//! - Garman, M. B., & Kohlhagen, S. W. (1983). "Foreign Currency Option Values." `docs/REFERENCES.md#garman-kohlhagen-1983`
//!

use super::black::{D1D2Terms, discounted_leg};
use crate::gaussian::{norm_cdf_or_nan, norm_pdf_or_nan};
use crate::types::{OptionMarketParams, OptionType};
use finstack_quant_core::math::units::DECIMAL_TO_PERCENT;
use finstack_quant_core::validation::{
    validate_f64_finite, validate_f64_non_negative, validate_f64_positive,
};
use finstack_quant_core::{Error, Result};
use std::fmt;

/// Black–Scholes/Garman–Kohlhagen Greeks (per unit, not scaled by contract size).
///
/// This struct is suitable for both equity options (with dividend yield) and
/// FX options (with foreign rate), as it includes both `rho_r` (domestic) and
/// `rho_q` (foreign/dividend) sensitivities.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(try_from = "RawBsGreeks")]
pub struct BsGreeks {
    /// Delta sensitivity per unit.
    delta: f64,
    /// Gamma sensitivity per unit.
    gamma: f64,
    /// Vega per percentage point (0.01) of volatility.
    vega: f64,
    /// Theta per day (scaled by provided day-count basis).
    theta: f64,
    /// Rho per percentage point (0.01) of domestic risk-free rate.
    rho_r: f64,
    /// Rho per percentage point (0.01) of foreign rate or dividend yield.
    rho_q: f64,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawBsGreeks {
    /// Delta sensitivity per unit.
    delta: f64,
    /// Gamma sensitivity per unit.
    #[schemars(extend("exclusiveMinimum" = 0))]
    gamma: f64,
    /// Vega per percentage point (0.01) of volatility.
    #[schemars(extend("exclusiveMinimum" = 0))]
    vega: f64,
    /// Theta per day (scaled by provided day-count basis).
    theta: f64,
    /// Rho per percentage point (0.01) of domestic risk-free rate.
    rho_r: f64,
    /// Rho per percentage point (0.01) of foreign rate or dividend yield.
    rho_q: f64,
}

impl TryFrom<RawBsGreeks> for BsGreeks {
    type Error = finstack_quant_core::Error;
    fn try_from(raw: RawBsGreeks) -> Result<Self> {
        let g = Self {
            delta: raw.delta,
            gamma: raw.gamma,
            vega: raw.vega,
            theta: raw.theta,
            rho_r: raw.rho_r,
            rho_q: raw.rho_q,
        };
        if g.is_valid() {
            Ok(g)
        } else {
            Err(Error::Validation(
                "invalid Black-Scholes Greek signs or magnitudes".into(),
            ))
        }
    }
}

impl fmt::Display for BsGreeks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Δ={:.4} Γ={:.6} V={:.4} Θ={:.4} ρr={:.4} ρq={:.4}",
            self.delta, self.gamma, self.vega, self.theta, self.rho_r, self.rho_q
        )
    }
}

impl BsGreeks {
    /// Read the computed delta in the bundle's stated units.
    #[must_use]
    pub fn get_delta(&self) -> f64 {
        self.delta
    }

    /// Read the computed gamma in the bundle's stated units.
    #[must_use]
    pub fn get_gamma(&self) -> f64 {
        self.gamma
    }

    /// Read the computed vega in the bundle's stated units.
    #[must_use]
    pub fn get_vega(&self) -> f64 {
        self.vega
    }

    /// Read the computed theta in the bundle's stated units.
    #[must_use]
    pub fn get_theta(&self) -> f64 {
        self.theta
    }

    /// Read the computed rho_r in the bundle's stated units.
    #[must_use]
    pub fn get_rho_r(&self) -> f64 {
        self.rho_r
    }

    /// Read the computed rho_q in the bundle's stated units.
    #[must_use]
    pub fn get_rho_q(&self) -> f64 {
        self.rho_q
    }

    /// Export Black-Scholes Greeks as a single-row table.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        TableEnvelope::new(
            vec![
                TableColumn::new("delta", TableColumnData::Float64(vec![self.delta])),
                TableColumn::new("gamma", TableColumnData::Float64(vec![self.gamma])),
                TableColumn::new("vega", TableColumnData::Float64(vec![self.vega])),
                TableColumn::new("theta", TableColumnData::Float64(vec![self.theta])),
                TableColumn::new("rho_r", TableColumnData::Float64(vec![self.rho_r])),
                TableColumn::new("rho_q", TableColumnData::Float64(vec![self.rho_q])),
            ],
            Default::default(),
        )
    }

    /// Check finite values, positive convexity and vega, and coherent call/put
    /// signs. Carry can make spot delta exceed one in absolute value.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        [
            self.delta, self.gamma, self.vega, self.theta, self.rho_r, self.rho_q,
        ]
        .iter()
        .all(|x| x.is_finite())
            && self.gamma > 0.0
            && self.vega > 0.0
            && ((self.delta > 0.0 && self.rho_r > 0.0 && self.rho_q < 0.0)
                || (self.delta < 0.0 && self.rho_r < 0.0 && self.rho_q > 0.0))
    }
}

/// Vanilla option payoff at expiry: `max(±(spot - strike), 0)`.
///
/// # Arguments
///
/// * `spot` - Underlying level at expiry, in the same price units as `strike`.
///   Must be finite and non-negative (Black–Scholes / lognormal domain;
///   zero is allowed as an absorbing barrier).
/// * `strike` - Exercise price; must be finite and strictly positive.
/// * `option_type` - Call pays `max(spot - strike, 0)`; put pays
///   `max(strike - spot, 0)`.
///
/// # Errors
///
/// Returns an error if `spot` is non-finite or negative, or `strike` is
/// non-finite or not strictly positive.
///
/// # Examples
///
/// ```
/// use finstack_quant_models::types::OptionType;
/// use finstack_quant_models::closed_form::vanilla_expiry_payoff;
///
/// let payoff = vanilla_expiry_payoff(110.0, 100.0, OptionType::Call).expect("valid strike");
/// assert!((payoff - 10.0).abs() < 1e-12);
/// ```
pub fn vanilla_expiry_payoff(spot: f64, strike: f64, option_type: OptionType) -> Result<f64> {
    if !spot.is_finite() || spot < 0.0 {
        return Err(Error::Validation(format!(
            "vanilla expiry payoff spot must be finite and non-negative, got {spot}"
        )));
    }
    if !strike.is_finite() || strike <= 0.0 {
        return Err(Error::Validation(format!(
            "vanilla expiry payoff strike must be finite and positive, got {strike}"
        )));
    }
    Ok(option_type.intrinsic(spot, strike))
}

/// Evaluate the vanilla option expiry payoff across the standard 21-point spot
/// grid spanning `0.6 × strike` through `1.4 × strike` in steps of `0.04 × strike`.
///
/// # Arguments
///
/// * `strike` - Option strike price in underlying price units; must be finite and strictly positive.
/// * `option_type` - [`OptionType::Call`] or [`OptionType::Put`].
///
/// # Returns
///
/// Twenty-one `(spot, payoff)` pairs ordered from `0.6 * strike` to `1.4 * strike`.
///
/// # Errors
///
/// Returns a validation error if `strike` is non-finite or not strictly positive.
pub fn vanilla_expiry_payoff_curve(
    strike: f64,
    option_type: OptionType,
) -> Result<Vec<(f64, f64)>> {
    if !strike.is_finite() || strike <= 0.0 {
        return Err(Error::Validation(format!(
            "vanilla expiry payoff strike must be finite and positive, got {strike}"
        )));
    }
    let mut curve = Vec::with_capacity(21);
    for i in 0..21 {
        let spot = strike * (0.6 + 0.04 * i as f64);
        let payoff = vanilla_expiry_payoff(spot, strike, option_type)?;
        curve.push((spot, payoff));
    }
    Ok(curve)
}

/// Return a closed-form value when finite, otherwise report a validation error.
///
/// # Arguments
///
/// * `value` - Calculated formula output that must be finite before crossing a
///   checked API boundary.
/// * `what` - Human-readable formula or metric name included in a validation
///   error if `value` is `NaN` or infinite.
pub fn checked_closed_form_value(value: f64, what: &str) -> Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Error::Validation(format!(
            "{what} is not finite ({value}); check inputs (volatility, time \
             to expiry, spot, strike) are in the model's valid domain"
        )))
    }
}

/// Domain checks shared by the Black-Scholes-family spot models, in order:
/// positive spot, finite `rate` and `div_yield`, non-negative `expiry` and
/// `vol`, then finite discounted spot and discount factor.
pub(crate) fn validate_spot_model_inputs(
    model: &str,
    spot: f64,
    rate: f64,
    div_yield: f64,
    vol: f64,
    expiry: f64,
) -> Result<()> {
    let prefix = |err: Error| Error::Validation(format!("{model}: {err}"));
    validate_f64_positive(spot, "spot").map_err(prefix)?;
    validate_f64_finite(rate, "rate").map_err(prefix)?;
    validate_f64_finite(div_yield, "div_yield").map_err(prefix)?;
    validate_f64_non_negative(expiry, "expiry").map_err(prefix)?;
    validate_f64_non_negative(vol, "volatility").map_err(prefix)?;
    checked_closed_form_value(spot * (-div_yield * expiry).exp(), "discounted spot")?;
    checked_closed_form_value((-rate * expiry).exp(), "discount factor")?;
    Ok(())
}

/// Black–Scholes / Garman–Kohlhagen price (per unit, no contract scaling).
///
/// # Arguments
///
/// * `spot` - Current spot price S
/// * `strike` - Exercise price K in the same units as `spot`.
/// * `rate` - Domestic (risk-free) rate, continuously compounded decimal
/// * `div_yield` - Dividend yield or foreign rate, continuously compounded decimal
/// * `vol` - Volatility σ (annualized, decimal)
/// * `expiry` - Time to expiration T (in years)
/// * `option_type` - Call or put payoff convention used for intrinsic value
///   and the Black-Scholes pricing formula.
///
/// # Returns
///
/// Option price per unit of the underlying. At expiration (expiry ≤ 0), returns intrinsic value.
///
#[must_use]
#[inline]
pub(crate) fn bs_price_unchecked(
    spot: f64,
    strike: f64,
    rate: f64,
    div_yield: f64,
    vol: f64,
    expiry: f64,
    option_type: OptionType,
) -> f64 {
    if expiry <= 0.0 {
        return option_type.intrinsic(spot, strike);
    }
    let market = OptionMarketParams {
        spot,
        strike,
        rate,
        dividend_yield: div_yield,
        volatility: vol,
        time_to_expiry: expiry,
        option_type,
    };
    let terms = BsTerms::new(&market);
    terms.price(spot, strike, spot * terms.exp_q_t, strike * terms.exp_r_t)
}

/// Checked Black–Scholes / Garman–Kohlhagen price for host-language bindings.
///
/// Spot and strike must be finite and positive; rates must be finite, and
/// volatility and expiry must be finite and non-negative. Zero expiry returns
/// intrinsic value; zero volatility returns discounted deterministic payoff.
///
/// # Errors
/// Returns a validation error for inputs outside this domain or non-finite
/// discounted legs or formula output.
///
/// # Arguments
///
/// * `market` - Positive spot and strike in matching price units, decimal
///   continuously compounded rate and dividend yield (foreign rate for FX),
///   annualized decimal volatility, expiry in years and call/put direction.
pub fn bs_price(market: &OptionMarketParams) -> Result<f64> {
    market.validate_allow_zero_vol()?;
    BsTerms::new(market).checked_price(market.spot, market.strike)
}

/// Reuse the discount factors, drift and volatility terms across every row.
/// The row supplies the effective spot and strike, including any overrides.
struct BsTerms<'a> {
    market: &'a OptionMarketParams,
    exp_q_t: f64,
    exp_r_t: f64,
    d: D1D2Terms,
}

impl<'a> BsTerms<'a> {
    #[inline]
    fn new(market: &'a OptionMarketParams) -> Self {
        let expiry = market.time_to_expiry;
        Self {
            market,
            exp_q_t: (-market.dividend_yield * expiry).exp(),
            exp_r_t: (-market.rate * expiry).exp(),
            d: D1D2Terms::new(
                market.rate,
                market.dividend_yield,
                market.volatility,
                expiry,
            ),
        }
    }

    #[inline]
    fn checked_price(&self, spot: f64, strike: f64) -> Result<f64> {
        // A standalone discount factor can overflow or become subnormal
        // even when the discounted leg fits. Validate both complete legs
        // before a deterministic payoff can mask an unrepresentable amount.
        let expiry = self.market.time_to_expiry;
        let disc_spot = checked_closed_form_value(
            discounted_leg(spot, self.market.dividend_yield, expiry, self.exp_q_t),
            "discounted spot",
        )?;
        let disc_strike = checked_closed_form_value(
            discounted_leg(strike, self.market.rate, expiry, self.exp_r_t),
            "discounted strike",
        )?;
        checked_closed_form_value(
            self.price(spot, strike, disc_spot, disc_strike),
            "Black-Scholes price",
        )
    }

    #[inline]
    fn price(&self, spot: f64, strike: f64, disc_spot: f64, disc_strike: f64) -> f64 {
        if self.market.time_to_expiry == 0.0 || self.market.volatility <= 0.0 {
            return super::black::deterministic_price_on_legs(
                spot,
                strike,
                self.market.rate,
                self.market.dividend_yield,
                self.market.time_to_expiry,
                self.market.option_type,
                (disc_spot, disc_strike),
            );
        }
        if self.d.sigma_sqrt_t >= super::black::SMALL_SD
            && let Some(price) = super::black::regular_price(
                self.d.evaluate(spot, strike),
                disc_spot,
                disc_strike,
                self.market.option_type,
            )
        {
            return price;
        }
        let Some(m) = self.d.log_moneyness(spot, strike) else {
            return f64::NAN;
        };
        super::black::scaled_price(
            m,
            self.d.sigma_sqrt_t,
            disc_spot,
            disc_strike,
            self.market.option_type,
        )
    }

    #[inline]
    fn greeks(&self, spot: f64, strike: f64, theta_days_per_year: f64) -> Result<Option<BsGreeks>> {
        let &OptionMarketParams {
            rate,
            volatility: vol,
            time_to_expiry: expiry,
            dividend_yield: div_yield,
            option_type,
            ..
        } = self.market;
        if vol == 0.0 || expiry == 0.0 {
            return Ok(None);
        }
        let (d1, d2) = self.d.evaluate(spot, strike);
        let exp_q_t = self.exp_q_t;
        let exp_r_t = self.exp_r_t;
        let sqrt_t = self.d.sqrt_t;
        let sign = match option_type {
            OptionType::Call => 1.0,
            OptionType::Put => -1.0,
        };
        let pdf = norm_pdf_or_nan(d1);
        let p1 = norm_cdf_or_nan(sign * d1);
        let p2 = norm_cdf_or_nan(sign * d2);
        let delta = sign * exp_q_t * p1;
        // Preserve the multiplication order for ordinary sensitivities.
        let gamma = exp_q_t * pdf / (spot * vol * sqrt_t);
        let vega = spot * exp_q_t * pdf * sqrt_t / DECIMAL_TO_PERCENT;
        let theta = (-spot * pdf * vol * exp_q_t / (2.0 * sqrt_t)
            + sign * div_yield * spot * p1 * exp_q_t
            - sign * rate * strike * exp_r_t * p2)
            / theta_days_per_year;
        let fast = BsGreeks {
            delta,
            gamma,
            vega,
            theta,
            rho_r: sign * strike * expiry * exp_r_t * p2 / DECIMAL_TO_PERCENT,
            rho_q: -sign * spot * expiry * exp_q_t * p1 / DECIMAL_TO_PERCENT,
        };
        if pdf.is_normal() && p1.is_normal() && p2.is_normal() && fast.is_valid() {
            return Ok(Some(fast));
        }

        // Scale each complete derivative before rounding the normal tail,
        // the density, or a product such as strike * expiry to binary64.
        use finstack_quant_core::math::special_functions::log_norm_cdf;
        let log_asset = spot.ln() - div_yield * expiry;
        let log_delta = log_norm_cdf(sign * d1)? - div_yield * expiry;
        let log_cash = strike.ln() - rate * expiry + log_norm_cdf(sign * d2)?;
        let log_spot_delta = spot.ln() + log_delta;
        let log_density = -0.5 * (d1 * d1 + std::f64::consts::TAU.ln());
        let log_unit = expiry.ln() - DECIMAL_TO_PERCENT.ln();
        let log_days = theta_days_per_year.ln();
        let theta_rate = |r: f64, leg: f64| r.signum() * (r.abs().ln() + leg - log_days).exp();
        let greeks = BsGreeks {
            delta: sign * log_delta.exp(),
            gamma: (log_density - div_yield * expiry - spot.ln() - self.d.sigma_sqrt_t.ln()).exp(),
            vega: (log_asset + log_density + sqrt_t.ln() - DECIMAL_TO_PERCENT.ln()).exp(),
            theta: -(log_asset + log_density + vol.ln() - (2.0 * sqrt_t).ln() - log_days).exp()
                + sign * (theta_rate(div_yield, log_spot_delta) - theta_rate(rate, log_cash)),
            rho_r: sign * (log_cash + log_unit).exp(),
            rho_q: -sign * (log_spot_delta + log_unit).exp(),
        };
        if !greeks.is_valid() {
            return Err(Error::Internal(
                "Black-Scholes regular Greeks are outside their representable domain".into(),
            ));
        }
        Ok(Some(greeks))
    }
}

/// Default day-count denominator for the per-day theta returned by [`bs_greeks`].
///
/// ACT/365 calendar-day theta (`CALENDAR_DAYS_PER_YEAR`, 365) is the market
/// default for equity and FX options; pass 252 for business-day-scaled theta.
/// Both host bindings default their optional `theta_days_per_year` argument to
/// this constant, so the value has a single home in Rust.
pub const DEFAULT_THETA_DAYS_PER_YEAR: f64 = finstack_quant_core::dates::CALENDAR_DAYS_PER_YEAR;

/// Checked Black–Scholes / Garman–Kohlhagen Greeks for host boundaries.
///
/// Returns per-unit delta and gamma, daily theta, and vega and both rhos per
/// one percentage point (0.01 absolute change in volatility or rate).
/// At zero volatility or expiry the Greek bundle is unavailable.
///
/// # Errors
/// Rejects invalid market inputs, a nonpositive or nonfinite theta basis,
/// and nonfinite sensitivities.
///
/// # Arguments
///
/// * `market` - Positive `spot` and `strike` in the same price units,
///   continuously compounded domestic `rate` and `dividend_yield` (or
///   foreign-rate carry) as decimals, non-negative annualized lognormal
///   `volatility` as a decimal, non-negative `time_to_expiry` in years, and the
///   call/put `option_type` of the reported Greeks.
/// * `theta_days_per_year` - Positive calendar or trading-day basis used to
///   convert annual theta into the returned per-day amount.
pub fn bs_greeks(
    market: &OptionMarketParams,
    theta_days_per_year: f64,
) -> Result<Option<BsGreeks>> {
    market.validate_allow_zero_vol()?;
    validate_f64_positive(theta_days_per_year, "theta_days_per_year")?;
    BsTerms::new(market).greeks(market.spot, market.strike, theta_days_per_year)
}

/// Price paired spot and strike coordinates with one set of BSM market conventions.
///
/// # Arguments
/// * `market` - Reference BSM inputs. Rate, carry, volatility, expiry and
///   payoff direction apply to every row. Its spot and strike supply omitted axes.
/// * `spots` - Positive spot prices in quote units. A single value broadcasts.
/// * `strikes` - Positive strikes in the same units. A single value broadcasts.
///
/// # Errors
/// Rejects empty supplied axes, unequal lengths without broadcasting, or any invalid price input.
pub fn bs_price_many(
    market: &OptionMarketParams,
    spots: Option<&[f64]>,
    strikes: Option<&[f64]>,
) -> Result<Vec<f64>> {
    option_batch(market, spots, strikes, |terms, spot, strike| {
        terms.checked_price(spot, strike)
    })
}

/// Evaluate BSM Greeks on paired spot and strike coordinates.
///
/// # Arguments
/// * `market` - Reference rates, carry, volatility, expiry and payoff direction.
///   Its spot and strike supply omitted axes.
/// * `spots` - Positive spot prices in quote units. A single value broadcasts.
/// * `strikes` - Positive strikes in the same units. A single value broadcasts.
/// * `theta_days_per_year` - Positive finite divisor for calendar-day theta.
///
/// # Errors
/// Rejects empty supplied axes, unequal lengths without broadcasting, or any invalid Greek input.
pub fn bs_greeks_many(
    market: &OptionMarketParams,
    spots: Option<&[f64]>,
    strikes: Option<&[f64]>,
    theta_days_per_year: f64,
) -> Result<Vec<Option<BsGreeks>>> {
    validate_f64_positive(theta_days_per_year, "theta_days_per_year")?;
    option_batch(market, spots, strikes, |terms, spot, strike| {
        terms.greeks(spot, strike, theta_days_per_year)
    })
}

fn option_batch<T>(
    market: &OptionMarketParams,
    spots: Option<&[f64]>,
    strikes: Option<&[f64]>,
    evaluate: impl Fn(&BsTerms<'_>, f64, f64) -> Result<T>,
) -> Result<Vec<T>> {
    let spots = spots.unwrap_or_else(|| std::slice::from_ref(&market.spot));
    let strikes = strikes.unwrap_or_else(|| std::slice::from_ref(&market.strike));
    let n = spots.len().max(strikes.len());
    if spots.is_empty()
        || strikes.is_empty()
        || ![1, n].contains(&spots.len())
        || ![1, n].contains(&strikes.len())
    {
        return Err(Error::Validation(
            "BSM spot and strike axes must be nonempty and have equal lengths or length one".into(),
        ));
    }
    // Validate shared inputs once, using the first effective row so an
    // overridden market coordinate cannot invalidate the batch.
    OptionMarketParams {
        spot: spots[0],
        strike: strikes[0],
        ..market.clone()
    }
    .validate_allow_zero_vol()?;
    let terms = BsTerms::new(market);
    let spot_step = usize::from(spots.len() > 1);
    let strike_step = usize::from(strikes.len() > 1);
    let mut rows = Vec::with_capacity(n);
    for index in 0..n {
        let spot = spots[index * spot_step];
        let strike = strikes[index * strike_step];
        validate_f64_positive(spot, "OptionContractParams.spot")?;
        validate_f64_positive(strike, "OptionContractParams.strike")?;
        rows.push(evaluate(&terms, spot, strike)?);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broadcast_rows_match_scalar_prices_and_greeks_exactly() {
        // At S = 100, sigma = 0.2, T = 0.5, reassociating S * sigma * sqrt(T)
        // changes the last bit of gamma.
        for option_type in [OptionType::Call, OptionType::Put] {
            for (volatility, time_to_expiry) in [(0.2, 0.5), (0.0, 0.5), (0.2, 0.0)] {
                let market = OptionMarketParams {
                    spot: 100.0,
                    strike: 100.0,
                    rate: -0.02,
                    dividend_yield: 0.0,
                    volatility,
                    time_to_expiry,
                    option_type,
                };
                let spots = &[100.0, 80.0, 125.0][..];
                let strikes = &[100.0, 90.0, 120.0][..];
                for (s, k) in [
                    (None, None),
                    (Some(spots), None),
                    (None, Some(strikes)),
                    (Some(spots), Some(strikes)),
                    (Some(&spots[..1]), Some(strikes)),
                    (Some(spots), Some(&strikes[..1])),
                ] {
                    let prices = bs_price_many(&market, s, k).unwrap();
                    let greeks = bs_greeks_many(&market, s, k, 360.0).unwrap();
                    let n = if s.is_none() && k.is_none() { 1 } else { 3 };
                    assert_eq!(prices.len(), n);
                    assert_eq!(greeks.len(), n);
                    for i in 0..n {
                        let row = OptionMarketParams {
                            spot: s.map_or(market.spot, |v| v[i % v.len()]),
                            strike: k.map_or(market.strike, |v| v[i % v.len()]),
                            ..market.clone()
                        };
                        assert_eq!(prices[i], bs_price(&row).unwrap());
                        assert_eq!(greeks[i], bs_greeks(&row, 360.0).unwrap());
                    }
                }
            }
        }
    }

    #[test]
    fn batches_reject_empty_mismatched_or_invalid_coordinates() {
        let market = OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.03,
            dividend_yield: 0.01,
            volatility: 0.2,
            time_to_expiry: 1.0,
            option_type: OptionType::Call,
        };
        let strikes = &[100.0, 101.0][..];
        for spots in [
            &[][..],
            &[90.0, 95.0, 100.0],
            &[90.0, 0.0],
            &[90.0, f64::NAN],
        ] {
            for (s, k) in [(spots, strikes), (strikes, spots)] {
                assert!(bs_price_many(&market, Some(s), Some(k)).is_err());
                assert!(bs_greeks_many(&market, Some(s), Some(k), 365.0).is_err());
            }
        }
        assert!(bs_greeks_many(&market, None, None, 0.0).is_err());
        let overridden = OptionMarketParams {
            spot: 0.0,
            strike: 0.0,
            ..market
        };
        let spots = Some(std::slice::from_ref(&market.spot));
        let strikes = Some(std::slice::from_ref(&market.strike));
        assert_eq!(
            bs_price_many(&overridden, spots, strikes).unwrap(),
            [bs_price(&market).unwrap()]
        );
        assert_eq!(
            bs_greeks_many(&overridden, spots, strikes, 365.0).unwrap(),
            [bs_greeks(&market, 365.0).unwrap()]
        );
        let overflow = OptionMarketParams {
            volatility: 0.0,
            rate: -710.0,
            ..market
        };
        assert!(bs_price_many(&overflow, None, None).is_err());
    }

    #[test]
    fn put_tail_price_and_greeks_retain_small_normal_probabilities() {
        // Evaluating N(-d) retains the tail that 1 - N(d) rounds away. The
        // independent erfc-form BSM reference is well within the f64 range.
        let price = bs_price(&crate::types::OptionMarketParams {
            spot: 100.0,
            strike: 20.0,
            rate: 0.0,
            dividend_yield: 0.0,
            volatility: 0.2,
            time_to_expiry: 1.0,
            option_type: OptionType::Put,
        })
        .unwrap();
        let expected = 4.550_576_920_194_906e-16;
        assert!((price / expected - 1.0).abs() < 1e-6, "tail price={price}");
        let greeks = bs_greeks(
            &OptionMarketParams {
                spot: 100.0,
                strike: 10.0,
                rate: 0.0,
                volatility: 0.2,
                time_to_expiry: 1.0,
                dividend_yield: 0.0,
                option_type: OptionType::Put,
            },
            365.0,
        )
        .unwrap()
        .unwrap();
        assert!(greeks.delta < 0.0);
        assert!(greeks.rho_r < 0.0);
        assert!(greeks.rho_q > 0.0);
        assert!(greeks.vega > 0.0);
    }

    #[test]
    fn test_bs_price_call_atm() {
        let price = bs_price_unchecked(100.0, 100.0, 0.05, 0.02, 0.20, 1.0, OptionType::Call);
        assert!(price > 8.0 && price < 12.0, "price = {}", price);
    }

    #[test]
    fn vanilla_expiry_payoff_matches_intrinsic() {
        let call = vanilla_expiry_payoff(110.0, 100.0, OptionType::Call).expect("call");
        let put = vanilla_expiry_payoff(90.0, 100.0, OptionType::Put).expect("put");
        assert!((call - 10.0).abs() < 1e-12);
        assert!((put - 10.0).abs() < 1e-12);
        assert!((vanilla_expiry_payoff(90.0, 100.0, OptionType::Call).expect("otm")).abs() < 1e-12);
        assert!(vanilla_expiry_payoff(100.0, 0.0, OptionType::Call).is_err());
        assert!(vanilla_expiry_payoff(-1.0, 100.0, OptionType::Call).is_err());
        assert!(
            (vanilla_expiry_payoff(0.0, 100.0, OptionType::Put).expect("zero spot") - 100.0).abs()
                < 1e-12
        );
    }

    #[test]
    fn checked_closed_form_value_rejects_non_finite_result() {
        let err = checked_closed_form_value(f64::NAN, "Black-Scholes price")
            .expect_err("non-finite closed-form values must error");
        let message = err.to_string();
        assert!(
            message.contains("Black-Scholes price is not finite"),
            "unexpected error: {message}"
        );
    }

    #[test]
    fn test_bs_price_put_atm() {
        let price = bs_price_unchecked(100.0, 100.0, 0.05, 0.02, 0.20, 1.0, OptionType::Put);
        let call = bs_price_unchecked(100.0, 100.0, 0.05, 0.02, 0.20, 1.0, OptionType::Call);
        let parity = call - price - 100.0 * (-0.02_f64).exp() + 100.0 * (-0.05_f64).exp();
        assert!(parity.abs() < 1e-10, "Put-call parity violated: {}", parity);
    }

    #[test]
    fn test_bs_price_expired() {
        // ITM call at expiration
        assert!(
            (bs_price_unchecked(110.0, 100.0, 0.05, 0.0, 0.2, 0.0, OptionType::Call) - 10.0).abs()
                < 1e-10
        );
        // OTM call at expiration
        assert!(
            bs_price_unchecked(90.0, 100.0, 0.05, 0.0, 0.2, 0.0, OptionType::Call).abs() < 1e-10
        );
        // ITM put at expiration
        assert!(
            (bs_price_unchecked(90.0, 100.0, 0.05, 0.0, 0.2, 0.0, OptionType::Put) - 10.0).abs()
                < 1e-10
        );
    }

    #[test]
    fn zero_volatility_uses_deterministic_forward_moneyness() {
        let call = bs_price_unchecked(100.0, 102.0, 0.05, 0.0, 0.0, 1.0, OptionType::Call);
        assert!((call - 2.974_598_700_927_174_4).abs() < 1e-12);
    }

    #[test]
    fn checked_price_rejects_negative_volatility() {
        let error = bs_price(&crate::types::OptionMarketParams {
            spot: 100.0,
            strike: 102.0,
            rate: 0.05,
            dividend_yield: 0.0,
            volatility: -0.2,
            time_to_expiry: 1.0,
            option_type: OptionType::Call,
        })
        .expect_err("negative volatility must be rejected");
        assert!(error.to_string().contains("non-negative"));
    }

    #[test]
    fn test_bs_price_put_is_non_negative_for_deep_otm_case() {
        let price = bs_price_unchecked(
            141.855_852_889_058_4,
            58.709_489_081_432_6,
            0.0,
            0.0,
            0.367_806_872_430_263_44,
            31.0 / 365.0,
            OptionType::Put,
        );
        assert!(price >= 0.0, "deep OTM put price = {}", price);
    }

    #[test]
    fn test_bs_greeks_call() {
        let greeks = bs_greeks(
            &OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                volatility: 0.20,
                time_to_expiry: 1.0,
                dividend_yield: 0.02,
                option_type: OptionType::Call,
            },
            365.0,
        )
        .unwrap()
        .unwrap();
        // ATM call delta should be around 0.5-0.6
        assert!(
            greeks.delta > 0.4 && greeks.delta < 0.7,
            "delta = {}",
            greeks.delta
        );
        // Gamma always positive
        assert!(greeks.gamma > 0.0);
        // Vega always positive
        assert!(greeks.vega > 0.0);
    }

    #[test]
    fn test_bs_greeks_put() {
        let greeks = bs_greeks(
            &OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                volatility: 0.20,
                time_to_expiry: 1.0,
                dividend_yield: 0.02,
                option_type: OptionType::Put,
            },
            365.0,
        )
        .unwrap()
        .unwrap();
        // ATM put delta should be negative, around -0.4 to -0.5
        assert!(
            greeks.delta < 0.0 && greeks.delta > -0.7,
            "delta = {}",
            greeks.delta
        );
        // Gamma same for calls and puts
        let call_greeks = bs_greeks(
            &OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                volatility: 0.20,
                time_to_expiry: 1.0,
                dividend_yield: 0.02,
                option_type: OptionType::Call,
            },
            365.0,
        )
        .unwrap()
        .unwrap();
        assert!((greeks.gamma - call_greeks.gamma).abs() < 1e-10);
    }

    #[test]
    fn test_bs_greeks_display() {
        let greeks = bs_greeks(
            &OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                volatility: 0.20,
                time_to_expiry: 1.0,
                dividend_yield: 0.02,
                option_type: OptionType::Call,
            },
            365.0,
        )
        .unwrap()
        .unwrap();
        let s = format!("{}", greeks);
        assert!(s.contains("Δ="));
        assert!(s.contains("Γ="));
        assert!(s.contains("V="));
    }

    #[test]
    fn test_bs_greeks_is_valid() {
        // Normal ATM call should be valid
        let greeks = bs_greeks(
            &OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                volatility: 0.20,
                time_to_expiry: 1.0,
                dividend_yield: 0.02,
                option_type: OptionType::Call,
            },
            365.0,
        )
        .unwrap()
        .unwrap();
        assert!(greeks.is_valid(), "ATM call Greeks should be valid");

        // Normal ATM put should be valid
        let put_greeks = bs_greeks(
            &OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                volatility: 0.20,
                time_to_expiry: 1.0,
                dividend_yield: 0.02,
                option_type: OptionType::Put,
            },
            365.0,
        )
        .unwrap()
        .unwrap();
        assert!(put_greeks.is_valid(), "ATM put Greeks should be valid");

        // Deep ITM call should still be valid
        let deep_itm = bs_greeks(
            &OptionMarketParams {
                spot: 200.0,
                strike: 100.0,
                rate: 0.05,
                volatility: 0.20,
                time_to_expiry: 0.01,
                dividend_yield: 0.02,
                option_type: OptionType::Call,
            },
            365.0,
        )
        .unwrap()
        .unwrap();
        assert!(deep_itm.is_valid(), "Deep ITM call Greeks should be valid");

        // Deep OTM put should still be valid
        let deep_otm = bs_greeks(
            &OptionMarketParams {
                spot: 200.0,
                strike: 100.0,
                rate: 0.05,
                volatility: 0.20,
                time_to_expiry: 0.01,
                dividend_yield: 0.02,
                option_type: OptionType::Put,
            },
            365.0,
        )
        .unwrap()
        .unwrap();
        assert!(deep_otm.is_valid(), "Deep OTM put Greeks should be valid");
    }

    /// Independent finite-difference cross-check of every analytic Greek
    /// against `bs_price`. The price formula and the Greek formulas are
    /// separate derivations, so central differences of the price are a
    /// non-circular oracle — a sign flip or scaling error (×100, missing √T)
    /// in any Greek fails here even though put-call parity would not notice.
    #[test]
    fn analytic_greeks_match_finite_differences_of_price() {
        let (s, k, r, q, sigma, t) = (100.0, 105.0, 0.03, 0.02, 0.25, 0.75);
        for option_type in [OptionType::Call, OptionType::Put] {
            let p = |s: f64, r: f64, q: f64, sigma: f64, t: f64| {
                bs_price_unchecked(s, k, r, q, sigma, t, option_type)
            };
            let g = bs_greeks(
                &OptionMarketParams {
                    spot: s,
                    strike: k,
                    rate: r,
                    volatility: sigma,
                    time_to_expiry: t,
                    dividend_yield: q,
                    option_type,
                },
                365.0,
            )
            .unwrap()
            .unwrap();

            // Delta: ∂V/∂S
            let hs = 1e-4 * s;
            let fd_delta = (p(s + hs, r, q, sigma, t) - p(s - hs, r, q, sigma, t)) / (2.0 * hs);
            assert!(
                (g.delta - fd_delta).abs() < 1e-7,
                "{option_type:?} delta {} vs FD {fd_delta}",
                g.delta
            );

            // Gamma: ∂²V/∂S² (0.1%-of-spot bump: truncation ~1e-8, roundoff ~1e-13)
            let hg = 1e-3 * s;
            let fd_gamma = (p(s + hg, r, q, sigma, t) - 2.0 * p(s, r, q, sigma, t)
                + p(s - hg, r, q, sigma, t))
                / (hg * hg);
            assert!(
                (g.gamma - fd_gamma).abs() < 1e-6,
                "{option_type:?} gamma {} vs FD {fd_gamma}",
                g.gamma
            );

            // Vega: ∂V/∂σ, reported per 1% vol.
            let hv = 1e-5;
            let fd_vega =
                (p(s, r, q, sigma + hv, t) - p(s, r, q, sigma - hv, t)) / (2.0 * hv) * 0.01;
            assert!(
                (g.vega - fd_vega).abs() < 1e-7,
                "{option_type:?} vega {} vs FD {fd_vega}",
                g.vega
            );

            // Theta: ∂V/∂calendar-time = −∂V/∂T; reported per day (365 basis).
            let ht = 1e-6;
            let fd_theta_annual =
                -(p(s, r, q, sigma, t + ht) - p(s, r, q, sigma, t - ht)) / (2.0 * ht);
            assert!(
                (g.theta - fd_theta_annual / 365.0).abs() < 1e-9,
                "{option_type:?} theta {} vs FD {}",
                g.theta,
                fd_theta_annual / 365.0
            );

            // Rho_r and rho_q, reported per 1% rate move.
            let hr = 1e-6;
            let fd_rho_r =
                (p(s, r + hr, q, sigma, t) - p(s, r - hr, q, sigma, t)) / (2.0 * hr) * 0.01;
            assert!(
                (g.rho_r - fd_rho_r).abs() < 1e-8,
                "{option_type:?} rho_r {} vs FD {fd_rho_r}",
                g.rho_r
            );
            let fd_rho_q =
                (p(s, r, q + hr, sigma, t) - p(s, r, q - hr, sigma, t)) / (2.0 * hr) * 0.01;
            assert!(
                (g.rho_q - fd_rho_q).abs() < 1e-8,
                "{option_type:?} rho_q {} vs FD {fd_rho_q}",
                g.rho_q
            );
        }
    }

    /// Literal textbook anchor: Hull, *Options, Futures, and Other
    /// Derivatives* (10th ed., Ch. 19 worked examples) — S=49, K=50, r=5%,
    /// σ=20%, T=0.3846, q=0. Hull reports (rounded): Δ=0.522, Γ=0.066,
    /// vega=12.1 (per 100% vol), Θ=−4.31/yr, ρ=8.91 (per 100% rate).
    /// Tolerances cover Hull's rounding only — a scaling or sign error is far
    /// outside them.
    #[test]
    fn hull_chapter19_worked_example_anchor() {
        let g = bs_greeks(
            &OptionMarketParams {
                spot: 49.0,
                strike: 50.0,
                rate: 0.05,
                volatility: 0.20,
                time_to_expiry: 0.3846,
                dividend_yield: 0.0,
                option_type: OptionType::Call,
            },
            365.0,
        )
        .unwrap()
        .unwrap();

        assert!((g.delta - 0.522).abs() < 0.001, "delta {}", g.delta);
        assert!((g.gamma - 0.066).abs() < 0.001, "gamma {}", g.gamma);
        // vega is per 1% here; Hull's 12.1 is per 100%.
        assert!((g.vega * 100.0 - 12.1).abs() < 0.05, "vega {}", g.vega);
        // theta is per day (365 basis); Hull's −4.31 is per year.
        assert!(
            (g.theta * 365.0 - (-4.31)).abs() < 0.01,
            "theta/yr {}",
            g.theta * 365.0
        );
        // rho_r is per 1%; Hull's 8.91 is per 100%.
        assert!((g.rho_r * 100.0 - 8.91).abs() < 0.05, "rho {}", g.rho_r);
    }

    #[test]
    fn whole_greek_bundle_is_unavailable_at_expiry() {
        for spot in [90.0, 100.0, 110.0] {
            for option_type in [OptionType::Call, OptionType::Put] {
                let inputs = OptionMarketParams {
                    spot,
                    strike: 100.0,
                    rate: 0.05,
                    volatility: 0.2,
                    time_to_expiry: 0.0,
                    dividend_yield: 0.02,
                    option_type,
                };
                assert!(bs_greeks(&inputs, 365.0).unwrap().is_none());
            }
        }
    }

    /// Under NEGATIVE carry (q < 0 — negative dividend yield, or the foreign
    /// rate above domestic in the Garman-Kohlhagen reuse of this struct), the
    /// call delta `e^{−qT}·N(d1)` legitimately exceeds 1; `is_valid()` must not
    /// reject it.
    #[test]
    fn negative_carry_delta_above_one_is_not_invalid() {
        // Deep ITM call, q = −5%, T = 2y: delta = e^{0.1}·N(d1) ≈ 1.105·~1.
        let greeks = bs_greeks(
            &OptionMarketParams {
                spot: 200.0,
                strike: 100.0,
                rate: 0.03,
                volatility: 0.20,
                time_to_expiry: 2.0,
                dividend_yield: -0.05,
                option_type: OptionType::Call,
            },
            365.0,
        )
        .unwrap()
        .unwrap();
        assert!(
            greeks.delta > 1.0,
            "test premise: negative-carry deep-ITM call delta must exceed 1, got {}",
            greeks.delta
        );

        assert!(
            greeks.is_valid(),
            "a correct negative-carry delta > 1 must not be flagged invalid"
        );
    }

    #[test]
    fn test_bs_greeks_delta_bounds() {
        // Test that delta stays in [-1, 1] for extreme cases
        let cases = [
            // (spot, strike, option_type, expected_delta_sign)
            (1000.0, 100.0, OptionType::Call, 1), // Deep ITM call → delta ≈ 1
            (10.0, 100.0, OptionType::Call, 1),   // Deep OTM call → delta ≈ 0
            (1000.0, 100.0, OptionType::Put, -1), // Deep OTM put → delta ≈ 0
            (10.0, 100.0, OptionType::Put, -1),   // Deep ITM put → delta ≈ -1
        ];

        for (spot, strike, opt_type, expected_sign) in cases {
            let greeks = bs_greeks(
                &OptionMarketParams {
                    spot,
                    strike,
                    rate: 0.05,
                    volatility: 0.20,
                    time_to_expiry: 1.0,
                    dividend_yield: 0.02,
                    option_type: opt_type,
                },
                365.0,
            )
            .unwrap()
            .unwrap();
            assert!(
                greeks.is_valid(),
                "Greeks should be valid for spot={}, strike={}, type={:?}",
                spot,
                strike,
                opt_type
            );
            if expected_sign > 0 {
                assert!(greeks.delta >= 0.0);
            } else {
                assert!(greeks.delta <= 0.0);
            }
        }
    }

    #[test]
    fn bs_greeks_distinguishes_zero_and_negative_sigma() {
        for strike in [90.0, 100.0, 110.0] {
            for option in [OptionType::Call, OptionType::Put] {
                assert!(
                    bs_greeks(
                        &OptionMarketParams {
                            spot: 100.0,
                            strike,
                            rate: 0.05,
                            volatility: 0.0,
                            time_to_expiry: 1.0,
                            dividend_yield: 0.02,
                            option_type: option
                        },
                        365.0
                    )
                    .unwrap()
                    .is_none()
                );
                assert!(
                    bs_greeks(
                        &OptionMarketParams {
                            spot: 100.0,
                            strike,
                            rate: 0.05,
                            volatility: -0.1,
                            time_to_expiry: 1.0,
                            dividend_yield: 0.02,
                            option_type: option
                        },
                        365.0
                    )
                    .is_err()
                );
            }
        }
        assert!(
            bs_greeks(
                &OptionMarketParams {
                    spot: 100.0,
                    strike: 100.0,
                    rate: 0.05,
                    volatility: 0.2,
                    time_to_expiry: 1.0,
                    dividend_yield: 0.02,
                    option_type: OptionType::Call
                },
                365.0
            )
            .unwrap()
            .unwrap()
            .vega
                > 0.0
        );
    }
}
