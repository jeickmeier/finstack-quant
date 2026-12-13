//! Analytical pricing formulas for lookback options.
//!
//! This module provides closed-form solutions for lookback options with continuous monitoring
//! under the Black-Scholes framework.
//!
//! The scalar formulas return NaN for a non-finite input or an undefined Gaussian term.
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
//! # References
//!
//! - Conze, A., & Viswanathan, R. (1991), "Path Dependent Options: The Case of Lookback Options" `docs/REFERENCES.md#conze-viswanathan-1991`
//! - Cheuk, T. H. F., & Vorst, T. C. F. (1997), "Lookback Options and Binomial Trees"
//! - Haug, E. G. (2007), "The Complete Guide to Option Pricing Formulas", Chapter 6 `docs/REFERENCES.md#haug-2007-option-formulas`
//! - Goldman, Sosin & Gatto (1979), "Path Dependent Options: Buy at the Low, Sell at the High" `docs/REFERENCES.md#goldman-sosin-gatto-1979`
//!
//! # Types
//!
//! - **Fixed strike lookback**: Strike is fixed, payoff depends on max/min of path
//!   - Call: max(S_max - K, 0)
//!   - Put: max(K - S_min, 0)
//! - **Floating strike lookback**: Strike floats with path extremum
//!   - Call: S_T - S_min
//!   - Put: S_max - S_T
//!
//! # Implementation Notes
//!
//! The formulas handle the special case where r = q (rate equals dividend yield) using
//! L'Hôpital's rule limiting forms to avoid division by zero.

use crate::gaussian::{log_norm_cdf_or_nan, norm_cdf_or_nan, norm_pdf_or_nan};
#[cfg(test)]
use finstack_quant_core::math::special_functions::norm_cdf;

use super::black::{deterministic_price, mills_quotient, shifted_log_moneyness};
use super::bs_price_unchecked;
use crate::types::OptionType;

/// Reflection premium on a maximum (call) or minimum (put) threshold.
/// With d the oriented zero-carry d1 and h the drift in standard deviations,
/// the normalized reflection is [Φ(d+h) − exp(−2hd) Φ(d−h)] / (2h).
fn reflection(
    spot: f64,
    threshold: f64,
    time: f64,
    rate: f64,
    div_yield: f64,
    vol: f64,
    side: OptionType,
) -> f64 {
    let sign = if side == OptionType::Call { 1.0 } else { -1.0 };
    let sd = vol * time.sqrt();
    let d = sign * (shifted_log_moneyness(spot, threshold, 0.0) / sd + 0.5 * sd);
    let carry = rate - div_yield;
    let h = sign * carry * time.sqrt() / vol;
    let scale = spot * (-div_yield * time).exp() * sd;
    if d + h.abs() <= -4.0 {
        // The exponential cancels the reflected density exactly.
        return scale * norm_pdf_or_nan(d + h) * mills_quotient(-d - h, -d + h);
    }
    if carry == 0.0 {
        return scale * (norm_pdf_or_nan(d) + d * norm_cdf_or_nan(d));
    }
    if h.abs() * (1.0 + d.abs()) < 1e-3 {
        // Integrate the density over [d-h,d+h] before dividing by 2h.
        // The even expansion retains all terms through order h².
        let average = norm_pdf_or_nan(d) * (1.0 + (d * d - 1.0) * h * h / 6.0);
        let power = -2.0 * h * d;
        let relative = if power == 0.0 {
            1.0
        } else {
            power.exp_m1() / power
        };
        return scale * (average + d * relative * norm_cdf_or_nan(d - h));
    }
    let direct = log_norm_cdf_or_nan(d + h);
    let reflected = -2.0 * h * d + log_norm_cdf_or_nan(d - h);
    let difference = if h > 0.0 {
        direct.exp() * -(reflected - direct).exp_m1()
    } else {
        reflected.exp() * (direct - reflected).exp_m1()
    };
    scale * (difference / (2.0 * h))
}

