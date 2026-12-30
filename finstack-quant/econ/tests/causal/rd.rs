//! Sharp and fuzzy local-linear RD, including bias estimation and inference.

use finstack_quant_econ::{RdSpec, rd};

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
