//! Regression inference, prediction and export checks. Cases distinguish an unidentified
//! design from a fitted model with unavailable term inference and preserve nulls in
//! coefficient tables.

use finstack_quant_core::table::TableColumnData;
use finstack_quant_econ::{
    Covariance, LinearDesign, LinearSpec, WaldSpec, coefficient_table, linear, predict, wald_test,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-11, "{a} != {b}");
}

fn spec(covariance: Covariance) -> LinearSpec {
    LinearSpec {
        periods: None,
        names: vec!["x".into()],
        intercept: true,
        level: 0.95,
        covariance,
        weights: None,
        clusters: None,
        other_clusters: None,
    }
}

#[test]
fn hc0_reference_and_row_permutation() {
    let x = [-2., -1., 0., 1., 2.];
    let y = [0., 0., 2., 3., 5.];
    for order in [[0, 1, 2, 3, 4], [2, 4, 0, 1, 3]] {
        let fit = linear(
            &order.map(|i| x[i]),
            &order.map(|i| y[i]),
            &spec(Covariance::Hc0),
        )
        .unwrap();
        assert_eq!(fit.names, ["intercept", "x"]);
        assert_eq!(fit.rows, [0, 1, 2, 3, 4]);
        close(fit.coefficients[0], 2.);
        close(fit.coefficients[1], 1.3);
        close(fit.rss, 1.1);
        close(fit.covariance[0][0], 0.044);
        close(fit.covariance[0][1], -0.016);
        close(fit.covariance[1][0], -0.016);
        close(fit.covariance[1][1], 0.0266);
        assert_eq!(fit.residuals.len(), 5);
        for (residual, i) in fit.residuals.iter().zip(order) {
            close(*residual, [0.6, -0.7, 0., -0.3, 0.4][i]);
        }
    }
}

#[test]
fn wald_checks_the_difference_even_when_the_linear_combination_overflows() {
    // The HC0 reference above has intercept 2 and variance 0.044.
    // Testing intercept = 1 gives chi-square 22.727272727272727 in either
    // unit system. At this scale only the difference fits in binary64.
    let fit = linear(
        &[-2., -1., 0., 1., 2.],
        &[0., 0., 2., 3., 5.],
        &spec(Covariance::Hc0),
    )
    .unwrap();
    let restriction = WaldSpec {
        restrictions: vec![vec![1e308, 0.]],
        targets: vec![1e308],
    };
    let test = wald_test(&fit, &restriction).unwrap();
    close(test.statistic, 22.727272727272727);
}

#[derive(Deserialize)]
struct Case {
    method: Covariance,
    beta: Vec<f64>,
    covariance: Vec<Vec<f64>>,
    lower: Vec<f64>,
    p_values: Vec<f64>,
    leverage: Vec<f64>,
    cooks: Vec<f64>,
}

#[test]
fn weighted_inference_matches_r_qr_and_is_invariant_to_weight_units() {
    let source = include_str!("../golden/linear.json");
    let suite = load_suite_from_str::<Case>(source).unwrap();
    assert_eq!(suite.cases.len(), 7);
    let x = [
        -2., 1., -1., 1., 0., -1., 1., 0., 2., 2., 3., -2., 4., 1., 6., 0.,
    ];
    let y = [2., -3., 1., 3., 6., 1., -2., 7.];
    for case in suite.cases {
        let clustered = matches!(case.method, Covariance::Cr0 | Covariance::Cr1);
        for scale in [1.0, 1e120, 1e-120] {
            let mut model = spec(case.method);
            model.names.push("z".into());
            model.weights = Some([1., 2., 1., 3., 1., 4., 2., 1.].map(|w| w * scale).to_vec());
            model.clusters = clustered.then(|| vec![1, 1, 1, 2, 2, 2, 3, 3]);
            let fit = linear(&x, &y, &model).unwrap();
            assert_eq!(fit.reference_df, if clustered { 2 } else { 5 });
            assert_eq!(fit.rank, 3);
            for i in 0..3 {
                close(fit.coefficients[i], case.beta[i]);
                close(fit.lower[i].unwrap(), case.lower[i]);
                close(fit.p_values[i].unwrap(), case.p_values[i]);
                for j in 0..3 {
                    close(fit.covariance[i][j], case.covariance[i][j]);
                }
            }
            for i in 0..8 {
                close(fit.leverage.as_ref().unwrap()[i], case.leverage[i]);
                close(
                    fit.cooks_distance.as_ref().unwrap()[i].unwrap(),
                    case.cooks[i],
                );
            }
        }
    }
}

