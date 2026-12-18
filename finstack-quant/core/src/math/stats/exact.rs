//! Exact binary-rational reconstruction for cancellation-sensitive statistics.
//!
//! Ordinary kernels use shifted, power-of-two scaled floating-point arithmetic.
//! These helpers retain binary64 observations as exact `BigRational` values
//! when reconstructing near-cancelled means, covariances, quantiles, or quotients
//! before a single final rounding back to `f64`.

use super::{ldexp, normalize_zero};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

/// Sum finite binary64 amounts exactly, retaining cancellation and subnormal
/// residuals until the caller has applied any further weights or divisors.
///
/// # Arguments
///
/// * `values` - Observations in a common unit, each with weight one. An empty
///   slice has sum zero. No rounding or range restriction applies to the total.
///
/// # Errors
///
/// Rejects non-finite observations or counts above the statistics limit of 2^53.
pub fn sum(values: &[f64]) -> crate::Result<BigRational> {
    super::validate_finite_slice(values)?;
    if values.is_empty() {
        return Ok(BigRational::zero());
    }
    Ok(dyadic_mean(values, None) * BigInt::from(values.len()))
}

/// Exact sum with one integer accumulation and no per-observation GCDs.
#[cold]
pub(crate) fn dyadic_sum(values: &[f64]) -> BigRational {
    use num_traits::Float;

    let Some(base_exp) = values
        .iter()
        .copied()
        .filter(|&x| x != 0.0)
        .map(|x| Float::integer_decode(x).1)
        .min()
    else {
        return BigRational::zero();
    };
    let units = |x: f64| {
        if x == 0.0 {
            return BigInt::zero();
        }
        let (mant, exp, sign) = Float::integer_decode(x);
        BigInt::from((mant as i64) * i64::from(sign)) << ((exp - base_exp) as usize)
    };
    let sum: BigInt = values.iter().copied().map(units).sum();
    if base_exp >= 0 {
        BigRational::from_integer(sum << (base_exp as usize))
    } else {
        BigRational::new(sum, BigInt::one() << ((-base_exp) as usize))
    }
}

/// Exact dot product `Σ lhs[i] * rhs[i]` with one integer accumulation.
#[cold]
pub(crate) fn exact_dot(lhs: &[f64], rhs: &[f64]) -> crate::Result<BigRational> {
    use num_traits::Float;

    if lhs.len() != rhs.len() {
        return Err(crate::InputError::DimensionMismatch.into());
    }
    super::validate_finite_slice(lhs)?;
    super::validate_finite_slice(rhs)?;
    let base_exp = lhs
        .iter()
        .zip(rhs)
        .filter(|&(&a, &b)| a != 0.0 && b != 0.0)
        .map(|(&a, &b)| {
            i32::from(Float::integer_decode(a).1) + i32::from(Float::integer_decode(b).1)
        })
        .min();
    let Some(base_exp) = base_exp else {
        return Ok(BigRational::zero());
    };
    let mut sum = BigInt::zero();
    for (&a, &b) in lhs.iter().zip(rhs) {
        if a == 0.0 || b == 0.0 {
            continue;
        }
        let (ma, ea, sa) = Float::integer_decode(a);
        let (mb, eb, sb) = Float::integer_decode(b);
        let prod =
            BigInt::from((ma as i64) * i64::from(sa)) * BigInt::from((mb as i64) * i64::from(sb));
        let shift = (i32::from(ea) + i32::from(eb) - base_exp) as usize;
        sum += prod << shift;
    }
    if base_exp >= 0 {
        Ok(BigRational::from_integer(sum << (base_exp as usize)))
    } else {
        Ok(BigRational::new(
            sum,
            BigInt::one() << ((-base_exp) as usize),
        ))
    }
}

