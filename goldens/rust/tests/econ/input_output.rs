//! Analytic checks for demand, cost pass-through and sectoral linkages.

use finstack_quant_econ::{
    BalanceMethod, BalanceSpec, DecompositionSpec, IoMultipliers, IoSpec, balance, decompose,
    leontief,
};
use finstack_quant_test_utils::golden::load_suite_from_str;

fn close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (x, y) in actual.iter().zip(expected) {
        assert!(
            (x - y).abs() <= 1e-12 * y.abs().max(1.0),
            "{x} differs from {y}"
        );
    }
}

// One synthetic economy, three independent numerical checks in goldens/data/econ/io.R.
// R's equivalent solves use direct price systems,
// an explicit household sector and a joint log-multiplier Newton system.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    io: IndustryReference,
    balancing: Vec<BalanceReference>,
    sda: PolarReference,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct IndustryReference {
    spec: IoSpec,
    output: Vec<f64>,
    value_added: Vec<f64>,
    leontief_inverse: Vec<Vec<f64>>,
    ghosh_inverse: Vec<Vec<f64>>,
    output_change: Vec<f64>,
    leontief_price_change: Vec<f64>,
    ghosh_value_change: Vec<f64>,
    open: IoMultipliers,
    closed: IoMultipliers,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct BalanceReference {
    spec: BalanceSpec,
    transactions: Vec<Vec<f64>>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PolarReference {
    spec: DecompositionSpec,
    change: Vec<f64>,
    technology: Vec<f64>,
    level: Vec<f64>,
    mix: Vec<f64>,
    destination: Vec<f64>,
}

fn reference() -> Reference {
    let suite = load_suite_from_str::<Reference>(include_str!("../../../data/econ/io.json"))
        .expect("base R input-output reference");
    assert_eq!(suite.cases.len(), 1);
    suite.cases.into_iter().next().unwrap()
}

fn close_rows(actual: &[Vec<f64>], expected: &[Vec<f64>]) {
    assert_eq!(actual.len(), expected.len());
    for (row, target) in actual.iter().zip(expected) {
        close(row, target);
    }
}

#[test]
fn matches_r_direct_demand_price_and_household_solves() {
    let expected = reference().io;
    let fit = leontief(&expected.spec).unwrap();
    assert_eq!(fit.sectors, expected.spec.sectors);
    close(&fit.output, &expected.output);
    close(&fit.value_added, &expected.value_added);
    close_rows(&fit.leontief_inverse, &expected.leontief_inverse);
    close_rows(&fit.ghosh_inverse, &expected.ghosh_inverse);
    close(&fit.output_change, &expected.output_change);
    close(&fit.leontief_price_change, &expected.leontief_price_change);
    close(&fit.ghosh_value_change, &expected.ghosh_value_change);
    // Direct R solve of (I - B) dp = cost + tax, documented in national.md.
    close(
        &fit.ghosh_price_change,
        &[
            0.06280886627906976,
            0.000_333_696_705_426_355_9,
            0.03655220445736434,
        ],
    );
    for (actual, target) in [
        (fit.open, expected.open),
        (fit.closed.unwrap(), expected.closed),
    ] {
        close(&actual.output, &target.output);
        close(&actual.income.unwrap(), &target.income.unwrap());
        close(&actual.employment.unwrap(), &target.employment.unwrap());
    }
}

#[test]
fn matches_r_joint_newton_balancing_with_and_without_negative_flows() {
    let cases = reference().balancing;
    assert_eq!(cases.len(), 2);
    for (case, method) in cases
        .into_iter()
        .zip([BalanceMethod::Ras, BalanceMethod::Gras])
    {
        let fit = balance(&case.spec).unwrap();
        assert_eq!(fit.method, method);
        assert!(fit.max_error <= case.spec.tolerance.unwrap());
        close_rows(&fit.transactions, &case.transactions);
    }
}

#[test]
fn matches_r_direct_four_factor_polar_identities() {
    let expected = reference().sda;
    let fit = decompose(&expected.spec).unwrap();
    assert_eq!(fit.sectors, expected.spec.base.sectors);
    assert_eq!(fit.factors, expected.spec.factors.unwrap());
    close(&fit.change, &expected.change);
    close(&fit.technology, &expected.technology);
    close(&fit.level.unwrap(), &expected.level);
    close(&fit.mix.unwrap(), &expected.mix);
    close(&fit.destination.unwrap(), &expected.destination);
    close(&fit.residual, &[0.; 3]);
}
