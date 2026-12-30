//! Money and Decimal precision tests against `data/money_decimal.json`.
//!
//! The fixture is written by `goldens/generators/academic/money_decimal_reference.py`
//! from the record CORE-CONVENTIONS-012 rules, evaluated with exact rational
//! arithmetic and 80-digit decimal quantization independent of the
//! `rust_decimal` dependency. Decimal results must match exactly as values;
//! binary64 views must match bit for bit; Money ratios must lie within the
//! record #5 budget of `1.5 * f64::EPSILON` relative to the exact ratio; and
//! rejected inputs must fail with the stated error kind.

use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
use std::str::FromStr;

use finstack_quant_core::Error;
use finstack_quant_core::InputError;
use finstack_quant_core::config::RoundingMode;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::decimal::{f64_to_decimal, f64_to_decimal_model_value, parse_decimal};
use finstack_quant_core::money::Money;
use finstack_quant_test_utils::golden_path;
use rust_decimal::Decimal;
use serde::Deserialize;

/// Record #5: each operand view is within half an ulp and the binary64
/// division adds another half, so a ratio is within 1.5 ulp relative.
const RATIO_RELATIVE_TOLERANCE: f64 = 1.5 * f64::EPSILON;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    #[allow(dead_code)]
    source: String,
    parse_decimal: Vec<Admission>,
    f64_to_decimal: Vec<Admission>,
    f64_to_decimal_model_value: Vec<Admission>,
    amount_view: Vec<AmountView>,
    additions: Vec<Addition>,
    scalars: Vec<Scalar>,
    ratios: Vec<Ratio>,
    rounding: Vec<Rounding>,
    conversions: Vec<Conversion>,
    equality: Vec<Equality>,
}

