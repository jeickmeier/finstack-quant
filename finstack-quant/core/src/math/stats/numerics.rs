//! Low-level floating-point and slice-validation helpers for statistical routines.

/// Maximum observation count whose integer conversion to IEEE-754 `f64`
/// remains exact (`2^53` on 64-bit targets, or `usize::MAX` on 32-bit targets).
pub(crate) const MAX_EXACT_COUNT: usize = match 1usize.checked_shl(53) {
    Some(limit) => limit,
    None => usize::MAX,
};

#[inline]
pub(crate) fn normalize_zero(x: f64) -> f64 {
    if x == 0.0 { 0.0 } else { x }
}

/// Binary exponent `exp` for finite nonzero `x` such that
/// `0.5 <= |ldexp(x, -exp)| < 1.0` (matches C `frexp`).
#[inline]
pub(crate) fn frexp_exp(x: f64) -> i32 {
    debug_assert!(x.is_finite() && x != 0.0);
    let abs = x.abs();
    let biased = ((abs.to_bits() >> 52) & 0x7ff) as i32;
    if biased > 0 {
        biased - 1022
    } else {
        // Normalize subnormals by multiplying by 2^54 (exact power of two).
        let scaled = abs * f64::from_bits(0x4350_0000_0000_0000);
        let s_biased = ((scaled.to_bits() >> 52) & 0x7ff) as i32;
        s_biased - 1022 - 54
    }
}

/// Binary mantissa `m` and exponent `exp` such that `x == ldexp(m, exp)` with `0.5 <= |m| < 1.0`.
#[inline]
pub(crate) fn frexp(x: f64) -> (f64, i32) {
    let exp = frexp_exp(x);
    (ldexp(x, -exp), exp)
}

/// Return exact binary64 `2^shift` when `shift` lies in the normal exponent range `[-1022, 1023]`.
#[inline]
pub(crate) fn pow2_normal(shift: i32) -> Option<f64> {
    if (-1022..=1023).contains(&shift) {
        Some(f64::from_bits(((1023 + shift) as u64) << 52))
    } else {
        None
    }
}

/// Exact power-of-two scaling `x * 2^shift` with a single IEEE-754 rounding.
#[inline]
pub(crate) fn ldexp(x: f64, shift: i32) -> f64 {
    if x == 0.0 || !x.is_finite() || shift == 0 {
        return x;
    }
    if let Some(scale) = pow2_normal(shift) {
        let y = x * scale;
        return if y == 0.0 { 0.0 } else { y };
    }
    normalize_zero(libm::scalbn(x, shift))
}

pub(crate) fn validate_finite_slice(xs: &[f64]) -> crate::Result<()> {
    if xs.len() > MAX_EXACT_COUNT {
        return Err(crate::Error::Validation(format!(
            "Sample count {} exceeds maximum exact count {MAX_EXACT_COUNT}",
            xs.len()
        )));
    }
    for &x in xs {
        if !x.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(x),
            }
            .into());
        }
    }
    Ok(())
}
