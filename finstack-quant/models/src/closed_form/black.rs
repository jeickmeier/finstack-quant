//! Black-style option pricing formulas and Greeks.
//!
//! Black-76 functions take a forward `F`, strike `K`, lognormal volatility
//! `sigma`, and expiry `t` in years. They return undiscounted values on a unit
//! annuity or unit discount factor; callers multiply by the relevant annuity,
//! discount factor, notional, or PV01 outside this module.
//!
//! Zero volatility or expiry returns intrinsic value for Black-76 prices and
//! zero or digital-limit values for Greeks. Invalid inputs return `NaN`; use
//! the checked price/Greeks entrypoints for validation errors.
//!
//! # Performance Notes
//!
//! For hot paths that need both d1 and d2, use [`d1_d2`] or [`d1_d2_black76`]
//! to avoid redundant computation. The combined functions compute shared
//! intermediate values (ln, sqrt) only once.
//!
//! # Edge Case Behavior: At Expiry or Zero Volatility
//!
//! The spot helper requires strictly positive time and volatility.
//! In the internal Black-76 kernel, singular standardized coordinates
//! are computed as mathematical limits:
//!
//! | Moneyness | d1, d2 | Resulting N(d1) | Delta |
//! |-----------|--------|-----------------|-------|
//! | ITM (S > K) | +∞ | 1.0 | 1.0 (call) |
//! | OTM (S < K) | -∞ | 0.0 | 0.0 (call) |
//! | ATM (S = K) | 0.0 | 0.5 | 0.5 (call) |
//!
//! The ATM case returns `(0.0, 0.0)` which implies delta = N(0) = 0.5. This is
//! the **mathematical limit** as t→0 or σ→0, not the physical delta at expiry
//! (which would be a step function). This convention:
//!
//! - Provides continuous, well-defined values for downstream calculations
//! - Is consistent with the Black-Scholes model's limiting behavior
//! - May differ from physical exercise decisions (which are binary at expiry)
//!
//! For production systems pricing expired options, consider validating that
//! `t > 0` before calling these functions, or handling the ATM case separately
//! based on your exercise convention.
//!
//! # References
//!
//! - Black, F. (1976), "The pricing of commodity contracts". `docs/REFERENCES.md#black-1976`
//!
//! - Black, F. and Scholes, M. (1973), "The pricing of options and corporate
//!   liabilities". `docs/REFERENCES.md#black-scholes-1973`
//! - Hull, J. C., *Options, Futures, and Other Derivatives*. `docs/REFERENCES.md#hull-options-futures`
//!

use crate::gaussian::{norm_cdf_or_nan, norm_pdf_or_nan};
use crate::types::OptionType;
use finstack_quant_core::math::special_functions::log_norm_cdf;
use finstack_quant_core::{Error, Result};
use std::f64::consts::{PI, SQRT_2};

// Subtracting two CDF legs near the money loses digits as total deviation
// tends to zero. Retain the ordinary fast path outside this region.
pub(super) const SMALL_SD: f64 = 1e-4;

// Integrate vega at fixed log moneyness. With u = deviation / sd,
// the integrand is φ(z/u) exp(-sd²u²/8). Retain the quadratic term.
// The relative remainder is bounded by sd⁴/128.
fn small_sd_vega_integral(z: f64, sd: f64) -> f64 {
    let density = norm_pdf_or_nan(z);
    let i0 = density - z * norm_cdf_or_nan(-z);
    let i2 = (density - z * z * i0) / 3.0;
    i0 - sd * sd * i2 / 8.0
}

/// Log of the Black time value divided by max(F,K), with distance = |ln(F/K)|.
/// The same value applies to a call and put by parity.
pub(crate) fn black_log_time_value(distance: f64, sd: f64) -> Result<f64> {
    if !distance.is_finite() || distance < 0.0 || !sd.is_finite() || sd <= 0.0 {
        return Err(Error::Validation(
            "invalid Black log-price coordinates".into(),
        ));
    }
    let log_density_at_zero = -0.5 * (2.0 * PI).ln();
    if distance == 0.0 {
        return Ok(if sd < 1e-8 {
            sd.ln() + log_density_at_zero
        } else {
            libm::erf(sd / (2.0 * SQRT_2)).ln()
        });
    }
    let z = distance / sd;
    let x = z - 0.5 * sd;
    let y = z + 0.5 * sd;
    if x >= 4.0 {
        // Factor out φ(y). In the tail the remaining difference of Mills
        // ratios R(x)-R(y) can itself round away. Evaluate its divided
        // difference directly using Laplace's continued fraction
        // R_n(x) = 1/(x + (n+1)R_{n+1}(x)), R_0(x) = Φ(-x)/φ(x).
        let quotient = mills_quotient(x, y);
        return Ok(log_density_at_zero - 0.5 * y * y + sd.ln() + quotient.ln());
    }
    if sd < SMALL_SD {
        return Ok(-0.5 * distance + sd.ln() + small_sd_vega_integral(z, sd).ln());
    }
    let first = log_norm_cdf(-x)? - distance;
    let second = log_norm_cdf(-y)?;
    let difference = -(second - first).exp_m1();
    if !difference.is_finite() || difference <= 0.0 {
        return Err(Error::Internal("Black time value is unresolved".into()));
    }
    Ok(first + difference.ln())
}

