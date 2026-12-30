//! Multiple testing checks preserve the input hypothesis order, joint resampling support
//! and tail counts for ties. Invalid callbacks must fail the whole family.

use finstack_quant_core::{Error, Result, math::summation::neumaier_sum};
use finstack_quant_econ::{
    Alternative, JointMetricSpec, MetricValues, PValueAdjustment, adjust_p_values,
    joint_metric_test,
};
use std::collections::BTreeMap;

fn close(got: f64, expected: f64) {
    assert!((got - expected).abs() < 1e-13, "{got} versus {expected}");
}

fn settings() -> JointMetricSpec {
    serde_json::from_str(
        r#"{"names":["x"],"seed":42,"block_length":2,"replications":9,"level":0.75}"#,
    )
    .unwrap()
}

const A: [f64; 5] = [0., 1., 2., 3., 4.];

#[test]
fn adjustments_match_r_in_input_order_with_ties() {
    // R 4.6.1 stats::p.adjust(p, method) using holm, bonferroni, BH and BY.
    let p = [0.19, 0.01, 0.9, 0.05, 0.01];
    for (method, expected) in [
        (PValueAdjustment::Holm, [0.38, 0.05, 0.9, 0.15, 0.05]),
        (PValueAdjustment::Bonferroni, [0.95, 0.05, 1., 0.25, 0.05]),
        (
            PValueAdjustment::BenjaminiHochberg,
            [0.2375, 0.025, 0.9, 0.08333333333333333, 0.025],
        ),
        (
            PValueAdjustment::BenjaminiYekutieli,
            [
                0.5422916666666666,
                0.05708333333333333,
                1.,
                0.19027777777777777,
                0.05708333333333333,
            ],
        ),
    ] {
        let got = adjust_p_values(&p, method).unwrap();
        assert_eq!(got.len(), expected.len());
        for (&actual, reference) in got.iter().zip(expected) {
            close(actual, reference);
        }
    }
    for invalid in [&[][..], &[-0.1], &[1.1], &[f64::NAN]] {
        assert!(adjust_p_values(invalid, PValueAdjustment::Holm).is_err());
    }
    assert!(adjust_p_values(&p, PValueAdjustment::RomanoWolf).is_err());
}

#[test]
fn joint_stepdown_matches_numpy_and_r() {
    // PCG stream zero, seed 42. Nine resampled column sums are
    // A = 7,9,11,16,8,8,5,13,3
    // B = 15,19,27,17,24,14,18,14,10
    // C = 20,21,16,14,19,16,16,17,21.
    // R 4.6.1 cov(cbind(A,B,C)) and NumPy std(axis=0, ddof=1).
    // NumPy maxima of absolute centered z-scores over the unrejected
    // columns meet the ordered observed thresholds 1, 3 and 5 times.
    let data = [0., 5., 3., 1., 0., 5., 2., 9., 4., 3., 1., 3., 4., 3., 2.];
    let mut spec = JointMetricSpec {
        names: vec!["x".into(), "y".into(), "z".into()],
        null_values: BTreeMap::from([("c".into(), 15.), ("b".into(), 11.), ("a".into(), 3.)]),
        ..settings()
    };
    let sums = |rows: &[f64]| -> Result<MetricValues> {
        let values = ["a", "b", "c"]
            .into_iter()
            .enumerate()
            .map(|(j, k)| {
                Ok((
                    k.to_string(),
                    neumaier_sum(rows.iter().skip(j).step_by(3).copied())?,
                ))
            })
            .collect::<Result<_>>()?;
        Ok(MetricValues::Named(values))
    };
    let result = joint_metric_test(&data, sums, &spec).unwrap();
    let matrix = [
        [15.86111111111111, 5.819444444444445, -6.152777777777779],
        [5.819444444444445, 27.777777777777775, -2.9861111111111116],
        [-6.152777777777779, -2.9861111111111116, 6.444444444444443],
    ];
    let lower = [3.1991912245674774, 9.0, 12.665025951634775];
    let upper = [16.80080877543252, 27.0, 21.334974048365225];
    assert_eq!(result.metrics.len(), 3);
    assert_eq!(result.covariance.len(), 3);
    for (i, item) in result.metrics.iter().enumerate() {
        for (j, &got) in result.covariance[i].iter().enumerate() {
            close(got, matrix[i][j]);
        }
        assert_eq!(item.name, ["a", "b", "c"][i]);
        assert_eq!(item.estimate, [10., 18., 17.][i]);
        close(item.p_value, [0.2, 0.3, 0.6][i]);
        close(item.adjusted_p_value, [0.2, 0.4, 0.6][i]);
        close(
            item.std_error,
            [3.982601048449507, 5.270462766947299, 2.5385910352879693][i],
        );
        close(item.simultaneous_lower.unwrap(), lower[i]);
        close(item.simultaneous_upper.unwrap(), upper[i]);
        assert!(item.simultaneous_upper.unwrap() >= item.upper.unwrap());
    }
    spec.adjustment = PValueAdjustment::Holm;
    let holm = joint_metric_test(&data, sums, &spec).unwrap();
    for item in holm.metrics {
        close(item.adjusted_p_value, 0.6);
    }
}