#[test]
fn invalid_designs_and_undefined_inference_are_distinct() {
    let x = [0., 0., 0., 1.];
    let y = [1., 3., 4., -1.];
    for cov in [Covariance::Hc2, Covariance::Hc3] {
        assert!(linear(&x, &y, &spec(cov)).is_err());
    }
    let mut design = spec(Covariance::Classical);
    for bad in [0., 1., -0.1, f64::NAN] {
        design.level = bad;
        assert!(linear(&x, &y, &design).is_err());
    }
    design.level = 0.95;
    design.weights = Some(vec![1., 1., 0., 1.]);
    assert!(linear(&x, &y, &design).is_err());
    design.weights = None;
    design.names = vec!["intercept".into()];
    assert!(linear(&x, &y, &design).is_err());
    design.names = vec!["a".into(), "a".into()];
    assert!(linear(&[0., 1., 1., 2., 3., 0., 0., 2.], &y, &design).is_err());
    design.names = vec!["a".into(), "b".into()];
    assert!(linear(&[0., 0., 1., 1., 3., 3., 2., 2.], &y, &design).is_err());
    let mut clustered = spec(Covariance::Cr1);
    for codes in [None, Some(vec![1; 4]), Some(vec![1, 2])] {
        clustered.clusters = codes;
        assert!(linear(&x, &y, &clustered).is_err());
    }
    let fit = linear(&x, &[5.; 4], &spec(Covariance::Hc0)).unwrap();
    assert_eq!(fit.statistics, [None, None]);
    assert_eq!(fit.p_values, [None, None]);
    assert!(!fit.warnings.is_empty());
}

#[test]
fn intercept_only_influence_agrees_with_deleting_each_observation() {
    let y = [1., 2., 4., 6., 12.];
    let mut design = spec(Covariance::Classical);
    design.names.clear();
    let fit = linear(&[], &y, &design).unwrap();
    // Exact leave-one-out means. The full sample mean is 5 and
    // its classical covariance is 3.8 under four residual degrees of freedom.
    close(fit.coefficients[0], 5.);
    close(fit.covariance[0][0], 3.8);
    let distances = fit.cooks_distance.as_ref().unwrap();
    assert_eq!(distances.len(), 5);
    for (i, (mean, distance)) in [
        (6., 0.2631578947368421),
        (5.75, 0.14802631578947367),
        (5.25, 0.01644736842105263),
        (4.75, 0.01644736842105263),
        (3.25, 0.805921052631579),
    ]
    .into_iter()
    .enumerate()
    {
        let mut reduced = y.to_vec();
        reduced.remove(i);
        let deleted = linear(&[], &reduced, &design).unwrap();
        close(deleted.coefficients[0], mean);
        close(distances[i].unwrap(), distance);
    }
}

#[test]
fn mean_prediction_matches_predict_lm_and_hc0_quadratic_form() {
    let x = [-2., -1., 0., 1., 2.];
    let y = [0., 0., 2., 3., 5.];
    // R stats 4.6.1 predict(lm(y~x), list(x=c(-2.35,0,1.1)),
    //                        interval="confidence", level=.83, se.fit=TRUE).
    let mut spec = spec(Covariance::Classical);
    spec.level = 0.83;
    let fit = linear(&x, &y, &spec).unwrap();
    let pred = predict(&fit, &[-2.35, 0., 1.1], &spec.names).unwrap();
    assert_eq!(pred.level, spec.level);
    close(pred.mean[0], -1.055);
    close(pred.std_errors[1], 0.2708012801545325);
    close(pred.lower[2], 2.813111760751279);
    close(pred.upper[0], -0.1106454597365163);
    spec.covariance = Covariance::Hc0;
    let fit = linear(&x, &y, &spec).unwrap();
    let pred = predict(&fit, &[-2., 2.], &spec.names).unwrap();
    close(pred.std_errors[0], 0.463033476111609);
    close(pred.std_errors[1], 0.29393876913398137);
}

