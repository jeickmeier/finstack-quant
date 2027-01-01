//! Two-pass batch moments: mean, variance, covariance, correlation and beta.

use super::exact::dyadic_mean;
use super::numerics::pow2_normal;
use super::{MAX_EXACT_COUNT, frexp_exp, ldexp, normalize_zero};
use crate::math::interp::exact_f64_eq;
use crate::math::summation::NeumaierAccumulator;
use num_traits::{ToPrimitive, Zero};

#[inline]
pub(super) fn scale_by_neg_exp(x: f64, exp: i32, inv_scale: Option<f64>) -> f64 {
    if let Some(inv) = inv_scale {
        let y = x * inv;
        if y == 0.0 && x != 0.0 { 0.0 } else { y }
    } else {
        ldexp(x, -exp)
    }
}

/// Fused single-pass validation, constant check, and range summary.
pub(super) enum SliceScan {
    Empty,
    Constant(f64),
    Varying {
        first: f64,
        lo: f64,
        hi: f64,
        max_abs: f64,
        max_diff: f64,
        diff_overflow: bool,
    },
}

pub(super) fn scan_slice(xs: &[f64]) -> crate::Result<SliceScan> {
    if xs.len() > MAX_EXACT_COUNT {
        return Err(crate::Error::Validation(format!(
            "Sample count {} exceeds maximum exact count {MAX_EXACT_COUNT}",
            xs.len()
        )));
    }
    let Some(&raw_first) = xs.first() else {
        return Ok(SliceScan::Empty);
    };
    if !raw_first.is_finite() {
        return Err(crate::InputError::NonFiniteValue {
            kind: crate::NonFiniteKind::classify(raw_first),
        }
        .into());
    }
    let first = normalize_zero(raw_first);
    let mut lo = raw_first;
    let mut hi = raw_first;
    for &x in &xs[1..] {
        if !x.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(x),
            }
            .into());
        }
        lo = lo.min(x);
        hi = hi.max(x);
    }
    if exact_f64_eq(lo, hi) {
        Ok(SliceScan::Constant(first))
    } else {
        // Subtraction of a fixed origin is monotone, even where the endpoint
        // difference overflows. Only the extremes can determine the range.
        let max_diff = (hi - first).max(first - lo);
        Ok(SliceScan::Varying {
            first,
            lo,
            hi,
            max_abs: lo.abs().max(hi.abs()),
            max_diff,
            diff_overflow: !max_diff.is_finite(),
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct ScaledSliceMoments {
    origin: f64,
    pub(super) exp: i32,
    mean_z: f64,
    sum_r: f64,
    pub(super) ss_z: f64,
    origin_overflow: bool,
}

/// Compute shifted, power-of-two scaled compensated mean and centered second moment
/// for a validated non-constant finite slice of length >= 2 using pre-scanned bounds.
fn scaled_slice_moments_from_scan(
    xs: &[f64],
    first: f64,
    max_diff: f64,
    diff_overflow: bool,
) -> crate::Result<ScaledSliceMoments> {
    let n = xs.len() as f64;
    let (origin, exp) = if diff_overflow {
        (0.0, 1024)
    } else {
        (first, frexp_exp(max_diff))
    };
    let inv_scale = pow2_normal(-exp);

    let mut acc_z = NeumaierAccumulator::new();
    for &x in xs {
        acc_z.add(scale_by_neg_exp(x - origin, exp, inv_scale))?;
    }
    let sum_z = acc_z.get_total()?;
    let mean_z = sum_z / n;

    let mut acc_r = NeumaierAccumulator::new();
    let mut acc_sq = NeumaierAccumulator::new();
    for &x in xs {
        let r = scale_by_neg_exp(x - origin, exp, inv_scale) - mean_z;
        acc_r.add(r)?;
        acc_sq.add(r * r)?;
    }
    let sum_r = acc_r.get_total()?;
    let sum_sq = acc_sq.get_total()?;
    let ss_z = sum_sq - (sum_r * sum_r) / n;
    if !ss_z.is_finite() || ss_z <= 0.0 {
        return Err(crate::Error::Internal(
            "Centered second moment failed to remain finite and strictly positive".into(),
        ));
    }

    Ok(ScaledSliceMoments {
        origin,
        exp,
        mean_z,
        sum_r,
        ss_z,
        origin_overflow: diff_overflow,
    })
}

#[cold]
fn exact_mean(xs: &[f64]) -> crate::Result<f64> {
    // The arithmetic mean allows a final rounding to zero, unlike tail means.
    dyadic_mean(xs, None)
        .to_f64()
        .map(normalize_zero)
        .ok_or_else(|| crate::Error::Internal("Arithmetic mean could not be reconstructed".into()))
}

fn mean_from_scan(xs: &[f64], max_abs: f64) -> crate::Result<f64> {
    let exp = frexp_exp(max_abs);
    let inv_scale = pow2_normal(-exp);
    let mut acc = NeumaierAccumulator::new();
    let mut abs_sum = 0.0;
    for &x in xs {
        let scaled = scale_by_neg_exp(x, exp, inv_scale);
        // Cancellation can expose even the lowest bit lost to scaling.
        if scaled.abs() <= f64::MIN_POSITIVE && x != 0.0 && !exact_f64_eq(ldexp(scaled, exp), x) {
            return exact_mean(xs);
        }
        abs_sum += scaled.abs();
        acc.add(scaled)?;
    }
    let (sum, c) = acc.sum_and_compensation();
    let hi = sum + c;
    if !hi.is_finite() {
        return Err(crate::Error::Internal(
            "Arithmetic mean overflowed to a non-finite value".into(),
        ));
    }
    // The compensation can itself lose a smaller term before it cancels.
    // Use the same cancellation guard as scaled_sum, but keep the exact
    // total through division so a mean never needs the raw sum to fit.
    if hi.abs() <= f64::EPSILON.sqrt() * abs_sum {
        return exact_mean(xs);
    }
    let lo = if sum.abs() >= c.abs() {
        (sum - hi) + c
    } else {
        (c - hi) + sum
    };
    let n = xs.len() as f64;
    let q_hi = hi / n;
    if q_hi.abs() <= f64::MIN_POSITIVE && hi != 0.0 {
        return exact_mean(xs);
    }
    let rem = (-q_hi).mul_add(n, hi) + lo;
    let m = ldexp(q_hi + rem / n, exp);
    // Rounding the quotient before restoring the scale can turn a
    // non-tie into a tie at the last subnormal bit.
    if m.abs() <= f64::MIN_POSITIVE {
        return exact_mean(xs);
    }
    if !m.is_finite() {
        return Err(crate::Error::Internal(
            "Arithmetic mean overflowed to a non-finite value".into(),
        ));
    }
    Ok(normalize_zero(m))
}

/// Arithmetic mean using power-of-two scaled Neumaier summation with exact
/// recovery on severe cancellation or loss of precision near underflow.
///
/// Validates that all inputs are finite and that the slice length does not
/// exceed the exact binary64 count limit (`2^53`). Returns `Ok(None)` when `xs`
/// is empty.
///
/// # Arguments
///
/// * `xs` - Observations to average. All entries must be finite.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `xs` is `NaN` or infinite.
/// * Returns [`crate::Error::Validation`] if `xs.len()` exceeds the exact count
///   limit (`2^53`).
/// * Returns [`crate::Error::Internal`] if the scaled result cannot be
///   reconstructed as a finite `f64`.
pub fn mean(xs: &[f64]) -> crate::Result<Option<f64>> {
    match scan_slice(xs)? {
        SliceScan::Empty => Ok(None),
        SliceScan::Constant(c) => Ok(Some(c)),
        SliceScan::Varying { max_abs, .. } => Ok(Some(mean_from_scan(xs, max_abs)?)),
    }
}

/// Sample variance (unbiased, `n - 1` denominator) using shifted, scaled
/// two-pass compensated summation.
///
/// Validates all observations up front. Returns `Ok(None)` when `xs` has fewer
/// than two observations, and `Ok(Some(0.0))` when `xs.len() >= 2` and all
/// observations are identical.
///
/// # Arguments
///
/// * `xs` - Sample observations whose unbiased variance is required.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `xs` is `NaN` or infinite.
/// * Returns [`crate::Error::Validation`] if `xs.len()` exceeds the exact count
///   limit (`2^53`).
/// * Returns [`crate::Error::Internal`] if a non-constant sample's variance
///   overflows or underflows to a non-finite or zero `f64`.
pub fn variance(xs: &[f64]) -> crate::Result<Option<f64>> {
    let scan = scan_slice(xs)?;
    if xs.len() < 2 {
        return Ok(None);
    }
    let SliceScan::Varying {
        first,
        max_diff,
        diff_overflow,
        ..
    } = scan
    else {
        return Ok(Some(0.0));
    };
    let m = scaled_slice_moments_from_scan(xs, first, max_diff, diff_overflow)?;
    let var = ldexp(m.ss_z / (xs.len() - 1) as f64, 2 * m.exp);
    if !var.is_finite() || var <= 0.0 {
        return Err(crate::Error::Internal(
            "Sample variance overflowed or underflowed out of the positive finite range".into(),
        ));
    }
    Ok(Some(var))
}

/// Population variance (`n` denominator) using shifted, scaled two-pass
/// compensated summation.
///
/// Validates all observations up front. Returns `Ok(None)` when `xs` is empty,
/// and `Ok(Some(0.0))` when `xs` has one element or all elements are equal.
///
/// # Arguments
///
/// * `xs` - Complete population of observations.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `xs` is `NaN` or infinite.
/// * Returns [`crate::Error::Validation`] if `xs.len()` exceeds the exact count
///   limit (`2^53`).
/// * Returns [`crate::Error::Internal`] if a non-constant sample's population
///   variance overflows or underflows out of the positive finite range.
pub fn population_variance(xs: &[f64]) -> crate::Result<Option<f64>> {
    match scan_slice(xs)? {
        SliceScan::Empty => Ok(None),
        SliceScan::Constant(_) => Ok(Some(0.0)),
        SliceScan::Varying {
            first,
            max_diff,
            diff_overflow,
            ..
        } => {
            let m = scaled_slice_moments_from_scan(xs, first, max_diff, diff_overflow)?;
            let var = ldexp(m.ss_z / xs.len() as f64, 2 * m.exp);
            if !var.is_finite() || var <= 0.0 {
                return Err(crate::Error::Internal(
                    "Population variance overflowed or underflowed out of the positive finite range"
                        .into(),
                ));
            }
            Ok(Some(var))
        }
    }
}

/// Sample standard deviation (square root of unbiased sample variance) using
/// shifted, scaled moments without materializing squared variance first.
/// At the range limits, round the root once from the exact centered sum.
///
/// Validates all observations up front. Returns `Ok(None)` when `xs` has fewer
/// than two observations, and `Ok(Some(0.0))` when all observations are equal.
///
/// # Arguments
///
/// * `xs` - Sample observations whose unbiased sample standard deviation is required.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `xs` is `NaN` or infinite.
/// * Returns [`crate::Error::Validation`] if `xs.len()` exceeds the exact count
///   limit (`2^53`).
/// * Returns [`crate::Error::Internal`] if a non-constant sample's standard
///   deviation overflows or underflows out of the positive finite range.
pub fn std_dev(xs: &[f64]) -> crate::Result<Option<f64>> {
    let scan = scan_slice(xs)?;
    if xs.len() < 2 {
        return Ok(None);
    }
    let SliceScan::Varying {
        first,
        max_diff,
        diff_overflow,
        ..
    } = scan
    else {
        return Ok(Some(0.0));
    };
    let m = scaled_slice_moments_from_scan(xs, first, max_diff, diff_overflow)?;
    let sd = ldexp((m.ss_z / (xs.len() - 1) as f64).sqrt(), m.exp);
    if !sd.is_finite() || sd <= f64::MIN_POSITIVE || sd >= f64::MAX / 2.0 {
        // Rounding the scaled root before restoring its exponent can
        // create a false tie on the subnormal grid or cross the range limit.
        return super::exact::sample_volatility(xs, 1.0).map(Some);
    }
    Ok(Some(sd))
}

/// Population standard deviation (square root of population variance, `n`
/// denominator) using shifted, scaled moments without materializing squared
/// variance first.
///
/// Validates all observations up front. Returns `Ok(None)` when `xs` is empty,
/// and `Ok(Some(0.0))` when `xs` has one element or all elements are equal.
///
/// # Arguments
///
/// * `xs` - Complete population of finite observations.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `xs` is `NaN` or infinite.
/// * Returns [`crate::Error::Validation`] if `xs.len()` exceeds the exact count
///   limit (`2^53`).
/// * Returns [`crate::Error::Internal`] if a non-constant sample's population
///   standard deviation overflows or underflows out of the positive finite range.
pub fn population_std(xs: &[f64]) -> crate::Result<Option<f64>> {
    match scan_slice(xs)? {
        SliceScan::Empty => Ok(None),
        SliceScan::Constant(_) => Ok(Some(0.0)),
        SliceScan::Varying {
            first,
            max_diff,
            diff_overflow,
            ..
        } => {
            let m = scaled_slice_moments_from_scan(xs, first, max_diff, diff_overflow)?;
            let sd = ldexp((m.ss_z / xs.len() as f64).sqrt(), m.exp);
            if !sd.is_finite() || sd <= 0.0 {
                return Err(crate::Error::Internal(
                    "Population standard deviation overflowed or underflowed out of the positive finite range"
                        .into(),
                ));
            }
            Ok(Some(sd))
        }
    }
}

/// Fisher-adjusted (Type 2 / G1) sample skewness using origin-shifted,
/// power-of-two scaled moments with exact rational fallback under cancellation.
///
/// Validates all observations up front. Returns `Ok(None)` when `xs.len() < 3`
/// or all observations are identical.
///
/// # Arguments
///
/// * `xs` - Finite sample observations whose Fisher G1 skewness is required.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `xs` is `NaN` or infinite.
/// * Returns [`crate::Error::Validation`] if `xs.len()` exceeds the exact count
///   limit (`2^53`).
/// * Returns [`crate::Error::Internal`] if numerical evaluation yields a
///   non-finite value or underflows a nonzero skewness outside binary64 range.
pub fn skewness(xs: &[f64]) -> crate::Result<Option<f64>> {
    let scan = scan_slice(xs)?;
    if xs.len() < 3 {
        return Ok(None);
    }
    let SliceScan::Varying {
        first,
        max_diff,
        diff_overflow,
        ..
    } = scan
    else {
        return Ok(None);
    };
    let m = scaled_slice_moments_from_scan(xs, first, max_diff, diff_overflow)?;
    if m.origin_overflow {
        return super::exact::skewness(xs);
    }
    let n = xs.len() as f64;
    let shift = m.sum_r / n;
    let inv_scale = pow2_normal(-m.exp);
    let mut acc_sq = NeumaierAccumulator::new();
    let mut acc_cu = NeumaierAccumulator::new();
    let mut abs_cu = 0.0_f64;
    for &x in xs {
        let d = (scale_by_neg_exp(x - m.origin, m.exp, inv_scale) - m.mean_z) - shift;
        let sq = d * d;
        let cu = sq * d;
        acc_sq.add(sq)?;
        acc_cu.add(cu)?;
        abs_cu += cu.abs();
    }
    let m2 = acc_sq.get_total()?;
    let m3 = acc_cu.get_total()?;
    let denom = m2 * m2.sqrt();
    let adj = n * (n - 1.0).sqrt() / (n - 2.0);
    let g1 = if denom.is_finite() && denom > 0.0 {
        adj * m3 / denom
    } else {
        f64::NAN
    };
    if !g1.is_finite() || m3.abs() <= f64::EPSILON.sqrt() * abs_cu {
        return super::exact::skewness(xs);
    }
    Ok(Some(normalize_zero(g1)))
}

/// Fisher-adjusted (Type 2 / G2) sample excess kurtosis (normal = 0.0) using
/// origin-shifted, power-of-two scaled moments with exact rational fallback
/// under cancellation.
///
/// Validates all observations up front. Returns `Ok(None)` when `xs.len() < 4`
/// or all observations are identical.
///
/// # Arguments
///
/// * `xs` - Finite sample observations whose Fisher G2 excess kurtosis is required.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `xs` is `NaN` or infinite.
/// * Returns [`crate::Error::Validation`] if `xs.len()` exceeds the exact count
///   limit (`2^53`).
/// * Returns [`crate::Error::Internal`] if numerical evaluation yields a
///   non-finite value or underflows a nonzero excess kurtosis outside binary64 range.
pub fn excess_kurtosis(xs: &[f64]) -> crate::Result<Option<f64>> {
    let scan = scan_slice(xs)?;
    if xs.len() < 4 {
        return Ok(None);
    }
    let SliceScan::Varying {
        first,
        max_diff,
        diff_overflow,
        ..
    } = scan
    else {
        return Ok(None);
    };
    let m = scaled_slice_moments_from_scan(xs, first, max_diff, diff_overflow)?;
    if m.origin_overflow {
        return super::exact::excess_kurtosis(xs);
    }
    let n = xs.len() as f64;
    let shift = m.sum_r / n;
    let inv_scale = pow2_normal(-m.exp);
    let mut acc_sq = NeumaierAccumulator::new();
    let mut acc_fourth = NeumaierAccumulator::new();
    for &x in xs {
        let d = (scale_by_neg_exp(x - m.origin, m.exp, inv_scale) - m.mean_z) - shift;
        let sq = d * d;
        acc_sq.add(sq)?;
        acc_fourth.add(sq * sq)?;
    }
    let m2 = acc_sq.get_total()?;
    let m4 = acc_fourth.get_total()?;
    let m2_sq = m2 * m2;
    let ratio = if m2_sq.is_finite() && m2_sq > 0.0 {
        n * m4 / m2_sq
    } else {
        f64::NAN
    };
    let numer = (n + 1.0) * (ratio - 3.0) + 6.0;
    let g2 = (n - 1.0) * numer / ((n - 2.0) * (n - 3.0));
    let cancel_scale = (n + 1.0) * ratio.abs() + 3.0 * (n - 1.0);
    if !g2.is_finite() || numer.abs() <= f64::EPSILON.sqrt() * cancel_scale {
        return super::exact::excess_kurtosis(xs);
    }
    Ok(Some(normalize_zero(g2)))
}

/// Return `(mean, variance)` pair with fieldwise `Option` availability.
///
/// Uses the canonical shifted, scaled estimators so empty input returns
/// `(None, None)`, a singleton returns `(Some(x0), None)`, and two or more
/// finite observations return `(Some(mean), Some(variance))`.
///
/// # Arguments
///
/// * `xs` - Sample observations used for both statistics.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `xs` is `NaN` or infinite.
/// * Returns [`crate::Error::Validation`] if `xs.len()` exceeds the exact count
///   limit (`2^53`).
/// * Returns [`crate::Error::Internal`] if either requested estimate cannot be
///   represented as a valid finite `f64`.
pub fn mean_var(xs: &[f64]) -> crate::Result<(Option<f64>, Option<f64>)> {
    match scan_slice(xs)? {
        SliceScan::Empty => Ok((None, None)),
        SliceScan::Constant(c) => {
            if xs.len() < 2 {
                Ok((Some(c), None))
            } else {
                Ok((Some(c), Some(0.0)))
            }
        }
        SliceScan::Varying {
            first,
            max_abs,
            max_diff,
            diff_overflow,
            ..
        } => {
            let m_val = mean_from_scan(xs, max_abs)?;
            let moments = scaled_slice_moments_from_scan(xs, first, max_diff, diff_overflow)?;
            let var = ldexp(moments.ss_z / (xs.len() - 1) as f64, 2 * moments.exp);
            if !var.is_finite() || var <= 0.0 {
                return Err(crate::Error::Internal(
                    "Sample variance overflowed or underflowed out of the positive finite range"
                        .into(),
                ));
            }
            Ok((Some(m_val), Some(var)))
        }
    }
}

/// Minimum finite observation, ignoring `NaN` and infinite entries.
///
/// Returns `None` when no finite observation exists. Does not validate sample
/// integrity; use ordinary statistical estimators when non-finite inputs
/// must be rejected.
///
/// # Arguments
///
/// * `xs` - Observations to inspect for the smallest finite entry.
#[must_use]
pub fn finite_min(xs: &[f64]) -> Option<f64> {
    let mut min: Option<f64> = None;
    for &x in xs {
        if x.is_finite() {
            min = Some(match min {
                Some(cur) if cur <= x => cur,
                _ => normalize_zero(x),
            });
        }
    }
    min
}

/// Maximum finite observation, ignoring `NaN` and infinite entries.
///
/// Returns `None` when no finite observation exists. Does not validate sample
/// integrity; use ordinary statistical estimators when non-finite inputs
/// must be rejected.
///
/// # Arguments
///
/// * `xs` - Observations to inspect for the largest finite entry.
#[must_use]
pub fn finite_max(xs: &[f64]) -> Option<f64> {
    let mut max: Option<f64> = None;
    for &x in xs {
        if x.is_finite() {
            max = Some(match max {
                Some(cur) if cur >= x => cur,
                _ => normalize_zero(x),
            });
        }
    }
    max
}

/// Count finite observations, excluding `NaN` and infinite entries.
///
/// # Arguments
///
/// * `xs` - Observations to inspect. Only finite floating-point values are counted.
#[must_use]
pub fn finite_count(xs: &[f64]) -> usize {
    xs.iter().copied().filter(|x| x.is_finite()).count()
}

struct PairedScaledMoments {
    exp_x: i32,
    exp_y: i32,
    ss_zx: f64,
    ss_zy: f64,
    cp_z: f64,
}

fn paired_scaled_moments(
    x: &[f64],
    y: &[f64],
    scan_x: (f64, f64, bool),
    scan_y: (f64, f64, bool),
) -> crate::Result<PairedScaledMoments> {
    let mx = scaled_slice_moments_from_scan(x, scan_x.0, scan_x.1, scan_x.2)?;
    let my = scaled_slice_moments_from_scan(y, scan_y.0, scan_y.1, scan_y.2)?;
    let n = x.len() as f64;
    let inv_x = pow2_normal(-mx.exp);
    let inv_y = pow2_normal(-my.exp);
    let mut acc_cp = NeumaierAccumulator::new();
    for (&xi, &yi) in x.iter().zip(y.iter()) {
        let rx = scale_by_neg_exp(xi - mx.origin, mx.exp, inv_x) - mx.mean_z;
        let ry = scale_by_neg_exp(yi - my.origin, my.exp, inv_y) - my.mean_z;
        acc_cp.add(rx * ry)?;
    }
    let cp_z = acc_cp.get_total()? - (mx.sum_r * my.sum_r) / n;
    if !cp_z.is_finite() {
        return Err(crate::Error::Internal(
            "Paired co-moment overflowed to a non-finite value".into(),
        ));
    }
    Ok(PairedScaledMoments {
        exp_x: mx.exp,
        exp_y: my.exp,
        ss_zx: mx.ss_z,
        ss_zy: my.ss_z,
        cp_z,
    })
}

/// Sample covariance (unbiased, `n - 1` denominator) between two equal-length
/// finite slices.
///
/// Validates length equality and finiteness of both slices before checking `n < 2`.
/// Returns `Ok(None)` when fewer than two paired observations are supplied, and
/// `Ok(Some(0.0))` when either slice is constant.
///
/// # Arguments
///
/// * `x` - First observation series, paired element-by-element with `y`.
/// * `y` - Second observation series, matching `x.len()`.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::DimensionMismatch`]
///   if `x.len() != y.len()`.
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `x` or `y` is `NaN` or infinite.
/// * Returns [`crate::Error::Validation`] if `x.len()` exceeds the exact count
///   limit (`2^53`).
/// * Returns [`crate::Error::Internal`] if a nonzero co-moment cannot be scaled
///   back to a nonzero finite covariance.
pub fn covariance(x: &[f64], y: &[f64]) -> crate::Result<Option<f64>> {
    if x.len() != y.len() {
        return Err(crate::InputError::DimensionMismatch.into());
    }
    let sx = scan_slice(x)?;
    let sy = scan_slice(y)?;
    if x.len() < 2 {
        return Ok(None);
    }
    let (
        SliceScan::Varying {
            first: fx,
            max_diff: mdx,
            diff_overflow: ox,
            ..
        },
        SliceScan::Varying {
            first: fy,
            max_diff: mdy,
            diff_overflow: oy,
            ..
        },
    ) = (sx, sy)
    else {
        return Ok(Some(0.0));
    };
    let p = paired_scaled_moments(x, y, (fx, mdx, ox), (fy, mdy, oy))?;
    let denom = p.ss_zx.sqrt() * p.ss_zy.sqrt();
    let raw = p.cp_z / (x.len() - 1) as f64;
    // The exponents of finite binary64 differences lie in [-1073, 1024].
    let cov = ldexp(raw, p.exp_x + p.exp_y);
    // At a range boundary, even a well-conditioned product can round twice,
    // first in the shifted coordinates and then on the subnormal grid.
    // Resolve the entire top binade too. Rounding in the centered sums can
    // put an overflowing result several ulps below MAX.
    if !denom.is_finite()
        || denom <= 0.0
        || p.cp_z.abs() <= f64::EPSILON.sqrt() * denom
        || !cov.is_normal()
        || cov.abs() > f64::MAX / 2.0
    {
        let sum = super::exact::exact_pair(x, y)?.sxy;
        return super::exact::rational_to_f64(&(sum / num_bigint::BigInt::from(x.len() - 1)))
            .map(Some);
    }
    Ok(Some(normalize_zero(cov)))
}

/// Pearson correlation coefficient between two equal-length finite slices.
///
/// Validates length equality and finiteness of both slices before checking
/// sample count or constant-series rules. Returns `Ok(None)` when `x.len() < 2`
/// or either series is constant. Never clamps values outside `[-1, 1]`.
///
/// # Arguments
///
/// * `x` - First observation series, paired element-by-element with `y`.
/// * `y` - Second observation series, matching `x.len()`.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::DimensionMismatch`]
///   if `x.len() != y.len()`.
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `x` or `y` is `NaN` or infinite.
/// * Returns [`crate::Error::Validation`] if `x.len()` exceeds the exact count
///   limit (`2^53`).
/// * Returns [`crate::Error::Internal`] if numerical evaluation yields a
///   non-finite value or a correlation outside `[-1.0, 1.0]`.
pub fn correlation(x: &[f64], y: &[f64]) -> crate::Result<Option<f64>> {
    if x.len() != y.len() {
        return Err(crate::InputError::DimensionMismatch.into());
    }
    let sx = scan_slice(x)?;
    if core::ptr::eq(x.as_ptr(), y.as_ptr()) {
        return Ok(match sx {
            SliceScan::Varying { .. } if x.len() >= 2 => Some(1.0),
            _ => None,
        });
    }
    let sy = scan_slice(y)?;
    if x.len() < 2 {
        return Ok(None);
    }
    let (
        SliceScan::Varying {
            first: fx,
            max_diff: mdx,
            diff_overflow: ox,
            ..
        },
        SliceScan::Varying {
            first: fy,
            max_diff: mdy,
            diff_overflow: oy,
            ..
        },
    ) = (sx, sy)
    else {
        return Ok(None);
    };
    let p = paired_scaled_moments(x, y, (fx, mdx, ox), (fy, mdy, oy))?;
    let denom = p.ss_zx.sqrt() * p.ss_zy.sqrt();
    let r = if denom.is_finite() && denom > 0.0 {
        p.cp_z / denom
    } else {
        f64::NAN
    };
    if !r.is_finite()
        || r.abs() >= 1.0 - 16.0 * f64::EPSILON
        || p.cp_z.abs() <= f64::EPSILON.sqrt() * denom
    {
        if r > 0.0 && x.iter().zip(y).all(|(&a, &b)| exact_f64_eq(a, b)) {
            return Ok(Some(1.0));
        }
        if r < 0.0 && x.iter().zip(y).all(|(&a, &b)| exact_f64_eq(a, -b)) {
            return Ok(Some(-1.0));
        }
        return super::exact::pearson(x, y);
    }
    Ok(Some(normalize_zero(r)))
}

#[derive(Clone, Copy, Debug)]
struct ScaledCenterState {
    origin: f64,
    exp: i32,
    mean_z: f64,
    ss_z: f64,
}

impl ScaledCenterState {
    fn from_moments(m: ScaledSliceMoments) -> Self {
        Self {
            origin: m.origin,
            exp: m.exp,
            mean_z: m.mean_z,
            ss_z: m.ss_z,
        }
    }

    fn centered_scaled(&self, x: f64) -> crate::Result<f64> {
        if !x.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(x),
            }
            .into());
        }
        let diff = x - self.origin;
        let z = if diff.is_finite() {
            ldexp(diff, -self.exp) - self.mean_z
        } else {
            (ldexp(x, -self.exp) - ldexp(self.origin, -self.exp)) - self.mean_z
        };
        if !z.is_finite() {
            return Err(crate::Error::Internal(
                "centered coordinate overflowed finite binary64 range".into(),
            ));
        }
        Ok(normalize_zero(z))
    }
}

