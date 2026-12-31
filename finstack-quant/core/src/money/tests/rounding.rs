use super::*;
use crate::currency::Currency;
use crate::money::Money;
use std::str::FromStr;

#[test]
fn decimal_conversion_converts_normal_values() {
    // Normal monetary amounts should convert without issues
    let cases = [
        ("0.0", 0.0),
        ("100.0", 100.0),
        ("-50.25", -50.25),
        ("1000000.00", 1_000_000.0),
        ("0.0001", 0.0001),
    ];
    for (decimal_str, expected) in cases {
        let decimal = Decimal::from_str(decimal_str).expect("Valid decimal string");
        let result = decimal.as_f64();
        assert!(
            (result - expected).abs() < 1e-10,
            "Expected {} but got {}",
            expected,
            result
        );
    }
}

#[test]
fn decimal_conversion_handles_large_values_within_f64_range() {
    // Decimal max is ~7.9e28, which is within f64 range
    // Test with a large value that should still convert
    let large = Decimal::from_str("1000000000000000.0").expect("Valid decimal"); // 1 quadrillion
    let result = large.as_f64();
    assert!(result > 0.0, "Large value should not silently become 0");
    assert!((result - 1e15).abs() < 1e5);
}

#[test]
fn decimal_conversion_preserves_sign() {
    let negative = Decimal::from_str("-999999999.99").expect("Valid decimal");
    let result = negative.as_f64();
    assert!(result < 0.0, "Negative value must remain negative");
    assert!((result - (-999_999_999.99)).abs() < 1e-2);
}

// repr_add and repr_sub tests

#[test]
fn repr_add_basic() {
    let a = Decimal::from_str("100.50").expect("valid decimal");
    let b = Decimal::from_str("50.25").expect("valid decimal");
    let result = repr_add(a, b, 2).expect("addition should succeed");
    assert_eq!(result, Decimal::from_str("150.75").expect("valid decimal"));
}

#[test]
fn repr_add_negative() {
    let a = Decimal::from_str("100.00").expect("valid decimal");
    let b = Decimal::from_str("-25.00").expect("valid decimal");
    let result = repr_add(a, b, 2).expect("addition should succeed");
    assert_eq!(result, Decimal::from_str("75.00").expect("valid decimal"));
}

#[test]
fn repr_sub_basic() {
    let a = Decimal::from_str("100.00").expect("valid decimal");
    let b = Decimal::from_str("30.00").expect("valid decimal");
    let result = repr_sub(a, b, 2).expect("subtraction should succeed");
    assert_eq!(result, Decimal::from_str("70.00").expect("valid decimal"));
}

#[test]
fn repr_sub_negative_result() {
    let a = Decimal::from_str("25.00").expect("valid decimal");
    let b = Decimal::from_str("100.00").expect("valid decimal");
    let result = repr_sub(a, b, 2).expect("subtraction should succeed");
    assert_eq!(result, Decimal::from_str("-75.00").expect("valid decimal"));
}

// round_f64 tests

#[test]
fn round_f64_bankers_positive() {
    let result = round_f64(1.5, 0, RoundingMode::Bankers);
    assert_eq!(result, Decimal::from_str("2").expect("valid decimal"));
}

#[test]
fn round_f64_bankers_tie_to_even() {
    // 2.5 rounds to 2 (even), 3.5 rounds to 4 (even)
    let result1 = round_f64(2.5, 0, RoundingMode::Bankers);
    assert_eq!(result1, Decimal::from_str("2").expect("valid decimal"));

    let result2 = round_f64(3.5, 0, RoundingMode::Bankers);
    assert_eq!(result2, Decimal::from_str("4").expect("valid decimal"));
}

#[test]
fn round_f64_away_from_zero() {
    let result1 = round_f64(1.5, 0, RoundingMode::MidpointAwayFromZero);
    assert_eq!(result1, Decimal::from_str("2").expect("valid decimal"));

    let result2 = round_f64(-1.5, 0, RoundingMode::MidpointAwayFromZero);
    assert_eq!(result2, Decimal::from_str("-2").expect("valid decimal"));
}