#[test]
fn prediction_distinguishes_a_constant_from_a_named_slope_and_rejects_corrupt_inputs() {
    let mut spec = spec(Covariance::Classical);
    spec.intercept = false;
    spec.names = vec!["intercept".into()];
    let mut fit = linear(&[1., 2., 3.], &[1., 2., 4.], &spec).unwrap();
    let result = predict(&fit, &[2.], &spec.names).unwrap();
    close(result.mean[0], 2.4285714285714284);
    assert!(predict(&fit, &[], &[]).is_err());
    assert!(predict(&fit, &[1.], &["x".into()]).is_err());
    assert!(predict(&fit, &[f64::NAN], &spec.names).is_err());
    fit.design = LinearDesign::Absorbed;
    assert!(predict(&fit, &[1.], &spec.names).is_err());
    fit.design = LinearDesign::ThroughOrigin;
    fit.covariance.clear();
    assert!(predict(&fit, &[1.], &spec.names).is_err());
    spec.intercept = true;
    spec.names.clear();
    let fit = linear(&[], &[1., 2., 6.], &spec).unwrap();
    close(predict(&fit, &[], &[]).unwrap().mean[0], 3.);
}

#[test]
fn roundoff_alone_cannot_make_coefficient_tests_significant() {
    let mut model = spec(Covariance::Classical);
    let x = [-2., -1., 0., 1., 2.];
    for scale in [1., 1e-90, 1e90] {
        let y = x.map(|z| (1. + 3. * z) * scale);
        let fit = linear(&x, &y, &model).unwrap();
        assert_eq!(fit.p_values, [None, None]);
        let noisy = linear(&x, &[scale, -scale, scale, scale, scale], &model).unwrap();
        assert!(noisy.p_values.iter().all(Option::is_some));
    }
    let groups: Vec<i32> = (0..40).flat_map(|g| [g, g]).collect();
    let x: Vec<f64> = groups.iter().copied().map(f64::from).collect();
    let y: Vec<f64> = (0..40)
        .flat_map(|g| [f64::from(g), f64::from(g + 2)])
        .collect();
    model.covariance = Covariance::Cr1;
    model.clusters = Some(groups);
    let fit = linear(&x, &y, &model).unwrap();
    close(fit.rss, 80.);
    assert_eq!(fit.statistics, [None, None]);
    assert_eq!(fit.p_values, [None, None]);
    assert!(!fit.warnings.is_empty());
}

