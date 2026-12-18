//! Strict serialization tests for dynamic term-structure models.

use finstack_quant_models::rates::dtsm::{
    DieboldLi, FactorTimeSeries, YieldForecast, YieldPanel, YieldPca, YieldPcaView,
    nelson_siegel_yields,
};
use nalgebra::{DMatrix, DVector};

fn panel() -> YieldPanel {
    let tenors = vec![1.0, 5.0, 10.0, 20.0];
    let yields = (0..30)
        .map(|t| {
            let x = t as f64;
            nelson_siegel_yields(
                0.7308,
                [
                    0.02 + 0.001 * (0.3 * x).sin(),
                    -0.01 + 0.002 * (0.7 * x).cos(),
                    0.005 + 0.003 * (1.1 * x).sin(),
                ],
                &tenors,
            )
            .unwrap()
        })
        .collect();
    YieldPanel::from_rows(tenors, yields, None).unwrap()
}

fn assert_strict_inbound<T>(value: &T)
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let json = serde_json::to_value(value).unwrap();
    let _: T = serde_json::from_value(json.clone()).unwrap();

    let mut tampered = json;
    tampered
        .as_object_mut()
        .expect("serialized state should be a JSON object")
        .insert("typo_field".to_string(), serde_json::json!(1));
    assert!(serde_json::from_value::<T>(tampered).is_err());
}

#[test]
fn diebold_li_rejects_unknown_fields() {
    let model = DieboldLi::new(None).unwrap();
    assert_strict_inbound(&model);
}

#[test]
fn diebold_li_rejects_invalid_lambda_on_deserialize() {
    let model = DieboldLi::new(None).unwrap();
    let mut json = serde_json::to_value(&model).unwrap();
    json.as_object_mut()
        .unwrap()
        .insert("lambda".to_string(), serde_json::json!(-1.0));
    assert!(serde_json::from_value::<DieboldLi>(json).is_err());
}

#[test]
fn validated_dtsm_states_round_trip_without_changing_forecasts_or_scenarios() {
    let panel = panel();
    let model = DieboldLi::new(None).unwrap().fit(&panel).unwrap();
    let forecast = model.forecast(2).unwrap();
    let pca = YieldPca::fit(&panel).unwrap();
    let view = pca.truncated(2).unwrap();
    assert_strict_inbound(&panel);
    assert_strict_inbound(model.factors().unwrap());
    assert_strict_inbound(&model);
    assert_strict_inbound(&forecast);
    assert_strict_inbound(&pca);
    assert_strict_inbound(&view);
    let restored: DieboldLi =
        serde_json::from_str(&serde_json::to_string(&model).unwrap()).unwrap();
    assert_eq!(restored.forecast(2).unwrap().yields, forecast.yields);
    let restored: YieldPca = serde_json::from_str(&serde_json::to_string(&pca).unwrap()).unwrap();
    assert_eq!(
        restored.scenario(&[1.0]).unwrap(),
        pca.scenario(&[1.0]).unwrap()
    );
}

#[test]
fn yield_panel_deserialization_rejects_constructor_invalid_shapes() {
    let empty = serde_json::json!({"yields": [[], 0, 0], "tenors": [1.0], "dates": null});
    assert!(serde_json::from_value::<YieldPanel>(empty).is_err());
    let mut value = serde_json::to_value(panel()).unwrap();
    value["tenors"] = serde_json::json!([1.0]);
    assert!(serde_json::from_value::<YieldPanel>(value).is_err());
}