/// Fitted two-part center `(origin, displacement, 2^exp)` and centered second
/// moment for overflow-safe centering, standardization, inverse mapping, and
/// reference comparison without collapsing a large level into a single `f64`.
#[derive(Clone, Debug)]
pub struct CenterScale {
    origin: f64,
    exp: i32,
    mean_z: f64,
    ss_z: f64,
    count: usize,
    is_constant: bool,
    /// Precomputed physical mean when requested or exact fallback is needed.
    exact_mean_cache: f64,
}

impl CenterScale {
    /// Fit a two-part center and scale transform over a nonempty finite slice.
    ///
    /// Uses `0.0_f64.clamp(min, max)` as the origin when observations vary,
    /// keeping zero-spanning samples unshifted and avoiding cancellation or
    /// difference overflow on large offsets.
    ///
    /// # Arguments
    ///
    /// * `xs` - Nonempty slice of finite binary64 observations to fit.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Validation`] if `xs` is empty or exceeds `2^53`.
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when any observation in `xs` is `NaN` or infinite.
    /// * Returns [`crate::Error::Internal`] if scaled centered moments cannot
    ///   be formed within finite binary64 precision.
    pub fn fit(xs: &[f64]) -> crate::Result<Self> {
        let scan = scan_slice(xs)?;
        match scan {
            SliceScan::Empty => Err(crate::Error::Validation(
                "cannot fit center and scale on an empty slice".into(),
            )),
            SliceScan::Constant(c) => Ok(Self {
                origin: c,
                exp: 0,
                mean_z: 0.0,
                ss_z: 0.0,
                count: xs.len(),
                is_constant: true,
                exact_mean_cache: c,
            }),
            SliceScan::Varying {
                lo, hi, max_abs, ..
            } => {
                let origin = 0.0_f64.clamp(lo, hi);
                let max_diff = (hi - origin).max(origin - lo);
                let m = scaled_slice_moments_from_scan(xs, origin, max_diff, false)?;
                let exact_mean_cache = mean_from_scan(xs, max_abs)?;
                Ok(Self {
                    origin: m.origin,
                    exp: m.exp,
                    mean_z: m.mean_z,
                    ss_z: m.ss_z,
                    count: xs.len(),
                    is_constant: false,
                    exact_mean_cache,
                })
            }
        }
    }

