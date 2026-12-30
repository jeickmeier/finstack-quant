//! Stirling-stabilized, iteration-bounded regularized incomplete-gamma log tails.
//!
//! Shared internal kernel for [`super::chi_squared_quantile`] (fixed shape,
//! varying argument via [`ShapeCache`]) and
//! [`crate::math::random::poisson_inverse_cdf`] (fixed argument, varying integer
//! shape via [`gamma_log_tail_direct`]).

use crate::math::elementary::{exp, expm1, log, log1p};
use crate::math::summation::NeumaierAccumulator;
use crate::{Error, Result};
use std::f64::consts::{LN_2, TAU};

const MAX_TAIL_UPDATES: u32 = 100_000;
const TAIL_REL_TOL: f64 = 1e-15;

/// Precomputed shape-dependent constants for repeated incomplete-gamma
/// evaluations at a fixed shape parameter.
pub(crate) struct ShapeCache {
    pub(crate) shape: f64,
    ln_shape: f64,
    log_gamma_one_plus: f64,
    stirling_offset: f64,
}

impl ShapeCache {
    /// Build shape constants for finite `shape > 0`.
    pub(crate) fn new(shape: f64) -> Result<Self> {
        let ln_shape = log(shape);
        let (log_gamma_one_plus, stirling_offset) = if shape < 16.0 {
            (log_gamma_one_plus(shape)?, 0.0)
        } else {
            let inverse = shape.recip();
            let inverse_squared = inverse * inverse;
            let correction = inverse
                * (1.0_f64 / 1188.0)
                    .mul_add(inverse_squared, -1.0 / 1680.0)
                    .mul_add(inverse_squared, 1.0 / 1260.0)
                    .mul_add(inverse_squared, -1.0 / 360.0)
                    .mul_add(inverse_squared, 1.0 / 12.0);
            (0.0, 0.5 * (log(TAU) + ln_shape) + correction)
        };
        Ok(Self {
            shape,
            ln_shape,
            log_gamma_one_plus,
            stirling_offset,
        })
    }
}

/// Evaluate `ln P(shape, exp(log_x))` (`lower == true`) or
/// `ln Q(shape, exp(log_x))` (`lower == false`) using a precomputed [`ShapeCache`].
pub(crate) fn gamma_log_tail(cache: &ShapeCache, log_x: f64, lower: bool) -> Result<f64> {
    gamma_log_tail_with_x(cache, exp(log_x), log_x, lower)
}

/// Evaluate `ln P(shape, x)` (`lower == true`) or `ln Q(shape, x)`
/// (`lower == false`) directly for a varying `shape` and known `(x, log_x)`.
pub(crate) fn gamma_log_tail_direct(shape: f64, x: f64, log_x: f64, lower: bool) -> Result<f64> {
    let cache = ShapeCache::new(shape)?;
    gamma_log_tail_with_x(&cache, x, log_x, lower)
}

fn gamma_log_tail_with_x(cache: &ShapeCache, x: f64, log_x: f64, lower: bool) -> Result<f64> {
    let (log_mass, computed_lower) = gamma_log_mass(cache, x, log_x)?;
    if computed_lower == lower {
        return Ok(log_mass);
    }
    log_complement(log_mass)
}

/// Natural logarithms of the lower and upper regularized gamma probabilities.
///
/// Returns `(ln P, ln Q)` for the unit-scale gamma distribution, evaluating
/// both tails without subtracting a rounded probability from one.
///
/// # Arguments
///
/// * `shape` - Positive finite dimensionless gamma shape parameter.
/// * `x` - Positive finite observation divided by the gamma scale.
///
/// # Errors
///
/// Rejects invalid parameters and unresolved or nonconvergent log tails.
pub fn gamma_log_tails(shape: f64, x: f64) -> Result<(f64, f64)> {
    if !shape.is_finite() || shape <= 0.0 || !x.is_finite() || x <= 0.0 {
        return Err(Error::Validation(
            "gamma shape and argument must be positive and finite".into(),
        ));
    }
    let (mass, lower) = gamma_log_mass(&ShapeCache::new(shape)?, x, log(x))?;
    let other = log_complement(mass)?;
    Ok(if lower { (mass, other) } else { (other, mass) })
}

fn gamma_log_mass(cache: &ShapeCache, x: f64, log_x: f64) -> Result<(f64, bool)> {
    let shape = cache.shape;
    let (log_mass, computed_lower) = if shape <= 1.0 && x <= 1.0 {
        let correction = small_gamma_correction(shape, x)?;
        (
            shape.mul_add(log_x, -cache.log_gamma_one_plus) + correction,
            true,
        )
    } else if x <= shape {
        (
            log_gamma_prefactor(cache, x, log_x)? + log(lower_gamma_series(shape, x)?),
            true,
        )
    } else {
        (
            log_gamma_prefactor(cache, x, log_x)?
                + cache.ln_shape
                + log(upper_gamma_fraction(shape, x)?),
            false,
        )
    };
    if !log_mass.is_finite() || log_mass > 0.0 {
        return Err(tail_error("invalid log-tail mass"));
    }
    Ok((log_mass, computed_lower))
}

fn log_complement(log_mass: f64) -> Result<f64> {
    let complement = if log_mass > -LN_2 {
        log(-expm1(log_mass))
    } else {
        log1p(-exp(log_mass))
    };
    if !complement.is_finite() {
        return Err(tail_error("complementary tail could not be resolved"));
    }
    Ok(complement)
}

fn tail_error(message: &str) -> Error {
    Error::Internal(format!("Incomplete gamma: {message}"))
}