#[test]
fn scalar_tail_inversion_matches_hand_counted_draws() {
    // Errors from the original sum of 10 are -3,-1,1,6,-2,-2,-5,3,-7.
    for (alternative, null, p, lower, upper) in [
        (Alternative::TwoSided, 7., 0.6, Some(4.), Some(16.)),
        (Alternative::Greater, 7., 0.3, Some(7.), None),
        (Alternative::Less, 13., 0.4, None, Some(15.)),
    ] {
        let spec = JointMetricSpec {
            alternative,
            null_values: BTreeMap::from([("value".into(), null)]),
            ..settings()
        };
        let result = joint_metric_test(
            &A,
            |x| Ok(MetricValues::Scalar(neumaier_sum(x.iter().copied())?)),
            &spec,
        )
        .unwrap();
        let test = &result.metrics[0];
        assert_eq!(test.name, "value");
        assert_eq!(test.p_value, p);
        assert_eq!(test.adjusted_p_value, p);
        assert_eq!((test.lower, test.upper), (lower, upper));
        assert_eq!(
            (test.simultaneous_lower, test.simultaneous_upper),
            (lower, upper)
        );
    }
}

#[test]
fn duplicate_strategies_keep_joint_support_and_equal_p_values() {
    let settings = JointMetricSpec {
        names: vec!["long".into(), "short".into()],
        ..settings()
    };
    // The independently supplied strategy observations are exact opposites.
    let rows = [0., 0., 1., -1., 2., -2., 3., -3., 4., -4.];
    let fit = joint_metric_test(
        &rows,
        |x| {
            for row in x.as_chunks::<2>().0 {
                assert!(rows.as_chunks::<2>().0.iter().any(|entry| entry == row));
            }
            Ok(MetricValues::Named(BTreeMap::from([
                ("long".into(), neumaier_sum(x.iter().step_by(2).copied())?),
                (
                    "short".into(),
                    neumaier_sum(x.iter().skip(1).step_by(2).copied())?,
                ),
            ])))
        },
        &settings,
    )
    .unwrap();
    assert_eq!(fit.metrics.len(), 2);
    for item in &fit.metrics {
        close(item.p_value, 0.1);
        close(item.adjusted_p_value, 0.1);
    }
    close(fit.covariance[0][0], 15.86111111111111);
    close(fit.covariance[0][1], -15.86111111111111);
}

#[test]
fn changing_names_and_partial_nulls_reject_the_whole_family() {
    let named = |name: &str| {
        MetricValues::Named(BTreeMap::from([
            ("base".into(), 1.),
            (name.to_string(), 2.),
        ]))
    };
    let mut calls = 0;
    let changed = joint_metric_test(
        &A,
        |_| {
            calls += 1;
            Ok(named(if calls == 1 { "first" } else { "second" }))
        },
        &settings(),
    );
    assert!(changed.is_err());
    assert_eq!(calls, 2);
    let mut spec = settings();
    spec.null_values.insert("base".to_string(), 0.);
    let mut calls = 0;
    let partial = joint_metric_test(
        &A,
        |_| {
            calls += 1;
            Ok(named("first"))
        },
        &spec,
    );
    assert!(partial.is_err());
    assert_eq!(calls, 1);
}

#[test]
fn invalid_shapes_settings_and_bad_callbacks_stop_the_test() {
    let sum = |x: &[f64]| Ok(MetricValues::Scalar(neumaier_sum(x.iter().copied())?));
    for invalid in [
        JointMetricSpec {
            names: vec![],
            ..settings()
        },
        JointMetricSpec {
            names: vec!["a".into(), "b".into()],
            ..settings()
        },
        JointMetricSpec {
            null_values: BTreeMap::from([("other".into(), 1.)]),
            ..settings()
        },
        JointMetricSpec {
            block_length: 3,
            ..settings()
        },
        JointMetricSpec {
            replications: usize::MAX,
            ..settings()
        },
        JointMetricSpec {
            level: 0.91,
            ..settings()
        },
    ] {
        assert!(joint_metric_test(&A, sum, &invalid).is_err());
    }
    assert!(joint_metric_test(&[f64::NAN; 5], sum, &settings()).is_err());
    assert!(joint_metric_test(&[1.; 5], sum, &settings()).is_err());
    for outcome in [
        Ok(MetricValues::Scalar(f64::NAN)),
        Ok(MetricValues::Named(BTreeMap::new())),
        Ok(MetricValues::Named(BTreeMap::from([("value".into(), 1.)]))),
        Err(Error::Validation("stopped".into())),
    ] {
        let mut calls = 0;
        let mut result = Some(outcome);
        let failure = joint_metric_test(
            &A,
            |x| {
                calls += 1;
                if calls == 2 {
                    result.take().unwrap()
                } else {
                    sum(x)
                }
            },
            &settings(),
        );
        assert!(failure.is_err());
        assert_eq!(calls, 2);
    }
}

#[test]
fn adjust_p_values_normalizes_negative_zero() {
    for method in [
        PValueAdjustment::Bonferroni,
        PValueAdjustment::Holm,
        PValueAdjustment::BenjaminiHochberg,
        PValueAdjustment::BenjaminiYekutieli,
    ] {
        let adjusted = adjust_p_values(&[-0.0, 0.5], method).unwrap();
        assert_eq!(adjusted[0].to_bits(), 0.0_f64.to_bits(), "{method:?}");
        assert!(adjusted[1] >= 0.5, "{method:?}: {}", adjusted[1]);
    }
}