#[test]
fn score_support_is_specific_to_the_coefficient_and_estimator() {
    // The first column only loads on rows fitted exactly. On the other rows
    // its derivative vanishes but residuals of +/-1 remain.
    let x = [[1., 1., 1., -1.].repeat(100), [0., 1., 0., 1.].repeat(100)].concat();
    let y = [[10., -10.].repeat(100), [9., 11.].repeat(100)].concat();
    let mut model = LinearSpec {
        names: vec!["flag".into(), "trend".into()],
        intercept: false,
        ..spec(Covariance::Classical)
    };
    let pooled = linear(&x, &y, &model).unwrap();
    assert!(pooled.lower.iter().all(Option::is_some));

    for method in [
        Covariance::Hc0,
        Covariance::Hc1,
        Covariance::Hc2,
        Covariance::Hc3,
        Covariance::Cr1,
        Covariance::Cr1TwoWay,
    ] {
        let paired = matches!(method, Covariance::Cr1 | Covariance::Cr1TwoWay);
        model.covariance = method;
        model.clusters = paired.then(|| (0..400).map(|i| i / 2).collect());
        model.other_clusters = (method == Covariance::Cr1TwoWay).then(|| (0..400).collect());
        for weighted in [false, true] {
            model.weights = weighted.then(|| [vec![2.; 200], vec![1.; 200]].concat());
            let fit = linear(&x, &y, &model).unwrap();
            close(fit.coefficients[0], 0.);
            close(fit.coefficients[1], 10.);
            assert!(!fit.negligible_residuals);
            assert!(fit.warnings.iter().any(|w| w.contains("flag")));
            assert_eq!(
                (
                    fit.statistics[0],
                    fit.p_values[0],
                    fit.lower[0],
                    fit.upper[0]
                ),
                (None, None, None, None)
            );
            // The trend has nonzero row scores, but they cancel within pairs.
            assert_eq!(fit.statistics[1].is_none(), paired);
            assert_eq!(fit.upper[1].is_none(), paired);
            let mut noisy = y.clone();
            noisy[0] += 1e-6;
            noisy[2] -= 1e-6;
            let resolved = linear(&x, &noisy, &model).unwrap();
            assert!(resolved.statistics[0].is_some());
            assert!(resolved.lower[0].unwrap() < 0.);
            assert!(resolved.upper[0].unwrap() > 0.);
        }
    }
}

#[test]
fn instrumented_fit_and_first_stage_omit_unsupported_term_inference() {
    let z = [vec![1.; 200], vec![0.; 200]].concat();
    let x = [[1., -1.].repeat(100), vec![1.; 200]].concat();
    let y = [[10., -10.].repeat(100), [9., 11.].repeat(100)].concat();
    let d: Vec<_> = y.iter().zip(&z).map(|(a, b)| a + b).collect();
    let spec = finstack_quant_econ::IvSpec {
        controls: vec!["x".into()],
        instruments: vec!["flag".into()],
        treatment: "d".into(),
        intercept: false,
        covariance: Covariance::Hc1,
        level: 0.95,
        panel: None,
    };
    let result = finstack_quant_econ::iv(&x, &y, &d, &z, &spec).unwrap();
    assert!(result.first_stage.statistic.is_none());
    assert!(result.first_stage.unavailable.is_some());
    assert!(result.fit.statistics[0].is_some());
    assert!(result.fit.statistics[1].is_none());
    assert!(result.fit.lower[1].is_none());
    coefficient_table(&result.fit).unwrap();
}

#[test]
fn two_way_variance_requires_resolved_inclusion_exclusion() {
    let mut model = spec(Covariance::Cr0TwoWay);
    model.names.clear();
    model.clusters = Some(vec![0, 0, 1, 1]);
    model.other_clusters = Some(vec![0, 1, 0, 1]);
    // Each component is supported. Row, column and cell variances are
    // respectively 72/16, 128/16 and 200/16, leaving zero after subtraction.
    let fit = linear(&[], &[12., -6., -4., -2.], &model).unwrap();
    assert_eq!(fit.lower, [None]);
    assert_eq!(fit.upper, [None]);
    assert_eq!(fit.p_values, [None]);
    let supported = linear(&[], &[12. + 1e-7, -6., -4., -2.], &model).unwrap();
    assert!(supported.p_values[0].is_some());
}

#[test]
fn published_native_fit_can_be_reloaded_without_the_original_design() {
    let doc: serde_json::Value =
        serde_json::from_str(include_str!("../../schemas/econ/1/linear_fit.schema.json")).unwrap();
    let mut fit: finstack_quant_econ::LinearFit =
        serde_json::from_value(doc["examples"][0].clone()).unwrap();
    let columns = ["x".to_owned()];
    let result = predict(&fit, &[0., 2.], &columns).unwrap();
    close(result.mean[1], 4.6);
    close(result.std_errors[1], 0.29393876913398137);
    close(result.lower[0], fit.lower[0].unwrap());
    fit.std_errors[0] *= 1.000001;
    assert!(predict(&fit, &[1.], &columns).is_err());
}

