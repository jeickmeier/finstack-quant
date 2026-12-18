//! Scaled excess return, dispersion, and downside risk-ratio helpers.

use super::moments::{
    CenterScale, SliceScan, scale_by_neg_exp, scaled_slice_moments_from_scan, scan_slice,
};
use super::numerics::pow2_normal;
use super::{frexp_exp, ldexp, normalize_zero};
use crate::math::interp::exact_f64_eq;
use crate::math::summation::NeumaierAccumulator;
use num_traits::{ToPrimitive, Zero};

/// Outcome of a scaled excess-return / risk ratio (`(mean - reference) * mult / risk`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScaledRatioOutcome {
    /// Sample has too few observations for the requested dispersion estimator.
    Insufficient,
    /// Sample has zero dispersion; `numerator_sign` is `-1`, `0`, or `+1`.
    ZeroDispersion {
        /// Sign of `mean - reference` (`-1`, `0`, or `+1`).
        numerator_sign: i8,
    },
    /// Well-defined finite ratio in output units.
    Finite(f64),
}

/// Multiply `(mant * 2^exp)` by finite non-negative `multiplier` before converting to `f64`.
#[inline]
pub(crate) fn scaled_mul_to_f64(
    mant: f64,
    exp: i32,
    multiplier: f64,
    metric: &str,
) -> crate::Result<f64> {
    if !multiplier.is_finite() || multiplier < 0.0 {
        return Err(crate::Error::Validation(format!(
            "{metric} multiplier must be finite and non-negative (got {multiplier})"
        )));
    }
    if mant == 0.0 || multiplier == 0.0 {
        return Ok(0.0);
    }
    let (mm, em) = super::frexp(multiplier);
    let Some(total_exp) = exp.checked_add(em) else {
        return Err(crate::Error::Internal(format!(
            "{metric} exponent overflowed"
        )));
    };
    let out = ldexp(mant * mm, total_exp);
    if !out.is_finite() {
        return Err(crate::Error::Internal(format!(
            "{metric} overflowed finite binary64 range"
        )));
    }
    if out == 0.0 {
        return Err(crate::Error::Internal(format!(
            "{metric} underflowed below positive binary64 range"
        )));
    }
    Ok(normalize_zero(out))
}

#[cold]
fn exact_excess_sum(xs: &[f64], reference: f64) -> crate::Result<num_rational::BigRational> {
    use num_bigint::BigInt;
    use num_rational::BigRational;

    let sum_xs = super::exact::dyadic_sum(xs);
    let count = BigRational::from_integer(BigInt::from(xs.len()));
    let r = super::exact::rational(reference)?;
    Ok(sum_xs - count * r)
}

#[inline]
fn sign_of_rational(val: &num_rational::BigRational) -> i8 {
    use num_traits::{Signed, Zero};
    if val.is_zero() {
        0
    } else if val.is_positive() {
        1
    } else {
        -1
    }
}

/// Normalize a nonzero `BigRational` into `(mantissa_in_[0.5, 2), binary_exponent)`.
#[cold]
fn rational_frexp(val: &num_rational::BigRational) -> crate::Result<(f64, i32)> {
    use num_rational::BigRational;
    use num_traits::Zero;

    if val.is_zero() {
        return Ok((0.0, 0));
    }
    let numer = val.numer();
    let denom = val.denom();
    let n_bits = numer.bits() as i32;
    let d_bits = denom.bits() as i32;
    let q_bits = n_bits - d_bits;
    let scaled = if q_bits >= 0 {
        BigRational::new(numer.clone(), denom << (q_bits as usize))
    } else {
        BigRational::new(numer << ((-q_bits) as usize), denom.clone())
    };
    let mant = scaled.to_f64().ok_or_else(|| {
        crate::Error::Internal("exact statistical quantity could not be scaled".into())
    })?;
    Ok((mant, q_bits))
}