/// Price a fixed-strike lookback call option (continuous monitoring).
///
/// # Arguments
///
/// * `spot` - Current underlying spot price in the option's price units.
/// * `strike` - Fixed exercise price in the same units as `spot`.
/// * `time` - Remaining time to maturity in years.
/// * `rate` - Continuously compounded domestic risk-free rate as a decimal.
/// * `div_yield` - Continuously compounded dividend yield or foreign-rate
///   carry as a decimal.
/// * `vol` - Annualized lognormal volatility as a decimal.
/// * `spot_max` - Highest observed underlying spot including the current
///   observation, in the same units as `spot`.
///
/// # Returns
///
/// Option price
///
/// # Formula (Conze & Viswanathan, 1991; Haug, 2007 Chapter 6)
///
/// Let H = max(K, M), where M is the observed maximum. The payoff is
/// `(M - K).max(0) + (future_max - H).max(0)`. Price the locked-in first
/// term at the risk-free discount factor and the second using the
/// continuous-maximum formula at threshold H.
pub fn fixed_strike_lookback_call(
    spot: f64,
    strike: f64,
    time: f64,
    rate: f64,
    div_yield: f64,
    vol: f64,
    spot_max: f64,
) -> f64 {
    if !spot.is_finite()
        || !strike.is_finite()
        || !time.is_finite()
        || !rate.is_finite()
        || !div_yield.is_finite()
        || !vol.is_finite()
        || !spot_max.is_finite()
    {
        return f64::NAN;
    }

    let s_max = spot_max.max(spot); // Ensure S_max ≥ S
    if time <= 0.0 {
        return (s_max - strike).max(0.0);
    }
    let locked = s_max - strike;
    let intrinsic_pv = if locked > 0.0 {
        locked * (-rate * time).exp()
    } else {
        0.0
    };
    let strike = strike.max(s_max);
    if vol <= 0.0 {
        return intrinsic_pv
            + deterministic_price(spot, strike, rate, div_yield, time, OptionType::Call);
    }
    let vanilla = bs_price_unchecked(spot, strike, rate, div_yield, vol, time, OptionType::Call);
    let extra = reflection(spot, strike, time, rate, div_yield, vol, OptionType::Call);
    intrinsic_pv + vanilla + extra
}

/// Price a fixed-strike lookback put option (continuous monitoring).
///
/// # Arguments
///
/// * `spot` - Current underlying spot price in the option's price units.
/// * `strike` - Fixed exercise price in the same units as `spot`.
/// * `time` - Remaining time to maturity in years.
/// * `rate` - Continuously compounded domestic risk-free rate as a decimal.
/// * `div_yield` - Continuously compounded dividend yield or foreign-rate
///   carry as a decimal.
/// * `vol` - Annualized lognormal volatility as a decimal.
/// * `spot_min` - Lowest observed underlying spot including the current
///   observation, in the same units as `spot`.
///
/// # Returns
///
/// Option price
///
/// # Formula (Conze & Viswanathan, 1991; Haug, 2007 Chapter 6)
///
/// Let H = min(K, m), where m is the observed minimum. The payoff is
/// `(K - m).max(0) + (H - future_min).max(0)`. Price the locked-in first
/// term at the risk-free discount factor and the second using the
/// continuous-minimum formula at threshold H.
pub fn fixed_strike_lookback_put(
    spot: f64,
    strike: f64,
    time: f64,
    rate: f64,
    div_yield: f64,
    vol: f64,
    spot_min: f64,
) -> f64 {
    if !spot.is_finite()
        || !strike.is_finite()
        || !time.is_finite()
        || !rate.is_finite()
        || !div_yield.is_finite()
        || !vol.is_finite()
        || !spot_min.is_finite()
    {
        return f64::NAN;
    }

    let s_min = spot_min.min(spot); // Ensure S_min ≤ S
    if time <= 0.0 {
        return (strike - s_min).max(0.0);
    }
    let locked = strike - s_min;
    let intrinsic_pv = if locked > 0.0 {
        locked * (-rate * time).exp()
    } else {
        0.0
    };
    let strike = strike.min(s_min);
    if vol <= 0.0 {
        return intrinsic_pv
            + deterministic_price(spot, strike, rate, div_yield, time, OptionType::Put);
    }
    let vanilla = bs_price_unchecked(spot, strike, rate, div_yield, vol, time, OptionType::Put);
    let extra = reflection(spot, strike, time, rate, div_yield, vol, OptionType::Put);
    intrinsic_pv + vanilla + extra
}

