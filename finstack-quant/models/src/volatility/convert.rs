//! Explicit conversion of at-the-forward annual volatility quotes.
use finstack_quant_core::math::special_functions::{erf_inv, erfc_inv};
use finstack_quant_core::validation::{validate_f64_finite, validate_f64_non_negative};
use finstack_quant_core::{Error, InputError, Result};
use num_rational::BigRational;
use num_traits::{Signed, ToPrimitive, Zero};
use std::f64::consts::{SQRT_2, TAU};

/// Annual volatility quotation law. Relative laws require a positive displaced forward.
#[derive(
    Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum VolatilityConvention {
    /// Normal absolute volatility in decimal rate units per square-root year
    Normal,
    /// Lognormal (Black) relative volatility as a decimal per square-root year
    Lognormal,
    /// Shifted lognormal for negative rates
    ShiftedLognormal {
        /// Additive displacement in the same decimal rate or price units as forward and strike
        shift: f64,
    },
}

fn exact(value: f64) -> Result<BigRational> {
    BigRational::from_float(value)
        .ok_or_else(|| Error::Internal("non-finite ATM conversion intermediate".into()))
}

fn positive_float(value: &BigRational) -> Result<f64> {
    value
        .to_f64()
        .filter(|x| x.is_finite() && *x > 0.0)
        .ok_or_else(|| {
            Error::Internal("positive ATM inverse coordinate outside representable range".into())
        })
}

fn level(forward: f64, law: VolatilityConvention) -> Result<Option<BigRational>> {
    let shift = match law {
        VolatilityConvention::Normal => return Ok(None),
        VolatilityConvention::Lognormal => {
            if forward <= 0.0 {
                return Err(Error::Validation(format!(
                    "Lognormal volatility requires positive forward, got {forward}"
                )));
            }
            0.0
        }
        VolatilityConvention::ShiftedLognormal { shift } => shift,
    };
    validate_f64_finite(shift, "ATM shift")?;
    let level = exact(forward)? + exact(shift)?;
    if !level.is_positive() || level > exact(f64::MAX)? {
        return Err(Error::Validation(format!(
            "Shifted forward must be positive and in range: {forward} + {shift}"
        )));
    }
    Ok(Some(level))
}

// The rational products preserve displaced sums, tails and the scale of
// premiums that cannot themselves be returned as binary64.
fn premium(level: Option<&BigRational>, vol: f64, h: f64) -> Result<BigRational> {
    let total = exact(vol)? * exact(h)?;
    let Some(a) = level else {
        return Ok(total / exact(TAU.sqrt())?);
    };
    let u = (vol * (0.5 / SQRT_2)) * h;
    if u <= 2.0_f64.powi(-27) {
        return Ok(a * total / exact(TAU.sqrt())?);
    }
    if u <= 0.5 {
        return Ok(a * exact(libm::erf(u))?);
    }
    let gap = libm::erfc(u);
    // If erfc underflows, a different represented displacement can still
    // make the target gap resolvable. Preserve the tail when it can matter.
    let tail = if gap == 0.0 && u < 40.0 {
        let log_gap = std::f64::consts::LN_2
            + finstack_quant_core::math::special_functions::log_norm_cdf(-u * SQRT_2)?;
        exact((log_gap / 4.0).exp())?.pow(4)
    } else {
        exact(gap)?
    };
    Ok(a - a * tail)
}

// Near a Black cap, testing the rounded normal premium against A loses
// the sign. Rationalize A - sigma sqrt(T/2pi) and retain the low part of 2pi.
fn normal_gap(a: &BigRational, vol: f64, t: f64, p: &BigRational) -> Result<BigRational> {
    let tau = exact(TAU)? + exact(2.449_293_598_294_706_4e-16)?;
    let lhs = a * a * &tau;
    let diff = &lhs - exact(vol)?.pow(2) * exact(t)?;
    if diff.abs() <= &lhs * exact(1e-32)? {
        return Err(Error::Internal(
            "normal premium cannot be distinguished from Black cap".into(),
        ));
    }
    Ok(diff / (tau * (a + p)))
}

