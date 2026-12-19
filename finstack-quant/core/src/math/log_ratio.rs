//! Numerically stable logarithms of positive ratios and proportional changes.

use super::interp::exact_f64_eq;
use super::stats;
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{Float, ToPrimitive, Zero};

#[inline]
fn diff_of_products(a: f64, b: f64, c: f64, d: f64) -> f64 {
    let cd = c * d;
    let err = (-c).mul_add(d, cd);
    let dop = a.mul_add(b, -cd);
    dop + err
}

#[inline]
fn decode_int_exp(x: f64) -> (BigInt, i32) {
    let (m, e, s) = Float::integer_decode(x);
    let mant = BigInt::from(m) * i64::from(s);
    (mant, i32::from(e))
}

#[cold]
fn exact_diff_of_products_over_product(
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    den_a: f64,
    den_b: f64,
) -> Option<f64> {
    if a == 0.0 || b == 0.0 {
        let (mc, ec) = decode_int_exp(c);
        let (md, ed) = decode_int_exp(d);
        let (mda, eda) = decode_int_exp(den_a);
        let (mdb, edb) = decode_int_exp(den_b);
        let num_int = -(mc * md);
        let den_int = mda * mdb;
        let num_bits = num_int.bits() as i32;
        let den_bits = den_int.bits() as i32;
        let q_bits = num_bits - den_bits;
        let mant = if q_bits >= 0 {
            BigRational::new(num_int, den_int << (q_bits as usize))
        } else {
            BigRational::new(num_int << ((-q_bits) as usize), den_int)
        };
        let mant_f64 = mant.to_f64()?;
        let val = stats::ldexp(mant_f64, (ec + ed) - (eda + edb) + q_bits);
        return (val.is_finite() && val != 0.0).then_some(stats::normalize_zero(val));
    }
    let (ma, ea) = decode_int_exp(a);
    let (mb, eb) = decode_int_exp(b);
    let (mc, ec) = decode_int_exp(c);
    let (md, ed) = decode_int_exp(d);
    let (mda, eda) = decode_int_exp(den_a);
    let (mdb, edb) = decode_int_exp(den_b);

    let exp_ab = ea + eb;
    let exp_cd = ec + ed;
    let min_exp = exp_ab.min(exp_cd);
    let ab_int = (ma * mb) << ((exp_ab - min_exp) as usize);
    let cd_int = if c == 0.0 || d == 0.0 {
        BigInt::zero()
    } else {
        (mc * md) << ((exp_cd - min_exp) as usize)
    };
    let diff_int = ab_int - cd_int;
    if diff_int.is_zero() {
        return Some(0.0);
    }
    let den_int = mda * mdb;
    let num_bits = diff_int.bits() as i32;
    let den_bits = den_int.bits() as i32;
    let q_bits = num_bits - den_bits;
    let mant = if q_bits >= 0 {
        BigRational::new(diff_int, den_int << (q_bits as usize))
    } else {
        BigRational::new(diff_int << ((-q_bits) as usize), den_int)
    };
    let mant_f64 = mant.to_f64()?;
    let val = stats::ldexp(mant_f64, min_exp - (eda + edb) + q_bits);
    (val.is_finite() && val != 0.0).then_some(stats::normalize_zero(val))
}

/// Evaluate `ln((a * b) / (c * d))` for strictly positive finite inputs with `frexp` scaling,
/// FMA, and exact rational fallback when products nearly cancel.
pub(crate) fn checked_log_cross_ratio(a: f64, b: f64, c: f64, d: f64) -> f64 {
    let (ma, ea) = stats::frexp(a);
    let (mb, eb) = stats::frexp(b);
    let (mc, ec) = stats::frexp(c);
    let (md, ed) = stats::frexp(d);
    let exp_diff = (ea + eb) - (ec + ed);

    if (-2..=2).contains(&exp_diff) {
        let a_scaled = stats::ldexp(ma, exp_diff);
        let num = a_scaled * mb;
        let den = mc * md;
        let ratio = num / den;
        if (0.5..=2.0).contains(&ratio) {
            let diff = diff_of_products(a_scaled, mb, mc, md);
            if diff.abs() <= 1e-6 * den
                && let Some(rel) = exact_diff_of_products_over_product(a, b, c, d, c, d)
            {
                if rel == 0.0 {
                    return 0.0;
                }
                if rel > -1.0 && rel.is_finite() {
                    let out = rel.ln_1p();
                    if out.is_finite() && out != 0.0 {
                        return stats::normalize_zero(out);
                    }
                }
            }
            return (diff / den).ln_1p();
        }
    }

    ((ma * mb) / (mc * md)).ln() + f64::from(exp_diff) * std::f64::consts::LN_2
}

