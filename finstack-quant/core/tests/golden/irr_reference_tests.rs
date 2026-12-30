//! IRR and XIRR roots against 60-digit Decimal references (record
//! CORE-CONVENTIONS-017).
//!
//! `data/irr_reference.json` is written by
//! `goldens/generators/academic/irr_reference.py`, which solves
//! `Σ C_i (1 + r)^(-t_i) = 0` by grid search and bisection in log growth, nets
//! same-date XIRR cash exactly, drops zero nets before choosing the ACT/365F
//! origin and selects the root closest to a zero rate. Cases outside the
//! record's eligibility rules carry the production rejection message.

use finstack_quant_core::cashflow::{irr, xirr};
use finstack_quant_core::dates::Date;
use finstack_quant_test_utils::golden::SuiteMeta;
use finstack_quant_test_utils::golden_path;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RateExpected {
    rate: f64,
    tolerance: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FlowSpec {
    date: String,
    amount: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)] // provenance fields are documentation
struct IrrCase {
    id: String,
    description: String,
    #[serde(default)]
    cashflows: Option<Vec<f64>>,
    #[serde(default)]
    flows: Option<Vec<FlowSpec>>,
    #[serde(default)]
    exact_60_digits: Option<String>,
    #[serde(default)]
    expected: Option<RateExpected>,
    #[serde(default)]
    expected_error: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct IrrSuite {
    meta: SuiteMeta,
    periodic: Vec<IrrCase>,
    dated: Vec<IrrCase>,
}

fn parse_date(value: &str) -> Date {
    let format = time::macros::format_description!("[year]-[month]-[day]");
    Date::parse(value, format).unwrap_or_else(|e| panic!("invalid date '{value}': {e}"))
}

fn check(case: &IrrCase, result: finstack_quant_core::Result<f64>) {
    match (&case.expected, &case.expected_error) {
        (Some(expected), None) => {
            let rate = result.unwrap_or_else(|e| panic!("{}: rejected: {e}", case.id));
            assert!(
                (rate - expected.rate).abs() <= expected.tolerance,
                "{}: {rate:e} vs reference {:e} (tolerance {:e})",
                case.id,
                expected.rate,
                expected.tolerance
            );
        }
        (None, Some(message)) => {
            let err = result
                .err()
                .unwrap_or_else(|| panic!("{}: expected rejection", case.id))
                .to_string();
            assert!(
                err.contains(message.as_str()),
                "{}: error `{err}` lacks `{message}`",
                case.id
            );
        }
        _ => panic!(
            "{}: case needs exactly one of expected/expected_error",
            case.id
        ),
    }
}

fn load() -> IrrSuite {
    let path = golden_path!("data/irr_reference.json");
    let text = std::fs::read_to_string(&path).expect("read irr_reference.json");
    let suite: IrrSuite = serde_json::from_str(&text).expect("parse irr_reference.json");
    assert_eq!(suite.meta.suite_id, "irr_reference");
    assert_eq!(
        suite.meta.generated.by,
        "goldens.generators.academic.irr_reference"
    );
    suite
}

#[test]
fn periodic_irr_matches_high_precision_roots() {
    let suite = load();
    assert_eq!(suite.periodic.len(), 18);
    for case in &suite.periodic {
        let cashflows = case.cashflows.as_ref().expect("periodic cashflows");
        check(case, irr(cashflows));
    }
}

#[test]
fn xirr_matches_high_precision_roots() {
    let suite = load();
    assert_eq!(suite.dated.len(), 11);
    for case in &suite.dated {
        let flows: Vec<(Date, f64)> = case
            .flows
            .as_ref()
            .expect("dated flows")
            .iter()
            .map(|f| (parse_date(&f.date), f.amount))
            .collect();
        check(case, xirr(&flows));
    }
}