#[test]
fn prediction_rejects_indefinite_and_unresolved_covariance_and_scales_before_squaring() {
    let y = [0., 0., 2., 3., 5.];
    let x = [-2., -1., 0., 1., 2.];
    let mut model = spec(Covariance::Hc0);
    let mut fit = linear(&x, &y, &model).unwrap();
    fit.covariance = vec![vec![1., 2.], vec![2., 1.]];
    fit.std_errors = vec![1., 1.];
    assert!(predict(&fit, &[1.], &model.names).is_err());
    for shift in [1e9, 1e10, 1e12] {
        let shifted = linear(&x.map(|z| z + shift), &y, &model).unwrap();
        assert!(predict(&shifted, &[shift], &model.names).is_err());
    }
    model.intercept = false;
    let fit = linear(&x, &y, &model).unwrap();
    let pred = predict(&fit, &[1e-200, 1e200], &model.names).unwrap();
    assert!((pred.std_errors[0] - 7.393240155709809e-201).abs() < 1e-211);
    assert!((pred.std_errors[1] - 7.393240155709809e+199).abs() < 1e189);
}

#[test]
fn coefficient_export_preserves_labels_nulls_level_and_full_precision() {
    let mut spec = spec(Covariance::Hc0);
    spec.names = vec!["μ,\"cost\"\nprice".into()];
    spec.level = 0.9;
    let mut fit = linear(&[-1., 0., 1.], &[3.; 3], &spec).unwrap();
    let table = coefficient_table(&fit).unwrap();
    assert_eq!(table.row_count, 2);
    assert_eq!(
        table.columns[0].data,
        TableColumnData::String(fit.names.clone())
    );
    assert_eq!(
        table.columns[1].data,
        TableColumnData::Float64(fit.coefficients.clone())
    );
    assert_eq!(
        table.columns[4].data,
        TableColumnData::NullableFloat64(vec![None; 2])
    );
    for column in &table.columns[5..7] {
        assert_eq!(column.data, TableColumnData::NullableFloat64(vec![None; 2]));
    }
    assert_eq!(
        table.columns[7].data,
        TableColumnData::Float64(vec![0.9; 2])
    );
    let wire = serde_json::to_vec(&table).unwrap();
    assert_eq!(table, serde_json::from_slice(&wire).unwrap());
    assert!(predict(&fit, &[0.], &spec.names).is_err());
    fit.lower[0] = Some(3.);
    assert!(coefficient_table(&fit).is_err());
    fit.upper[0] = Some(3.);
    assert!(coefficient_table(&fit).is_err());
    fit.upper.pop();
    assert!(coefficient_table(&fit).is_err());

    let mut non_exact = linear(&[-2., -1., 0., 1., 2.], &[0., 0., 2., 3., 5.], &spec).unwrap();
    non_exact.lower[0] = Some(100.0);
    assert!(predict(&non_exact, &[0.], &spec.names).is_err());
}

#[test]
fn two_way_covariance_counts_intersections_and_rejects_indefinite_estimates() {
    let mut model = spec(Covariance::Cr0TwoWay);
    model.names.clear();
    model.clusters = Some(vec![1, 1, 2, 2]);
    model.other_clusters = Some(vec![1, 2, 1, 2]);
    let y = [0., 0., 2., 2.];
    // Score sums of squares by partition are 8/16, 0, 4/16.
    let fit = linear(&[], &y, &model).unwrap();
    close(fit.covariance[0][0], 0.25);
    assert_eq!(fit.reference_df, 1);
    assert_eq!(fit.intersection_count, Some(4));
    model.covariance = Covariance::Cr1TwoWay;
    close(
        linear(&[], &y, &model).unwrap().covariance[0][0],
        0.6666666666666666,
    );
    // With alternating outcomes both marginal sums vanish, while cells
    // remain nonzero. A negative variance cannot be used for inference.
    let err = linear(&[], &[0., 2., 2., 0.], &model).unwrap_err();
    assert!(err.to_string().contains("two-way cluster covariance"));

    // Here both variances are positive (0.060 and 0.0116), but their
    // product is smaller than (-0.029)^2. Diagonal checks alone miss this.
    model.names = vec!["x".into()];
    model.covariance = Covariance::Cr0TwoWay;
    let err = linear(&[1., 2., 3., 4.], &[1., 0., 0., 0.], &model).unwrap_err();
    assert!(err.to_string().contains("two-way cluster covariance"));
    model.names.clear();

    for codes in [None, Some(vec![5; 4]), Some(vec![1, 2])] {
        model.other_clusters = codes;
        assert!(linear(&[], &y, &model).is_err());
    }
    model.other_clusters = Some(vec![1, 2, 1, 2]);
    model.covariance = Covariance::Cr0;
    assert!(linear(&[], &y, &model).is_err());
    model.clusters = None;
    model.covariance = Covariance::Cr0TwoWay;
    assert!(linear(&[], &y, &model).is_err());
}

