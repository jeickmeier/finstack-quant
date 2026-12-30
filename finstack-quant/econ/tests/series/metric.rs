//! Metric bootstrap checks use centered draws and synchronized blocks for paired samples.
//! An undefined draw must fail the run without resampling.

use finstack_quant_core::{
    Error,
    math::{
        stats::{mean, std_dev},
        summation::neumaier_sum,
    },
};
use finstack_quant_econ::{MetricSpec, metric_test};

const A: [f64; 5] = [0., 1., 2., 3., 4.];

fn spec() -> MetricSpec {
    MetricSpec {
        seed: 42,
        block_length: 2,
        replications: 9,
        level: 0.75,
        null_value: 7.0,
    }
}

#[test]
fn single_series_uses_centered_draws_and_includes_null_distance_ties() {
    // Circular blocks from seed 42 give sums 7, 9, 11, 16, 8, 8, 5, 13, 3.
    // Sorted absolute distances from 10 are 1, 1, 2, 2, 3, 3, 5, 6, 7.
    // Five reach |10 - 7|. Rank ceil(0.75 * 10) = 8 gives radius 6.
    let fit = metric_test(&A, None, |x| neumaier_sum(x.iter().copied()), &spec()).unwrap();
    assert_eq!(fit.n_obs, 5);
    assert_eq!(fit.estimate_a, 10.);
    assert_eq!(fit.estimate_b, None);
    assert_eq!(fit.estimate, 10.);
    assert_eq!(fit.null_value, 7.);
    assert_eq!(fit.p_value, 0.6);
    assert_eq!((fit.lower, fit.upper), (4., 16.));
    assert!((fit.std_error - 3.982601048449507).abs() < 1e-13);
}

#[test]
fn symmetric_tail_counts_survive_conversion_to_decimal_returns() {
    let test = |unit| {
        let settings = MetricSpec {
            null_value: 2.0 * unit,
            block_length: 1,
            replications: 999,
            ..spec()
        };
        metric_test(
            &[unit, 2.0 * unit],
            None,
            |x| mean(x)?.ok_or_else(|| Error::Validation("empty sample".into())),
            &settings,
        )
        .unwrap()
    };
    let percent = test(1.0);
    assert_eq!(percent.p_value, test(0.01).p_value);
    assert_eq!(percent.p_value, test(1e-20).p_value);
}

#[test]
fn paired_volatility_uses_synchronized_circular_blocks_and_truncates_last_block() {
    let b = [0., 2., 4., 6., 8.];
    let spec: MetricSpec = serde_json::from_str(r#"{"seed":42,"block_length":2}"#).unwrap();
    let volatility = |x: &[f64]| {
        std_dev(x)?.ok_or_else(|| Error::Validation("volatility requires two rows".into()))
    };
    let mut samples = Vec::new();
    let fit = metric_test(
        &A,
        Some(&b),
        |x| {
            samples.push(x.to_vec());
            volatility(x)
        },
        &spec,
    )
    .unwrap();
    assert_eq!(
        (fit.replications, fit.level, fit.null_value),
        (999, 0.95, 0.)
    );
    assert_eq!((fit.seed, fit.block_length), (42, 2));
    assert_eq!(samples.len(), 2000);
    assert_eq!(samples[0], A);
    assert_eq!(samples[6], [2., 3., 4., 0., 2.]);
    for pair in samples.as_chunks::<2>().0 {
        assert_eq!((pair[0].len(), pair[1].len()), (5, 5));
        assert!(
            pair[0]
                .iter()
                .zip(&pair[1])
                .all(|(x, y)| A.iter().zip(&b).any(|pair| pair == (x, y)))
        );
    }
    assert!((fit.estimate_a - 1.5811388300841898).abs() < 1e-14);
    assert!((fit.estimate_b.unwrap() - 3.1622776601683795).abs() < 1e-14);
    assert!((fit.estimate + 1.5811388300841898).abs() < 1e-14);
    assert_eq!(fit, metric_test(&A, Some(&b), volatility, &spec).unwrap());
}

#[test]
fn rejects_invalid_samples_settings_and_degenerate_draws() {
    let sum = |x: &[f64]| neumaier_sum(x.iter().copied());
    assert!(metric_test(&[], None, sum, &spec()).is_err());
    assert!(metric_test(&A, Some(&A[1..]), sum, &spec()).is_err());
    assert!(metric_test(&A, Some(&[f64::NAN; 5]), sum, &spec()).is_err());
    assert!(metric_test(&A, Some(&A), sum, &spec()).is_err());
    for invalid in [
        MetricSpec {
            block_length: 0,
            ..spec()
        },
        MetricSpec {
            block_length: 3,
            ..spec()
        },
        MetricSpec {
            replications: 1,
            level: 0.5,
            ..spec()
        },
        MetricSpec {
            level: 0.91,
            ..spec()
        },
        MetricSpec {
            null_value: f64::INFINITY,
            ..spec()
        },
    ] {
        assert!(metric_test(&A, None, sum, &invalid).is_err());
    }
}

#[test]
fn undefined_or_failed_draw_aborts_instead_of_resampling() {
    for nonfinite in [true, false] {
        let mut calls = 0;
        let fit = metric_test(
            &A,
            None,
            |x| {
                calls += 1;
                match calls {
                    3 if nonfinite => Ok(f64::NAN),
                    3 => Err(Error::Validation("undefined metric".into())),
                    _ => neumaier_sum(x.iter().copied()),
                }
            },
            &spec(),
        );
        assert!(fit.is_err());
        assert_eq!(calls, 3);
    }
}

#[test]
fn paired_nearly_cancelling_large_components_preserve_precision() {
    let shift = 1.0e14;
    let shifted_a: Vec<f64> = A.iter().map(|&x| shift + 2.0 * x).collect();
    let shifted_b: Vec<f64> = A.iter().map(|&x| shift + x).collect();
    let fit = metric_test(
        &shifted_a,
        Some(&shifted_b),
        |x| Ok(x.iter().sum::<f64>() - 5.0 * shift),
        &spec(),
    )
    .unwrap();
    let reference = metric_test(
        &A.map(|x| 2.0 * x),
        Some(&A),
        |x| Ok(x.iter().sum()),
        &spec(),
    )
    .unwrap();
    assert!((fit.estimate - 10.0).abs() < 1e-10);
    assert_eq!(fit.p_value, reference.p_value);
    assert!((fit.std_error - reference.std_error).abs() < 1e-10);
}
