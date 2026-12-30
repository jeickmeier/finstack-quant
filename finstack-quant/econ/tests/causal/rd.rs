//! Sharp and fuzzy local-linear RD, including bias estimation and inference.

use finstack_quant_econ::{RdFit, RdSpec, rd};

fn spec(h: f64, b: f64) -> RdSpec {
    RdSpec {
        cutoff: 0.0,
        bandwidth: h,
        bias_bandwidth: b,
        level: 0.95,
    }
}

fn close(actual: f64, reference: f64) {
    assert!(
        (actual - reference).abs() < 1e-10 + 1e-8 * reference.abs(),
        "actual={actual}, reference={reference}"
    );
}

fn repeated() -> (Vec<f64>, Vec<f64>) {
    let mut score = Vec::new();
    let mut receipt = Vec::new();
    for x in -4..=4 {
        for j in 0..4 {
            score.push(f64::from(x));
            receipt.push(f64::from(j < if x < 0 { 1 } else { 3 }));
        }
    }
    (score, receipt)
}

#[test]
fn sharp_discontinuity_matches_cutoff_ties_and_side_counts() {
    let (x, _) = repeated();
    let y: Vec<_> = x
        .iter()
        .map(|s| 1.0 + 2.0 * s + 5.0 * f64::from(*s >= 0.0))
        .collect();
    let fit = rd(&x, &y, None, &spec(5.0, 5.0)).unwrap();
    assert_eq!((fit.n_left, fit.n_right), (16, 20));
    assert_eq!((fit.distinct_left, fit.distinct_right), (4, 5));
    assert_eq!(fit.rows, (0..36).collect::<Vec<_>>());
    assert_eq!(fit.pilot_rows, fit.rows);
    assert_eq!(fit.treatment_jump, None);
    assert_eq!(fit.treatment_std_error, None);
    assert!(!fit.weak_treatment);
    close(fit.estimate, 5.0);
    close(fit.bias_corrected, 5.0);
    close(fit.std_error, 0.0);
    close(fit.robust_std_error, 0.0);
}

#[test]
fn fuzzy_covariance_cancels_shared_noise_and_allows_constant_receipt_on_one_side() {
    let (x, mut d) = repeated();
    for (expected_jump, outcome_jump) in [(0.5, 2.), (0.75, 3.)] {
        let y: Vec<_> = x
            .iter()
            .zip(&d)
            .map(|(s, t)| 1.0 + 2.0 * s + 4.0 * t)
            .collect();
        let fit = rd(&x, &y, Some(&d), &spec(5.0, 5.0)).unwrap();
        close(fit.treatment_jump.unwrap(), expected_jump);
        close(fit.outcome_jump, outcome_jump);
        assert!(fit.treatment_std_error.unwrap() > 0.0);
        close(fit.estimate, 4.0);
        close(fit.bias_corrected, 4.0);
        // Ignoring the outcome/treatment covariance would give a positive SE.
        close(fit.std_error, 0.0);
        close(fit.robust_std_error, 0.0);
        d[..16].fill(0.0);
    }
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
        "../golden/rd.json"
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

#[test]
fn quadratic_bias_correction_recovers_the_jump_under_score_relabelling() {
    let (x, _) = repeated();
    let score: Vec<_> = x.iter().map(|s| 100.0 + 2.0 * s).collect();
    let y: Vec<_> = x
        .iter()
        .map(|s| if *s < 0.0 { s * s } else { 2.0 - s * s })
        .collect();
    let fit = rd(
        &score,
        &y,
        None,
        &RdSpec {
            cutoff: 100.0,
            ..spec(9.0, 10.0)
        },
    )
    .unwrap();
    assert!((fit.estimate - 2.0).abs() > 0.5);
    close(fit.bias_corrected, 2.0);
    close(fit.robust_std_error, 0.0);
}

#[test]
fn reject_no_jump_insufficient_support_and_out_of_range_results() {
    let (x, _) = repeated();
    let flat: Vec<_> = (0..x.len()).map(|i| f64::from(i % 2 == 0)).collect();
    let settings = spec(5.0, 5.0);
    for d in [flat, vec![0.0; x.len()], vec![1.0; x.len()]] {
        assert!(rd(&x, &x, Some(&d), &settings).is_err());
    }
    assert!(rd(&x, &x, None, &spec(2.0, 5.0)).is_err());
    assert!(rd(&x, &x, None, &spec(5.0, 3.0)).is_err());
    let extreme: Vec<_> = x
        .iter()
        .map(|s| if *s < 0.0 { -f64::MAX } else { f64::MAX })
        .collect();
    assert!(rd(&x, &extreme, None, &settings).is_err());
}

#[test]
fn reject_invalid_rows_even_outside_the_largest_window() {
    let x = [
        -4.5, -4.0, -3.5, -2.9, -2.0, -1.5, -1.0, -0.3, 0.0, 0.2, 0.8, 1.4, 1.9, 2.8, 3.5, 4.0, 4.5,
    ];
    let y = [
        -3.0, -2.2, -1.9, -0.2, -1.2, 0.6, 0.2, 1.4, 4.0, 4.3, 3.9, 5.8, 5.0, 7.3, 7.0, 8.9, 9.0,
    ];
    let d = [
        0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 0.0, 1.0,
    ];
    let settings = spec(3.5, 4.5);
    assert!(rd(&x, &y[1..], None, &settings).is_err());
    assert!(rd(&x, &y, Some(&d[1..]), &settings).is_err());
    let mut invalid = d;
    invalid[0] = f64::NAN;
    assert!(rd(&x, &y, Some(&invalid), &settings).is_err());
    assert!(rd(&x, &invalid, None, &settings).is_err());
    assert!(rd(&invalid, &y, None, &settings).is_err());
    for h in [0.0, -1.0, f64::INFINITY, f64::NAN] {
        assert!(rd(&x, &y, None, &spec(h, 4.5)).is_err());
        assert!(rd(&x, &y, None, &spec(4.5, h)).is_err());
    }
    assert!(
        rd(
            &x,
            &y,
            None,
            &RdSpec {
                level: 1.0,
                ..settings
            }
        )
        .is_err()
    );
    assert!(
        rd(
            &x,
            &y,
            None,
            &RdSpec {
                cutoff: f64::NAN,
                ..settings
            }
        )
        .is_err()
    );
}
