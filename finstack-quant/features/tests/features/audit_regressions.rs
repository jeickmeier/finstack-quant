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
    // For [0,1,1,4], the centered sums of powers 2,3,4 are 9,12,44.25.
    // Population SD=1.5, MAD=0.5. Span 3 has final weights 1,1,2,4 over
    // 8 and variance 175/64 at unit scale.
    let (entity, order) = keys(4);
    for (data, expected_vol) in [
        ([0., 1e-150, 1e-150, 4e-150], 1.653594569415369e-150_f64),
        ([0., 1e-7, 1e-7, 4e-7], 1.653594569415369e-7),
        ([0., 1., 1., 4.], 1.653594569415369),
        ([0., 1e7, 1e7, 4e7], 1.653594569415369e7),
        ([0., 1e150, 1e150, 4e150], 1.653594569415369e150),
    ] {
        let values = data.map(Some);
        for (op, expected) in [
            ("rolling_skew", 1.5396007178390019),
            ("rolling_kurtosis", 2.888888888888889),
            ("rolling_zscore", 1.4433756729740645),
        ] {
            close(
                ts(&values, op, json!({"window":4})).unwrap()[3].unwrap(),
                expected,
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
                None,
            )
            .unwrap();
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
        assert!((vol[3].unwrap() - expected_vol).abs() <= 1e-11 * expected_vol);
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
                    Some(&params),
                    None,
                )
                .is_err()
            );
            assert!(
                transform_cross_sectional(
                    &values,
                    &time,
                    op.parse().expect("valid operation"),
                    Some(&params),
                    Some(&time),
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
        vec![None, None, Some(0.), Some(0.)]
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
    for scale in [1e-150, 1.0, 1e150] {
        let result = ts(
            &[Some(scale), Some(scale), Some(100. * scale)],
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
    let rank_weights_panel = transform_panel(&PanelTransformSpec {
        values: values.to_vec(),
        entity: None,
        order: None,
        time_key: Some(time.clone()),
        operations: vec![
            PanelOperation::CrossSectional {
                name: "rank".to_string(),
                op: CrossSectionalOp::Rank,
                params: None,
                input: None,
            },
            PanelOperation::CrossSectional {
                name: "weights".to_string(),
                op: CrossSectionalOp::LongShortWeights,
                params: None,
                input: Some("rank".to_string()),
            },
        ],
    })
    .unwrap();
    assert_eq!(
        rank_weights_panel.get_column("weights").unwrap(),
        &[Some(0.0); 2]
    );
    for op in [
        "rank",
        "percentile_rank",
        "normal_score_transform",
        "quantile_bucket",
    ] {
        let result = transform_cross_sectional(
            &values,
            &time,
            op.parse().expect("valid operation"),
            None,
            None,
        )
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
    for scale in [1e-150, 1e-7, 1., 1e7, 1e150] {
        let x = vec![vec![Some(scale), Some(2. * scale), Some(3. * scale)]];
        let result = neutralize(&y, &time, &x, None).unwrap();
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

    let z_params = json!({"output": "zscore"});
    let residual = neutralize(&[Some(1.), Some(0.), Some(0.)], &time, &x, Some(&z_params)).unwrap();
    // Population standardization of [1/6, -1/3, 1/6].
    for (value, expected) in residual.iter().zip([
        std::f64::consts::FRAC_1_SQRT_2,
        -std::f64::consts::SQRT_2,
        std::f64::consts::FRAC_1_SQRT_2,
    ]) {
        close(value.unwrap(), expected);
    }
    assert_eq!(
        neutralize(&[Some(3.), Some(5.), Some(7.)], &time, &x, Some(&z_params)).unwrap(),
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
        None,
    )
    .unwrap();
    for (actual, expected) in result.iter().zip([-0.3, -0.2, 0.2, 0.3]) {
        close(actual.unwrap(), expected);
    }
    assert!(result.iter().all(|v| v.unwrap().abs() <= 0.3));
    assert!(
        transform_cross_sectional(
            &[Some(-1.), Some(1.)],
            &time[..2],
            CrossSectionalOp::CapWeights,
            Some(&params),
            None,
        )
        .is_err()
    );
    assert_eq!(
        transform_cross_sectional(
            &[Some(2.); 4],
            &time,
            CrossSectionalOp::CapWeights,
            Some(&params),
            None,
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
        transform_cross_sectional(&opposite, &time, CrossSectionalOp::Zscore, None, None).unwrap(),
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
    let shifted = [
        Some(1_000_000_000_000.0),
        Some(1_000_000_000_001.0),
        Some(1_000_000_000_002.0),
        Some(1_000_000_000_005.0),
    ];
    let plain = [Some(0.0), Some(1.0), Some(2.0), Some(5.0)];
    // Both have centered observations [-2,-1,0,3], power sums 14,18,98
    // and cross-product 8 with centered time (sum of squares 5).
    for (op, target) in [
        ("rolling_std", 2.160246899469287),
        ("rolling_skew", 1.1903401282789947),
        ("rolling_kurtosis", 1.5),
        ("rolling_zscore", 1.3887301496588271),
        ("rolling_slope", 1.6),
    ] {
        for values in [&shifted, &plain] {
            close(
                ts(values, op, json!({"window": 4})).unwrap()[3].unwrap(),
                target,
            );
        }
    }
    let (entity, order) = keys(plain.len());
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

#[test]
fn branched_transform_panel_preserves_sources_order_and_missing_rows() {
    let spec = PanelTransformSpec {
        values: vec![
            Some(10.0),
            None,
            Some(20.0),
            Some(30.0),
            Some(15.0),
            Some(25.0),
        ],
        entity: Some(vec![
            "A".into(),
            "A".into(),
            "A".into(),
            "B".into(),
            "B".into(),
            "B".into(),
        ]),
        order: Some(vec![
            "1".into(),
            "2".into(),
            "3".into(),
            "1".into(),
            "2".into(),
            "3".into(),
        ]),
        time_key: Some(vec![
            "1".into(),
            "2".into(),
            "3".into(),
            "1".into(),
            "2".into(),
            "3".into(),
        ]),
        operations: vec![
            PanelOperation::Timeseries {
                name: "lag1".into(),
                op: TimeSeriesOp::Lag,
                params: None,
                input: None,
            },
            PanelOperation::CrossSectional {
                name: "raw_rank".into(),
                op: CrossSectionalOp::Rank,
                params: None,
                input: Some("values".into()),
            },
            PanelOperation::CrossSectional {
                name: "lag_z".into(),
                op: CrossSectionalOp::Zscore,
                params: None,
                input: Some("lag1".into()),
            },
            PanelOperation::Timeseries {
                name: "rank_mean".into(),
                op: TimeSeriesOp::RollingMean,
                params: Some(json!({"window": 2, "min_periods": 1})),
                input: Some("raw_rank".into()),
            },
        ],
    };
    let panel = transform_panel(&spec).unwrap();
    // Exact two-entity reference. At time 2 only B has a value, so
    // raw_rank and lag_z are zero there. A's two-row rolling windows
    // include the null row but require only one observed rank.
    assert_eq!(
        serde_json::to_value(panel).unwrap(),
        json!({"columns":[
            {"name":"lag1","values":[null,null,10.0,null,30.0,15.0]},
            {"name":"raw_rank","values":[0.0,null,0.0,1.0,0.0,1.0]},
            {"name":"lag_z","values":[null,null,-1.0,null,0.0,1.0]},
            {"name":"rank_mean","values":[0.0,0.0,0.0,1.0,0.5,0.5]}
        ]})
    );
}

#[test]
fn wave2_unavailable_estimates_ewma_robust_weights_and_exact_buckets() {
    // Slice 10: constant rolling skew/kurtosis/Sharpe -> None; varying zero-excess Sharpe -> 0.0;
    // pairwise missing-current window; clip_by_sigma 0.0 -> mean; large-offset std.
    let constant = [Some(3.0), Some(3.0), Some(3.0), Some(3.0)];
    assert_eq!(
        ts(&constant, "rolling_skew", json!({"window": 3})).unwrap(),
        vec![None; 4]
    );
    assert_eq!(
        ts(&constant, "rolling_kurtosis", json!({"window": 4})).unwrap(),
        vec![None; 4]
    );
    assert_eq!(
        ts(&constant, "rolling_sharpe", json!({"window": 3})).unwrap(),
        vec![None; 4]
    );
    let zero_excess = ts(
        &[Some(1.0), Some(3.0)],
        "rolling_sharpe",
        json!({"window": 2, "risk_free": 2.0}),
    )
    .unwrap();
    assert_eq!(zero_excess, vec![None, Some(0.0)]);

    let (entity, order) = keys(4);
    let x = [Some(1.0), Some(2.0), Some(4.0), Some(5.0)];
    let y = [Some(2.0), Some(4.0), Some(8.0), None];
    let p_params = Some(&json!({"window": 4, "min_periods": 3}));
    close(
        transform_timeseries_pairwise(&y, &x, &entity, &order, PairwiseOp::RollingCov, p_params)
            .unwrap()[3]
            .unwrap(),
        4.666666666666667,
    );
    close(
        transform_timeseries_pairwise(&y, &x, &entity, &order, PairwiseOp::RollingCorr, p_params)
            .unwrap()[3]
            .unwrap(),
        1.0,
    );
    close(
        transform_timeseries_pairwise(&y, &x, &entity, &order, PairwiseOp::RollingBeta, p_params)
            .unwrap()[3]
            .unwrap(),
        2.0,
    );
    let c_side = [Some(5.0), Some(5.0), Some(5.0), Some(5.0)];
    assert_eq!(
        transform_timeseries_pairwise(
            &c_side,
            &x,
            &entity,
            &order,
            PairwiseOp::RollingCov,
            p_params
        )
        .unwrap()[3],
        Some(0.0)
    );
    assert_eq!(
        transform_timeseries_pairwise(
            &c_side,
            &x,
            &entity,
            &order,
            PairwiseOp::RollingCorr,
            p_params
        )
        .unwrap()[3],
        None
    );
    assert_eq!(
        transform_timeseries_pairwise(
            &c_side,
            &x,
            &entity,
            &order,
            PairwiseOp::RollingBeta,
            p_params
        )
        .unwrap()[3],
        Some(0.0)
    );
    assert_eq!(
        transform_timeseries_pairwise(
            &x,
            &c_side,
            &entity,
            &order,
            PairwiseOp::RollingBeta,
            p_params
        )
        .unwrap()[3],
        None
    );

    let big_pair = ts(
        &[Some(1e200), Some(-1e200)],
        "rolling_std",
        json!({"window": 2}),
    )
    .unwrap();
    close(big_pair[1].unwrap(), std::f64::consts::SQRT_2 * 1e200);
    assert_eq!(
        transform_cross_sectional(
            &[Some(1.0), Some(5.0)],
            &["t".into(), "t".into()],
            CrossSectionalOp::ClipBySigma,
            Some(&json!({"sigma": 0.0})),
            None,
        )
        .unwrap(),
        vec![Some(3.0), Some(3.0)]
    );

    // Slice 11: EWMA extreme scale, gaps, and exact geometric decay weights.
    let ewma_extreme = ts(
        &[Some(f64::MAX), Some(-f64::MAX)],
        "ewma_zscore",
        json!({"span": 19}),
    )
    .unwrap();
    assert_eq!(ewma_extreme[0], None);
    assert!((ewma_extreme[1].unwrap() + 3.0).abs() < 1e-14);
    assert_eq!(
        ts(
            &[Some(10.0), None, Some(20.0)],
            "ewma_mean",
            json!({"span": 3})
        )
        .unwrap(),
        vec![Some(10.0), None, Some(15.0)]
    );
    let dec = ts(
        &[Some(10.0), None, Some(20.0), Some(30.0)],
        "exponential_decay_weights",
        json!({"window": 3, "half_life": 1.0}),
    )
    .unwrap();
    assert_eq!(dec[0], Some(1.0));
    assert_eq!(dec[1], None);
    close(dec[2].unwrap(), 0.6666666666666666);
    close(dec[3].unwrap(), 0.6666666666666666);

    // Slice 12: robust zscore, Hampel zero-MAD spike vs equality, winsorize reapplication, risk_scaled_weights, cap_weights.
    assert_eq!(
        transform_cross_sectional(
            &[Some(0.0), Some(0.0), Some(1.0)],
            &vec!["t".into(); 3],
            CrossSectionalOp::RobustZscore,
            None,
            None,
        )
        .unwrap(),
        vec![None, None, None]
    );
    assert_eq!(
        transform_cross_sectional(
            &[Some(5.0), Some(5.0), Some(5.0)],
            &vec!["t".into(); 3],
            CrossSectionalOp::RobustZscore,
            None,
            None,
        )
        .unwrap(),
        vec![Some(0.0); 3]
    );
    let hampel_eq = ts(
        &[Some(1.0), Some(2.0), Some(3.0)],
        "hampel_filter",
        json!({"window": 3, "threshold": 0.6744897501960817}),
    )
    .unwrap();
    assert_eq!(hampel_eq[2], Some(3.0));
    let w1 = transform_cross_sectional(
        &[Some(0.0), Some(4.0), Some(8.0)],
        &vec!["t".into(); 3],
        CrossSectionalOp::Winsorize,
        Some(&json!({"lower": 0.25, "upper": 0.75})),
        None,
    )
    .unwrap();
    assert_eq!(w1, vec![Some(2.0), Some(4.0), Some(6.0)]);
    let w2 = transform_cross_sectional(
        &w1,
        &vec!["t".into(); 3],
        CrossSectionalOp::Winsorize,
        Some(&json!({"lower": 0.25, "upper": 0.75})),
        None,
    )
    .unwrap();
    assert_eq!(w2, vec![Some(3.0), Some(4.0), Some(5.0)]);
    assert_eq!(
        risk_scaled_weights(
            &[Some(f64::MAX), Some(f64::MAX)],
            &["t".into(), "t".into()],
            &[Some(0.5), Some(0.25)]
        )
        .unwrap(),
        vec![Some(-0.5), Some(0.5)]
    );
    assert!(
        risk_scaled_weights(
            &[None, Some(1.0)],
            &["t".into(), "t".into()],
            &[Some(-0.1), Some(1.0)]
        )
        .is_err()
    );
    let capped = transform_cross_sectional(
        &[Some(-10.0), Some(-1.0), Some(1.0), Some(10.0)],
        &vec!["t".into(); 4],
        CrossSectionalOp::CapWeights,
        Some(&json!({"max_abs": 0.30})),
        None,
    )
    .unwrap();
    assert_eq!(
        capped,
        vec![Some(-0.30), Some(-0.20), Some(0.20), Some(0.30)]
    );
    assert!(
        transform_cross_sectional(
            &[Some(-10.0), Some(-1.0), Some(1.0), Some(10.0)],
            &vec!["t".into(); 4],
            CrossSectionalOp::CapWeights,
            Some(&json!({"max_abs": 0.20})),
            None,
        )
        .is_err()
    );

    // Slice 13: exact bucket boundaries.
    let vals23: Vec<Option<f64>> = (0..23).map(|i| Some(i as f64)).collect();
    let b22 = transform_cross_sectional(
        &vals23,
        &vec!["t".into(); 23],
        CrossSectionalOp::QuantileBucket,
        Some(&json!({"buckets": 22})),
        None,
    )
    .unwrap();
    assert_eq!(b22[15], Some(15.0));
    let tied = [Some(1.0), Some(2.0), Some(2.0), Some(3.0)];
    let b2 = transform_cross_sectional(
        &tied,
        &vec!["t".into(); 4],
        CrossSectionalOp::QuantileBucket,
        Some(&json!({"buckets": 2})),
        None,
    )
    .unwrap();
    assert_eq!(b2, vec![Some(0.0), Some(0.0), Some(0.0), Some(1.0)]);

    // Slice 20: rolling Sharpe at adjacent float cash, high offset, zero excess, and constant samples.
    let rs = ts(
        &[Some(0.01), Some(0.01_f64.next_up()), None],
        "rolling_sharpe",
        json!({"window":2,"risk_free":0.01}),
    )
    .unwrap();
    close(rs[1].unwrap(), std::f64::consts::FRAC_1_SQRT_2);
    assert!(rs[2].is_none());

    let rs_big = ts(
        &[Some(1.0e16), Some(10_000_000_000_000_002.0)],
        "rolling_sharpe",
        json!({"window":2,"risk_free":1.0e16}),
    )
    .unwrap();
    close(rs_big[1].unwrap(), std::f64::consts::FRAC_1_SQRT_2);

    let rs_zero = ts(
        &[Some(0.0), Some(0.02)],
        "rolling_sharpe",
        json!({"window":2,"risk_free":0.01}),
    )
    .unwrap();
    assert_eq!(rs_zero[1], Some(0.0));

    let rs_const = ts(
        &[Some(0.05), Some(0.05)],
        "rolling_sharpe",
        json!({"window":2,"risk_free":0.01}),
    )
    .unwrap();
    assert_eq!(rs_const[1], None);
}

#[test]
fn decay_weights_preserve_log_decay_and_finite_row_count() {
    // 120-digit Decimal geometric sums. At this half-life one period of
    // decay rounds to 1, while 32 observations give a nonuniform weight.
    let values = [Some(0.0); 32];
    let weights = ts(
        &values,
        "exponential_decay_weights",
        json!({"window":32,"half_life":2e16}),
    )
    .unwrap();
    assert!((weights[31].unwrap() - 0.031250000000000014).abs() < 8e-18);
    let gapped = [Some(1.0), None, Some(0.0)];
    let fast = ts(
        &gapped,
        "exponential_decay_weights",
        json!({"window":3,"half_life":1e-300}),
    )
    .unwrap();
    assert_eq!(fast, [Some(1.0), None, Some(1.0)]);
    let slow = ts(
        &gapped,
        "exponential_decay_weights",
        json!({"window":3,"half_life":1e300}),
    )
    .unwrap();
    assert_eq!(slow, [Some(1.0), None, Some(0.5)]);
    assert!(
        ts(
            &gapped,
            "exponential_decay_weights",
            json!({"window":3,"half_life":0.0})
        )
        .is_err()
    );
}

#[test]
fn wave5a_features_ols_uses_core_projection_and_whole_vector_suppression() {
    // High-offset residuals survive raw neutralization and retain non-zero z-scores.
    let time = vec!["2026-01-01".to_string(); 3];
    let x = vec![vec![Some(-1.0), Some(0.0), Some(1.0)]];
    let y = vec![Some(1.0e15), Some(1_000_000_000_000_003.0), Some(1.0e15)];
    let raw = neutralize(&y, &time, &x, None).unwrap();
    close(raw[0].unwrap(), -1.0);
    close(raw[1].unwrap(), 2.0);
    close(raw[2].unwrap(), -1.0);

    let z_params = json!({"output": "zscore"});
    let z_high = neutralize(&y, &time, &x, Some(&z_params)).unwrap();
    close(z_high[0].unwrap(), -std::f64::consts::FRAC_1_SQRT_2);
    close(z_high[1].unwrap(), std::f64::consts::SQRT_2);
    close(z_high[2].unwrap(), -std::f64::consts::FRAC_1_SQRT_2);

    // Exact linear fit around 1.0 suppresses whole-vector roundoff in standardize mode.
    let x_exact = vec![vec![Some(0.984375), Some(1.0), Some(1.015625)]];
    let y_exact = vec![Some(-0.01), Some(0.0), Some(0.01)];
    assert_eq!(
        neutralize(&y_exact, &time, &x_exact, Some(&z_params)).unwrap(),
        vec![Some(0.0), Some(0.0), Some(0.0)]
    );

    for value in neutralize(&y_exact, &time, &x_exact, None).unwrap() {
        close(value.unwrap(), 0.);
    }
    for params in [None, Some(&z_params)] {
        assert!(neutralize(&y, &time, &[x[0].clone(), x[0].clone()], params).is_err());
    }

    // Real small signal orthogonal to exposure survives whole-vector suppression.
    let time4 = vec!["2026-01-01".to_string(); 4];
    let x4 = vec![vec![Some(-1.0), Some(1.0), Some(-1.0), Some(1.0)]];
    let y_real = [
        Some(-1.000244140625),
        Some(0.999755859375),
        Some(-0.999755859375),
        Some(1.000244140625),
    ];
    // Orthogonal residual with norm 2^-11, one signed 2^-12 per row.
    let raw_real = neutralize(&y_real, &time4, &x4, None).unwrap();
    for (value, expected) in raw_real.iter().zip([
        -0.000244140625,
        -0.000244140625,
        0.000244140625,
        0.000244140625,
    ]) {
        close(value.unwrap(), expected);
    }
    let z_real = neutralize(&y_real, &time4, &x4, Some(&z_params)).unwrap();
    for (score, expected) in z_real.iter().zip([-1.0, -1.0, 1.0, 1.0]) {
        close(score.unwrap(), expected);
    }

    // Intercept-only designs are valid in both neutralize and rolling residuals.
    let no_exposures: Vec<Vec<Option<f64>>> = Vec::new();
    let demeaned = neutralize(&[Some(1.0), Some(3.0)], &time[..2], &no_exposures, None).unwrap();
    close(demeaned[0].unwrap(), -1.0);
    close(demeaned[1].unwrap(), 1.0);

    let (entity, order) = keys(3);
    let rolling_int = rolling_regression_residual(
        &[Some(1.0), Some(2.0), Some(6.0)],
        &no_exposures,
        &entity,
        &order,
        Some(&json!({"window": 3, "min_periods": 3, "fit_intercept": true})),
    )
    .unwrap();
    assert_eq!(rolling_int[0], None);
    assert_eq!(rolling_int[1], None);
    close(rolling_int[2].unwrap(), 3.0);

    // Zero-width designs fail validation in both entry points.
    assert_eq!(
        neutralize(
            &[Some(1.0)],
            &time[..1],
            &no_exposures,
            Some(&json!({"fit_intercept": false})),
        )
        .unwrap_err()
        .kind(),
        finstack_quant_core::ErrorKind::Validation
    );
    assert_eq!(
        rolling_regression_residual(
            &[Some(1.0)],
            &no_exposures,
            &entity[..1],
            &order[..1],
            Some(&json!({"fit_intercept": false})),
        )
        .unwrap_err()
        .kind(),
        finstack_quant_core::ErrorKind::Validation
    );

    // Saturated exact fit (n == p) produces zero residuals and survives extreme exposure scaling.
    let sat = neutralize(
        &[Some(2.0), Some(1.0)],
        &time[..2],
        &[vec![Some(1.0), Some(2.0)]],
        None,
    )
    .unwrap();
    assert_eq!(sat, vec![Some(0.0), Some(0.0)]);

    let scaled = neutralize(
        &[Some(1.0), Some(2.0), Some(4.0)],
        &time,
        &[vec![Some(-1.0e-310), Some(0.0), Some(1.0e-310)]],
        None,
    )
    .unwrap();
    close(scaled[0].unwrap(), 0.16666666666666666);
    close(scaled[1].unwrap(), -0.3333333333333333);
    close(scaled[2].unwrap(), 0.16666666666666666);

    // Features lag advances on finite observations only ([10, null, 20] -> [null, null, 10]),
    // keeping observation-time semantics distinct from Econ's calendar period pairs.
    let lagged = ts(
        &[Some(10.0), None, Some(20.0)],
        "lag",
        json!({"periods": 1}),
    )
    .unwrap();
    assert_eq!(lagged, vec![None, None, Some(10.0)]);
}

#[test]
fn panel_partition_and_validation_contracts() {
    // Separator collision check with explicit (time, group) tuple partitioning.
    assert_eq!(
        transform_cross_sectional(
            &[Some(1.0), Some(3.0)],
            &["a\u{1f}b".to_string(), "a".to_string()],
            CrossSectionalOp::Zscore,
            None,
            Some(&["c".to_string(), "b\u{1f}c".to_string()]),
        )
        .unwrap(),
        vec![Some(0.0), Some(0.0)]
    );

    // Blank partition labels stay allowed as opaque keys; blank/reserved pipeline names fail;
    // empty-array mismatched keys and unaligned unused keys fail.
    assert_eq!(
        transform_cross_sectional(
            &[Some(1.0)],
            &["   ".to_string()],
            CrossSectionalOp::Zscore,
            None,
            Some(&[" ".to_string()])
        )
        .unwrap(),
        vec![Some(0.0)]
    );
    assert!(
        transform_panel(&PanelTransformSpec {
            values: vec![Some(1.0)],
            entity: None,
            order: None,
            time_key: Some(vec!["t1".to_string()]),
            operations: vec![PanelOperation::CrossSectional {
                name: "   ".to_string(),
                op: CrossSectionalOp::Zscore,
                params: None,
                input: None,
            }],
        })
        .is_err()
    );
    assert!(
        transform_panel(&PanelTransformSpec {
            values: vec![],
            entity: Some(vec!["A".to_string()]),
            order: Some(vec![]),
            time_key: Some(vec![]),
            operations: vec![],
        })
        .is_err()
    );
    assert!(
        transform_panel(&PanelTransformSpec {
            values: vec![Some(1.0), Some(2.0)],
            entity: Some(vec!["A".to_string(), "A".to_string()]),
            order: Some(vec!["1".to_string(), "2".to_string()]),
            time_key: Some(vec!["t1".to_string()]),
            operations: vec![],
        })
        .is_err()
    );
    assert!(
        transform_panel(&PanelTransformSpec {
            values: vec![Some(1.0), Some(2.0)],
            entity: Some(vec!["A".to_string(), "A".to_string()]),
            order: Some(vec!["1".to_string(), "2".to_string()]),
            time_key: Some(vec!["t1".to_string()]),
            operations: vec![PanelOperation::Timeseries {
                name: "lag".to_string(),
                op: TimeSeriesOp::Lag,
                params: None,
                input: None,
            }],
        })
        .is_err()
    );
    assert!(
        transform_panel(&PanelTransformSpec {
            values: vec![Some(1.0), Some(2.0)],
            entity: Some(vec!["A".to_string()]),
            order: Some(vec!["1".to_string(), "2".to_string()]),
            time_key: Some(vec!["t1".to_string(), "t1".to_string()]),
            operations: vec![PanelOperation::CrossSectional {
                name: "z".to_string(),
                op: CrossSectionalOp::Zscore,
                params: None,
                input: None,
            }],
        })
        .is_err()
    );

    // 4. Null rejection on params & portable u32::MAX bounds.
    let null_params_spec = json!({
        "values": [1.0, 2.0],
        "entity": ["A", "A"],
        "order": ["1", "2"],
        "operations": [{"name": "m", "family": "timeseries", "op": "lag", "params": null}]
    });
    assert!(transform_panel_json(&null_params_spec.to_string()).is_err());
    assert!(
        transform_timeseries(
            &[Some(1.0), Some(2.0)],
            &["A".into(), "A".into()],
            &["1".into(), "2".into()],
            TimeSeriesOp::RollingMean,
            Some(&json!({"window": null})),
        )
        .is_err()
    );
    assert_eq!(
        transform_cross_sectional(
            &[Some(1.0), Some(2.0)],
            &["t1".into(), "t1".into()],
            CrossSectionalOp::QuantileBucket,
            Some(&json!({"buckets": u32::MAX})),
            None,
        )
        .unwrap(),
        vec![Some(0.0), Some((u32::MAX - 1) as f64)]
    );
    assert!(
        transform_cross_sectional(
            &[Some(1.0), Some(2.0)],
            &["t1".into(), "t1".into()],
            CrossSectionalOp::QuantileBucket,
            Some(&json!({"buckets": (u32::MAX as u64) + 1})),
            None,
        )
        .is_err()
    );

    // Standardized neutralization requires an intercept.
    assert!(
        neutralize(
            &[Some(1.0), Some(2.0), Some(4.0)],
            &vec!["t1".into(); 3],
            &[vec![Some(0.0), Some(1.0), Some(2.0)]],
            Some(&json!({"fit_intercept": false, "output": "zscore"})),
        )
        .is_err()
    );
    for bad in [json!({"output": "unknown"}), json!({"output": null})] {
        assert!(
            neutralize(
                &[Some(1.0), Some(2.0), Some(4.0)],
                &vec!["t1".into(); 3],
                &[vec![Some(0.0), Some(1.0), Some(2.0)]],
                Some(&bad),
            )
            .is_err()
        );
    }

    // Malformed restored PanelTransformResult rejected.
    for bad in [
        json!({
            "columns": [
                {"name": "a", "values": [1.0]},
                {"name": "b", "values": [1.0, 2.0]}
            ]
        }),
        json!({
            "columns": [
                {"name": "a", "values": [1.0]},
                {"name": "a", "values": [2.0]}
            ]
        }),
        json!({
            "columns": [{"name": "   ", "values": [1.0]}]
        }),
        json!({
            "columns": [{"name": "values", "values": [1.0]}]
        }),
    ] {
        assert!(serde_json::from_str::<PanelTransformResult>(&bad.to_string()).is_err());
    }
}
