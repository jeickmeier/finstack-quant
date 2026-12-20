//! Fixed references prepared offline using exact fractions of the binary64
//! inputs. Center each signal (or quotient) by its exact arithmetic mean,
//! divide by exact absolute gross, then round the result once to binary64.
//! The relative tolerance matches the full seed-42 weight controls.

use finstack_quant_core::ErrorKind;
use finstack_quant_features::{CrossSectionalOp, risk_scaled_weights, transform_cross_sectional};

fn check(actual: &[Option<f64>], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&cell, &target) in actual.iter().zip(expected) {
        let x = cell.unwrap();
        if target == 0.0 {
            assert_eq!(x, 0.0);
        } else {
            assert_ne!(x, 0.0);
            assert_eq!(x.is_sign_negative(), target.is_sign_negative());
            assert!(
                (x - target).abs() <= 8e-15 * target.abs(),
                "{x} vs {target}"
            );
        }
    }
}

#[test]
fn ambiguous_coordinates_keep_partition_units_and_exact_zero() {
    // First two partitions are [-1, 2^-55, 1] scaled by 2^500 and 2^-500.
    // The next three span integer grid shifts 74, 75 and 127.
    let keys = [
        "a", "a", "a", "b", "b", "b", "c", "c", "c", "d", "d", "d", "e", "e", "e", "f", "f", "f",
        "g", "g", "g", "g", "g", "h", "h", "h",
    ]
    .map(String::from);
    let x = [
        -3.273390607896142e150,
        9.085484053695086e133,
        3.273390607896142e150,
        -3.054936363499605e-151,
        8.47915172380477e-168,
        3.054936363499605e-151,
        1.,
        5.293955920339377e-23,
        -1.,
        1.,
        2.6469779601696886e-23,
        -1.,
        1.,
        5.877471754111438e-39,
        -1.,
        1.,
        2.0000000000000004,
        3.,
        -3.,
        4e-17,
        4e-17,
        -4e-17,
        3.,
        1.,
        -1.,
        -0.,
    ]
    .map(Some);
    let weights =
        transform_cross_sectional(&x, &keys, CrossSectionalOp::LongShortWeights, None, None)
            .unwrap();
    check(
        &weights,
        &[
            -0.5,
            9.25185853854297e-18,
            0.5,
            -0.5,
            9.25185853854297e-18,
            0.5,
            0.5,
            1.764651973446459e-23,
            -0.5,
            0.5,
            8.823259867232295e-24,
            -0.5,
            0.5,
            1.959157251370479e-39,
            -0.5,
            -0.5,
            1.480297366166875e-16,
            0.49999999999999983,
            -0.5,
            5.3333333333333335e-18,
            5.3333333333333335e-18,
            -8e-18,
            0.5,
            0.5,
            -0.5,
            0.,
        ],
    );
}

#[test]
fn quotient_guard_and_subnormal_alignment_preserve_order() {
    // In the first three pairs each deviation is 63, 64 or 65 epsilon
    // in quotient units. Next, alignment retains a subnormal or loses it.
    // The last two ratios round to one value despite a positive determinant.
    let keys = ["a", "a", "b", "b", "c", "c", "d", "d", "e", "e", "f", "f"].map(String::from);
    let x = [
        0.5,
        0.500000000000028,
        0.5,
        0.5000000000000284,
        0.5,
        0.5000000000000289,
        1.,
        f64::MIN_POSITIVE,
        1.,
        5e-324,
        3.196670515523576e147,
        4.909093465297728e-91,
    ]
    .map(Some);
    let vol = [
        1.,
        1.,
        1.,
        1.,
        1.,
        1.,
        1.,
        1.,
        1.,
        1.,
        3.1966705155235753e147,
        4.909093465297727e-91,
    ]
    .map(Some);
    let actual = risk_scaled_weights(&x, &keys, &vol).unwrap();
    check(
        &actual,
        &[
            -0.5, 0.5, -0.5, 0.5, -0.5, 0.5, 0.5, -0.5, 0.5, -0.5, 0.5, -0.5,
        ],
    );
}

#[test]
fn admission_precedes_missing_filter_and_recovery_errors_identify_the_partition() {
    let keys = ["a", "b", "b", "b"].map(String::from);
    let values = [None, Some(1e300), Some(-1e300), Some(5e-324)];
    let bad = [Some(-1.), Some(1.), Some(1.), Some(2.)];
    let length = risk_scaled_weights(&values, &keys[..3], &bad).unwrap_err();
    assert_eq!(length.kind(), ErrorKind::Validation);
    assert!(length.to_string().contains("time_key has length 3"));
    let negative = risk_scaled_weights(&values, &keys, &bad).unwrap_err();
    assert_eq!(negative.kind(), ErrorKind::Validation);
    assert!(
        negative
            .to_string()
            .contains("volatility must not be negative")
    );
    let underflow =
        risk_scaled_weights(&values, &keys, &[None, Some(1.), Some(1.), Some(2.)]).unwrap_err();
    assert_eq!(underflow.kind(), ErrorKind::Validation);
    assert!(underflow.to_string().contains("row 1"));
    let fresh =
        risk_scaled_weights(&[Some(1.), Some(-1.)], &keys[1..3], &[Some(1.), Some(1.)]).unwrap();
    check(&fresh, &[0.5, -0.5]);
}

