//! Numerically stable logarithms of positive ratios.

use super::stats;

#[inline]
fn diff_of_products(a: f64, b: f64, c: f64, d: f64) -> f64 {
    let cd = c * d;
    let err = (-c).mul_add(d, cd);
    let dop = a.mul_add(b, -cd);
    dop + err
}

/// Evaluate `ln((a * b) / (c * d))` for strictly positive finite inputs with `frexp` scaling and FMA.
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
            return (diff / den).ln_1p();
        }
    }

    ((ma * mb) / (mc * md)).ln() + f64::from(exp_diff) * std::f64::consts::LN_2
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
