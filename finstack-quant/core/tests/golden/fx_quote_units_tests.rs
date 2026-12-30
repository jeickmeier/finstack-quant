//! FX quote-unit tests against `data/fx_quote_units.json`.
//!
//! The fixture is written by `goldens/generators/academic/fx_quote_units_reference.py`
//! with exact decimal arithmetic on the record CORE-CONVENTIONS-011 #1-#4
//! formulas: rate points are `pips * pip_size` in quote units per base unit
//! and the inverse quote is `1 / rate`. The production `f64` results must lie
//! within four units in the last place of the exact value; rejected inputs
//! must fail with the stated error.

use std::str::FromStr;

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::fx::{FxPairConvention, invert_fx_rate};
use finstack_quant_test_utils::golden_path;
use serde::Deserialize;

/// Relative tolerance: four units in the last place of an `f64`.
const RELATIVE_TOLERANCE: f64 = 4.0 * f64::EPSILON;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct QuoteUnits {
    #[allow(dead_code)]
    source: String,
    rate_points: Vec<RatePoints>,
    reciprocals: Vec<Reciprocal>,
    invalid_conventions: Vec<InvalidConvention>,
    invalid_rate_points: Vec<InvalidRatePoints>,
    invalid_reciprocals: Vec<InvalidReciprocal>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RatePoints {
    base: String,
    quote: String,
    pip_size: String,
    pips: String,
    expected: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reciprocal {
    rate: String,
    expected: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct InvalidConvention {
    base: String,
    quote: String,
    pip_size: String,
    reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct InvalidRatePoints {
    pip_size: String,
    pips: String,
    reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct InvalidReciprocal {
    rate: String,
    /// `validation` or `non_finite`.
    error: String,
    reason: String,
}

fn number(text: &str) -> f64 {
    f64::from_str(text).unwrap_or_else(|e| panic!("invalid number '{text}': {e}"))
}

fn currency(code: &str) -> Currency {
    Currency::from_str(code).unwrap_or_else(|e| panic!("invalid currency '{code}': {e}"))
}

fn assert_close(actual: f64, expected: &str, label: &str) {
    let expected = number(expected);
    assert!(
        (actual - expected).abs() <= RELATIVE_TOLERANCE * expected.abs(),
        "{label}: Finstack {actual:e}, reference {expected:e}"
    );
}

fn load() -> QuoteUnits {
    let path = golden_path!("data/fx_quote_units.json");
    let text = std::fs::read_to_string(path).expect("fixture readable");
    serde_json::from_str(&text).expect("fixture parses")
}

#[test]
fn fx_quote_units_match_the_cited_formulas() {
    let units = load();
    for case in &units.rate_points {
        let convention = FxPairConvention::new(
            currency(&case.base),
            currency(&case.quote),
            number(&case.pip_size),
        )
        .expect("valid convention");
        assert_eq!(
            (convention.get_base(), convention.get_quote()),
            (currency(&case.base), currency(&case.quote)),
            "supplied order is preserved"
        );
        let points = convention
            .rate_points(number(&case.pips))
            .expect("finite rate points");
        assert_close(
            points,
            &case.expected,
            &format!("{}/{} {} pips", case.base, case.quote, case.pips),
        );
    }
    for case in &units.reciprocals {
        let inverse = invert_fx_rate(number(&case.rate)).expect("valid reciprocal");
        assert_close(inverse, &case.expected, &format!("1 / {}", case.rate));
    }
}

#[test]
fn fx_quote_units_reject_the_record_boundaries() {
    let units = load();
    for case in &units.invalid_conventions {
        let error = FxPairConvention::new(
            currency(&case.base),
            currency(&case.quote),
            number(&case.pip_size),
        )
        .expect_err(&case.reason);
        assert!(
            matches!(error, finstack_quant_core::Error::Validation(_)),
            "{}: {error:?}",
            case.reason
        );
    }
    for case in &units.invalid_rate_points {
        let convention =
            FxPairConvention::new(Currency::EUR, Currency::USD, number(&case.pip_size))
                .expect("valid convention");
        let error = convention
            .rate_points(number(&case.pips))
            .expect_err(&case.reason);
        assert!(
            matches!(error, finstack_quant_core::Error::Validation(_)),
            "{}: {error:?}",
            case.reason
        );
    }
    for case in &units.invalid_reciprocals {
        let error = invert_fx_rate(number(&case.rate)).expect_err(&case.reason);
        let kind_matches = match case.error.as_str() {
            "validation" => matches!(error, finstack_quant_core::Error::Validation(_)),
            "non_finite" => matches!(
                error,
                finstack_quant_core::Error::Input(
                    finstack_quant_core::InputError::NonFiniteValue { .. }
                )
            ),
            other => panic!("unknown error kind '{other}'"),
        };
        assert!(kind_matches, "{}: {error:?}", case.reason);
    }
}
