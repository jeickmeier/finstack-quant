//! Exact binary-rational reconstruction for cancellation-sensitive statistics.
//!
//! Ordinary kernels use shifted, power-of-two scaled floating-point arithmetic.
//! These helpers retain binary64 observations as exact `BigRational` values
//! when reconstructing near-cancelled covariances, quantiles, or quotients
//! before a single final rounding back to `f64`.

use super::{ldexp, normalize_zero};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

/// Exact centered first and second moments of two equal-length series `(x, y)`.
#[derive(Debug, Clone)]
pub struct ExactPair {
    /// Exact arithmetic mean of the `x` series.
    pub mean_x: BigRational,
    /// Exact arithmetic mean of the `y` series.
    pub mean_y: BigRational,
    /// Exact centered sum of squares `Σ (x_i - mean_x)^2`.
    pub sxx: BigRational,
    /// Exact centered cross-product `Σ (x_i - mean_x)(y_i - mean_y)`.
    pub sxy: BigRational,
    /// Exact centered sum of squares `Σ (y_i - mean_y)^2`.
    pub syy: BigRational,
}

/// Convert a finite `f64` into its exact `BigRational` representation.
///
/// # Arguments
///
/// * `value` - Finite IEEE-754 binary64 observation to lift into exact rational arithmetic.
///
/// # Errors
///
/// Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
/// when `value` is `NaN` or infinite.
pub fn rational(value: f64) -> crate::Result<BigRational> {
    BigRational::from_float(value).ok_or_else(|| {
        crate::Error::from(crate::InputError::NonFiniteValue {
            kind: crate::NonFiniteKind::classify(value),
        })
    })
}

/// Compute exact binary64-rational means and centered sums of squares/products
/// for two nonempty equal-length finite series `(x, y)`.
///
/// # Arguments
///
/// * `x` - Predictor / first observation series; all entries must be finite.
/// * `y` - Response / second observation series; must match `x.len()` and be finite.
///
/// # Errors
///
/// * Returns [`crate::Error::Validation`] if `x` and `y` differ in length or are empty.
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   if any observation in `x` or `y` is non-finite.
pub fn exact_pair(x: &[f64], y: &[f64]) -> crate::Result<ExactPair> {
    if x.len() != y.len() || x.is_empty() {
        return Err(crate::Error::Validation(
            "exact paired statistics require nonempty equal-length arrays".into(),
        ));
    }
    let xs: Vec<_> = x
        .iter()
        .map(|&value| rational(value))
        .collect::<crate::Result<_>>()?;
    let ys: Vec<_> = y
        .iter()
        .map(|&value| rational(value))
        .collect::<crate::Result<_>>()?;
    let count = BigRational::from_integer(BigInt::from(xs.len()));
    let mean_x = xs.iter().cloned().sum::<BigRational>() / &count;
    let mean_y = ys.iter().cloned().sum::<BigRational>() / count;
    let mut sxx = BigRational::zero();
    let mut sxy = BigRational::zero();
    let mut syy = BigRational::zero();
    for (xi, yi) in xs.iter().zip(&ys) {
        let dx = xi - &mean_x;
        let dy = yi - &mean_y;
        sxx += &dx * &dx;
        sxy += &dx * &dy;
        syy += &dy * &dy;
    }
    Ok(ExactPair {
        mean_x,
        mean_y,
        sxx,
        sxy,
        syy,
    })
}

/// Round an exact `BigRational` to `f64`, rejecting overflow and nonzero underflow.
///
/// # Arguments
///
/// * `value` - Exact rational value to convert to a finite IEEE-754 binary64 number.
///
/// # Errors
///
/// Returns [`crate::Error::Internal`] if `value` cannot be converted to a finite
/// `f64` or if a mathematically nonzero `value` underflows to zero.
pub fn rational_to_f64(value: &BigRational) -> crate::Result<f64> {
    let rounded = value.to_f64().ok_or_else(|| {
        crate::Error::Internal("exact statistical result could not be reconstructed".into())
    })?;
    if !rounded.is_finite()
        || (rounded.classify() == std::num::FpCategory::Zero && !value.is_zero())
    {
        return Err(crate::Error::Internal(
            "requested statistical result is outside the nonzero finite binary64 range".into(),
        ));
    }
    Ok(rounded)
}