#[test]
fn round_f64_toward_zero() {
    let result1 = round_f64(1.9, 0, RoundingMode::TowardZero);
    assert_eq!(result1, Decimal::from_str("1").expect("valid decimal"));

    let result2 = round_f64(-1.9, 0, RoundingMode::TowardZero);
    assert_eq!(result2, Decimal::from_str("-1").expect("valid decimal"));
}

#[test]
fn round_f64_floor() {
    let result1 = round_f64(1.9, 0, RoundingMode::Floor);
    assert_eq!(result1, Decimal::from_str("1").expect("valid decimal"));

    let result2 = round_f64(-1.1, 0, RoundingMode::Floor);
    assert_eq!(result2, Decimal::from_str("-2").expect("valid decimal"));
}

#[test]
fn round_f64_ceil() {
    let result1 = round_f64(1.1, 0, RoundingMode::Ceil);
    assert_eq!(result1, Decimal::from_str("2").expect("valid decimal"));

    let result2 = round_f64(-1.9, 0, RoundingMode::Ceil);
    assert_eq!(result2, Decimal::from_str("-1").expect("valid decimal"));
}

#[test]
fn round_f64_with_decimal_places() {
    let result = round_f64(1.234567, 2, RoundingMode::Bankers);
    let expected = Decimal::from_str("1.23").expect("valid decimal");
    assert_eq!(result, expected);
}

/// Test helper: admit `x` exactly (record 012 #4), then round.
fn round_f64(x: f64, dp: u32, mode: RoundingMode) -> Decimal {
    round_decimal(f64_to_decimal(x).expect("finite fixture"), dp, mode)
}

// round_decimal tests

#[test]
fn round_decimal_bankers() {
    let val = Decimal::from_str("2.5").expect("valid decimal");
    let result = round_decimal(val, 0, RoundingMode::Bankers);
    assert_eq!(result, Decimal::from_str("2").expect("valid decimal"));
}

#[test]
fn round_decimal_away_from_zero() {
    let val = Decimal::from_str("1.5").expect("valid decimal");
    let result = round_decimal(val, 0, RoundingMode::MidpointAwayFromZero);
    assert_eq!(result, Decimal::from_str("2").expect("valid decimal"));
}

#[test]
fn round_decimal_toward_zero() {
    let val = Decimal::from_str("1.9").expect("valid decimal");
    let result = round_decimal(val, 0, RoundingMode::TowardZero);
    assert_eq!(result, Decimal::from_str("1").expect("valid decimal"));
}

#[test]
fn round_decimal_floor() {
    let val = Decimal::from_str("1.9").expect("valid decimal");
    let result = round_decimal(val, 0, RoundingMode::Floor);
    assert_eq!(result, Decimal::from_str("1").expect("valid decimal"));
}

#[test]
fn round_decimal_ceil() {
    let val = Decimal::from_str("1.1").expect("valid decimal");
    let result = round_decimal(val, 0, RoundingMode::Ceil);
    assert_eq!(result, Decimal::from_str("2").expect("valid decimal"));
}

#[test]
fn rounding_scale_is_bounded_by_decimal() {
    assert!(validate_rounding_scale(0).is_ok());
    assert!(validate_rounding_scale(28).is_ok());
    assert!(validate_rounding_scale(29).is_err());
}

#[test]
fn record_012_mode_table_at_scale_zero() {
    let cases = [
        (RoundingMode::Bankers, "2", "-2"),
        (RoundingMode::MidpointAwayFromZero, "3", "-3"),
        (RoundingMode::TowardZero, "2", "-2"),
        (RoundingMode::Floor, "2", "-3"),
        (RoundingMode::Ceil, "3", "-2"),
    ];
    for (mode, up, down) in cases {
        assert_eq!(round_decimal(Decimal::new(25, 1), 0, mode).to_string(), up);
        assert_eq!(
            round_decimal(Decimal::new(-25, 1), 0, mode).to_string(),
            down
        );
    }
    // Midpoint-away is not directed-away rounding of every fraction.
    let m = RoundingMode::MidpointAwayFromZero;
    assert_eq!(round_decimal(Decimal::new(11, 1), 0, m).to_string(), "1");
    assert_eq!(round_decimal(Decimal::new(-11, 1), 0, m).to_string(), "-1");
}

