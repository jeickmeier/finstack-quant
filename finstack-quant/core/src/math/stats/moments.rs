//! Two-pass batch moments: mean, variance, covariance, correlation and beta.

use super::exact::dyadic_mean;
use super::numerics::pow2_normal;
use super::{MAX_EXACT_COUNT, frexp_exp, ldexp, normalize_zero};
use crate::math::interp::exact_f64_eq;
use crate::math::summation::NeumaierAccumulator;
use num_traits::ToPrimitive;

#[inline]
fn scale_by_neg_exp(x: f64, exp: i32, inv_scale: Option<f64>) -> f64 {
    if let Some(inv) = inv_scale {
        let y = x * inv;
        if y == 0.0 && x != 0.0 { 0.0 } else { y }
    } else {
        ldexp(x, -exp)
    }
}

/// Fused single-pass validation, constant check, and range summary.
enum SliceScan {
    Empty,
    Constant(f64),
    Varying {
        first: f64,
        max_abs: f64,
        max_diff: f64,
        diff_overflow: bool,
    },
}

fn scan_slice(xs: &[f64]) -> crate::Result<SliceScan> {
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
    let mut all_equal = true;
    let mut max_abs = raw_first.abs();
    let mut max_diff = 0.0_f64;
    let mut diff_overflow = false;
    for &x in &xs[1..] {
        if !x.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(x),
            }
            .into());
        }
        let ax = x.abs();
        if ax > max_abs {
            max_abs = ax;
        }
        if !exact_f64_eq(x, raw_first) {
            all_equal = false;
        }
        if !diff_overflow {
            let d = x - first;
            if !d.is_finite() {
                diff_overflow = true;
            } else {
                let ad = d.abs();
                if ad > max_diff {
                    max_diff = ad;
                }
            }
        }
    }
    if all_equal {
        Ok(SliceScan::Constant(first))
    } else {
        Ok(SliceScan::Varying {
            first,
            max_abs,
            max_diff,
            diff_overflow,
        })
    }
}

struct ScaledSliceMoments {
    origin: f64,
    exp: i32,
    mean_z: f64,
    sum_r: f64,
    ss_z: f64,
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
    for &x in xs {
        let scaled = scale_by_neg_exp(x, exp, inv_scale);
        // Cancellation can expose even the lowest bit lost to scaling.
        if scaled.abs() <= f64::MIN_POSITIVE && x != 0.0 && !exact_f64_eq(ldexp(scaled, exp), x) {
            return exact_mean(xs);
        }
        acc.add(scaled)?;
    }
    let (sum, c) = acc.sum_and_compensation();
    let hi = sum + c;
    if !hi.is_finite() {
        return Err(crate::Error::Internal(
            "Arithmetic mean overflowed to a non-finite value".into(),
        ));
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
    if !m.is_finite() {
        return Err(crate::Error::Internal(
            "Arithmetic mean overflowed to a non-finite value".into(),
        ));
    }
    Ok(normalize_zero(m))
}

/// Arithmetic mean using power-of-two scaled Neumaier summation with an exact
/// fallback when scaling or division loses precision near underflow.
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
    if !sd.is_finite() || sd <= 0.0 {
        return Err(crate::Error::Internal(
            "Sample standard deviation overflowed or underflowed out of the positive finite range"
                .into(),
        ));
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
    // A shifted product can cancel completely even for a nonzero covariance.
    let denom = p.ss_zx.sqrt() * p.ss_zy.sqrt();
    if !denom.is_finite() || denom <= 0.0 || p.cp_z.abs() <= f64::EPSILON.sqrt() * denom {
        let sum = super::exact::exact_pair(x, y)?.sxy;
        return super::exact::rational_to_f64(&(sum / num_bigint::BigInt::from(x.len() - 1)))
            .map(Some);
    }
    let raw = p.cp_z / (x.len() - 1) as f64;
    let Some(exp_sum) = p.exp_x.checked_add(p.exp_y) else {
        return Err(crate::Error::Internal(
            "Covariance exponent sum overflowed".into(),
        ));
    };
    let cov = ldexp(raw, exp_sum);
    if !cov.is_finite() || cov == 0.0 {
        return Err(crate::Error::Internal(
            "Sample covariance overflowed or underflowed out of the nonzero finite range".into(),
        ));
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
