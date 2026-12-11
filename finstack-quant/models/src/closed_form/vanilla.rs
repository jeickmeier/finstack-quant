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
//! `theta_days_per_year` for day-count control. Vega is per 1% vol and rho
//! is per 1% rate.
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
//! | Time (T) | ACT/365-style | Years (1.0 = 1 year) |
//! | Prices | Per unit of underlying | Currency units |
//! | Greeks (vega, rho) | Per 1% move | Scaled by 0.01 |
//!
//! # References
//!
//! - Black, F., & Scholes, M. (1973). "The Pricing of Options and Corporate Liabilities." `docs/REFERENCES.md#black-scholes-1973`
//!
//! - Garman, M. B., & Kohlhagen, S. W. (1983). "Foreign Currency Option Values." `docs/REFERENCES.md#garman-kohlhagen-1983`
//!

use crate::closed_form::d1_d2;
use crate::gaussian::{norm_cdf_or_nan, norm_pdf_or_nan};
use crate::types::{OptionMarketParams, OptionType};
use finstack_quant_core::validation::{
    validate_f64_finite, validate_f64_non_negative, validate_f64_positive,
};
use finstack_quant_core::{Error, Result};
use std::fmt;

/// Conversion constant for per-1% Greeks.
pub const ONE_PERCENT: f64 = 100.0;

/// Black–Scholes/Garman–Kohlhagen Greeks (per unit, not scaled by contract size).
///
/// This struct is suitable for both equity options (with dividend yield) and
/// FX options (with foreign rate), as it includes both `rho_r` (domestic) and
/// `rho_q` (foreign/dividend) sensitivities.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct BsGreeks {
    /// Delta sensitivity per unit.
    pub delta: f64,
    /// Gamma sensitivity per unit.
    pub gamma: f64,
    /// Vega per 1% volatility move.
    pub vega: f64,
    /// Theta per day (scaled by provided day-count basis).
    pub theta: f64,
    /// Rho to the domestic/risk-free rate per 1%.
    pub rho_r: f64,
    /// Rho to the foreign/dividend yield per 1%.
    pub rho_q: f64,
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

    /// Validate that Greeks are within their carry-independent bounds.
    ///
    /// Returns `true` if all Greeks satisfy the constraints that hold for
    /// EVERY carry regime:
    /// - Gamma: must be non-negative (≥ 0)
    /// - Vega: must be non-negative (≥ 0)
    /// - All values finite
    ///
    /// Delta is deliberately NOT bounded here: the true bound is
    /// `|Δ| ≤ e^{−qT}`, which exceeds 1 whenever the carry `q` is negative (a
    /// negative dividend yield, or foreign rate above domestic in the
    /// Garman-Kohlhagen reuse of this struct). This type does not know `q`
    /// and `T`, so a ±1 delta check would reject correct values — callers
    /// that want the carry-aware bound must apply `e^{−qT}` themselves.
    /// Theta and rhos have no strict sign constraints.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        if self.gamma < 0.0 {
            return false;
        }
        if self.vega < 0.0 {
            return false;
        }
        self.delta.is_finite()
            && self.gamma.is_finite()
            && self.vega.is_finite()
            && self.theta.is_finite()
            && self.rho_r.is_finite()
            && self.rho_q.is_finite()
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
pub fn bs_price_unchecked(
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
    if vol <= 0.0 {
        let discounted_spot = spot * (-div_yield * expiry).exp();
        let discounted_strike = strike * (-rate * expiry).exp();
        return option_type.intrinsic(discounted_spot, discounted_strike);
    }

    let (d1, d2) = d1_d2(spot, strike, rate, vol, expiry, div_yield);

    let exp_q_t = (-div_yield * expiry).exp();
    let exp_r_t = (-rate * expiry).exp();

    let raw_price = match option_type {
        OptionType::Call => {
            let cdf_d1 = norm_cdf_or_nan(d1);
            let cdf_d2 = norm_cdf_or_nan(d2);
            spot * exp_q_t * cdf_d1 - strike * exp_r_t * cdf_d2
        }
        OptionType::Put => {
            let cdf_m_d1 = norm_cdf_or_nan(-d1);
            let cdf_m_d2 = norm_cdf_or_nan(-d2);
            strike * exp_r_t * cdf_m_d2 - spot * exp_q_t * cdf_m_d1
        }
    };

    // Numerical cancellation can produce tiny negative values for deep OTM options.
    if raw_price.is_finite() {
        raw_price.max(0.0)
    } else {
        raw_price
    }
}

