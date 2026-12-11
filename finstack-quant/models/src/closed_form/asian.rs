//! Analytical and semi-analytical pricing formulas for Asian options.
//!
//! Asian options (also called average options) have payoffs based on the average
//! price of the underlying asset over the option's life, rather than just the
//! final price. This averaging feature reduces volatility exposure and makes
//! them popular for currency and commodity hedging.
//!
//! # Asian Option Types
//!
//! ## By Averaging Method
//! - **Geometric average**: Closed-form solution available (Kemna & Vorst 1990)
//! - **Arithmetic average**: Approximation via moment matching (Turnbull & Wakeman 1991)
//!
//! ## By Strike Type
//! - **Fixed strike**: Payoff = max(Average - K, 0) for call
//! - **Floating strike**: Payoff = max(S_T - Average, 0) for call
//!
//! # Mathematical Foundation
//!
//! ## Geometric Average (Exact Solution)
//!
//! For a geometric average Asian option, the logarithm of the average is
//! normally distributed, allowing closed-form pricing via Black-Scholes
//! with adjusted parameters:
//!
//! ```text
//! σ_adjusted = σ / √3  (continuous monitoring)
//! σ_adjusted = σ √[(2n + 1) / (6(n + 1))]  (n discrete fixings)
//! ```
//!
//! ## Arithmetic Average (Approximation)
//!
//! Arithmetic averages have no closed-form solution. The **Turnbull-Wakeman**
//! approximation uses moment matching:
//! 1. Compute first two moments of the arithmetic average
//! 2. Approximate the distribution as lognormal
//! 3. Price using adjusted Black-Scholes
//!
//! **Accuracy**: Typically within 1% of Monte Carlo for reasonable parameters.
//! Less accurate for deep OTM options or very short maturities.
//!
//! # Conventions
//!
//! | Parameter | Convention | Units |
//! |-----------|-----------|-------|
//! | Rates (r, q) | Continuously compounded | Decimal (0.05 = 5%) |
//! | Volatility (σ) | Annualized | Decimal (0.20 = 20%) |
//! | Time (T) | ACT/365-style | Years (1.0 = 1 year) |
//! | Prices | Per unit of underlying | Currency units |
//!
//! # Academic References
//!
//! ## Primary Sources
//!
//! - Kemna, A. G. Z., & Vorst, A. C. F. (1990). "A Pricing Method for Options
//!   Based on Average Asset Values." *Journal of Banking & Finance*, 14(1), 113-129.
//!   (Exact closed-form solution for geometric average) `docs/REFERENCES.md#kemna-vorst-1990`
//!
//! - Turnbull, S. M., & Wakeman, L. M. (1991). "A Quick Algorithm for Pricing
//!   European Average Options." *Journal of Financial and Quantitative Analysis*,
//!   26(3), 377-389.
//!   (Moment-matching approximation for arithmetic average)
//!
//! ## Alternative Methods
//!
//! - Levy, E. (1992). "Pricing European Average Rate Currency Options."
//!   *Journal of International Money and Finance*, 11(5), 474-491.
//!   (Alternative approximation via geometric conditioning) `docs/REFERENCES.md#levy-1992-asian-options`
//!
//! - Curran, M. (1994). "Valuing Asian and Portfolio Options by Conditioning
//!   on the Geometric Mean Price." *Management Science*, 40(12), 1705-1711.
//!   (Conditioning approach for improved accuracy) `docs/REFERENCES.md#curran-1994-asian-options`
//!
//! - Rogers, L. C. G., & Shi, Z. (1995). "The Value of an Asian Option."
//!   *Journal of Applied Probability*, 32(4), 1077-1088.
//!   (Lower bounds via convex duality)
//!
//! ## Reference Texts
//!
//! - Haug, E. G. (2007). *The Complete Guide to Option Pricing Formulas* (2nd ed.).
//!   McGraw-Hill. Chapter 3: Average Rate Options. `docs/REFERENCES.md#haug-2007-option-formulas`
//!
//! - Wilmott, P. (2006). *Paul Wilmott on Quantitative Finance* (2nd ed.).
//!   Wiley. Volume 2, Chapter 25.
//!
//! # Implementation Notes
//!
//! - **Geometric average**: Exact Black-Scholes with adjusted volatility
//! - **Arithmetic average**: Turnbull-Wakeman approximation (moment matching)
//! - **Discrete fixings**: Variance adjusts based on number of observations
//! - **Continuous limit**: Set num_fixings to large value (e.g., 365 for daily)
//! - **Edge cases**: Handled for zero time, extreme strikes, single fixing
//!
//! # Comparison with Monte Carlo
//!
//! For **arithmetic** Asian options:
//! - Analytical (Turnbull-Wakeman): Fast, typically 1% accuracy
//! - Monte Carlo: Slower, exact given enough paths (10k+ recommended)
//! - Use analytical for quick valuations, MC for validation and Greeks
//!
//! For **geometric** Asian options:
//! - Analytical is exact and should always be used
//!
//! # Examples
//!
//! ## Geometric Average Asian Call
//!
//! ```
//! use finstack_quant_models::closed_form::geometric_asian_price;
//! use finstack_quant_models::types::{OptionMarketParams, OptionType};
//!
//! let market = OptionMarketParams {
//!     spot: 100.0,
//!     strike: 100.0,
//!     rate: 0.05,
//!     volatility: 0.20,
//!     time_to_expiry: 1.0,
//!     dividend_yield: 0.02,
//!     option_type: OptionType::Call,
//! };
//! let num_fixings = 252;  // Daily fixings
//!
//! let price = geometric_asian_price(&market, num_fixings);
//!
//! // Geometric Asian cheaper than vanilla due to averaging
//! assert!(price > 0.0);
//! assert!(price < 10.0); // Less than vanilla call
//! ```
//!
//! ## Arithmetic Average Asian Put (Approximation)
//!
//! ```
//! use finstack_quant_models::closed_form::arithmetic_asian_tw_price;
//! use finstack_quant_models::types::{OptionMarketParams, OptionType};
//!
//! let market = OptionMarketParams {
//!     spot: 100.0,
//!     strike: 100.0,
//!     rate: 0.05,
//!     volatility: 0.25,
//!     time_to_expiry: 0.5, // 6 months
//!     dividend_yield: 0.0,
//!     option_type: OptionType::Put,
//! };
//! let num_fixings = 126;  // ~Daily fixings
//!
//! // Turnbull-Wakeman approximation
//! let price = arithmetic_asian_tw_price(&market, num_fixings);
//!
//! assert!(price > 0.0);
//! ```
//!
//! # See Also
//!
//! - Monte Carlo pricing for exact arithmetic average pricing

use super::{black_call, black_put};
use crate::types::{OptionMarketParams, OptionType};
use finstack_quant_core::Result;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::validation::{
    validate_f64_finite, validate_f64_non_negative, validate_f64_positive,
};

/// Validate a discount factor supplied to a DF-first Asian pricer.
///
/// A discount factor must be strictly positive and finite. A non-positive
/// `df` implies a corrupt or inverted curve; deriving `rate = -ln(df)/t` from
/// it is undefined. Coercing such a `df` to `rate = 0.0` (the previous
/// behaviour) silently mispriced the option, so this rejects it outright.
#[inline]
fn validate_discount_factor(df: f64) -> Result<()> {
    if !df.is_finite() || df <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Asian DF-first pricer requires a strictly positive finite discount \
             factor (corrupt/inverted curve otherwise), got df={df}"
        )));
    }
    Ok(())
}

