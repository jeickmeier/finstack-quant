//! Decimal conversion utilities.
//!
//! Decimal-text parsing and the `f64 -> Decimal` conversion. Both propagate
//! errors on non-finite or unrepresentable values rather than silently
//! collapsing to zero. All production code that converts raw `f64` user input
//! or decimal text to `Decimal` should use these helpers; trusted literals in
//! tests and examples can use
//! `Decimal::from_f64_retain(...)` or the `dec!` macro.

use crate::{Error, InputError, NonFiniteKind, Result};
use rust_decimal::Decimal;

/// Largest Decimal coefficient magnitude, `2^96 - 1`.
const MAX_COEFFICIENT: u128 = (1_u128 << 96) - 1;

/// Parsed ASCII components of a decimal literal before magnitude/range validation.
pub(crate) struct ScannedDecimal<'a> {
    pub(crate) negative: bool,
    pub(crate) int_digits: &'a str,
    pub(crate) frac_digits: &'a str,
    pub(crate) exponent: i64,
}

/// Scan `[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?` into sign, digits, and exponent.
pub(crate) fn scan_decimal_literal(text: &str) -> Option<ScannedDecimal<'_>> {
    let bytes = text.as_bytes();
    let mut index = 0;
    let negative = match bytes.first() {
        Some(b'+') => {
            index = 1;
            false
        }
        Some(b'-') => {
            index = 1;
            true
        }
        _ => false,
    };
    let int_start = index;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    let int_digits = &text[int_start..index];
    let mut frac_digits = "";
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        let frac_start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        frac_digits = &text[frac_start..index];
    }
    if int_digits.is_empty() && frac_digits.is_empty() {
        return None;
    }
    let mut exponent: i64 = 0;
    if index < bytes.len() && (bytes[index] == b'e' || bytes[index] == b'E') {
        index += 1;
        let exp_start = index;
        if index < bytes.len() && (bytes[index] == b'+' || bytes[index] == b'-') {
            index += 1;
        }
        let digits_start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index == digits_start {
            return None;
        }
        exponent = text[exp_start..index].parse::<i64>().ok()?;
    }
    (index == bytes.len()).then_some(ScannedDecimal {
        negative,
        int_digits,
        frac_digits,
        exponent,
    })
}

