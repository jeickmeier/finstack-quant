//! Economic invariants and boundary regressions from the features audit.
use finstack_quant_features::*;
use serde_json::{Value, json};

fn keys(n: usize) -> (Vec<String>, Vec<String>) {
    (
        vec!["A".into(); n],
        (0..n).map(|i| format!("{i:04}")).collect(),
    )
}
fn ts(
    values: &[Option<f64>],
    op: &str,
    params: Value,
) -> finstack_quant_core::Result<Vec<Option<f64>>> {
    let (entity, order) = keys(values.len());
    transform_timeseries(
        values,
        &entity,
        &order,
        op.parse().expect("valid operation"),
        Some(&params),
    )
}
fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-11 * expected.abs().max(1.0),
        "{actual} != {expected}"
    );
}

#[test]
fn dimensionless_features_do_not_depend_on_measurement_units() {
    let (entity, order) = keys(4);
    // Offline Fisher G1 and G2, sample rolling deviation, population cross-section.
    // Median 1, MAD 0.5, centered gross 5 in the unscaled coordinates.
    for (data, sigma) in [
        ([0., 1e-150, 1e-150, 4e-150], 1.653594569415369e-150_f64),
        ([0., 1e-7, 1e-7, 4e-7], 1.653594569415369e-7),
        ([0., 1., 1., 4.], 1.653594569415369),
        ([0., 1e7, 1e7, 4e7], 1.653594569415369e7),
        ([0., 1e150, 1e150, 4e150], 1.653594569415369e150),
    ] {
        let values = data.map(Some);
        for (op, target) in [
            ("rolling_skew", 1.5396007178390025),
            ("rolling_kurtosis", 2.888888888888889),
            ("rolling_zscore", 1.4433756729740643),
        ] {
            close(
                ts(&values, op, json!({"window":4})).unwrap()[3].unwrap(),
                target,
            );
        }
        for (op, expected) in [
            (
                "zscore",
                [
                    -1.,
                    -0.3333333333333333,
                    -0.3333333333333333,
                    1.6666666666666667,
                ],
            ),
            (
                "robust_zscore",
                [-1.3489795003921634, 0., 0., 4.04693850117649],
            ),
            ("minmax_scale", [0., 0.25, 0.25, 1.]),
            ("long_short_weights", [-0.3, -0.1, -0.1, 0.5]),
        ] {
            let actual = transform_cross_sectional(
                &values,
                &entity,
                op.parse().expect("valid operation"),
                None,
            )
            .unwrap();
            assert_eq!(actual.len(), expected.len());
            for (a, b) in actual.iter().zip(expected) {
                close(a.unwrap(), b);
            }
        }
        let corr = transform_timeseries_pairwise(
            &values,
            &values,
            &entity,
            &order,
            PairwiseOp::RollingCorr,
            Some(&json!({"window":4})),
        )
        .unwrap();
        close(corr[3].unwrap(), 1.0);
        let beta = transform_timeseries_pairwise(
            &values,
            &values,
            &entity,
            &order,
            PairwiseOp::RollingBeta,
            Some(&json!({"window":4})),
        )
        .unwrap();
        close(beta[3].unwrap(), 1.0);
        let vol = ts(&values, "ewma_vol", json!({"span":3})).unwrap();
        // Span 3 gives final observation weights (1/8, 1/8, 1/4, 1/2).
        // Use relative roundoff even for the very small measurement units.
        assert!((vol[3].unwrap() - sigma).abs() <= 1e-11 * sigma);
    }
    close(
        ts(
            &[Some(0.), Some(0.), Some(1e-7)],
            "rolling_skew",
            json!({"window":3}),
        )
        .unwrap()[2]
            .unwrap(),
        1.7320508075688772,
    );
}