/// Price a geometric average Asian option (closed-form).
///
/// # Arguments
///
/// * `market` - Spot and strike in the option's price units, continuously
///   compounded risk-free `rate` and `dividend_yield` (or carrying cost) as
///   decimals, annualized lognormal `volatility` as a decimal, remaining
///   `time_to_expiry` in years and the call/put `option_type` on the
///   geometric average.
/// * `num_fixings` - Number of equally spaced observations; `0` selects the
///   continuous-monitoring limit.
///
/// # Returns
///
/// Option price
///
/// # Formula (Kemna & Vorst, 1990)
///
/// Geometric Asian behaves like a vanilla option with adjusted drift and volatility:
/// - σ_G = σ / √3
/// - μ_G = (r - q - σ²/2) / 2 + σ²/6
///
/// For discrete monitoring with n fixings:
/// - σ_G = σ √[(2n + 1) / (6(n + 1))]
/// - μ_G = (r - q) / 2 - σ² / 2 * [(2n + 1) / (6(n + 1))]
pub fn geometric_asian_price(market: &OptionMarketParams, num_fixings: usize) -> f64 {
    let &OptionMarketParams {
        spot,
        strike,
        rate,
        volatility: vol,
        time_to_expiry: time,
        dividend_yield: div_yield,
        option_type,
    } = market;
    if time <= 0.0 {
        return option_type.intrinsic(spot, strike);
    }

    // Zero-vol degenerate case: the geometric average is deterministic, so the
    // option is worth the discounted forward intrinsic. Guarding here avoids
    // routing a zero `vol_adj` through the BS pricer where downstream Greeks
    // could divide by sigma.
    if vol <= 0.0 {
        let df = (-rate * time).exp();
        let forward = deterministic_geometric_forward(spot, time, rate, div_yield, num_fixings);
        return df * option_type.intrinsic(forward, strike);
    }

    let n = num_fixings as f64;

    // Adjusted volatility and dividend yield for geometric average.
    //
    // For n fixings at t_i = i*T/n (i = 1..n, no t=0 fixing):
    //   Var[ln(G)] = σ² × T × (n+1)(2n+1) / (6n²)
    //   E[ln(G)]   = ln(S) + (r - q - σ²/2) × T × (n+1)/(2n)
    //   F_G = E[G] = S × exp[(r - q - σ²/2)(n+1)/(2n)T + σ²T(n+1)(2n+1)/(12n²)]
    //
    // For BS parametrization: F_G = S × exp[(r - q_adj) × T], vol_adj² × T = Var[ln(G)]
    // So: r - q_adj = (r-q-σ²/2)(n+1)/(2n) + σ²(n+1)(2n+1)/(12n²)
    //
    // Both converge to the continuous limit (σ/√3, q_adj = (r+q)/2 + σ²/12) for large n.
    //
    // Reference: Haug (2007) Chapter 3, Kemna & Vorst (1990).
    let vol_adj = if num_fixings == 0 {
        // Continuous limit
        vol / 3.0_f64.sqrt()
    } else {
        vol * ((n + 1.0) * (2.0 * n + 1.0) / (6.0 * n * n)).sqrt()
    };

    let div_yield_adj = if num_fixings == 0 {
        // Continuous limit: q_adj = r - (r - q - σ²/2)/2 - σ²/6 = (r+q)/2 + σ²/12
        rate - (rate - div_yield - 0.5 * vol * vol) / 2.0 - vol * vol / 6.0
    } else {
        // Discrete: q_adj = r - (r-q-σ²/2)(n+1)/(2n) - σ²(n+1)(2n+1)/(12n²)
        let drift_factor = (n + 1.0) / (2.0 * n);
        let var_half = vol * vol * (n + 1.0) * (2.0 * n + 1.0) / (12.0 * n * n);
        rate - (rate - div_yield - 0.5 * vol * vol) * drift_factor - var_half
    };

    super::vanilla::bs_price_unchecked(
        spot,
        strike,
        rate,
        div_yield_adj,
        vol_adj,
        time,
        option_type,
    )
}

/// Price an arithmetic average Asian option using Turnbull-Wakeman approximation.
///
/// # Returns
///
/// Option price
///
/// # Formula (Turnbull & Wakeman, 1991)
///
/// The method approximates the arithmetic average distribution as lognormal
/// by matching the first two moments. For discrete monitoring with n equally-spaced fixings:
///
/// `M1 = E[A] = (S/n) * Σᵢ exp((r - q)·tᵢ)` over the fixing times `tᵢ = i·T/n`
/// `M2 = E[A²] = (S²/n²) * Σᵢⱼ exp((r-q)(tᵢ+tⱼ) + σ²·min(tᵢ,tⱼ))` (double sum,
/// see implementation)
///
/// Then solve for parameters (μ*, σ*) of lognormal matching M1, M2.
/// For `X ~ LogNormal(mu*, sigma*^2)`:
/// - `E[X] = m1 = exp(mu* + sigma*^2/2)`
/// - `E[X²] = m2 = exp(2μ* + 2σ*²)`
///
/// Solving: σ*² = ln(m2/m1²), μ* = ln(m1) - σ*²/2
///
/// The d-parameters for the lognormal approximation are:
/// - d1 = (μ* - ln(K) + σ*²) / σ*
/// - d2 = d1 - σ*
///
/// Call price = df * (m1 * N(d1) - K * N(d2)); the put uses the Black put on
/// the same lognormal.
///
/// # Arguments
///
/// * `market` - Spot and strike in the option's price units, continuously
///   compounded risk-free `rate` and `dividend_yield` (or carry) as decimal
///   annual rates, annualized lognormal `volatility` as a decimal, remaining
///   `time_to_expiry` in years and the call/put `option_type` on the
///   arithmetic average.
/// * `num_fixings` - Number of equally spaced arithmetic-average
///   observations; zero has no valid average and returns zero.
pub fn arithmetic_asian_tw_price(market: &OptionMarketParams, num_fixings: usize) -> f64 {
    let &OptionMarketParams {
        spot,
        strike,
        rate,
        volatility: vol,
        time_to_expiry: time,
        dividend_yield: div_yield,
        option_type,
    } = market;
    if time <= 0.0 {
        return option_type.intrinsic(spot, strike);
    }
    if num_fixings == 0 {
        return 0.0; // Need at least one fixing
    }

    let df = (-rate * time).exp();

    // Zero-vol degenerate: compute only m1 and return discounted forward intrinsic.
    if vol <= 0.0 {
        let m1 = compute_arithmetic_mean_first_moment(spot, time, rate, div_yield, num_fixings);
        if !m1.is_finite() {
            return f64::NAN;
        }
        let forward_intrinsic = df * option_type.intrinsic(m1, strike);
        return match option_type {
            OptionType::Call => forward_intrinsic,
            OptionType::Put => forward_intrinsic.min(df * strike),
        };
    }

    let (m1, m2) = compute_arithmetic_mean_moments(spot, time, rate, div_yield, vol, num_fixings);
    if !m1.is_finite() {
        return f64::NAN;
    }

    // Discounted intrinsic on the expected average, and the no-arbitrage upper
    // bound. A call cannot be worth more than the discounted expected average
    // `df * m1` (a call struck at 0); a put pays at most `K` because the
    // average is non-negative, so it is worth at most `df * K`. The
    // Turnbull-Wakeman lognormal moment-matching is only an approximation and
    // can overshoot these bounds for deep-ITM / high-vol inputs, so the return
    // paths below are capped.
    let forward_intrinsic = df * option_type.intrinsic(m1, strike);
    let upper_bound = match option_type {
        OptionType::Call => df * m1,
        OptionType::Put => df * strike,
    };

    // For X ~ LogNormal(μ*, σ*²):
    // - E[X] = m1 = exp(μ* + σ*²/2)
    // - E[X²] = m2 = exp(2μ* + 2σ*²)
    // Solving: σ*² = ln(m2/m1²), μ* = ln(m1) - σ*²/2

    if m2 <= m1 * m1 {
        // Degenerate case (no variance): treat as forward.
        return forward_intrinsic.min(upper_bound);
    }

    let var = (m2 / (m1 * m1)).ln();
    if var <= 0.0 {
        // Degenerate case (numerical issues): same treatment
        return forward_intrinsic.min(upper_bound);
    }

    let sigma_star = var.sqrt();
    let price = match option_type {
        OptionType::Call => df * black_call(m1, strike, sigma_star, 1.0),
        OptionType::Put => df * black_put(m1, strike, sigma_star, 1.0),
    };
    if !price.is_finite() {
        return f64::NAN;
    }

    price.max(0.0).min(upper_bound)
}

