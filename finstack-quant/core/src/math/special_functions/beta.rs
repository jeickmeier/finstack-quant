// The continued fraction and inverse-beta refinement are adapted from statrs
// 0.18.0, whose inverse algorithm credits special 0.8.1.
//
// Copyright (c) 2016 Michael Ma
// Copyright 2014–2019 The special Developers
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is furnished
// to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
// WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
// CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

//! Bounded incomplete-beta evaluation and checked Beta quantile inversion.

use super::{ln_gamma, standard_normal_inv_cdf};
use crate::math::elementary;
use crate::{Error, Result};
use std::f64::consts::LN_2;

const HALF_LOG_PI: f64 = 0.572_364_942_924_700_1;
pub(super) const HALF_LOG_2PI: f64 = 0.918_938_533_204_672_7;
const FRACTION_TOLERANCE: f64 = f64::EPSILON / 2.0;
const INVERSE_LOG_RESIDUAL_TOLERANCE: f64 = 1e-8;
const MIN_DENOMINATOR: f64 = f64::MIN_POSITIVE / FRACTION_TOLERANCE;

/// Checked quantile function (inverse CDF) of the `Beta(alpha, beta)` distribution.
///
/// Returns `x` in `[0, 1]` such that `I_x(alpha, beta) = p`, where `I_x` is the
/// regularized incomplete beta function. Exact endpoints map to `0.0` and `1.0`;
/// every interior quantile is verified to lie strictly in `(0, 1)` and match the
/// smaller tail probability within `1e-8` absolute log-tail residual (`ln(p)` on
/// the lower side, `ln1p(-p)` on the upper side).
///
/// # Arguments
///
/// * `p` - Finite cumulative probability in `[0.0, 1.0]`.
/// * `alpha` - Finite, strictly positive first shape parameter (`alpha > 0`).
/// * `beta` - Finite, strictly positive second shape parameter (`beta > 0`).
///
/// # Returns
///
/// Quantile `x` in `[0.0, 1.0]` satisfying `P(X <= x) = p` for `X ~ Beta(alpha, beta)`.
///
/// # Errors
///
/// Returns `Error::Validation` if `p` is non-finite or outside `[0, 1]`, or if
/// `alpha` or `beta` is non-finite or non-positive. Returns `Error::Internal` if
/// the interior quantile cannot be resolved within `(0, 1)` or fails the `1e-8`
/// log-tail residual gate.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::special_functions::beta_quantile;
///
/// assert_eq!(beta_quantile(0.0, 2.0, 2.0)?, 0.0);
/// assert_eq!(beta_quantile(1.0, 2.0, 2.0)?, 1.0);
/// assert!((beta_quantile(0.5, 2.0, 2.0)? - 0.5).abs() < 1e-12);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn beta_quantile(p: f64, alpha: f64, beta: f64) -> Result<f64> {
    if !p.is_finite() || !(0.0..=1.0).contains(&p) {
        return Err(Error::Validation(format!(
            "Beta quantile probability must be finite and in [0, 1], got {p}"
        )));
    }
    if !alpha.is_finite() || alpha <= 0.0 || !beta.is_finite() || beta <= 0.0 {
        return Err(Error::Validation(format!(
            "Beta quantile requires finite positive shapes, got alpha={alpha}, beta={beta}"
        )));
    }
    if p == 0.0 {
        return Ok(0.0);
    }
    if p.to_bits() == 1.0_f64.to_bits() {
        return Ok(1.0);
    }

    let log_beta = ln_beta(alpha, beta)?;
    let lower_side = p <= 0.5;
    let x = if lower_side {
        inverse_beta(alpha, beta, p, log_beta)?
    } else {
        let complement = inverse_beta(beta, alpha, 1.0 - p, log_beta)?;
        1.0 - complement
    };
    if !(0.0 < x && x < 1.0) {
        return Err(beta_error("returned quantile lost strict interior support"));
    }

    // Verify the actual returned x against the smaller supplied tail per CORE-NUMERICS-12.
    let (a_ver, b_ver, log_coord, log_comp, log_target) = if lower_side {
        (
            alpha,
            beta,
            elementary::log(x),
            elementary::log1p(-x),
            elementary::log(p),
        )
    } else {
        let one_minus_x = 1.0 - x;
        (
            beta,
            alpha,
            elementary::log(one_minus_x),
            elementary::log(x),
            elementary::log1p(-p),
        )
    };
    let log_front = a_ver.mul_add(log_coord, b_ver * log_comp) - log_beta;
    let log_tail = log_regularized_beta(a_ver, b_ver, log_coord, log_comp, log_front)?;
    if !log_tail.is_finite() || (log_tail - log_target).abs() > INVERSE_LOG_RESIDUAL_TOLERANCE {
        return Err(beta_error(
            "returned quantile failed the 1e-8 log-tail residual gate",
        ));
    }
    Ok(x)
}