/// Match the original at-the-forward (strike equals forward) unit premium.
///
/// # Arguments
///
/// * `vol` - Nonnegative annual source volatility. Normal quotes use forward
///   units, Black and shifted Black use decimal relative volatility.
/// * `from_convention` - Source quote law and any displacement in forward units.
/// * `to_convention` - Target law on the same forward, strike and clock.
/// * `forward_rate` - Finite original forward. Each relative law requires a
///   positive, representable effective level.
/// * `time_to_expiry` - Strictly positive model years shared by both laws.
/// * `price_abs_tol` - Nonnegative absolute tolerance in unit premium.
/// * `price_rel_tol` - Fraction strictly between zero and one. Both replay
///   gates apply to the premium or, if smaller, its target Black cap gap.
///
/// # Errors
///
/// Rejects invalid domains, an impossible finite Black target, unresolved
/// probabilities, or failure to replay the returned volatility within both tolerances.
pub fn convert_atm_volatility(
    vol: f64,
    from_convention: VolatilityConvention,
    to_convention: VolatilityConvention,
    forward_rate: f64,
    time_to_expiry: f64,
    price_abs_tol: f64,
    price_rel_tol: f64,
) -> Result<f64> {
    validate_f64_finite(forward_rate, "ATM forward")?;
    validate_f64_non_negative(vol, "ATM volatility")?;
    validate_f64_non_negative(price_abs_tol, "price_abs_tol")?;
    if !(price_rel_tol > 0.0 && price_rel_tol < 1.0) {
        return Err(Error::Validation(
            "price_rel_tol must be strictly between zero and one".into(),
        ));
    }
    if !time_to_expiry.is_finite() || time_to_expiry <= 0.0 {
        return Err(Error::Validation(format!(
            "Invalid time to expiry {time_to_expiry}: expected finite positive years"
        )));
    }
    let source = level(forward_rate, from_convention)?;
    let target = level(forward_rate, to_convention)?;
    if vol == 0.0 {
        return Ok(0.0);
    }
    if source == target {
        return Ok(vol);
    }
    let h = time_to_expiry.sqrt();
    let p = premium(source.as_ref(), vol, h)?;
    let (candidate, reference, complement) = if let Some(a) = &target {
        let gap = if source.is_none() {
            normal_gap(a, vol, time_to_expiry, &p)?
        } else {
            a - &p
        };
        if gap <= BigRational::zero() {
            return Err(Error::Validation(
                "source ATM premium reaches or exceeds the target Black cap".into(),
            ));
        }
        let complement = gap < p;
        let reference = if complement { gap } else { p };
        let ratio = &reference / a;
        let sigma = if !complement && ratio <= exact(2.0_f64.powi(-27))? {
            ratio * exact(TAU.sqrt())? / exact(h)?
        } else {
            let probability = positive_float(&ratio)?;
            let u = if complement {
                erfc_inv(probability)?
            } else {
                erf_inv(probability)?
            };
            exact(u)? * exact(2.0 * SQRT_2)? / exact(h)?
        };
        (positive_float(&sigma)?, reference, complement)
    } else {
        (
            positive_float(&(&p * exact(TAU.sqrt())? / exact(h)?))?,
            p,
            false,
        )
    };
    let replay = premium(target.as_ref(), candidate, h)?;
    let actual = match &target {
        Some(a) if complement => a - replay,
        _ => replay,
    };
    let residual = (actual - &reference).abs();
    let tolerance = exact(price_abs_tol)?.min(&reference * exact(price_rel_tol)?);
    if residual > tolerance {
        return Err(InputError::VolatilityConversionFailed {
            tolerance: tolerance.to_f64().unwrap_or(f64::INFINITY),
            residual: residual.to_f64().unwrap_or(f64::INFINITY),
        }
        .into());
    }
    Ok(candidate)
}