    /// Number of observations used to fit this transform.
    #[must_use]
    pub const fn count(&self) -> usize {
        self.count
    }

    /// Whether all training observations were identical.
    #[must_use]
    pub const fn is_constant(&self) -> bool {
        self.is_constant
    }

    /// Shift origin in input units.
    #[must_use]
    pub const fn origin(&self) -> f64 {
        self.origin
    }

    /// Binary power-of-two exponent `exp` such that scaled coordinates are
    /// `(x - origin) * 2^-exp - mean_z`.
    #[must_use]
    pub const fn exponent(&self) -> i32 {
        self.exp
    }

    /// Mean displacement in scaled coordinates `(mean - origin) * 2^-exp`.
    #[must_use]
    pub const fn mean_scaled(&self) -> f64 {
        self.mean_z
    }

    /// Physical arithmetic mean in input units.
    #[must_use]
    pub const fn mean(&self) -> f64 {
        self.exact_mean_cache
    }

    /// Centered coordinate `(x - mean) * 2^-exp` computed in shifted scaled
    /// space without rounding the physical mean first.
    ///
    /// # Arguments
    ///
    /// * `x` - Finite observation in input units.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when `x` is `NaN` or infinite.
    /// * Returns [`crate::Error::Internal`] if the scaled coordinate overflows.
    pub fn centered_scaled(&self, x: f64) -> crate::Result<f64> {
        if !x.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(x),
            }
            .into());
        }
        if self.is_constant {
            let d = x - self.origin;
            if !d.is_finite() {
                return Err(crate::Error::Internal(
                    "centered difference overflowed finite binary64 range".into(),
                ));
            }
            return Ok(normalize_zero(d));
        }
        let state = ScaledCenterState {
            origin: self.origin,
            exp: self.exp,
            mean_z: self.mean_z,
            ss_z: self.ss_z,
        };
        state.centered_scaled(x)
    }

    /// Centered deviation `x - mean` in input units.
    ///
    /// # Arguments
    ///
    /// * `x` - Finite observation in input units.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when `x` is `NaN` or infinite.
    /// * Returns [`crate::Error::Internal`] if the centered value overflows.
    pub fn centered(&self, x: f64) -> crate::Result<f64> {
        let z = self.centered_scaled(x)?;
        let val = ldexp(z, self.exp);
        if !val.is_finite() {
            return Err(crate::Error::Internal(
                "centered deviation overflowed finite binary64 range".into(),
            ));
        }
        Ok(normalize_zero(val))
    }

    /// Population standard deviation in scaled coordinates (`2^-exp` units).
    #[must_use]
    pub fn population_std_scaled(&self) -> Option<f64> {
        if self.count == 0 {
            None
        } else if self.is_constant {
            Some(0.0)
        } else {
            Some((self.ss_z / self.count as f64).sqrt())
        }
    }

    /// Unbiased sample variance in scaled coordinates, before restoring the
    /// squared observation scale. Multiply by the desired frequency before
    /// restoring the power of two with twice the scaling exponent exposed by
    /// [`Self::exponent`].
    /// Returns `None` for fewer than two observations.
    #[must_use]
    pub fn sample_variance_scaled(&self) -> Option<f64> {
        if self.count < 2 {
            None
        } else if self.is_constant {
            Some(0.0)
        } else {
            Some(self.ss_z / (self.count - 1) as f64)
        }
    }

    /// Unbiased sample standard deviation in scaled coordinates (`2^-exp` units).
    /// Returns `None` when `count < 2`.
    #[must_use]
    pub fn sample_std_scaled(&self) -> Option<f64> {
        self.sample_variance_scaled().map(f64::sqrt)
    }

    /// Population standard deviation (`n` denominator) in input units.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Internal`] if a non-constant sample's standard
    /// deviation overflows or underflows out of the positive finite range.
    pub fn population_std(&self) -> crate::Result<Option<f64>> {
        let Some(sd_z) = self.population_std_scaled() else {
            return Ok(None);
        };
        if self.is_constant {
            return Ok(Some(0.0));
        }
        let sd = ldexp(sd_z, self.exp);
        if !sd.is_finite() || sd <= 0.0 {
            return Err(crate::Error::Internal(
                "Population standard deviation overflowed or underflowed out of the positive finite range"
                    .into(),
            ));
        }
        Ok(Some(sd))
    }

    /// Unbiased sample standard deviation (`n - 1` denominator) in input units.
    /// Returns `Ok(None)` when `count < 2`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Internal`] if a non-constant sample's standard
    /// deviation overflows or underflows out of the positive finite range.
    pub fn sample_std(&self) -> crate::Result<Option<f64>> {
        let Some(sd_z) = self.sample_std_scaled() else {
            return Ok(None);
        };
        if self.is_constant {
            return Ok(Some(0.0));
        }
        let sd = ldexp(sd_z, self.exp);
        if !sd.is_finite() || sd <= 0.0 {
            return Err(crate::Error::Internal(
                "Sample standard deviation overflowed or underflowed out of the positive finite range"
                    .into(),
            ));
        }
        Ok(Some(sd))
    }

    fn standardize_with(&self, x: f64, sd_z: Option<f64>) -> crate::Result<Option<f64>> {
        if !x.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(x),
            }
            .into());
        }
        let Some(sd_z) = sd_z else {
            return Ok(None);
        };
        if self.is_constant || sd_z <= 0.0 {
            return Ok(None);
        }
        let z = self.centered_scaled(x)? / sd_z;
        if !z.is_finite() {
            return Err(crate::Error::Internal(
                "standardized score overflowed finite binary64 range".into(),
            ));
        }
        Ok(Some(normalize_zero(z)))
    }

    /// Standardize `x` using the population standard deviation (`(x - mean) / pop_std`)
    /// directly in scaled coordinates. Returns `Ok(None)` when dispersion is zero.
    ///
    /// # Arguments
    ///
    /// * `x` - Finite observation in input units.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when `x` is `NaN` or infinite.
    /// * Returns [`crate::Error::Internal`] if the standardized score overflows.
    pub fn standardize_population(&self, x: f64) -> crate::Result<Option<f64>> {
        self.standardize_with(x, self.population_std_scaled())
    }

    /// Standardize `x` using the sample standard deviation (`(x - mean) / sample_std`)
    /// directly in scaled coordinates. Returns `Ok(None)` when `count < 2` or
    /// dispersion is zero.
    ///
    /// # Arguments
    ///
    /// * `x` - Finite observation in input units.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when `x` is `NaN` or infinite.
    /// * Returns [`crate::Error::Internal`] if the standardized score overflows.
    pub fn standardize_sample(&self, x: f64) -> crate::Result<Option<f64>> {
        self.standardize_with(x, self.sample_std_scaled())
    }

    /// Invert a population-standardized score `z` back to input units
    /// (`origin + 2^exp * (mean_z + z * pop_std_z)`).
    ///
    /// # Arguments
    ///
    /// * `z` - Finite standardized score.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when `z` is `NaN` or infinite.
    /// * Returns [`crate::Error::Internal`] if the restored value overflows.
    pub fn inverse_population(&self, z: f64) -> crate::Result<f64> {
        if !z.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(z),
            }
            .into());
        }
        if self.is_constant {
            return Ok(self.origin);
        }
        let sd_z = self.population_std_scaled().ok_or_else(|| {
            crate::Error::Validation(
                "inverse standardization requires at least one observation".into(),
            )
        })?;
        let val = self.origin + ldexp(self.mean_z + z * sd_z, self.exp);
        if !val.is_finite() {
            return Err(crate::Error::Internal(
                "inverse standardized coordinate overflowed finite binary64 range".into(),
            ));
        }
        Ok(normalize_zero(val))
    }

    /// Compute `(mean - reference) / std` directly in shifted scaled coordinates
    /// without first rounding the physical mean.
    ///
    /// Returns `Ok(None)` when dispersion is zero or `sample` is true with `count < 2`.
    ///
    /// # Arguments
    ///
    /// * `reference` - Finite reference level in input units.
    /// * `sample` - If `true`, divide by unbiased sample SD (`n - 1`); if `false`,
    ///   divide by population SD (`n`).
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when `reference` is `NaN` or infinite.
    /// * Returns [`crate::Error::Internal`] if the ratio overflows or nonzero
    ///   mean difference underflows.
    pub fn standardized_diff_from_reference(
        &self,
        reference: f64,
        sample: bool,
    ) -> crate::Result<Option<f64>> {
        if !reference.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(reference),
            }
            .into());
        }
        let sd_z = if sample {
            self.sample_std_scaled()
        } else {
            self.population_std_scaled()
        };
        let Some(sd_z) = sd_z else {
            return Ok(None);
        };
        if self.is_constant || sd_z <= 0.0 {
            return Ok(None);
        }
        let ref_diff = self.origin - reference;
        let num_z = if ref_diff.is_finite() {
            ldexp(ref_diff, -self.exp) + self.mean_z
        } else {
            (ldexp(self.origin, -self.exp) - ldexp(reference, -self.exp)) + self.mean_z
        };
        let res = num_z / sd_z;
        if !res.is_finite() {
            return Err(crate::Error::Internal(
                "standardized difference from reference overflowed finite binary64 range".into(),
            ));
        }
        if res == 0.0 && (ref_diff != 0.0 || self.mean_z != 0.0) {
            if exact_f64_eq(self.exact_mean_cache, reference) {
                return Ok(Some(0.0));
            }
            let sd_phys = ldexp(sd_z, self.exp);
            let fallback = (self.exact_mean_cache - reference) / sd_phys;
            if !fallback.is_finite()
                || (fallback == 0.0 && !exact_f64_eq(self.exact_mean_cache, reference))
            {
                return Err(crate::Error::Internal(
                    "standardized difference from reference underflowed".into(),
                ));
            }
            return Ok(Some(normalize_zero(fallback)));
        }
        Ok(Some(normalize_zero(res)))
    }
}