/// (R(x) - R(y))/(y - x) for Mills ratios, including x = y by continuity.
/// Both arguments must be at least four standard deviations into the tail.
pub(super) fn mills_quotient(x: f64, y: f64) -> f64 {
    let (mut rx, mut ry, mut quotient) = (0.0, 0.0, 0.0);
    for n in (1..=64).rev() {
        let n = f64::from(n);
        rx = 1.0 / (x + n * rx);
        ry = 1.0 / (y + n * ry);
        quotient = rx * ry * (1.0 - n * quotient);
    }
    quotient
}

/// Compute the ratio from the original spread before displacement can erase it.
#[inline]
pub(super) fn shifted_log_moneyness(forward: f64, strike: f64, shift: f64) -> f64 {
    let relative = (forward - strike) / (strike + shift);
    if relative.abs() < 0.5 {
        relative.ln_1p()
    } else {
        (forward + shift).ln() - (strike + shift).ln()
    }
}

/// Signed log distance of a deterministic terminal level from a strike
/// or barrier. Near cancellation the barrier decision and premium must
/// agree even when the two logarithms round to the same number.
pub(crate) fn deterministic_log_moneyness(
    spot: f64,
    strike: f64,
    rate: f64,
    div_yield: f64,
    time: f64,
) -> Option<f64> {
    use num_rational::BigRational;
    use num_traits::{One, ToPrimitive, Zero};

    let log_ratio = shifted_log_moneyness(spot, strike, 0.0);
    let drift = rate - div_yield;
    let m = if drift.is_finite() {
        drift.mul_add(time, log_ratio)
    } else {
        rate.mul_add(time, -div_yield * time) + log_ratio
    };
    if spot.to_bits() == strike.to_bits()
        || drift == 0.0
        || drift.is_sign_positive() == log_ratio.is_sign_positive()
    {
        return Some(m);
    }
    let error =
        8.0 * f64::EPSILON * (1.0 + spot.ln().abs() + strike.ln().abs() + drift.abs() * time);
    if m.abs() > error {
        return Some(m);
    }
    let is_up = spot < strike;
    let (high, low) = if is_up {
        (strike, spot)
    } else {
        (spot, strike)
    };
    let exact = BigRational::from_float;
    let carry = if is_up {
        exact(rate)? - exact(div_yield)?
    } else {
        exact(div_yield)? - exact(rate)?
    };
    let target = carry * exact(time)? / exact(2.0)?;
    let (hi, eh) = libm::frexp(high);
    let (lo, el) = libm::frexp(low);
    let steps = eh - el - i32::from(hi < lo);
    let ratio = exact(if hi < lo { 2.0 * hi } else { hi })? / exact(lo)?;
    // ln(high/low)/2 = atanh(x) + steps * atanh(1/3), 0 ≤ x ≤ 1/3.
    // Bound each remaining series by a geometric tail of ratio 1/9.
    let x = (&ratio - BigRational::one()) / (&ratio + BigRational::one());
    let x2 = &x * &x;
    let mut x_power = x;
    let mut binary = exact(f64::from(steps))? / exact(3.0)?;
    let mut lower = BigRational::zero();
    for odd in (1..=127).step_by(2) {
        lower += (&x_power + &binary) / exact(f64::from(odd))?;
        x_power *= &x2;
        binary /= exact(9.0)?;
        let tail = (&x_power + &binary) * exact(1.125)? / exact(f64::from(odd + 2))?;
        let residual = &target - &lower;
        let upper = residual.to_f64()?;
        if upper != 0.0 && upper.to_bits() == (residual - tail).to_f64()?.to_bits() {
            return Some(if is_up { 2.0 * upper } else { -2.0 * upper });
        }
    }
    None
}

