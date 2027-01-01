//! FEATURES-007/014/015/016/022. Inputs and expected outputs are in level
//! units except the dimensionless ranks and standardized scores.

use finstack_quant_core::{ErrorKind, Result};
use finstack_quant_features::{
    CrossSectionalOp as Cross, PanelOperation, PanelTransformSpec, TimeSeriesOp as Time,
    transform_cross_sectional, transform_panel, transform_timeseries,
};
use serde_json::{Value, json};

type Column = Vec<Option<f64>>;

fn cross(values: &[Option<f64>], op: Cross, params: Value) -> Result<Column> {
    let keys = vec!["t".to_owned(); values.len()];
    transform_cross_sectional(values, &keys, op, Some(&params), None)
}

fn rolling(values: &[Option<f64>], op: Time, params: Value) -> Result<Column> {
    let entity = vec!["A".to_owned(); values.len()];
    let order: Vec<_> = (0..values.len()).map(|i| format!("{i:04}")).collect();
    transform_timeseries(values, &entity, &order, op, Some(&params))
}

#[test]
fn centering_keeps_sub_ulp_deviations_and_checks_the_final_scale() -> Result<()> {
    // CPython 3.14.9 Decimal, 1,000 digits, exact binary64 inputs, one
    // conversion at output. Mean = 2 + 2^-53, population SD = sqrt(1/2 +
    // 3*2^-106). The last two deviations are exact powers of two times
    // small integers. Allow 4 ulps for scaled second moment, root and ratio.
    let sample = [1.0, 3.0, 2.0000000000000004, 2.0].map(Some);
    let demeaned = cross(&sample, Cross::Demean, json!({}))?;
    assert_eq!(
        demeaned[2..],
        [Some(3.3306690738754696e-16), Some(-1.1102230246251565e-16)]
    );
    let scores = cross(&sample, Cross::Zscore, json!({}))?;
    assert!((scores[2].unwrap() - 4.710277376051325e-16).abs() <= 4e-31);
    assert!((scores[3].unwrap() + 1.5700924586837752e-16).abs() <= 1e-31);

    // The extremes cancel. The middle deviation is 2/3 of the small
    // observation. Its population score is nonzero but below 2^-1075.
    let wide = [1e308, 1e-100, -1e308].map(Some);
    assert_eq!(
        cross(&wide, Cross::Demean, json!({}))?,
        [1e308, 6.666666666666667e-101, -1e308].map(Some)
    );
    let err = cross(&wide, Cross::Zscore, json!({})).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Validation);
    assert!(err.to_string().contains("row 1"));

    // A one-ULP spread at 10^16 has midpoint 10^16+1 in exact units.
    let close = [1e16, 10000000000000002.0].map(Some);
    for op in [Cross::Demean, Cross::Zscore] {
        assert_eq!(cross(&close, op, json!({}))?, [-1.0, 1.0].map(Some));
    }
    Ok(())
}

#[test]
fn minmax_preserves_small_gaps_and_handles_a_range_larger_than_max() -> Result<()> {
    // Independent Decimal calculation as above. 1 / binary64(1e100)
    // rounds to 1e-100. The second range is 2*MAX with zero at its midpoint.
    assert_eq!(
        cross(&[0.0, 1.0, 1e100].map(Some), Cross::MinmaxScale, json!({}))?,
        [0.0, 1e-100, 1.0].map(Some)
    );
    assert_eq!(
        cross(
            &[-f64::MAX, 0.0, f64::MAX].map(Some),
            Cross::MinmaxScale,
            json!({})
        )?,
        [0.0, 0.5, 1.0].map(Some)
    );
    Ok(())
}