#[test]
fn invalid_parameters_fail_before_any_window_is_ready() {
    for values in [vec![], vec![None], vec![Some(1.)], vec![Some(1.); 4]] {
        for (op, params) in [
            ("ewma_mean", json!({"span":0.5})),
            ("rolling_quantile", json!({"window":4,"quantile":2})),
            (
                "rolling_winsorize",
                json!({"window":4,"lower":0.9,"upper":0.1}),
            ),
            ("hampel_filter", json!({"window":4,"threshold":-1})),
            ("rolling_mean", json!({"window":1,"min_periods":2})),
        ] {
            assert!(ts(&values, op, params).is_err(), "{op}: {values:?}");
        }
        let (time, _) = keys(values.len());
        for (op, params) in [
            ("winsorize", json!({"lower":2})),
            ("cap_weights", json!({"max_abs":0})),
            ("clip", json!({"lower":2,"upper":1})),
        ] {
            assert!(
                transform_cross_sectional(
                    &values,
                    &time,
                    op.parse().expect("valid operation"),
                    Some(&params)
                )
                .is_err()
            );
            assert!(
                transform_cross_sectional_grouped(
                    &values,
                    &time,
                    &time,
                    op.parse().expect("valid operation"),
                    Some(&params)
                )
                .is_err()
            );
        }
    }
}

#[test]
fn ewma_distinguishes_initialization_from_zero_volatility() {
    let values = [Some(0.01), None, Some(0.01), Some(0.01)];
    assert_eq!(
        ts(&values, "ewma_vol", json!({"span":3})).unwrap(),
        vec![None, None, Some(0.), Some(0.)]
    );
    assert_eq!(
        ts(&values, "ewma_zscore", json!({"span":3})).unwrap(),
        vec![Some(0.), None, Some(0.), Some(0.)]
    );
    assert_eq!(
        ts(&[Some(1.), Some(2.)], "ewma_mean", json!({"span":1})).unwrap(),
        vec![Some(1.), Some(2.)]
    );
    assert_eq!(
        ts(&[Some(1.), Some(2.)], "ewma_vol", json!({"span":1})).unwrap(),
        vec![None, Some(0.)]
    );
}

#[test]
fn hampel_replaces_a_spike_in_a_flat_history_at_any_scale() {
    for (scale, spike) in [(1e-150, 1e-148), (1.0, 100.), (1e150, 1e152)] {
        let result = ts(
            &[Some(scale), Some(scale), Some(spike)],
            "hampel_filter",
            json!({"window":3}),
        )
        .unwrap();
        assert_eq!(result[2], Some(scale));
    }
}

#[test]
fn rolling_windows_and_slope_preserve_row_gaps() {
    assert_eq!(
        ts(
            &[Some(1.), None],
            "rolling_mean",
            json!({"window":2,"min_periods":1})
        )
        .unwrap(),
        vec![Some(1.), Some(1.)]
    );
    close(
        ts(
            &[Some(0.), None, Some(2.)],
            "rolling_slope",
            json!({"window":3,"min_periods":2}),
        )
        .unwrap()[2]
            .unwrap(),
        1.0,
    );
    let (entity, order) = keys(3);
    let values = [Some(1.), None, Some(2.)];
    assert_eq!(
        transform_timeseries_pairwise(
            &values,
            &values,
            &entity,
            &order,
            PairwiseOp::RollingCorr,
            Some(&json!({"window":2}))
        )
        .unwrap(),
        vec![None; 3]
    );
    close(
        transform_timeseries_pairwise(
            &values,
            &values,
            &entity,
            &order,
            PairwiseOp::RollingCorr,
            Some(&json!({"window":3,"min_periods":2})),
        )
        .unwrap()[2]
            .unwrap(),
        1.0,
    );
    assert_eq!(
        ts(&values, "lag", json!({})).unwrap(),
        vec![None, None, Some(1.)]
    );
}

#[test]
fn signed_zero_never_creates_a_rank_signal() {
    let values = [Some(-0.0), Some(0.0)];
    let (time, _) = keys(2);
    assert_eq!(rank_to_weights(&values, &time).unwrap(), vec![Some(0.0); 2]);
    for op in [
        "rank",
        "percentile_rank",
        "normal_score_transform",
        "quantile_bucket",
    ] {
        let result =
            transform_cross_sectional(&values, &time, op.parse().expect("valid operation"), None)
                .unwrap();
        assert_eq!(result[0], result[1]);
    }
    assert_eq!(
        ts(&values, "rolling_rank", json!({"window":2})).unwrap()[1],
        Some(0.)
    );
}

