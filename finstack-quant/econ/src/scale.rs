//! Exact power-of-two scaling, origin-clamped centering and standardization helpers.

use crate::checks::{check_finite, max_abs};
use finstack_quant_core::{Error, Result, math::stats::CenterScale};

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
    // frexp normalizes subnormals too. A negative powi exponent
    // can overflow the reciprocal's denominator before rounding.
    let (_, exponent) = libm::frexp(largest);
    Ok(libm::scalbn(0.5, exponent))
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
    let cs = CenterScale::fit(values)?;
    let unit = libm::scalbn(1.0, cs.exponent());
    let shifted = values
        .iter()
        .map(|&v| cs.centered_scaled(v))
        .collect::<Result<Vec<_>>>()?;
    Ok((shifted, cs.mean(), unit))
}

// Likelihoods acquire a log-scale Jacobian when converted back to original units.
pub(crate) struct Standardized {
    pub(crate) values: Vec<f64>,
    pub(crate) location: f64,
    pub(crate) scale: f64,
    core: CenterScale,
}

impl Standardized {
    pub(crate) fn new(y: &[f64]) -> Result<Self> {
        let cs = CenterScale::fit(y)?;
        if cs.is_constant() {
            return Err(Error::Validation(
                "standardization requires nonconstant finite data".into(),
            ));
        }
        let scale = cs.population_std()?.unwrap_or_default();
        let location = cs.mean();
        if !location.is_finite() || !scale.is_finite() || scale <= 0.0 {
            return Err(Error::Validation(
                "standardized moments exceeded finite representable range".into(),
            ));
        }
        let values = y
            .iter()
            .map(|&v| {
                cs.standardize_population(v)?.ok_or_else(|| {
                    Error::Validation("standardization requires nonconstant finite data".into())
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            values,
            location,
            scale,
            core: cs,
        })
    }

    /// Standardize an observation using the frozen two-part fitted transform.
    pub(crate) fn apply(&self, x: f64) -> Result<f64> {
        self.core.standardize_population(x)?.ok_or_else(|| {
            Error::Validation("standardization requires nonconstant finite data".into())
        })
    }

    /// Transform a standardized coordinate back to input units using the two-part center.
    pub(crate) fn inverse(&self, z: f64) -> Result<f64> {
        self.core.inverse_population(z)
    }

    /// Natural logarithm of the population scale factor for likelihood Jacobians.
    pub(crate) fn log_scale(&self) -> f64 {
        let sd_z = self.core.population_std_scaled().unwrap_or(1.0);
        f64::from(self.core.exponent()) * std::f64::consts::LN_2 + libm::log(sd_z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_of_two_scale_handles_zero_normal_and_subnormal() {
        assert_eq!(power_of_two_scale(0.0).expect("zero scale"), 1.0);
        assert_eq!(power_of_two_scale(3.0).expect("normal scale"), 2.0);
        // IEEE 754 bit patterns for 2^-1074, 2^-1050, and 1.5 times
        // the latter. These are exact without a reciprocal operation.
        for (input, expected, unit) in [
            (1, 1, 1.0),
            (0x0100_0000, 0x0100_0000, 1.0),
            (0x0180_0000, 0x0100_0000, 1.5),
        ] {
            let value = f64::from_bits(input);
            assert_eq!(power_of_two_scale(value).unwrap(), f64::from_bits(expected));
            let (scaled, scale) = scaled_levels(&[value]).unwrap();
            assert_eq!(scaled, [unit]);
            assert_eq!(scale, f64::from_bits(expected));
        }
    }

    #[test]
    fn scaled_levels_zeros_return_unit_scale() {
        let (scaled, scale) = scaled_levels(&[0.0, 0.0, 0.0]).expect("zeros");
        assert_eq!(scaled, [0.0, 0.0, 0.0]);
        assert_eq!(scale, 1.0);
    }

    #[test]
    fn standardized_handles_large_offset_without_cancellation() {
        let y = [1_000_000_000_001., 1_000_000_000_002., 1_000_000_000_003.];
        let std = Standardized::new(&y).expect("standardized");
        assert!((std.location - 1_000_000_000_002.).abs() < 1e-6);
        assert!((std.scale - 0.816496580927726).abs() < 1e-12);
        assert!((std.values[0] + 1.224744871391589).abs() < 1e-10);
        assert!(std.values[1].abs() < 1e-12);
        assert!((std.values[2] - 1.224744871391589).abs() < 1e-10);
    }
}
