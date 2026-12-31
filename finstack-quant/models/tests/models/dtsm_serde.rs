//! Strict serialization tests for dynamic term-structure models.

use finstack_quant_models::rates::dtsm::{
    DieboldLi, FactorTimeSeries, YieldForecast, YieldPanel, YieldPca, YieldPcaView,
    nelson_siegel_yields,
};
use nalgebra::{DMatrix, DVector};

// The original 30 dates of synthetic Diebold–Li quotes were evaluated
// offline with Decimal(60) at lambda 0.7308 and tenors 1, 5, 10 and 20y.
fn panel_rows(count: usize) -> YieldPanel {
    let mut yields: Vec<Vec<f64>> =
        serde_json::from_str(include_str!("../fixtures/dtsm_serde_yields.json")).unwrap();
    assert_eq!(yields.len(), 30);
    yields.truncate(count);
    YieldPanel::from_rows(vec![1.0, 5.0, 10.0, 20.0], yields, None).unwrap()
}

fn panel() -> YieldPanel {
    panel_rows(30)
}

fn assert_rates(observed: &[f64], expected: &[f64]) {
    assert_eq!(observed.len(), expected.len());
    for (&value, &reference) in observed.iter().zip(expected) {
        assert!((value - reference).abs() < 1e-12, "{value} vs {reference}");
    }
}

#[test]
fn static_curve_matches_first_observation() {
    let yields =
        nelson_siegel_yields(0.7308, [0.02, -0.008, 0.005], &[1.0, 5.0, 10.0, 20.0]).unwrap();
    assert_rates(
        &yields,
        &[
            0.015463989538091952,
            0.019070799077954878,
            0.019586415293778255,
            0.01979474333103684,
        ],
    );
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
    let model = DieboldLi::new(0.7308).unwrap();
    assert_strict_inbound(&model);
}

#[test]
fn diebold_li_rejects_invalid_lambda_on_deserialize() {
    let model = DieboldLi::new(0.7308).unwrap();
    let mut json = serde_json::to_value(&model).unwrap();
    json.as_object_mut()
        .unwrap()
        .insert("lambda".to_string(), serde_json::json!(-1.0));
    assert!(serde_json::from_value::<DieboldLi>(json).is_err());
}

#[test]
fn validated_dtsm_states_round_trip_without_changing_forecasts_or_scenarios() {
    let panel = panel();
    let model = DieboldLi::new(0.7308)
        .unwrap()
        .fit(&panel, "indexed")
        .unwrap();
    let forecast = model.forecast(2).unwrap();
    let pca = YieldPca::fit(&panel, "indexed").unwrap();
    let view = pca.truncated(2).unwrap();
    // Independent NumPy least squares on the four-tenor observations,
    // then a two-period VAR forecast with 25 residual degrees of freedom.
    // The shock uses the leading eigenpair of the sample covariance of
    // first differences. 1e-12 allows binary64 decomposition roundoff.
    assert_rates(
        &forecast.factors,
        &[
            0.020695139660070038,
            -0.009744672319695438,
            0.0052446265143809585,
        ],
    );
    assert_rates(
        &forecast.yields,
        &[
            0.014977107068614885,
            0.019359711758085277,
            0.020076267789235432,
            0.020387252535619578,
        ],
    );
    assert_rates(
        &forecast.lower_95,
        &[
            0.012942661907931918,
            0.017975966254918863,
            0.01917003038415905,
            0.0197051042149273,
        ],
    );
    assert_rates(
        &forecast.upper_95,
        &[
            0.01701155222929785,
            0.02074345726125169,
            0.020982505194311815,
            0.021069400856311857,
        ],
    );
    assert_rates(
        &pca.scenario(&[1.0]).unwrap(),
        &[
            0.0008536287949742323,
            0.0006051451709485512,
            0.0003553204216183747,
            0.00020327979391005416,
        ],
    );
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
    let model = DieboldLi::new(0.7308)
        .unwrap()
        .fit(&panel(), "indexed")
        .unwrap();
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
        let panel = panel_rows(rows);
        let extracted = DieboldLi::new(0.7308)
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
    let fit = YieldPca::fit(&panel(), "indexed").unwrap();
    let state = serde_json::to_value(&fit).unwrap();
    for field in ["eigenvalues", "variance_explained", "cumulative_variance"] {
        assert!(state.get(field).is_none());
        let mut forged = state.clone();
        forged[field] = serde_json::json!([0.0, 0.0, 0.0, 0.0]);
        assert!(serde_json::from_value::<YieldPca>(forged).is_err());
    }
    for field in ["/loadings", "/spectrum/left"] {
        let mut forged = state.clone();
        forged.pointer_mut(field).unwrap()[0][0] = serde_json::json!(2.0);
        assert!(serde_json::from_value::<YieldPca>(forged).is_err());
    }
    let mut zero = state;
    zero["spectrum"]["left"] = serde_json::to_value(DMatrix::<f64>::zeros(29, 4)).unwrap();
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
    let changed = vec![0.01, 0.0200000000000001, 0.02, 0.01];
    let yields = YieldPanel::from_rows(vec![1.0, 2.0, 4.0, 8.0], vec![row, changed], None).unwrap();
    let model = DieboldLi::new(std::f64::consts::LN_2)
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
    let model = DieboldLi::new(0.7308)
        .unwrap()
        .fit(&panel, "indexed")
        .unwrap();
    let mut factors = serde_json::to_value(model.factors().unwrap()).unwrap();
    factors["factors"] = serde_json::to_value(DMatrix::<f64>::zeros(30, 2)).unwrap();
    assert!(serde_json::from_value::<FactorTimeSeries>(factors).is_err());

    let mut forecast = serde_json::to_value(model.forecast(1).unwrap()).unwrap();
    forecast["lower_95"] = serde_json::json!([]);
    assert!(serde_json::from_value::<YieldForecast>(forecast).is_err());

    let pca = YieldPca::fit(&panel, "indexed").unwrap();
    let mut state = serde_json::to_value(&pca).unwrap();
    state["spectrum"]["left"] = serde_json::to_value(DMatrix::<f64>::zeros(29, 1)).unwrap();
    assert!(serde_json::from_value::<YieldPca>(state).is_err());
    let mut view = serde_json::to_value(pca.truncated(2).unwrap()).unwrap();
    view["loadings"][0] = serde_json::json!([]);
    assert!(serde_json::from_value::<YieldPcaView>(view).is_err());
}

