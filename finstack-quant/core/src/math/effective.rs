//! Round the complete effective-rate conversion to nearest, ties to even.
//! All decisions compare exact growth factors or disjoint log enclosures.
//! The elementary functions supply only a starting word.

use crate::math::elementary::{expm1, log1p};
use crate::math::stats::exact::rational;
use crate::validation::validate_f64_positive;
use crate::{Error, Result};
use num_bigint::{BigInt, BigUint};
use num_rational::BigRational;
use num_traits::{One, ToPrimitive, Zero};
use std::cmp::Ordering;

/// Check an annual-effective decimal cash rate before selecting a sample.
///
/// # Arguments
///
/// * `rate` - Annual-effective decimal cash, finite and strictly above −1.
///
/// # Errors
///
/// Returns a validation error for a non-finite rate or nonpositive growth.
pub fn validate_cash(rate: f64) -> Result<()> {
    if !rate.is_finite() || rate <= -1.0 {
        return Err(Error::Validation(
            "annual-effective cash must be finite and greater than -1".into(),
        ));
    }
    Ok(())
}

/// Convert annual-effective decimal cash to one observation period.
///
/// The real value `(1 + rate)^(1 / periods_per_year) - 1` is rounded once
/// to binary64, with nearest-even rounding and signed zero preserved.
///
/// # Arguments
///
/// * `rate` - Annual-effective decimal cash, finite and strictly above −1.
/// * `periods_per_year` - Positive finite observations per year, possibly fractional.
///
/// # Errors
///
/// Rejects invalid inputs, overflow, loss of positive growth or nonzero
/// cash, and an unresolved rounding boundary at the precision ceiling.
pub fn periodic_rate(rate: f64, periods_per_year: f64) -> Result<f64> {
    validate_cash(rate)?;
    convert(rate, periods_per_year, Direction::Periodic)
}

/// Compound a per-period decimal return to an annual-effective return.
///
/// Rounds the complete expression `(1 + rate)^periods_per_year - 1` once
/// to nearest-even binary64. A terminal loss remains exactly −1.
///
/// # Arguments
///
/// * `rate` - Finite observation-period decimal return of at least −1.
/// * `periods_per_year` - Positive finite compounding factor, possibly fractional.
///
/// # Errors
///
/// Rejects invalid inputs, overflow, loss of positive growth or nonzero
/// return, and an unresolved rounding boundary at the precision ceiling.
pub fn compound_rate(rate: f64, periods_per_year: f64) -> Result<f64> {
    if !rate.is_finite() || rate < -1.0 {
        return Err(Error::Validation(
            "period return must be finite and at least -1".into(),
        ));
    }
    convert(rate, periods_per_year, Direction::Compound)
}

#[derive(Clone, Copy)]
enum Direction {
    Periodic,
    Compound,
}

fn convert(rate: f64, factor: f64, direction: Direction) -> Result<f64> {
    validate_f64_positive(factor, "observation frequency")?;
    if rate == 0.0 || rate <= -1.0 || factor.to_bits() == 1_f64.to_bits() {
        return Ok(rate);
    }
    let negative = rate.is_sign_negative();
    let input = Growth::from_rate(rate)?;
    let frequency = rational(factor)?;
    let log = log1p(rate);
    let seed = expm1(match direction {
        Direction::Periodic => log / factor,
        Direction::Compound => log * factor,
    });
    let ceiling = if negative {
        1_f64.to_bits()
    } else {
        f64::INFINITY.to_bits()
    };
    let result = rounded_word(seed.abs().to_bits().min(ceiling), ceiling, |word| {
        let boundary = Growth::midpoint(word, negative)?;
        // Compare the target with the signed boundary by monotonicity.
        let order = match direction {
            Direction::Periodic => compare_power(&boundary, &frequency, &input)?.reverse(),
            Direction::Compound => compare_power(&input, &frequency, &boundary)?,
        };
        Ok(if negative { order.reverse() } else { order })
    })?;
    let label = match direction {
        Direction::Periodic => "period cash",
        Direction::Compound => "annualized return",
    };
    if result == f64::INFINITY.to_bits() {
        return Err(Error::Internal(format!(
            "{label} calculation is not representable"
        )));
    }
    if result == 0 || (negative && result == ceiling) {
        return Err(Error::Internal(format!(
            "{label} lost its positive-growth or nonzero identity"
        )));
    }
    Ok(f64::from_bits(result).copysign(rate))
}

