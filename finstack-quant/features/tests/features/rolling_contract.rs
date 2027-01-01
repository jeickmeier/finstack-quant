//! Independent controls for FEATURES-004, 006, 008, 009 and 010.
//!
//! Decimal references were evaluated outside the suite with CPython 3.14.9
//! Decimal (100 digits) on exact binary64 inputs. The absolute error budgets
//! below allow rounding in the centered reductions, square roots and finite
//! sample factors. Exact, unavailable and subnormal results are pinned directly.

use finstack_quant_core::{ErrorKind, Result};
use finstack_quant_features::{TimeSeriesOp, transform_timeseries};
use serde_json::{Value, json};

fn series(values: &[Option<f64>], op: TimeSeriesOp, params: Value) -> Result<Vec<Option<f64>>> {
    // Tied keys preserve the supplied row order, including any gaps.
    let entity = vec![String::from("issuer"); values.len()];
    let order = vec![String::from("t"); values.len()];
    transform_timeseries(values, &entity, &order, op, Some(&params))
}

#[track_caller]
fn check(actual: Option<f64>, expected: f64, tolerance: f64) {
    let actual = actual.expect("available window");
    assert!(
        (actual - expected).abs() <= tolerance,
        "expected {expected} within {tolerance}, got {actual}"
    );
}

#[test]
fn cancellation_survives_both_overflow_and_loss_in_the_compensation() -> Result<()> {
    // The two matched pairs cancel exactly. The middle unit survives even
    // though adding it to the smaller pair's first term rounds it away.
    let levels = [1e300, 1e100, 1.0, -1e100, -1e300].map(Some);
    for (op, target) in [
        (TimeSeriesOp::RollingSum, 1.0),
        (TimeSeriesOp::RollingMean, 0.2),
    ] {
        assert_eq!(series(&levels, op, json!({"window":5}))?[4], Some(target));
    }
    let extremes = [f64::MAX, f64::MAX, -f64::MAX].map(Some);
    let sums = series(&extremes, TimeSeriesOp::RollingSum, json!({"window":3}))?;
    assert_eq!(sums, [None, None, Some(f64::MAX)]);
    Ok(())
}

#[test]
fn row_membership_and_current_observation_have_different_roles() -> Result<()> {
    let levels = [Some(2.0), Some(4.0), None, Some(4.0)];
    for (op, expected) in [
        (TimeSeriesOp::RollingMean, 3.0),
        (TimeSeriesOp::RollingSum, 6.0),
        (TimeSeriesOp::RollingMin, 2.0),
        (TimeSeriesOp::RollingMax, 4.0),
        (TimeSeriesOp::RollingStd, std::f64::consts::SQRT_2),
    ] {
        let out = series(&levels, op, json!({"window":3,"min_periods":2}))?;
        assert_eq!(out[..3], [None, Some(expected), Some(expected)]);
    }
    let z = series(
        &levels,
        TimeSeriesOp::RollingZscore,
        json!({"window":3,"min_periods":1}),
    )?;
    assert_eq!(z[0], None);
    check(z[1], std::f64::consts::FRAC_1_SQRT_2, 3e-16);
    assert_eq!(z[2..], [None, Some(0.0)]);
    Ok(())
}

#[test]
fn a_current_value_equal_to_the_rounded_mean_can_have_a_nonzero_score() -> Result<()> {
    // Mean = 2 + 2^-53. The current deviation is -2^-53 and the sum of
    // squared deviations is 2 + 3 * 2^-104. Allow four binary64 spacings.
    let levels = [1.0, 3.0, 2.0000000000000004, 2.0].map(Some);
    let z = series(&levels, TimeSeriesOp::RollingZscore, json!({"window":4}))?;
    check(z[3], -1.3597399555105182e-16, 1e-31);

    // With u = 2^-1074, the final score is (3u/4)/sqrt((2+3u²/4)/3)
    // and rounds to u. Scaling the last observation first loses it.
    let tiny = [1.0, -1.0, 0.0, 5e-324].map(Some);
    let z = series(&tiny, TimeSeriesOp::RollingZscore, json!({"window":4}))?;
    assert_eq!(z[3], Some(5e-324));
    Ok(())
}

#[test]
fn half_subnormal_excess_ratios_round_once() -> Result<()> {
    // Write u = 2^-1074. With ±a and six zeros, SD = a/sqrt(3.5).
    // Here a² < 14, just enough that the exact SD is below 2 even though
    // its binary64 value is 2. The negative ratio lies below -u/2.
    let returns = [
        -3.7416573867739413,
        3.7416573867739413,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ]
    .map(Some);
    let ratio = series(
        &returns,
        TimeSeriesOp::RollingSharpe,
        json!({"window":8,"risk_free":5e-324}),
    )?;
    assert_eq!(ratio[7], Some(-5e-324));

    // For [-b,b,u], the current deviation is 2u/3 and the sample SD
    // sqrt(b² + u²/3) lies just below 4/3. The score exceeds u/2.
    let levels = [-1.3333333333333333, 1.3333333333333333, 5e-324].map(Some);
    let z = series(&levels, TimeSeriesOp::RollingZscore, json!({"window":3}))?;
    assert_eq!(z[2], Some(5e-324));
    Ok(())
}