/// Keep the precomputed discount factor for ordinary rows. Restore the
/// complete leg in log space if the factor alone loses its scale.
#[inline]
pub(super) fn discounted_leg(level: f64, rate: f64, time: f64, factor: f64) -> f64 {
    if factor.is_normal() {
        level * factor
    } else {
        (-rate).mul_add(time, level.ln()).exp()
    }
}

/// Discounted intrinsic of a deterministic lognormal terminal price.
pub(crate) fn deterministic_price(
    spot: f64,
    strike: f64,
    rate: f64,
    div_yield: f64,
    time: f64,
    side: OptionType,
) -> f64 {
    let legs = (
        discounted_leg(spot, div_yield, time, (-div_yield * time).exp()),
        discounted_leg(strike, rate, time, (-rate * time).exp()),
    );
    deterministic_price_on_legs(spot, strike, rate, div_yield, time, side, legs)
}

pub(super) fn deterministic_price_on_legs(
    spot: f64,
    strike: f64,
    rate: f64,
    div_yield: f64,
    time: f64,
    side: OptionType,
    (prepaid, discounted): (f64, f64),
) -> f64 {
    if time <= 0.0 {
        return side.intrinsic(spot, strike);
    }
    let scale = prepaid.max(discounted);
    if scale.is_normal() && (prepaid - discounted).abs() > SMALL_SD * scale {
        return side.intrinsic(prepaid, discounted);
    }
    let Some(m) = deterministic_log_moneyness(spot, strike, rate, div_yield, time) else {
        return f64::NAN;
    };
    let (distance, level, discount_rate) = match side {
        OptionType::Call => (m, spot, div_yield),
        OptionType::Put => (-m, strike, rate),
    };
    if distance <= 0.0 {
        return 0.0;
    }
    let fraction = -(-distance).exp_m1();
    if scale.is_normal() {
        scale * fraction
    } else {
        ((-discount_rate).mul_add(time, level.ln()) + fraction.ln()).exp()
    }
}

/// Restore a normalized Black time value in price units without first
/// rounding the normalized premium to zero.
pub(super) fn time_value(m: f64, sd: f64, scale: f64) -> f64 {
    if sd < SMALL_SD && m.abs() < 4.0 * sd {
        // No log round trip is needed near the money. Multiply by scale
        // before the small Gaussian factor, even for subnormal sd.
        return scale * sd * (-0.5 * m.abs()).exp() * small_sd_vega_integral(m.abs() / sd, sd);
    }
    match black_log_time_value(m.abs(), sd) {
        Ok(log_tv) => (scale.ln() + log_tv).exp(),
        Err(_) => f64::NAN,
    }
}

/// Price at the scale of the two complete discounted legs. Direct subtraction
/// is safe only when both probabilities are resolved and the deviation keeps
/// the legs separated. A single rounded tail can erase most of the premium.
#[inline]
pub(super) fn regular_price(
    coordinates: (f64, f64),
    first: f64,
    second: f64,
    side: OptionType,
) -> Option<f64> {
    let (d1, d2) = coordinates;
    let (a, b, x, y) = match side {
        OptionType::Call => (first, second, d1, d2),
        OptionType::Put => (second, first, -d2, -d1),
    };
    let p = norm_cdf_or_nan(x);
    let q = norm_cdf_or_nan(y);
    let premium = a * p - b * q;
    // If the leading probability has rounded to one and the opposite
    // tail to zero, the price is already at its represented upper bound.
    // Taking the log of that tail can itself overflow at extreme deviations.
    let saturated = p.to_bits() == 1.0_f64.to_bits() && q == 0.0;
    ((saturated || (p.is_normal() && q.is_normal())) && premium.is_normal() && premium > 0.0)
        .then_some(premium)
}

/// Resolve the intrinsic and time components at small deviation or in a tail.
pub(super) fn scaled_price(m: f64, sd: f64, first: f64, second: f64, side: OptionType) -> f64 {
    let scale = first.max(second);
    let intrinsic = if (m > 0.0) == (side == OptionType::Call) {
        scale * -(-m.abs()).exp_m1()
    } else {
        0.0
    };
    intrinsic + time_value(m, sd, scale)
}