/// Compute `((mean(xs) - reference) / n)` in binary-scaled form `(mant, exp)`,
/// returning `Ok((0.0, 0))` only when exact excess is zero.
fn scaled_excess_mean_components(xs: &[f64], reference: f64) -> crate::Result<(f64, i32)> {
    if !reference.is_finite() {
        return Err(crate::InputError::NonFiniteValue {
            kind: crate::NonFiniteKind::classify(reference),
        }
        .into());
    }
    let max_scale = xs
        .iter()
        .fold(reference.abs(), |s, &x| s.max(x.abs()))
        .max(f64::MIN_POSITIVE);
    let exp = frexp_exp(max_scale);
    let inv_scale = pow2_normal(-exp);
    let n = xs.len() as f64;
    let mut acc = NeumaierAccumulator::new();
    let mut lost_precision = false;
    let mut abs_diff = 0.0_f64;
    for &x in xs {
        let diff = x - reference;
        let scaled = if diff.is_finite() {
            scale_by_neg_exp(diff, exp, inv_scale)
        } else {
            scale_by_neg_exp(x, exp, inv_scale) - scale_by_neg_exp(reference, exp, inv_scale)
        };
        if scaled.abs() <= f64::MIN_POSITIVE && !exact_f64_eq(x, reference) {
            lost_precision = true;
        }
        abs_diff += scaled.abs();
        acc.add(scaled)?;
    }
    let total = acc.get_total()?;
    if !lost_precision && total.abs() > 1e-6 * abs_diff && abs_diff > 0.0 {
        let mean_scaled = total / n;
        if mean_scaled.is_finite() && mean_scaled != 0.0 {
            let (mm, em) = super::frexp(mean_scaled);
            return Ok((mm, exp + em));
        }
    }
    let exact = exact_excess_sum(xs, reference)? / num_bigint::BigInt::from(xs.len());
    if exact.is_zero() {
        return Ok((0.0, 0));
    }
    rational_frexp(&exact)
}

/// Compute `((sum(x_i - reference) / n) * multiplier)` without premature rounding.
///
/// Returns `Ok(None)` when `xs` is empty. Uses shifted scaled coordinates
/// with exact dyadic rational fallback when cancellation or subnormal underflow occurs.
///
/// # Arguments
///
/// * `xs` - Sample observations; all entries must be finite.
/// * `reference` - Finite benchmark or cash reference in the same units as `xs`.
/// * `multiplier` - Finite non-negative scalar applied before final rounding.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] when any input is non-finite.
/// * Returns [`crate::Error::Validation`] when `multiplier` is negative or `xs.len() > 2^53`.
/// * Returns [`crate::Error::Internal`] when a nonzero result overflows or underflows `f64`.
pub fn scaled_mean_excess(
    xs: &[f64],
    reference: f64,
    multiplier: f64,
) -> crate::Result<Option<f64>> {
    if !multiplier.is_finite() || multiplier < 0.0 {
        return Err(crate::Error::Validation(format!(
            "multiplier must be finite and non-negative (got {multiplier})"
        )));
    }
    match scan_slice(xs)? {
        SliceScan::Empty => {
            if !reference.is_finite() {
                return Err(crate::InputError::NonFiniteValue {
                    kind: crate::NonFiniteKind::classify(reference),
                }
                .into());
            }
            Ok(None)
        }
        SliceScan::Constant(c) => {
            if !reference.is_finite() {
                return Err(crate::InputError::NonFiniteValue {
                    kind: crate::NonFiniteKind::classify(reference),
                }
                .into());
            }
            if multiplier == 0.0 || exact_f64_eq(c, reference) {
                return Ok(Some(0.0));
            }
            let diff = c - reference;
            if diff.is_finite() && diff != 0.0 && diff.abs() >= f64::MIN_POSITIVE {
                let (md, ed) = super::frexp(diff);
                return scaled_mul_to_f64(md.abs(), ed, multiplier, "mean excess")
                    .map(|v| Some(normalize_zero(v.copysign(diff))));
            }
            let exact = exact_excess_sum(xs, reference)? / num_bigint::BigInt::from(xs.len());
            if exact.is_zero() {
                return Ok(Some(0.0));
            }
            let (mant, exp_e) = rational_frexp(&exact)?;
            scaled_mul_to_f64(mant.abs(), exp_e, multiplier, "mean excess")
                .map(|v| Some(normalize_zero(v.copysign(mant))))
        }
        SliceScan::Varying { .. } => {
            if multiplier == 0.0 {
                return Ok(Some(0.0));
            }
            let (mant, exp_e) = scaled_excess_mean_components(xs, reference)?;
            if mant == 0.0 {
                return Ok(Some(0.0));
            }
            scaled_mul_to_f64(mant.abs(), exp_e, multiplier, "mean excess")
                .map(|v| Some(normalize_zero(v.copysign(mant))))
        }
    }
}