/// Parse exact fixed-point or scientific decimal text without rounding.
///
/// After outer whitespace trimming, the text must match
/// `[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?`. Internal
/// whitespace, separators, underscores, other bases and non-finite words are
/// rejected, and the exponent must fit `i64` even for a zero value. The
/// exponent is applied and redundant trailing zeros are removed before the
/// final value is tested against Decimal's domain (coefficient magnitude at
/// most `2^96 - 1`, scale `0..=28`), so an intermediate spelling never needs
/// to fit on its own. A value is accepted only if it is represented exactly;
/// any nonzero digit loss, out-of-range magnitude or scale is an error. The
/// written scale is kept when it fits. A lexical zero is zero (positive).
///
/// # Arguments
///
/// * `amount` - Finite decimal text such as `"1234.56"` or `"1.2345e3"`, in
///   the caller's quantity units. No currency rounding is applied.
///
/// # Errors
///
/// Returns [`Error::Validation`] for malformed input or when the value cannot
/// be represented exactly as [`Decimal`].
///
/// # Examples
///
/// ```
/// use finstack_quant_core::decimal::parse_decimal;
/// assert_eq!(parse_decimal("1.2345e3")?.to_string(), "1234.5");
/// assert_eq!(parse_decimal("100000000000000000000000000000e-1")?.to_string(), "10000000000000000000000000000");
/// assert!(parse_decimal("1e-29").is_err());
/// assert!(parse_decimal("1_000").is_err());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn parse_decimal(amount: &str) -> Result<Decimal> {
    let text = amount.trim();
    let malformed = || {
        Error::Validation(format!(
            "decimal value must be exactly representable as Decimal: invalid decimal {amount:?}, expected [+-]digits[.digits][e[+-]digits]"
        ))
    };
    let unrepresentable = || {
        Error::Validation(format!(
            "decimal {amount:?} is not exactly representable as Decimal (coefficient up to 2^96-1, scale up to 28)"
        ))
    };
    let ScannedDecimal {
        negative,
        int_digits,
        frac_digits,
        exponent,
    } = scan_decimal_literal(text).ok_or_else(malformed)?;

    // value = digits * 10^(exponent - frac_len); strip leading zeros without allocation.
    let int_sig = int_digits.trim_start_matches('0');
    let (sig_head, sig_tail) = if int_sig.is_empty() {
        (frac_digits.trim_start_matches('0'), "")
    } else {
        (int_sig, frac_digits)
    };
    let sig_len = sig_head.len() + sig_tail.len();
    if sig_len == 0 {
        return Ok(Decimal::ZERO);
    }
    let frac_len = i128::try_from(frac_digits.len()).map_err(|_| unrepresentable())?;
    let power = i128::from(exponent) - frac_len;

    // Try the written spelling first so its scale is kept; only when it does
    // not fit, remove trailing zeros (which never loses a nonzero digit).
    let attempt = |head: &str, tail: &str, power: i128| -> Option<Decimal> {
        if head.len() + tail.len() > 29 {
            return None;
        }
        let mut coefficient: u128 = 0;
        for b in head.bytes().chain(tail.bytes()) {
            coefficient = coefficient * 10 + u128::from(b - b'0');
        }
        let scale = if power >= 0 {
            let shift = u32::try_from(power).ok()?;
            coefficient = coefficient.checked_mul(10_u128.checked_pow(shift)?)?;
            0
        } else {
            let scale = u32::try_from(-power).ok()?;
            if scale > Decimal::MAX_SCALE {
                return None;
            }
            scale
        };
        if coefficient > MAX_COEFFICIENT {
            return None;
        }
        let signed = i128::try_from(coefficient).ok()?;
        Decimal::try_from_i128_with_scale(if negative { -signed } else { signed }, scale).ok()
    };
    if let Some(decimal) = attempt(sig_head, sig_tail, power) {
        return Ok(decimal);
    }
    let tail_trimmed = sig_tail.trim_end_matches('0');
    let (trim_head, trim_tail) = if tail_trimmed.is_empty() {
        (sig_head.trim_end_matches('0'), "")
    } else {
        (sig_head, tail_trimmed)
    };
    let removed = i128::try_from(sig_len - (trim_head.len() + trim_tail.len()))
        .map_err(|_| unrepresentable())?;
    attempt(trim_head, trim_tail, power + removed).ok_or_else(unrepresentable)
}

/// Exact binary64 powers of ten `10^0 ..= 10^22` (`5^22 < 2^53`).
const POW10_F64: [f64; 23] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];

/// Upper bound (`2^53`) for integers whose IEEE-754 shortest round-trip text
/// is guaranteed to be the exact integer with scale 0.
const EXACT_INT_F64_BOUND: f64 = 9_007_199_254_740_992.0;

/// Fixed-capacity stack writer implementing `core::fmt::Write`.
pub(crate) struct StackBuf<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> StackBuf<N> {
    #[inline]
    pub(crate) fn new() -> Self {
        Self {
            buf: [0; N],
            len: 0,
        }
    }

    #[inline]
    pub(crate) fn as_str(&self) -> core::result::Result<&str, core::fmt::Error> {
        core::str::from_utf8(self.as_bytes()).map_err(|_| core::fmt::Error)
    }

    fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

impl<const N: usize> core::fmt::Write for StackBuf<N> {
    #[inline]
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let bytes = s.as_bytes();
        let next = self.len.checked_add(bytes.len()).ok_or(core::fmt::Error)?;
        if next > N {
            return Err(core::fmt::Error);
        }
        self.buf[self.len..next].copy_from_slice(bytes);
        self.len = next;
        Ok(())
    }
}