/// Lower-tail quantile of the `Beta(alpha, beta)` distribution on log scales.
///
/// Returns `ln x` such that `ln I_x(alpha, beta) = log_p`. Working on logs keeps
/// tails whose probability or quantile underflows binary64, which
/// [`beta_quantile`] cannot represent. For the upper tail use the reflection
/// `1 - I_x(alpha, beta) = I_{1-x}(beta, alpha)`.
///
/// # Arguments
///
/// * `log_p` - Finite natural log of the smaller tail probability, at most
///   `-ln 2`.
/// * `alpha` - Finite, strictly positive first shape parameter.
/// * `beta` - Finite second shape parameter, at least one. This makes
///   `ln I_x` concave in `ln x`, so the solve below cannot diverge.
///
/// # Returns
///
/// Natural log of the quantile, strictly below zero.
///
/// # Errors
///
/// Returns `Error::Validation` for a non-finite or out-of-range input, and
/// `Error::Internal` if the incomplete beta cannot be evaluated or the solve
/// does not settle.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::special_functions::log_beta_quantile;
///
/// // Beta(2, 1) has I_x = x^2, so ln x = log_p / 2 however small the tail.
/// assert!((log_beta_quantile(-5_000.0, 2.0, 1.0)? + 2_500.0).abs() < 1e-9);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn log_beta_quantile(log_p: f64, alpha: f64, beta: f64) -> Result<f64> {
    if !log_p.is_finite() || log_p > -LN_2 {
        return Err(Error::Validation(format!(
            "log Beta quantile requires a finite log probability at most -ln 2, got {log_p}"
        )));
    }
    if !alpha.is_finite() || alpha <= 0.0 || !beta.is_finite() || beta < 1.0 {
        return Err(Error::Validation(format!(
            "log Beta quantile requires finite alpha > 0 and beta >= 1, got alpha={alpha}, beta={beta}"
        )));
    }
    let log_beta = ln_beta(alpha, beta)?;
    // The continued fraction needs O(sqrt(shape)) terms near the mean.
    let max_updates = 200 + (5.0 * (alpha + beta).sqrt()).min(1e9) as u32;
    // I_x <= x^alpha / (alpha B) for beta >= 1, so this start is never above the
    // root. From below, Newton on a concave increasing function rises to the
    // root without overshooting.
    let mut log_x = (log_p + elementary::log(alpha) + log_beta) / alpha;
    for _ in 0..64 {
        let log_complement = log_one_minus_exp(log_x);
        let log_front = alpha.mul_add(log_x, beta * log_complement) - log_beta;
        let log_mass = log_regularized_beta_bounded(
            alpha,
            beta,
            log_x,
            log_complement,
            log_front,
            max_updates,
        )?;
        let slope = elementary::exp(log_front - log_complement - log_mass);
        let step = (log_p - log_mass) / slope;
        log_x += step;
        if !log_x.is_finite() || log_x >= 0.0 {
            return Err(beta_error("log quantile left its open support"));
        }
        // Convergence is quadratic: after a step this small the remaining
        // error is below binary64 resolution.
        if step.abs() <= 1e-9 * log_x.abs() {
            return Ok(log_x);
        }
    }
    Err(beta_error("log quantile did not converge"))
}

/// `ln(1 - e^x)` for `x < 0`, choosing the form that keeps both small `x` and
/// small `e^x` accurate.
fn log_one_minus_exp(x: f64) -> f64 {
    if x > -LN_2 {
        elementary::log(-elementary::expm1(x))
    } else {
        elementary::log1p(-elementary::exp(x))
    }
}