#[test]
fn nested_or_coincident_clusters_reduce_to_the_coarser_one_way_fit() {
    let x = [-2., -1., 0., 1., 2., 3., 4., 6.];
    let y = [2., -3., 1., 3., 6., 1., -2., 7.];
    let coarse = vec![1, 1, 1, 1, 2, 2, 2, 2];
    for (one, two) in [
        (Covariance::Cr0, Covariance::Cr0TwoWay),
        (Covariance::Cr1, Covariance::Cr1TwoWay),
    ] {
        let mut model = spec(one);
        model.clusters = Some(coarse.clone());
        let reference = linear(&x, &y, &model).unwrap();
        model.covariance = two;
        for second in [
            vec![4, 4, 4, 4, -6, -6, -6, -6],
            vec![4, 4, 0, 0, 3, 3, 5, 5],
        ] {
            model.clusters = Some(coarse.clone());
            model.other_clusters = Some(second);
            for _ in 0..2 {
                let fit = linear(&x, &y, &model).unwrap();
                assert_eq!(fit.reference_df, reference.reference_df);
                assert_eq!(fit.covariance, reference.covariance);
                assert_eq!(fit.statistics, reference.statistics);
                std::mem::swap(&mut model.clusters, &mut model.other_clusters);
            }
        }
    }
}

#[test]
fn predict_rejects_active_unidentified_terms_and_allows_zero_inactive_terms() {
    let x = [[1., 1., 1., -1.].repeat(100), [0., 1., 0., 1.].repeat(100)].concat();
    let y = [[10., -10.].repeat(100), [9., 11.].repeat(100)].concat();
    let model = LinearSpec {
        names: vec!["flag".into(), "trend".into()],
        intercept: false,
        ..spec(Covariance::Hc0)
    };
    let fit = linear(&x, &y, &model).unwrap();
    assert!(fit.statistics[0].is_none());
    assert!(fit.statistics[1].is_some());
    assert!(predict(&fit, &[1.0, 1.0], &model.names).is_err());
    let allowed = predict(&fit, &[0.0, 2.0], &model.names).unwrap();
    close(allowed.mean[0], 20.0);
}

#[test]
fn classical_wls_and_chow_test_handle_extreme_scales() {
    let mut model = spec(Covariance::Classical);
    model.intercept = false;
    model.weights = Some(vec![1.0, 1.0, 1.0, 1e-220]);
    let wls = linear(
        &[1.0, 2.0, 3.0, 4.0],
        &[1e120, 2.1e120, 2.9e120, 4.0e120],
        &model,
    )
    .unwrap();
    assert!(wls.std_errors[0].is_finite() && wls.std_errors[0] > 0.0);

    let chow = finstack_quant_econ::chow_test(
        &[0., 1., 2., 3., 0., 1., 2., 3.],
        &[
            0.0,
            1.0,
            2.0,
            3.1,
            1e120,
            1e120 + 1.0,
            1e120 + 2.0,
            1e120 + 3.1,
        ],
        4,
        &spec(Covariance::Classical),
    )
    .unwrap();
    assert!(chow.statistic.is_finite() && chow.statistic > 0.0);
}