/// Exact mean with one integer accumulation and no per-observation GCDs.
///
/// # Arguments
///
/// * `whole` - Nonempty, validated finite observations of equal unit weight.
/// * `boundary` - Optional additional observation and the numerator and binary
///   shift of its fractional weight, `(value, numerator, shift)` for a weight
///   of `numerator / 2^shift`.
#[cold]
pub(super) fn dyadic_mean(whole: &[f64], boundary: Option<(f64, u128, u32)>) -> BigRational {
    use num_traits::Float;

    let (extra, frac_num, frac_shift) = boundary.unwrap_or_default();
    let Some(base_exp) = whole
        .iter()
        .copied()
        .chain([extra])
        .filter(|&x| x != 0.0)
        .map(|x| Float::integer_decode(x).1)
        .min()
    else {
        return BigRational::zero();
    };

    // Express all observations in units of 2^base_exp. Binary64 significands
    // fit in 53 bits, but their products with a tail weight can exceed u128.
    let units = |x: f64| {
        if x == 0.0 {
            return BigInt::zero();
        }
        let (mant, exp, sign) = Float::integer_decode(x);
        BigInt::from((mant as i64) * i64::from(sign)) << ((exp - base_exp) as usize)
    };
    let sum: BigInt = whole.iter().copied().map(units).sum();
    let fraction = BigInt::from(frac_num);
    let numerator = (sum << frac_shift) + units(extra) * &fraction;
    let denominator = (BigInt::from(whole.len()) << frac_shift) + fraction;
    if base_exp >= 0 {
        BigRational::new(numerator << (base_exp as usize), denominator)
    } else {
        BigRational::new(numerator, denominator << ((-base_exp) as usize))
    }
}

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

/// Normalized central-moment power sums computed in exact binary64 rationals.
#[derive(Clone, Debug)]
pub struct ExactCentralMoments {
    /// Power-of-two shift exponent applied to normalize magnitudes.
    pub exponent: i32,
    /// Exact observation count `N`.
    pub count: BigRational,
    /// Exact normalized sample mean in `2^-exponent` units.
    pub mean: BigRational,
    /// Exact maximum normalized absolute deviation `max |x_i/2^exp - mean|`.
    /// Zero when all observations are identical.
    pub max_deviation: BigRational,
    /// Exact sum of squared deviations normalized by `max_deviation`.
    pub second: BigRational,
    /// Exact sum of cubed deviations normalized by `max_deviation` (zero when
    /// `shape_order < 3`).
    pub third: BigRational,
    /// Exact sum of fourth-power deviations normalized by `max_deviation` (zero
    /// when `shape_order < 4`).
    pub fourth: BigRational,
}

/// Compute exact binary64-rational normalized central-moment power sums up to
/// `shape_order` (2, 3, or 4).
///
/// # Arguments
///
/// * `xs` - Nonempty finite binary64 observations.
/// * `shape_order` - Highest central moment power to accumulate (`2`, `3`, or `4`).
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   if any observation is non-finite.
/// * Returns [`crate::Error::Validation`] if `xs` is empty.
pub fn exact_central_moments(xs: &[f64], shape_order: u8) -> crate::Result<ExactCentralMoments> {
    if xs.is_empty() {
        return Err(crate::Error::Validation(
            "exact_central_moments requires at least one observation".into(),
        ));
    }
    let magnitude = xs.iter().map(|x| x.abs()).fold(0.0, f64::max);
    let exponent = if magnitude == 0.0 {
        0
    } else {
        (((magnitude.to_bits() >> 52) & 0x7ff) as i32 - 1023).max(-1022)
    };
    let scale = BigRational::from_integer(BigInt::from(2)).pow(exponent);
    let data: Vec<BigRational> = xs
        .iter()
        .map(|&x| rational(x).map(|r| r / &scale))
        .collect::<crate::Result<_>>()?;
    let count = BigRational::from_integer(BigInt::from(xs.len()));
    let mean = data.iter().cloned().sum::<BigRational>() / &count;
    let deviations: Vec<BigRational> = data.iter().map(|x| x - &mean).collect();
    let max_deviation = deviations
        .iter()
        .map(Signed::abs)
        .max()
        .unwrap_or_else(BigRational::zero);
    if max_deviation.is_zero() {
        return Ok(ExactCentralMoments {
            exponent,
            count,
            mean,
            max_deviation,
            second: BigRational::zero(),
            third: BigRational::zero(),
            fourth: BigRational::zero(),
        });
    }
    let mut second = BigRational::zero();
    let mut third = BigRational::zero();
    let mut fourth = BigRational::zero();
    for deviation in deviations {
        let delta = deviation / &max_deviation;
        let square = &delta * &delta;
        second += &square;
        if shape_order >= 3 {
            third += &square * &delta;
        }
        if shape_order >= 4 {
            fourth += &square * &square;
        }
    }
    Ok(ExactCentralMoments {
        exponent,
        count,
        mean,
        max_deviation,
        second,
        third,
        fourth,
    })
}