// GENERAL FIXING-TIME VARIANTS
//
// The `*_times` functions below take the actual fixing times instead of
// assuming `n` equally-spaced fixings over `[0, T]`. They are the canonical
// entry points for instrument pricers, whose fixing schedules (weekly windows
// near expiry, seasoned remainders, business-day calendars) are generally NOT
// equally spaced; the equal-spacing pricers above remain for callers that
// genuinely have a uniform grid.

/// Validate scalar domain inputs for the general fixing-time Asian pricers.
fn validate_asian_times_inputs(
    spot: f64,
    strike: f64,
    t_expiry: f64,
    div_yield: f64,
    vol: f64,
) -> Result<()> {
    validate_f64_positive(spot, "Asian spot")?;
    validate_f64_positive(strike, "Asian strike")?;
    validate_f64_non_negative(t_expiry, "Asian t_expiry")?;
    validate_f64_finite(div_yield, "Asian div_yield")?;
    validate_f64_non_negative(vol, "Asian vol")
}

/// Validate a general fixing-time schedule: non-empty, finite, strictly
/// positive and non-decreasing.
/// Fixing schedule and discounting of the arbitrary-schedule Asian pricers
/// [`geometric_asian_price_times`] and [`arithmetic_asian_tw_price_times`].
///
/// The pricers discount with `df` directly and derive the moment drift from
/// `r = -ln(df)/t_expiry`, so the schedule carries the discount factor rather
/// than a rate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AsianFixingSchedule<'a> {
    /// Option expiry in years; zero prices at intrinsic value.
    pub t_expiry: f64,
    /// Positive, finite discount factor from the valuation date to `t_expiry`.
    pub df: f64,
    /// Remaining fixing times in years: non-empty, finite, positive and
    /// sorted ascending.
    pub fixing_times: &'a [f64],
}

fn validate_fixing_times(fixing_times: &[f64]) -> Result<()> {
    if fixing_times.is_empty() {
        return Err(finstack_quant_core::Error::Validation(
            "Asian fixing-time pricer requires at least one future fixing time".to_string(),
        ));
    }
    let mut prev = 0.0_f64;
    for &t in fixing_times {
        if !t.is_finite() || t <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Asian fixing times must be finite and positive, got {t}"
            )));
        }
        if t < prev {
            return Err(finstack_quant_core::Error::Validation(
                "Asian fixing times must be sorted ascending".to_string(),
            ));
        }
        prev = t;
    }
    Ok(())
}

/// Price a geometric-average Asian option on an arbitrary fixing schedule.
///
/// Exact closed form: `ln G = (Σᵢ ln S_{tᵢ}) / N` is normal with
/// * `E[ln G] = ln S + (r − q − σ²/2) · t̄`            (`t̄` = mean fixing time)
/// * `Var[ln G] = σ² · ΣᵢΣⱼ min(tᵢ, tⱼ) / N²`
///
/// so the option prices as a Black call/put on the lognormal `G`. Reduces to
/// [`geometric_asian_price`] when the times are
/// `i·T/n`. Discounting uses the supplied `df` (date-based curve lookup);
/// the moment drift uses `r = −ln(df)/t_expiry` for consistency.
///
/// # Errors
///
/// Returns a validation error when `df` is not strictly positive/finite or
/// the fixing schedule is empty / non-positive / unsorted.
///
/// # Arguments
///
/// * `spot` - Current underlying spot price in the option's price units.
/// * `strike` - Exercise price in the same units as `spot`.
/// * `div_yield` - Continuously compounded dividend yield or carry as a
///   decimal annual rate.
/// * `vol` - Annualized lognormal volatility as a decimal.
/// * `schedule` - Expiry, discount factor to expiry and the strictly
///   increasing fixing times defining the geometric-average observation
///   schedule; see [`AsianFixingSchedule`].
/// * `option_type` - Call or put payoff on the average.
pub fn geometric_asian_price_times(
    spot: f64,
    strike: f64,
    div_yield: f64,
    vol: f64,
    schedule: &AsianFixingSchedule<'_>,
    option_type: OptionType,
) -> Result<f64> {
    let &AsianFixingSchedule {
        t_expiry,
        df,
        fixing_times,
    } = schedule;
    validate_asian_times_inputs(spot, strike, t_expiry, div_yield, vol)?;
    if t_expiry == 0.0 {
        return Ok(option_type.intrinsic(spot, strike));
    }
    validate_discount_factor(df)?;
    validate_fixing_times(fixing_times)?;
    let rate = -df.ln() / t_expiry;

    let n = fixing_times.len() as f64;
    let drift = rate - div_yield - 0.5 * vol * vol;

    let mut mean_acc = NeumaierAccumulator::new();
    for &t_i in fixing_times {
        mean_acc.add(drift * t_i)?;
    }
    let mu = spot.ln() + mean_acc.get_total()? / n;

    // Var[ln G] = σ² ΣᵢΣⱼ min(tᵢ,tⱼ) / N². With sorted times the double sum
    // reduces to Σₖ (2(N−k)+1)·tₖ (1-based k), evaluated in O(n).
    let mut var_acc = NeumaierAccumulator::new();
    let n_usize = fixing_times.len();
    for (k, &t_k) in fixing_times.iter().enumerate() {
        let weight = (2 * (n_usize - 1 - k) + 1) as f64;
        var_acc.add(weight * t_k)?;
    }
    let var_ln_g = vol * vol * var_acc.get_total()? / (n * n);

    if var_ln_g <= 0.0 {
        let g = mu.exp();
        return super::vanilla::checked_closed_form_value(
            df * option_type.intrinsic(g, strike),
            "geometric Asian price",
        );
    }

    let std = var_ln_g.sqrt();
    let expected_g = (mu + 0.5 * var_ln_g).exp();
    let price = match option_type {
        OptionType::Call => black_call(expected_g, strike, std, 1.0),
        OptionType::Put => black_put(expected_g, strike, std, 1.0),
    };
    super::vanilla::checked_closed_form_value(df * price, "geometric Asian price")
        .map(|p| p.max(0.0))
}