/// Price a floating-strike lookback call option (continuous monitoring).
///
/// Payoff: S_T - S_min
///
/// # Arguments
///
/// * `spot` - Current underlying spot price in the option's price units.
/// * `time` - Remaining time to maturity in years.
/// * `rate` - Continuously compounded domestic risk-free rate as a decimal.
/// * `div_yield` - Continuously compounded dividend yield or foreign-rate
///   carry as a decimal.
/// * `vol` - Annualized lognormal volatility as a decimal.
/// * `spot_min` - Lowest observed underlying spot including the current
///   observation, in the same units as `spot`.
///
/// # Returns
///
/// Option price
///
/// # Formula (Goldman, Sosin & Gatto, 1979; Haug, 2007)
///
/// ```text
/// C_float = S·e^(-qT)·N(a1) - S_min·e^(-rT)·N(a1 - σ√T)
///         + S·e^(-rT)·(σ²/(2b))·[(S/S_min)^(-2b/σ²)·N(-a3) - e^(bT)·N(-a1)]
/// ```
///
/// where b = r - q and:
/// ```text
/// a1 = [ln(S/S_min) + (b + σ²/2)T] / (σ√T)
/// a3 = a1 - 2b√T/σ
/// ```
///
/// When r = q, uses the limiting form to avoid division by zero.
pub fn floating_strike_lookback_call(
    spot: f64,
    time: f64,
    rate: f64,
    div_yield: f64,
    vol: f64,
    spot_min: f64,
) -> f64 {
    if !spot.is_finite()
        || !time.is_finite()
        || !rate.is_finite()
        || !div_yield.is_finite()
        || !vol.is_finite()
        || !spot_min.is_finite()
    {
        return f64::NAN;
    }

    let s_min = spot_min.min(spot);
    if time <= 0.0 {
        return (spot - s_min).max(0.0);
    }
    if vol <= 0.0 {
        return deterministic_price(spot, s_min, rate, div_yield, time, OptionType::Call);
    }

    let vanilla = bs_price_unchecked(spot, s_min, rate, div_yield, vol, time, OptionType::Call);
    vanilla + reflection(spot, s_min, time, rate, div_yield, vol, OptionType::Put)
}

