//! FEATURES-017/018. All amounts are fractions of gross exposure.
use finstack_quant_core::ErrorKind;
use finstack_quant_features::{CrossSectionalOp, risk_scaled_weights, transform_cross_sectional};
use serde_json::json;

#[test]
fn a_single_short_funds_a_large_nearly_flat_long_book() {
    // One short carries -1/2, split equally on the other side across
    // 9,999 identical longs. The nearest binary64 to 1/19,998 is below.
    // Two rounded divisions and a compensated gross allow four ulps per row.
    let mut values = vec![Some(1.0); 10_000];
    values[0] = Some(0.0);
    let keys = vec!["day".into(); values.len()];
    let weights = transform_cross_sectional(
        &values,
        &keys,
        CrossSectionalOp::LongShortWeights,
        None,
        None,
    )
    .unwrap();
    assert_eq!(weights.len(), 10_000);
    assert!((weights[0].unwrap() + 0.5).abs() <= 4.440892098500626e-16);
    for w in &weights[1..] {
        assert!((w.unwrap() - 5.000500050005001e-5).abs() <= 2.710505431213761e-20);
    }
}

#[test]
fn division_roundoff_does_not_shift_nearly_equal_risk_signals() {
    // Offline Python fractions.Fraction on the binary64 inputs. Common
    // denominator 3 cancels. After removing the level, the observations in
    // units of 2^-52 are 0, 4504, 13511. Centered integer numerators are
    // -18015, -4503, 22518. Absolute error 1e-15 allows centering, division
    // residuals, compensated gross and normalization in unit-gross units.
    let weights = risk_scaled_weights(
        &[Some(1.0), Some(1.000000000001), Some(2.000000000006)],
        &["day".into(), "day".into(), "day".into()],
        &[Some(3.0), Some(3.0), Some(6.0)],
    )
    .unwrap();
    assert_eq!(weights.len(), 3);
    for (w, reference) in weights
        .iter()
        .zip([-0.4000133226751932, -0.09998667732480682, 0.5])
    {
        assert!((w.unwrap() - reference).abs() <= 1e-15);
    }
}

#[test]
fn tiny_positions_keep_their_sign_and_absorb_the_uncapped_exposure() {
    // The two groups are both centered at zero. Outer names exhaust
    // 3/8 per side. The remaining 1/8 goes to the sole tail name in
    // group a and in a 3:1 ratio in group b. Every target is dyadic.
    let values = [
        Some(-f64::MAX),
        Some(-5e-324),
        Some(5e-324),
        Some(f64::MAX),
        Some(-1000.),
        Some(-3.),
        Some(-1.),
        Some(0.),
        Some(1.),
        Some(3.),
        Some(1000.),
        None,
    ];
    let groups = ["a", "a", "a", "a", "b", "b", "b", "b", "b", "b", "b", "b"].map(String::from);
    let result = transform_cross_sectional(
        &values,
        &vec!["day".into(); values.len()],
        CrossSectionalOp::CapWeights,
        Some(&json!({"max_abs":0.375})),
        Some(&groups),
    )
    .unwrap();
    assert_eq!(
        result,
        [
            Some(-0.375),
            Some(-0.125),
            Some(0.125),
            Some(0.375),
            Some(-0.375),
            Some(-0.09375),
            Some(-0.03125),
            Some(0.),
            Some(0.03125),
            Some(0.09375),
            Some(0.375),
            None,
        ]
    );
}

#[test]
fn a_positive_budget_smaller_than_one_ulp_of_half_survives_the_last_cap() {
    // The cap is binary64 6004799503160661 / 2^55. Three capped names
    // leave exactly 2^-55 for the last eligible name on each side.
    let values = [-9., -3., -1., -1e-40, 1e-40, 1., 3., 9.].map(Some);
    let result = transform_cross_sectional(
        &values,
        &vec!["day".into(); values.len()],
        CrossSectionalOp::CapWeights,
        Some(&json!({"max_abs":0.16666666666666666})),
        None,
    )
    .unwrap();
    assert_eq!(
        result,
        [
            -0.16666666666666666,
            -0.16666666666666666,
            -0.16666666666666666,
            -2.7755575615628914e-17,
            2.7755575615628914e-17,
            0.16666666666666666,
            0.16666666666666666,
            0.16666666666666666,
        ]
        .map(Some)
    );
}

