//! Exact power-of-two scaling, origin-clamped centering and standardization helpers.
//!
//! Use binary scaling to preserve ratios across a change of units. For
//! statistical standardization, fit population moments once on the training
//! sample and retain them to transform later inputs and restore outputs.

use crate::checks::{check_finite, max_abs};
use finstack_quant_core::{
    Error, Result,
    math::{elementary, stats::CenterScale},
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
    // frexp normalizes subnormals too. A negative powi exponent
    // can overflow the reciprocal's denominator before rounding.
    let (_, exponent) = libm::frexp(largest);
    Ok(libm::scalbn(0.5, exponent))
}

/// Return an exact power-of-two scale at the binary-exponent midpoint of `scales`.
///
/// [`scaled_levels`] produces exact powers of two, including subnormals. Computing
/// the midpoint via `min_exp + (max_exp - min_exp) / 2` avoids exponent-sum overflow.
pub(crate) fn midpoint_power_of_two_scale(scales: &[f64]) -> Result<f64> {
    if scales.is_empty() {
        return Err(Error::Validation("cannot scale an empty slice".into()));
    }
    let mut min_exp = i32::MAX;
    let mut max_exp = i32::MIN;
    for &s in scales {
        if !s.is_finite() || s <= 0.0 {
            return Err(Error::Validation(
                "scale magnitudes must be finite and positive".into(),
            ));
        }
        let (_, exp) = libm::frexp(s);
        min_exp = min_exp.min(exp);
        max_exp = max_exp.max(exp);
    }
    Ok(libm::scalbn(0.5, min_exp + (max_exp - min_exp) / 2))
}

/// Scale `value` by the exact power of two `2^exp` without materializing `2^exp`.
pub(crate) fn scale_pow2(value: f64, exp: i32) -> f64 {
    libm::scalbn(value, exp)
}

/// Return the binary exponent `exp` such that `scale == 2^exp` for a positive power of two.
pub(crate) fn pow2_exponent(scale: f64) -> Result<i32> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err(Error::Validation(
            "power-of-two scale must be finite and positive".into(),
        ));
    }
    let (frac, exp) = libm::frexp(scale);
    if frac.to_bits() != 0.5_f64.to_bits() {
        return Err(Error::Validation(
            "scale must be an exact power of two".into(),
        ));
    }
    Ok(exp - 1)
}