#[cfg(test)]
mod tests {
    use super::VolatilityConvention;
    use super::*;
    use crate::closed_form::{bachelier_call, black_call};

    fn atm_price(convention: VolatilityConvention, forward: f64, vol: f64, t: f64) -> f64 {
        match convention {
            VolatilityConvention::Normal => bachelier_call(forward, forward, vol, t),
            VolatilityConvention::Lognormal => black_call(forward, forward, vol, t),
            VolatilityConvention::ShiftedLognormal { shift } => {
                black_call(forward + shift, forward + shift, vol, t)
            }
        }
    }

    fn assert_price_matched(
        from_conv: VolatilityConvention,
        to_conv: VolatilityConvention,
        forward: f64,
        t: f64,
        from_vol: f64,
        to_vol: f64,
    ) {
        let p_from = atm_price(from_conv, forward, from_vol, t);
        let p_to = atm_price(to_conv, forward, to_vol, t);
        let err = (p_to - p_from).abs();
        assert!(
            err <= 1e-12,
            "ATM price mismatch: from={p_from}, to={p_to}, err={err}, forward={forward}, t={t}, from_vol={from_vol}, to_vol={to_vol}"
        );
    }

    #[test]
    fn test_normal_vs_lognormal_atm_conversion() {
        let forward = 0.05; // 5% forward rate
        let normal_vol = 0.01; // 100bp normal vol

        // Convert to lognormal
        let lognormal_vol = convert_atm_volatility(
            normal_vol,
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            forward,
            1.0,
            1e-12,
            1e-9,
        )
        .expect("conversion should succeed");

        assert_price_matched(
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            forward,
            1.0,
            normal_vol,
            lognormal_vol,
        );

        // Convert back
        let recovered_normal = convert_atm_volatility(
            lognormal_vol,
            VolatilityConvention::Lognormal,
            VolatilityConvention::Normal,
            forward,
            1.0,
            1e-12,
            1e-9,
        )
        .expect("conversion should succeed");

        assert!((recovered_normal - normal_vol).abs() < 1e-10);
    }

    #[test]
    fn test_round_trip_normal_to_shifted_lognormal() {
        let forward = 0.03;
        let normal_vol = 0.008;
        let shift = 0.02;

        let shifted_ln = convert_atm_volatility(
            normal_vol,
            VolatilityConvention::Normal,
            VolatilityConvention::ShiftedLognormal { shift },
            forward,
            1.0,
            1e-12,
            1e-9,
        )
        .expect("conversion should succeed");

        assert_price_matched(
            VolatilityConvention::Normal,
            VolatilityConvention::ShiftedLognormal { shift },
            forward,
            1.0,
            normal_vol,
            shifted_ln,
        );

        let recovered = convert_atm_volatility(
            shifted_ln,
            VolatilityConvention::ShiftedLognormal { shift },
            VolatilityConvention::Normal,
            forward,
            1.0,
            1e-12,
            1e-9,
        )
        .expect("conversion should succeed");

        assert!(
            (recovered - normal_vol).abs() < 1e-8,
            "Round trip failed: got {recovered}, expected {normal_vol}"
        );
    }

    #[test]
    fn test_round_trip_lognormal_to_shifted_lognormal() {
        let forward = 0.04;
        let ln_vol = 0.25;
        let shift = 0.01;

        let shifted_ln = convert_atm_volatility(
            ln_vol,
            VolatilityConvention::Lognormal,
            VolatilityConvention::ShiftedLognormal { shift },
            forward,
            1.0,
            1e-12,
            1e-9,
        )
        .expect("conversion should succeed");

        assert_price_matched(
            VolatilityConvention::Lognormal,
            VolatilityConvention::ShiftedLognormal { shift },
            forward,
            1.0,
            ln_vol,
            shifted_ln,
        );

        let recovered = convert_atm_volatility(
            shifted_ln,
            VolatilityConvention::ShiftedLognormal { shift },
            VolatilityConvention::Lognormal,
            forward,
            1.0,
            1e-12,
            1e-9,
        )
        .expect("conversion should succeed");

        assert!(
            (recovered - ln_vol).abs() < 1e-8,
            "Round trip failed: got {recovered}, expected {ln_vol}"
        );
    }