/// Reconstruct exact binary64-rational Fisher-adjusted (Type 2 / G1) sample skewness.
///
/// Returns `Ok(None)` when `xs.len() < 3` or all observations are identical.
///
/// # Arguments
///
/// * `xs` - Finite observations whose Fisher G1 skewness is required.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   if any observation is non-finite.
/// * Returns [`crate::Error::Internal`] if reconstruction overflows or underflows
///   a nonzero result outside the finite binary64 range.
pub fn skewness(xs: &[f64]) -> crate::Result<Option<f64>> {
    if xs.len() < 3 {
        for &x in xs {
            let _ = rational(x)?;
        }
        return Ok(None);
    }
    let m = exact_central_moments(xs, 3)?;
    if m.max_deviation.is_zero() {
        return Ok(None);
    }
    if m.third.is_zero() {
        return Ok(Some(0.0));
    }
    let second_sqrt = rational_sqrt(&m.second)?;
    let n = xs.len() as f64;
    let adjustment = n * (n - 1.0).sqrt() / (n - 2.0);
    let value =
        rational_to_f64(&(m.third * rational(adjustment)? / (&m.second * rational(second_sqrt)?)))?;
    Ok(Some(normalize_zero(value)))
}

/// Reconstruct exact binary64-rational Fisher-adjusted (Type 2 / G2) sample excess kurtosis.
///
/// Uses zero as the normal reference. Returns `Ok(None)` when `xs.len() < 4`
/// or all observations are identical.
///
/// # Arguments
///
/// * `xs` - Finite observations whose Fisher G2 excess kurtosis is required.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   if any observation is non-finite.
/// * Returns [`crate::Error::Internal`] if reconstruction overflows or underflows
///   a nonzero result outside the finite binary64 range.
pub fn excess_kurtosis(xs: &[f64]) -> crate::Result<Option<f64>> {
    if xs.len() < 4 {
        for &x in xs {
            let _ = rational(x)?;
        }
        return Ok(None);
    }
    let m = exact_central_moments(xs, 4)?;
    if m.max_deviation.is_zero() {
        return Ok(None);
    }
    let one = BigRational::one();
    let two = BigRational::from_integer(BigInt::from(2));
    let three = BigRational::from_integer(BigInt::from(3));
    let six = BigRational::from_integer(BigInt::from(6));
    let ratio = &m.count * m.fourth / (&m.second * &m.second);
    let kurt = (&m.count - &one) * ((&m.count + &one) * (ratio - &three) + six)
        / ((&m.count - &two) * (&m.count - &three));
    let value = rational_to_f64(&kurt)?;
    Ok(Some(normalize_zero(value)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_sum_retains_tiny_residuals_and_accepts_empty_slices() {
        assert_eq!(sum(&[]).expect("empty sum"), BigRational::zero());
        let u = f64::from_bits(1);
        let xs = [f64::MAX, u, f64::MAX, -f64::MAX, -f64::MAX];
        assert_eq!(sum(&xs).expect("exact sum"), rational(u).expect("finite"));
        assert!(sum(&[1.0, f64::NAN]).is_err());
        assert!(sum(&[f64::INFINITY]).is_err());
    }

    #[test]
    fn covariance_cancellation_keeps_a_representable_subnormal_correlation() {
        let rho = pearson(&[1e308, 0.0, 1.0], &[0.0, 1.0, -1.0])
            .expect("exact pearson should succeed")
            .expect("non-constant inputs yield correlation");
        // Pearson correlation evaluated with 740-digit Decimal arithmetic
        // on the binary64 inputs, then rounded once to binary64.
        let expected = -8.660254037844386e-309;
        assert!(rho < 0.0);
        assert!((rho - expected).abs() < 1e-14 * expected.abs());
    }
}