// Positive magnitudes have the same ordering as their unsigned words.
// Crossing the midpoint above an odd word selects its even successor on
// equality. Three seed probes followed by at most 63 strictly halving cuts
// suffice, even if the seed was zero, infinite, or many binades away.
fn rounded_word(seed: u64, ceiling: u64, compare: impl Fn(u64) -> Result<Ordering>) -> Result<u64> {
    let above = |word: u64| -> Result<bool> {
        Ok(match compare(word)? {
            Ordering::Greater => true,
            Ordering::Equal => word & 1 == 1,
            Ordering::Less => false,
        })
    };
    let (mut lo, mut hi) = if seed > 0 && !above(seed - 1)? {
        if seed == 1 || above(seed - 2)? {
            return Ok(seed - 1);
        }
        (0, seed - 2)
    } else if seed < ceiling && above(seed)? {
        if seed + 1 == ceiling || !above(seed + 1)? {
            return Ok(seed + 1);
        }
        (seed + 2, ceiling)
    } else {
        return Ok(seed);
    };
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if above(mid)? {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    Ok(lo)
}

// Positive exact factor odd × 2^shift. A midpoint has denominator at
// most 2^1075. Above one, the largest virtual successor is 2^1024.
// Consequently odd has at most 1076 bits and |shift| <= 1075.
struct Growth {
    odd: BigUint,
    shift: i32,
}

impl Growth {
    fn from_rate(rate: f64) -> Result<Self> {
        Ok(Self::new(BigRational::one() + rational(rate)?))
    }

    fn new(value: BigRational) -> Self {
        let numerator = value.numer().magnitude();
        let zeros = numerator.trailing_zeros().unwrap_or_default();
        Self {
            odd: numerator >> zeros,
            shift: zeros as i32 - (value.denom().bits() as i32 - 1),
        }
    }

    fn midpoint(word: u64, negative: bool) -> Result<Self> {
        let low = rational(f64::from_bits(word))?;
        let high = if word == f64::MAX.to_bits() {
            BigRational::from_integer(BigInt::one() << 1024_usize)
        } else {
            rational(f64::from_bits(word + 1))?
        };
        let mid = (low + high) / BigInt::from(2);
        Ok(Self::new(if negative {
            BigRational::one() - mid
        } else {
            BigRational::one() + mid
        }))
    }

    // Natural log in integer units of 2^-precision. The mantissa is in
    // [1, 2), so the atanh argument is between zero and one third.
    fn log_bounds(&self, precision: usize, ln_two: &(BigInt, BigInt)) -> (BigInt, BigInt) {
        let top = self.odd.bits() - 1;
        let unit = BigUint::one() << top;
        let (low, high) = twice_atanh(&self.odd - &unit, &self.odd + unit, precision);
        let k = self.shift + top as i32;
        let (a, b) = if k < 0 {
            (&ln_two.1, &ln_two.0)
        } else {
            (&ln_two.0, &ln_two.1)
        };
        (low + a * k, high + b * k)
    }
}

const MAX_DEGREE: u32 = 252;
const MAX_PRECISION: usize = 8192;

fn precision_error() -> Error {
    Error::Internal("effective rate rounding exceeds precision budget".into())
}

fn check_power_budget(bits: u64, alignment: u32) -> Result<()> {
    if bits > 1076 * u64::from(MAX_DEGREE) || alignment > 1075 * (MAX_DEGREE + 1) {
        return Err(precision_error());
    }
    Ok(())
}

fn check_precision(precision: usize) -> Result<()> {
    if precision > MAX_PRECISION {
        return Err(precision_error());
    }
    Ok(())
}

// Compare base^factor with other. For integral degrees through 252
// use the exact integer comparison. The largest power needs at most
// 1076 × 252 bits, the alignment at most 1075 × 253 further bits.
// This bound fits usize and i32 on both wasm32 and native.
fn compare_power(base: &Growth, factor: &BigRational, other: &Growth) -> Result<Ordering> {
    if factor.is_integer()
        && let Some(n) = factor.numer().to_u32()
        && n <= MAX_DEGREE
    {
        let shift = base.shift * n as i32 - other.shift;
        check_power_budget(base.odd.bits() * u64::from(n), shift.unsigned_abs())?;
        let left = base.odd.pow(n) << shift.max(0) as usize;
        let right = &other.odd << (-shift).max(0) as usize;
        return Ok(left.cmp(&right));
    }
    compare_logs(base, factor, other)
}

// At z = n/d <= 1/3 use 2 × sum z^(2i+1)/(2i+1). Floor the
// initial power and every recurrence at 2^-precision. Contraction by
// z² <= 1/9 bounds the power deficit by 9/8 units. Including division
// and doubling, each term loses <5 units. After j = ceil(precision/3)
// terms the remaining tail is <= (3/4) × 9^-j < one unit.
fn twice_atanh(n: BigUint, d: BigUint, precision: usize) -> (BigInt, BigInt) {
    if n.is_zero() {
        return (BigInt::zero(), BigInt::zero());
    }
    let mut power = (&n << precision) / &d;
    let square_n = &n * &n;
    let square_d = &d * &d;
    let terms = precision.div_ceil(3);
    let mut sum = BigUint::zero();
    for i in 0..terms {
        sum += &power / (2 * i + 1);
        power = power * &square_n / &square_d;
    }
    let low = BigInt::from(sum) << 1_usize;
    let high = &low + (5 * terms + 1);
    (low, high)
}

// For coprime p and q, A^p = B^q iff A=C^q and B=C^p.
// For A>1, a degree >= bit_length(A) precludes a nontrivial root.
// Thus even the largest frequency never becomes an allocation size.
fn exact_root(value: &BigUint, degree: &BigInt) -> Option<BigUint> {
    if value.is_one() {
        return Some(BigUint::one());
    }
    if degree >= &BigInt::from(value.bits()) {
        return None;
    }
    if degree.is_one() {
        return Some(value.clone());
    }
    // num-bigint 0.4.8 nth_root can seed Newton with target ln, exp
    // or cbrt. Test this sparse equality using integer arithmetic only.
    // At most 538 trials with powers of at most 1076 + 1075 bits.
    let n = degree.to_u32()?;
    let width = value.bits().div_ceil(u64::from(n));
    let mut root = BigUint::zero();
    for bit in (0..width).rev() {
        root.set_bit(bit, true);
        match root.pow(n).cmp(value) {
            Ordering::Equal => return Some(root),
            Ordering::Greater => root.set_bit(bit, false),
            Ordering::Less => {}
        }
    }
    None
}

fn equal_powers(base: &Growth, p: &BigInt, other: &Growth, q: &BigInt) -> bool {
    if p * base.shift != q * other.shift {
        return false;
    }
    let Some(root) = exact_root(&base.odd, q) else {
        return false;
    };
    exact_root(&other.odd, p).is_some_and(|rhs| root == rhs)
}

// At each cut at most 7 refinements and three series per refinement,
// each with at most ceil(8192/3) terms. No product exceeds 8192 + 2×1077
// bits in the recurrence. Multiplying log bounds by p or q adds at most
// 1075 bits. Every fixed-point width is independent of frequency size.
// For unequal powers the interval widths shrink as O(P × 2^-P).
fn compare_logs(base: &Growth, factor: &BigRational, other: &Growth) -> Result<Ordering> {
    let (p, q) = (factor.numer(), factor.denom());
    let needs_ln_two = base.shift + (base.odd.bits() as i32 - 1) != 0
        || other.shift + (other.odd.bits() as i32 - 1) != 0;
    let mut precision = 128;
    loop {
        check_precision(precision)?;
        let ln_two = if needs_ln_two {
            twice_atanh(BigUint::one(), BigUint::from(3_u8), precision)
        } else {
            (BigInt::zero(), BigInt::zero())
        };
        let (a, b) = base.log_bounds(precision, &ln_two);
        let (c, d) = other.log_bounds(precision, &ln_two);
        if a * p > d * q {
            return Ok(Ordering::Greater);
        }
        if b * p < c * q {
            return Ok(Ordering::Less);
        }
        if precision == 128 && equal_powers(base, p, other, q) {
            return Ok(Ordering::Equal);
        }
        precision *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn growth_cut_factors_are_exact_across_binades_and_sentinels() -> Result<()> {
        // Independently reduced (1 + adjacent-rate midpoint) dyadics.
        // The last numerator is 2^1024 - 2^970 + 1.
        for (lower, negative, odd, shift) in [
            (0x3fef_ffff_ffff_ffff, true, "1", -54),
            (0x3fef_ffff_ffff_ffff, false, "36028797018963967", -54),
            (0x3ff0_0000_0000_0000, false, "18014398509481985", -53),
            (
                0x7fef_ffff_ffff_ffff,
                false,
                "179769313486231580793728971405303415079934132710037826936173778980444968292764750946649017977587207096330286416692887910946555547851940402630657488671505820681908902000708383676273854845817711531764475730270069855571366959622842914819860834936475292719074168444365510704342711559699508093042880177904174497793",
                0,
            ),
        ] {
            let growth = Growth::midpoint(lower, negative)?;
            assert_eq!(growth.shift, shift);
            assert_eq!(growth.odd.to_string(), odd);
        }
        Ok(())
    }

    #[test]
    fn subnormal_cut_sides_are_certified_by_general_enclosures() -> Result<()> {
        // S1–S7. The linear term equals the annual input exactly at
        // each signed cut. Strict convexity places the power above it.
        for (annual, factor, lower, negative) in [
            (0x8000_0000_0000_0001, 2., 0, true),
            (0x0000_0000_0000_0001, 2., 0, false),
            (0x0000_0000_0000_0003, 2., 1, false),
            (0x8000_0000_0000_0005, 2., 2, true),
            (0x8000_0000_0000_007e, 252., 0, true),
            (0x0000_0000_0000_017a, 252., 1, false),
            (0x8000_0000_0000_0276, 252., 2, true),
        ] {
            let midpoint = Growth::midpoint(lower, negative)?;
            let input = Growth::from_rate(f64::from_bits(annual))?;
            assert_eq!(
                compare_logs(&midpoint, &rational(factor)?, &input)?,
                Ordering::Greater,
                "{annual:016x}"
            );
        }
        Ok(())
    }

    #[test]
    fn power_equality_requires_matching_exponents_and_exact_roots() -> Result<()> {
        // (9/4)^(3/2) = 27/8 and (1/4)^(1/2) = 1/2.
        for (rate, factor, target, expected) in [
            (1.25, 1.5, 2.375, true),
            (-0.75, 0.5, -0.5, true),
            (0.25, 0.5, 0.5, false),
            (-0.75, 0.5, -0.75, false),
            (2.0, f64::MAX, 4.0, false),
            (2.0, f64::from_bits(1), 4.0, false),
            (0.0, f64::MAX, 0.0, true),
        ] {
            let base = Growth::from_rate(rate)?;
            let rhs = Growth::from_rate(target)?;
            let exponent = rational(factor)?;
            assert_eq!(
                equal_powers(&base, exponent.numer(), &rhs, exponent.denom()),
                expected
            );
        }
        Ok(())
    }

    #[test]
    fn invalid_cash_precedes_invalid_frequency_even_for_identity_inputs() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
            assert!(matches!(periodic_rate(value, f64::NAN),
                Err(Error::Validation(message)) if message == "annual-effective cash must be finite and greater than -1"));
        }
        for value in [-0.0, 0.0] {
            assert!(matches!(periodic_rate(value, 0.0),
                Err(Error::Validation(message)) if message.contains("observation frequency")));
        }
    }

    #[test]
    fn conversion_resource_limits_are_inclusive() -> Result<()> {
        check_power_budget(271_152, 271_975)?;
        check_precision(8192)?;
        for failure in [
            check_power_budget(271_153, 0),
            check_power_budget(1, 271_976),
            check_precision(8193),
        ] {
            assert!(matches!(failure,
                Err(Error::Internal(message)) if message == "effective rate rounding exceeds precision budget"));
        }
        Ok(())
    }
}