/// Calculate both d1 and d2 for Black–Scholes in a single pass.
///
/// # Arguments
///
/// * `spot` - Current underlying spot price in the option's price units.
/// * `strike` - Exercise price in the same units as `spot`.
/// * `r` - Continuously compounded domestic risk-free rate as a decimal.
/// * `sigma` - Annualized lognormal volatility as a decimal.
/// * `t` - Remaining time to expiry in years.
/// * `q` - Continuously compounded dividend yield or foreign-rate carry as a
///   decimal annual rate.
///
/// # Errors
/// Rejects invalid spot and strike, nonfinite rates, nonpositive volatility or
/// time, and standardized coordinates outside the finite range.
///
/// # Example
/// ```
/// use finstack_quant_models::closed_form::d1_d2;
/// let (d1, d2) = d1_d2(100.0, 100.0, 0.05, 0.20, 1.0, 0.02)?;
/// assert!(d1 > d2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[inline]
pub fn d1_d2(spot: f64, strike: f64, r: f64, sigma: f64, t: f64, q: f64) -> Result<(f64, f64)> {
    use finstack_quant_core::validation::{validate_f64_finite, validate_f64_positive};
    validate_f64_positive(spot, "spot")?;
    validate_f64_positive(strike, "strike")?;
    validate_f64_positive(sigma, "sigma")?;
    validate_f64_positive(t, "t")?;
    validate_f64_finite(r, "r")?;
    validate_f64_finite(q, "q")?;
    let (d1, d2) = D1D2Terms::new(r, q, sigma, t).evaluate(spot, strike);
    if !d1.is_finite() || !d2.is_finite() {
        return Err(Error::Internal(
            "Black-Scholes coordinates are unresolved".into(),
        ));
    }
    Ok((d1, d2))
}

/// Spot- and strike-independent terms for positive expiry and volatility.
pub(super) struct D1D2Terms {
    pub(super) sqrt_t: f64,
    pub(super) sigma_sqrt_t: f64,
    rate: f64,
    div_yield: f64,
    time: f64,
    drift_t: f64,
}

impl D1D2Terms {
    #[inline]
    pub(super) fn new(r: f64, q: f64, sigma: f64, t: f64) -> Self {
        let sqrt_t = t.sqrt();
        Self {
            sqrt_t,
            sigma_sqrt_t: sigma * sqrt_t,
            drift_t: (r - q + 0.5 * sigma * sigma) * t,
            rate: r,
            div_yield: q,
            time: t,
        }
    }

    pub(super) fn log_moneyness(&self, spot: f64, strike: f64) -> Option<f64> {
        deterministic_log_moneyness(spot, strike, self.rate, self.div_yield, self.time)
    }

    #[inline]
    pub(super) fn evaluate(&self, spot: f64, strike: f64) -> (f64, f64) {
        // Preserve the order of operations used by the ordinary scalar and
        // batch prices, including callers that difference nearby premiums.
        // Tiny deviations and overflowing ratios or variances need the
        // centered form to keep the two tails separate.
        let ratio = spot / strike;
        if self.sigma_sqrt_t >= SMALL_SD && ratio.is_normal() && self.drift_t.is_finite() {
            let d1 = (ratio.ln() + self.drift_t) / self.sigma_sqrt_t;
            return (d1, d1 - self.sigma_sqrt_t);
        }
        let Some(m) = self.log_moneyness(spot, strike) else {
            return (f64::NAN, f64::NAN);
        };
        let center = m / self.sigma_sqrt_t;
        let half = self.sigma_sqrt_t * 0.5;
        (center + half, center - half)
    }
}

#[inline]
fn moneyness_limit(difference: f64) -> f64 {
    if difference > 0.0 {
        f64::INFINITY
    } else if difference < 0.0 {
        f64::NEG_INFINITY
    } else {
        0.0
    }
}

/// Calculate both d1 and d2 for Black76 model in a single pass.
///
/// # Arguments
///
/// * `forward` - Forward price or rate at option expiry.
/// * `strike` - Exercise price or rate in the same units as `forward`.
/// * `sigma` - Annualized lognormal volatility as a decimal.
/// * `t` - Remaining time to expiry in years.
///
/// # Returns
/// Tuple of (d1, d2)
///
/// # Example
/// ```
/// use finstack_quant_models::closed_form::d1_d2_black76;
///
/// let (d1, d2) = d1_d2_black76(0.05, 0.05, 0.20, 1.0);
/// assert!(d1 > d2);
/// ```
#[inline]
#[must_use]
pub fn d1_d2_black76(forward: f64, strike: f64, sigma: f64, t: f64) -> (f64, f64) {
    if t <= 0.0 || sigma <= 0.0 {
        let limit = moneyness_limit(forward - strike);
        return (limit, limit);
    }

    let sqrt_t = t.sqrt();
    let sigma_sqrt_t = sigma * sqrt_t;
    let variance = sigma_sqrt_t * sigma_sqrt_t;
    if sigma_sqrt_t < SMALL_SD || !variance.is_finite() {
        let z = shifted_log_moneyness(forward, strike, 0.0) / sigma_sqrt_t;
        return (z + 0.5 * sigma_sqrt_t, z - 0.5 * sigma_sqrt_t);
    }
    let d1 = ((forward / strike).ln() + 0.5 * variance) / sigma_sqrt_t;
    let d2 = d1 - sigma_sqrt_t;
    (d1, d2)
}