fn small_gamma_correction(shape: f64, x: f64) -> Result<f64> {
    let mut sum = NeumaierAccumulator::new();
    let mut term = -1.0 / (shape + 1.0);
    sum.add(term)?;
    for k in 1..=MAX_TAIL_UPDATES {
        let k = f64::from(k);
        term *= -x * (shape + k) / ((k + 1.0) * (shape + k + 1.0));
        sum.add(term)?;
        let total = sum.get_total()?;
        if term.abs() <= TAIL_REL_TOL * total.abs() {
            return Ok(log1p(shape * (x * total)));
        }
    }
    Err(tail_error("small-shape correction did not converge"))
}

fn lower_gamma_series(shape: f64, x: f64) -> Result<f64> {
    let mut sum = NeumaierAccumulator::new();
    let mut term = 1.0;
    sum.add(term)?;
    for k in 1..=MAX_TAIL_UPDATES {
        term *= x / (shape + f64::from(k));
        sum.add(term)?;
        let total = sum.get_total()?;
        if term <= TAIL_REL_TOL * total {
            return Ok(total);
        }
    }
    Err(tail_error("lower Gamma series did not converge"))
}

// Continued-fraction recurrence adapted from statrs 0.18 (MIT license),
// function gamma::checked_gamma_ur. See ../special_functions/beta.rs
// for the MIT copyright and permission notice. Keep both scales equal.
fn upper_gamma_fraction(shape: f64, x: f64) -> Result<f64> {
    const SCALE_DOWN: f64 = 1.0 / 4_503_599_627_370_496.0;
    let mut z = (x - shape) + 2.0;
    let mut num_previous = 1.0;
    let mut den_previous = x;
    let mut num = x + 1.0;
    let mut den = z * x;
    let mut ratio = num / den;
    for iteration in 1..=MAX_TAIL_UPDATES {
        let count = f64::from(iteration);
        z += 2.0;
        let coefficient = ((count + 1.0) - shape) * count;
        let next_num = z.mul_add(num, -coefficient * num_previous);
        let next_den = z.mul_add(den, -coefficient * den_previous);
        let next_ratio = next_num / next_den;
        if !next_ratio.is_finite() || next_ratio <= 0.0 {
            return Err(tail_error("invalid upper Gamma continued fraction ratio"));
        }
        if (ratio - next_ratio).abs() <= TAIL_REL_TOL * next_ratio {
            return Ok(next_ratio);
        }
        ratio = next_ratio;
        let scale = if next_num.abs().max(next_den.abs()) > 1.0 / SCALE_DOWN {
            SCALE_DOWN
        } else {
            1.0
        };
        num_previous = num * scale;
        den_previous = den * scale;
        num = next_num * scale;
        den = next_den * scale;
    }
    Err(tail_error(
        "upper Gamma continued fraction did not converge",
    ))
}

fn log_gamma_one_plus(shape: f64) -> Result<f64> {
    if shape > 0.125 {
        return crate::math::special_functions::ln_gamma(1.0 + shape);
    }
    // Coefficients (-1)^k zeta(k)/k of log Gamma(1 + shape), k = 2..16.
    const COEFFICIENTS: [f64; 15] = [
        0.822_467_033_424_113_2,
        -0.400_685_634_386_531_43,
        0.270_580_808_427_784_54,
        -0.207_385_551_028_673_98,
        0.169_557_176_997_408_2,
        -0.144_049_896_768_846_1,
        0.125_509_669_524_743_04,
        -0.111_334_265_869_564_69,
        0.100_099_457_512_781_8,
        -0.090_954_017_145_829_04,
        0.083_353_840_546_109,
        -0.076_932_516_411_352_2,
        0.071_432_946_295_361_33,
        -0.066_668_705_882_420_46,
        0.062_500_955_141_213_04,
    ];
    let polynomial = COEFFICIENTS
        .iter()
        .rev()
        .fold(0.0_f64, |acc, &value| acc.mul_add(shape, value));
    Ok(shape * polynomial.mul_add(shape, -std::f64::consts::EULER_GAMMA))
}

fn log_gamma_prefactor(cache: &ShapeCache, x: f64, log_x: f64) -> Result<f64> {
    let shape = cache.shape;
    if shape < 16.0 {
        return Ok(shape.mul_add(log_x, -x) - cache.log_gamma_one_plus);
    }
    let r = (x - shape) / shape;
    let scaled_geometry = if r.abs() <= 0.5 {
        let mut sum = NeumaierAccumulator::new();
        let mut power = 1.0;
        for index in 0..64 {
            sum.add(power / f64::from(index + 2))?;
            power *= -r;
        }
        -(shape * r) * r * sum.get_total()?
    } else {
        shape.mul_add(log_x - cache.ln_shape, shape - x)
    };
    Ok(scaled_geometry - cache.stirling_offset)
}

#[cfg(test)]
mod tests {
    use super::gamma_log_tails;

    #[test]
    fn paired_log_probabilities_match_r_pgamma() {
        // R pgamma(log.p = TRUE) for both lower.tail settings, including a
        // probability too small to subtract from one in binary64.
        let (lower, upper) = gamma_log_tails(2.3, 4.75).unwrap();
        assert!((lower + 0.075_219_991_933_457_37).abs() < 1e-14);
        assert!((upper + 2.624_712_488_294_711).abs() < 1e-13);
        let (lower, upper) = gamma_log_tails(17.4, 0.02).unwrap();
        assert!((lower + 102.742_656_777_570_76).abs() < 1e-12);
        assert!((upper + 2.395_692_677_382_861_4e-45).abs() < 1e-57);
        assert!(gamma_log_tails(0., 1.).is_err());
        assert!(gamma_log_tails(1., f64::NAN).is_err());
    }
}