#[test]
fn diebold_li_deserialization_rejects_incomplete_or_misaligned_fitted_state() {
    let model = DieboldLi::new(None).unwrap().fit(&panel()).unwrap();
    let value = serde_json::to_value(model).unwrap();
    for (field, replacement) in [
        ("innovation_root", serde_json::Value::Null),
        (
            "intercept",
            serde_json::to_value(DVector::<f64>::zeros(2)).unwrap(),
        ),
        (
            "phi",
            serde_json::to_value(DMatrix::<f64>::zeros(2, 2)).unwrap(),
        ),
        (
            "phi",
            serde_json::to_value(DMatrix::<f64>::identity(3, 3)).unwrap(),
        ),
        (
            "innovation_root",
            serde_json::to_value(DMatrix::<f64>::from_element(3, 3, 1.0)).unwrap(),
        ),
        (
            "innovation_root",
            serde_json::to_value(-DMatrix::<f64>::identity(3, 3)).unwrap(),
        ),
    ] {
        let mut invalid = value.clone();
        invalid["dynamics"][field] = replacement;
        assert!(
            serde_json::from_value::<DieboldLi>(invalid).is_err(),
            "accepted invalid {field}"
        );
    }
    let mut invalid = value.clone();
    invalid["tenors"] = serde_json::json!([1.0]);
    assert!(serde_json::from_value::<DieboldLi>(invalid).is_err());
    for rows in [5, 6] {
        let mut panel = panel();
        panel.yields = panel.yields.rows(0, rows).into_owned();
        let extracted = DieboldLi::new(None)
            .unwrap()
            .extract_factors(&panel)
            .unwrap();
        let mut invalid = serde_json::to_value(&extracted).unwrap();
        assert!(serde_json::from_value::<DieboldLi>(invalid.clone()).is_ok());
        invalid["dynamics"] = value["dynamics"].clone();
        if rows == 6 {
            invalid["factors"]["factors"] =
                serde_json::to_value(DMatrix::<f64>::zeros(6, 3)).unwrap();
        }
        assert!(serde_json::from_value::<DieboldLi>(invalid).is_err());
    }
    let mut invalid = value;
    invalid["factors"]["factors"] = serde_json::json!([[], 0, 3]);
    assert!(serde_json::from_value::<DieboldLi>(invalid).is_err());
}

#[test]
fn pca_restore_derives_diagnostics_and_checks_the_decomposition() {
    let fit = YieldPca::fit(&panel()).unwrap();
    let state = serde_json::to_value(&fit).unwrap();
    for field in ["eigenvalues", "variance_explained", "cumulative_variance"] {
        assert!(state.get(field).is_none());
        let mut forged = state.clone();
        forged[field] = serde_json::json!([0.0, 0.0, 0.0, 0.0]);
        assert!(serde_json::from_value::<YieldPca>(forged).is_err());
    }
    for field in ["loadings", "scores"] {
        let mut forged = state.clone();
        forged[field][0][0] = serde_json::json!(2.0);
        assert!(serde_json::from_value::<YieldPca>(forged).is_err());
    }
    let mut zero = state;
    zero["scores"] = serde_json::to_value(DMatrix::<f64>::zeros(29, 4)).unwrap();
    assert!(serde_json::from_value::<YieldPca>(zero).is_err());
    let view = fit.truncated(1).unwrap();
    assert!(view.cumulative_variance[0] < 1.0);
    let mut forged = serde_json::to_value(&view).unwrap();
    forged["cumulative_variance"][0] = serde_json::json!(1.0);
    assert!(serde_json::from_value::<YieldPcaView>(forged).is_err());
}

#[test]
fn undefined_fit_scores_round_trip_as_explicit_nulls() {
    let row = vec![0.01, 0.02, 0.02, 0.01];
    let mut changed = row.clone();
    changed[1] += 1e-16;
    let yields = YieldPanel::from_rows(vec![1.0, 2.0, 4.0, 8.0], vec![row, changed], None).unwrap();
    let model = DieboldLi::new(Some(std::f64::consts::LN_2))
        .unwrap()
        .extract_factors(&yields)
        .unwrap();
    let factors = model.factors().unwrap();
    let mut state = serde_json::to_value(factors).unwrap();
    assert!(state["r_squared"][0].is_null());
    assert!(state["r_squared"][1].as_f64().unwrap() < 0.0);
    assert_eq!(state.get("r_squared_avg"), Some(&serde_json::Value::Null));
    let restored: FactorTimeSeries = serde_json::from_value(state.clone()).unwrap();
    assert_eq!(restored.r_squared, factors.r_squared);
    state["r_squared_avg"] = serde_json::json!(1.0);
    assert!(serde_json::from_value::<FactorTimeSeries>(state.clone()).is_err());
    state.as_object_mut().unwrap().remove("r_squared_avg");
    assert!(serde_json::from_value::<FactorTimeSeries>(state).is_err());
}