#[derive(Clone, Copy, Debug)]
struct BlackState {
    st: f64,
    d1: f64,
}

#[inline]
fn all_finite(values: &[f64]) -> bool {
    values.iter().all(|value| value.is_finite())
}

#[inline]
fn valid_black_inputs(forward: f64, strike: f64, sigma: f64, t: f64) -> bool {
    all_finite(&[forward, strike, sigma, t])
        && forward > 0.0
        && strike > 0.0
        && sigma >= 0.0
        && t >= 0.0
}

#[inline]
fn black_state(forward: f64, strike: f64, sigma: f64, t: f64) -> Option<BlackState> {
    if t <= 0.0 || sigma <= 0.0 || forward <= 0.0 || strike <= 0.0 {
        return None;
    }

    let st = sigma * t.sqrt();
    let (d1, _) = d1_d2_black76(forward, strike, sigma, t);
    Some(BlackState { st, d1 })
}

#[inline]
fn black_unit_price(forward: f64, strike: f64, sigma: f64, t: f64, side: OptionType) -> f64 {
    if !valid_black_inputs(forward, strike, sigma, t) {
        return f64::NAN;
    }
    if sigma == 0.0 || t == 0.0 {
        return side.intrinsic(forward, strike);
    }
    let sd = sigma * t.sqrt();
    if sd >= SMALL_SD
        && let Some(price) = regular_price(
            d1_d2_black76(forward, strike, sigma, t),
            forward,
            strike,
            side,
        )
    {
        return price;
    }
    let m = shifted_log_moneyness(forward, strike, 0.0);
    side.intrinsic(forward, strike) + time_value(m, sd, forward.max(strike))
}

/// Black-76 lognormal call price with unit annuity.
///
/// # Arguments
///
/// - `forward`: Forward rate or forward price `F`; must be positive for the
///   lognormal formula.
/// - `strike`: Strike `K`; must be positive for the lognormal formula.
/// - `sigma`: Lognormal volatility as an annual decimal, such as `0.20` for 20%.
/// - `t`: Expiry in years.
///
/// # Returns
///
/// Returns `F N(d1) - K N(d2)` before multiplying by any annuity, notional, or
/// discount factor. At zero expiry or volatility returns intrinsic value
/// `(forward - strike).max(0.0)`. Invalid or non-finite inputs return `NaN`.
pub(crate) fn black_call(forward: f64, strike: f64, sigma: f64, t: f64) -> f64 {
    black_unit_price(forward, strike, sigma, t, OptionType::Call)
}

/// Black-76 lognormal put price with unit annuity.
///
/// # Arguments
///
/// - `forward`: Forward rate or forward price `F`; must be positive for the
///   lognormal formula.
/// - `strike`: Strike `K`; must be positive for the lognormal formula.
/// - `sigma`: Lognormal volatility as an annual decimal.
/// - `t`: Expiry in years.
///
/// # Returns
///
/// Returns `K N(-d2) - F N(-d1)` before multiplying by any annuity, notional, or
/// discount factor. At zero expiry or volatility returns intrinsic value
/// `(strike - forward).max(0.0)`. Invalid or non-finite inputs return `NaN`.
pub(crate) fn black_put(forward: f64, strike: f64, sigma: f64, t: f64) -> f64 {
    black_unit_price(forward, strike, sigma, t, OptionType::Put)
}

/// At extreme scales the forward times deviation or square root of expiry
/// may overflow before the Gaussian density brings the Greek back in range.
#[inline]
pub(super) fn scaled_gamma_vega(forward: f64, d1: f64, sd: f64, t: f64) -> (f64, f64) {
    let log_pdf = -0.5 * (d1 * d1 + std::f64::consts::TAU.ln());
    let log_level = forward.ln();
    let gamma = (log_pdf - log_level - sd.ln()).exp();
    let vega = (log_pdf + log_level + 0.5 * t.ln()).exp();
    (gamma, vega)
}

