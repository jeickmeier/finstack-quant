//! Public joint fits on Potvin et al. (1990), against mgcv, MASS and LAPACK.
//! Reference construction and absolute budgets are in goldens/data/curve_fit/joint_reference.md.

use finstack_quant_core::table::TableEnvelope;
use finstack_quant_curve_fit::{IdentifiabilityCheck, Outcome, fit};
use finstack_quant_goldens::suite::load_suite_from_str;
use serde::Deserialize;
use serde_json::Value;

use crate::builders::spec;

#[derive(Deserialize)]
struct Case {
    id: String,
    inputs: Value,
    expected: Value,
}

fn read(index: usize, id: &str) -> (Value, Value, TableEnvelope, TableEnvelope) {
    let suite =
        load_suite_from_str::<Case>(include_str!("../../../data/curve_fit/joint_reference.json"))
            .expect("joint fit suite");
    assert_eq!(suite.cases.len(), 2);
    let Case {
        id: name,
        inputs,
        expected,
    } = suite.cases.into_iter().nth(index).expect("case");
    assert_eq!(name, id);
    let data = serde_json::from_value(inputs["data"].clone()).expect("training table");
    let probe = serde_json::from_value(inputs["probe"].clone()).expect("prediction table");
    (inputs, expected, data, probe)
}

fn close(actual: f64, reference: &Value, budget: f64) {
    let target = reference.as_f64().expect("numerical reference");
    assert!(
        (actual - target).abs() <= budget,
        "{actual} vs {target} (absolute tolerance {budget})"
    );
}

fn predictions(actual: &[f64], reference: &Value, budget: f64) {
    assert_eq!(actual.len(), 12);
    assert_eq!(reference.as_array().expect("predictions").len(), 12);
    for (index, value) in actual.iter().enumerate() {
        close(*value, &reference[index], budget);
    }
}

#[test]
fn shared_spline_matches_mgcv_and_the_huber_score_minimum() {
    let (inputs, expected, data, probe) = read(0, "shared_spline");
    for (loss, budget) in [("squared", 1e-10), ("huber", 1e-8)] {
        let model = fit(&spec(inputs[loss].clone()), &data).expect("joint fit");
        let diagnostics = model.get_diagnostics();
        let reference = &expected[loss];
        assert_eq!(diagnostics.cohorts.len(), 4);
        close(
            diagnostics.shared_degrees_of_freedom.expect("shared trace"),
            &reference["shared_df"],
            budget,
        );
        for (i, c) in diagnostics.cohorts.iter().enumerate() {
            assert_eq!(c.cohort, ["Qn", "Qc", "Mn", "Mc"][i]);
            assert_eq!(c.outcome, Outcome::Converged {});
            close(
                c.degrees_of_freedom.expect("local trace"),
                &reference["df"][i],
                budget,
            );
            if loss == "huber" {
                close(c.scale.expect("MAD"), &reference["scale"][i], 1e-10);
                close(
                    c.threshold.expect("threshold"),
                    &reference["threshold"][i],
                    1e-10,
                );
            }
        }
        predictions(
            &model.predict(&probe).expect("probes"),
            &reference["predictions"],
            budget,
        );
    }
}

#[test]
fn shared_treatment_pivot_gates_all_twelve_plants() {
    let (inputs, expected, data, probe) = read(1, "shared_treatment");
    let rejected = Outcome::Unidentified {
        check: IdentifiabilityCheck::Pivot,
    };
    let passed = Outcome::Converged {};
    for (i, outcome) in [rejected, rejected, passed, passed, passed]
        .into_iter()
        .enumerate()
    {
        let mut params = inputs["spec"].clone();
        params["search"]["values"]["ridge"]["scalar"] = inputs["ridges"][i].clone();
        let model = fit(&spec(params), &data).expect("joint fit");
        let diagnostics = model.get_diagnostics();
        assert_eq!(diagnostics.cohorts.len(), 12);
        for c in &diagnostics.cohorts {
            assert_eq!(c.outcome, outcome);
            close(
                c.min_pivot.expect("pivot"),
                &expected["panel"][i]["pivot"],
                1e-13,
            );
        }
        if outcome == passed {
            let budget = if i == 4 { 1e-10 } else { 2e-4 };
            close(
                diagnostics.shared_degrees_of_freedom.expect("shared trace"),
                &expected["shared_df"],
                budget,
            );
            for c in &diagnostics.cohorts {
                close(
                    c.degrees_of_freedom.expect("local trace"),
                    &expected["df"],
                    budget,
                );
            }
            predictions(
                &model.predict(&probe).expect("probes"),
                &expected["predictions"],
                1e-10,
            );
        } else {
            assert_eq!(diagnostics.shared_degrees_of_freedom, None);
        }
    }
}