#[test]
fn pca_orients_joint_scores_and_loadings_by_the_largest_tenor() {
    let changes = vec![vec![0.001, -0.002], vec![-0.001, 0.002], vec![0.0, 0.0]];
    let fit =
        YieldPca::fit_yield_changes(changes.clone(), vec![1.0, 5.0], "indexed", None).unwrap();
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
    // Explicit opposite principal axis and scores for the three rows.
    saved["loadings"][0][0] = serde_json::json!(0.4472135954999579);
    saved["loadings"][0][1] = serde_json::json!(-0.8944271909999159);
    saved["spectrum"]["left"][0][0] = serde_json::json!(std::f64::consts::FRAC_1_SQRT_2);
    saved["spectrum"]["left"][0][1] = serde_json::json!(-std::f64::consts::FRAC_1_SQRT_2);
    saved["spectrum"]["left"][0][2] = serde_json::json!(0.0);
    assert!(serde_json::from_value::<YieldPca>(saved).is_err());
}

#[test]
fn pca_centered_rank_bounds_omitted_mass_and_score_directions() {
    let fit = YieldPca::fit_yield_changes(
        vec![vec![0.001, 0.0005, 0.0], vec![-0.01, -0.001, 0.0]],
        vec![1.0, 2.0, 5.0],
        "indexed",
        None,
    )
    .unwrap();
    assert_eq!(fit.components_for_threshold(1.0).unwrap(), 1);
    let mut view = fit.truncated(1).unwrap();
    view.total_variance = 0.00012325; // double the sample variance of the two rows
    view.explained_variance_ratio[0] = 0.5;
    view.cumulative_variance[0] = 0.5;
    assert!(serde_json::from_value::<YieldPcaView>(serde_json::to_value(view).unwrap()).is_err());

    let changes = vec![
        vec![0.001, 0.0],
        vec![-0.001, 0.0],
        vec![0.001, 0.0],
        vec![-0.001, 0.0],
    ];
    let fit = YieldPca::fit_yield_changes(changes, vec![1.0, 5.0], "indexed", None).unwrap();
    for invalid in [[1e-17, -1e-17, 1e-17, -1e-17], [1e-17; 4]] {
        let mut saved = serde_json::to_value(&fit).unwrap();
        for (i, x) in invalid.into_iter().enumerate() {
            saved["spectrum"]["left"][0][i] = serde_json::json!(x);
        }
        assert!(serde_json::from_value::<YieldPca>(saved).is_err());
    }
}