/// Convert an `f64` to [`Decimal`] through its shortest round-trip text.
///
/// The binary64-to-Decimal model boundary (CORE-CONVENTIONS-012 #4): signed
/// zero is normalized, Rust's shortest round-trip decimal text is taken and
/// parsed exactly by [`parse_decimal`]. The result is exactly that text's
/// value, so `0.1 -> 0.1` while `0.1 + 0.2 -> 0.30000000000000004`. No
/// significant digit is trimmed and nothing underflows to zero: a value
/// whose text is outside the Decimal domain (nonzero `1e-29`, `1e100`) is an
/// error. Pricers converting a model value use
/// [`f64_to_decimal_model_value`] instead.
///
/// # Arguments
///
/// * `value` - Finite floating-point amount, rate, price or other quantity.
///
/// # Errors
///
/// Returns [`InputError::NonFiniteValue`] for `NaN`, `+inf`, or `-inf`, and
/// [`InputError::ConversionOverflow`] when the shortest text is not exactly
/// representable as `Decimal` (too large, or nonzero below `1e-28`).
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::decimal::f64_to_decimal;
///
/// assert_eq!(f64_to_decimal(0.1)?.to_string(), "0.1");
/// assert_eq!(f64_to_decimal(0.1 + 0.2)?.to_string(), "0.30000000000000004");
/// assert!(f64_to_decimal(1e-29).is_err());
/// assert!(f64_to_decimal(f64::NAN).is_err());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn f64_to_decimal(value: f64) -> Result<Decimal> {
    // Exact integers with |value| < 2^53 have ULP <= 1, so their unique
    // shortest round-trip decimal text is the integer itself (and -0.0 -> 0).
    if value.abs() < EXACT_INT_F64_BOUND && value.fract() == 0.0 {
        return Ok(Decimal::from(value as i64));
    }
    let (negative, coefficient, power) = shortest_parts(value)?;
    decimal_from_parts(negative, coefficient, power)
}

/// Lift the shortest round-trip decimal spelling into exact rational arithmetic.
///
/// # Arguments
///
/// * `value` - Finite decimal input, such as a fractional change or percentage.
///   A value of 0.1 means exactly one tenth. For a binary64 model output use
///   [`crate::math::stats::exact::rational`] to retain the binary value.
///
/// # Errors
///
/// Rejects nonfinite input.
pub fn decimal_rational(value: f64) -> Result<num_rational::BigRational> {
    use num_bigint::BigInt;
    use num_rational::BigRational;

    let (negative, coefficient, power) = shortest_parts(value)?;
    let significand = BigInt::from(coefficient);
    let signed = if negative { -significand } else { significand };
    let magnitude = BigInt::from(10_u8).pow(power.unsigned_abs() as u32);
    Ok(if power >= 0 {
        BigRational::from_integer(signed * magnitude)
    } else {
        BigRational::new(signed, magnitude)
    })
}

/// Construct the already-scanned shortest spelling without formatting and
/// parsing its coefficient a second time.
pub(crate) fn decimal_from_parts(negative: bool, coefficient: u128, power: i64) -> Result<Decimal> {
    let overflow = || Error::from(InputError::ConversionOverflow);
    let (coefficient, scale) = if power >= 0 {
        let shift = u32::try_from(power).map_err(|_| overflow())?;
        let multiplier = 10_u128.checked_pow(shift).ok_or_else(overflow)?;
        (coefficient.checked_mul(multiplier).ok_or_else(overflow)?, 0)
    } else {
        (coefficient, u32::try_from(-power).map_err(|_| overflow())?)
    };
    let signed = i128::try_from(coefficient).map_err(|_| overflow())?;
    Decimal::try_from_i128_with_scale(if negative { -signed } else { signed }, scale)
        .map_err(|_| overflow())
}

/// Round an exact Decimal once to the nearest binary64 (ties to even).
///
/// The Decimal's exact decimal text is parsed by the standard library's
/// correctly rounded `f64` parser. `rust_decimal`'s own `to_f64`/`as_f64`
/// divides the fraction in binary64 and can be one ulp off.
///
/// # Arguments
///
/// * `value` - Exact signed amount or ratio in caller units. This conversion
///   preserves signed zero and does not apply money or currency rounding.
#[inline]
#[must_use]
pub fn decimal_to_f64_nearest(value: Decimal) -> f64 {
    if value.is_zero() {
        return if value.is_sign_negative() { -0.0 } else { 0.0 };
    }
    let mantissa = value.mantissa();
    let scale = value.scale();
    // Clinger exact fast path: when |mantissa| <= 2^53 and scale <= 22, both
    // `mantissa as f64` and `10^scale` are exact normal binary64 values and the
    // quotient is normal (`>= 1e-22`), so a single IEEE-754 division produces
    // the exact nearest-even rounding bit-identical to `str::parse::<f64>()`.
    if mantissa.unsigned_abs() <= (1_u128 << 53) {
        if scale == 0 {
            return mantissa as f64;
        }
        if let Some(&pow10) = POW10_F64.get(scale as usize) {
            return (mantissa as f64) / pow10;
        }
    }
    decimal_to_f64_nearest_slow(value)
}