#[test]
fn interleaved_groups_clear_reused_rank_and_robust_storage() {
    let keys = ["a", "b", "a", "c", "d", "a", "c", "a", "a"].map(String::from);
    let x = [
        Some(3.),
        Some(6.),
        Some(1.),
        Some(9.),
        None,
        Some(5.),
        Some(7.),
        Some(4.),
        Some(2.),
    ];
    let rank = transform_cross_sectional(&x, &keys, CrossSectionalOp::Rank, None, None).unwrap();
    assert_eq!(
        rank,
        [
            Some(0.5),
            Some(0.),
            Some(0.),
            Some(1.),
            None,
            Some(1.),
            Some(0.),
            Some(0.75),
            Some(0.25)
        ]
    );
    let scores =
        transform_cross_sectional(&x, &keys, CrossSectionalOp::RobustZscore, None, None).unwrap();
    assert_eq!(
        scores,
        [
            Some(0.),
            Some(0.),
            Some(-1.3489795003921634),
            Some(0.6744897501960817),
            None,
            Some(1.3489795003921634),
            Some(-0.6744897501960817),
            Some(0.6744897501960817),
            Some(-0.6744897501960817)
        ]
    );
}

#[test]
fn ordered_scratch_resets_after_an_invalid_input() {
    use finstack_quant_core::math::stats::RankedOrder;
    let mut order = RankedOrder::from_indexed([(4, -0.0), (3, 0.0), (2, -1.0)]).unwrap();
    assert_eq!(order.entries(), &[(2, -1.0), (3, 0.0), (4, 0.0)]);
    assert!(order.refill([(1, 9.0), (2, f64::NAN)]).is_err());
    assert!(order.is_empty());
    order.refill([(8, 3.0)]).unwrap();
    assert_eq!(order.entries(), &[(8, 3.0)]);
}

#[test]
fn prepared_mad_preserves_exact_midpoint_and_final_range_checks() {
    use finstack_quant_core::math::stats::scaled_median_mad_in_place;
    // The mathematical midpoint of 1 and 1 + 2^-51 is 1 + 2^-52.
    let mut values = [1.0000000000000004, 1.0];
    let fitted = scaled_median_mad_in_place(&mut values).unwrap().unwrap();
    assert_eq!(values, [1., 1.0000000000000004]);
    let score = fitted.scorer(0.5).unwrap();
    assert_eq!(score(1.0000000000000002).unwrap(), Some(0.));
    assert_eq!(score(1.).unwrap(), Some(-0.5));
    assert_eq!(score(1.0000000000000004).unwrap(), Some(0.5));
    assert!(score(f64::INFINITY).is_err());
    assert!(fitted.scorer(-0.5).is_err());
    assert!(fitted.scorer(f64::NAN).is_err());

    let mut tiny = [0., 5e-324];
    let extreme = scaled_median_mad_in_place(&mut tiny).unwrap().unwrap();
    let scaled = extreme.scorer(1.).unwrap();
    assert_eq!(scaled(0.).unwrap(), Some(-1.));
    assert_eq!(scaled(5e-324).unwrap(), Some(1.));
    assert!(scaled(1.).is_err());

    let mut large = [-f64::MAX, 0., f64::MAX];
    let spread = scaled_median_mad_in_place(&mut large).unwrap().unwrap();
    assert!(spread.scorer(1.).unwrap()(5e-324).is_err());
}

#[test]
fn even_hampel_targets_the_original_current_row() {
    use finstack_quant_features::{TimeSeriesOp, transform_timeseries};
    // Sorted window [-3,-1,1,3] has median 0 and MAD 2. With threshold
    // 1, the window-ending 3 exceeds the band 2.965204437011204.
    let actual = transform_timeseries(
        &[Some(3.), Some(-3.), Some(1.), Some(-1.)],
        &["A"; 4].map(String::from),
        &["4", "1", "3", "2"].map(String::from),
        TimeSeriesOp::HampelFilter,
        Some(&serde_json::json!({"window":4,"threshold":1})),
    )
    .unwrap();
    assert_eq!(actual, [Some(0.), None, None, None]);
}