/// Turnbull-Wakeman arithmetic-average Asian option on an arbitrary fixing
/// schedule.
///
/// Same lognormal moment-matching as [`arithmetic_asian_tw_price`], with the first and second moments of the
/// average evaluated on the actual fixing times instead of an equal-spacing
/// grid. Discounting uses the supplied `df`; the moment drift uses
/// `r = −ln(df)/t_expiry`.
///
/// # Errors
///
/// Returns a validation error when `df` is not strictly positive/finite or
/// the fixing schedule is empty / non-positive / unsorted.
///
/// # Arguments
///
/// * `spot` - Current underlying spot price in the option's price units.
/// * `strike` - Exercise price in the same units as `spot`.
/// * `div_yield` - Continuously compounded dividend yield or carry as a
///   decimal annual rate.
/// * `vol` - Annualized lognormal volatility as a decimal.
/// * `schedule` - Expiry, discount factor to expiry and the strictly
///   increasing fixing times defining the arithmetic-average observation
///   schedule; see [`AsianFixingSchedule`].
/// * `option_type` - Call or put payoff on the average.
pub fn arithmetic_asian_tw_price_times(
    spot: f64,
    strike: f64,
    div_yield: f64,
    vol: f64,
    schedule: &AsianFixingSchedule<'_>,
    option_type: OptionType,
) -> Result<f64> {
    let &AsianFixingSchedule {
        t_expiry,
        df,
        fixing_times,
    } = schedule;
    validate_asian_times_inputs(spot, strike, t_expiry, div_yield, vol)?;
    if t_expiry == 0.0 {
        return Ok(option_type.intrinsic(spot, strike));
    }
    validate_discount_factor(df)?;
    validate_fixing_times(fixing_times)?;
    let rate = -df.ln() / t_expiry;

    let (m1, m2) = if vol <= 0.0 {
        let m1 = arithmetic_mean_first_moment_times(
            spot,
            rate,
            div_yield,
            fixing_times.iter().copied(),
        )?;
        super::vanilla::checked_closed_form_value(m1, "arithmetic Asian first moment")?;
        let upper_bound = match option_type {
            OptionType::Call => df * m1,
            OptionType::Put => df * strike,
        };
        return Ok((df * option_type.intrinsic(m1, strike)).min(upper_bound));
    } else {
        arithmetic_mean_moments_times(spot, rate, div_yield, vol, fixing_times.iter().copied())?
    };
    super::vanilla::checked_closed_form_value(m1, "arithmetic Asian first moment")?;
    super::vanilla::checked_closed_form_value(m2, "arithmetic Asian second moment")?;
    let upper_bound = match option_type {
        OptionType::Call => df * m1,
        OptionType::Put => df * strike,
    };
    let degenerate = |m1: f64| -> f64 { (df * option_type.intrinsic(m1, strike)).min(upper_bound) };
    if m2 <= m1 * m1 {
        return Ok(degenerate(m1));
    }
    let var = (m2 / (m1 * m1)).ln();
    if var <= 0.0 {
        return Ok(degenerate(m1));
    }

    let sigma_star = var.sqrt();
    let price = match option_type {
        OptionType::Call => df * black_call(m1, strike, sigma_star, 1.0),
        OptionType::Put => df * black_put(m1, strike, sigma_star, 1.0),
    };
    super::vanilla::checked_closed_form_value(price, "arithmetic Asian price")
        .map(|p| p.max(0.0).min(upper_bound))
}

/// Single-pass `E[A]` and `E[A²]` for an arithmetic average on arbitrary (sorted) fixing times.
fn arithmetic_mean_moments_times(
    spot: f64,
    rate: f64,
    div_yield: f64,
    vol: f64,
    fixing_times: impl ExactSizeIterator<Item = f64>,
) -> Result<(f64, f64)> {
    let n = fixing_times.len() as f64;
    let b = rate - div_yield;
    let v2 = vol * vol;

    let mut m1_acc = NeumaierAccumulator::new();
    let mut diag_acc = NeumaierAccumulator::new();
    let mut upper_acc = NeumaierAccumulator::new();
    let mut prefix_ab = 0.0_f64;

    for tk in fixing_times {
        let e_b = (b * tk).exp();
        let e_v = (v2 * tk).exp();
        let (e_ab, e_a) = if e_v.is_finite() {
            let e_ab = e_b * e_v;
            (e_ab, e_b * e_ab)
        } else {
            (((b + v2) * tk).exp(), ((2.0 * b + v2) * tk).exp())
        };
        m1_acc.add(e_b)?;
        diag_acc.add(e_a)?;
        upper_acc.add(e_b * prefix_ab)?;
        prefix_ab += e_ab;
    }

    let m1 = spot * m1_acc.get_total()? / n;
    let m2 = spot * spot * (diag_acc.get_total()? + 2.0 * upper_acc.get_total()?) / (n * n);
    Ok((m1, m2))
}

/// Single-pass `E[A]` and `E[A²]` for equally spaced discrete fixings, bit-identical
/// to computing first and second moments independently.
fn compute_arithmetic_mean_moments(
    spot: f64,
    time: f64,
    rate: f64,
    div_yield: f64,
    vol: f64,
    num_fixings: usize,
) -> (f64, f64) {
    let n = num_fixings as f64;
    let dt = time / n;
    let b = rate - div_yield;
    let a = 2.0 * rate - 2.0 * div_yield + vol * vol;
    let a_minus_b = a - b;

    let mut m1_acc = NeumaierAccumulator::new();
    let mut diag_acc = NeumaierAccumulator::new();
    let mut upper_acc = NeumaierAccumulator::new();
    let mut prefix_ab = 0.0_f64;

    for i in 0..num_fixings {
        let tk = ((i + 1) as f64) * dt;
        let e_b = (b * tk).exp();
        if m1_acc.add(e_b).is_err() {
            return (f64::NAN, f64::NAN);
        }
        if diag_acc.add((a * tk).exp()).is_err() || upper_acc.add(e_b * prefix_ab).is_err() {
            let m1 = m1_acc.get_total().map(|s| spot * s / n).unwrap_or(f64::NAN);
            return (m1, f64::NAN);
        }
        prefix_ab += (a_minus_b * tk).exp();
    }

    let m1 = m1_acc.get_total().map(|s| spot * s / n).unwrap_or(f64::NAN);
    let m2 = diag_acc
        .get_total()
        .and_then(|d| {
            upper_acc
                .get_total()
                .map(|u| spot * spot * (d + 2.0 * u) / (n * n))
        })
        .unwrap_or(f64::NAN);
    (m1, m2)
}

/// `E[A]` for an arithmetic average on arbitrary fixing times.
fn arithmetic_mean_first_moment_times(
    spot: f64,
    rate: f64,
    div_yield: f64,
    fixing_times: impl ExactSizeIterator<Item = f64>,
) -> Result<f64> {
    let n = fixing_times.len() as f64;
    let drift = rate - div_yield;
    let mut acc = NeumaierAccumulator::new();
    for t_i in fixing_times {
        acc.add((drift * t_i).exp())?;
    }
    Ok(spot * acc.get_total()? / n)
}

/// `E[A²]` for an arithmetic average on arbitrary (sorted) fixing times.
///
/// Same O(n) prefix-sum reduction as [`compute_arithmetic_mean_second_moment`]
/// — the algorithm only requires the times to be sorted, not equally spaced.
#[cfg(test)]
fn arithmetic_mean_second_moment_times(
    spot: f64,
    rate: f64,
    div_yield: f64,
    vol: f64,
    fixing_times: impl ExactSizeIterator<Item = f64>,
) -> Result<f64> {
    let n = fixing_times.len() as f64;
    let a = 2.0 * rate - 2.0 * div_yield + vol * vol;
    let b = rate - div_yield;
    let a_minus_b = a - b;

    let mut diag_acc = NeumaierAccumulator::new();
    let mut upper_acc = NeumaierAccumulator::new();
    let mut prefix_ab = 0.0_f64;

    for tk in fixing_times {
        diag_acc.add((a * tk).exp())?;
        upper_acc.add((b * tk).exp() * prefix_ab)?;
        prefix_ab += (a_minus_b * tk).exp();
    }

    Ok(spot * spot * (diag_acc.get_total()? + 2.0 * upper_acc.get_total()?) / (n * n))
}

