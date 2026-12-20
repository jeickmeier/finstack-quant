//! Overflow-safe logistic, tail-pair, softplus, and log-logistic functions.

use crate::math::elementary;
use crate::{Error, Result};

/// Unchecked softplus `ln(1 + exp(x))` returning `+inf` for `+inf` and `0.0` for `-inf`.
#[inline]
pub(crate) fn softplus_unchecked(x: f64) -> f64 {
    if x.is_infinite() {
        if x.is_sign_positive() {
            f64::INFINITY
        } else {
            0.0
        }
    } else {
        x.max(0.0) + elementary::log1p(elementary::exp(-x.abs()))
    }
}

/// Evaluate both logistic tails `(sigmoid(x), sigmoid(-x)) = (1/(1+e^-x), 1/(1+e^x))`
/// without rounding a surviving small tail to zero or overflowing `exp(±x)`.
///
/// The smaller tail is computed as `t / (1 + t)` where `t = exp(-|x|)` and the
/// complementary tail is `1 - small`, which preserves the last representable
/// bit below `1.0` near `x = +37` and subnormal small tails down to `x = -745`.
///
/// # Arguments
///
/// * `x` - Non-NaN logit input (finite or `±∞`).
///
/// # Returns
///
/// Tuple `(p, q)` where `p = sigmoid(x)` and `q = sigmoid(-x)` satisfy `p + q ≈ 1`.
///
/// # Errors
///
/// Returns a validation error if `x` is NaN.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::special_functions::logistic_tails;
///
/// let (p, q) = logistic_tails(0.0)?;
/// assert_eq!(p, 0.5);
/// assert_eq!(q, 0.5);
///
/// let (large, small) = logistic_tails(37.0)?;
/// assert!(large < 1.0 && small > 0.0);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[inline]
pub fn logistic_tails(x: f64) -> Result<(f64, f64)> {
    if x.is_nan() {
        return Err(Error::Validation(
            "logistic evaluation requires a non-NaN input".into(),
        ));
    }
    let t = elementary::exp(-x.abs());
    let small = t / (1.0 + t);
    let large = 1.0 - small;
    Ok(if x < 0.0 {
        (small, large)
    } else {
        (large, small)
    })
}

/// Evaluate the standard logistic function `1 / (1 + exp(-x))` without overflow
/// or premature complement rounding near `x = +37`.
///
/// # Arguments
///
/// * `x` - Non-NaN logit input (finite or `±∞`).
///
/// # Returns
///
/// Logistic probability in `[0, 1]`.
///
/// # Errors
///
/// Returns a validation error if `x` is NaN.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::special_functions::logistic;
///
/// assert_eq!(logistic(0.0)?, 0.5);
/// assert!(logistic(-710.0)? > 0.0);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[inline]
pub fn logistic(x: f64) -> Result<f64> {
    logistic_tails(x).map(|(p, _)| p)
}

/// Evaluate softplus `ln(1 + exp(x))` without intermediate exponential overflow.
///
/// # Arguments
///
/// * `x` - Non-NaN real input (finite or `±∞`).
///
/// # Returns
///
/// Nonnegative value `ln(1 + exp(x))` (`0.0` at `-∞`, `+∞` at `+∞`).
///
/// # Errors
///
/// Returns a validation error if `x` is NaN.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::special_functions::softplus;
///
/// assert!((softplus(0.0)? - std::f64::consts::LN_2).abs() < 1e-15);
/// assert_eq!(softplus(1000.0)?, 1000.0);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[inline]
pub fn softplus(x: f64) -> Result<f64> {
    if x.is_nan() {
        return Err(Error::Validation(
            "softplus requires a non-NaN input".into(),
        ));
    }
    Ok(softplus_unchecked(x))
}

/// Evaluate `ln(sigmoid(x)) = -ln(1 + exp(-x))` without overflow or underflow to `-∞`.
///
/// # Arguments
///
/// * `x` - Non-NaN logit input (finite or `±∞`).
///
/// # Returns
///
/// Nonpositive log-probability `ln(sigmoid(x))`.
///
/// # Errors
///
/// Returns a validation error if `x` is NaN.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::special_functions::log_logistic;
///
/// assert!((log_logistic(0.0)? + std::f64::consts::LN_2).abs() < 1e-15);
/// assert_eq!(log_logistic(-1000.0)?, -1000.0);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[inline]
pub fn log_logistic(x: f64) -> Result<f64> {
    if x.is_nan() {
        return Err(Error::Validation(
            "log_logistic requires a non-NaN input".into(),
        ));
    }
    Ok(-softplus_unchecked(-x))
}

/// Evaluate the logistic derivative `sigmoid(x) * sigmoid(-x)` using the exact
/// two-tail decomposition so extreme logits never lose the small tail to `1 - p`.
///
/// # Arguments
///
/// * `x` - Non-NaN logit input (finite or `±∞`).
///
/// # Returns
///
/// Nonnegative derivative in `[0, 0.25]`.
///
/// # Errors
///
/// Returns a validation error if `x` is NaN.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::special_functions::logistic_derivative;
///
/// assert_eq!(logistic_derivative(0.0)?, 0.25);
/// assert!(logistic_derivative(37.0)? > 0.0);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[inline]
pub fn logistic_derivative(x: f64) -> Result<f64> {
    logistic_tails(x).map(|(p, q)| p * q)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logistic_preserves_signed_zero_37_710_and_subnormal_boundaries() {
        assert_eq!(logistic_tails(0.0).expect("zero"), (0.5, 0.5));
        assert_eq!(logistic_tails(-0.0).expect("neg zero"), (0.5, 0.5));

        let (p37, q37) = logistic_tails(37.0).expect("+37");
        assert_eq!(p37.to_bits(), 1.0_f64.to_bits() - 1);
        assert!(p37 < 1.0 && q37 > 0.0);

        let (p_neg37, q_neg37) = logistic_tails(-37.0).expect("-37");
        assert_eq!(p_neg37, q37);
        assert_eq!(q_neg37, p37);

        let (p_neg710, _) = logistic_tails(-710.0).expect("-710");
        assert!(p_neg710 > 0.0 && p_neg710 < f64::MIN_POSITIVE);

        let (p_sub, _) = logistic_tails(-745.0).expect("-745");
        assert_eq!(p_sub.to_bits(), 1);
        assert_eq!(logistic(-746.0).expect("-746"), 0.0);

        assert!(logistic_derivative(37.0).expect("deriv at 37") > 0.0);
        assert_eq!(log_logistic(-1000.0).expect("log_logistic"), -1000.0);
        assert_eq!(logistic(f64::INFINITY).expect("+inf"), 1.0);
        assert_eq!(logistic(f64::NEG_INFINITY).expect("-inf"), 0.0);
        assert!(logistic(f64::NAN).is_err());
        assert!(softplus(f64::NAN).is_err());
        assert!(log_logistic(f64::NAN).is_err());
    }
}