#[test]
fn pca_unresolved_axes_keep_variance_but_cannot_drive_scenarios() {
    let state = serde_json::json!({
        "tenors": [1.0, 2.0],
        "loadings": [[1.0, 0.0], 2, 1],
        "spectrum":{"exponent":1, "singular_values":[std::f64::consts::FRAC_1_SQRT_2,7.071067811865476e-18],
        "left":[[std::f64::consts::FRAC_1_SQRT_2,-std::f64::consts::FRAC_1_SQRT_2,0.0,0.0],4,1]},
        "cadence": "indexed",
        "mean_origin": [[0.0, 0.0], 2, null],
        "mean_offset": [[0.0, 0.0], 2, null]
    });
    let fit = serde_json::from_value::<YieldPca>(state).unwrap();
    assert_eq!(fit.num_components(), 1);
    assert_eq!(fit.components_for_threshold(0.99).unwrap(), 1);
    assert!(fit.components_for_threshold(1.0).is_err());
    assert!(fit.scenario(&[0.0, 1.0]).is_err());
    assert!(fit.scenario(&[1.0, 0.0]).is_err());
    assert!(fit.scenario(&[1.0]).is_ok());
    assert!(fit.truncated(2).is_err());
}

#[test]
fn pca_rejects_dependent_small_scores_and_unrepresentable_scenarios() {
    let mut state = serde_json::json!({
        "tenors":[1.0,2.0,3.0],
        "loadings":[[1.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,1.0],3,3],
        "spectrum":{"exponent":1,"singular_values":[std::f64::consts::FRAC_1_SQRT_2,7.071067811865476e-9,3.535533905932738e-9],
        "left":[[std::f64::consts::FRAC_1_SQRT_2,-std::f64::consts::FRAC_1_SQRT_2,0.0,0.0,0.0,0.0,std::f64::consts::FRAC_1_SQRT_2,-std::f64::consts::FRAC_1_SQRT_2,0.0,0.0,std::f64::consts::FRAC_1_SQRT_2,-std::f64::consts::FRAC_1_SQRT_2],4,3]},
        "cadence": "indexed",
        "mean_origin":[[0.0,0.0,0.0],3,null],
        "mean_offset":[[0.0,0.0,0.0],3,null]
    });
    // Axes 2 and 3 are perfectly correlated despite low absolute covariance.
    assert!(serde_json::from_value::<YieldPca>(state.clone()).is_err());
    // The missing third direction is the centered unit contrast of the two pairs.
    state["spectrum"]["left"][0] = serde_json::json!([
        std::f64::consts::FRAC_1_SQRT_2,
        -std::f64::consts::FRAC_1_SQRT_2,
        0.0,
        0.0,
        0.0,
        0.0,
        std::f64::consts::FRAC_1_SQRT_2,
        -std::f64::consts::FRAC_1_SQRT_2,
        0.5,
        0.5,
        -0.5,
        -0.5
    ]);
    assert!(serde_json::from_value::<YieldPca>(state.clone()).is_ok());
    state["spectrum"]["singular_values"][1] = serde_json::json!(1e-200);
    assert!(serde_json::from_value::<YieldPca>(state).is_err());

    let fit = YieldPca::fit_yield_changes(
        vec![vec![-2.0, 0.0], vec![2.0, 0.0]],
        vec![1.0, 5.0],
        "indexed",
        None,
    )
    .unwrap();
    assert!(fit.scenario(&[f64::MAX]).is_err());
    assert!(
        fit.apply_scenario(&[1.0, 5.0], &[f64::MAX, 0.0], &[f64::MAX / 4.0])
            .is_err()
    );
}

