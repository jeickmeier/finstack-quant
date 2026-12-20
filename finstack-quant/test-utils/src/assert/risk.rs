//! Shared by the native risk suites and the wasm32 binding tests.

use num_bigint::BigInt;
use num_traits::{Float, Signed};

enum Limit {
    Absolute(u128, u128),
    Relative(u128, u128),
}

impl Limit {
    // All three integer arguments use the same exact power-of-two scale.
    fn admits(&self, error: &BigInt, target: &BigInt, unit: &BigInt, inclusive: bool) -> bool {
        let (base, p, q) = match *self {
            Self::Absolute(p, q) => (unit, p, q),
            Self::Relative(p, q) => (target, p, q),
        };
        let order = (error * q).cmp(&(base * p));
        order.is_lt() || (inclusive && order.is_eq())
    }
}

fn check(actual: f64, expected: f64, extra: Option<(Limit, bool)>) -> bool {
    if expected.is_nan() {
        return actual.is_nan();
    }
    if !expected.is_normal() {
        return actual.to_bits() == expected.to_bits();
    }
    if !actual.is_normal() || actual.is_sign_negative() != expected.is_sign_negative() {
        return false;
    }

    // Signs match. Decode magnitudes and align the integer significands
    // before subtracting. Including 1 in the grid keeps absolute limits
    // exact even at the smallest normal and largest finite values.
    let (x, ex, _) = Float::integer_decode(actual);
    let (y, ey, _) = Float::integer_decode(expected);
    let e = ex.min(ey).min(0);
    let unit = BigInt::from(1) << (-e as usize);
    let target = BigInt::from(y) << ((ey - e) as usize);
    let error = ((BigInt::from(x) << ((ex - e) as usize)) - &target).abs();
    let magnitude = expected.abs();
    let standard = if !(1e-12..=1e16).contains(&magnitude) {
        Limit::Relative(4, 1_000_000_000_000_000)
    } else if magnitude < 0.01 {
        Limit::Absolute(3, 100_000_000_000_000)
    } else {
        Limit::Absolute(1, 1_000_000_000_000)
    };
    standard.admits(&error, &target, &unit, false)
        && extra.is_none_or(|(limit, inclusive)| limit.admits(&error, &target, &unit, inclusive))
}

/// Check the shared Sharpe and volatility reference limits with exact comparisons.
///
/// NaN matches NaN. Zero, infinity and subnormal targets require identical bits.
/// Normal values must agree in sign and class. Outside the closed magnitude
/// range 1e-12 through 1e16 the relative error must be below 4e-15. Inside
/// that range the absolute error must be below 3e-14 for magnitudes under
/// 0.01 and below 1e-12 otherwise.
///
/// # Arguments
///
/// * `actual` - Unmodified production Sharpe ratio or decimal volatility.
/// * `expected` - Independently fixed target in the same units and annualization convention.
#[must_use]
pub fn matches_risk(actual: f64, expected: f64) -> bool {
    check(actual, expected, None)
}

/// Require [`matches_risk`] and an additional absolute limit for normal targets.
/// A zero denominator always fails.
///
/// # Arguments
///
/// * `actual` - Unmodified production Sharpe ratio or decimal volatility.
/// * `expected` - Independently fixed target in the same units and annualization convention.
/// * `numerator` - Nonnegative numerator of the absolute limit in the target's units.
/// * `denominator` - Positive divisor defining the exact limit with `numerator`.
/// * `inclusive` - Permit equality with the additional limit when true. The standard limits stay strict.
#[must_use]
pub fn matches_risk_abs(
    actual: f64,
    expected: f64,
    numerator: u128,
    denominator: u128,
    inclusive: bool,
) -> bool {
    denominator != 0
        && check(
            actual,
            expected,
            Some((Limit::Absolute(numerator, denominator), inclusive)),
        )
}

/// Require [`matches_risk`] and an additional relative limit for normal targets.
/// A zero denominator always fails.
///
/// # Arguments
///
/// * `actual` - Unmodified production Sharpe ratio or decimal volatility.
/// * `expected` - Independently fixed target in the same units and annualization convention.
/// * `numerator` - Nonnegative numerator of the allowed fraction of the target magnitude.
/// * `denominator` - Positive divisor defining the exact fraction with `numerator`.
/// * `inclusive` - Permit equality with the additional limit when true. The standard limits stay strict.
#[must_use]
pub fn matches_risk_rel(
    actual: f64,
    expected: f64,
    numerator: u128,
    denominator: u128,
    inclusive: bool,
) -> bool {
    denominator != 0
        && check(
            actual,
            expected,
            Some((Limit::Relative(numerator, denominator), inclusive)),
        )
}