#[test]
fn ols_residuals_are_invariant_to_exposure_units() {
    let (time, order) = keys(3);
    let y = [Some(1.), Some(0.), Some(0.)];
    // Intercept and slope 4/3 and -1/2 in the unscaled design.
    for series in [
        [1e-150, 2e-150, 3e-150],
        [1e-7, 2e-7, 3e-7],
        [1., 2., 3.],
        [1e7, 2e7, 3e7],
        [1e150, 2e150, 3e150],
    ] {
        let x = vec![series.map(Some).to_vec()];
        let result = neutralize(&y, &time, &x, None).unwrap();
        assert_eq!(result.len(), 3);
        for (actual, expected) in result.iter().zip([
            0.16666666666666666,
            -0.3333333333333333,
            0.16666666666666666,
        ]) {
            close(actual.unwrap(), expected);
        }
        let residual =
            rolling_regression_residual(&y, &x, &time, &order, Some(&json!({"window":3}))).unwrap();
        close(residual[2].unwrap(), 0.16666666666666666);
        assert!(neutralize(&y, &time, &[x[0].clone(), x[0].clone()], None).is_err());
    }
}

#[test]
fn standardized_residuals_preserve_neutrality_and_do_not_amplify_roundoff() {
    let (time, _) = keys(3);
    let x = vec![vec![Some(1.), Some(2.), Some(3.)]];

    let residual = neutralize_and_zscore(&[Some(1.), Some(0.), Some(0.)], &time, &x).unwrap();
    // Population z-scores for the OLS residual vector (1/6, -1/3, 1/6).
    assert_eq!(residual.len(), 3);
    for (actual, expected) in residual.iter().zip([
        std::f64::consts::FRAC_1_SQRT_2,
        -std::f64::consts::SQRT_2,
        std::f64::consts::FRAC_1_SQRT_2,
    ]) {
        close(actual.unwrap(), expected);
    }
    assert_eq!(
        neutralize_and_zscore(&[Some(3.), Some(5.), Some(7.)], &time, &x).unwrap(),
        vec![Some(0.); 3]
    );
}

#[test]
fn final_weight_caps_preserve_neutrality_and_reject_infeasible_allocations() {
    let (time, _) = keys(4);
    let params = json!({"max_abs":0.3});
    let result = transform_cross_sectional(
        &[Some(-10.), Some(-1.), Some(1.), Some(10.)],
        &time,
        CrossSectionalOp::CapWeights,
        Some(&params),
    )
    .unwrap();
    assert_eq!(result.len(), 4);
    for (actual, expected) in result.iter().zip([-0.3, -0.2, 0.2, 0.3]) {
        close(actual.unwrap(), expected);
    }
    assert!(result.iter().all(|v| v.unwrap().abs() <= 0.3));
    assert!(
        transform_cross_sectional(
            &[Some(-1.), Some(1.)],
            &time[..2],
            CrossSectionalOp::CapWeights,
            Some(&params)
        )
        .is_err()
    );
    assert_eq!(
        transform_cross_sectional(
            &[Some(2.); 4],
            &time,
            CrossSectionalOp::CapWeights,
            Some(&params)
        )
        .unwrap(),
        vec![Some(0.); 4]
    );
    assert!(
        risk_scaled_weights(&[Some(1.), Some(2.)], &time[..2], &[Some(1.), Some(-1.)]).is_err()
    );
}