#[test]
fn round_decimal_with_decimal_places() {
    let val = Decimal::from_str("1.23456").expect("valid decimal");
    let result = round_decimal(val, 2, RoundingMode::Bankers);
    let expected = Decimal::from_str("1.23").expect("valid decimal");
    assert_eq!(result, expected);
}

// Record 012, items 6 and 7. The offline controls use Python Decimal
// with 100 digits, half-even rounding and a 96-bit coefficient. Addition
// and subtraction retain minor-unit precision. Compare exact values or
// the specific failure, including ties and both coefficient boundaries.
#[test]
fn decimal_arithmetic_matches_the_exact_reference() {
    fn result(value: &str) -> Result<Decimal, Error> {
        match value {
            "overflow" => Err(Error::Input(InputError::ConversionOverflow)),
            "underflow" => Err(Error::Input(InputError::DecimalUnderflow)),
            "zero_divisor" => Err(Error::Validation("division by zero".into())),
            _ => Ok(Decimal::from_str(value).expect("decimal reference")),
        }
    }
    let rows = include_str!("decimal_arithmetic.csv").lines().skip(1);
    assert_eq!(rows.clone().count(), 346);
    for row in rows {
        let fields: Vec<_> = row.split(',').collect();
        let [lhs, rhs, add0, sub0, add2, sub2, add28, sub28, mul, div] = fields[..] else {
            panic!("malformed decimal arithmetic case {row}");
        };
        let a = Decimal::from_str(lhs).expect("decimal input");
        let b = Decimal::from_str(rhs).expect("decimal input");
        for (minor, add, sub) in [(0, add0, sub0), (2, add2, sub2), (28, add28, sub28)] {
            assert_eq!(
                repr_add(a, b, minor),
                result(add),
                "add {a}, {b}, scale {minor}"
            );
            assert_eq!(
                repr_sub(a, b, minor),
                result(sub),
                "sub {a}, {b}, scale {minor}"
            );
        }
        assert_eq!(repr_mul(a, b), result(mul), "multiply {a}, {b}");
        assert_eq!(repr_div(a, b), result(div), "divide {a}, {b}");
    }
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 11
    }
    fn decimal(&mut self) -> Decimal {
        let digits = (self.next() % 29).max(1);
        let mut m: i128 = 0;
        for _ in 0..digits {
            m = m * 10 + (self.next() % 10) as i128;
        }
        m %= MAX_COEFFICIENT as i128;
        if self.next().is_multiple_of(2) {
            m = -m;
        }
        Decimal::from_i128_with_scale(m, (self.next() % 29) as u32)
    }
}

// Retain the broad seeded stress population for commutativity, sign
// symmetry, exact identity laws, and scale-28 half-even tie parity.
fn check_symmetries(a: Decimal, b: Decimal) {
    for minor in [0, 2, 28] {
        assert_eq!(repr_add(a, b, minor), repr_add(b, a, minor));
        assert_eq!(repr_sub(a, b, minor), repr_sub(-b, -a, minor));
        assert_eq!(repr_add(a, -a, minor), Ok(Decimal::ZERO));
        assert_eq!(repr_sub(a, a, minor), Ok(Decimal::ZERO));
        assert_eq!(repr_add(a, Decimal::ZERO, minor), Ok(a));
        assert_eq!(repr_sub(a, Decimal::ZERO, minor), Ok(a));
    }
    assert_eq!(repr_mul(a, b), repr_mul(b, a));
    assert_eq!(repr_div(a, b), repr_div(-a, -b));
    assert_eq!(repr_mul(a, Decimal::ONE), Ok(a));
    assert_eq!(repr_mul(a, Decimal::ZERO), Ok(Decimal::ZERO));
    assert_eq!(repr_div(a, Decimal::ONE), Ok(a));
    assert_eq!(repr_div(a, -Decimal::ONE), Ok(-a));
    if !a.is_zero() {
        assert_eq!(repr_div(a, a), Ok(Decimal::ONE));
    }
}