    #[test]
    fn test_negative_forward_lognormal_errors() {
        let forward = -0.01; // -1% forward rate
        let normal_vol = 0.01;

        let result = convert_atm_volatility(
            normal_vol,
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            forward,
            1.0,
            1e-12,
            1e-9,
        );

        let err = result.expect_err("expected error for negative forward");
        assert!(
            err.to_string()
                .contains("Lognormal volatility requires positive forward"),
            "Expected NonPositiveForwardForLognormal error, got: {err}"
        );
    }

    #[test]
    fn test_negative_forward_with_shifted_lognormal() {
        let forward = -0.01; // -1% forward rate
        let normal_vol = 0.01;
        let shift = 0.02; // Shift makes (F + shift) = 1% > 0

        // This should succeed because shifted forward is positive
        let shifted_ln = convert_atm_volatility(
            normal_vol,
            VolatilityConvention::Normal,
            VolatilityConvention::ShiftedLognormal { shift },
            forward,
            1.0,
            1e-12,
            1e-9,
        )
        .expect("conversion should succeed with sufficient shift");

        assert!(shifted_ln > 0.0);
    }

    #[test]
    fn test_insufficient_shift_errors() {
        let forward = -0.03; // -3% forward rate
        let normal_vol = 0.01;
        let shift = 0.02; // Insufficient: (F + shift) = -1% < 0

        let result = convert_atm_volatility(
            normal_vol,
            VolatilityConvention::Normal,
            VolatilityConvention::ShiftedLognormal { shift },
            forward,
            1.0,
            1e-12,
            1e-9,
        );

        let err = result.expect_err("expected error for insufficient shift");
        assert!(
            err.to_string().contains("Shifted forward must be positive"),
            "Expected NonPositiveShiftedForward error, got: {err}"
        );
    }

    #[test]
    fn test_invalid_volatility_errors() {
        let forward = 0.05;

        // Zero volatility
        let result = convert_atm_volatility(
            0.0,
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            forward,
            1.0,
            1e-12,
            1e-9,
        );
        assert_eq!(result.unwrap(), 0.0);

        // Negative volatility
        let result = convert_atm_volatility(
            -0.1,
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            forward,
            1.0,
            1e-12,
            1e-9,
        );
        assert!(result.is_err());

        // NaN volatility
        let result = convert_atm_volatility(
            f64::NAN,
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            forward,
            1.0,
            1e-12,
            1e-9,
        );
        assert!(result.is_err());

        // Infinite volatility
        let result = convert_atm_volatility(
            f64::INFINITY,
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            forward,
            1.0,
            1e-12,
            1e-9,
        );
        assert!(result.is_err());
    }

    #[test]
    fn test_invalid_time_to_expiry_errors() {
        let result = convert_atm_volatility(
            0.01,
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            0.05,
            -1.0,
            1e-12,
            1e-9,
        );

        let err = result.expect_err("expected error for negative time to expiry");
        assert!(
            err.to_string().contains("Invalid time to expiry"),
            "Expected InvalidTimeToExpiry error, got: {err}"
        );
    }