fn beta_error(message: &str) -> Error {
    Error::Internal(format!("Beta distribution: {message}"))
}

/// Stirling correction `ln Gamma(x) - ((x - 0.5) ln x - x + 0.5 ln(2*pi))` for `x >= 10`.
#[inline]
pub(super) fn stirling_correction(x: f64) -> f64 {
    let inv = x.recip();
    let inv2 = inv * inv;
    inv * (1.0_f64 / 1188.0)
        .mul_add(inv2, -1.0 / 1680.0)
        .mul_add(inv2, 1.0 / 1260.0)
        .mul_add(inv2, -1.0 / 360.0)
        .mul_add(inv2, 1.0 / 12.0)
}

/// Compute `ln(B(a, b)) = ln Gamma(a) + ln Gamma(b) - ln Gamma(a + b)` stably
/// without large-shape cancellation (DiDonato & Morris / Stirling split).
pub(crate) fn ln_beta(a: f64, b: f64) -> Result<f64> {
    let (u, v) = if a <= b { (a, b) } else { (b, a) };
    let result = if v < 10.0 {
        ln_gamma(u)? + ln_gamma(v)? - ln_gamma(u + v)?
    } else if u < 10.0 {
        let ratio = u / v;
        // Evaluate v * ln(1 + u/v) - u without cancellation when u / v is small.
        let v_ln1p_minus_u = if ratio <= 0.25 {
            let mut sum = 0.0_f64;
            let mut power = 1.0_f64;
            for k in 2_u32..64 {
                let term = power / f64::from(k);
                sum += term;
                if term.abs() <= f64::EPSILON * sum.abs() {
                    break;
                }
                power *= -ratio;
            }
            -(u * ratio) * sum
        } else {
            v * elementary::log1p(ratio) - u
        };
        let delta_gamma = u * elementary::log(v)
            + v_ln1p_minus_u
            + (u - 0.5) * elementary::log1p(ratio)
            + stirling_correction(v + u)
            - stirling_correction(v);
        ln_gamma(u)? - delta_gamma
    } else {
        let ratio = u / v;
        let ln_1p_ratio = elementary::log1p(ratio);
        let ln_v_over_sum = -ln_1p_ratio;
        let ln_u_over_sum = elementary::log(ratio) - ln_1p_ratio;
        let ln_sum = elementary::log(v) + ln_1p_ratio;
        HALF_LOG_2PI + (u - 0.5) * ln_u_over_sum + (v - 0.5) * ln_v_over_sum - 0.5 * ln_sum
            + stirling_correction(u)
            + stirling_correction(v)
            - stirling_correction(u + v)
    };
    if !result.is_finite() {
        return Err(beta_error("beta normalization could not be resolved"));
    }
    Ok(result)
}

/// Specialized `ln B(a, 0.5)` for Student-t distribution evaluation.
pub(crate) fn ln_beta_half(a: f64) -> Result<f64> {
    let result = if a >= 1e4 {
        // Stirling expansion of ln Gamma(a + 1/2) - ln Gamma(a). The next
        // term after a^-3 is smaller than 1e-22 in this region.
        let inverse = a.recip();
        HALF_LOG_PI - 0.5 * elementary::log(a) + inverse * (0.125 - inverse * inverse / 192.0)
    } else if a >= 10.0 {
        // Subtracting two large log-gammas loses the small half-step.
        // Reuse the stable Stirling difference from general beta inversion.
        ln_beta(a, 0.5)?
    } else if a < 0.125 {
        ln_gamma(1.0 + a)? - elementary::log(a) + HALF_LOG_PI - ln_gamma(a + 0.5)?
    } else {
        ln_gamma(a)? + HALF_LOG_PI - ln_gamma(a + 0.5)?
    };
    if !result.is_finite() {
        return Err(beta_error("beta normalization could not be resolved"));
    }
    Ok(result)
}

pub(crate) fn log_regularized_beta(
    a: f64,
    b: f64,
    log_x: f64,
    log_complement: f64,
    log_front: f64,
) -> Result<f64> {
    log_regularized_beta_bounded(a, b, log_x, log_complement, log_front, 200)
}