/// Compute the binary64 square root of a non-negative `BigRational` with exact
/// power-of-two exponent normalization to avoid intermediate overflow/underflow.
///
/// # Arguments
///
/// * `value` - Non-negative exact rational square whose binary64 square root is required.
///
/// # Errors
///
/// Returns [`crate::Error::Internal`] if `value` is negative or if its square
/// root overflows or underflows outside the positive finite binary64 range.
pub fn rational_sqrt(value: &BigRational) -> crate::Result<f64> {
    if value.is_negative() {
        return Err(crate::Error::Internal(
            "negative reconstructed statistical square".into(),
        ));
    }
    if value.is_zero() {
        return Ok(0.0);
    }
    let exponent = (value.numer().bits() as i128 - value.denom().bits() as i128) as i32;
    let half = exponent.div_euclid(2);
    let scaled = if half < 0 {
        value * BigRational::from_integer(BigInt::one() << ((-2 * half) as usize))
    } else {
        value / BigRational::from_integer(BigInt::one() << ((2 * half) as usize))
    };
    let normalized = rational_to_f64(&scaled)?;
    let root = ldexp(normalized.sqrt(), half);
    if !root.is_finite() || root <= 0.0 {
        return Err(crate::Error::Internal(
            "requested statistical square root is outside the positive finite binary64 range"
                .into(),
        ));
    }
    Ok(root)
}

/// Reconstruct exact binary64-rational Pearson correlation without endpoint clamping.
///
/// Returns `Ok(None)` when either series is constant (`sxx == 0` or `syy == 0`).
///
/// # Arguments
///
/// * `x` - First observation series; must match `y.len()`, be nonempty, and contain only finite values.
/// * `y` - Second observation series; must match `x.len()`, be nonempty, and contain only finite values.
///
/// # Errors
///
/// * Returns [`crate::Error::Validation`] if `x` and `y` differ in length or are empty.
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   if any observation is non-finite.
/// * Returns [`crate::Error::Internal`] if reconstruction overflows, underflows,
///   or yields a magnitude outside `(0.0, 1.0]`.
pub fn pearson(x: &[f64], y: &[f64]) -> crate::Result<Option<f64>> {
    let pair = exact_pair(x, y)?;
    if pair.sxx.is_zero() || pair.syy.is_zero() {
        return Ok(None);
    }
    if pair.sxy.is_zero() {
        return Ok(Some(0.0));
    }
    let square = (&pair.sxy * &pair.sxy) / (&pair.sxx * &pair.syy);
    let mag = rational_sqrt(&square)?;
    if !(0.0..=1.0).contains(&mag) || mag == 0.0 {
        return Err(crate::Error::Internal(format!(
            "exact Pearson reconstruction yielded invalid magnitude {mag}"
        )));
    }
    let signed = if pair.sxy.is_negative() { -mag } else { mag };
    Ok(Some(normalize_zero(signed)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covariance_cancellation_keeps_a_representable_subnormal_correlation() {
        let rho = pearson(&[1e308, 0.0, 1.0], &[0.0, 1.0, -1.0])
            .expect("exact pearson should succeed")
            .expect("non-constant inputs yield correlation");
        // Sxy=-1 and sqrt(Sxx*Syy) is asymptotically 2e308/sqrt(3).
        let expected = -(3.0_f64.sqrt() / 2.0) / 1e308;
        assert!(rho < 0.0);
        assert!((rho / expected - 1.0).abs() < 1e-14);
    }
}