/// Fitted intercept-model simple linear regression `y = alpha + beta * x` in
/// shifted, power-of-two scaled coordinates with exact rational cancellation
/// recovery and centered prediction.
#[derive(Clone, Debug)]
pub struct SimpleLinearFit {
    mx: ScaledCenterState,
    my: ScaledCenterState,
    y_constant: bool,
    // A finite prediction need not require a representable slope in input units.
    slope_scaled: Option<f64>,
    slope: Option<f64>,
    count: usize,
}

impl SimpleLinearFit {
    /// Fit an intercept-model simple linear regression `y = alpha + beta * x`.
    ///
    /// Returns `Ok(None)` when `x.len() < 2` or the predictor `x` is constant.
    /// When `y` is constant and `x` varies, returns a fit with exact slope `0.0`.
    ///
    /// # Arguments
    ///
    /// * `x` - Finite predictor series, paired element-by-element with `y`.
    /// * `y` - Finite response series, matching `x.len()`.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::DimensionMismatch`]
    ///   if `x.len() != y.len()`.
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when any observation in `x` or `y` is `NaN` or infinite.
    /// * Returns [`crate::Error::Validation`] if `x.len()` exceeds `2^53`.
    /// * Returns [`crate::Error::Internal`] if scaled moment computation or exact
    ///   cancellation slope recovery cannot be represented.
    pub fn fit(x: &[f64], y: &[f64]) -> crate::Result<Option<Self>> {
        if x.len() != y.len() {
            return Err(crate::InputError::DimensionMismatch.into());
        }
        let sx = scan_slice(x)?;
        let sy = scan_slice(y)?;
        if x.len() < 2 {
            return Ok(None);
        }
        let SliceScan::Varying {
            first: fx,
            max_diff: mdx,
            diff_overflow: ox,
            ..
        } = sx
        else {
            return Ok(None);
        };
        let mx_raw = scaled_slice_moments_from_scan(x, fx, mdx, ox)?;
        let mx = ScaledCenterState::from_moments(mx_raw);
        let SliceScan::Varying {
            first: fy,
            max_diff: mdy,
            diff_overflow: oy,
            ..
        } = sy
        else {
            let SliceScan::Constant(cy) = sy else {
                return Ok(None);
            };
            return Ok(Some(Self {
                mx,
                my: ScaledCenterState {
                    origin: cy,
                    exp: 0,
                    mean_z: 0.0,
                    ss_z: 0.0,
                },
                y_constant: true,
                slope_scaled: Some(0.0),
                slope: Some(0.0),
                count: x.len(),
            }));
        };
        let my_raw = scaled_slice_moments_from_scan(y, fy, mdy, oy)?;
        let n = x.len() as f64;
        let inv_x = pow2_normal(-mx_raw.exp);
        let inv_y = pow2_normal(-my_raw.exp);
        let mut acc_cp = NeumaierAccumulator::new();
        for (&xi, &yi) in x.iter().zip(y.iter()) {
            let rx = scale_by_neg_exp(xi - mx_raw.origin, mx_raw.exp, inv_x) - mx_raw.mean_z;
            let ry = scale_by_neg_exp(yi - my_raw.origin, my_raw.exp, inv_y) - my_raw.mean_z;
            acc_cp.add(rx * ry)?;
        }
        let cp_z = acc_cp.get_total()? - (mx_raw.sum_r * my_raw.sum_r) / n;
        if !cp_z.is_finite() {
            return Err(crate::Error::Internal(
                "Paired co-moment overflowed to a non-finite value".into(),
            ));
        }
        let my = ScaledCenterState::from_moments(my_raw);
        let denom = mx.ss_z.sqrt() * my.ss_z.sqrt();
        if !denom.is_finite() || denom <= 0.0 || cp_z.abs() <= f64::EPSILON.sqrt() * denom {
            let pair = super::exact::exact_pair(x, y)?;
            let slope = if pair.sxy.is_zero() {
                0.0
            } else {
                super::exact::rational_to_f64(&(pair.sxy / pair.sxx))?
            };
            return Ok(Some(Self {
                mx,
                my,
                y_constant: false,
                slope_scaled: None,
                slope: Some(normalize_zero(slope)),
                count: x.len(),
            }));
        }
        let slope_scaled = cp_z / mx.ss_z;
        let restored = ldexp(slope_scaled, my.exp - mx.exp);
        let slope = if restored.is_normal() && restored.abs() <= f64::MAX / 2.0 {
            Some(restored)
        } else {
            // Resolve a possible range-boundary double rounding while the
            // observations are still available. Defer a true range failure
            // until slope() is requested, retaining scaled prediction.
            let pair = super::exact::exact_pair(x, y)?;
            super::exact::rational_to_f64(&(pair.sxy / pair.sxx)).ok()
        };
        Ok(Some(Self {
            mx,
            my,
            y_constant: false,
            slope_scaled: Some(slope_scaled),
            slope,
            count: x.len(),
        }))
    }

