//! Exact power-of-two scaling, origin-clamped centering and standardization helpers.

use crate::checks::{check_finite, max_abs};
use finstack_quant_core::{
    Error, Result,
    math::stats::{mean, population_std},
};

/// Return an exact power-of-two scale near `largest`, or `1.0` when `largest == 0.0`.
///
/// Subnormals are scaled down to their true binary exponent (down to `-1074`) so
/// tiny series retain unit magnitude without clamping at `f64::MIN_POSITIVE`.
pub(crate) fn power_of_two_scale(largest: f64) -> Result<f64> {
    if !largest.is_finite() || largest < 0.0 {
        return Err(Error::Validation(
            "scale magnitude must be finite and nonnegative".into(),
        ));
    }
    if largest == 0.0 {
        return Ok(1.0);
    }
    let exp = if largest >= f64::MIN_POSITIVE {
        ((largest.to_bits() >> 52) as i32) - 1023
    } else {
        // Normalize subnormals by 2^54 before reading their IEEE-754 exponent.
        let normalized = largest * 2.0_f64.powi(54);
        ((normalized.to_bits() >> 52) as i32) - 1023 - 54
    };
    let scale = if exp >= -1022 {
        f64::from_bits(((exp + 1023) as u64) << 52)
    } else {
        f64::from_bits(1_u64 << (exp + 1074))
    };
    Ok(scale)
}

/// Divide `y` by a common exact power of two so extreme magnitudes stay representable.
pub(crate) fn scaled_levels(y: &[f64]) -> Result<(Vec<f64>, f64)> {
    check_finite(y)?;
    let scale = power_of_two_scale(max_abs(y))?;
    if scale == 1.0 {
        return Ok((y.to_vec(), 1.0));
    }
    let scaled: Vec<f64> = y.iter().map(|&value| value / scale).collect();
    if scaled.iter().zip(y).any(|(v, raw)| v * scale != *raw) {
        return Err(Error::Internal(
            "Scaling lost information in the level series".into(),
        ));
    }
    Ok((scaled, scale))
}

/// Choose the origin closest to zero inside `[min, max]` and return `(origin, max |v - origin|)`.
///
/// Using `0.0.clamp(min, max)` leaves zero-spanning samples unshifted and eliminates
/// catastrophic cancellation when all observations share a large constant offset.
pub(crate) fn origin_span(values: &[f64]) -> Result<(f64, f64)> {
    check_finite(values)?;
    if values.is_empty() {
        return Ok((0.0, 0.0));
    }
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &value in values {
        lo = lo.min(value);
        hi = hi.max(value);
    }
    let origin = 0.0_f64.clamp(lo, hi);
    let span = (hi - origin).max(origin - lo);
    Ok((origin, span))
}

/// Center `values` cleanly after origin clamping and power-of-two scaling.
///
/// Returns `(centered_scaled, center_in_input_units, power_of_two_unit)`.
pub(crate) fn center_scaled(values: &[f64]) -> Result<(Vec<f64>, f64, f64)> {
    if values.is_empty() {
        return Err(Error::Validation("cannot center an empty slice".into()));
    }
    let (origin, span) = origin_span(values)?;
    let unit = power_of_two_scale(span)?;
    let mut shifted: Vec<f64> = values.iter().map(|&v| (v - origin) / unit).collect();
    let offset = mean(&shifted)?.unwrap_or(0.0);
    for value in &mut shifted {
        *value -= offset;
    }
    let center = offset.mul_add(unit, origin);
    Ok((shifted, center, unit))
}

// Likelihoods acquire a log-scale Jacobian when converted back to original units.
pub(crate) struct Standardized {
    pub(crate) values: Vec<f64>,
    pub(crate) location: f64,
    pub(crate) scale: f64,
}

impl Standardized {
    pub(crate) fn new(y: &[f64]) -> Result<Self> {
        let (mut values, location, unit) = center_scaled(y)?;
        let sd = population_std(&values)?.unwrap_or_default();
        if sd <= 0.0 || !sd.is_finite() {
            return Err(Error::Validation(
                "standardization requires nonconstant finite data".into(),
            ));
        }
        for value in &mut values {
            *value /= sd;
        }
        let scale = sd * unit;
        if !location.is_finite() || !scale.is_finite() || scale <= 0.0 {
            return Err(Error::Validation(
                "standardized moments exceeded finite representable range".into(),
            ));
        }
        Ok(Self {
            values,
            location,
            scale,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_of_two_scale_handles_zero_normal_and_subnormal() {
        assert_eq!(power_of_two_scale(0.0).expect("zero scale"), 1.0);
        assert_eq!(power_of_two_scale(3.0).expect("normal scale"), 2.0);
        let sub = 2.0_f64.powi(-1050);
        let scale = power_of_two_scale(sub).expect("subnormal scale");
        assert_eq!(scale, sub);
        assert_eq!(sub / scale, 1.0);
    }

    #[test]
    fn scaled_levels_zeros_return_unit_scale() {
        let (scaled, scale) = scaled_levels(&[0.0, 0.0, 0.0]).expect("zeros");
        assert_eq!(scaled, [0.0, 0.0, 0.0]);
        assert_eq!(scale, 1.0);
    }

    #[test]
    fn standardized_handles_large_offset_without_cancellation() {
        let y = [1.0e12 + 1.0, 1.0e12 + 2.0, 1.0e12 + 3.0];
        let std = Standardized::new(&y).expect("standardized");
        assert!((std.location - (1.0e12 + 2.0)).abs() < 1e-6);
        assert!((std.scale - (2.0_f64 / 3.0).sqrt()).abs() < 1e-12);
        assert!((std.values[0] + 1.224744871391589).abs() < 1e-10);
        assert!(std.values[1].abs() < 1e-12);
        assert!((std.values[2] - 1.224744871391589).abs() < 1e-10);
    }
}