/// Compute `ln((a * b) / (c * d))` with validation, exponent scaling, and exact
/// cancellation recovery for strictly positive finite inputs.
///
/// # Arguments
///
/// * `a` - Strictly positive finite first numerator factor.
/// * `b` - Strictly positive finite second numerator factor.
/// * `c` - Strictly positive finite first denominator factor.
/// * `d` - Strictly positive finite second denominator factor.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] if any input is non-finite or
/// non-positive, or if the logarithm overflows binary64 range.
pub fn stable_log_cross_ratio(a: f64, b: f64, c: f64, d: f64) -> crate::Result<f64> {
    for (name, val) in [("a", a), ("b", b), ("c", c), ("d", d)] {
        if !val.is_finite() || val <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "cross-ratio log requires strictly positive finite inputs; got {name}={val}"
            )));
        }
    }
    let out = checked_log_cross_ratio(a, b, c, d);
    if !out.is_finite() {
        return Err(crate::Error::Validation(format!(
            "cross-ratio log overflowed f64 for ({a} * {b}) / ({c} * {d})"
        )));
    }
    if out == 0.0 && exact_diff_of_products_over_product(a, b, c, d, c, d) != Some(0.0) {
        return Err(crate::Error::Validation(format!(
            "cross-ratio log underflowed f64 for ({a} * {b}) / ({c} * {d})"
        )));
    }
    Ok(stats::normalize_zero(out))
}

/// Evaluate `(x2 / x1 - 1) - (x1 / x0 - 1)` without cancellation loss on close
/// large levels and without premature intermediate overflow.
///
/// # Arguments
///
/// * `x0` - Finite nonzero oldest level.
/// * `x1` - Finite nonzero middle level.
/// * `x2` - Finite newest level.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] if any input is non-finite, `x0` or
/// `x1` is zero, or a nonzero difference overflows or underflows `f64`.
pub fn stable_second_growth_diff(x0: f64, x1: f64, x2: f64) -> crate::Result<f64> {
    let g1 = proportional_change(x0, x1)?;
    let g2 = proportional_change(x1, x2)?;
    let direct = g2 - g1;
    let scale = g1.abs() + g2.abs();
    if direct.is_finite() && (scale == 0.0 || direct.abs() > 1e-6 * scale) {
        return Ok(stats::normalize_zero(direct));
    }
    match exact_diff_of_products_over_product(x2, x0, x1, x1, x1, x0) {
        Some(v) => Ok(v),
        None => Err(crate::Error::Validation(format!(
            "second growth difference overflowed or underflowed f64 for ({x0}, {x1}, {x2})"
        ))),
    }
}

/// Compute proportional change `(current - baseline) / baseline` using
/// binary exponent scaling to prevent intermediate overflow/underflow.
///
/// # Arguments
///
/// * `baseline` - Finite nonzero base level.
/// * `current` - Finite current level in the same units as `baseline`.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] if either input is non-finite,
/// `baseline` is zero, or a nonzero change overflows or underflows `f64`.
pub fn proportional_change(baseline: f64, current: f64) -> crate::Result<f64> {
    proportional_change_scaled(baseline, current, 1.0)
}