#[test]
fn finite_results_survive_json_and_overflow_is_an_error() {
    let values = [Some(1e308), Some(1e308)];
    assert_eq!(
        ts(&values, "rolling_mean", json!({"window":2})).unwrap()[1],
        Some(1e308)
    );
    assert!(ts(&values, "rolling_sum", json!({"window":2})).is_err());
    let mut spec = json!({"values":[1e308,1e308],"entity":["a","a"],"order":["1","2"],"operations":[{"name":"m","family":"timeseries","op":"rolling_mean","params":{"window":2}}]});
    let result: Value =
        serde_json::from_str(&transform_panel_json(&spec.to_string()).unwrap()).unwrap();
    assert_eq!(result["columns"][0]["values"][1].as_f64(), Some(1e308));
    spec["operations"][0]["op"] = json!("rolling_sum");
    assert!(transform_panel_json(&spec.to_string()).is_err());
    let (time, _) = keys(2);
    let opposite = [Some(-1e308), Some(1e308)];
    assert_eq!(
        transform_cross_sectional(&opposite, &time, CrossSectionalOp::Zscore, None).unwrap(),
        vec![Some(-1.), Some(1.)]
    );
    assert_eq!(
        ts(&opposite, "rolling_quantile", json!({"window":2})).unwrap()[1],
        Some(0.)
    );
}

#[test]
fn ewma_vol_is_bit_identical_across_build_targets() {
    // Pinned to the bits the wasm32 build produced before the switch to
    // `libm::hypot`; native `f64::hypot` gave ...148120 / ...015707 for the
    // last two points. The same vector is pinned in the Python and WASM host
    // tests.
    let values = [Some(0.01), Some(-0.02), Some(0.03), Some(0.0), Some(0.01)];
    let vol = ts(&values, "ewma_vol", json!({"span": 3})).unwrap();
    let expected = [
        None,
        Some(0.015000000000000003_f64),
        Some(0.020463381929681126),
        Some(0.015761900266148116),
        Some(0.011301963325015705),
    ];
    // Independent weighted second central moments with alpha 0.5 seeded
    // at the first observation. Keep the separate bitwise host contract.
    assert_eq!(vol.len(), 5);
    assert_eq!(vol[0], None);
    for (actual, target) in vol[1..].iter().zip([
        0.015,
        0.020463381929681126,
        0.015761900266148116,
        0.011301963325015702,
    ]) {
        assert!((actual.unwrap() - target).abs() < 1e-16);
    }
    let bits = |v: &[Option<f64>]| v.iter().map(|x| x.map(f64::to_bits)).collect::<Vec<_>>();
    assert_eq!(bits(&vol), bits(&expected), "{vol:?}");
}

#[test]
fn rolling_regression_requires_the_configured_complete_row_count() {
    let (entity, order) = keys(5);
    let values = [Some(1.), Some(4.), None, Some(5.), Some(8.)];
    let exposures = [vec![Some(1.), Some(2.), Some(3.), Some(4.), Some(5.)]];
    let params = json!({"window": 5, "min_periods": 4});
    let residual =
        rolling_regression_residual(&values, &exposures, &entity, &order, Some(&params)).unwrap();
    assert_eq!(&residual[..4], &[None, None, None, None]);
    close(residual[4].unwrap(), 0.5);
    let singular = [vec![Some(1.); 5]];
    assert_eq!(
        rolling_regression_residual(&values, &singular, &entity, &order, Some(&params)).unwrap(),
        vec![None; 5]
    );
    assert!(neutralize(&values, &entity, &singular, None).is_err());
}

#[test]
fn large_offset_series_avoid_catastrophic_cancellation() {
    let plain = [0., 1., 2., 5.].map(Some);
    let shifted = [
        1e12,
        1_000_000_000_001.,
        1_000_000_000_002.,
        1_000_000_000_005.,
    ]
    .map(Some);
    // Centered observations (-2,-1,0,3) for both panels. Sample deviation,
    // adjusted Fisher moments and least-squares slope per row.
    for (op, target) in [
        ("rolling_std", 2.160246899469287),
        ("rolling_skew", 1.1903401282789947),
        ("rolling_kurtosis", 1.5),
        ("rolling_zscore", 1.3887301496588271),
        ("rolling_slope", 1.6),
    ] {
        for values in [&plain, &shifted] {
            close(
                ts(values, op, json!({"window": 4})).unwrap()[3].unwrap(),
                target,
            );
        }
    }
    let (entity, order) = keys(4);
    let corr = transform_timeseries_pairwise(
        &shifted,
        &plain,
        &entity,
        &order,
        PairwiseOp::RollingCorr,
        Some(&json!({"window": 4})),
    )
    .unwrap();
    close(corr[3].unwrap(), 1.0);
}