#[test]
fn exact_rank_boundaries_and_large_open_normal_scores() -> Result<()> {
    // Low tie rank is 1/3. Integer quotient (2^32 - 1)/3 is exact.
    let ties = [Some(2.0), None, Some(1.0), Some(2.0), Some(3.0)];
    assert_eq!(
        cross(
            &ties,
            Cross::QuantileBucket,
            json!({"buckets": 4294967295_u64})
        )?,
        [
            Some(1431655765.0),
            None,
            Some(0.0),
            Some(1431655765.0),
            Some(4294967294.0)
        ]
    );
    // CPython 3.14.9 statistics.NormalDist.inv_cdf at the exact open
    // positions 1/65536, 1/4, 1/2, 3/4, 65535/65536. Confirmed at
    // 90 Decimal digits by Newton inversion of the integrated Gaussian
    // series (250 terms). Allow four ulps for differences in inverse-CDF
    // approximation. Median is exact.
    let sample: Column = (1..=65535).map(|n| Some(f64::from(n))).collect();
    let scores = cross(&sample, Cross::NormalScoreTransform, json!({}))?;
    assert!((scores[0].unwrap() + 4.169569323349106).abs() <= 3.6e-15);
    assert!((scores[16383].unwrap() + 0.6744897501960817).abs() <= 4.5e-16);
    assert_eq!(scores[32767], Some(0.0));
    assert!((scores[49151].unwrap() - 0.6744897501960817).abs() <= 4.5e-16);
    assert!((scores[65534].unwrap() - 4.169569323349106).abs() <= 3.6e-15);
    Ok(())
}

#[test]
fn fixed_and_population_bands_distinguish_omission_equality_and_extreme_scales() -> Result<()> {
    let levels = [Some(-f64::MAX), None, Some(f64::MAX)];
    for (params, expected) in [
        (json!({}), levels),
        (json!({"lower":1e308}), [Some(1e308), None, Some(f64::MAX)]),
        (json!({"upper":0}), [Some(-f64::MAX), None, Some(0.0)]),
        (json!({"lower":2,"upper":2}), [Some(2.0), None, Some(2.0)]),
    ] {
        assert_eq!(cross(&levels, Cross::Clip, params)?, expected);
    }
    // Mean zero and population SD MAX. The default and largest widths
    // leave the sample unchanged, while half sigma is exactly MAX/2.
    for params in [json!({}), json!({"sigma":f64::MAX})] {
        assert_eq!(cross(&levels, Cross::ClipBySigma, params)?, levels);
    }
    assert_eq!(
        cross(&levels, Cross::ClipBySigma, json!({"sigma":0.5}))?,
        [
            Some(-8.988465674311579e307),
            None,
            Some(8.988465674311579e307)
        ]
    );
    // In least-subnormal units the bounds are 1.5 and 2.5. Both
    // round to 2, including when the fitted origin is one unit.
    assert_eq!(
        cross(
            &[5e-324, 1.5e-323].map(Some),
            Cross::ClipBySigma,
            json!({"sigma":0.5})
        )?,
        [Some(1e-323); 2]
    );
    for op in [Cross::Clip, Cross::ClipBySigma, Cross::Winsorize] {
        assert_eq!(cross(&[None, Some(f64::NAN)], op, json!({}))?, [None; 2]);
    }
    Ok(())
}

#[test]
fn a_nearly_cancelling_sigma_cutoff_can_still_clip_a_unit_observation() -> Result<()> {
    // For [-1,1,B,B] the mean is B/2 and variance B²/4+1/2. The
    // lower bound is -1/(B+sqrt(B²+2)). CPython Decimal (1,000 digits)
    // gives -5e-101 for B=binary64(1e100). The reflected sample has
    // the opposite upper bound. Four ulps allow the root and division.
    let lower = cross(
        &[-1.0, 1.0, 1e100, 1e100].map(Some),
        Cross::ClipBySigma,
        json!({"sigma":1}),
    )?;
    assert!((lower[0].unwrap() + 5e-101).abs() <= 2.6e-116);
    assert_eq!(lower[1..], [1.0, 1e100, 1e100].map(Some));
    let upper = cross(
        &[-1e100, -1e100, -1.0, 1.0].map(Some),
        Cross::ClipBySigma,
        json!({"sigma":1}),
    )?;
    assert_eq!(upper[..3], [-1e100, -1e100, -1.0].map(Some));
    assert!((upper[3].unwrap() - 5e-101).abs() <= 2.6e-116);
    Ok(())
}

