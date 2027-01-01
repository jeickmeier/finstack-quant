//! CURVE-FIT-009 §7. Small coefficients can describe distinct observations.
//!
//! Equal weights at A and B give an exact straight base 10000 + 10000x bp,
//! offsets -10000 and +10000 bp, and zero residual. Each comparison already
//! holds. A step of 2^-40 or a B share change of 2^-41 adds 9.094947017729282e-9
//! bp. Two *explicit* mixes differing by 2^-52 add 4.440892098500626e-12 bp.
//! The slacks below subtract the declared gaps from those exact increases.
//! Allow 1e-9 bp for interpolation on the 40000 bp scale. The slack check
//! uses a much smaller allowance because the row is differenced first.

use crate::common::spec;
use finstack_quant_core::table::TableEnvelope;
use finstack_quant_curve_fit::{Outcome, fit};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Inputs {
    spec: Value,
    data: TableEnvelope,
    probe: TableEnvelope,
    comparisons: [Value; 4],
}

fn check(index: usize, feasibility: f64, expected_slack: f64) {
    let mut inputs: Inputs =
        serde_json::from_str(include_str!("../data/distinct_rows.json")).unwrap();
    inputs.spec["constraints"] = json!([inputs.comparisons[index]]);
    inputs.spec["control"]["feasibility_tolerance"] = json!(feasibility);
    let model = fit(&spec(inputs.spec), &inputs.data).expect("distinct observations hold the gap");
    let diagnostics = model.get_diagnostics();
    assert_eq!(diagnostics.cohorts[0].outcome, Outcome::Converged {});
    assert_eq!(diagnostics.constraints.len(), 1);
    let rows = &diagnostics.constraints[0].rows;
    assert_eq!(rows.len(), 1);
    assert!(!rows[0].binding);
    assert_eq!(rows[0].multiplier, 0.);
    assert!((rows[0].slack - expected_slack).abs() <= 1e-19, "{rows:?}");
    let values = model.predict(&inputs.probe).unwrap();
    assert_eq!(values.len(), 2);
    assert!((values[0] - 5000.).abs() <= 1e-9);
    assert!((values[1] - 35000.).abs() <= 1e-9);
}

#[test]
fn close_consecutive_points_are_distinct() {
    check(0, 1e-9, 4.094947017729282e-9);
}

#[test]
fn close_explicit_mixes_are_distinct() {
    check(1, 1e-9, 4.094947017729282e-9);
}

#[test]
fn a_close_mix_can_differ_from_average() {
    check(2, 1e-9, 4.094947017729282e-9);
}

#[test]
fn explicit_mixes_one_epsilon_apart_are_distinct() {
    check(3, 1e-13, 2.440892098500626e-12);
}

#[test]
fn a_different_cohorts_average_does_not_cancel_a_local_mix() {
    // BBB has just one level and therefore no categorical coefficient.
    // Its observations lie exactly on A's base. Sharing that spline leaves
    // the A/B premium in A at 20000 bp. The one-epsilon shift toward B in
    // A's mix gives the same increase and slack as the fourth case above.
    use crate::common::{floats, strings, table};
    let mut inputs: Inputs =
        serde_json::from_str(include_str!("../data/distinct_rows.json")).unwrap();
    inputs.spec["cohort"] = json!({"mode":"joint", "column":"rating", "levels":["A","BBB"]});
    inputs.spec["terms"][0]["scope"] = json!("shared");
    inputs.spec["control"]["feasibility_tolerance"] = json!(1e-13);
    let mut comparison = inputs.comparisons[3].clone();
    comparison["high"]["cohort"] = json!("A");
    comparison["low"] = json!({
        "kind":"row", "cohort":"BBB", "effects":[{"kind":"average","term":"ccy"}]
    });
    inputs.spec["constraints"] = json!([comparison]);
    let data = table(vec![
        strings(
            "rating",
            &["A", "A", "A", "A", "A", "A", "BBB", "BBB", "BBB"],
        ),
        strings("level", &["A", "B", "A", "B", "A", "B", "A", "A", "A"]),
        floats("x", &[0., 0., 1., 1., 2., 2., 0., 1., 2.]),
        floats(
            "y",
            &[
                0., 20000., 10000., 30000., 20000., 40000., 10000., 20000., 30000.,
            ],
        ),
        floats("w", &[1.; 9]),
    ]);
    let model = fit(&spec(inputs.spec), &data).expect("A's mix differs from BBB's average");
    let diagnostics = model.get_diagnostics();
    assert_eq!(diagnostics.cohorts[0].outcome, Outcome::Converged {});
    assert_eq!(diagnostics.cohorts[1].outcome, Outcome::Converged {});
    let rows = &diagnostics.constraints[0].rows;
    assert_eq!(rows.len(), 1);
    assert!(!rows[0].binding);
    assert_eq!(rows[0].multiplier, 0.);
    assert!(
        (rows[0].slack - 2.440892098500626e-12).abs() <= 1e-19,
        "{rows:?}"
    );
}