pub(super) fn log_regularized_beta_bounded(
    a: f64,
    b: f64,
    log_x: f64,
    log_complement: f64,
    log_front: f64,
    max_updates: u32,
) -> Result<f64> {
    // Compare equivalent odds to preserve the threshold near either endpoint.
    // For a half shape against a large shape, keep the small coordinate
    // in the continued fraction over the central Student-t region. Reflecting
    // at (a+1)/(b+1) would first round a number close to one, then subtract
    // nearly equal terms in the initial Lentz denominator. At odds 2.5/(b+1)
    // the opposite tail is still above 1% in the large-shape limit.
    let threshold = |shape: f64, other: f64| {
        if shape.to_bits() == 0.5_f64.to_bits() && other >= 10.0 {
            2.5
        } else {
            shape + 1.0
        }
    };
    let reflected = log_x - log_complement
        >= elementary::log(threshold(a, b)) - elementary::log(threshold(b, a));
    let (a, b, log_coordinate, log_remaining) = if reflected {
        (b, a, log_complement, log_x)
    } else {
        (a, b, log_x, log_complement)
    };
    let x = elementary::exp(log_coordinate);
    if x > 0.5 {
        // The continued fraction forms coefficients near unity. Even when
        // its recurrence terminates, rounding the complement in x can
        // distort those coefficients and the resulting tail.
        let complement = elementary::exp(log_remaining);
        let complement_error = ((1.0 - x) - complement).abs();
        if complement_error > 1e-9 * complement
            || f64::EPSILON > 1e-9 * (complement + (a + 1.0).recip())
        {
            return Err(beta_error(
                "incomplete beta complement could not be resolved",
            ));
        }
    }
    let log_mass =
        log_front + elementary::log(beta_fraction(a, b, x, max_updates)?) - elementary::log(a);
    if !log_mass.is_finite() || log_mass > 0.0 {
        return Err(beta_error("invalid incomplete beta mass"));
    }
    if !reflected {
        return Ok(log_mass);
    }
    let complement = log_one_minus_exp(log_mass);
    if !complement.is_finite() {
        return Err(beta_error(
            "incomplete beta complement could not be resolved",
        ));
    }
    Ok(complement)
}

// Modified Lentz recurrence adapted from statrs 0.18 (MIT license).
fn beta_fraction(a: f64, b: f64, x: f64, max_updates: u32) -> Result<f64> {
    let mut c = 1.0;
    let mut d = protect_denominator(1.0 - (a + b) / (a + 1.0) * x).recip();
    let mut fraction = d;
    for index in 1..=max_updates {
        let m = f64::from(index);
        let double_m = 2.0 * m;
        let even = m / ((a - 1.0) + double_m) * ((b - m) * x / (a + double_m));
        fraction *= lentz_step(even, &mut c, &mut d);
        let odd = -(a + m) / (a + double_m) * (((a + b + m) * x) / (a + 1.0 + double_m));
        let update = lentz_step(odd, &mut c, &mut d);
        fraction *= update;
        if !fraction.is_finite() || fraction <= 0.0 {
            return Err(beta_error("invalid incomplete beta fraction"));
        }
        if (update - 1.0).abs() <= FRACTION_TOLERANCE {
            return Ok(fraction);
        }
    }
    Err(beta_error("incomplete beta fraction did not converge"))
}

fn protect_denominator(value: f64) -> f64 {
    if value.abs() < MIN_DENOMINATOR {
        MIN_DENOMINATOR.copysign(value)
    } else {
        value
    }
}

fn lentz_step(coefficient: f64, c: &mut f64, d: &mut f64) -> f64 {
    // Keep the pinned Lentz rounding profile. Fusing this update perturbs
    // the last-bit oscillation of the ratio even after effective convergence.
    *d = protect_denominator(1.0 + coefficient * *d).recip();
    *c = protect_denominator(1.0 + coefficient / *c);
    *d * *c
}