#[cold]
fn decimal_to_f64_nearest_slow(value: Decimal) -> f64 {
    use core::fmt::Write;

    let mut buf = StackBuf::<64>::new();
    // Integer formatting avoids Decimal's digit-by-digit display machinery;
    // this scientific spelling denotes exactly the same rational value.
    if write!(buf, "{}e-{}", value.mantissa(), value.scale()).is_ok()
        && let Ok(text) = std::str::from_utf8(buf.as_bytes())
        && let Ok(parsed) = text.parse::<f64>()
    {
        return parsed;
    }
    value.as_f64()
}

/// Convert a pricer's model value to [`Decimal`], rounding explicitly to
/// Decimal's 28-digit scale.
///
/// The named model-value adapter (owner decision on CORE-CONVENTIONS-012
/// B2b): the shortest round-trip text is rounded half-even to 28 decimal
/// places, so a model value below `0.5e-28` (a deep out-of-the-money PV, a
/// negligible expected loss) becomes an exact, documented zero instead of
/// an error. It is only for model outputs entering `Money`; input admission
/// keeps the strict [`f64_to_decimal`].
///
/// # Arguments
///
/// * `value` - Finite model value (a PV, expected loss or cashflow) in the
///   caller's units.
///
/// # Errors
///
/// Returns [`InputError::NonFiniteValue`] for non-finite input and
/// [`InputError::ConversionOverflow`] when the magnitude is too large for
/// `Decimal`.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::decimal::f64_to_decimal_model_value;
/// use rust_decimal::Decimal;
///
/// assert_eq!(f64_to_decimal_model_value(1e-30)?, Decimal::ZERO);
/// assert_eq!(f64_to_decimal_model_value(0.1)?.to_string(), "0.1");
/// assert!(f64_to_decimal_model_value(1e100).is_err());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn f64_to_decimal_model_value(value: f64) -> Result<Decimal> {
    if value.abs() < EXACT_INT_F64_BOUND && value.fract() == 0.0 {
        return Ok(Decimal::from(value as i64));
    }
    let (negative, coefficient, power) = shortest_parts(value)?;
    let overflow = || Error::from(InputError::ConversionOverflow);
    let max_scale = i64::from(Decimal::MAX_SCALE);
    if power >= -max_scale {
        return decimal_from_parts(negative, coefficient, power);
    }
    // Drop `drop` digits, rounding half-even to scale 28. A shortest
    // binary64 coefficient has at most 17 digits, so beyond 38 dropped
    // digits the value is below half a unit and rounds to zero.
    let drop = u32::try_from(-max_scale - power).map_err(|_| overflow())?;
    let rounded = if drop > 38 {
        0
    } else {
        let divisor = 10_u128.pow(drop);
        let (quotient, remainder) = (coefficient / divisor, coefficient % divisor);
        let twice = remainder * 2;
        if twice > divisor || (twice == divisor && quotient % 2 == 1) {
            quotient + 1
        } else {
            quotient
        }
    };
    let signed = i128::try_from(rounded).map_err(|_| overflow())?;
    Decimal::try_from_i128_with_scale(if negative { -signed } else { signed }, Decimal::MAX_SCALE)
        .map_err(|_| overflow())
}

