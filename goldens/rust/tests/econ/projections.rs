//! Dated horizon samples and independent R projection systems.

use finstack_quant_core::Result;
use finstack_quant_econ::{
    ProjectionStudySpec, StructuralProjectionSpec, projections, structural_projection,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

type Matrix = Vec<Vec<f64>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Study {
    id: String,
    spec: ProjectionStudySpec,
    rows: Vec<Vec<usize>>,
    effects: Matrix,
    covariance: Matrix,
    probabilities: Option<Vec<f64>>,
    instruments: Option<Matrix>,
    ar_accepted: Option<Vec<bool>>,
    first_stage_wald: Option<f64>,
    hansen: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Structural {
    spec: StructuralProjectionSpec,
    shocks: Matrix,
    response: Vec<Matrix>,
    forecasts: Matrix,
    scenario: Matrix,
    history: Vec<Matrix>,
    remainder: Matrix,
    fevd: Vec<Matrix>,
    corrected: Vec<Matrix>,
    errors: Vec<Matrix>,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Case {
    Study(Box<Study>),
    Structural(Box<Structural>),
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() <= 2e-9, "{actual} vs {expected}");
}

fn compare(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        close(a, b);
    }
}

fn matrix(actual: &[Vec<f64>], expected: &[Vec<f64>]) {
    assert_eq!(actual.len(), expected.len());
    for (a, b) in actual.iter().zip(expected) {
        compare(a, b);
    }
}

fn shares(actual: &[Vec<Option<f64>>], expected: &[Vec<f64>]) {
    assert_eq!(actual.len(), expected.len());
    for (row, reference) in actual.iter().zip(expected) {
        assert_eq!(row.len(), reference.len());
        for (a, &b) in row.iter().zip(reference) {
            close(a.unwrap(), b);
        }
    }
}

fn check_study(case: &Study) -> Result<()> {
    let fit = projections(&case.spec)?;
    assert_eq!(fit.responses.len(), case.spec.horizons.len());
    for (i, response) in fit.responses.iter().enumerate() {
        assert_eq!(response.horizon, case.spec.horizons[i]);
        assert_eq!(response.rows, case.rows[i], "{}", case.id);
        assert_eq!(response.weak_instrument, case.id == "weak");
        assert_eq!(
            response.unavailable.is_some(),
            case.id == "weak",
            "{} {:?}",
            case.id,
            response.unavailable
        );
        compare(&response.effects, &case.effects[i]);
        if case.id == "weak" {
            assert!(response.pointwise.is_empty());
            assert!(response.std_errors.is_empty());
        } else {
            assert_eq!(response.pointwise.len(), fit.labels.len());
            assert_eq!(response.std_errors.len(), fit.labels.len());
        }
    }
    matrix(&fit.covariance, &case.covariance);
    let first = &fit.responses[0];
    if let Some(p) = &case.probabilities {
        compare(&first.probabilities, p);
    }
    if let Some(z) = &case.instruments {
        matrix(&first.instruments, z);
    }
    if let Some(mask) = &case.ar_accepted {
        assert_eq!(&first.ar_accepted, mask);
    }
    if let Some(w) = case.first_stage_wald {
        close(first.first_stage_wald.unwrap(), w);
    }
    if let Some(j) = case.hansen {
        close(fit.hansen_j.unwrap(), j);
        assert_eq!(fit.hansen_df, Some(2));
    }
    if case.id == "state" {
        assert_eq!(fit.labels, ["low", "high"]);
    }
    Ok(())
}

fn check_structural(case: &Structural) -> Result<()> {
    let fit = structural_projection(&case.spec)?;
    assert_eq!(fit.recursive, case.spec.shocks.is_none());
    assert_eq!(fit.names, case.spec.names);
    matrix(&fit.shocks, &case.shocks);
    assert_eq!(fit.impulses.len(), 3);
    for (h, point) in fit.impulses.iter().enumerate() {
        assert_eq!(point.horizon, h);
        assert_eq!(point.unavailable, None);
        matrix(&point.response, &case.response[h]);
        matrix(&point.std_errors, &case.errors[h]);
        shares(&point.fevd, &case.fevd[h]);
        shares(&point.corrected_fevd, &case.corrected[h]);
        compare(fit.forecasts[h].as_ref().unwrap(), &case.forecasts[h]);
        compare(
            fit.scenario_forecasts[h].as_ref().unwrap(),
            &case.scenario[h],
        );
    }
    assert_eq!(fit.history.len(), case.history.len());
    for (actual, expected) in fit.history.iter().zip(&case.history) {
        matrix(actual, expected);
    }
    matrix(&fit.remainder, &case.remainder);
    Ok(())
}

#[test]
fn separate_regressions_joint_moments_and_structural_paths_match_r()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let suite = load_suite_from_str::<Case>(include_str!("../../../data/econ/projections.json"))?;
    assert_eq!(suite.cases.len(), 12);
    for case in suite.cases {
        match case {
            Case::Study(study) => check_study(&study)?,
            Case::Structural(system) => check_structural(&system)?,
        }
    }
    Ok(())
}
