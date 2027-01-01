//! CURVE-FIT-009. The external programs, units and tolerances are in
//! goldens/data/curve_fit/ladder_reference.R and the companion fixture.

use finstack_quant_core::table::TableEnvelope;
use finstack_quant_curve_fit::{ConstraintOutcome, ModelSpec, Outcome, fit};
use finstack_quant_goldens::suite::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    id: String,
    inputs: Inputs,
    expected: Expected,
}

#[derive(Deserialize)]
struct Inputs {
    spec: ModelSpec,
    data: TableEnvelope,
}

#[derive(Deserialize)]
struct Expected {
    predictions: Vec<f64>,
    constraints: Vec<Comparison>,
    binding_rows: usize,
}

#[derive(Deserialize)]
struct Comparison {
    x: Vec<f64>,
    slack: Vec<f64>,
    binding: Vec<bool>,
    max_violation: f64,
    multiplier: Option<f64>,
}

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} vs {expected}"
    );
}

#[test]
fn stepped_ladder_and_dense_equalities_match_r() {
    let suite = load_suite_from_str::<Case>(include_str!(
        "../../../data/curve_fit/ladder_reference.json"
    ))
    .expect("ladder reference");
    assert_eq!(
        suite
            .cases
            .iter()
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>(),
        ["union", "overlap"]
    );
    for Case {
        id,
        inputs,
        expected,
    } in suite.cases
    {
        let model = fit(&inputs.spec, &inputs.data).expect("joint fit");
        let diag = model.get_diagnostics();
        assert_eq!(diag.cohorts.len(), 5);
        for cohort in &diag.cohorts {
            assert_eq!(cohort.outcome, Outcome::Converged {});
            assert_eq!(cohort.binding_rows, Some(expected.binding_rows));
        }
        let estimates = model.predict(&inputs.data).expect("fitted ozone");
        assert_eq!(estimates.len(), 116);
        assert_eq!(estimates.len(), expected.predictions.len());
        for (actual, target) in estimates.iter().zip(expected.predictions) {
            close(*actual, target, 1e-7);
        }
        assert_eq!(diag.constraints.len(), expected.constraints.len());
        if id == "union" {
            close(
                diag.constraints[4].rows[0].multiplier,
                expected.constraints[4].multiplier.expect("shared premium"),
                1e-6,
            );
        }
        for (comparison, reference) in diag.constraints.iter().zip(expected.constraints) {
            assert_eq!(comparison.outcome, ConstraintOutcome::Enforced {});
            close(
                comparison.max_violation.expect("enforced"),
                reference.max_violation,
                1e-7,
            );
            assert_eq!(comparison.rows.len(), reference.x.len());
            assert_eq!(comparison.rows.len(), reference.slack.len());
            assert_eq!(comparison.rows.len(), reference.binding.len());
            for (i, row) in comparison.rows.iter().enumerate() {
                close(row.high_x, reference.x[i], 1e-12);
                close(row.low_x, reference.x[i], 1e-12);
                close(row.slack, reference.slack[i], 1e-7);
                assert_eq!(row.binding, reference.binding[i]);
            }
        }
    }
}