#[test]
fn decimal_arithmetic_preserves_symmetries_across_scales() {
    let mut rng = Lcg(0x5eed);
    for _ in 0..20_000 {
        check_symmetries(rng.decimal(), rng.decimal());
    }
    // Exact half-even ties at the coefficient limit and scale-28 tie parity.
    for _ in 0..5_000 {
        let m = ((rng.next() as i128) * (rng.next() as i128)) % MAX_COEFFICIENT as i128;
        let odd_m = m | 1;
        let scale = (rng.next() % 29) as u32;
        let a = Decimal::from_i128_with_scale(odd_m, scale);
        for b in [
            Decimal::new(5, 1),
            Decimal::new(5, 2),
            Decimal::new(25, 2),
            Decimal::from(2),
            Decimal::new(125, 3),
        ] {
            check_symmetries(a, b);
        }
        // At scale 28, odd_m * 0.5 and odd_m / 2 are exact half-way ties:
        // half-even rounding must yield an even mantissa whenever scale == 28.
        let tie_s28 = Decimal::from_i128_with_scale(odd_m, 28);
        if let Ok(prod) = repr_mul(tie_s28, Decimal::new(5, 1))
            && prod.scale() == 28
        {
            assert_eq!(
                prod.mantissa() % 2,
                0,
                "half-even tie failed for {tie_s28} * 0.5"
            );
        }
        if let Ok(quot) = repr_div(tie_s28, Decimal::from(2))
            && quot.scale() == 28
        {
            assert_eq!(
                quot.mantissa() % 2,
                0,
                "half-even tie failed for {tie_s28} / 2"
            );
        }
    }
}

#[test]
fn sums_never_drop_a_minor_unit_digit() {
    let big = Decimal::from_i128_with_scale(10_000_000_000_000_000_000_000_000_000_i128, 0);
    let cent = Decimal::new(1, 2);
    // The cent would be lost: an error for a 2-decimal currency.
    assert!(matches!(
        repr_add(big, cent, 2),
        Err(Error::Input(InputError::ConversionOverflow))
    ));
    assert!(repr_sub(big, cent, 2).is_err());
    assert!(repr_add(Decimal::MAX, Decimal::ONE, 0).is_err());
    // Sub-minor-unit residue beyond Decimal's digits rounds half-even.
    let model = Decimal::from_str("24889.265874428517229867135231").expect("model amount");
    let other = Decimal::from_str("990070.2447286517").expect("model amount");
    assert_eq!(
        repr_add(model, other, 2)
            .expect("rounded below the cent")
            .to_string(),
        "1014959.5106030802172298671352"
    );
    // Exact cancellation and representable sums stay exact.
    assert_eq!(
        repr_sub(Decimal::new(10, 2), Decimal::new(10, 2), 2).ok(),
        Some(Decimal::ZERO)
    );
    assert_eq!(
        repr_add(Decimal::MAX, Decimal::MIN, 0).ok(),
        Some(Decimal::ZERO)
    );
    assert_eq!(
        repr_add(Decimal::new(1, 28), Decimal::new(1, 28), 2).ok(),
        Some(Decimal::new(2, 28))
    );
}