/// Deterministic geometric average of `S * exp((r - q) t_i)` over discrete
/// fixings (or the continuous limit for `num_fixings == 0`).
///
/// Used as the zero-vol degenerate value in `geometric_asian_*_df`. The
/// log-mean of an n-fixing geometric average with linear-in-time drift is
/// `(r - q)·T·(n+1)/(2n)`; for the continuous limit it is `(r - q)·T/2`.
fn deterministic_geometric_forward(
    spot: f64,
    time: f64,
    rate: f64,
    div_yield: f64,
    num_fixings: usize,
) -> f64 {
    let drift = rate - div_yield;
    let mean_t_over_t = if num_fixings == 0 {
        0.5
    } else {
        (num_fixings as f64 + 1.0) / (2.0 * num_fixings as f64)
    };
    spot * (drift * time * mean_t_over_t).exp()
}

/// Compute `E[A]` for arithmetic average with discrete fixings.
///
/// For n equally-spaced fixings over [0, T]:
/// `E[A] = (S / n) * Σ exp((r - q) * t_i)`
///      = (S / n) * Σ exp((r - q) * i * Δt)
fn compute_arithmetic_mean_first_moment(
    spot: f64,
    time: f64,
    rate: f64,
    div_yield: f64,
    num_fixings: usize,
) -> f64 {
    let dt = time / num_fixings as f64;
    arithmetic_mean_first_moment_times(
        spot,
        rate,
        div_yield,
        (0..num_fixings).map(|i| ((i + 1) as f64) * dt),
    )
    .unwrap_or(f64::NAN)
}