/// Divide `y` by a common exact power of two so extreme magnitudes stay representable.
pub(crate) fn scaled_levels(y: &[f64]) -> Result<(Vec<f64>, f64)> {
    check_finite(y)?;
    let scale = power_of_two_scale(max_abs(y))?;
    if scale.total_cmp(&1.0).is_eq() {
        return Ok((y.to_vec(), 1.0));
    }
    let scaled: Vec<f64> = y.iter().map(|&value| value / scale).collect();
    if scaled
        .iter()
        .zip(y)
        .any(|(v, raw)| (v * scale).to_bits() != raw.to_bits())
    {
        return Err(Error::Validation(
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
/// Returns `(centered_scaled, center_in_input_units, exponent)` such that
/// `centered_scaled[i] = (values[i] - center) * 2^-exponent`. Returning the
/// binary exponent avoids overflowing `2^1024` when the sample span reaches `f64::MAX`.
pub(crate) fn center_scaled(values: &[f64]) -> Result<(Vec<f64>, f64, i32)> {
    if values.is_empty() {
        return Err(Error::Validation("cannot center an empty slice".into()));
    }
    check_finite(values)?;
    let cs =
        CenterScale::fit(values).map_err(|err| crate::map_core_numeric("Centering failed", err))?;
    let shifted = values
        .iter()
        .map(|&v| {
            cs.centered_scaled(v)
                .map_err(|err| crate::map_core_numeric("Centering failed", err))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((shifted, cs.mean(), cs.exponent()))
}

// Likelihoods acquire a log-scale Jacobian when converted back to original units.
/// Population-standardized observations and the fitted Core transformation.
/// Reuse the fitted transformation for future observations in the same units.
pub(crate) struct Standardized {
    pub(crate) values: Vec<f64>,
    pub(crate) location: f64,
    pub(crate) scale: f64,
    core: CenterScale,
}

impl Standardized {
    /// Fit finite, nonconstant observations using the population divisor.
    pub(crate) fn new(y: &[f64]) -> Result<Self> {
        check_finite(y)?;
        let cs = CenterScale::fit(y)
            .map_err(|err| crate::map_core_numeric("Standardization failed", err))?;
        if cs.is_constant() {
            return Err(Error::Validation(
                "standardization requires nonconstant finite data".into(),
            ));
        }
        let scale = cs
            .population_std()
            .map_err(|err| crate::map_core_numeric("Standardization scale failed", err))?
            .ok_or_else(|| {
                Error::Validation("standardization requires nonconstant finite data".into())
            })?;
        let location = cs.mean();
        if !location.is_finite() || !scale.is_finite() || scale <= 0.0 {
            return Err(Error::Computation(
                "standardized moments exceeded finite representable range".into(),
            ));
        }
        let values = y
            .iter()
            .map(|&v| {
                cs.standardize_population(v)
                    .map_err(|err| crate::map_core_numeric("Standardization failed", err))?
                    .ok_or_else(|| {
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
        check_finite(&[x])?;
        self.core
            .standardize_population(x)
            .map_err(|err| crate::map_core_numeric("Standardization failed", err))?
            .ok_or_else(|| {
                Error::Validation("standardization requires nonconstant finite data".into())
            })
    }

    /// Transform a standardized coordinate back to input units using the two-part center.
    pub(crate) fn inverse(&self, z: f64) -> Result<f64> {
        check_finite(&[z])?;
        self.core
            .inverse_population(z)
            .map_err(|err| crate::map_core_numeric("Inverse standardization failed", err))
    }

    /// Natural logarithm of the population scale factor for likelihood Jacobians.
    pub(crate) fn log_scale(&self) -> f64 {
        let sd_z = self.core.population_std_scaled().unwrap_or(1.0);
        f64::from(self.core.exponent()) * std::f64::consts::LN_2 + elementary::log(sd_z)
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
    fn center_scaled_handles_extreme_ranges_without_exponent_overflow() {
        // 1e308 * 2^-1024 = 0.5562684646268003457725581793331010160548...
        let (shifted, mean, exp) = center_scaled(&[0.0, 1e308]).expect("extreme nonnegative");
        assert_eq!(exp, 1024);
        assert!((mean - 5e307).abs() <= 1e292);
        assert!(shifted.iter().all(|v| v.is_finite()));
        assert!((shifted[0] + 0.278_134_232_313_400_2).abs() < 1e-15);
        assert!((shifted[1] - 0.278_134_232_313_400_2).abs() < 1e-15);

        let (shifted_sym, mean_sym, exp_sym) =
            center_scaled(&[-1e308, 1e308]).expect("extreme symmetric");
        assert_eq!(exp_sym, 1024);
        assert_eq!(mean_sym, 0.0);
        assert!(shifted_sym.iter().all(|v| v.is_finite()));
        assert!((shifted_sym[0] + 0.556_268_464_626_800_3).abs() < 1e-15);
        assert!((shifted_sym[1] - 0.556_268_464_626_800_3).abs() < 1e-15);

        assert!(matches!(center_scaled(&[]), Err(Error::Validation(_))));
        assert!(matches!(
            center_scaled(&[0.0, f64::NAN]),
            Err(Error::Validation(_))
        ));
    }

    #[test]
    fn pow2_exponent_and_scale_pow2_round_trip() {
        for exp in [-1074, -1022, -1, 0, 1, 512, 1023] {
            let scale = scale_pow2(1.0, exp);
            assert_eq!(pow2_exponent(scale).unwrap(), exp);
        }
        assert!(matches!(pow2_exponent(0.0), Err(Error::Validation(_))));
        assert!(matches!(pow2_exponent(-2.0), Err(Error::Validation(_))));
        assert!(matches!(pow2_exponent(3.0), Err(Error::Validation(_))));
        assert!(matches!(
            pow2_exponent(f64::INFINITY),
            Err(Error::Validation(_))
        ));
        assert_eq!(scale_pow2(0.5, 1024), f64::from_bits(0x7fe0_0000_0000_0000));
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
        assert!(matches!(
            Standardized::new(&[1.0, f64::INFINITY]),
            Err(Error::Validation(_))
        ));
    }

    #[test]
    fn origin_span_clamps_to_zero_and_rejects_nonfinite() {
        assert_eq!(origin_span(&[]).expect("empty"), (0.0, 0.0));
        assert_eq!(origin_span(&[10.0, 12.0, 15.0]).expect("pos"), (10.0, 5.0));
        assert_eq!(
            origin_span(&[-15.0, -12.0, -10.0]).expect("neg"),
            (-10.0, 5.0)
        );
        assert_eq!(origin_span(&[-3.0, 1.0, 5.0]).expect("span"), (0.0, 5.0));
        assert_eq!(origin_span(&[7.0, 7.0]).expect("const"), (7.0, 0.0));
        assert_eq!(
            origin_span(&[1e12 + 1.0, 1e12 + 3.0]).expect("offset"),
            (1e12 + 1.0, 2.0)
        );
        assert!(matches!(
            origin_span(&[1.0, f64::NAN]),
            Err(Error::Validation(_))
        ));
        assert!(matches!(
            origin_span(&[f64::INFINITY]),
            Err(Error::Validation(_))
        ));
    }

    #[test]
    fn standardized_apply_inverse_log_scale_and_constant_rejection() {
        for bad in [&[][..], &[1.0][..], &[5.0, 5.0, 5.0][..]] {
            assert!(
                matches!(Standardized::new(bad), Err(Error::Validation(_))),
                "expected Validation error for {bad:?}"
            );
        }

        // Independent 80-digit Python Decimal moments: sd = sqrt(2/3), ln(sd) = -0.20273255405408219.
        let y = [1_000_000_000_001., 1_000_000_000_002., 1_000_000_000_003.];
        let std = Standardized::new(&y).expect("standardized");
        assert!((std.log_scale() + 0.202_732_554_054_082_2).abs() < 1e-12);
        let z = std.apply(1_000_000_000_004.).expect("apply off-sample");
        // (1e12+4 - (1e12+2)) / sqrt(2/3) = sqrt(6) = 2.449489742783178
        assert!((z - 2.449_489_742_783_178).abs() < 1e-12);
        let round_trip = std.inverse(z).expect("inverse off-sample");
        // 1e12 has ULP ~1.22e-4 in binary64.
        assert!((round_trip - 1_000_000_000_004.).abs() < 1e-3);
        assert!(matches!(std.apply(f64::NAN), Err(Error::Validation(_))));
        assert!(matches!(
            std.inverse(f64::INFINITY),
            Err(Error::Validation(_))
        ));

        // Extreme scale [0, 1e200]: sd = 5e199, ln(sd) = 459.82387141824921 (80-digit Decimal).
        let huge = Standardized::new(&[0.0, 1e200]).expect("extreme standardized");
        assert!((huge.log_scale() - 459.823_871_418_249_2).abs() < 1e-12);
        assert!((huge.apply(1e200).expect("apply 1e200") - 1.0).abs() < 1e-14);
        assert!((huge.inverse(1.0).expect("inverse 1.0") - 1e200).abs() < 1e186);
    }
}