#[test]
fn pca_persisted_two_part_center_preserves_adjacent_floats_and_large_offsets() {
    let next = 0.001_f64.next_up();
    let changes = vec![vec![0.001, 0.0], vec![next, 0.0]];
    let fit = YieldPca::fit_yield_changes(changes, vec![1.0, 5.0], "indexed", None).unwrap();
    let restored: YieldPca = serde_json::from_slice(&serde_json::to_vec(&fit).unwrap()).unwrap();
    let rec = restored.reconstruct(1).unwrap();
    assert_eq!(rec[(0, 0)].to_bits(), 0.001_f64.to_bits());
    assert_eq!(rec[(0, 1)].to_bits(), 0.0_f64.to_bits());
    assert_eq!(rec[(1, 0)].to_bits(), next.to_bits());
    assert_eq!(rec[(1, 1)].to_bits(), 0.0_f64.to_bits());

    let big = YieldPca::fit_yield_changes(
        vec![vec![1.0e16, 0.0], vec![1.0e16 + 2.0, 1.0]],
        vec![1.0, 5.0],
        "indexed",
        None,
    )
    .unwrap();
    assert!((big.eigenvalues().unwrap()[0] - 2.5).abs() < 1e-12);
    let restored_big: YieldPca =
        serde_json::from_slice(&serde_json::to_vec(&big).unwrap()).unwrap();
    let rec_big = restored_big.reconstruct(1).unwrap();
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
    let fit = DieboldLi::new(std::f64::consts::LN_2)
        .unwrap()
        .extract_factors(&panel)
        .unwrap();
    let mut saved = serde_json::to_value(fit).unwrap();
    saved["factors"]["r_squared"] = serde_json::json!([1.0, 1.0, 1.0, 1.0]);
    saved["factors"]["r_squared_avg"] = serde_json::json!(1.0);
    assert!(serde_json::from_value::<DieboldLi>(saved).is_err());
}

#[test]
fn dated_change_endpoints_survive_fit_and_restore() {
    use time::macros::date;
    let changes = vec![vec![0.001, 0.0], vec![-0.001, 0.0]];
    let dates = vec![
        date!(2025 - 01 - 03),
        date!(2025 - 01 - 06),
        date!(2025 - 01 - 07),
    ];
    for cadence in ["indexed", "daily", "monthly"] {
        assert!(
            YieldPca::fit_yield_changes(
                changes.clone(),
                vec![1.0, 5.0],
                cadence,
                Some(dates.clone())
            )
            .is_err()
        );
    }
    let fit = YieldPca::fit_yield_changes(
        changes,
        vec![1.0, 5.0],
        "business:weekends_only",
        Some(dates),
    )
    .unwrap();
    let view = fit.truncated(1).unwrap();
    let mut wire = serde_json::to_value(&fit).unwrap();
    let stored = serde_json::to_value(&view).unwrap();
    assert_eq!(wire["dates"].as_array().unwrap().len(), 3);
    assert_eq!(stored["dates"], wire["dates"]);
    assert_eq!(stored["cadence"], "business:weekends_only");
    assert!(view.to_scores_table().is_ok());
    wire["cadence"] = serde_json::json!("daily");
    assert!(serde_json::from_value::<YieldPca>(wire).is_err());
}

#[test]
fn cadence_and_decay_are_checked_at_dynamic_fit_and_restore() {
    let input = panel();
    let model = DieboldLi::new(0.7308)
        .unwrap()
        .extract_factors(&input)
        .unwrap();
    assert!(model.clone().fit_var("daily").is_err());
    let fitted = model.fit_var("indexed").unwrap();
    let mut wire = serde_json::to_value(&fitted).unwrap();
    wire["cadence"] = serde_json::json!("monthly");
    assert!(serde_json::from_value::<DieboldLi>(wire).is_err());
    let extremes =
        YieldPanel::from_rows(vec![1.0], vec![vec![-f64::MAX], vec![f64::MAX]], None).unwrap();
    assert!(extremes.yield_changes().is_err());
}

#[test]
fn pca_variance_and_standard_deviation_have_independent_range() {
    // For paired opposites on one axis, the exact sample standard deviation
    // is sqrt(2) times either absolute change (decimal controls from record 28).
    for (change, expected, tolerance) in [
        (1.0e-200, 1.414213562373095e-200, 1.0e-214),
        (1.0e200, 1.414213562373095e200, 1.0e186),
    ] {
        let fit = YieldPca::fit_yield_changes(
            vec![vec![change, 0.0], vec![-change, 0.0]],
            vec![1.0, 5.0],
            "indexed",
            None,
        )
        .unwrap();
        assert!(fit.eigenvalues().is_err());
        assert_eq!(fit.variance_explained(), &[1.0]);
        let restored: YieldPca =
            serde_json::from_value(serde_json::to_value(&fit).unwrap()).unwrap();
        let scenario = restored.scenario(&[1.0]).unwrap();
        assert!((scenario[0] - expected).abs() < tolerance);
        assert_eq!(scenario[1], 0.0);
    }
}
