//! Internal rounding helpers backing `Money` arithmetic.
//!
//! Amounts are stored as `Decimal` values to provide accounting-grade
//! precision and deterministic arithmetic. The routines here provide Decimal arithmetic
//! on that representation and expose helpers that honour [`RoundingMode`].
//!
//! The rounding functions are used internally by `Money` operations and
//! are not part of the public API. For rounding examples, see `Money` documentation.

use crate::config::RoundingMode;
use crate::decimal::{decimal_from_parts, f64_to_decimal, shortest_parts};
use crate::{Error, InputError};
use num_bigint::BigInt;
use rust_decimal::Decimal;

/// Largest magnitude of a Decimal coefficient (96 bits).
const MAX_COEFFICIENT: u128 = (1_u128 << 96) - 1;

/// Sum `a + b`, exact to the minor unit (record 012 #6 with owner decision
/// D7, 2026-11-09).
///
/// The exact sum is returned when it is representable. Otherwise it is
/// rounded once, half-even, at the greatest scale whose coefficient fits,
/// provided that scale keeps every digit at or above `minor_unit_scale`
/// decimal places (the currency's minor unit). If keeping those digits does
/// not fit, the sum is `InputError::ConversionOverflow`: `1e28 + 0.01` USD is
/// an error (the cent would be lost), while sub-minor-unit model residue
/// beyond Decimal's 28-29 digits rounds.
///
/// # Arguments
///
/// * `a` - Left operand.
/// * `b` - Right operand.
/// * `minor_unit_scale` - Decimal places of the currency's minor unit; no digit at or above it may be dropped.
pub(crate) fn repr_add(a: Decimal, b: Decimal, minor_unit_scale: u32) -> Result<Decimal, Error> {
    linear(a, b, a.checked_add(b), |x, y| x + y, minor_unit_scale)
}

/// Difference `a - b`, exact to the minor unit; see [`repr_add`].
///
/// # Arguments
///
/// * `a` - Minuend.
/// * `b` - Subtrahend.
/// * `minor_unit_scale` - Decimal places of the currency's minor unit; no digit at or above it may be dropped.
pub(crate) fn repr_sub(a: Decimal, b: Decimal, minor_unit_scale: u32) -> Result<Decimal, Error> {
    linear(a, b, a.checked_sub(b), |x, y| x - y, minor_unit_scale)
}

/// Accept the dependency's result only when it kept the operands' common
/// scale (no rescale, so no rounding happened); otherwise decide exactly.
fn linear(
    a: Decimal,
    b: Decimal,
    dependency: Option<Decimal>,
    combine: fn(BigInt, BigInt) -> BigInt,
    minor_unit_scale: u32,
) -> Result<Decimal, Error> {
    let scale = a.scale().max(b.scale());
    if let Some(result) = dependency.filter(|result| result.scale() == scale) {
        return Ok(result);
    }
    let align = |d: Decimal| BigInt::from(d.mantissa()) * pow10(scale - d.scale());
    let exact = combine(align(a), align(b));
    represent_sum(exact, scale, minor_unit_scale)
}

pub(super) fn repr_sum(
    amounts: impl IntoIterator<Item = Decimal>,
    minor_unit_scale: u32,
) -> Result<Decimal, Error> {
    let mut scale = 0;
    let mut exact = BigInt::from(0);
    for amount in amounts {
        if amount.scale() > scale {
            exact *= pow10(amount.scale() - scale);
            scale = amount.scale();
        }
        exact += BigInt::from(amount.mantissa()) * pow10(scale - amount.scale());
    }
    represent_sum(exact, scale, minor_unit_scale)
}

