//! FEATURES-019 and FEATURES-023. Exact references use the binary64 inputs as
//! rationals, cross-checked offline with Python 3.14 fractions.Fraction.
use finstack_quant_core::{ErrorKind, Result, math::stats::SimpleLinearFit};
use finstack_quant_features::{PairwiseOp, combine_columns, transform_timeseries_pairwise};
use serde_json::json;

const UNIT: f64 = f64::from_bits(1);

fn two_pairs(op: PairwiseOp, y: [f64; 2], x: [f64; 2]) -> Result<Vec<Option<f64>>> {
    transform_timeseries_pairwise(
        &y.map(Some),
        &x.map(Some),
        &["A".into(), "A".into()],
        &["1".into(), "2".into()],
        op,
        Some(&json!({"window": 2})),
    )
}

#[test]
fn covariance_and_beta_resolve_the_underflow_midpoint_before_rounding() {
    // With two pairs, sample covariance is Δy Δx / 2, beta is Δy / Δx.
    // For Δy = 2⁻¹⁰⁷⁴, the exact results below sit strictly above half a
    // subnormal unit. Rounding Δx to 1 or 2 first loses that distinction.
    let y = [0.0, UNIT];
    let cov_x = [-5.551_115_123_125_783e-17, 1.0]; // Δx = 1 + 2⁻⁵⁴
    let beta_x = [-1.0, 0.999_999_999_999_999_9]; // Δx = 2 − 2⁻⁵³
    for (op, x) in [
        (PairwiseOp::RollingCov, cov_x),
        (PairwiseOp::RollingBeta, beta_x),
    ] {
        assert_eq!(two_pairs(op, y, x).unwrap(), [None, Some(UNIT)]);
    }

    // The exact midpoint rounds to zero, forbidden for a nonzero statistic.
    for (op, x) in [
        (PairwiseOp::RollingCov, [0.0, 1.0]),
        (PairwiseOp::RollingBeta, [0.0, 2.0]),
    ] {
        let err = two_pairs(op, y, x).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("row 1"), "{err}");
    }
    // The same two-point fit still has a representable endpoint prediction.
    let fit = SimpleLinearFit::fit(&[0.0, 2.0], &y).unwrap().unwrap();
    assert_eq!(fit.predict(2.0).unwrap(), UNIT);
    assert_eq!(fit.slope().unwrap_err().kind(), ErrorKind::Computation);
}

#[test]
fn covariance_resolves_the_overflow_midpoint_and_beta_cancels_units() {
    // Δx = 2 + 2⁻⁵², so sample covariance is MAX (1 + 2⁻⁵³), above
    // the overflow midpoint. Rounding Δx first falsely returns MAX.
    let y = [0.0, f64::MAX];
    let err = two_pairs(PairwiseOp::RollingCov, y, [-1.0, 1.000_000_000_000_000_2]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Validation);
    assert!(err.to_string().contains("row 1"), "{err}");
    // Only the third response departs from −MAX, by MAX/2. Its x
    // deviation is 4 + (2/3)·2⁻⁵⁰, so covariance is MAX(1 + 2⁻⁵⁰/6).
    // This also overflows, even though the shifted reduction can round
    // below MAX before scale restoration.
    let err = transform_timeseries_pairwise(
        &[
            Some(-f64::MAX),
            Some(-f64::MAX),
            Some(-8.988_465_674_311_579e307),
        ],
        &[Some(-16.0), Some(-12.0), Some(-7.999_999_999_999_999)],
        &["A"; 3].map(str::to_owned),
        &["1", "2", "3"].map(str::to_owned),
        PairwiseOp::RollingCov,
        Some(&json!({"window": 3})),
    )
    .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Validation);
    assert!(err.to_string().contains("row 2"), "{err}");
    // A full two-MAX swing times a unit change, divided by two, fits.
    let swing = [f64::MAX, -f64::MAX];
    assert_eq!(
        two_pairs(PairwiseOp::RollingCov, swing, [0.0, 1.0]).unwrap(),
        [None, Some(-f64::MAX)]
    );
    // y = −x gives beta and Pearson −1 despite unrepresentable variances.
    for op in [PairwiseOp::RollingBeta, PairwiseOp::RollingCorr] {
        assert_eq!(
            two_pairs(op, swing, [-f64::MAX, f64::MAX]).unwrap(),
            [None, Some(-1.0)]
        );
    }
}

#[test]
fn complete_pairs_keep_adjacent_regressor_values_and_a_missing_current_row() {
    // Complete x deviations are −2, 0, 2. For y = [4, 6, 3], centered
    // sums Sxx = 8, Sxy = −2 and Syy = 14/3 give covariance −1, beta
    // −1/4 and Pearson −sqrt(3/28) (Python Decimal, precision 80).
    let x = [
        Some(10_000_000_000_000_000.0),
        None,
        Some(10_000_000_000_000_002.0),
        Some(10_000_000_000_000_004.0),
        Some(0.0),
    ];
    let y = [Some(4.0), Some(10.0), Some(6.0), Some(3.0), None];
    for (op, expected) in [
        (PairwiseOp::RollingCov, -1.0_f64),
        (PairwiseOp::RollingBeta, -0.25),
        (PairwiseOp::RollingCorr, -0.327_326_835_353_988_6),
    ] {
        let out = transform_timeseries_pairwise(
            &y,
            &x,
            &["A"; 5].map(str::to_owned),
            &["1", "2", "3", "4", "5"].map(str::to_owned),
            op,
            Some(&json!({"window": 5, "min_periods": 3})),
        )
        .unwrap();
        assert_eq!(out[..3], [None; 3]);
        // Small, well-conditioned centered products. Allow eight binary64
        // epsilons relative for mean removal, reduction, roots and division.
        for actual in [out[3], out[4]] {
            assert!((actual.unwrap() - expected).abs() <= 1.78e-15 * expected.abs());
        }
    }
}

#[test]
fn column_average_retains_small_weights_in_the_divisor() {
    // 2⁵³ / (2⁵³ + 64), rounded once. Each unit after the leading
    // weight is lost by ordinary addition. Both exact sums fit binary64.
    let mut weights = vec![1.0; 65];
    weights[0] = 9_007_199_254_740_992.0;
    let mut columns = vec![vec![Some(0.0)]; 65];
    columns[0] = vec![Some(1.0)];
    let out = combine_columns(&columns, Some(&json!({"weights": weights}))).unwrap();
    assert_eq!(out, [Some(0.999_999_999_999_992_9)]);
}
