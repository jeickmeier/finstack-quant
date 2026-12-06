//! Numerical tolerances, rounding, and clamping helpers.

/// Tolerance for checking if a value is effectively zero.
///
/// Used across the workspace for near-zero guards, safe division, and approximate
/// equality comparisons. Value: 1e-10 (well above f64 machine epsilon ~2.2e-16
/// but small enough to catch actual zeros vs meaningful small values).
pub const ZERO_TOLERANCE: f64 = 1e-10;

/// Quantize a finite binary64 number to decimal places, rounding ties away from zero.
/// The decimal target is converted once to the nearest binary64 value.
/// Returns an error if that conversion overflows.
///
/// # Arguments
///
/// * `x` - Finite input as represented in binary64. A rounded zero retains its sign.
/// * `digits` - Decimal places to retain. Negative values round to multiples of ten.
///
/// # Examples
///
/// ```
/// use finstack_quant_core::math::round_half_away;
/// assert_eq!(round_half_away(-2.5, 0)?, -3.0);
/// assert_eq!(round_half_away(2.675, 2)?, 2.67);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn round_half_away(x: f64, digits: i32) -> crate::Result<f64> {
    if !x.is_finite() {
        return Err(crate::Error::Validation(
            "round requires a finite value".into(),
        ));
    }
    if digits == 0 {
        return Ok(x.round());
    }
    if x == 0.0 || digits >= 324 || (digits > 0 && x.fract() == 0.0) {
        return Ok(x);
    }
    if digits <= -309 {
        return Ok(0.0_f64.copysign(x));
    }
    // Exact TwoProd + Clinger division fast path for 1 <= digits <= 22:
    // Every 10^d for 0 <= d <= 22 is exact in binary64. When `ax >= 1e-290`
    // and `hi = ax * 10^d < 2^52`, `(hi, lo)` represents `ax * 10^d` exactly
    // with `ulp(hi) <= 0.5` and `|lo| <= 0.25`, so the half-away decision is
    // exact and `rounded_int / 10^d` is correctly rounded to nearest binary64.
    const POW10_EXACT: [f64; 23] = [
        1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
        1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
    ];
    let ax = x.abs();
    if (1..=22).contains(&digits) {
        let scale = POW10_EXACT[digits as usize];
        if ax < 0.25 / scale {
            return Ok(0.0_f64.copysign(x));
        }
        if ax >= 1e-290 {
            let hi = ax * scale;
            if hi < 4_503_599_627_370_496.0 {
                let lo = ax.mul_add(scale, -hi);
                let n = hi.trunc();
                let frac = hi - n;
                let rounded_int =
                    if frac > 0.5 || (frac.to_bits() == 0.5_f64.to_bits() && lo >= 0.0) {
                        n + 1.0
                    } else {
                        n
                    };
                return Ok((rounded_int / scale).copysign(x));
            }
        }
    }
    round_half_away_slow(x, digits)
}

#[cold]
fn round_half_away_slow(x: f64, digits: i32) -> crate::Result<f64> {
    use num_bigint::BigInt;
    use num_rational::BigRational;
    use num_traits::ToPrimitive;

    let magnitude = BigRational::from_float(x.abs())
        .ok_or_else(|| crate::Error::Validation("round requires a finite value".into()))?;
    let power = BigInt::from(10u8).pow(digits.unsigned_abs());
    let rounded = if digits > 0 {
        (magnitude * &power).round() / power
    } else {
        (magnitude / &power).round() * power
    };
    rounded
        .to_f64()
        .filter(|v| v.is_finite())
        .map(|v| v.copysign(x))
        .ok_or_else(|| crate::Error::Validation("rounded result exceeds binary64 range".into()))
}

/// Clamp a finite value to an inclusive, ordered interval.
///
/// # Arguments
///
/// * `x` - Finite value to restrict. An in-range value retains its zero sign.
/// * `lo` - Finite inclusive lower bound.
/// * `hi` - Finite inclusive upper bound, at least `lo`.
pub fn clamp(x: f64, lo: f64, hi: f64) -> crate::Result<f64> {
    if !x.is_finite() || !lo.is_finite() || !hi.is_finite() || lo > hi {
        return Err(crate::Error::Validation(
            "clamp requires finite values and ordered bounds".into(),
        ));
    }
    if (lo..=hi).contains(&x) {
        return Ok(x);
    }
    Ok(if x < lo { lo } else { hi })
}