fn represent_sum(exact: BigInt, scale: u32, minor_unit_scale: u32) -> Result<Decimal, Error> {
    let negative = exact.sign() == num_bigint::Sign::Minus;
    let magnitude = if negative { -exact } else { exact };
    let protected_scale = scale.min(minor_unit_scale);
    for target in (protected_scale..=scale).rev() {
        let divisor = pow10(scale - target);
        let remainder = &magnitude % &divisor;
        let quotient = &magnitude / &divisor;
        let twice_remainder = remainder * 2_u8;
        let odd = (&quotient % 2_u8) == BigInt::from(1_u8);
        let mut rounded = if twice_remainder > divisor || (twice_remainder == divisor && odd) {
            quotient + 1_u8
        } else {
            quotient
        };
        // At the protected scale the single rounding is final. A large
        // amount may fit only after removing exact trailing zeros from
        // that rounded coefficient (e.g. USD 1e28 plus 0.001). Never
        // round a second time or discard a nonzero protected digit.
        let mut stored_scale = target;
        if target == protected_scale {
            while stored_scale > 0
                && rounded > BigInt::from(MAX_COEFFICIENT)
                && &rounded % 10_u8 == BigInt::from(0_u8)
            {
                rounded /= 10_u8;
                stored_scale -= 1;
            }
        }
        if let Some(coefficient) = u128::try_from(&rounded)
            .ok()
            .filter(|c| *c <= MAX_COEFFICIENT)
        {
            let signed = coefficient as i128;
            return Ok(Decimal::from_i128_with_scale(
                if negative { -signed } else { signed },
                stored_scale,
            ));
        }
    }
    Err(InputError::ConversionOverflow.into())
}

fn pow10(exponent: u32) -> BigInt {
    num_traits::pow(BigInt::from(10_u8), exponent as usize)
}

/// Bounded product `a * factor` (record 012 #7).
///
/// The result is the exact product when representable, otherwise the exact
/// product rounded once, half-even, at the greatest scale whose coefficient
/// fits (the dependency's `checked_mul`, qualified against an exact
/// reference). Overflow is `InputError::ConversionOverflow`; a nonzero product
/// that rounds to zero is `InputError::DecimalUnderflow`.
pub(crate) fn repr_mul(a: Decimal, factor: Decimal) -> Result<Decimal, Error> {
    let product = a
        .checked_mul(factor)
        .ok_or(Error::Input(InputError::ConversionOverflow))?;
    if product.is_zero() && !a.is_zero() && !factor.is_zero() {
        return Err(InputError::DecimalUnderflow.into());
    }
    Ok(product)
}

/// Bounded quotient `a / divisor` (record 012 #7); see [`repr_mul`].
///
/// A zero divisor is `Error::Validation("division by zero")`.
pub(crate) fn repr_div(a: Decimal, divisor: Decimal) -> Result<Decimal, Error> {
    if divisor.is_zero() {
        return Err(Error::Validation("division by zero".into()));
    }
    let quotient = a
        .checked_div(divisor)
        .ok_or(Error::Input(InputError::ConversionOverflow))?;
    if quotient.is_zero() && !a.is_zero() {
        return Err(InputError::DecimalUnderflow.into());
    }
    Ok(quotient)
}

/// `f64` adapter for [`repr_mul`] (record 012 #4/#7, amended 2026-12-09):
/// multiplies `a` directly by `rhs`'s shortest round-trip decimal text in
/// `BigInt` and rounds once, half-even, at the greatest fitting scale in
/// `0..=28`.
///
/// Rejects non-finite `rhs` with `InputError::NonFiniteValue`, product overflow
/// with `InputError::ConversionOverflow`, and nonzero product underflow
/// (`|z| < 0.5e-28`) with `InputError::DecimalUnderflow`.
pub(crate) fn repr_mul_f64(a: Decimal, rhs: f64) -> Result<Decimal, Error> {
    let (rhs_neg, rhs_coeff, rhs_power) = shortest_parts(rhs)?;
    if a.is_zero() || rhs_coeff == 0 {
        return Ok(Decimal::ZERO);
    }
    // Fast zero-allocation path when `rhs` itself fits directly in `Decimal`.
    if let Ok(factor) = decimal_from_parts(rhs_neg, rhs_coeff, rhs_power) {
        return repr_mul(a, factor);
    }

    let negative = a.is_sign_negative() ^ rhs_neg;
    let net_power = rhs_power - i64::from(a.scale());
    if net_power >= 0 {
        // MAX_COEFFICIENT < 10^29, so any positive product with power >= 29 overflows.
        if net_power >= 29 {
            return Err(InputError::ConversionOverflow.into());
        }
        let exact = BigInt::from(a.mantissa().unsigned_abs())
            * BigInt::from(rhs_coeff)
            * pow10(net_power as u32);
        let Some(coeff) = u128::try_from(&exact)
            .ok()
            .filter(|&c| c <= MAX_COEFFICIENT)
        else {
            return Err(InputError::ConversionOverflow.into());
        };
        let signed = coeff as i128;
        return Ok(Decimal::from_i128_with_scale(
            if negative { -signed } else { signed },
            0,
        ));
    }

    let raw_scale = (-net_power) as u64;
    // |a.mantissa()| < 10^29 and rhs_coeff < 10^17 => exact < 10^46.
    // Beyond raw_scale = 75, exact / 10^raw_scale < 10^-29 < 0.5e-28.
    if raw_scale > 75 {
        return Err(InputError::DecimalUnderflow.into());
    }
    let raw_scale = raw_scale as u32;
    let exact = BigInt::from(a.mantissa().unsigned_abs()) * BigInt::from(rhs_coeff);
    round_exact_product(exact, negative, raw_scale)
}