    #[test]
    fn test_same_convention_returns_unchanged() {
        let vol = 0.15;
        let forward = 0.05;

        // Normal -> Normal
        let result = convert_atm_volatility(
            vol,
            VolatilityConvention::Normal,
            VolatilityConvention::Normal,
            forward,
            1.0,
            1e-12,
            1e-9,
        )
        .expect("should succeed");
        assert_eq!(result, vol);

        // Lognormal -> Lognormal
        let result = convert_atm_volatility(
            vol,
            VolatilityConvention::Lognormal,
            VolatilityConvention::Lognormal,
            forward,
            1.0,
            1e-12,
            1e-9,
        )
        .expect("should succeed");
        assert_eq!(result, vol);

        // ShiftedLognormal -> ShiftedLognormal (same shift)
        let result = convert_atm_volatility(
            vol,
            VolatilityConvention::ShiftedLognormal { shift: 0.02 },
            VolatilityConvention::ShiftedLognormal { shift: 0.02 },
            forward,
            1.0,
            1e-12,
            1e-9,
        )
        .expect("should succeed");
        assert_eq!(result, vol);
    }

    #[test]
    fn test_different_shifts_conversion() {
        let forward = 0.03;
        let vol = 0.20;
        let shift1 = 0.01;
        let shift2 = 0.03;

        let converted = convert_atm_volatility(
            vol,
            VolatilityConvention::ShiftedLognormal { shift: shift1 },
            VolatilityConvention::ShiftedLognormal { shift: shift2 },
            forward,
            1.0,
            1e-12,
            1e-9,
        )
        .expect("conversion should succeed");

        assert_price_matched(
            VolatilityConvention::ShiftedLognormal { shift: shift1 },
            VolatilityConvention::ShiftedLognormal { shift: shift2 },
            forward,
            1.0,
            vol,
            converted,
        );

        // Round trip
        let recovered = convert_atm_volatility(
            converted,
            VolatilityConvention::ShiftedLognormal { shift: shift2 },
            VolatilityConvention::ShiftedLognormal { shift: shift1 },
            forward,
            1.0,
            1e-12,
            1e-9,
        )
        .expect("conversion should succeed");

        assert!(
            (recovered - vol).abs() < 1e-8,
            "Round trip failed: got {recovered}, expected {vol}"
        );
    }

    #[test]
    fn test_zero_time_to_expiry() {
        assert!(
            convert_atm_volatility(
                0.15,
                VolatilityConvention::Normal,
                VolatilityConvention::Lognormal,
                0.05,
                0.0,
                1e-12,
                1e-9,
            )
            .is_err()
        );
    }

    #[test]
    fn test_representative_atm_cases() {
        // Test cases representing typical market scenarios

        // Case 1: Low rate environment
        let normal_vol = 0.005; // 50bp normal vol
        let forward = 0.01; // 1% forward
        let t = 1.0;

        let result = convert_atm_volatility(
            normal_vol,
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            forward,
            t,
            1e-12,
            1e-9,
        )
        .expect("should succeed");

        assert_price_matched(
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            forward,
            t,
            normal_vol,
            result,
        );

        // Case 2: Higher rate environment
        let normal_vol = 0.012; // 120bp normal vol
        let forward = 0.04; // 4% forward
        let t = 1.0;
        let result = convert_atm_volatility(
            normal_vol,
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            forward,
            t,
            1e-12,
            1e-9,
        )
        .expect("should succeed");
        assert_price_matched(
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            forward,
            t,
            normal_vol,
            result,
        );

        // Case 3: Longer expiry
        let normal_vol = 0.008;
        let forward = 0.03;

        let ln_1y = convert_atm_volatility(
            normal_vol,
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            forward,
            1.0,
            1e-12,
            1e-9,
        )
        .expect("should succeed");

        let ln_5y = convert_atm_volatility(
            normal_vol,
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            forward,
            5.0,
            1e-12,
            1e-9,
        )
        .expect("should succeed");

        // Both should price-match for their respective expiries.
        assert_price_matched(
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            forward,
            1.0,
            normal_vol,
            ln_1y,
        );
        assert_price_matched(
            VolatilityConvention::Normal,
            VolatilityConvention::Lognormal,
            forward,
            5.0,
            normal_vol,
            ln_5y,
        );
    }
}
