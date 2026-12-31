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
    // Form the dimensionless argument from the complete product. Dividing a
    // subnormal quote first can erase it before a large horizon restores it.
    let u = (total.clone() / exact(2.0 * SQRT_2)?)
        .to_f64()
        .ok_or_else(|| Error::Internal("unresolved ATM deviation".into()))?;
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

// Absolute error bound of the linearized Black ATM law: the unrounded
// premium is below its linear term by at most that term times sigma² T / 24.
fn omitted_term(level: Option<&BigRational>, vol: f64, h: f64) -> Result<BigRational> {
    if level.is_none() || vol * h > 2.0 * SQRT_2 * 2.0_f64.powi(-27) {
        return Ok(BigRational::zero());
    }
    let sd = exact(vol)? * exact(h)?;
    Ok(premium(level, vol, h)? * sd.pow(2) / exact(24.0)?)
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
    let uncertainty =
        omitted_term(source.as_ref(), vol, h)? + omitted_term(target.as_ref(), candidate, h)?;
    if !uncertainty.is_zero() && (&residual - &tolerance).abs() <= uncertainty {
        return Err(Error::Internal(
            "small-variance ATM replay cannot resolve the supplied tolerance".into(),
        ));
    }
    if residual > tolerance {
        return Err(InputError::VolatilityConversionFailed {
            tolerance: tolerance.to_f64().unwrap_or(f64::INFINITY),
            residual: residual.to_f64().unwrap_or(f64::INFINITY),
        }
        .into());
    }
    Ok(candidate)
}

// Exact quote and calibration identity. A signed zero represents the same
// financial input, and an unordered comparison never identifies a match.
pub(super) fn same_number(a: f64, b: f64) -> bool {
    a.partial_cmp(&b) == Some(std::cmp::Ordering::Equal)
}

#[cfg(test)]
#[path = "tests/convert.rs"]
mod tests;
