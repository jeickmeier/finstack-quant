//! Unit conversion constants and percentage scaling shared across the workspace.
//!
//! One definition of a basis point, of the decimal-to-percent factor and of a
//! percentage change, so no crate carries its own.

/// One basis point as a decimal rate (`0.0001`).
pub const ONE_BASIS_POINT: f64 = 0.0001;

/// Basis points in one unit of decimal rate (`10_000`).
pub const BASIS_POINTS_PER_UNIT: f64 = 10_000.0;

/// Multiplier from a decimal fraction to a percentage (`100`).
pub const DECIMAL_TO_PERCENT: f64 = 100.0;

/// Scale `value` by a percentage change, `value * (1 + pct / 100)`.
///
/// This is the `f64` counterpart of
/// [`Money::checked_scale_pct`](crate::money::Money::checked_scale_pct). A change
/// under 50% is added with one rounding, so a small shock on a large value is
/// not lost in forming the factor; a larger one is multiplied, so `-100.0` gives
/// exactly zero.
///
/// # Arguments
///
/// * `value` - Finite level to scale, in any unit; the result keeps that unit.
/// * `pct` - Finite percentage change in percentage points (`10.0` is `+10%`,
///   `-100.0` scales to zero).
///
/// # Errors
///
/// Returns [`Error::Validation`](crate::Error::Validation) when the result is
/// not finite, when a nonzero result underflows to zero, or when a nonzero
/// `pct` is too small to represent as a fraction.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::units::checked_scale_pct;
/// # fn main() -> finstack_quant_core::Result<()> {
///
/// assert_eq!(checked_scale_pct(200.0, -10.0)?, 180.0);
/// assert_eq!(checked_scale_pct(200.0, -100.0)?, 0.0);
/// # Ok(())
/// # }
/// ```
pub fn checked_scale_pct(value: f64, pct: f64) -> crate::Result<f64> {
    let fraction = pct / DECIMAL_TO_PERCENT;
    let multiplier = (DECIMAL_TO_PERCENT + pct) / DECIMAL_TO_PERCENT;
    let scaled = if fraction.abs() < 0.5 {
        value.mul_add(fraction, value)
    } else {
        value * multiplier
    };
    if !scaled.is_finite()
        || (fraction == 0.0 && pct != 0.0)
        || (scaled == 0.0 && value != 0.0 && multiplier != 0.0)
    {
        return Err(crate::Error::Validation(format!(
            "value {value} cannot be represented after a {pct}% change"
        )));
    }
    Ok(scaled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentage_change_handles_exact_zero_and_underflow() {
        assert_eq!(checked_scale_pct(70.0, -100.0).unwrap(), 0.0);
        assert!(checked_scale_pct(f64::from_bits(1), -99.0).is_err());
        assert!(checked_scale_pct(70.0, f64::from_bits(1)).is_err());
        assert!(checked_scale_pct(f64::MAX, 100.0).is_err());
        assert!(checked_scale_pct(70.0, f64::NAN).is_err());
    }
}