/// Round `(-1)^negative * exact / 10^raw_scale` once, half-even, at the greatest
/// fitting Decimal scale in `0..=28`.
fn round_exact_product(exact: BigInt, negative: bool, raw_scale: u32) -> Result<Decimal, Error> {
    round_fraction(exact, negative, raw_scale, 1)
}

pub(super) fn repr_mul_fraction(
    a: Decimal,
    factor: Decimal,
    numerator: usize,
    denominator: usize,
) -> Result<Decimal, Error> {
    if denominator == 0 {
        return Err(Error::Validation("division by zero".into()));
    }
    if numerator == 0 || a.is_zero() || factor.is_zero() {
        return Ok(Decimal::ZERO);
    }
    // Extend integral inputs so a repeating fraction can fill all available digits.
    let scale = a.scale() + factor.scale();
    let exact = BigInt::from(a.mantissa().unsigned_abs())
        * factor.mantissa().unsigned_abs()
        * numerator
        * pow10(Decimal::MAX_SCALE.saturating_sub(scale));
    round_fraction(
        exact,
        a.is_sign_negative() ^ factor.is_sign_negative(),
        scale.max(Decimal::MAX_SCALE),
        denominator,
    )
}

fn round_fraction(
    exact: BigInt,
    negative: bool,
    raw_scale: u32,
    denominator: usize,
) -> Result<Decimal, Error> {
    let max_target = Decimal::MAX_SCALE.min(raw_scale);
    for target in (0..=max_target).rev() {
        let drop = raw_scale - target;
        let divisor = pow10(drop) * denominator;
        let quotient = &exact / &divisor;
        let remainder = &exact % &divisor;
        let twice_remainder = remainder * 2_u8;
        let odd = (&quotient % 2_u8) == BigInt::from(1_u8);
        let rounded = if twice_remainder > divisor || (twice_remainder == divisor && odd) {
            quotient + 1_u8
        } else {
            quotient
        };
        if let Some(coeff) = u128::try_from(&rounded)
            .ok()
            .filter(|&c| c <= MAX_COEFFICIENT)
        {
            if coeff == 0 {
                return Err(InputError::DecimalUnderflow.into());
            }
            let signed = coeff as i128;
            return Ok(Decimal::from_i128_with_scale(
                if negative { -signed } else { signed },
                target,
            ));
        }
    }
    Err(InputError::ConversionOverflow.into())
}

/// Scale `a` by `(1 + pct / 100)` using `pct`'s shortest round-trip decimal text
/// in `BigInt`, rounding once half-even at the greatest fitting scale in `0..=28`.
pub(crate) fn repr_scale_pct(a: Decimal, pct: f64) -> Result<Decimal, Error> {
    repr_scale_relative(a, pct, -2)
}