/// Exactly one of `expected` (normalized fixed-point text) and `error`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Outcome {
    expected: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Admission {
    input: String,
    #[serde(flatten)]
    outcome: Outcome,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AmountView {
    input: String,
    expected: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Addition {
    op: String,
    currency: String,
    left: Option<String>,
    right: Option<String>,
    terms: Option<Vec<String>>,
    #[serde(flatten)]
    outcome: Outcome,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Scalar {
    op: String,
    amount: String,
    scalar: String,
    #[serde(flatten)]
    outcome: Outcome,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ratio {
    left: String,
    right: String,
    expected: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rounding {
    amount: String,
    /// Explicit scale for `round_to_scale`; absent for `round` to minor units.
    scale: Option<u32>,
    /// Currency for `round`; absent rows use USD with an explicit scale.
    currency: Option<String>,
    mode: String,
    #[serde(flatten)]
    outcome: Outcome,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Conversion {
    source: String,
    amount: String,
    target: String,
    rate: String,
    #[serde(flatten)]
    outcome: Outcome,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Equality {
    currency: String,
    left: String,
    right: String,
    equal: bool,
}

fn load() -> Reference {
    let path = golden_path!("data/money_decimal.json");
    let text = std::fs::read_to_string(path).expect("fixture readable");
    serde_json::from_str(&text).expect("fixture parses")
}

fn currency(code: &str) -> Currency {
    Currency::from_str(code).unwrap_or_else(|e| panic!("invalid currency '{code}': {e}"))
}

fn decimal(text: &str) -> Decimal {
    parse_decimal(text).unwrap_or_else(|e| panic!("fixture decimal '{text}': {e}"))
}

fn money(text: &str, code: &str) -> Money {
    Money::from_decimal_str(text, currency(code))
        .unwrap_or_else(|e| panic!("fixture amount '{text} {code}': {e}"))
}

fn number(text: &str) -> f64 {
    f64::from_str(text).unwrap_or_else(|e| panic!("invalid number '{text}': {e}"))
}

/// The fixture's name for an error.
fn kind(error: &Error) -> &'static str {
    match error {
        Error::Validation(_) => "validation",
        Error::CurrencyMismatch { .. } => "currency_mismatch",
        Error::Input(InputError::ConversionOverflow) => "overflow",
        Error::Input(InputError::DecimalUnderflow) => "underflow",
        Error::Input(InputError::InvalidFxRate { .. }) => "fx_rate",
        _ => "other",
    }
}

fn check(context: &str, outcome: &Outcome, actual: Result<Decimal, Error>) {
    match (&outcome.expected, &outcome.error, actual) {
        (Some(expected), None, Ok(value)) => assert_eq!(
            value.normalize().to_string(),
            *expected,
            "{context}: value differs from the exact reference"
        ),
        (None, Some(expected), Err(error)) => {
            // `malformed` is text outside the grammar, reported as validation.
            let expected = if expected == "malformed" {
                "validation"
            } else {
                expected
            };
            assert_eq!(kind(&error), expected, "{context}: wrong error {error}");
        }
        (_, _, result) => panic!("{context}: expected {outcome:?}, got {result:?}"),
    }
}

fn rounding_mode(name: &str) -> RoundingMode {
    RoundingMode::from_str(name).unwrap_or_else(|e| panic!("invalid mode '{name}': {e}"))
}

#[test]
fn decimal_admission_matches_exact_reference() {
    let reference = load();
    for case in &reference.parse_decimal {
        check(
            &format!("parse_decimal({:?})", case.input),
            &case.outcome,
            parse_decimal(&case.input),
        );
    }
    for case in &reference.f64_to_decimal {
        check(
            &format!("f64_to_decimal({})", case.input),
            &case.outcome,
            f64_to_decimal(number(&case.input)),
        );
    }
    for case in &reference.f64_to_decimal_model_value {
        check(
            &format!("f64_to_decimal_model_value({})", case.input),
            &case.outcome,
            f64_to_decimal_model_value(number(&case.input)),
        );
    }
}

#[test]
fn money_amount_view_is_correctly_rounded() {
    for case in load().amount_view {
        let actual = money(&case.input, "USD").amount();
        let expected = number(&case.expected);
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "amount() of {}: {actual:e} is not the nearest double {expected:e}",
            case.input
        );
    }
}

#[test]
fn money_sums_and_differences_follow_decision_d7() {
    for case in load().additions {
        let code = case.currency.as_str();
        let actual = match case.op.as_str() {
            "add" | "sub" => {
                let left = money(case.left.as_deref().expect("left"), code);
                let right = money(case.right.as_deref().expect("right"), code);
                if case.op == "add" {
                    left.checked_add(right)
                } else {
                    left.checked_sub(right)
                }
            }
            "sum" => {
                let terms: Vec<Money> = case
                    .terms
                    .as_deref()
                    .expect("terms")
                    .iter()
                    .map(|term| money(term, code))
                    .collect();
                terms[0].checked_sum(terms[1..].iter().copied())
            }
            other => panic!("unknown op {other}"),
        };
        let context = format!(
            "{} {code} {:?} {:?} {:?}",
            case.op, case.left, case.right, case.terms
        );
        check(&context, &case.outcome, actual.map(|m| m.amount_decimal()));
    }
}

#[test]
fn money_cross_currency_arithmetic_is_rejected() {
    let usd = money("1", "USD");
    let eur = money("1", "EUR");
    let zero_eur = Money::zero(Currency::EUR);
    for result in [
        usd.checked_add(eur),
        usd.checked_sub(zero_eur),
        usd.checked_sum([money("1", "USD"), zero_eur]),
    ] {
        let error = result.expect_err("cross-currency arithmetic must fail");
        assert_eq!(kind(&error), "currency_mismatch", "{error}");
    }
    let error = usd
        .ratio(zero_eur)
        .expect_err("cross-currency ratio must fail");
    assert_eq!(kind(&error), "currency_mismatch", "{error}");
}

#[test]
fn money_decimal_scalars_round_once_half_even() {
    for case in load().scalars {
        let amount = money(&case.amount, "USD");
        let scalar = decimal(&case.scalar);
        let actual = match case.op.as_str() {
            "mul" => amount.checked_mul(scalar),
            "div" => amount.checked_div(scalar),
            other => panic!("unknown op {other}"),
        };
        let context = format!("{} {} by {}", case.op, case.amount, case.scalar);
        check(&context, &case.outcome, actual.map(|m| m.amount_decimal()));
    }
}

#[test]
fn money_ratio_is_within_record_budget() {
    for case in load().ratios {
        let actual = money(&case.left, "USD").ratio(money(&case.right, "USD"));
        let context = format!("ratio {} / {}", case.left, case.right);
        match (case.expected, case.error, actual) {
            (Some(expected), None, Ok(value)) => {
                let expected = number(&expected);
                let error = (value - expected).abs();
                assert!(
                    error <= RATIO_RELATIVE_TOLERANCE * expected.abs(),
                    "{context}: {value:e} vs exact {expected:e}"
                );
            }
            (None, Some(expected), Err(error)) => {
                assert_eq!(kind(&error), expected, "{context}: wrong error {error}");
            }
            (expected, error, result) => {
                panic!("{context}: expected {expected:?}/{error:?}, got {result:?}")
            }
        }
    }
}

#[test]
fn money_rounding_matches_decimal_quantize() {
    for case in load().rounding {
        let mode = rounding_mode(&case.mode);
        let actual = match (case.scale, case.currency.as_deref()) {
            (Some(scale), None) => money(&case.amount, "USD").round_to_scale(scale, mode),
            (None, Some(code)) => Ok(money(&case.amount, code).round(mode)),
            _ => panic!("rounding row needs exactly one of scale and currency"),
        };
        let context = format!(
            "round {} {:?}/{:?} {}",
            case.amount, case.scale, case.currency, case.mode
        );
        check(&context, &case.outcome, actual.map(|m| m.amount_decimal()));
    }
}

#[test]
fn money_conversion_at_resolved_rate() {
    for case in load().conversions {
        let target = currency(&case.target);
        let actual = money(&case.amount, &case.source).convert_at_rate(target, decimal(&case.rate));
        let context = format!(
            "{} {} -> {} at {}",
            case.amount, case.source, case.target, case.rate
        );
        if let Ok(converted) = &actual {
            assert_eq!(converted.currency(), target, "{context}: target currency");
        }
        check(&context, &case.outcome, actual.map(|m| m.amount_decimal()));
    }
}

#[test]
fn money_equality_and_hash_use_exact_value() {
    let hasher = BuildHasherDefault::<DefaultHasher>::default();
    for case in load().equality {
        let left = money(&case.left, &case.currency);
        let right = money(&case.right, &case.currency);
        assert_eq!(left == right, case.equal, "{} == {}", case.left, case.right);
        if case.equal {
            assert_eq!(
                hasher.hash_one(left),
                hasher.hash_one(right),
                "{} and {} must hash alike",
                case.left,
                case.right
            );
        }
    }
}