#[test]
fn dtsm_results_reject_shapes_that_would_break_host_accessors() {
    let panel = panel();
    let model = DieboldLi::new(None).unwrap().fit(&panel).unwrap();
    let mut factors = serde_json::to_value(model.factors().unwrap()).unwrap();
    factors["factors"] = serde_json::to_value(DMatrix::<f64>::zeros(30, 2)).unwrap();
    assert!(serde_json::from_value::<FactorTimeSeries>(factors).is_err());

    let mut forecast = serde_json::to_value(model.forecast(1).unwrap()).unwrap();
    forecast["lower_95"] = serde_json::json!([]);
    assert!(serde_json::from_value::<YieldForecast>(forecast).is_err());

    let pca = YieldPca::fit(&panel).unwrap();
    let mut state = serde_json::to_value(&pca).unwrap();
    state["scores"] = serde_json::to_value(DMatrix::<f64>::zeros(29, 1)).unwrap();
    assert!(serde_json::from_value::<YieldPca>(state).is_err());
    let mut view = serde_json::to_value(pca.truncated(2).unwrap()).unwrap();
    view["loadings"][0] = serde_json::json!([]);
    assert!(serde_json::from_value::<YieldPcaView>(view).is_err());
}

#[test]
fn pca_orients_joint_scores_and_loadings_by_the_largest_tenor() {
    let changes = vec![vec![0.001, -0.002], vec![-0.001, 0.002], vec![0.0, 0.0]];
    let fit = YieldPca::fit_yield_changes(changes.clone(), vec![1.0, 5.0]).unwrap();
    let scenario = fit.scenario(&[1.0]).unwrap();
    for (observed, expected) in scenario.iter().zip(&changes[1]) {
        assert!((observed - expected).abs() < 1e-16);
    }
    let reconstructed = fit.reconstruct(1).unwrap();
    for (i, row) in changes.iter().enumerate() {
        for (j, original) in row.iter().enumerate() {
            assert!((reconstructed[(i, j)] - original).abs() < 1e-16);
        }
    }
    // The opposite orientation reconstructs the same data but reverses a shock.
    let mut saved = serde_json::to_value(&fit).unwrap();
    for (field, count) in [("loadings", 2), ("scores", 3)] {
        for index in 0..count {
            let entry = &mut saved[field][0][index];
            *entry = serde_json::json!(-entry.as_f64().unwrap());
        }
    }
    assert!(serde_json::from_value::<YieldPca>(saved).is_err());
}

#[test]
fn pca_centered_rank_bounds_omitted_mass_and_score_directions() {
    let fit = YieldPca::fit_yield_changes(
        vec![vec![0.001, 0.0005, 0.0], vec![-0.01, -0.001, 0.0]],
        vec![1.0, 2.0, 5.0],
    )
    .unwrap();
    assert_eq!(fit.components_for_threshold(1.0).unwrap(), 1);
    let mut view = fit.truncated(1).unwrap();
    view.total_variance *= 2.0;
    view.explained_variance_ratio[0] = 0.5;
    view.cumulative_variance[0] = 0.5;
    assert!(serde_json::from_value::<YieldPcaView>(serde_json::to_value(view).unwrap()).is_err());

    let changes = vec![
        vec![0.001, 0.0],
        vec![-0.001, 0.0],
        vec![0.001, 0.0],
        vec![-0.001, 0.0],
    ];
    let fit = YieldPca::fit_yield_changes(changes, vec![1.0, 5.0]).unwrap();
    for invalid in [[1e-17, -1e-17, 1e-17, -1e-17], [1e-17; 4]] {
        let mut saved = serde_json::to_value(&fit).unwrap();
        for (i, x) in invalid.into_iter().enumerate() {
            saved["scores"][0][4 + i] = serde_json::json!(x);
        }
        assert!(serde_json::from_value::<YieldPca>(saved).is_err());
    }
}

#[test]
fn pca_unresolved_axes_keep_variance_but_cannot_drive_scenarios() {
    let state = serde_json::json!({
        "tenors": [1.0, 2.0],
        "loadings": [[1.0, 0.0, 0.0, 1.0], 2, 2],
        "scores": [[1.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1e-17, -1e-17], 4, 2],
        "mean_origin": [[0.0, 0.0], 2, null],
        "mean_offset": [[0.0, 0.0], 2, null]
    });
    let fit = serde_json::from_value::<YieldPca>(state).unwrap();
    assert!(fit.variance_explained()[1] > 0.0);
    assert_eq!(fit.components_for_threshold(0.99).unwrap(), 1);
    assert!(fit.components_for_threshold(1.0).is_err());
    assert!(fit.scenario(&[0.0, 1.0]).is_err());
    assert_eq!(
        fit.scenario(&[1.0, 0.0]).unwrap(),
        fit.scenario(&[1.0]).unwrap()
    );
}