/// Compute `E[A²]` for arithmetic average with discrete fixings using O(n) algorithm.
///
/// The naive double-sum is O(n²). We reduce to O(n) by decomposing:
///
/// Σᵢ Σⱼ exp(a·min(tᵢ,tⱼ) + b·|tᵢ-tⱼ|)
///   = Σᵢ exp(a·tᵢ)                    [diagonal, i=j]
///   + 2 · Σᵢ<ⱼ exp((a-b)·tᵢ + b·tⱼ) [off-diagonal: both (i,j) and (j,i) give the same value]
///
/// where a = 2r - 2q + σ², b = r - q.
///
/// The symmetry exp(a·min(tᵢ,tⱼ) + b·|tᵢ-tⱼ|) = exp((a-b)·min + b·max) means the
/// (i,j) and (j,i) entries with i≠j are equal, so the full double sum equals:
///   diagonal + 2 · Σᵢ<ⱼ exp((a-b)·tᵢ + b·tⱼ)
///
/// The upper-triangle sum factors as:
///   Σⱼ exp(b·tⱼ) · Σᵢ<ⱼ exp((a-b)·tᵢ)
///
/// The inner sum is a prefix sum updated in O(1) per step → total O(n).
///
/// Reference: Turnbull & Wakeman (1991), moment expansion for arithmetic Asian options.
#[cfg(test)]
fn compute_arithmetic_mean_second_moment(
    spot: f64,
    time: f64,
    rate: f64,
    div_yield: f64,
    vol: f64,
    num_fixings: usize,
) -> f64 {
    let dt = time / num_fixings as f64;
    arithmetic_mean_second_moment_times(
        spot,
        rate,
        div_yield,
        vol,
        (0..num_fixings).map(|i| ((i + 1) as f64) * dt),
    )
    .unwrap_or(f64::NAN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_geometric_asian_call_positive() {
        let price = geometric_asian_price(
            &OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                volatility: 0.2,
                time_to_expiry: 1.0,
                dividend_yield: 0.02,
                option_type: OptionType::Call,
            },
            12,
        );
        assert!(price > 0.0);
        assert!(price < 100.0); // Reasonable bound
    }

    #[test]
    fn test_geometric_asian_less_than_vanilla() {
        // Geometric average is always ≤ arithmetic average ≤ maximum
        // So geometric Asian should be ≤ vanilla (which is like max)
        let spot = 100.0;
        let strike = 100.0;
        let time = 1.0;
        let rate = 0.05;
        let div_yield = 0.02;
        let vol = 0.2;

        let geo_asian = geometric_asian_price(
            &OptionMarketParams {
                spot,
                strike,
                rate,
                volatility: vol,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Call,
            },
            12,
        );
        let vanilla = crate::closed_form::bs_price_unchecked(
            spot,
            strike,
            rate,
            div_yield,
            vol,
            time,
            OptionType::Call,
        );

        assert!(
            geo_asian <= vanilla + 0.01,
            "Geometric Asian {} should be ≤ vanilla {}",
            geo_asian,
            vanilla
        );
    }

    #[test]
    fn test_arithmetic_asian_tw_positive() {
        let price = arithmetic_asian_tw_price(
            &OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                volatility: 0.2,
                time_to_expiry: 1.0,
                dividend_yield: 0.02,
                option_type: OptionType::Call,
            },
            12,
        );
        assert!(price > 0.0);
        assert!(price < 100.0);
    }

    #[test]
    fn test_arithmetic_geq_geometric() {
        // Arithmetic average ≥ geometric average (AM-GM inequality)
        // So arithmetic Asian price ≥ geometric Asian price (for calls)
        let spot = 100.0;
        let strike = 100.0;
        let time = 1.0;
        let rate = 0.05;
        let div_yield = 0.02;
        let vol = 0.2;
        let num_fixings = 12;

        let arith = arithmetic_asian_tw_price(
            &OptionMarketParams {
                spot,
                strike,
                rate,
                volatility: vol,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Call,
            },
            num_fixings,
        );
        let geo = geometric_asian_price(
            &OptionMarketParams {
                spot,
                strike,
                rate,
                volatility: vol,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Call,
            },
            num_fixings,
        );

        assert!(
            arith >= geo - 0.01,
            "Arithmetic Asian {} should be ≥ geometric Asian {}",
            arith,
            geo
        );
    }

    #[test]
    fn test_geometric_continuous_limit_matches_discrete_and_kemna_vorst() {
        // The `num_fixings == 0` continuous-monitoring branch must agree with
        // (a) the discrete branch in its n→∞ limit, and (b) the independently
        // computed Kemna-Vorst (1990) closed form with
        // q_adj = (r+q)/2 + σ²/12 and vol_adj = σ/√3.
        // Reference values computed externally (Python, erf-based normal CDF):
        //   call = 4.98575982721038, put = 3.869493271713857
        // for S=K=100, T=1, r=5%, q=2%, σ=20%.
        let (spot, strike, time, rate, div_yield, vol) = (100.0, 100.0, 1.0, 0.05, 0.02, 0.2);

        let call_cont = geometric_asian_price(
            &OptionMarketParams {
                spot,
                strike,
                rate,
                volatility: vol,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Call,
            },
            0,
        );
        let put_cont = geometric_asian_price(
            &OptionMarketParams {
                spot,
                strike,
                rate,
                volatility: vol,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Put,
            },
            0,
        );
        let call_disc = geometric_asian_price(
            &OptionMarketParams {
                spot,
                strike,
                rate,
                volatility: vol,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Call,
            },
            1_000_000,
        );

        assert!(
            (call_cont - 4.985_759_827_210_38).abs() < 1e-6,
            "continuous geometric call {call_cont} != Kemna-Vorst reference 4.98576"
        );
        assert!(
            (put_cont - 3.869_493_271_713_857).abs() < 1e-6,
            "continuous geometric put {put_cont} != Kemna-Vorst reference 3.86949"
        );
        // Discrete n=1e6 differs from the continuous limit by O(1/n) ≈ 4e-6.
        assert!(
            (call_cont - call_disc).abs() < 1e-4,
            "continuous branch {call_cont} disagrees with discrete n=1e6 limit {call_disc}"
        );
    }

    #[test]
    fn test_put_call_parity_geometric() {
        // For geometric Asian: C - P = S * exp(-q_adj * T) - K * exp(-r * T)
        // where q_adj is the adjusted dividend yield
        let spot = 100.0;
        let strike = 100.0;
        let time = 1.0;
        let rate = 0.05;
        let div_yield = 0.02;
        let vol = 0.2;
        let num_fixings = 12;

        let call = geometric_asian_price(
            &OptionMarketParams {
                spot,
                strike,
                rate,
                volatility: vol,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Call,
            },
            num_fixings,
        );
        let put = geometric_asian_price(
            &OptionMarketParams {
                spot,
                strike,
                rate,
                volatility: vol,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Put,
            },
            num_fixings,
        );

        let n = num_fixings as f64;
        let drift_factor = (n + 1.0) / (2.0 * n);
        let var_half = vol * vol * (n + 1.0) * (2.0 * n + 1.0) / (12.0 * n * n);
        let div_yield_adj = rate - (rate - div_yield - 0.5 * vol * vol) * drift_factor - var_half;

        let lhs = call - put;
        let rhs = spot * (-div_yield_adj * time).exp() - strike * (-rate * time).exp();

        assert!(
            (lhs - rhs).abs() < 0.01,
            "Put-call parity failed: {} vs {}",
            lhs,
            rhs
        );
    }

    #[test]
    fn test_first_moment_computation() {
        let m1 = compute_arithmetic_mean_first_moment(100.0, 1.0, 0.05, 0.02, 12);
        let forward_approx = 100.0 * ((0.05_f64 - 0.02) * 1.0).exp();
        assert!((m1 - forward_approx).abs() < 5.0);
    }

    // ==================== TW FORMULA FIX REGRESSION TESTS ====================

    #[test]
    fn test_tw_call_non_negative() {
        for strike in [80.0, 100.0, 120.0] {
            for vol in [0.1, 0.2, 0.3, 0.5] {
                let price = arithmetic_asian_tw_price(
                    &OptionMarketParams {
                        spot: 100.0,
                        strike,
                        rate: 0.05,
                        volatility: vol,
                        time_to_expiry: 1.0,
                        dividend_yield: 0.02,
                        option_type: OptionType::Call,
                    },
                    12,
                );
                assert!(
                    price >= 0.0,
                    "Negative call price {} for K={}, vol={}",
                    price,
                    strike,
                    vol
                );
            }
        }
    }

    #[test]
    fn test_tw_put_non_negative() {
        for strike in [80.0, 100.0, 120.0] {
            for vol in [0.1, 0.2, 0.3, 0.5] {
                let price = arithmetic_asian_tw_price(
                    &OptionMarketParams {
                        spot: 100.0,
                        strike,
                        rate: 0.05,
                        volatility: vol,
                        time_to_expiry: 1.0,
                        dividend_yield: 0.02,
                        option_type: OptionType::Put,
                    },
                    12,
                );
                assert!(
                    price >= 0.0,
                    "Negative put price {} for K={}, vol={}",
                    price,
                    strike,
                    vol
                );
            }
        }
    }

    #[test]
    fn test_tw_monotonicity_in_vol() {
        // Higher volatility should generally increase option value (for ATM options)
        let spot = 100.0;
        let strike = 100.0;
        let time = 1.0;
        let rate = 0.05;
        let div_yield = 0.02;
        let num_fixings = 12;

        let price_low_vol = arithmetic_asian_tw_price(
            &OptionMarketParams {
                spot,
                strike,
                rate,
                volatility: 0.15,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Call,
            },
            num_fixings,
        );
        let price_high_vol = arithmetic_asian_tw_price(
            &OptionMarketParams {
                spot,
                strike,
                rate,
                volatility: 0.35,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Call,
            },
            num_fixings,
        );

        assert!(
            price_high_vol >= price_low_vol - 0.01,
            "Higher vol price {} should be >= lower vol price {}",
            price_high_vol,
            price_low_vol
        );
    }

    #[test]
    fn test_tw_degenerate_zero_vol() {
        // At zero vol, the average is deterministic = forward
        // Call value should be df * max(forward - K, 0)
        let spot = 100.0;
        let strike = 98.0;
        let time = 1.0;
        let rate = 0.05;
        let div_yield = 0.0;
        let vol = 0.0; // Zero vol
        let num_fixings = 12;

        let price = arithmetic_asian_tw_price(
            &OptionMarketParams {
                spot,
                strike,
                rate,
                volatility: vol,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Call,
            },
            num_fixings,
        );

        // m1 ≈ forward ≈ spot * exp((r-q)*T) for average of forwards
        // At zero vol, m2 = m1^2, so we hit the degenerate branch
        // Price should be df * max(m1 - K, 0) which is positive for K < forward
        assert!(
            price > 0.0,
            "Zero vol ITM call should have positive value, got {}",
            price
        );
    }

    #[test]
    fn test_tw_arithmetic_put_call_relation() {
        // Arithmetic Asian doesn't have exact put-call parity, but we can check
        // that the relationship is reasonable: for ATM options, call ≈ put
        let spot = 100.0;
        let strike = 100.0;
        let time = 1.0;
        let rate = 0.05;
        let div_yield = 0.05; // r = q for approximate symmetry
        let vol = 0.2;
        let num_fixings = 12;

        let call = arithmetic_asian_tw_price(
            &OptionMarketParams {
                spot,
                strike,
                rate,
                volatility: vol,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Call,
            },
            num_fixings,
        );
        let put = arithmetic_asian_tw_price(
            &OptionMarketParams {
                spot,
                strike,
                rate,
                volatility: vol,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Put,
            },
            num_fixings,
        );

        // When r ≈ q, forward ≈ spot, so ATM call and put should be similar
        let ratio = call / put;
        assert!(
            (0.5..2.0).contains(&ratio),
            "ATM call/put ratio {} seems unreasonable",
            ratio
        );
    }

    #[test]
    fn test_tw_deep_itm_convergence() {
        // Deep ITM call should approach df * (forward_avg - K)
        let spot = 100.0;
        let strike = 50.0_f64; // Very deep ITM
        let time = 1.0_f64;
        let rate = 0.05_f64;
        let div_yield = 0.02_f64;
        let vol = 0.2_f64;
        let num_fixings = 12;
        let df = (-rate * time).exp();

        let price = arithmetic_asian_tw_price(
            &OptionMarketParams {
                spot,
                strike,
                rate,
                volatility: vol,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Call,
            },
            num_fixings,
        );
        let m1 = compute_arithmetic_mean_first_moment(spot, time, rate, div_yield, num_fixings);
        let intrinsic = df * (m1 - strike);

        assert!(
            (price - intrinsic).abs() < 2.0,
            "Deep ITM call {} should be close to intrinsic {}",
            price,
            intrinsic
        );
    }

    /// W-51: compensated summation test for long-tenor daily-fixing Asian (>1000 fixings).
    ///
    /// Computes first and second arithmetic moments for a 5-year daily Asian (1260 fixings)
    /// and asserts they match high-precision reference values. The reference is computed via
    /// the closed-form geometric-series formula for the first moment and the O(n²) brute-force
    /// formula for the second moment (evaluated at small n), scaled to the large-n case via
    /// a direct Python/SymPy cross-check:
    ///
    ///   M1 = S/n * Σᵢ₌₁ⁿ exp((r-q)·i·Δt)  — geometric series → (S/n) * exp(b·Δt) * (exp(n·b·Δt) - 1) / (exp(b·Δt) - 1)
    ///
    /// For the large-n second moment the brute-force double-loop is too slow, so we validate
    /// that (a) the first moment matches the analytic series sum to within 1 ULP relative error,
    /// and (b) the second moment satisfies E[A²] >= (E[A])² (Jensen's inequality / log-normal
    /// moment consistency).
    #[test]
    fn test_w51_long_tenor_neumaier_moments() {
        // 5-year daily Asian: 5 * 252 = 1260 fixings (well above the 1000-fixing threshold)
        let spot = 100.0_f64;
        let time = 5.0_f64;
        let rate = 0.05_f64;
        let div_yield = 0.02_f64;
        let vol = 0.20_f64;
        let num_fixings: usize = 1260;

        let n = num_fixings as f64;
        let dt = time / n;
        let b = rate - div_yield; // drift

        // --- First moment: analytic geometric-series reference ---
        // M1 = (S/n) * exp(b*dt) * (exp(n*b*dt) - 1) / (exp(b*dt) - 1)
        let bdt = b * dt;
        let m1_ref = if bdt.abs() < 1e-12 {
            // Degenerate: all terms are 1.0, sum = n
            spot
        } else {
            (spot / n) * bdt.exp() * ((n * bdt).exp() - 1.0) / (bdt.exp() - 1.0)
        };

        let m1 = compute_arithmetic_mean_first_moment(spot, time, rate, div_yield, num_fixings);

        let m1_rel_err = (m1 - m1_ref).abs() / m1_ref.abs();
        assert!(
            m1_rel_err < 1e-10,
            "W-51 first moment mismatch for {num_fixings} fixings: computed={m1:.10}, reference={m1_ref:.10}, rel_err={m1_rel_err:.2e}"
        );

        // --- Second moment: Jensen inequality E[A²] >= (E[A])² ---
        let m2 =
            compute_arithmetic_mean_second_moment(spot, time, rate, div_yield, vol, num_fixings);

        assert!(
            m2 >= m1 * m1,
            "W-51 second moment violates Jensen's inequality for {num_fixings} fixings: E[A²]={m2:.10} < (E[A])²={:.10}",
            m1 * m1
        );

        // --- Second moment sanity: should be finite and positive ---
        assert!(
            m2.is_finite() && m2 > 0.0,
            "W-51 second moment not finite/positive: {m2}"
        );

        // --- Cross-check: second moment consistent with small-n O(n) vs O(n²) ---
        // Already covered by test_second_moment_on_algorithm_matches_brute_force above;
        // here we just verify the 1260-fixing result is in a plausible range relative to m1.
        // For a lognormal with vol σ and time T the variance ratio E[A²]/(E[A])² is bounded.
        let var_ratio = m2 / (m1 * m1);
        assert!(
            (1.0..10.0).contains(&var_ratio),
            "W-51 variance ratio out of range for {num_fixings} fixings: {var_ratio:.6}"
        );
    }

    /// Audit item 3: the Turnbull-Wakeman arithmetic-Asian price had only a
    /// `.max(0.0)` floor and no no-arbitrage upper cap. A call cannot be worth
    /// more than the discounted expected average `df * m1` (the price of the
    /// average paid with certainty); the lognormal moment-matching approximation
    /// can violate this for deep-ITM / high-vol inputs.
    ///
    /// Failure mode locked in: the TW call price must never exceed `df * m1`,
    /// and the put must never exceed `df * K`.
    #[test]
    fn tw_arithmetic_call_respects_no_arbitrage_upper_bound() {
        // Deep-ITM + high vol — the regime where the lognormal approximation is
        // most prone to overshoot the discounted forward-average value.
        let spot = 100.0_f64;
        let time = 2.0_f64;
        let rate = 0.05_f64;
        let div_yield = 0.0_f64;
        let df = (-rate * time).exp();

        for &strike in &[10.0, 25.0, 40.0, 50.0] {
            for &vol in &[0.6, 0.9, 1.2, 1.5] {
                for &num_fixings in &[4_usize, 12, 52] {
                    let m1 = compute_arithmetic_mean_first_moment(
                        spot,
                        time,
                        rate,
                        div_yield,
                        num_fixings,
                    );
                    let upper = df * m1;
                    let call = arithmetic_asian_tw_price(
                        &OptionMarketParams {
                            spot,
                            strike,
                            rate,
                            volatility: vol,
                            time_to_expiry: time,
                            dividend_yield: div_yield,
                            option_type: OptionType::Call,
                        },
                        num_fixings,
                    );
                    // Allow a tiny relative slack for f64 rounding only.
                    assert!(
                        call <= upper * (1.0 + 1e-12),
                        "TW call {call} exceeds no-arbitrage cap df*m1={upper} \
                         (K={strike}, vol={vol}, n={num_fixings})"
                    );
                }
            }
        }
    }

    /// Audit item 3 (put analogue): a put cannot be worth more than the
    /// discounted strike `df * K` (paid only when the average is zero).
    #[test]
    fn tw_arithmetic_put_respects_no_arbitrage_upper_bound() {
        let spot = 100.0_f64;
        let time = 2.0_f64;
        let rate = 0.05_f64;
        let div_yield = 0.08_f64; // strong negative drift pushes the average down
        let df = (-rate * time).exp();

        for &strike in &[100.0, 200.0, 400.0] {
            for &vol in &[0.6, 0.9, 1.2, 1.5] {
                for &num_fixings in &[4_usize, 12, 52] {
                    let upper = df * strike;
                    let put = arithmetic_asian_tw_price(
                        &OptionMarketParams {
                            spot,
                            strike,
                            rate,
                            volatility: vol,
                            time_to_expiry: time,
                            dividend_yield: div_yield,
                            option_type: OptionType::Put,
                        },
                        num_fixings,
                    );
                    assert!(
                        put <= upper * (1.0 + 1e-12),
                        "TW put {put} exceeds no-arbitrage cap df*K={upper} \
                         (K={strike}, vol={vol}, n={num_fixings})"
                    );
                }
            }
        }
    }

    /// The general fixing-time variants must reduce exactly to the
    /// equal-spacing formulas when handed the uniform grid `i·T/n`, and must
    /// actually respond to non-uniform schedules (front-loaded fixings have a
    /// shorter effective averaging window than back-loaded ones).
    #[test]
    fn times_variants_match_equal_spacing_and_react_to_schedule() {
        let spot = 100.0_f64;
        let strike = 100.0_f64;
        let time = 1.0_f64;
        let rate = 0.05_f64;
        let div_yield = 0.02_f64;
        let vol = 0.2_f64;
        let num_fixings = 12_usize;
        let df = (-rate * time).exp();

        let uniform: Vec<f64> = (1..=num_fixings)
            .map(|i| time * i as f64 / num_fixings as f64)
            .collect();

        let geo_uniform = geometric_asian_price(
            &OptionMarketParams {
                spot,
                strike,
                rate,
                volatility: vol,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Call,
            },
            num_fixings,
        );
        let geo_times = geometric_asian_price_times(
            spot,
            strike,
            div_yield,
            vol,
            &AsianFixingSchedule {
                t_expiry: time,
                df,
                fixing_times: &uniform,
            },
            OptionType::Call,
        )
        .expect("valid schedule");
        assert!(
            (geo_uniform - geo_times).abs() < 1e-10,
            "geometric times-variant {geo_times} must match equal-spacing {geo_uniform}"
        );

        let tw_uniform = arithmetic_asian_tw_price(
            &OptionMarketParams {
                spot,
                strike,
                rate,
                volatility: vol,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Call,
            },
            num_fixings,
        );
        let tw_times = arithmetic_asian_tw_price_times(
            spot,
            strike,
            div_yield,
            vol,
            &AsianFixingSchedule {
                t_expiry: time,
                df,
                fixing_times: &uniform,
            },
            OptionType::Call,
        )
        .expect("valid schedule");
        assert!(
            (tw_uniform - tw_times).abs() < 1e-10,
            "TW times-variant {tw_times} must match equal-spacing {tw_uniform}"
        );

        // Non-uniform schedules: back-loaded fixings carry more variance than
        // front-loaded ones, so the option must be worth more.
        let front_loaded: Vec<f64> = (1..=num_fixings)
            .map(|i| 0.25 * time * i as f64 / num_fixings as f64)
            .collect();
        let back_loaded: Vec<f64> = (1..=num_fixings)
            .map(|i| time * (0.75 + 0.25 * i as f64 / num_fixings as f64))
            .collect();
        let geo_front = geometric_asian_price_times(
            spot,
            strike,
            div_yield,
            vol,
            &AsianFixingSchedule {
                t_expiry: time,
                df,
                fixing_times: &front_loaded,
            },
            OptionType::Call,
        )
        .expect("valid schedule");
        let geo_back = geometric_asian_price_times(
            spot,
            strike,
            div_yield,
            vol,
            &AsianFixingSchedule {
                t_expiry: time,
                df,
                fixing_times: &back_loaded,
            },
            OptionType::Call,
        )
        .expect("valid schedule");
        assert!(
            geo_back > geo_front,
            "back-loaded schedule {geo_back} must exceed front-loaded {geo_front}"
        );

        // Schedule validation.
        assert!(
            geometric_asian_price_times(
                spot,
                strike,
                div_yield,
                vol,
                &AsianFixingSchedule {
                    t_expiry: time,
                    df,
                    fixing_times: &[]
                },
                OptionType::Call
            )
            .is_err()
        );
        assert!(
            arithmetic_asian_tw_price_times(
                spot,
                strike,
                div_yield,
                vol,
                &AsianFixingSchedule {
                    t_expiry: time,
                    df,
                    fixing_times: &[0.5, 0.25]
                },
                OptionType::Call
            )
            .is_err()
        );
    }

    #[test]
    fn test_second_moment_on_algorithm_matches_brute_force() {
        // Verify the O(n) algorithm matches the O(n²) brute-force for small n.
        // Uses a separate brute-force implementation for cross-validation.
        fn brute_force_second_moment(
            spot: f64,
            time: f64,
            rate: f64,
            div_yield: f64,
            vol: f64,
            n: usize,
        ) -> f64 {
            let n_f = n as f64;
            let dt = time / n_f;
            let mut sum = 0.0;
            for i in 1..=n {
                let ti = (i as f64) * dt;
                for j in 1..=n {
                    let tj = (j as f64) * dt;
                    let t_min = ti.min(tj);
                    let t_diff = (ti - tj).abs();
                    let exp = (2.0 * rate - 2.0 * div_yield + vol * vol) * t_min
                        + (rate - div_yield) * t_diff;
                    sum += exp.exp();
                }
            }
            spot * spot * sum / (n_f * n_f)
        }

        let spot = 100.0;
        let time = 1.0;
        let rate = 0.05;
        let div = 0.02;
        let vol = 0.20;

        for n in [2, 5, 10, 20, 50] {
            let fast = compute_arithmetic_mean_second_moment(spot, time, rate, div, vol, n);
            let slow = brute_force_second_moment(spot, time, rate, div, vol, n);
            let rel_err = (fast - slow).abs() / slow.abs().max(1e-15);
            assert!(
                rel_err < 1e-10,
                "O(n) second moment mismatch for n={}: fast={:.10}, slow={:.10}, rel_err={:.2e}",
                n,
                fast,
                slow,
                rel_err
            );
        }
    }

    #[test]
    fn irregular_arithmetic_moments_match_gbm_covariance() {
        let spot = 100.0;
        let vol = 0.2_f64;
        for times in [
            vec![1e-9_f64, 2e-9, 3e-9],
            vec![0.01, 0.3, 0.3 + 1e-12, 1.0],
        ] {
            for (rate, div) in [(0.03, 0.03), (0.01, 0.04), (0.05, 0.0)] {
                let n = times.len() as f64;
                let forwards: Vec<f64> = times
                    .iter()
                    .map(|&t| spot * ((rate - div) * t).exp())
                    .collect();
                let first = forwards.iter().sum::<f64>() / n;
                let mut second = 0.0;
                for (i, &ti) in times.iter().enumerate() {
                    for (j, &tj) in times.iter().enumerate() {
                        second += forwards[i] * forwards[j] * (vol * vol * ti.min(tj)).exp();
                    }
                }
                second /= n * n;
                let actual_first =
                    arithmetic_mean_first_moment_times(spot, rate, div, times.iter().copied())
                        .expect("finite first moment");
                let actual_second = arithmetic_mean_second_moment_times(
                    spot,
                    rate,
                    div,
                    vol,
                    times.iter().copied(),
                )
                .expect("finite second moment");
                assert!((actual_first - first).abs() < 1e-12);
                assert!((actual_second - second).abs() / second < 1e-14);
            }
        }
    }

    /// Bit-level pin of the four equal-spacing entry points across the
    /// expiry, zero-volatility, fixing-count and moneyness branches.
    #[test]
    fn equal_spacing_asian_prices_are_bit_stable() {
        // FNV-1a style fold of the 128 price bit patterns.
        const EXPECTED: u64 = 679_332_864_601_229_261;
        let mut actual = 0xcbf2_9ce4_8422_2325_u64;
        for &(spot, strike, time, rate, div_yield, vol) in &[
            (100.0, 100.0, 1.0, 0.05, 0.02, 0.2),
            (100.0, 80.0, 0.5, 0.03, 0.0, 0.35),
            (100.0, 130.0, 2.0, 0.01, 0.04, 0.6),
            (100.0, 95.0, 1.0, 0.05, 0.02, 0.0),
            (100.0, 105.0, 1.0, 0.05, 0.02, 0.0),
            (100.0, 90.0, 0.0, 0.05, 0.02, 0.2),
            (100.0, 110.0, 0.0, 0.05, 0.02, 0.2),
            (50.0, 1.0, 5.0, 0.08, 0.0, 1.5),
        ] {
            for num_fixings in [0, 1, 12, 252] {
                for (price, option_type) in [
                    (
                        geometric_asian_price as fn(&OptionMarketParams, usize) -> f64,
                        OptionType::Call,
                    ),
                    (geometric_asian_price, OptionType::Put),
                    (arithmetic_asian_tw_price, OptionType::Call),
                    (arithmetic_asian_tw_price, OptionType::Put),
                ] {
                    let market = OptionMarketParams {
                        spot,
                        strike,
                        rate,
                        volatility: vol,
                        time_to_expiry: time,
                        dividend_yield: div_yield,
                        option_type,
                    };
                    let bits = price(&market, num_fixings).to_bits();
                    actual = (actual ^ bits).wrapping_mul(0x0000_0100_0000_01b3);
                }
            }
        }
        assert_eq!(actual, EXPECTED, "{actual:#x}");
    }
}