#[cfg(test)]
fn verify_vectors() -> Result<(), Box<dyn std::error::Error>> {
    use serde::Deserialize;
    use sha2::{Digest, Sha256};
    use std::collections::HashSet;
    use std::fmt::Write;

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Fixture {
        version: u8,
        thresholds: Thresholds,
        cases: Vec<Case>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Thresholds {
        small: String,
        medium: String,
        large: String,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Case {
        id: String,
        actual: String,
        expected: String,
        mode: Mode,
        accept: bool,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Mode {
        Standard,
        W3Tiny,
    }

    fn decode(word: &str) -> Result<f64, std::num::ParseIntError> {
        let bits = u64::from_str_radix(word, 16)?;
        assert_eq!(format!("{bits:016x}"), word);
        Ok(f64::from_bits(bits))
    }

    let bytes = include_bytes!("../../tests/data/risk_comparisons.json");
    let mut digest = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(&mut digest, "{byte:02x}")?;
    }
    assert_eq!(
        digest,
        "5da6ad9dcd0afd58637be527c5e067f70592ce0bdd658c5e30b8b56684a798db"
    );
    let fixture: Fixture = serde_json::from_slice(bytes)?;
    assert_eq!(fixture.version, 1);
    assert_eq!(fixture.thresholds.small, "3d719799812dea11");
    assert_eq!(fixture.thresholds.medium, "3f847ae147ae147b");
    assert_eq!(fixture.thresholds.large, "4341c37937e08000");
    assert_eq!(fixture.cases.len(), 114);
    let mut ids = HashSet::new();
    let mut accepted = 0;
    for case in fixture.cases {
        assert!(!case.id.is_empty() && ids.insert(case.id.clone()));
        let actual = decode(&case.actual)?;
        let expected = decode(&case.expected)?;
        let matches = match case.mode {
            Mode::Standard => matches_risk(actual, expected),
            Mode::W3Tiny => matches_risk_abs(actual, expected, 2, 10_u128.pow(32), true),
        };
        assert_eq!(matches, case.accept, "{}", case.id);
        accepted += usize::from(matches);
    }
    assert_eq!(accepted, 50);
    // Absence must never become a NaN observation.
    assert!(serde_json::from_str::<Case>(
        r#"{"id":"null","actual":null,"expected":"7ff8000000000000","mode":"standard","accept":true}"#
    ).is_err());
    assert!(
        serde_json::from_str::<Case>(
            r#"{"id":"absent","expected":"7ff8000000000000","mode":"standard","accept":true}"#
        )
        .is_err()
    );
    Ok(())
}

/// Run the same fixed comparison corpus natively and under `wasm_bindgen_test`.
#[cfg(test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
pub fn check_comparisons() {
    let result = verify_vectors();
    assert!(result.is_ok(), "Invalid comparison fixture: {result:?}");

    // One step above 2 is exactly 2^-51 absolute and 2^-52 relative.
    // Exercise exact equality on both branches, including strict limits.
    let next = f64::from_bits(0x4000_0000_0000_0001);
    assert!(matches_risk_abs(next, 2.0, 1, 1 << 51, true));
    assert!(!matches_risk_abs(next, 2.0, 1, 1 << 51, false));
    assert!(!matches_risk_abs(next, 2.0, 1, 1 << 52, true));
    assert!(matches_risk_rel(next, 2.0, 1, 1 << 52, true));
    assert!(!matches_risk_rel(next, 2.0, 1, 1 << 52, false));
    assert!(!matches_risk_abs(0.0, 0.0, 1, 0, true));
    assert!(!matches_risk_rel(1.0, 1.0, 1, 0, false));

    // Inclusive or loose case-specific limits must never widen the standard.
    let at_limit = f64::from_bits(0x4351_c379_37e0_8014);
    assert!(!matches_risk_abs(at_limit, 2e16, 80, 1, true));
    assert!(!matches_risk_rel(at_limit, 2e16, 1, 1, true));
}