/// Black-76 vega with respect to lognormal volatility.
///
/// # Arguments
///
/// - `forward`: Forward rate or forward price `F`.
/// - `strike`: Exercise price `K`, expressed in the same rate or price units
///   as `forward`.
/// - `sigma`: Lognormal volatility as an annual decimal.
/// - `t`: Expiry in years.
///
/// # Returns
///
/// Returns `d price / d sigma` on the same unit-annuity scale as
/// [`black_call`]. At zero volatility, the ATM right derivative is positive for positive time. Off ATM it is zero.
/// Returns zero at expiry and NaN for invalid inputs.
pub(crate) fn black_vega(forward: f64, strike: f64, sigma: f64, t: f64) -> f64 {
    if !valid_black_inputs(forward, strike, sigma, t) {
        return f64::NAN;
    }
    let d1 = match black_state(forward, strike, sigma, t) {
        Some(state) => state.d1,
        None if forward.to_bits() == strike.to_bits() && sigma == 0.0 => 0.0,
        None => return 0.0,
    };
    let scale = forward * t.sqrt();
    let density = norm_pdf_or_nan(d1);
    if scale.is_normal() && density.is_normal() {
        scale * density
    } else {
        scaled_gamma_vega(forward, d1, sigma * t.sqrt(), t).1
    }
}

/// Black-76 call delta with respect to the forward.
///
/// # Returns
///
/// Returns `N(d1)` in the valid lognormal domain. At zero expiry or volatility,
/// returns the intrinsic digital limit: `1.0` when `forward >= strike`,
/// otherwise `0.0`. Invalid or non-finite inputs return `NaN`.
///
/// # Arguments
///
/// * `forward` - Positive forward rate or forward price `F` on the unit-annuity
///   pricing scale.
/// * `strike` - Positive option strike `K` in the same units as `forward`.
/// * `sigma` - Annualized lognormal volatility as a decimal, for example `0.20`.
/// * `t` - Time to expiry in years.
pub(crate) fn black_delta_call(forward: f64, strike: f64, sigma: f64, t: f64) -> f64 {
    if !valid_black_inputs(forward, strike, sigma, t) {
        return f64::NAN;
    }
    match black_state(forward, strike, sigma, t) {
        Some(state) => norm_cdf_or_nan(state.d1),
        None => {
            if forward >= strike {
                1.0
            } else {
                0.0
            }
        }
    }
}

/// Black-76 put delta with respect to the forward.
///
/// # Returns
///
/// Returns call delta minus one. This is the forward delta of the undiscounted
/// unit-annuity Black-76 put.
///
/// # Arguments
///
/// * `forward` - Positive forward rate or forward price `F` on the unit-annuity
///   pricing scale.
/// * `strike` - Positive option strike `K` in the same units as `forward`.
/// * `sigma` - Annualized lognormal volatility as a decimal, for example `0.20`.
/// * `t` - Time to expiry in years.
pub(crate) fn black_delta_put(forward: f64, strike: f64, sigma: f64, t: f64) -> f64 {
    if !valid_black_inputs(forward, strike, sigma, t) {
        return f64::NAN;
    }
    match black_state(forward, strike, sigma, t) {
        Some(state) => -norm_cdf_or_nan(-state.d1),
        None => black_delta_call(forward, strike, sigma, t) - 1.0,
    }
}