#[test]
fn products_and_quotients_round_half_even_and_reject_underflow() {
    let five_e_29 = Decimal::new(5, 28);
    // 5e-28 * 0.1 = 5e-29 rounds to 0 at 28 places: underflow, not zero.
    assert!(matches!(
        repr_mul(five_e_29, Decimal::new(1, 1)),
        Err(Error::Input(InputError::DecimalUnderflow))
    ));
    // 1.5e-28 -> 2e-28 and 2.5e-28 -> 2e-28 (ties to even).
    assert_eq!(
        repr_mul(Decimal::new(15, 28), Decimal::new(1, 1)).ok(),
        Some(Decimal::new(2, 28))
    );
    assert_eq!(
        repr_mul(Decimal::new(25, 28), Decimal::new(1, 1)).ok(),
        Some(Decimal::new(2, 28))
    );
    // Exact zero factors and numerators are not underflow.
    assert_eq!(
        repr_mul(Decimal::new(1, 28), Decimal::ZERO).ok(),
        Some(Decimal::ZERO)
    );
    assert_eq!(
        repr_div(Decimal::ZERO, Decimal::new(7, 0)).ok(),
        Some(Decimal::ZERO)
    );
    assert!(matches!(
        repr_div(Decimal::new(1, 28), Decimal::from(3)),
        Err(Error::Input(InputError::DecimalUnderflow))
    ));
    assert!(matches!(
        repr_div(Decimal::ONE, Decimal::ZERO),
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        repr_mul(Decimal::MAX, Decimal::from(2)),
        Err(Error::Input(InputError::ConversionOverflow))
    ));
    assert!(repr_div_f64(Decimal::ONE, -0.0).is_err());
    assert!(repr_mul_f64(Decimal::ONE, f64::NAN).is_err());
    assert!(repr_mul_f64(Decimal::ZERO, f64::INFINITY).is_err());
    assert_eq!(
        repr_mul_f64(Decimal::ZERO, 1e-300).ok(),
        Some(Decimal::ZERO)
    );

    // Direct BigInt single-round multiplication admits multi-digit f64 factors
    // below ~4.19e-13 without premature scale > 28 ConversionOverflow.
    let vnd_notional = Decimal::from(25_000_000_000_000_i64);
    let df_30 = 9.357622968840175e-14;
    let pv = repr_mul_f64(vnd_notional, df_30).expect("VND * exp(-30) fits Decimal");
    assert_eq!(pv.normalize().to_string(), "2.33940574221004375");

    // Exact half-even rounding and genuine nonzero product underflow (< 0.5e-28).
    assert!(matches!(
        repr_mul_f64(Decimal::ONE, 5e-29),
        Err(Error::Input(InputError::DecimalUnderflow))
    ));
    assert!(matches!(
        repr_mul_f64(Decimal::ONE, 1e-300),
        Err(Error::Input(InputError::DecimalUnderflow))
    ));
    assert_eq!(
        repr_mul_f64(Decimal::from(3), 5e-29).ok(),
        Some(Decimal::new(2, 28))
    );
    assert_eq!(
        repr_mul_f64(Decimal::new(1, 20), 1e30).ok(),
        Some(Decimal::from(10_000_000_000_i64))
    );
    assert!(matches!(
        repr_mul_f64(Decimal::ONE, 1e300),
        Err(Error::Input(InputError::ConversionOverflow))
    ));
}

#[test]
fn repr_scale_pct_rounds_once_and_preserves_tiny_shocks() {
    // 5e-28 * 1.30 = 6.5e-28 rounds half-even once to 6e-28 (not 7e-28).
    assert_eq!(
        repr_scale_pct(Decimal::from_str("5e-28").expect("decimal"), 30.0).ok(),
        Some(Decimal::from_str("6e-28").expect("decimal"))
    );
    // 1e-28 * 1.10 = 1.1e-28 rounds to 1e-28 without delta underflow.
    assert_eq!(
        repr_scale_pct(Decimal::from_str("1e-28").expect("decimal"), 10.0).ok(),
        Some(Decimal::from_str("1e-28").expect("decimal"))
    );
    // Tiny shock on a large amount stays exact.
    assert_eq!(
        repr_scale_pct(
            Decimal::from_str("100000000000000000000").expect("decimal"),
            1e-15
        )
        .ok(),
        Some(Decimal::from_str("100000000000000001000").expect("decimal"))
    );
    // True nonzero underflow still fails.
    assert!(matches!(
        repr_scale_pct(Decimal::from_str("1e-28").expect("decimal"), -99.0),
        Err(Error::Input(InputError::DecimalUnderflow))
    ));
    // Exact -100% wipeout returns zero.
    assert_eq!(
        repr_scale_pct(Decimal::from(100), -100.0).ok(),
        Some(Decimal::ZERO)
    );
    // Overflow and non-finite inputs fail with canonical error kinds.
    assert!(matches!(
        repr_scale_pct(Decimal::MAX, 100.0),
        Err(Error::Input(InputError::ConversionOverflow))
    ));
    assert!(matches!(
        repr_scale_pct(Decimal::ONE, f64::NAN),
        Err(Error::Input(InputError::NonFiniteValue { .. }))
    ));
    assert!(matches!(
        repr_scale_pct(Decimal::ONE, f64::INFINITY),
        Err(Error::Input(InputError::NonFiniteValue { .. }))
    ));
    // Tiny shock beyond 1e-75% leaves a valid Decimal unchanged.
    let one = Decimal::ONE;
    assert_eq!(repr_scale_pct(one, 1e-80).ok(), Some(one));
}

