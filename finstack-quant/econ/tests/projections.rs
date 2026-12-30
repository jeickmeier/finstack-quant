//! Dated horizon samples and independent R projection systems.
use finstack_quant_core::Result;
use finstack_quant_econ::{
    ProjectionInference, ProjectionMethod, ProjectionRow, ProjectionStudySpec,
    StructuralProjectionSpec, projections, structural_projection,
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
    let suite = load_suite_from_str::<Case>(include_str!("golden/projections.json"))?;
    assert_eq!(suite.cases.len(), 12);
    for case in suite.cases {
        match case {
            Case::Study(study) => check_study(&study)?,
            Case::Structural(system) => check_structural(&system)?,
        }
    }
    Ok(())
}

fn simple() -> ProjectionStudySpec {
    ProjectionStudySpec {
        rows: [
            (0, 2., 0.),
            (1, 4., 1.),
            (2, 3., 0.),
            (3, 5., 1.),
            (4, 4., 0.),
            (5, 7., 1.),
        ]
        .into_iter()
        .map(|(period, outcome, shock)| ProjectionRow {
            period,
            outcome,
            shock,
            controls: vec![],
            state: None,
            instrument: None,
        })
        .collect(),
        entities: None,
        horizons: vec![0, 1],
        lags: 0,
        cumulative: false,
        method: ProjectionMethod::Linear,
        inference: ProjectionInference::White,
        level: 0.95,
    }
}

#[test]
fn missing_calendar_paths_retain_position_and_never_bridge_a_gap() -> Result<()> {
    let mut spec = simple();
    spec.rows[5].period = 6;
    spec.horizons = vec![1, 5, 9, 0];
    spec.cumulative = true;
    let fit = projections(&spec)?;
    assert_eq!(fit.responses[0].rows, [0, 1, 2, 3]);
    compare(&fit.responses[0].effects, &[1.]);
    for response in &fit.responses[1..3] {
        assert!(response.rows.is_empty());
        assert!(response.effects.is_empty());
        assert!(response.unavailable.is_some());
    }
    compare(&fit.responses[3].effects, &[2.333333333333333]);
    assert_eq!(fit.responses[3].covariance_offset, Some(1));
    Ok(())
}

#[test]
fn malformed_settings_and_unidentified_controls_fail() {
    let mut spec = simple();
    spec.horizons = vec![0, 0];
    assert!(projections(&spec).is_err());
    spec.horizons = vec![0, 1];
    spec.inference = ProjectionInference::DriscollKraay { bandwidth: 1 };
    assert!(projections(&spec).is_err());
    spec.inference = ProjectionInference::White;
    for method in [
        ProjectionMethod::Iv { grid: vec![0., 1.] },
        ProjectionMethod::Smooth {
            knots: vec![0.],
            penalty: 1.,
        },
        ProjectionMethod::Smooth {
            knots: vec![],
            penalty: 0.,
        },
        ProjectionMethod::Logistic {
            states: vec![0.; 6],
            midpoint: 0.,
            slope: 0.,
        },
        ProjectionMethod::JointGmm {
            instruments: vec![vec![0.]; 2],
        },
        ProjectionMethod::Propensity {
            probabilities: Some(vec![0.; 6]),
            augmented: false,
        },
    ] {
        spec.method = method;
        assert!(projections(&spec).is_err());
    }
    spec.method = ProjectionMethod::JointGmm {
        instruments: vec![vec![1., 1.]; 6],
    };
    assert!(projections(&spec).is_err());
    spec.method = ProjectionMethod::Linear;
    spec.lags = usize::MAX;
    assert!(projections(&spec).is_err());
}

#[test]
fn unsupported_structural_horizons_and_rejected_paths() -> Result<()> {
    let mut spec = StructuralProjectionSpec {
        data: vec![
            vec![1.],
            vec![3.],
            vec![2.],
            vec![4.],
            vec![3.],
            vec![5.],
            vec![2.],
            vec![7.],
            vec![1.],
        ],
        names: vec!["output".into()],
        lags: 1,
        max_horizon: 9,
        bandwidth: 0,
        level: 0.95,
        shocks: None,
        scenario: None,
    };
    let fit = structural_projection(&spec)?;
    assert_eq!(fit.impulses.len(), 10);
    compare(fit.forecasts[0].as_ref().unwrap(), &[4.855_072_463_768_114]);
    assert!(fit.forecasts[9].is_none());
    assert!(fit.impulses[9].unavailable.is_some());
    spec.scenario = Some(vec![vec![1.]]);
    assert!(structural_projection(&spec).is_err());
    spec.scenario = None;
    spec.shocks = Some(vec![vec![1.]; 7]);
    assert!(structural_projection(&spec).is_err());
    spec.shocks = Some(vec![
        vec![0.],
        vec![0.],
        vec![0.],
        vec![0.],
        vec![0.],
        vec![0.],
        vec![0.],
        vec![1.],
    ]);
    let observed = structural_projection(&spec)?;
    let impact = &observed.impulses[0];
    close(impact.fevd[0][0].unwrap(), 0.0009707338899885543);
    assert_eq!(impact.corrected_fevd[0][0], None);
    assert!(impact.fevd_unavailable[0][0].is_some());
    spec.shocks = None;
    spec.max_horizon = usize::MAX;
    assert!(structural_projection(&spec).is_err());
    Ok(())
}

#[test]
fn zero_first_stage_keeps_the_reduced_form_confidence_set() -> Result<()> {
    let mut spec = simple();
    spec.horizons = vec![0];
    spec.method = ProjectionMethod::Iv {
        grid: vec![-2., 0., 2.],
    };
    for (row, instrument) in spec.rows.iter_mut().zip([-1., 1., 0., 0., 1., -1.]) {
        row.instrument = Some(instrument);
    }
    let result = projections(&spec)?;
    let fit = &result.responses[0];
    assert!(fit.weak_instrument);
    assert!(fit.unavailable.is_some());
    assert!(fit.effects.is_empty());
    assert!(fit.std_errors.is_empty());
    assert_eq!(fit.ar_accepted, [true, true, true]);
    assert_eq!(fit.ar_set.len(), 1);
    let set = &fit.ar_set[0];
    assert!(set.lower_truncated && set.upper_truncated);
    close(set.lower.unwrap(), -2.);
    close(set.upper.unwrap(), 2.);
    Ok(())
}

#[test]
fn excessive_instruments_are_rejected_before_stack_construction() {
    let mut spec = simple();
    spec.method = ProjectionMethod::JointGmm {
        instruments: vec![vec![1.; 6]; 6],
    };
    assert!(projections(&spec).is_err());
}