#[test]
fn pca_rejects_dependent_small_scores_and_unrepresentable_scenarios() {
    let mut state = serde_json::json!({
        "tenors":[1.0,2.0,3.0],
        "loadings":[[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0],3,3],
        "scores":[[1.0,-1.0,0.0,0.0,0.0,0.0,1e-8,-1e-8,0.0,0.0,5e-9,-5e-9],4,3],
        "mean_origin":[[0.0,0.0,0.0],3,null],
        "mean_offset":[[0.0,0.0,0.0],3,null]
    });
    // Axes 2 and 3 are perfectly correlated despite low absolute covariance.
    assert!(serde_json::from_value::<YieldPca>(state.clone()).is_err());
    state["scores"][0] = serde_json::json!([
        1.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1e-8, -1e-8, 0.0, 0.0, 0.0, 0.0
    ]);
    assert!(serde_json::from_value::<YieldPca>(state.clone()).is_ok());
    state["scores"][0][6] = serde_json::json!(1e-200);
    state["scores"][0][7] = serde_json::json!(-1e-200);
    assert!(serde_json::from_value::<YieldPca>(state).is_err());

    let fit =
        YieldPca::fit_yield_changes(vec![vec![-2.0, 0.0], vec![2.0, 0.0]], vec![1.0, 5.0]).unwrap();
    assert!(fit.scenario(&[f64::MAX]).is_err());
    assert!(
        fit.apply_scenario(&[f64::MAX, 0.0], &[f64::MAX / 4.0])
            .is_err()
    );
}

#[test]
fn pca_persisted_two_part_center_preserves_adjacent_floats_and_large_offsets() {
    let next = 0.001_f64.next_up();
    let changes = vec![vec![0.001, 0.0], vec![next, 0.0]];
    let fit = YieldPca::fit_yield_changes(changes, vec![1.0, 5.0]).unwrap();
    let restored: YieldPca = serde_json::from_slice(&serde_json::to_vec(&fit).unwrap()).unwrap();
    let rec = restored.reconstruct(2).unwrap();
    assert_eq!(rec[(0, 0)].to_bits(), 0.001_f64.to_bits());
    assert_eq!(rec[(0, 1)].to_bits(), 0.0_f64.to_bits());
    assert_eq!(rec[(1, 0)].to_bits(), next.to_bits());
    assert_eq!(rec[(1, 1)].to_bits(), 0.0_f64.to_bits());

    let big = YieldPca::fit_yield_changes(
        vec![vec![1.0e16, 0.0], vec![1.0e16 + 2.0, 1.0]],
        vec![1.0, 5.0],
    )
    .unwrap();
    assert!((big.eigenvalues()[0] - 2.5).abs() < 1e-12);
    let restored_big: YieldPca =
        serde_json::from_slice(&serde_json::to_vec(&big).unwrap()).unwrap();
    let rec_big = restored_big.reconstruct(2).unwrap();
    assert_eq!(rec_big[(0, 0)], 1.0e16);
    assert_eq!(rec_big[(1, 0)], 1.0e16 + 2.0);
    assert_eq!(rec_big[(1, 1)], 1.0);

    let mut bad_json = serde_json::to_value(&big).unwrap();
    bad_json["mean_origin"][0] = serde_json::json!([0.0]);
    assert!(serde_json::from_value::<YieldPca>(bad_json).is_err());

    let mut bad_view = fit.truncated(1).unwrap();
    bad_view.mean_offset[0] += 1.0;
    assert!(
        serde_json::from_value::<YieldPcaView>(serde_json::to_value(bad_view).unwrap()).is_err()
    );
}

#[test]
fn repeated_fit_cannot_be_restored_with_fabricated_perfect_scores() {
    let panel = YieldPanel::from_rows(
        vec![1.0, 2.0, 4.0, 8.0],
        vec![vec![0.01, 0.02, 0.02, 0.01]; 2],
        None,
    )
    .unwrap();
    let fit = DieboldLi::new(Some(std::f64::consts::LN_2))
        .unwrap()
        .extract_factors(&panel)
        .unwrap();
    let mut saved = serde_json::to_value(fit).unwrap();
    saved["factors"]["r_squared"] = serde_json::json!([1.0, 1.0, 1.0, 1.0]);
    saved["factors"]["r_squared_avg"] = serde_json::json!(1.0);
    assert!(serde_json::from_value::<DieboldLi>(saved).is_err());
}