/// Compute scaled standard deviation `multiplier * std(xs)` without premature subnormal rounding or intermediate overflow.
///
/// # Arguments
///
/// * `xs` - Finite sample observations.
/// * `sample` - Use `n - 1` when `true`, or `n` for population SD when `false`.
/// * `multiplier` - Finite non-negative scalar (for example `periods_per_year.sqrt()`).
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] when any entry in `xs` is non-finite.
/// * Returns [`crate::Error::Validation`] if `multiplier` is negative/non-finite or `xs.len() > 2^53`.
/// * Returns [`crate::Error::Internal`] if a non-constant sample's scaled SD overflows or underflows `f64`.
pub fn scaled_std_dev(xs: &[f64], sample: bool, multiplier: f64) -> crate::Result<Option<f64>> {
    if !multiplier.is_finite() || multiplier < 0.0 {
        return Err(crate::Error::Validation(format!(
            "multiplier must be finite and non-negative (got {multiplier})"
        )));
    }
    let scan = scan_slice(xs)?;
    if xs.is_empty() || (sample && xs.len() < 2) {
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
    let denom = if sample {
        (xs.len() - 1) as f64
    } else {
        xs.len() as f64
    };
    let sd_z = (m.ss_z / denom).sqrt();
    scaled_mul_to_f64(sd_z, m.exp, multiplier, "scaled standard deviation").map(Some)
}

/// Compute `((mean(xs) - reference) / std(xs)) * multiplier` directly in scaled coordinates.
///
/// Preserves the exact numerator sign at zero dispersion (`ScaledRatioOutcome::ZeroDispersion`),
/// distinguishes insufficient sample size (`ScaledRatioOutcome::Insufficient`), and uses exact
/// dyadic numerator reconstruction if `(mean - reference)` suffers cancellation.
///
/// # Arguments
///
/// * `xs` - Finite sample observations.
/// * `reference` - Finite period benchmark or risk-free hurdle in the same units as `xs`.
/// * `sample` - Divide by sample SD (`n - 1`) when `true`, or population SD (`n`) when `false`.
/// * `multiplier` - Finite non-negative scalar (such as `periods_per_year.sqrt()`).
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] when any input is non-finite.
/// * Returns [`crate::Error::Validation`] if `multiplier` is invalid or `xs.len() > 2^53`.
/// * Returns [`crate::Error::Internal`] if a well-defined nonzero ratio overflows or underflows `f64`.
pub fn excess_risk_ratio(
    xs: &[f64],
    reference: f64,
    sample: bool,
    multiplier: f64,
) -> crate::Result<ScaledRatioOutcome> {
    if !reference.is_finite() {
        return Err(crate::InputError::NonFiniteValue {
            kind: crate::NonFiniteKind::classify(reference),
        }
        .into());
    }
    if !multiplier.is_finite() || multiplier < 0.0 {
        return Err(crate::Error::Validation(format!(
            "multiplier must be finite and non-negative (got {multiplier})"
        )));
    }
    let _scan = scan_slice(xs)?;
    if xs.is_empty() || (sample && xs.len() < 2) {
        return Ok(ScaledRatioOutcome::Insufficient);
    }
    let cs = CenterScale::fit(xs)?;
    if cs.is_constant() {
        let sign = if exact_f64_eq(cs.origin(), reference) {
            0
        } else if cs.origin() > reference {
            1
        } else {
            -1
        };
        return Ok(ScaledRatioOutcome::ZeroDispersion {
            numerator_sign: sign,
        });
    }
    let Some(sd_z) = (if sample {
        cs.sample_std_scaled()
    } else {
        cs.population_std_scaled()
    }) else {
        return Ok(ScaledRatioOutcome::Insufficient);
    };
    if sd_z <= 0.0 {
        let exact = exact_excess_sum(xs, reference)?;
        return Ok(ScaledRatioOutcome::ZeroDispersion {
            numerator_sign: sign_of_rational(&exact),
        });
    }
    if multiplier == 0.0 {
        return Ok(ScaledRatioOutcome::Finite(0.0));
    }

    let ref_diff = cs.origin() - reference;
    let num_z = if ref_diff.is_finite() {
        ldexp(ref_diff, -cs.exp()) + cs.mean_scaled()
    } else {
        (ldexp(cs.origin(), -cs.exp()) - ldexp(reference, -cs.exp())) + cs.mean_scaled()
    };
    let max_term = ldexp(ref_diff.abs(), -cs.exp()).max(cs.mean_scaled().abs()) + 1.0;
    let need_exact = num_z == 0.0
        || num_z.abs() <= 1e-6 * max_term
        || !num_z.is_finite()
        || !cs.origin().is_finite();

    if !need_exact {
        let (mm, em) = super::frexp(multiplier);
        let ratio = ldexp((num_z / sd_z) * mm, em);
        if ratio.is_finite() && ratio != 0.0 {
            return Ok(ScaledRatioOutcome::Finite(normalize_zero(ratio)));
        }
    }

    let exact_num = exact_excess_sum(xs, reference)? / num_bigint::BigInt::from(xs.len());
    if exact_num.is_zero() {
        return Ok(ScaledRatioOutcome::Finite(0.0));
    }
    let (mant_n, exp_n) = rational_frexp(&exact_num)?;
    let (ms, es) = super::frexp(sd_z);
    let (mm, em) = super::frexp(multiplier);
    let Some(total_exp) = exp_n
        .checked_sub(cs.exp() + es)
        .and_then(|d| d.checked_add(em))
    else {
        return Err(crate::Error::Internal(
            "excess risk ratio exponent overflowed".into(),
        ));
    };
    let ratio = ldexp((mant_n / ms) * mm, total_exp);
    if !ratio.is_finite() || ratio == 0.0 {
        return Err(crate::Error::Internal(
            "excess risk ratio is outside the finite nonzero binary64 range".into(),
        ));
    }
    Ok(ScaledRatioOutcome::Finite(normalize_zero(ratio)))
}