/// Price a floating-strike lookback put option (continuous monitoring).
///
/// Payoff: S_max - S_T
///
/// # Arguments
///
/// * `spot` - Current underlying spot price in the option's price units.
/// * `time` - Remaining time to maturity in years.
/// * `rate` - Continuously compounded domestic risk-free rate as a decimal.
/// * `div_yield` - Continuously compounded dividend yield or foreign-rate
///   carry as a decimal.
/// * `vol` - Annualized lognormal volatility as a decimal.
/// * `spot_max` - Highest observed underlying spot including the current
///   observation, in the same units as `spot`.
///
/// # Returns
///
/// Option price
///
/// # Payoff identity
///
/// With observed maximum M (including spot), the future maximum satisfies
/// `max(M, future_max) - S_T = (future_max - M).max(0) + M - S_T`.
/// Thus the price is a fixed-strike lookback call struck at M plus
/// `M exp(-r T) - S exp(-q T)`. The fixed-strike formula also supplies
/// the continuous zero-carry limit when r = q. Put-call parity combines the
/// vanilla call and forward legs into a put before adding the reflection.
pub fn floating_strike_lookback_put(
    spot: f64,
    time: f64,
    rate: f64,
    div_yield: f64,
    vol: f64,
    spot_max: f64,
) -> f64 {
    if !spot.is_finite()
        || !time.is_finite()
        || !rate.is_finite()
        || !div_yield.is_finite()
        || !vol.is_finite()
        || !spot_max.is_finite()
    {
        return f64::NAN;
    }

    let s_max = spot_max.max(spot);
    if time <= 0.0 {
        return (s_max - spot).max(0.0);
    }
    if vol <= 0.0 {
        return deterministic_price(spot, s_max, rate, div_yield, time, OptionType::Put);
    }

    let vanilla = bs_price_unchecked(spot, s_max, rate, div_yield, vol, time, OptionType::Put);
    vanilla + reflection(spot, s_max, time, rate, div_yield, vol, OptionType::Call)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_volatility_with_carry_preserves_locked_in_lookback_payoffs() {
        // These nonzero-carry reflection powers exceed exp(1,000). Their
        // Gaussian tails offset them, and the historical extrema still lock
        // in value. Testing only r = q does not exercise the reflection terms.
        for vol in [0.003, 0.001, 1e-5] {
            let positive_df = (-0.05_f64).exp();
            let negative_df = 0.05_f64.exp();
            let prices_and_limits = [
                (
                    fixed_strike_lookback_call(100.0, 90.0, 1.0, 0.05, 0.0, vol, 110.0),
                    20.0 * positive_df,
                ),
                (
                    fixed_strike_lookback_put(100.0, 110.0, 1.0, -0.05, 0.0, vol, 90.0),
                    20.0 * negative_df,
                ),
                (
                    floating_strike_lookback_call(100.0, 1.0, -0.05, 0.0, vol, 90.0),
                    100.0 - 90.0 * negative_df,
                ),
                (
                    floating_strike_lookback_put(100.0, 1.0, 0.05, 0.0, vol, 110.0),
                    110.0 * positive_df - 100.0,
                ),
            ];
            for (actual, expected) in prices_and_limits {
                assert!(actual.is_finite());
                assert!(
                    (actual - expected).abs() < 1e-10,
                    "vol={vol}: price {actual} must preserve locked-in value {expected}"
                );
            }
        }
    }

    #[test]
    fn test_fixed_strike_lookback_call_positive() {
        let price = fixed_strike_lookback_call(100.0, 100.0, 1.0, 0.05, 0.02, 0.2, 100.0);
        assert!(price > 0.0);
        assert!(price < 150.0);
    }

    #[test]
    fn test_fixed_strike_lookback_put_positive() {
        let price = fixed_strike_lookback_put(100.0, 100.0, 1.0, 0.05, 0.02, 0.2, 100.0);
        assert!(price > 0.0);
        assert!(price < 150.0);
    }

    #[test]
    fn test_floating_strike_lookback_call_positive() {
        let price = floating_strike_lookback_call(100.0, 1.0, 0.05, 0.02, 0.2, 95.0);
        assert!(price > 5.0); // At least intrinsic value
        assert!(price < 150.0);
    }

    #[test]
    fn test_floating_strike_lookback_put_positive() {
        let price = floating_strike_lookback_put(100.0, 1.0, 0.05, 0.02, 0.2, 105.0);
        assert!(price > 5.0); // At least intrinsic value
        assert!(price < 150.0);
    }

    #[test]
    fn test_floating_intrinsic_value() {
        let spot = 100.0;
        let s_min = 95.0;

        let call = floating_strike_lookback_call(spot, 0.0, 0.05, 0.02, 0.2, s_min);
        assert!((call - (spot - s_min)).abs() < 0.01);
    }

    #[test]
    fn test_fixed_intrinsic_value() {
        let spot = 100.0;
        let strike = 95.0;
        let s_max = 110.0;

        let call = fixed_strike_lookback_call(spot, strike, 0.0, 0.05, 0.02, 0.2, s_max);
        assert!((call - (s_max - strike)).abs() < 0.01);
    }

    #[test]
    fn test_lookback_geq_vanilla() {
        // Fixed-strike lookback should be worth at least as much as vanilla
        // because it has the optionality of the maximum/minimum
        let spot = 100.0;
        let strike = 100.0;
        let time = 1.0;
        let rate = 0.05;
        let div_yield = 0.02;
        let vol = 0.2;

        let lookback = fixed_strike_lookback_call(spot, strike, time, rate, div_yield, vol, spot);

        let sqrt_t = time.sqrt();
        let d1 =
            ((spot / strike).ln() + (rate - div_yield + 0.5 * vol * vol) * time) / (vol * sqrt_t);
        let d2 = d1 - vol * sqrt_t;
        let vanilla =
            spot * (-div_yield * time).exp() * norm_cdf(d1).expect("valid Gaussian variate")
                - strike * (-rate * time).exp() * norm_cdf(d2).expect("valid Gaussian variate");

        assert!(
            lookback >= vanilla - 0.01,
            "Lookback {} should be ≥ vanilla {}",
            lookback,
            vanilla
        );
    }

    // ==================== R = Q EDGE CASE TESTS ====================

    #[test]
    fn test_floating_call_r_equals_q() {
        let spot = 100.0;
        let s_min = 95.0;
        let time = 1.0;
        let rate = 0.05;
        let div_yield = 0.05; // r = q
        let vol = 0.2;

        let price = floating_strike_lookback_call(spot, time, rate, div_yield, vol, s_min);

        assert!(price.is_finite(), "Price should be finite when r = q");
        assert!(price > 0.0, "Price should be positive");
        assert!(
            price >= (spot - s_min),
            "Price {} should be >= intrinsic {}",
            price,
            spot - s_min
        );
    }

    #[test]
    fn test_floating_put_r_equals_q() {
        let spot = 100.0;
        let s_max = 105.0;
        let time = 1.0;
        let rate = 0.05;
        let div_yield = 0.05; // r = q
        let vol = 0.2;

        let price = floating_strike_lookback_put(spot, time, rate, div_yield, vol, s_max);

        assert!(price.is_finite(), "Price should be finite when r = q");
        assert!(price > 0.0, "Price should be positive");
        assert!(
            price >= (s_max - spot),
            "Price {} should be >= intrinsic {}",
            price,
            s_max - spot
        );
    }

    #[test]
    fn test_fixed_call_r_equals_q() {
        let spot = 100.0;
        let strike = 100.0;
        let s_max = 100.0;
        let time = 1.0;
        let rate = 0.05;
        let div_yield = 0.05; // r = q
        let vol = 0.2;

        let price = fixed_strike_lookback_call(spot, strike, time, rate, div_yield, vol, s_max);

        assert!(price.is_finite(), "Price should be finite when r = q");
        assert!(price > 0.0, "Price should be positive");
    }

    #[test]
    fn test_fixed_put_r_equals_q() {
        let spot = 100.0;
        let strike = 100.0;
        let s_min = 100.0;
        let time = 1.0;
        let rate = 0.05;
        let div_yield = 0.05; // r = q
        let vol = 0.2;

        let price = fixed_strike_lookback_put(spot, strike, time, rate, div_yield, vol, s_min);

        assert!(price.is_finite(), "Price should be finite when r = q");
        assert!(price > 0.0, "Price should be positive");
    }

    #[test]
    fn test_r_equals_q_continuity() {
        // Prices should be continuous as r approaches q.
        let spot = 100.0;
        let s_min = 95.0;
        let time = 1.0;
        let vol = 0.2;
        let q = 0.05;

        let price_at_q = floating_strike_lookback_call(spot, time, q, q, vol, s_min);
        let price_near_q = floating_strike_lookback_call(spot, time, q + 0.02, q, vol, s_min);

        let diff = (price_at_q - price_near_q).abs();
        // The lookback premium component varies with drift (r-q), so a 2% drift
        // difference (0.02) can produce noticeable price changes. Accept up to
        // 50% relative difference for this edge case.
        let rel_diff = diff / price_at_q;
        assert!(
            rel_diff < 0.5,
            "Prices should be continuous near r=q: at_q={}, near_q={}, rel_diff={:.1}%",
            price_at_q,
            price_near_q,
            rel_diff * 100.0
        );
    }

    // ==================== SEASONED OPTION TESTS ====================

    #[test]
    fn test_fixed_call_seasoned_itm() {
        // Seasoned call where max > strike (in-the-money from observed max)
        let spot = 100.0;
        let strike = 95.0;
        let s_max = 110.0; // Already observed max above strike
        let time = 0.5;
        let rate = 0.05;
        let div_yield = 0.02;
        let vol = 0.2;

        let price = fixed_strike_lookback_call(spot, strike, time, rate, div_yield, vol, s_max);
        let intrinsic = s_max - strike;
        let intrinsic_pv = intrinsic * (-rate * time).exp();

        assert!(
            price >= intrinsic_pv - 0.01,
            "Seasoned ITM lookback call {} should be >= PV of intrinsic {}",
            price,
            intrinsic_pv
        );
    }

    #[test]
    fn test_fixed_call_seasoned_otm() {
        // Seasoned call where max < strike (out-of-the-money from observed max)
        let spot = 100.0;
        let strike = 120.0;
        let s_max = 105.0; // Max below strike
        let time = 0.5;
        let rate = 0.05;
        let div_yield = 0.02;
        let vol = 0.2;

        let price = fixed_strike_lookback_call(spot, strike, time, rate, div_yield, vol, s_max);

        assert!(
            price >= 0.0,
            "OTM seasoned lookback call should be non-negative"
        );
        assert!(
            price < 50.0,
            "OTM seasoned lookback call should be reasonable"
        );
    }

    #[test]
    fn test_fixed_put_seasoned_itm() {
        // Seasoned put where min < strike (in-the-money from observed min)
        let spot = 100.0;
        let strike = 105.0;
        let s_min = 90.0; // Already observed min below strike
        let time = 0.5;
        let rate = 0.05;
        let div_yield = 0.02;
        let vol = 0.2;

        let price = fixed_strike_lookback_put(spot, strike, time, rate, div_yield, vol, s_min);
        let intrinsic = strike - s_min;
        let intrinsic_pv = intrinsic * (-rate * time).exp();

        assert!(
            price >= intrinsic_pv - 0.01,
            "Seasoned ITM lookback put {} should be >= PV of intrinsic {}",
            price,
            intrinsic_pv
        );
    }

    #[test]
    fn test_r_eq_q_limiting_branch_matches_general_formula() {
        // Both sides of the exact zero-carry limit should agree for a small
        // perturbation at ordinary volatility.
        let spot = 100.0_f64;
        let s_min = 95.0_f64;
        let s_max = 105.0_f64;
        let time = 1.0_f64;
        let vol = 0.2_f64;
        let q = 0.05_f64;

        // --- Floating-strike lookback CALL ---
        let call_limit = floating_strike_lookback_call(spot, time, q, q, vol, s_min);
        let r_outside = q + 2e-7;
        let call_general = floating_strike_lookback_call(spot, time, r_outside, q, vol, s_min);

        let rel_diff_call = (call_limit - call_general).abs() / call_general.abs().max(1e-10);
        assert!(
            rel_diff_call < 1e-4,
            "Floating-strike call: limiting form {call_limit:.6} vs general {call_general:.6}, \
             rel_diff={rel_diff_call:.2e} (must be < 1e-4)"
        );

        // --- Floating-strike lookback PUT ---
        let put_limit = floating_strike_lookback_put(spot, time, q, q, vol, s_max);
        let put_general = floating_strike_lookback_put(spot, time, r_outside, q, vol, s_max);

        let rel_diff_put = (put_limit - put_general).abs() / put_general.abs().max(1e-10);
        assert!(
            rel_diff_put < 1e-4,
            "Floating-strike put: limiting form {put_limit:.6} vs general {put_general:.6}, \
             rel_diff={rel_diff_put:.2e} (must be < 1e-4)"
        );
    }

    #[test]
    fn reflection_transition_varies_with_standardized_carry() {
        for vol in [0.2, 1e-4, 2.0_f64.powi(-24)] {
            let transition = 1e-3 * vol / (1.0 + 0.5 * vol);
            for carry in [-transition, transition] {
                let premium = |b| floating_strike_lookback_put(100.0, 1.0, b, 0.0, vol, 100.0);
                let below = premium(carry * (1.0 - 1e-8));
                let above = premium(carry * (1.0 + 1e-8));
                assert!((above / below - 1.0).abs() < 1e-9);
            }
        }
    }

    /// The exact Conze-Viswanathan OTM fixed-strike lookback (observed extremum
    /// has not crossed the strike) must match a path Monte Carlo of the
    /// continuous-extremum payoff, validating the closed form that replaced the
    /// previous floating-strike approximation. Discrete monitoring slightly
    /// underestimates the continuous max/min, so MC sits just below the analytic.
    #[test]
    fn fixed_strike_lookback_otm_matches_monte_carlo() {
        let (time, r, q, vol) = (1.0_f64, 0.05_f64, 0.0_f64, 0.20_f64);
        let n_paths = 12_000usize;
        let n_steps = 500usize;
        let dt = time / n_steps as f64;
        let drift = (r - q - 0.5 * vol * vol) * dt;
        let diff = vol * dt.sqrt();
        let df = (-r * time).exp();

        // Broadie-Glasserman-Kou (1997) continuity correction: discrete monitoring
        // underestimates the continuous extremum by ≈ exp(±β·σ·√dt) in level
        // (β = −ζ(1/2)/√(2π) ≈ 0.5826). Applying it lets the discrete-path MC
        // match the continuous-monitoring closed form tightly.
        let corr = (crate::monte_carlo::payoff::barrier::GOBET_MIRI_BETA * vol * dt.sqrt()).exp();
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        // Deterministic GBM MC from `spot`, returning discounted E[payoff(run_max, run_min)].
        let mut mc = |spot: f64, payoff: &dyn Fn(f64, f64) -> f64| -> f64 {
            let mut next_unit = || {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                ((state >> 12) as f64 + 0.5) / (1u64 << 52) as f64
            };
            let mut sum = 0.0;
            for _ in 0..n_paths {
                let mut s = spot;
                let (mut run_max, mut run_min) = (spot, spot);
                for _ in 0..n_steps {
                    let u1 = next_unit();
                    let u2 = next_unit();
                    let z = (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos();
                    s *= (drift + diff * z).exp();
                    run_max = run_max.max(s);
                    run_min = run_min.min(s);
                }
                sum += payoff(run_max * corr, run_min / corr);
            }
            df * sum / n_paths as f64
        };

        // OTM call: observed max = spot (95) < strike (100).
        let mc_call = mc(95.0, &|run_max, _| (run_max - 100.0).max(0.0));
        let analytic_call = fixed_strike_lookback_call(95.0, 100.0, time, r, q, vol, 95.0);
        let rel_call = (analytic_call - mc_call).abs() / analytic_call.max(1.0);
        assert!(
            rel_call < 0.02,
            "OTM fixed-strike lookback call must match MC: analytic={analytic_call:.4}, \
             mc={mc_call:.4}, rel={rel_call:.4}"
        );

        // OTM put: observed min = spot (110) > strike (100).
        let mc_put = mc(110.0, &|_, run_min| (100.0 - run_min).max(0.0));
        let analytic_put = fixed_strike_lookback_put(110.0, 100.0, time, r, q, vol, 110.0);
        let rel_put = (analytic_put - mc_put).abs() / analytic_put.max(1.0);
        assert!(
            rel_put < 0.02,
            "OTM fixed-strike lookback put must match MC: analytic={analytic_put:.4}, \
             mc={mc_put:.4}, rel={rel_put:.4}"
        );
    }
}