#[test]
fn sparse_rolling_ranks_and_equal_bounds_use_only_eligible_rows() -> Result<()> {
    // The tied n=3 window is [1,9,9]. A missing current row leaves
    // [9,9] in the next window. At the last row only [9,5] remains.
    let x = [Some(1.0), Some(9.0), Some(9.0), None, Some(5.0)];
    let p = json!({"window":3,"min_periods":1});
    assert_eq!(
        rolling(&x, Time::RollingRank, p.clone())?,
        [Some(0.0), Some(1.0), Some(0.5), None, Some(0.0)]
    );
    assert_eq!(
        rolling(&x, Time::RollingQuantile, p)?,
        [1.0, 5.0, 9.0, 9.0, 7.0].map(Some)
    );
    let q = json!({"window":3,"min_periods":1,"lower":0.25,"upper":0.25});
    assert_eq!(
        rolling(&x, Time::RollingWinsorize, q)?,
        [Some(1.0), Some(3.0), Some(5.0), None, Some(6.0)]
    );
    // The last median would be half a least subnormal. A missing
    // observation is never winsorized, so this bound is not requested.
    assert_eq!(
        rolling(
            &[Some(-2e-323), Some(0.0), Some(5e-324), None],
            Time::RollingWinsorize,
            json!({"window":3,"min_periods":2,"lower":0.5,"upper":0.5})
        )?,
        [None, Some(-1e-323), Some(0.0), None]
    );
    Ok(())
}

#[test]
fn hampel_uses_the_exact_band_and_checks_a_replacement_median() -> Result<()> {
    // Unit MAD. The threshold-one boundary is the fixed consistency
    // factor. Only the next binary64 value above it is replaced.
    for (last, expected) in [
        (1.482602218505602, 1.482602218505602),
        (1.4826022185056023, 0.0),
    ] {
        assert_eq!(
            rolling(
                &[-1.0, 0.0, last].map(Some),
                Time::HampelFilter,
                json!({"window":3,"threshold":1})
            )?,
            [None, None, Some(expected)]
        );
    }
    // Median zero and MAD one least subnormal. Two units exceed
    // 1.482602218505602 units even though the raw band is not on-grid.
    assert_eq!(
        rolling(
            &[Some(-5e-324), Some(0.0), Some(1e-323), None],
            Time::HampelFilter,
            json!({"window":3,"min_periods":2,"threshold":1})
        )?,
        [None, Some(0.0), Some(0.0), None]
    );
    // A requested replacement of 2^-1075 cannot be represented. FEATURES-002
    // and the core R7 contract forbid silently substituting zero.
    let err = rolling(
        &[Some(0.0), Some(5e-324)],
        Time::HampelFilter,
        json!({"window":2,"threshold":0}),
    )
    .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Validation);
    assert!(err.to_string().contains("row 1"));
    Ok(())
}

#[test]
fn repeated_filters_use_a_fresh_inclusive_sample_in_the_pipeline() -> Result<()> {
    // The first median pass sees [0], [0,8], [0,8,8], [8,8,0].
    // The second sees [0], [0,4], [0,4,8], [4,8,8]. Both a zero
    // Hampel threshold and equal median bounds select these medians.
    for (op, params) in [
        (
            Time::HampelFilter,
            json!({"window":3,"min_periods":1,"threshold":0}),
        ),
        (
            Time::RollingWinsorize,
            json!({"window":3,"min_periods":1,"lower":0.5,"upper":0.5}),
        ),
    ] {
        let result = transform_panel(&PanelTransformSpec {
            values: [0.0, 8.0, 8.0, 0.0].map(Some).into(),
            entity: Some(vec!["A".into(); 4]),
            order: Some(["1", "2", "3", "4"].map(String::from).into()),
            time_key: None,
            operations: ["first", "second"]
                .map(|name| PanelOperation::Timeseries {
                    name: name.into(),
                    op,
                    params: Some(params.clone()),
                    input: None,
                })
                .into(),
        })?;
        assert_eq!(
            result.get_columns()[0].values,
            [0.0, 4.0, 8.0, 8.0].map(Some)
        );
        assert_eq!(
            result.get_columns()[1].values,
            [0.0, 2.0, 4.0, 8.0].map(Some)
        );
    }
    Ok(())
}