#[test]
fn an_unrepresentable_weight_fails_the_full_call_and_identifies_the_row() {
    // With u the minimum subnormal, mean = -2u/5 and the centered
    // middle magnitude 8u/5 has gross denominator above 4. It rounds
    // to zero as a weight, which FEATURES-002 forbids.
    let result = transform_cross_sectional(
        &[-1., -1., -1e-323, 1., 1.].map(Some),
        &vec!["day".into(); 5],
        CrossSectionalOp::CapWeights,
        None,
        None,
    );
    let err = result.unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Validation);
    assert!(err.to_string().contains("row 2"), "{err}");
}

#[test]
fn exact_ratios_are_centered_before_rounding_can_erase_the_mean() {
    // With e = 2^-52, the first two ratios sum to e²/(1-e), even though
    // binary64 division would make them cancel. The next two sum to
    // -2^-1073. Exact Fraction arithmetic on all five binary64 pairs
    // gives the following once-rounded weights. The small weights have
    // the same binary64 value. Allow four ulps for both normalizations.
    let values = [
        1.,
        -1.0000000000000002,
        4.450147717014403e-308,
        -4.450147717014404e-308,
        0.,
    ]
    .map(Some);
    let weights = risk_scaled_weights(
        &values,
        &vec!["day".into(); 5],
        &[0.9999999999999998, 1., 1., 1., 1.].map(Some),
    )
    .unwrap();
    assert_eq!(weights.len(), 5);
    assert!((weights[0].unwrap() - 0.5).abs() <= 4.440892098500626e-16);
    assert!((weights[1].unwrap() + 0.5).abs() <= 4.440892098500626e-16);
    for w in &weights[2..] {
        assert!((w.unwrap() + 4.930380657631324e-33).abs() <= 2.7369110631344083e-48);
    }
}

#[test]
fn normalization_precedes_rounding_to_the_subnormal_grid() {
    // Denote 2^-1074 by u. Exact symmetry gives mean zero. A centered
    // inner position is 5u/(3+10u), nearest 2u. Dividing by the binary
    // scale first gives 2u instead of 2.5u before gross normalization.
    let values = [-1.5, -2.5e-323, 2.5e-323, 1.5].map(Some);
    let labels = ["a", "a", "a", "a"].map(String::from);
    let expected = [-0.5, -1e-323, 1e-323, 0.5].map(Some);
    for op in [
        CrossSectionalOp::LongShortWeights,
        CrossSectionalOp::CapWeights,
    ] {
        let weights = transform_cross_sectional(&values, &labels, op, None, None).unwrap();
        assert_eq!(weights, expected);
    }
    // A common volatility divisor cancels exactly. With two outer pairs
    // gross = 6+8u, so 4u/(6+8u) is nearest u. An intermediate division
    // by the range of 3 would leave just u before normalizing again.
    let weights = risk_scaled_weights(
        &[-1.5, -1.5, -2e-323, 2e-323, 1.5, 1.5].map(Some),
        &vec!["a".into(); 6],
        &[Some(1.0); 6],
    )
    .unwrap();
    assert_eq!(
        weights,
        [-0.25, -0.25, -5e-324, 5e-324, 0.25, 0.25].map(Some)
    );
}

#[test]
fn a_subnormal_midpoint_is_resolved_with_the_full_gross() {
    // The inner magnitude 3u/(2+6u) is strictly below 1.5u, even though
    // rounded gross 2 would give a tie rounded to the even neighbor 2u.
    // A magnitude u/(2+2u) falls below 0.5u and must fail the whole call.
    let labels = ["a", "a", "a", "a"].map(String::from);
    let near = [-1., -1.5e-323, 1.5e-323, 1.].map(Some);
    let tiny = [-1., -5e-324, 5e-324, 1.].map(Some);
    let expected = [-0.5, -5e-324, 5e-324, 0.5].map(Some);
    for op in [
        CrossSectionalOp::LongShortWeights,
        CrossSectionalOp::CapWeights,
    ] {
        let weights = transform_cross_sectional(&near, &labels, op, None, None).unwrap();
        assert_eq!(weights, expected);
        let err = transform_cross_sectional(&tiny, &labels, op, None, None).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::Validation);
    }
    // Halve the outer signals and their volatilities together so that
    // the inverse-risk ratios are exactly the same rational observations.
    let vol = [0.5, 1., 1., 0.5].map(Some);
    let weights =
        risk_scaled_weights(&[-0.5, -1.5e-323, 1.5e-323, 0.5].map(Some), &labels, &vol).unwrap();
    assert_eq!(weights, expected);
    let err =
        risk_scaled_weights(&[-0.5, -5e-324, 5e-324, 0.5].map(Some), &labels, &vol).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Validation);
}
