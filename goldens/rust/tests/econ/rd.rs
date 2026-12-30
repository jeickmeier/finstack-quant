//! Sharp and fuzzy local-linear RD, including bias estimation and inference.

use finstack_quant_econ::{RdFit, RdSpec, rd};

fn close(actual: f64, reference: f64) {
    assert!(
        (actual - reference).abs() < 1e-10 + 1e-8 * reference.abs(),
        "actual={actual}, reference={reference}"
    );
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    score: Vec<f64>,
    outcome: Vec<f64>,
    treatment: Vec<f64>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    id: String,
    spec: RdSpec,
    fuzzy: bool,
    outcome_jump: f64,
    treatment_jump: Option<f64>,
    treatment_std_error: Option<f64>,
    weak_treatment: bool,
    estimate: f64,
    std_error: f64,
    bias_corrected: f64,
    robust_std_error: f64,
    ci: [f64; 2],
    robust_ci: [f64; 2],
}

fn fixture() -> (Sample, Vec<Reference>) {
    let suite = finstack_quant_test_utils::golden::load_suite_from_str::<Reference>(include_str!(
        "../../../data/econ/rd.json"
    ))
    .unwrap();
    assert_eq!(suite.cases.len(), 6);
    let extra = &suite.meta.extra;
    assert_eq!(extra["abs_tolerance"].as_f64(), Some(1e-10));
    assert_eq!(extra["rel_tolerance"].as_f64(), Some(1e-8));
    assert_eq!(extra["kernel"], "triangular");
    assert_eq!(extra["vce"], "hc0");
    assert_eq!(extra["p"], 1);
    assert_eq!(extra["q"], 2);
    let sample = serde_json::from_value(extra["sample"].clone()).unwrap();
    (sample, suite.cases)
}

// The checked-in R weighted-QR reference and its independent rdrobust check
// are regenerated offline. Rust tests need only the versioned JSON fixture.
fn reference_fit(data: &Sample, cases: &[Reference], id: &str) -> RdFit {
    let expected = cases.iter().find(|case| case.id == id).unwrap();
    let fit = rd(
        &data.score,
        &data.outcome,
        expected.fuzzy.then_some(data.treatment.as_slice()),
        &expected.spec,
    )
    .unwrap();
    close(fit.estimate, expected.estimate);
    close(fit.std_error, expected.std_error);
    close(fit.bias_corrected, expected.bias_corrected);
    close(fit.robust_std_error, expected.robust_std_error);
    close(fit.lower, expected.ci[0]);
    close(fit.upper, expected.ci[1]);
    close(fit.robust_lower, expected.robust_ci[0]);
    close(fit.robust_upper, expected.robust_ci[1]);
    close(fit.outcome_jump, expected.outcome_jump);
    assert_eq!(fit.weak_treatment, expected.weak_treatment);
    if expected.fuzzy {
        close(
            fit.treatment_jump.unwrap(),
            expected.treatment_jump.unwrap(),
        );
        close(
            fit.treatment_std_error.unwrap(),
            expected.treatment_std_error.unwrap(),
        );
    } else {
        assert!(fit.treatment_jump.is_none() && fit.treatment_std_error.is_none());
    }
    fit
}

#[test]
fn wider_pilot_uses_extra_observations_and_excludes_zero_weight_edges() {
    let (data, cases) = fixture();
    let sharp = reference_fit(&data, &cases, "sharp_3.5_4.5");
    assert_eq!(sharp.rows, (3..14).collect::<Vec<_>>());
    assert_eq!(sharp.pilot_rows, (1..16).collect::<Vec<_>>());
    assert_eq!((sharp.pilot_n_left, sharp.pilot_n_right), (7, 8));
    assert_eq!(
        (sharp.pilot_distinct_left, sharp.pilot_distinct_right),
        (7, 8)
    );
    let fuzzy = reference_fit(&data, &cases, "fuzzy_3.5_4.5");
    assert!(!fuzzy.weak_treatment);
}

#[test]
fn narrower_pilot_retains_linear_only_influence_and_flags_weak_first_stage() {
    let (data, cases) = fixture();
    let sharp = reference_fit(&data, &cases, "sharp_4.5_3.5");
    assert_eq!(sharp.rows, (1..16).collect::<Vec<_>>());
    assert_eq!(sharp.pilot_rows, (3..14).collect::<Vec<_>>());
    let fuzzy = reference_fit(&data, &cases, "fuzzy_4.5_3.5");
    assert!(fuzzy.weak_treatment);
}

#[test]
fn equal_bandwidths_keep_inference_and_original_row_ids_after_permutation() {
    let (mut data, cases) = fixture();
    for column in [&mut data.score, &mut data.outcome, &mut data.treatment] {
        *column = (0..column.len())
            .map(|i| column[i * 7 % column.len()])
            .collect();
    }
    let sharp = reference_fit(&data, &cases, "sharp_4_4");
    let indices: Vec<_> = (0..data.score.len())
        .filter(|&i| data.score[i].abs() < 4.0)
        .collect();
    assert_eq!(sharp.rows, indices);
    assert_eq!(sharp.pilot_rows, indices);
    let fuzzy = reference_fit(&data, &cases, "fuzzy_4_4");
    assert_eq!(fuzzy.rows, indices);
}