/// Scale `a` by `(1 + delta)` using `delta`'s shortest round-trip decimal text
/// in `BigInt`, rounding once half-even at the greatest fitting scale in `0..=28`.
pub(crate) fn repr_scale_decimal(a: Decimal, delta: f64) -> Result<Decimal, Error> {
    repr_scale_relative(a, delta, 0)
}

fn repr_scale_relative(a: Decimal, value: f64, power_offset: i64) -> Result<Decimal, Error> {
    use num_bigint::Sign;

    let (val_neg, val_coeff, val_power) = shortest_parts(value)?;
    if a.is_zero() {
        return Ok(Decimal::ZERO);
    }
    if val_coeff == 0 {
        return Ok(a);
    }
    let delta_power = val_power + power_offset;
    if delta_power >= 0 {
        if delta_power > 60 {
            return Err(InputError::ConversionOverflow.into());
        }
        let delta_int = BigInt::from(val_coeff) * pow10(delta_power as u32);
        let factor_signed = if val_neg {
            BigInt::from(1_u8) - delta_int
        } else {
            BigInt::from(1_u8) + delta_int
        };
        let (factor_sign, factor_mag) = factor_signed.into_parts();
        if factor_sign == Sign::NoSign {
            return Ok(Decimal::ZERO);
        }
        let negative = a.is_sign_negative() ^ (factor_sign == Sign::Minus);
        let exact = BigInt::from(a.mantissa().unsigned_abs()) * BigInt::from(factor_mag);
        return round_exact_product(exact, negative, a.scale());
    }

    let shift = (-delta_power) as u64;
    if shift > 75 {
        // |a| < 10^29 and |val_coeff| < 10^17 => |a * delta| < 10^-30 < 0.5e-28,
        // so half-even rounding to any Decimal scale in 0..=28 leaves `a` unchanged.
        return Ok(a);
    }
    let shift = shift as u32;
    let unit = pow10(shift);
    let delta_num = BigInt::from(val_coeff);
    let factor_signed = if val_neg {
        unit - delta_num
    } else {
        unit + delta_num
    };
    let (factor_sign, factor_mag) = factor_signed.into_parts();
    if factor_sign == Sign::NoSign {
        return Ok(Decimal::ZERO);
    }
    let negative = a.is_sign_negative() ^ (factor_sign == Sign::Minus);
    let exact = BigInt::from(a.mantissa().unsigned_abs()) * BigInt::from(factor_mag);
    round_exact_product(exact, negative, a.scale() + shift)
}

/// `f64` adapter for [`repr_div`]; `0.0` and `-0.0` are division by zero.
pub(crate) fn repr_div_f64(a: Decimal, rhs: f64) -> Result<Decimal, Error> {
    repr_div(a, f64_to_decimal(rhs)?)
}

/// Validate a financial rounding scale: decimal places in `0..=28`
/// (record 012 #8). There is no invalid-precision identity.
///
/// # Arguments
///
/// * `scale` - Requested decimal places in major currency units.
pub(crate) fn validate_rounding_scale(scale: u32) -> Result<(), Error> {
    if scale > Decimal::MAX_SCALE {
        return Err(Error::Validation(format!(
            "rounding scale must be in 0..=28, got {scale}"
        )));
    }
    Ok(())
}

/// Round a Decimal to `dp` decimal places using the supplied [`RoundingMode`].
///
/// Callers validate `dp` (see [`validate_rounding_scale`]); a value already
/// at or below `dp` places is returned unchanged.
#[inline]
pub(crate) fn round_decimal(x: Decimal, dp: u32, mode: RoundingMode) -> Decimal {
    use rust_decimal::RoundingStrategy;

    let strategy = match mode {
        RoundingMode::Bankers => RoundingStrategy::MidpointNearestEven,
        RoundingMode::MidpointAwayFromZero => RoundingStrategy::MidpointAwayFromZero,
        RoundingMode::TowardZero => RoundingStrategy::ToZero,
        RoundingMode::Floor => RoundingStrategy::ToNegativeInfinity,
        RoundingMode::Ceil => RoundingStrategy::ToPositiveInfinity,
    };

    x.round_dp_with_strategy(dp, strategy)
}

#[cfg(test)]
#[path = "tests/rounding.rs"]
mod tests;
