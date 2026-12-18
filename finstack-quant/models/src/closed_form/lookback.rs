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

    // Independent prices per unit of underlying. Integrate the tail probability
    // of the running log-Brownian maximum or minimum over levels beyond the
    // observed extreme and strike. Offline 128- and 256-node Gauss-Legendre
    // quadrature agree within 1e-11. Allow 1e-10 for f64 cancellation.
    #[test]
    fn low_volatility_with_carry_preserves_locked_in_lookback_payoffs() {
        // Remote extremum, nonzero carry. Individual reflection factors
        // exceed exp(1,000) even though every premium is finite.
        for vol in [0.003, 0.001, 1e-5] {
            assert!(
                (fixed_strike_lookback_call(100.0, 90.0, 1.0, 0.05, 0.0, vol, 110.0)
                    - 19.02458849001428)
                    .abs()
                    < 1e-10
            );
            assert!(
                (fixed_strike_lookback_put(100.0, 110.0, 1.0, -0.05, 0.0, vol, 90.0)
                    - 21.025421927520483)
                    .abs()
                    < 1e-10
            );
            assert!(
                (floating_strike_lookback_call(100.0, 1.0, -0.05, 0.0, vol, 90.0)
                    - 5.385601326157837)
                    .abs()
                    < 1e-10
            );
            assert!(
                (floating_strike_lookback_put(100.0, 1.0, 0.05, 0.0, vol, 110.0)
                    - 4.635236695078541)
                    .abs()
                    < 1e-10
            );
        }
    }

    #[test]
    fn fixed_call_premiums_include_seasoned_and_unreached_strikes() {
        for (spot, strike, time, rate, yield_rate, extreme, expected) in [
            (100.0, 100.0, 1.0, 0.05, 0.02, 100.0, 17.907193020639337),
            (100.0, 100.0, 1.0, 0.05, 0.05, 100.0, 16.155941258205665),
            (100.0, 95.0, 0.0, 0.05, 0.02, 110.0, 15.0),
            (100.0, 95.0, 0.5, 0.05, 0.02, 110.0, 19.712465385893836),
            (100.0, 120.0, 0.5, 0.05, 0.02, 105.0, 1.739758715765551),
            (95.0, 100.0, 1.0, 0.05, 0.0, 95.0, 13.864993980112637),
        ] {
            let price =
                fixed_strike_lookback_call(spot, strike, time, rate, yield_rate, 0.2, extreme);
            assert!(
                (price - expected).abs() < 1e-10,
                "spot={spot} strike={strike} extreme={extreme} price={price}"
            );
        }
    }

    #[test]
    fn fixed_put_premiums_include_seasoned_and_unreached_strikes() {
        for (spot, strike, time, rate, yield_rate, extreme, expected) in [
            (100.0, 100.0, 1.0, 0.05, 0.02, 100.0, 13.078984886299148),
            (100.0, 100.0, 1.0, 0.05, 0.05, 100.0, 14.25348240920425),
            (100.0, 105.0, 0.5, 0.05, 0.02, 90.0, 17.570754297169984),
            (110.0, 100.0, 1.0, 0.05, 0.0, 110.0, 6.067922687618104),
        ] {
            let price =
                fixed_strike_lookback_put(spot, strike, time, rate, yield_rate, 0.2, extreme);
            assert!(
                (price - expected).abs() < 1e-10,
                "spot={spot} strike={strike} extreme={extreme} price={price}"
            );
        }
    }

    #[test]
    fn floating_strike_with_zero_and_nonzero_carry() {
        assert_eq!(
            floating_strike_lookback_call(100.0, 0.0, 0.05, 0.02, 0.2, 95.0),
            5.0
        );
        for (rate, yield_rate, call, put) in [
            (0.05, 0.02, 16.482292576468463, 15.449514501745037),
            (0.05, 0.05, 14.682559916532115, 16.672632444748057),
            (0.0500002, 0.05, 14.68256840992618, 16.67262067566299),
            (0.07, 0.05, 15.549189247887496, 15.533966825852694),
        ] {
            let actual_call =
                floating_strike_lookback_call(100.0, 1.0, rate, yield_rate, 0.2, 95.0);
            let actual_put = floating_strike_lookback_put(100.0, 1.0, rate, yield_rate, 0.2, 105.0);
            assert!(
                (actual_call - call).abs() < 1e-10,
                "rate={rate} call={actual_call}"
            );
            assert!(
                (actual_put - put).abs() < 1e-10,
                "rate={rate} put={actual_put}"
            );
        }
    }

    #[test]
    fn reflection_transition_varies_with_standardized_carry() {
        // Paired rates straddle the reflection series boundary. Use relative
        // precision as premiums range from millionths to whole price units.
        for (vol, rate, expected) in [
            (0.2, -0.00018181817999999997, 16.99491214269005),
            (0.2, -0.00018181818363636362, 16.994912142902873),
            (0.2, 0.00018181817999999997, 16.97364227437797),
            (0.2, 0.00018181818363636362, 16.9736422741654),
            (0.0001, -9.99949992500375e-08, 0.00798409709017531),
            (0.0001, -9.99950012499375e-08, 0.007984097090275368),
            (0.0001, 9.99949992500375e-08, 0.007974096792380514),
            (0.0001, 9.99950012499375e-08, 0.007974096792280564),
            (
                5.960464477539063e-08,
                -5.960464240298741e-11,
                4.758743695549269e-06,
            ),
            (
                5.960464477539063e-08,
                -5.960464359508028e-11,
                4.758743695608905e-06,
            ),
            (
                5.960464477539063e-08,
                5.960464240298741e-11,
                4.752783231025506e-06,
            ),
            (
                5.960464477539063e-08,
                5.960464359508028e-11,
                4.752783230965933e-06,
            ),
        ] {
            let actual = floating_strike_lookback_put(100.0, 1.0, rate, 0.0, vol, 100.0);
            assert!(
                (actual - expected).abs() < 1e-9 * expected,
                "rate={rate} vol={vol} price={actual}"
            );
        }
    }
}