/// Compute scaled proportional change `scale * (current - baseline) / baseline`
/// using binary exponent scaling.
///
/// # Arguments
///
/// * `baseline` - Finite nonzero base level.
/// * `current` - Finite current level in the same units as `baseline`.
/// * `scale` - Finite nonzero output multiplier (for example `1.0` or `100.0`).
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] if any input is non-finite, `baseline`
/// or `scale` is zero, or a nonzero change overflows or underflows `f64`.
pub fn proportional_change_scaled(baseline: f64, current: f64, scale: f64) -> crate::Result<f64> {
    if !baseline.is_finite() || !current.is_finite() || !scale.is_finite() || scale == 0.0 {
        return Err(crate::Error::Validation(format!(
            "proportional change inputs and scale must be finite with nonzero scale, got ({baseline}, {current}, {scale})"
        )));
    }
    if exact_f64_eq(baseline, 0.0) {
        return Err(crate::Error::Validation(
            "proportional change baseline cannot be zero".to_string(),
        ));
    }
    if exact_f64_eq(current, 0.0) {
        return Ok(stats::normalize_zero(-scale));
    }
    if exact_f64_eq(current, baseline) {
        return Ok(0.0);
    }

    let e0 = stats::frexp_exp(baseline);
    let e1 = stats::frexp_exp(current);
    let de = e1 - e0;
    let m0 = stats::ldexp(baseline, -e0);

    let out = if de <= 10 {
        let s1 = stats::ldexp(current, -e0);
        ((s1 - m0) / m0) * scale
    } else {
        let m1 = stats::ldexp(current, -e1);
        (stats::ldexp(m1 / m0, de) - 1.0) * scale
    };

    if !out.is_finite() || exact_f64_eq(out, 0.0) {
        return Err(crate::Error::Validation(format!(
            "proportional change ({current} - {baseline}) / {baseline} overflowed or underflowed f64"
        )));
    }
    Ok(stats::normalize_zero(out))
}

/// Compute `ln(num / den)` when both inputs are nonzero finite numbers of the
/// same sign; returns `Ok(None)` when either is zero or their signs differ.
///
/// # Arguments
///
/// * `num` - Finite current observation.
/// * `den` - Finite reference observation.
///
/// # Errors
///
/// Returns [`crate::Error::Input`] when either input is non-finite, or
/// [`crate::Error::Validation`] if the log ratio overflows binary64 range.
pub fn stable_signed_log_ratio(num: f64, den: f64) -> crate::Result<Option<f64>> {
    if !num.is_finite() {
        return Err(crate::InputError::NonFiniteValue {
            kind: crate::NonFiniteKind::classify(num),
        }
        .into());
    }
    if !den.is_finite() {
        return Err(crate::InputError::NonFiniteValue {
            kind: crate::NonFiniteKind::classify(den),
        }
        .into());
    }
    if num == 0.0 || den == 0.0 || num.is_sign_positive() != den.is_sign_positive() {
        return Ok(None);
    }
    stable_positive_log_ratio(num.abs(), den.abs()).map(Some)
}

/// Compute the natural log of a positive ratio, retaining close differences
/// and ratios that would overflow or underflow before taking the logarithm.
///
/// # Arguments
///
/// * `num` - Strictly positive finite numerator, in the same units as `den`.
/// * `den` - Strictly positive finite reference amount or factor.
pub fn stable_positive_log_ratio(num: f64, den: f64) -> crate::Result<f64> {
    if !num.is_finite() || num <= 0.0 || !den.is_finite() || den <= 0.0 {
        return Err(crate::Error::Validation(format!(
            "positive-factor log ratio requires finite positive values, got {num} / {den}"
        )));
    }
    if num.to_bits() == den.to_bits() {
        return Ok(0.0);
    }
    // Normal-range fast path avoids four frexp/ldexp calls on standard ratios.
    // Threshold 1e-290 keeps all operands and Sterbenz differences well above
    // subnormals so `(num - den) / den` is exact in exponent scaling.
    let ratio = if num >= 1e-290 && den >= 1e-290 {
        let q = num / den;
        if (0.5..=2.0).contains(&q) {
            ((num - den) / den).ln_1p()
        } else if (1e-290..=1e290).contains(&q) {
            q.ln()
        } else {
            log_ratio_scaled(num, den)
        }
    } else {
        log_ratio_scaled(num, den)
    };
    if !ratio.is_finite() {
        return Err(crate::Error::Validation(format!(
            "positive-factor log ratio overflowed f64 for {num} / {den}"
        )));
    }
    Ok(if ratio == 0.0 { 0.0 } else { ratio })
}