    /// Number of paired observations used in this fit.
    #[must_use]
    pub const fn count(&self) -> usize {
        self.count
    }

    /// Fitted slope `Cov(x, y) / Var(x)` restored into input units.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Internal`] if a nonzero slope overflows or
    /// underflows outside the finite binary64 range.
    pub fn slope(&self) -> crate::Result<f64> {
        self.slope.ok_or_else(|| {
            crate::Error::Internal("Regression slope outside finite binary64 range".into())
        })
    }

    /// Predict `y` at `x_new` in centered coordinates without requiring the
    /// physical intercept `mean_y - slope * mean_x` to fit in binary64.
    ///
    /// # Arguments
    ///
    /// * `x_new` - Finite predictor value at which to evaluate the fitted line.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when `x_new` is `NaN` or infinite.
    /// * Returns [`crate::Error::Internal`] if the fitted value overflows.
    pub fn predict(&self, x_new: f64) -> crate::Result<f64> {
        if !x_new.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(x_new),
            }
            .into());
        }
        if self.y_constant {
            return Ok(self.my.origin);
        }
        let dx_z = self.mx.centered_scaled(x_new)?;
        let y_hat = if let Some(scaled) = self.slope_scaled {
            let dy_z = scaled * dx_z;
            self.my.origin + ldexp(self.my.mean_z + dy_z, self.my.exp)
        } else {
            let dx = ldexp(dx_z, self.mx.exp);
            let dy = self.slope()? * dx;
            self.my.origin + (ldexp(self.my.mean_z, self.my.exp) + dy)
        };
        if !y_hat.is_finite() {
            return Err(crate::Error::Internal(
                "Centered regression prediction overflowed finite binary64 range".into(),
            ));
        }
        Ok(normalize_zero(y_hat))
    }

    /// Return `true` when `Var(x) <= rel_tol * Var(y)` in scaled coordinates,
    /// without forming raw variances that could overflow or underflow.
    ///
    /// Returns `false` when `y` is constant (`Var(y) == 0`) and `x` varies.
    ///
    /// # Arguments
    ///
    /// * `rel_tol` - Non-negative relative variance threshold (`Var(x) / Var(y) <= rel_tol`).
    #[must_use]
    pub fn is_degenerate_regressor(&self, rel_tol: f64) -> bool {
        if self.y_constant || self.my.ss_z <= 0.0 {
            return false;
        }
        let ratio_z = self.mx.ss_z / self.my.ss_z;
        let exp_diff = 2_i64 * (i64::from(self.mx.exp) - i64::from(self.my.exp));
        if exp_diff < -1074 {
            return 0.0 <= rel_tol;
        }
        if exp_diff > 1023 {
            return false;
        }
        ldexp(ratio_z, exp_diff as i32) <= rel_tol
    }
}

/// Batch intercept-model OLS slope `Cov(x, y) / Var(x)` over equal-length
/// finite series with scaled arithmetic and exact rational recovery on
/// cancellation.
///
/// Returns `Ok(None)` when `x.len() < 2` or `x` is constant, and `Ok(Some(0.0))`
/// when `y` is constant while `x` varies.
///
/// # Arguments
///
/// * `x` - Finite predictor observations, paired element-by-element with `y`.
/// * `y` - Finite response observations, matching `x.len()`.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::DimensionMismatch`]
///   if `x.len() != y.len()`.
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `x` or `y` is `NaN` or infinite.
/// * Returns [`crate::Error::Validation`] if `x.len()` exceeds `2^53`.
/// * Returns [`crate::Error::Internal`] if a nonzero slope overflows or
///   underflows outside the finite binary64 range.
pub fn simple_slope(x: &[f64], y: &[f64]) -> crate::Result<Option<f64>> {
    SimpleLinearFit::fit(x, y)?
        .map(|fit| fit.slope())
        .transpose()
}