fn scaled_downside_rms(xs: &[f64], mar: f64) -> crate::Result<Option<(f64, i32)>> {
    if !mar.is_finite() {
        return Err(crate::InputError::NonFiniteValue {
            kind: crate::NonFiniteKind::classify(mar),
        }
        .into());
    }
    let scan = scan_slice(xs)?;
    if matches!(scan, SliceScan::Empty) {
        return Ok(None);
    }
    let max_shortfall = xs
        .iter()
        .filter(|&&x| x < mar)
        .map(|&x| (mar - x).abs())
        .fold(0.0_f64, f64::max);
    if max_shortfall == 0.0 {
        return Ok(Some((0.0, 0)));
    }
    let exp = if max_shortfall.is_finite() {
        frexp_exp(max_shortfall)
    } else {
        frexp_exp(xs.iter().fold(mar.abs(), |s, &x| s.max(x.abs())))
    };
    let inv_scale = pow2_normal(-exp);
    let n = xs.len() as f64;
    let mut acc = NeumaierAccumulator::new();
    let mut lost_precision = false;
    for &x in xs {
        if x < mar {
            let diff = mar - x;
            let d = if diff.is_finite() {
                scale_by_neg_exp(diff, exp, inv_scale)
            } else {
                scale_by_neg_exp(mar, exp, inv_scale) - scale_by_neg_exp(x, exp, inv_scale)
            };
            if d == 0.0 {
                lost_precision = true;
            }
            acc.add((d * d) / n)?;
        }
    }
    let ss = acc.get_total()?;
    if lost_precision || !ss.is_finite() || ss <= 0.0 {
        let count = num_bigint::BigInt::from(xs.len());
        let mar_r = super::exact::rational(mar)?;
        let mut exact_ss = num_rational::BigRational::zero();
        for &x in xs {
            if x < mar {
                let dx = &mar_r - super::exact::rational(x)?;
                exact_ss += &dx * &dx;
            }
        }
        exact_ss /= num_rational::BigRational::from_integer(count);
        let root = super::exact::rational_sqrt(&exact_ss)?;
        let (mr, er) = super::frexp(root);
        return Ok(Some((mr, er)));
    }
    Ok(Some((ss.sqrt(), exp)))
}

fn downside_ratio_from_rms(
    xs: &[f64],
    mar: f64,
    multiplier: f64,
    rms_z: f64,
    den_exp: i32,
) -> crate::Result<ScaledRatioOutcome> {
    if xs.len() < 2 {
        return Ok(ScaledRatioOutcome::Insufficient);
    }
    let (mant_n, exp_n) = scaled_excess_mean_components(xs, mar)?;
    if rms_z == 0.0 {
        let sign = if mant_n == 0.0 {
            0
        } else if mant_n > 0.0 {
            1
        } else {
            -1
        };
        return Ok(ScaledRatioOutcome::ZeroDispersion {
            numerator_sign: sign,
        });
    }
    if mant_n == 0.0 || multiplier == 0.0 {
        return Ok(ScaledRatioOutcome::Finite(0.0));
    }
    let (md, ed) = super::frexp(rms_z);
    let (mm, em) = super::frexp(multiplier);
    let Some(total_exp) = exp_n
        .checked_sub(den_exp + ed)
        .and_then(|d| d.checked_add(em))
    else {
        return Err(crate::Error::Internal(
            "Sortino ratio exponent overflowed".into(),
        ));
    };
    let ratio = ldexp((mant_n / md) * mm, total_exp);
    if !ratio.is_finite() || ratio == 0.0 {
        return Err(crate::Error::Internal(
            "Sortino ratio is outside the finite nonzero binary64 range".into(),
        ));
    }
    Ok(ScaledRatioOutcome::Finite(normalize_zero(ratio)))
}