/// Checked Black–Scholes / Garman–Kohlhagen price for host-language bindings.
///
/// The raw `bs_price_unchecked` primitive remains an infallible formula for Rust call
/// sites that intentionally handle `NaN` / infinity. Bindings should use this
/// checked wrapper so invalid inputs cross the host boundary as errors.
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
    let &OptionMarketParams {
        spot,
        strike,
        rate,
        dividend_yield: div_yield,
        volatility: vol,
        time_to_expiry: expiry,
        option_type,
    } = market;
    // Validate discounted legs before the zero-volatility payoff clamp can
    // hide overflow or an indeterminate infinity-minus-infinity result.
    checked_closed_form_value(spot * (-div_yield * expiry).exp(), "discounted spot")?;
    checked_closed_form_value(strike * (-rate * expiry).exp(), "discounted strike")?;
    checked_closed_form_value(
        bs_price_unchecked(spot, strike, rate, div_yield, vol, expiry, option_type),
        "Black-Scholes price",
    )
}

/// Black–Scholes / Garman–Kohlhagen Greeks (per unit, per-1% for vega and rhos).
///
/// Computes all first-order sensitivities for European vanilla options.
///
/// # Arguments
///
/// * `market` - Spot S, strike K (same units), continuously compounded
///   domestic `rate` r and `dividend_yield` q (foreign rate for FX) as
///   decimals, annualized decimal `volatility` σ, `time_to_expiry` T in years
///   and the call/put `option_type` of the reported Greeks.
/// * `theta_days_per_year` - Day-count basis for theta conversion (see below)
///
/// # Returns
///
/// [`BsGreeks`] struct with:
/// - `delta`: ∂V/∂S (per unit)
/// - `gamma`: ∂²V/∂S² (per unit)
/// - `vega`: ∂V/∂σ per 1% vol change
/// - `theta`: ∂V/∂t per day (using specified day-count basis)
/// - `rho_r`: ∂V/∂r per 1% domestic rate change
/// - `rho_q`: ∂V/∂q per 1% foreign/dividend rate change
///
/// # Theta Day-Count Conventions
///
/// The `theta_days_per_year` parameter converts annualized theta to per-day theta.
/// Choose based on your market convention:
///
/// | Convention | Value | Use Case |
/// |------------|-------|----------|
/// | ACT/365 | 365.0 | UK Gilts, GBP options, equity options (US) |
/// | ACT/365.25 | 365.25 | Leap year average, some academic models |
/// | ACT/360 | 360.0 | Money market, most FX, EUR rates |
/// | 30/360 | 360.0 | US corporate bonds, some swaps |
/// | Business days | 252.0 | Trading days only (equity risk systems) |
///
/// **Common choices:**
/// - Equity options: Use 365.0 (calendar days)
/// - FX options: Use 365.0 or 360.0 depending on currency pair
/// - IR options: Match the underlying swap's day count
/// - Risk systems: Often use 252.0 (trading days) for consistency
///
/// # Theta Sign Convention
///
/// Theta is typically **negative** for long options (time decay hurts).
/// The returned value represents the daily P&L impact:
/// - Negative theta: option loses value as time passes
/// - Positive theta: option gains value (rare, e.g., deep ITM puts with high rates)
///
#[must_use]
#[inline]
fn bs_greeks_unchecked(market: &OptionMarketParams, theta_days_per_year: f64) -> BsGreeks {
    let &OptionMarketParams {
        spot,
        strike,
        rate,
        volatility: vol,
        time_to_expiry: expiry,
        dividend_yield: div_yield,
        option_type,
    } = market;
    if !theta_days_per_year.is_finite() || theta_days_per_year <= 0.0 {
        return BsGreeks {
            delta: f64::NAN,
            gamma: f64::NAN,
            vega: f64::NAN,
            theta: f64::NAN,
            rho_r: f64::NAN,
            rho_q: f64::NAN,
        };
    }

    let (d1, d2) = d1_d2(spot, strike, rate, vol, expiry, div_yield);

    let exp_q_t = (-div_yield * expiry).exp();
    let exp_r_t = (-rate * expiry).exp();
    let sqrt_t = expiry.sqrt();

    let pdf_d1 = norm_pdf_or_nan(d1);

    let gamma = if spot <= 0.0 || vol <= 0.0 || sqrt_t <= 0.0 {
        0.0
    } else {
        exp_q_t * pdf_d1 / (spot * vol * sqrt_t)
    };

    let vega = spot * exp_q_t * pdf_d1 * sqrt_t / ONE_PERCENT;

    // Common annualized term: −S · φ(d1) · σ · e^(−qT) / (2√T)
    let theta_common = if sqrt_t > 0.0 {
        -spot * pdf_d1 * vol * exp_q_t / (2.0 * sqrt_t)
    } else {
        0.0
    };

    let (delta, theta, rho_r, rho_q) = match option_type {
        OptionType::Call => {
            let cdf_d1 = norm_cdf_or_nan(d1);
            let cdf_d2 = norm_cdf_or_nan(d2);
            let term2 = div_yield * spot * cdf_d1 * exp_q_t;
            let term3 = -rate * strike * exp_r_t * cdf_d2;
            (
                exp_q_t * cdf_d1,
                (theta_common + term2 + term3) / theta_days_per_year,
                strike * expiry * exp_r_t * cdf_d2 / ONE_PERCENT,
                -spot * expiry * exp_q_t * cdf_d1 / ONE_PERCENT,
            )
        }
        OptionType::Put => {
            let cdf_m_d1 = norm_cdf_or_nan(-d1);
            let cdf_m_d2 = norm_cdf_or_nan(-d2);
            let term2 = -div_yield * spot * cdf_m_d1 * exp_q_t;
            let term3 = rate * strike * exp_r_t * cdf_m_d2;
            (
                -exp_q_t * cdf_m_d1,
                (theta_common + term2 + term3) / theta_days_per_year,
                -strike * expiry * exp_r_t * cdf_m_d2 / ONE_PERCENT,
                spot * expiry * exp_q_t * cdf_m_d1 / ONE_PERCENT,
            )
        }
    };

    BsGreeks {
        delta,
        gamma,
        vega,
        theta,
        rho_r,
        rho_q,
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
/// Unlike the raw formula, this rejects non-finite or economically invalid
/// inputs and verifies every returned sensitivity is finite. At zero volatility
/// or expiry the Greek bundle is unavailable.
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
    let &OptionMarketParams {
        spot,
        strike,
        rate,
        volatility: vol,
        time_to_expiry: expiry,
        dividend_yield: div_yield,
        ..
    } = market;
    for (name, value) in [
        ("spot", spot),
        ("strike", strike),
        ("rate", rate),
        ("div_yield", div_yield),
        ("vol", vol),
        ("expiry", expiry),
        ("theta_days_per_year", theta_days_per_year),
    ] {
        if !value.is_finite() {
            return Err(Error::Validation(format!(
                "Black-Scholes Greeks input '{name}' must be finite, got {value}"
            )));
        }
    }
    if spot <= 0.0 || strike <= 0.0 {
        return Err(Error::Validation(format!(
            "Black-Scholes Greeks require positive spot and strike, got spot={spot}, strike={strike}"
        )));
    }
    if vol < 0.0 || expiry < 0.0 || theta_days_per_year <= 0.0 {
        return Err(Error::Validation(format!(
            "Black-Scholes Greeks require non-negative vol and expiry and positive theta_days_per_year, got vol={vol}, expiry={expiry}, theta_days_per_year={theta_days_per_year}"
        )));
    }

    if vol == 0.0 || expiry == 0.0 {
        return Ok(None);
    }
    let greeks = bs_greeks_unchecked(market, theta_days_per_year);
    for (name, value) in [
        ("delta", greeks.delta),
        ("gamma", greeks.gamma),
        ("vega", greeks.vega),
        ("theta", greeks.theta),
        ("rho_r", greeks.rho_r),
        ("rho_q", greeks.rho_q),
    ] {
        if !value.is_finite() {
            return Err(Error::Validation(format!(
                "Black-Scholes Greek '{name}' is non-finite for the supplied inputs"
            )));
        }
    }
    Ok(Some(greeks))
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
    let spots_slice = spots.unwrap_or_else(|| std::slice::from_ref(&market.spot));
    let strikes_slice = strikes.unwrap_or_else(|| std::slice::from_ref(&market.strike));
    let n = spots_slice.len().max(strikes_slice.len());
    if spots_slice.is_empty()
        || strikes_slice.is_empty()
        || ![1, n].contains(&spots_slice.len())
        || ![1, n].contains(&strikes_slice.len())
    {
        return Err(Error::Validation(
            "BSM spot and strike axes must be nonempty and have equal lengths or length one".into(),
        ));
    }

    let rate = market.rate;
    let div_yield = market.dividend_yield;
    let vol = market.volatility;
    let expiry = market.time_to_expiry;
    if !(rate.is_finite()
        && div_yield.is_finite()
        && vol.is_finite()
        && vol > 0.0
        && expiry.is_finite()
        && expiry > 0.0)
    {
        return option_batch(market, spots, strikes)?
            .map(|inputs| bs_price(&inputs))
            .collect();
    }

    let exp_q_t = (-div_yield * expiry).exp();
    let exp_r_t = (-rate * expiry).exp();
    let sigma_sqrt_t = vol * expiry.sqrt();
    let drift_t = (rate - div_yield + 0.5 * vol * vol) * expiry;
    if !(exp_q_t.is_finite()
        && exp_r_t.is_finite()
        && sigma_sqrt_t.is_finite()
        && sigma_sqrt_t > 0.0
        && drift_t.is_finite())
    {
        return option_batch(market, spots, strikes)?
            .map(|inputs| bs_price(&inputs))
            .collect();
    }

    let spot_step = usize::from(spots_slice.len() > 1);
    let strike_step = usize::from(strikes_slice.len() > 1);
    let is_call = matches!(market.option_type, OptionType::Call);
    let mut out = Vec::with_capacity(n);
    for index in 0..n {
        let spot = spots_slice[index * spot_step];
        let strike = strikes_slice[index * strike_step];
        let disc_spot = spot * exp_q_t;
        let disc_strike = strike * exp_r_t;
        if !(spot.is_finite()
            && spot > 0.0
            && strike.is_finite()
            && strike > 0.0
            && disc_spot.is_finite()
            && disc_strike.is_finite())
        {
            out.push(bs_price(&OptionMarketParams {
                spot,
                strike,
                ..market.clone()
            })?);
            continue;
        }
        let d1 = ((spot / strike).ln() + drift_t) / sigma_sqrt_t;
        let d2 = d1 - sigma_sqrt_t;
        let raw_price = if is_call {
            disc_spot * norm_cdf_or_nan(d1) - disc_strike * norm_cdf_or_nan(d2)
        } else {
            disc_strike * norm_cdf_or_nan(-d2) - disc_spot * norm_cdf_or_nan(-d1)
        };
        if !raw_price.is_finite() {
            out.push(bs_price(&OptionMarketParams {
                spot,
                strike,
                ..market.clone()
            })?);
            continue;
        }
        out.push(raw_price.max(0.0));
    }
    Ok(out)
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
    let spots_slice = spots.unwrap_or_else(|| std::slice::from_ref(&market.spot));
    let strikes_slice = strikes.unwrap_or_else(|| std::slice::from_ref(&market.strike));
    let n = spots_slice.len().max(strikes_slice.len());
    if spots_slice.is_empty()
        || strikes_slice.is_empty()
        || ![1, n].contains(&spots_slice.len())
        || ![1, n].contains(&strikes_slice.len())
    {
        return Err(Error::Validation(
            "BSM spot and strike axes must be nonempty and have equal lengths or length one".into(),
        ));
    }

    let rate = market.rate;
    let div_yield = market.dividend_yield;
    let vol = market.volatility;
    let expiry = market.time_to_expiry;
    if !(rate.is_finite()
        && div_yield.is_finite()
        && vol.is_finite()
        && vol > 0.0
        && expiry.is_finite()
        && expiry > 0.0
        && theta_days_per_year.is_finite()
        && theta_days_per_year > 0.0)
    {
        return option_batch(market, spots, strikes)?
            .map(|inputs| bs_greeks(&inputs, theta_days_per_year))
            .collect();
    }

    let exp_q_t = (-div_yield * expiry).exp();
    let exp_r_t = (-rate * expiry).exp();
    let sqrt_t = expiry.sqrt();
    let sigma_sqrt_t = vol * sqrt_t;
    let drift_t = (rate - div_yield + 0.5 * vol * vol) * expiry;
    if !(exp_q_t.is_finite()
        && exp_r_t.is_finite()
        && sigma_sqrt_t.is_finite()
        && sigma_sqrt_t > 0.0
        && drift_t.is_finite())
    {
        return option_batch(market, spots, strikes)?
            .map(|inputs| bs_greeks(&inputs, theta_days_per_year))
            .collect();
    }

    let spot_step = usize::from(spots_slice.len() > 1);
    let strike_step = usize::from(strikes_slice.len() > 1);
    let is_call = matches!(market.option_type, OptionType::Call);
    let mut out = Vec::with_capacity(n);
    for index in 0..n {
        let spot = spots_slice[index * spot_step];
        let strike = strikes_slice[index * strike_step];
        if !(spot.is_finite() && spot > 0.0 && strike.is_finite() && strike > 0.0) {
            out.push(bs_greeks(
                &OptionMarketParams {
                    spot,
                    strike,
                    ..market.clone()
                },
                theta_days_per_year,
            )?);
            continue;
        }
        let d1 = ((spot / strike).ln() + drift_t) / sigma_sqrt_t;
        let d2 = d1 - sigma_sqrt_t;
        let pdf_d1 = norm_pdf_or_nan(d1);
        let gamma = exp_q_t * pdf_d1 / (spot * sigma_sqrt_t);
        let vega = spot * exp_q_t * pdf_d1 * sqrt_t / ONE_PERCENT;
        let theta_common = -spot * pdf_d1 * vol * exp_q_t / (2.0 * sqrt_t);
        let (delta, theta, rho_r, rho_q) = if is_call {
            let cdf_d1 = norm_cdf_or_nan(d1);
            let cdf_d2 = norm_cdf_or_nan(d2);
            let term2 = div_yield * spot * cdf_d1 * exp_q_t;
            let term3 = -rate * strike * exp_r_t * cdf_d2;
            (
                exp_q_t * cdf_d1,
                (theta_common + term2 + term3) / theta_days_per_year,
                strike * expiry * exp_r_t * cdf_d2 / ONE_PERCENT,
                -spot * expiry * exp_q_t * cdf_d1 / ONE_PERCENT,
            )
        } else {
            let cdf_m_d1 = norm_cdf_or_nan(-d1);
            let cdf_m_d2 = norm_cdf_or_nan(-d2);
            let term2 = -div_yield * spot * cdf_m_d1 * exp_q_t;
            let term3 = rate * strike * exp_r_t * cdf_m_d2;
            (
                -exp_q_t * cdf_m_d1,
                (theta_common + term2 + term3) / theta_days_per_year,
                -strike * expiry * exp_r_t * cdf_m_d2 / ONE_PERCENT,
                spot * expiry * exp_q_t * cdf_m_d1 / ONE_PERCENT,
            )
        };
        if !(delta.is_finite()
            && gamma.is_finite()
            && vega.is_finite()
            && theta.is_finite()
            && rho_r.is_finite()
            && rho_q.is_finite())
        {
            out.push(bs_greeks(
                &OptionMarketParams {
                    spot,
                    strike,
                    ..market.clone()
                },
                theta_days_per_year,
            )?);
            continue;
        }
        out.push(Some(BsGreeks {
            delta,
            gamma,
            vega,
            theta,
            rho_r,
            rho_q,
        }));
    }
    Ok(out)
}

fn option_batch<'a>(
    market: &'a OptionMarketParams,
    spots: Option<&'a [f64]>,
    strikes: Option<&'a [f64]>,
) -> Result<impl Iterator<Item = OptionMarketParams> + 'a> {
    let spots = spots.unwrap_or_else(|| std::slice::from_ref(&market.spot));
    let strikes = strikes.unwrap_or_else(|| std::slice::from_ref(&market.strike));
    let n = spots.len().max(strikes.len());
    if spots.is_empty()
        || strikes.is_empty()
        || ![1, n].contains(&spots.len())
        || ![1, n].contains(&strikes.len())
    {
        return Err(finstack_quant_core::Error::Validation(
            "BSM spot and strike axes must be nonempty and have equal lengths or length one".into(),
        ));
    }
    Ok((0..n).map(move |index| OptionMarketParams {
        spot: spots[index % spots.len()],
        strike: strikes[index % strikes.len()],
        ..market.clone()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let greeks = bs_greeks_unchecked(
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
        );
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
        let greeks = bs_greeks_unchecked(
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
        );
        // ATM put delta should be negative, around -0.4 to -0.5
        assert!(
            greeks.delta < 0.0 && greeks.delta > -0.7,
            "delta = {}",
            greeks.delta
        );
        // Gamma same for calls and puts
        let call_greeks = bs_greeks_unchecked(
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
        );
        assert!((greeks.gamma - call_greeks.gamma).abs() < 1e-10);
    }

    #[test]
    fn test_bs_greeks_display() {
        let greeks = bs_greeks_unchecked(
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
        );
        let s = format!("{}", greeks);
        assert!(s.contains("Δ="));
        assert!(s.contains("Γ="));
        assert!(s.contains("V="));
    }

    #[test]
    fn test_bs_greeks_is_valid() {
        // Normal ATM call should be valid
        let greeks = bs_greeks_unchecked(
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
        );
        assert!(greeks.is_valid(), "ATM call Greeks should be valid");

        // Normal ATM put should be valid
        let put_greeks = bs_greeks_unchecked(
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
        );
        assert!(put_greeks.is_valid(), "ATM put Greeks should be valid");

        // Deep ITM call should still be valid
        let deep_itm = bs_greeks_unchecked(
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
        );
        assert!(deep_itm.is_valid(), "Deep ITM call Greeks should be valid");

        // Deep OTM put should still be valid
        let deep_otm = bs_greeks_unchecked(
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
        );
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
            let g = bs_greeks_unchecked(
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
            );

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
        let g = bs_greeks_unchecked(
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
        );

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
        let greeks = bs_greeks_unchecked(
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
        );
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
            let greeks = bs_greeks_unchecked(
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
            );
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
            bs_greeks_unchecked(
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
            .vega
                > 0.0
        );
    }
}