#[test]
fn subnormal_spreads_preserve_shape_and_sample_scores() -> Result<()> {
    // The two-point SD in minimum-subnormal units is (2^52+6)/sqrt(2)
    // = 3184525836262890.52495..., so round up, not to the even neighbor
    // that would follow after rounding first to a half-unit midpoint.
    let pair = [0.0, 2.2250738585072043e-308].map(Some);
    let sd = series(&pair, TimeSeriesOp::RollingStd, json!({"window":2}))?;
    assert_eq!(sd[1], Some(1.573364813991361e-308));

    // One outlier among fourteen gives x/sqrt(14). In units of 2^-1074
    // this is 2^52 - 0.602034..., just below the last rounding midpoint
    // on the subnormal grid. Rounding twice can return MIN_POSITIVE.
    let mut boundary = [Some(0.0); 14];
    boundary[13] = Some(8.325464038801065e-308);
    let sd = series(&boundary, TimeSeriesOp::RollingStd, json!({"window":14}))?;
    assert_eq!(sd[13], Some(2.225073858507201e-308));

    // In minimum-subnormal units [0,1,2,7] has mean 2.5 and centered
    // sums of powers 2,3,4 of 29, 72 and 454.25. Sample SD rounds to
    // three units, but the dimensionless estimators use unrounded spread.
    let levels = [0.0, 5e-324, 1e-323, 3.5e-323].map(Some);
    let sd = series(&levels, TimeSeriesOp::RollingStd, json!({"window":4}))?;
    assert_eq!(sd[3], Some(1.5e-323));
    for (op, target) in [
        (TimeSeriesOp::RollingZscore, 1.447351922031023),
        (TimeSeriesOp::RollingSkew, 1.597077982930784),
        (TimeSeriesOp::RollingKurtosis, 2.703923900118906),
    ] {
        let out = series(&levels, op, json!({"window":4}))?;
        check(out[3], target, 5e-15);
    }
    Ok(())
}

#[test]
fn shape_distinguishes_zero_from_missing_even_at_a_gap() -> Result<()> {
    // For six zeros and two ones, S2 = 3/2 and S4 = 21/32, giving G2 = 0.
    let levels = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0].map(Some);
    let kurt = series(
        &levels,
        TimeSeriesOp::RollingKurtosis,
        json!({"window":8,"min_periods":1}),
    )?;
    assert_eq!(kurt[..6], [None; 6]);
    assert_eq!(kurt[7], Some(0.0));

    // For n-1 ties and a single higher observation the adjusted estimators
    // reduce to sqrt(n) and n, even at a single ULP above a large offset.
    let mut levels = vec![Some(1e16); 4095];
    levels.extend([Some(10_000_000_000_000_002.0), None]);
    for (op, target, tolerance) in [
        (TimeSeriesOp::RollingSkew, 64.0, 6e-14),
        (TimeSeriesOp::RollingKurtosis, 4096.0, 4e-12),
    ] {
        let out = series(&levels, op, json!({"window":4097,"min_periods":4096}))?;
        assert_eq!(out[4094], None);
        check(out[4095], target, tolerance);
        check(out[4096], target, tolerance);
    }
    Ok(())
}

#[test]
fn row_slope_preserves_long_gaps_and_large_response_differences() -> Result<()> {
    // Two observations 8192 positions apart give MAX / 4096, an exact
    // power-of-two shift. Their unscaled response difference overflows.
    let mut levels = vec![None; 8194];
    levels[0] = Some(-f64::MAX);
    levels[8192] = Some(f64::MAX);
    let slopes = series(
        &levels,
        TimeSeriesOp::RollingSlope,
        json!({"window":8194,"min_periods":2}),
    )?;
    assert_eq!(slopes[8191], None);
    assert_eq!(slopes[8192..], [Some(4.3888992550349505e304); 2]);

    // Three equally spaced responses separated by one ULP and then a flat fit.
    let levels = [
        1e16,
        10_000_000_000_000_002.0,
        10_000_000_000_000_004.0,
        10_000_000_000_000_004.0,
        10_000_000_000_000_004.0,
    ]
    .map(Some);
    let slopes = series(&levels, TimeSeriesOp::RollingSlope, json!({"window":3}))?;
    assert_eq!(slopes, [None, None, Some(2.0), Some(1.0), Some(0.0)]);
    Ok(())
}