#[test]
fn sigma_recomputes_while_fixed_bounds_persist_on_a_second_pass() -> Result<()> {
    // Two copies of 0 and 8 have mean and population SD equal to 4.
    // After half-sigma clipping the mean stays 4 and SD drops to 2.
    for (op, params, second) in [
        (
            Cross::ClipBySigma,
            json!({"sigma":0.5}),
            [3.0, 5.0, 5.0, 3.0],
        ),
        (
            Cross::Clip,
            json!({"lower":2,"upper":6}),
            [2.0, 6.0, 6.0, 2.0],
        ),
    ] {
        let result = transform_panel(&PanelTransformSpec {
            values: [0.0, 8.0, 8.0, 0.0].map(Some).into(),
            entity: None,
            order: None,
            time_key: Some(vec!["t".into(); 4]),
            operations: ["first", "second"]
                .map(|name| PanelOperation::CrossSectional {
                    name: name.into(),
                    op,
                    params: Some(params.clone()),
                    input: None,
                })
                .into(),
        })?;
        assert_eq!(
            result.get_columns()[0].values,
            [2.0, 6.0, 6.0, 2.0].map(Some)
        );
        assert_eq!(result.get_columns()[1].values, second.map(Some));
    }
    Ok(())
}

#[test]
fn subnormal_sigma_bounds_compare_the_unrounded_population_spread() -> Result<()> {
    // Write u = 2^-1074. For [-a,0,0,a], the width is (a/sqrt(2)) u.
    // CPython 3.14.9 Decimal at 100 digits gives 0.500000000000000034179
    // and 0.499999999999999955674 units for adjacent binary64 a values.
    let above = f64::from_bits(0x3fe6_a09e_667f_3bcd);
    let below = f64::from_bits(0x3fe6_a09e_667f_3bcc);
    let params = json!({"sigma":5e-324});
    assert_eq!(
        cross(
            &[-above, 0.0, 0.0, above].map(Some),
            Cross::ClipBySigma,
            params.clone()
        )?,
        [-5e-324, 0.0, 0.0, 5e-324].map(Some)
    );
    // Replacing one zero with 8u shifts the mean to 2u and adds 12u²
    // to the variance. The bounds straddle 1.5u and 2.5u on the outside.
    assert_eq!(
        cross(
            &[-above, 4e-323, 0.0, above].map(Some),
            Cross::ClipBySigma,
            params.clone(),
        )?,
        [5e-324, 1.5e-323, 5e-324, 1.5e-323].map(Some)
    );
    // A nonzero selected cutoff below half a unit cannot be returned.
    let err = cross(
        &[-below, 0.0, 0.0, below].map(Some),
        Cross::ClipBySigma,
        params,
    )
    .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Validation);
    assert!(err.to_string().contains("row 0"));
    // [-u/8,9u/8] includes both observations, so neither cutoff is requested.
    assert_eq!(
        cross(
            &[0.0, 5e-324].map(Some),
            Cross::ClipBySigma,
            json!({"sigma":1.25})
        )?,
        [0.0, 5e-324].map(Some)
    );
    Ok(())
}

#[test]
fn robust_score_keeps_the_low_bit_of_the_mad_ratio() -> Result<()> {
    // Median 0, MAD a. On the exact binary64 inputs, ten times the
    // normal consistency factor exceeds a by 2^-52. For current 5u,
    // the score is just above u/2 and rounds to u (u = 2^-1074).
    let a = 6.744897501960817;
    let values = [-a, a, 0.0, -a, 2.5e-323].map(Some);
    assert_eq!(
        rolling(&values, Time::RollingRobustZscore, json!({"window":5}))?[4],
        Some(5e-324)
    );
    assert_eq!(
        cross(&values, Cross::RobustZscore, json!({}))?[4],
        Some(5e-324)
    );
    Ok(())
}