#[cold]
fn log_ratio_scaled(num: f64, den: f64) -> f64 {
    let (mn, en) = stats::frexp(num);
    let (md, ed) = stats::frexp(den);
    let exp_diff = en - ed;
    if (-2..=2).contains(&exp_diff) {
        let n_scaled = stats::ldexp(mn, exp_diff);
        let q = n_scaled / md;
        if (0.5..=2.0).contains(&q) {
            return ((n_scaled - md) / md).ln_1p();
        }
    }
    (mn / md).ln() + f64::from(exp_diff) * std::f64::consts::LN_2
}

/// Evaluate `anchor * exp(total_log)` for strictly positive `anchor` using
/// binary-exponent splitting so tiny log increments near large anchors preserve
/// precision and extreme log shifts do not overflow intermediate `ln(anchor)`.
///
/// # Arguments
///
/// * `anchor` - Strictly positive finite starting level.
/// * `total_log` - Finite cumulative natural-log increment.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] if inputs are invalid or the restored
/// positive level overflows or underflows binary64 range.
pub fn scale_mul_exp(anchor: f64, total_log: f64) -> crate::Result<f64> {
    if !anchor.is_finite() || anchor <= 0.0 || !total_log.is_finite() {
        return Err(crate::Error::Validation(
            "scaled exponential multiplication requires strictly positive anchor and finite log increment".into(),
        ));
    }
    if total_log == 0.0 {
        return Ok(anchor);
    }
    if total_log.abs() < 1e-4 {
        let candidate = anchor.mul_add(total_log.exp_m1(), anchor);
        if candidate.is_finite() && candidate > 0.0 {
            return Ok(candidate);
        }
    }
    let (ma, ea) = stats::frexp(anchor);
    let k_float = (total_log / std::f64::consts::LN_2).round();
    let k = if k_float.is_finite() && k_float.abs() <= 4096.0 {
        k_float as i32
    } else {
        return Err(crate::Error::Validation(
            "scaled exponential factor overflowed or underflowed f64".into(),
        ));
    };
    let rem = total_log - f64::from(k) * std::f64::consts::LN_2;
    let out = stats::ldexp(ma * rem.exp(), ea + k);
    if !out.is_finite() || out <= 0.0 {
        return Err(crate::Error::Validation(
            "scaled exponential factor overflowed or underflowed f64".into(),
        ));
    }
    Ok(out)
}

/// Evaluate `level * (1 + growth)` for strictly positive `level` and finite
/// `growth > -1.0` without losing small increments near large levels.
///
/// # Arguments
///
/// * `level` - Strictly positive finite starting level.
/// * `growth` - Finite simple growth factor strictly greater than `-1.0`.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] if `level <= 0.0`, `growth <= -1.0`,
/// either value is non-finite, or the product leaves the positive finite binary64 range.
pub fn scale_mul_one_plus(level: f64, growth: f64) -> crate::Result<f64> {
    if !level.is_finite() || level <= 0.0 || !growth.is_finite() || growth <= -1.0 {
        return Err(crate::Error::Validation(format!(
            "scaled growth step requires positive level and growth > -1 (got level={level}, growth={growth})"
        )));
    }
    if growth == 0.0 {
        return Ok(level);
    }
    let direct = if growth.abs() <= 0.5 {
        level.mul_add(growth, level)
    } else {
        level * (1.0 + growth)
    };
    if direct.is_finite() && direct > 0.0 {
        return Ok(direct);
    }
    let (ml, el) = stats::frexp(level);
    let (mg, eg) = stats::frexp(1.0 + growth);
    let out = stats::ldexp(ml * mg, el + eg);
    if !out.is_finite() || out <= 0.0 {
        return Err(crate::Error::Validation(
            "scaled growth step overflowed or underflowed f64".into(),
        ));
    }
    Ok(out)
}