/// Black-76 gamma with respect to the forward.
///
/// # Returns
///
/// Returns `n(d1) / (F sigma sqrt(T))` in the valid lognormal domain and `0.0`
/// at zero expiry or volatility. Invalid or non-finite inputs return `NaN`.
///
/// # Arguments
///
/// * `forward` - Positive forward rate or forward price `F` on the unit-annuity
///   pricing scale.
/// * `strike` - Positive option strike `K` in the same units as `forward`.
/// * `sigma` - Annualized lognormal volatility as a decimal, for example `0.20`.
/// * `t` - Time to expiry in years.
pub(crate) fn black_gamma(forward: f64, strike: f64, sigma: f64, t: f64) -> f64 {
    if !valid_black_inputs(forward, strike, sigma, t) {
        return f64::NAN;
    }
    match black_state(forward, strike, sigma, t) {
        Some(state) => {
            let scale = forward * state.st;
            let density = norm_pdf_or_nan(state.d1);
            if scale.is_normal() && density.is_normal() {
                density / scale
            } else {
                scaled_gamma_vega(forward, state.d1, state.st, t).0
            }
        }
        None => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::closed_form::{
        bachelier_call, bachelier_delta_call, bachelier_delta_put, bachelier_gamma, bachelier_put,
        bachelier_vega, black_shifted_price, bs_price,
    };
    use crate::types::OptionType;

    const EPSILON: f64 = 1e-10;

    #[test]
    fn spot_price_at_zero_volatility_is_the_discounted_forward_payoff() {
        let spot_call = |spot, strike, rate, div_yield, vol, expiry| {
            bs_price(&crate::types::OptionMarketParams {
                spot,
                strike,
                rate,
                dividend_yield: div_yield,
                volatility: vol,
                time_to_expiry: expiry,
                option_type: OptionType::Call,
            })
            .expect("valid Black-Scholes inputs")
        };
        let spot_put = |spot, strike, rate, div_yield, vol, expiry| {
            bs_price(&crate::types::OptionMarketParams {
                spot,
                strike,
                rate,
                dividend_yield: div_yield,
                volatility: vol,
                time_to_expiry: expiry,
                option_type: OptionType::Put,
            })
            .expect("valid Black-Scholes inputs")
        };
        let call = spot_call(100.0, 102.0, 0.05, 0.0, 0.0, 1.0);
        let put = spot_put(100.0, 102.0, 0.05, 0.0, 0.0, 1.0);
        // Offline discounted terminal payoffs at 100-digit precision.
        assert!((call - 2.974_598_700_927_174_4).abs() < 1e-12);
        assert_eq!(put, 0.0);
        let negative_carry_call = spot_call(100.0, 100.0, 0.0, 0.05, 0.0, 1.0);
        let negative_carry_put = spot_put(100.0, 100.0, 0.0, 0.05, 0.0, 1.0);
        assert_eq!(negative_carry_call, 0.0);
        assert!((negative_carry_put - 4.877_057_549_928_599).abs() < 1e-12);
        assert_eq!(spot_call(110.0, 100.0, 0.05, 0.02, 0.0, 0.0), 10.0);
    }

    #[test]
    fn raw_forward_formulas_do_not_mask_invalid_inputs_at_boundaries() {
        type ForwardFormula = fn(f64, f64, f64, f64) -> f64;
        let formulas: [ForwardFormula; 12] = [
            black_call,
            black_put,
            black_delta_call,
            black_delta_put,
            black_gamma,
            black_vega,
            bachelier_call,
            bachelier_put,
            bachelier_delta_call,
            bachelier_delta_put,
            bachelier_gamma,
            bachelier_vega,
        ];
        for formula in formulas {
            for base in [[100.0, 100.0, 0.2, 0.0], [100.0, 100.0, 0.0, 1.0]] {
                for index in 0..4 {
                    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                        let mut args = base;
                        args[index] = invalid;
                        assert!(formula(args[0], args[1], args[2], args[3]).is_nan());
                    }
                }
            }
            assert!(formula(100.0, 100.0, -0.2, 1.0).is_nan());
            assert!(formula(100.0, 100.0, 0.2, -1.0).is_nan());
        }
    }

    #[test]
    fn black_unit_call_and_put_premiums() {
        let forward = 0.05;
        let strike = 0.04;
        let sigma = 0.20;
        let t = 1.5;

        let call = black_call(forward, strike, sigma, t);
        let put = black_put(forward, strike, sigma, t);

        // 100-digit Gaussian integration of each payoff with unit discount.
        assert!((call - 0.011_073_240_029_441_298).abs() < 1e-14);
        assert!((put - 0.001_073_240_029_441_296).abs() < 1e-14);
    }

    #[test]
    fn test_black_atm_symmetry() {
        // ATM: Call = Put when F = K
        let forward = 0.05;
        let strike = 0.05; // ATM
        let sigma = 0.20;
        let t = 1.0;

        let call = black_call(forward, strike, sigma, t);
        let put = black_put(forward, strike, sigma, t);

        assert!((call - 0.003_982_783_727_702_899).abs() < 1e-14);
        assert!((put - 0.003_982_783_727_702_899).abs() < 1e-14);
        assert!(
            (call - put).abs() < EPSILON,
            "Black ATM call != put: {} vs {}",
            call,
            put
        );
    }

    #[test]
    fn test_black_vega_positive() {
        let forward = 0.05;
        let strike = 0.045;
        let sigma = 0.20;
        let t = 1.0;

        let vega = black_vega(forward, strike, sigma, t);
        // Gaussian density from the same independent series, per unit volatility.
        assert!((vega - 0.016_389_546_714_475_917).abs() < 1e-14);
    }

    #[test]
    fn test_black_delta_bounds() {
        let forward = 0.05;
        let sigma = 0.20;
        let t = 1.0;

        let delta_itm = black_delta_call(forward, 0.02, sigma, t);
        let delta_atm = black_delta_call(forward, forward, sigma, t);
        let delta_otm = black_delta_call(forward, 0.08, sigma, t);

        assert!((delta_itm - 0.999_998_575_761_037_2).abs() < 1e-14);
        assert!((delta_atm - 0.539_827_837_277_029).abs() < 1e-14);
        assert!((delta_otm - 0.012_223_896_711_822_06).abs() < 1e-14);
        assert!((0.0..=1.0).contains(&delta_itm));
        assert!((0.0..=1.0).contains(&delta_atm));
        assert!((0.0..=1.0).contains(&delta_otm));

        assert!(delta_itm > delta_atm);
        assert!(delta_atm > delta_otm);

        // Note: Black-76 ATM delta is NOT 0.5 (unlike Bachelier).
        // At ATM, delta = N(0.5σ√T) > 0.5 due to the drift term in d1.
        // For σ=20%, T=1: delta ≈ N(0.1) ≈ 0.54
        assert!(
            delta_atm > 0.5 && delta_atm < 0.6,
            "Black ATM delta should be ~0.54, got {}",
            delta_atm
        );
    }

    #[test]
    fn test_black_gamma_positive() {
        let forward = 0.05;
        let strike = 0.05;
        let sigma = 0.20;
        let t = 1.0;

        let gamma = black_gamma(forward, strike, sigma, t);
        assert!((gamma - 39.695_254_747_701_17).abs() < 1e-12);
    }

    #[test]
    fn test_shifted_black_consistency() {
        let forward = 0.02;
        let strike = 0.025;
        let sigma = 0.20;
        let t = 1.0;
        let shift = 0.03;

        // Shifted Black with zero shift should equal regular Black
        let regular = black_call(forward, strike, sigma, t);
        let shifted_zero =
            black_shifted_price(forward, strike, sigma, t, 0.0, OptionType::Call).unwrap();
        assert!((regular - 0.000_296_482_378_302_606_35).abs() < 1e-15);
        assert!((shifted_zero - 0.000_296_482_378_302_606_35).abs() < 1e-15);
        assert!(
            (regular - shifted_zero).abs() < EPSILON,
            "Shifted Black with zero shift should equal regular Black"
        );

        // Shifted Black should handle negative forward
        let negative_fwd = -0.01;
        let shifted_price =
            black_shifted_price(negative_fwd, strike, sigma, t, shift, OptionType::Call).unwrap();
        assert!((shifted_price - 2.582_117_907_347_949_7e-10).abs() < 1e-20);
        assert!((black_call(0.02, 0.055, sigma, t) - 2.582_117_907_347_949_7e-10).abs() < 1e-20);
        // The shifted price is exactly the leaf price at shifted coordinates.
        assert_eq!(
            shifted_price,
            black_call(negative_fwd + shift, strike + shift, sigma, t)
        );
    }

    #[test]
    fn test_expiry_boundary() {
        // At expiry (t=0), option price = intrinsic value
        let forward = 0.05;
        let strike_itm = 0.03;
        let strike_otm = 0.07;
        let sigma = 0.20;

        assert_eq!(
            bachelier_call(forward, strike_itm, sigma, 0.0),
            0.020_000_000_000_000_004
        );
        assert_eq!(bachelier_call(forward, strike_otm, sigma, 0.0), 0.0);

        assert_eq!(
            black_call(forward, strike_itm, sigma, 0.0),
            0.020_000_000_000_000_004
        );
        assert_eq!(black_call(forward, strike_otm, sigma, 0.0), 0.0);

        assert_eq!(bachelier_put(forward, strike_itm, sigma, 0.0), 0.0);
        assert_eq!(
            bachelier_put(forward, strike_otm, sigma, 0.0),
            0.020_000_000_000_000_004
        );
    }

    #[test]
    fn test_zero_vol_boundary() {
        // At zero vol, option price = intrinsic value
        let forward = 0.05;
        let strike_itm = 0.03;
        let strike_otm = 0.07;
        let t = 1.0;

        assert_eq!(d1_d2_black76(forward, forward, 0.0, t), (0.0, 0.0));

        assert_eq!(
            bachelier_call(forward, strike_itm, 0.0, t),
            0.020_000_000_000_000_004
        );
        assert_eq!(bachelier_call(forward, strike_otm, 0.0, t), 0.0);

        assert_eq!(
            black_call(forward, strike_itm, 0.0, t),
            0.020_000_000_000_000_004
        );
        assert_eq!(black_call(forward, strike_otm, 0.0, t), 0.0);
    }
}