/// Sign, coefficient and power of ten of the shortest round-trip text of a
/// finite `f64` (`value = ±coefficient * 10^power`); signed zero is zero.
pub(crate) fn shortest_parts(value: f64) -> Result<(bool, u128, i64)> {
    use core::fmt::Write;

    if !value.is_finite() {
        return Err(InputError::NonFiniteValue {
            kind: NonFiniteKind::classify(value),
        }
        .into());
    }
    if value == 0.0 {
        return Ok((false, 0, 0));
    }
    let overflow = || Error::from(InputError::ConversionOverflow);
    // `{:e}` is Rust's shortest round-trip text in scientific form: d[.ddd]eN.
    let mut buf = StackBuf::<32>::new();
    write!(buf, "{:e}", value.abs()).map_err(|_| overflow())?;
    let bytes = buf.as_bytes();

    let mut i = 0usize;
    let mut coefficient: u128 = 0;
    let mut frac_len: i64 = 0;
    let mut in_frac = false;
    while i < bytes.len() {
        let b = bytes[i];
        i += 1;
        if b == b'e' {
            break;
        }
        if b == b'.' {
            in_frac = true;
            continue;
        }
        coefficient = coefficient * 10 + u128::from(b - b'0');
        if in_frac {
            frac_len += 1;
        }
    }
    if i >= bytes.len() {
        return Err(overflow());
    }
    let exp_neg = if bytes[i] == b'-' {
        i += 1;
        true
    } else {
        if bytes[i] == b'+' {
            i += 1;
        }
        false
    };
    let mut exp_mag: i64 = 0;
    while i < bytes.len() {
        exp_mag = exp_mag * 10 + i64::from(bytes[i] - b'0');
        i += 1;
    }
    let exponent = if exp_neg { -exp_mag } else { exp_mag };
    Ok((value < 0.0, coefficient, exponent - frac_len))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f64_to_decimal_accepts_typical_financial_values() {
        let decimal = f64_to_decimal(0.0525).expect("finite rate should convert");
        assert!(decimal > Decimal::ZERO);
    }

    #[test]
    fn f64_to_decimal_rejects_nan() {
        let err = f64_to_decimal(f64::NAN);
        assert!(matches!(
            err,
            Err(Error::Input(InputError::NonFiniteValue {
                kind: NonFiniteKind::NaN
            }))
        ));
    }

    #[test]
    fn f64_to_decimal_rejects_positive_and_negative_infinity() {
        assert!(matches!(
            f64_to_decimal(f64::INFINITY),
            Err(Error::Input(InputError::NonFiniteValue {
                kind: NonFiniteKind::PosInfinity
            }))
        ));
        assert!(matches!(
            f64_to_decimal(f64::NEG_INFINITY),
            Err(Error::Input(InputError::NonFiniteValue {
                kind: NonFiniteKind::NegInfinity
            }))
        ));
    }

    #[test]
    fn f64_to_decimal_uses_shortest_round_trip_text() {
        for (value, text) in [
            (0.1, "0.1"),
            (0.1 + 0.2, "0.30000000000000004"),
            (-2.5, "-2.5"),
            (1e-28, "0.0000000000000000000000000001"),
            (123_456.789, "123456.789"),
        ] {
            assert_eq!(f64_to_decimal(value).expect("finite").to_string(), text);
        }
        assert!(f64_to_decimal(-0.0).expect("zero").is_sign_positive());
        assert!(matches!(
            f64_to_decimal(1e-29),
            Err(Error::Input(InputError::ConversionOverflow))
        ));
    }

    #[test]
    fn model_value_adapter_rounds_to_decimal_scale() {
        assert_eq!(
            f64_to_decimal_model_value(1e-29).expect("tiny"),
            Decimal::ZERO
        );
        assert_eq!(
            f64_to_decimal_model_value(-1e-300).expect("tiny"),
            Decimal::ZERO
        );
        assert_eq!(
            f64_to_decimal_model_value(6e-29).expect("rounds up"),
            Decimal::new(1, 28)
        );
        assert_eq!(
            f64_to_decimal_model_value(5e-29).expect("half even"),
            Decimal::ZERO
        );
        assert_eq!(
            f64_to_decimal_model_value(1.5e-28).expect("half even"),
            Decimal::new(2, 28)
        );
        assert_eq!(
            f64_to_decimal_model_value(0.1).expect("ordinary"),
            f64_to_decimal(0.1).expect("ordinary")
        );
        assert!(f64_to_decimal_model_value(f64::NAN).is_err());
        assert!(f64_to_decimal_model_value(1e100).is_err());
    }

    #[test]
    fn f64_to_decimal_rejects_unrepresentable_magnitude() {
        assert!(matches!(
            f64_to_decimal(1e100),
            Err(Error::Input(InputError::ConversionOverflow))
        ));
    }

    #[test]
    fn exact_decimal_input_preserves_precision_before_float_validation() {
        assert!(parse_decimal("0.50000000000000000000000000001").is_err());
        assert_eq!(
            parse_decimal(" 2000e-31 ").expect("exact exponent"),
            Decimal::new(2, 28)
        );
    }

    #[test]
    fn exact_grammar_accepts_only_the_selected_syntax() {
        for (text, expected) in [
            ("1.50", Decimal::new(150, 2)),
            ("+1", Decimal::ONE),
            (".5", Decimal::new(5, 1)),
            ("5.", Decimal::new(5, 0)),
            ("-0.000", Decimal::ZERO),
            ("0e-99999", Decimal::ZERO),
            ("1E2", Decimal::new(100, 0)),
        ] {
            let parsed = parse_decimal(text).unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(parsed, expected, "{text}");
        }
        assert!(parse_decimal("-0").expect("zero").is_sign_positive());
        for bad in [
            "",
            "1_000",
            "1,000",
            "1 0",
            "0x10",
            "NaN",
            "inf",
            "1e",
            "1e+",
            ".",
            "+",
            "1e1.5",
            "0e99999999999999999999",
            "--1",
            "1.2.3",
        ] {
            assert!(parse_decimal(bad).is_err(), "{bad:?} must be rejected");
        }
    }

    #[test]
    fn final_value_domain_is_tested_after_the_exponent() {
        // Mantissa longer than 29 digits that normalizes into range.
        assert_eq!(
            parse_decimal("100000000000000000000000000000e-2").expect("normalizes"),
            Decimal::from_i128_with_scale(1_000_000_000_000_000_000_000_000_000, 0)
        );
        // 2^96 - 1 is the largest coefficient; one more is out of range.
        assert!(parse_decimal("79228162514264337593543950335").is_ok());
        assert!(parse_decimal("79228162514264337593543950336").is_err());
        assert!(parse_decimal("1e29").is_err());
        assert!(parse_decimal("1e-28").is_ok());
        assert!(parse_decimal("1e-29").is_err());
        assert!(parse_decimal("0.10000000000000000000000000001").is_err());
        assert!(parse_decimal("2.5e-28").is_err());
    }

    #[test]
    fn decimal_to_f64_nearest_matches_single_rounding_parser() {
        for text in [
            "0",
            "-0.5",
            "0.1",
            "1e-28",
            "1.0000000000000001",
            "9007199254740993",
            "9007199254740995",
            "12345678901234567890123456789",
            "0.1234567890123456789012345678",
            "79228162514264337593543950335",
        ] {
            let dec = parse_decimal(text).expect("valid decimal");
            let expected: f64 = dec.to_string().parse().expect("valid f64 text");
            assert_eq!(
                decimal_to_f64_nearest(dec).to_bits(),
                expected.to_bits(),
                "{text}"
            );
        }
    }

    #[test]
    fn allocation_free_conversions_match_text_reference() {
        let mut bits = 0x1234_5678_9abc_def0_u64;
        for _ in 0..20_000 {
            bits = bits.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let value = f64::from_bits(bits);
            if !value.is_finite() {
                continue;
            }
            let expected = parse_decimal(&format!("{value:e}"));
            let actual = f64_to_decimal(value);
            match (actual, expected) {
                (Ok(actual), Ok(expected)) => {
                    assert_eq!(actual.serialize(), expected.serialize(), "{value:e}");
                    assert_eq!(
                        f64_to_decimal_model_value(value).expect("model value"),
                        expected,
                        "{value:e}"
                    );
                }
                (Err(_), Err(_)) => {}
                (actual, expected) => {
                    panic!("{value:e}: {actual:?} differs from text reference {expected:?}")
                }
            }
            let decimal = Decimal::from_parts(
                bits as u32,
                (bits >> 32) as u32,
                bits.rotate_left(17) as u32,
                bits & 1 != 0,
                (bits % 29) as u32,
            );
            let expected: f64 = decimal.to_string().parse().expect("finite decimal");
            assert_eq!(
                decimal_to_f64_nearest(decimal).to_bits(),
                expected.to_bits(),
                "{decimal}"
            );
        }
        for scale in 0..=28 {
            let mut negative_zero = Decimal::from_parts(0, 0, 0, false, scale);
            negative_zero.set_sign_negative(true);
            assert_eq!(
                decimal_to_f64_nearest(negative_zero).to_bits(),
                (-0.0_f64).to_bits()
            );
        }
    }
}

#[test]
fn decimal_buffer_rejects_overflow_without_partial_writes() {
    use core::fmt::Write;
    let mut buf = StackBuf::<3>::new();
    buf.write_str("12").unwrap();
    assert!(buf.write_str("34").is_err());
    buf.write_str("3").unwrap();
    assert_eq!(buf.as_str().unwrap(), "123");
}