/// Units left over by rounding down go to the largest remainders, and the earlier
/// of two equal remainders is first.
#[test]
fn round_parts_adds_up_to_the_total() {
    for (total, parts, expected) in [
        ("10", ["3.333", "3.333", "3.334"], ["3.33", "3.33", "3.34"]),
        ("0.02", ["0.005", "0.005", "0.01"], ["0.01", "0.00", "0.01"]),
        ("1", ["0.25", "0.75", "0"], ["0.25", "0.75", "0.00"]),
    ] {
        let usd = |text: &str| Money::from_decimal_str(text, Currency::USD).expect("amount");
        assert_eq!(
            usd(total).round_parts(&parts.map(usd)).expect("rounded"),
            expected.map(usd)
        );
    }
    // Yen have no minor unit.
    let yen = |text: &str| Money::from_decimal_str(text, Currency::JPY).expect("amount");
    assert_eq!(
        yen("1")
            .round_parts(&[yen("0.4"), yen("0.6")])
            .expect("rounded"),
        [yen("0"), yen("1")]
    );
}

#[test]
fn round_parts_rejects_parts_that_cannot_give_the_total() {
    let usd = |text: &str| Money::from_decimal_str(text, Currency::USD).expect("amount");
    let eur = Money::from_decimal_str("1", Currency::EUR).expect("amount");
    for (total, parts) in [
        ("1", vec![usd("0.5")]),
        ("1", vec![usd("2")]),
        ("1.005", vec![usd("1.005")]),
        // A whole part does not take the unit left over.
        ("0.01", vec![usd("0")]),
        ("1.01", vec![usd("0.5"), usd("0.5")]),
        ("1", vec![usd("2"), usd("-1")]),
        ("1", vec![eur]),
    ] {
        assert!(
            usd(total).round_parts(&parts).is_err(),
            "{total}: {parts:?}"
        );
    }
    assert_eq!(usd("0").round_parts(&[]).expect("nothing to round"), []);
}

#[test]
fn fractional_products_round_only_after_applying_the_integer_ratio() {
    use rust_decimal::Decimal;
    let amount = Money::from_decimal_str("40000000000000000000000000000", Currency::USD).unwrap();
    assert_eq!(amount.checked_mul_fraction(Decimal::TWO, 1, 2), Ok(amount));
    assert!(amount.checked_mul_fraction(Decimal::TWO, 2, 2).is_err());
    assert!(amount.checked_mul_fraction(Decimal::ZERO, 0, 0).is_err());
    let tiny = Money::from_decimal(Decimal::new(-1, 28), Currency::GBP);
    assert!(tiny.checked_mul_fraction(Decimal::ONE, 1, 2).is_err());
    // Exact half-unit ties at -1.5 and -2.5 both go to the even -2.
    for count in [3, 5] {
        assert_eq!(
            tiny.checked_mul_fraction(Decimal::ONE, count, 2),
            Ok(Money::from_decimal(Decimal::new(-2, 28), Currency::GBP))
        );
    }
}