/// Compute all-observation annualized downside deviation `multiplier * sqrt(sum_{x<mar}(mar - x)^2 / n)`.
///
/// # Arguments
///
/// * `xs` - Finite return observations.
/// * `mar` - Minimum acceptable return threshold in period units.
/// * `multiplier` - Finite non-negative annualization multiplier (`periods_per_year.sqrt()`).
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] when any input is non-finite.
/// * Returns [`crate::Error::Validation`] if `multiplier` is negative or `xs.len() > 2^53`.
/// * Returns [`crate::Error::Internal`] if a positive downside deviation overflows or underflows `f64`.
pub fn downside_deviation_scaled(
    xs: &[f64],
    mar: f64,
    multiplier: f64,
) -> crate::Result<Option<f64>> {
    if !multiplier.is_finite() || multiplier < 0.0 {
        return Err(crate::Error::Validation(format!(
            "multiplier must be finite and non-negative (got {multiplier})"
        )));
    }
    let Some((rms_z, exp)) = scaled_downside_rms(xs, mar)? else {
        return Ok(None);
    };
    if rms_z == 0.0 {
        return Ok(Some(0.0));
    }
    scaled_mul_to_f64(rms_z, exp, multiplier, "downside deviation").map(Some)
}

/// Compute `(downside_deviation, Sortino ratio)` sharing one downside scan.
///
/// Uses all-observation `n` in the downside denominator and requires `xs.len() >= 2`
/// for the ratio.
///
/// # Arguments
///
/// * `xs` - Finite return observations.
/// * `mar` - Minimum acceptable return hurdle in period units.
/// * `multiplier` - Finite non-negative annualization multiplier (`periods_per_year.sqrt()`).
///
/// # Errors
///
/// Propagates [`downside_deviation_scaled`] and excess-numerator errors.
pub fn downside_deviation_and_ratio(
    xs: &[f64],
    mar: f64,
    multiplier: f64,
) -> crate::Result<(Option<f64>, ScaledRatioOutcome)> {
    if !multiplier.is_finite() || multiplier < 0.0 {
        return Err(crate::Error::Validation(format!(
            "multiplier must be finite and non-negative (got {multiplier})"
        )));
    }
    let Some((rms_z, den_exp)) = scaled_downside_rms(xs, mar)? else {
        return Ok((None, ScaledRatioOutcome::Insufficient));
    };
    let downside = if rms_z == 0.0 {
        Some(0.0)
    } else {
        Some(scaled_mul_to_f64(
            rms_z,
            den_exp,
            multiplier,
            "downside deviation",
        )?)
    };
    let ratio = downside_ratio_from_rms(xs, mar, multiplier, rms_z, den_exp)?;
    Ok((downside, ratio))
}

/// Compute `multiplier * (mean(xs) - mar) / downside_rms(xs, mar)`.
///
/// # Arguments
///
/// * `xs` - Finite return observations.
/// * `mar` - Minimum acceptable return threshold in period units.
/// * `multiplier` - Finite non-negative annualization multiplier (`periods_per_year.sqrt()`).
///
/// # Errors
///
/// Propagates [`downside_deviation_and_ratio`] validation and numerical errors.
pub fn downside_risk_ratio(
    xs: &[f64],
    mar: f64,
    multiplier: f64,
) -> crate::Result<ScaledRatioOutcome> {
    if !multiplier.is_finite() || multiplier < 0.0 {
        return Err(crate::Error::Validation(format!(
            "multiplier must be finite and non-negative (got {multiplier})"
        )));
    }
    let Some((rms_z, den_exp)) = scaled_downside_rms(xs, mar)? else {
        return Ok(ScaledRatioOutcome::Insufficient);
    };
    downside_ratio_from_rms(xs, mar, multiplier, rms_z, den_exp)
}