#[test]
fn period_sharpe_needs_neither_physical_sd_nor_physical_excess() -> Result<()> {
    // First SD = sqrt(2)*MAX, second mean excess = 1.5*MAX. Dividing
    // analytically leaves 1/sqrt(2) and 3/sqrt(2), respectively.
    for (first, target) in [
        (-f64::MAX, std::f64::consts::FRAC_1_SQRT_2),
        (0.0, 2.1213203435596424),
    ] {
        let returns = [Some(first), Some(f64::MAX), None];
        let result = series(
            &returns,
            TimeSeriesOp::RollingSharpe,
            json!({"window":3,"min_periods":2,"risk_free": -f64::MAX}),
        )?;
        assert_eq!(result[0], None);
        check(result[1], target, 1e-15);
        check(result[2], target, 1e-15);
    }
    Ok(())
}

#[test]
fn period_sharpe_just_above_the_overflow_midpoint_fails_the_call() {
    // Mean = 9/56, sample variance = 241/336. With the exact binary64
    // cash input, the period ratio is 1.79769313486231583904513e308,
    // above the overflow midpoint 2^1024 - 2^970 (Decimal, 120 digits).
    let returns = [-1.0, -1.0, 0.125, 0.375, 0.75, 0.875, 1.0].map(Some);
    let err = series(
        &returns,
        TimeSeriesOp::RollingSharpe,
        json!({"window":7,"risk_free":-1.5224899779936343e308}),
    )
    .expect_err("unrepresentable period ratio");
    assert_eq!(err.kind(), ErrorKind::Validation);
    assert!(err.to_string().contains("row 6"), "{err}");
}

#[test]
fn adjacent_inputs_straddle_the_sample_sd_overflow_midpoint() -> Result<()> {
    // For [-a,b,c], s² = ((a+b)/2)² + (c+(a-b)/2)²/3. These adjacent
    // c values put s below and above 2^1024 - 2^970 by 1.891713727e277
    // and 5.629055438e277 respectively (Decimal, 120 digits).
    let sd = |last| {
        let levels = [-f64::MAX, 1.7976931348623105e308, last].map(Some);
        series(&levels, TimeSeriesOp::RollingStd, json!({"window":3}))
    };
    assert_eq!(sd(1.7047597290966902e301)?[2], Some(f64::MAX));
    let err = sd(1.7047597290966905e301).expect_err("sample SD overflows");
    assert_eq!(err.kind(), ErrorKind::Validation);
    assert!(err.to_string().contains("row 2"), "{err}");
    Ok(())
}

#[test]
fn a_numerical_failure_invalidates_the_series() {
    // With spread u = 2^-1074, a unit cash hurdle gives an unrepresentable
    // sample Sharpe, while sample SD for [0,0,0,0,u] is u/sqrt(5).
    // Both require a whole-call error, not a missing or zero statistic.
    for (op, params, row) in [
        (
            TimeSeriesOp::RollingSharpe,
            json!({"window":2,"risk_free":1.0}),
            "row 4",
        ),
        (TimeSeriesOp::RollingStd, json!({"window":5}), "row 4"),
    ] {
        let returns = [0.0, 0.0, 0.0, 0.0, 5e-324].map(Some);
        let err = series(&returns, op, params).expect_err("unrepresentable statistic");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains(row), "{err}");
    }
}

#[test]
fn mean_rounds_once_at_the_subnormal_grid() -> Result<()> {
    // In units of 2^-1074, the mean is 2^51 + 2/3, above the midpoint.
    let levels = [
        1.1125369292536007e-308,
        1.1125369292536007e-308,
        1.1125369292536017e-308,
    ]
    .map(Some);
    assert_eq!(
        series(&levels, TimeSeriesOp::RollingMean, json!({"window":3}))?[2],
        Some(1.112536929253601e-308)
    );
    Ok(())
}

#[test]
fn adjusted_skewness_rounds_the_complete_ratio() -> Result<()> {
    // For [-a, a, u] with u = 2^-1074, G1² = 18 S3²/S2³ where
    // S3 = -2a²u + 2u³/9 and S2 = 2a² + 2u²/3. At a=6, |G1| is
    // just below u/2. At a=5 it rounds to u.
    let skew = |a: f64| {
        series(
            &[-a, a, 5e-324].map(Some),
            TimeSeriesOp::RollingSkew,
            json!({"window":3}),
        )
    };
    assert_eq!(skew(5.0)?[2], Some(-5e-324));
    let err = skew(6.0).expect_err("nonzero skew below the underflow midpoint");
    assert_eq!(err.kind(), ErrorKind::Validation);
    assert!(err.to_string().contains("row 2"));
    Ok(())
}