// Algorithms AS 64 and AS 109, adapted from statrs 0.18 (MIT) and
// special 0.8.1 (MIT, Copyright 2014–2019 The special Developers).
pub(crate) fn inverse_beta(a: f64, b: f64, target: f64, log_beta: f64) -> Result<f64> {
    let log_target = elementary::log(target);
    let normal = -standard_normal_inv_cdf(target)?;

    let initial = if a > 1.0 && b > 1.0 {
        // AS 109 Carter normal approximation for shapes both > 1.
        let r = (normal * normal - 3.0) / 6.0;
        let s = (2.0 * a - 1.0).recip();
        let t = (2.0 * b - 1.0).recip();
        let h = 2.0 / (s + t);
        let w = normal * (h + r).sqrt() / h - (t - s) * (r + 5.0 / 6.0 - 2.0 / (3.0 * h));
        let log_odds = elementary::log(b / a) + 2.0 * w;
        if log_odds > 30.0 {
            elementary::exp((log_target + elementary::log(a) + log_beta) / a)
        } else if log_odds < -30.0 {
            -elementary::expm1(elementary::log1p(-target) + elementary::log(b) + log_beta)
        } else {
            (1.0 + elementary::exp(log_odds)).recip()
        }
    } else {
        // AS 64 approximation when at least one shape <= 1.
        let scale = b.recip() / 9.0;
        let cube_root = 1.0 - scale + normal * scale.sqrt();
        let estimate = 2.0 * b * cube_root * cube_root * cube_root;
        if estimate <= 0.0 {
            -elementary::expm1((elementary::log1p(-target) + elementary::log(b) + log_beta) / b)
        } else {
            let ratio = (2.0 * a + (b - 1.0)) / (0.5 * estimate);
            if ratio <= 1.0 {
                elementary::exp((log_target + elementary::log(a) + log_beta) / a)
            } else {
                1.0 - 2.0 / (ratio + 1.0)
            }
        }
    };

    let mut coordinate = if initial.is_finite() {
        initial.clamp(f64::MIN_POSITIVE, 1.0 - f64::EPSILON)
    } else {
        return Err(beta_error("invalid inverse beta starting coordinate"));
    };

    const NEWTON_TARGET_RESIDUAL: f64 = 1e-14;
    let mut previous_correction = 0.0_f64;
    let mut previous_adjustment = 1.0_f64;
    let mut adjustment_bound = 1.0_f64;
    let mut work = 1024_u16;
    loop {
        consume_work(&mut work)?;
        let log_x = elementary::log(coordinate);
        let log_complement = elementary::log1p(-coordinate);
        let log_front = a.mul_add(log_x, b * log_complement) - log_beta;
        let log_mass = log_regularized_beta(a, b, log_x, log_complement, log_front)?;
        let delta = log_mass - log_target;
        let scale = coordinate.min(1.0 - coordinate);
        if delta.abs() <= NEWTON_TARGET_RESIDUAL
            && previous_adjustment.abs() <= 1e-12 * scale.max(f64::MIN_POSITIVE)
        {
            return Ok(coordinate);
        }
        let sign = if delta < 0.0 { -1.0 } else { 1.0 };
        let log_difference =
            log_mass.max(log_target) + elementary::log(-elementary::expm1(-delta.abs()));
        let correction =
            sign * elementary::exp(log_difference - log_front + log_x + log_complement);
        if !correction.is_finite() {
            return Err(beta_error("invalid inverse beta Newton correction"));
        }
        if correction.abs() <= 0.5 * f64::EPSILON * scale.max(f64::MIN_POSITIVE)
            && delta.abs() <= INVERSE_LOG_RESIDUAL_TOLERANCE
        {
            return Ok(coordinate);
        }
        if correction == 0.0
            || previous_correction == 0.0
            || correction.is_sign_negative() != previous_correction.is_sign_negative()
        {
            adjustment_bound = previous_adjustment.abs().max(f64::MIN_POSITIVE);
        }
        let mut adjustment = correction;
        loop {
            consume_work(&mut work)?;
            let next = coordinate - adjustment;
            if adjustment.abs() < adjustment_bound && 0.0 < next && next < 1.0 {
                if next.to_bits() == coordinate.to_bits() {
                    if delta.abs() <= INVERSE_LOG_RESIDUAL_TOLERANCE {
                        return Ok(coordinate);
                    }
                    return Err(beta_error("inverse beta stopped progressing"));
                }
                coordinate = next;
                previous_correction = correction;
                previous_adjustment = adjustment;
                break;
            }
            adjustment /= 3.0;
        }
    }
}

fn consume_work(work: &mut u16) -> Result<()> {
    *work = work
        .checked_sub(1)
        .ok_or_else(|| beta_error("inverse beta work limit exhausted"))?;
    Ok(())
}
