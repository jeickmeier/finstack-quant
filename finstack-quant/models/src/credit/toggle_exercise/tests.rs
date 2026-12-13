use super::*;
use finstack_quant_core::math::random::Pcg64Rng;
use serde_json::json;

fn controls() -> EquityComparisonParams {
    EquityComparisonParams {
        paths: 10,
        steps: 4,
        horizon: 1.0,
        risk_free_rate: 0.0,
        asset_vol: 0.0,
        seed: u64::MAX,
        stream: 9_007_199_254_740_993,
        work_budget: 40,
    }
}

fn state(asset_value: f64, cash_outflow: f64, pik_addition: f64) -> CreditState {
    CreditState::new(CreditStateInput::EquityComparison {
        asset_value,
        debt: 100.0,
        cash_outflow,
        pik_addition,
    })
    .expect("valid decision")
}

#[test]
fn nested_grid_cannot_exceed_storage_even_with_sufficient_step_budget() {
    let params = EquityComparisonParams {
        paths: 1,
        steps: 32_000_000,
        work_budget: 32_000_000,
        ..controls()
    };
    assert!(ToggleExerciseModel::equity_comparison(params).is_err());
}

#[test]
fn both_actions_are_assessed_at_origin_and_ties_choose_cash() {
    let model = ToggleExerciseModel::equity_comparison(controls()).expect("model");
    for v in [104.0, 105.0, 105.0_f64.next_up()] {
        let result = model.compare_equity(&state(v, 5.0, 5.0)).expect("decision");
        assert_eq!(
            (result.cash_breached, result.pik_breached),
            (v <= 105.0, v <= 105.0)
        );
        assert_eq!(result.mean_difference, 0.0);
        assert!(!result.should_pik);
    }
    let result = model
        .compare_equity(&state(104.0, 5.0, 3.0))
        .expect("decision");
    assert!(result.cash_breached && !result.pik_breached && result.should_pik);
    assert!((result.mean_difference - 1.0).abs() < 1e-13);
}

#[test]
fn deterministic_paired_payoff_preserves_small_differences_and_knot_breaches() {
    for rate in [-0.1, 0.0, 0.1, 1e-18] {
        let params = EquityComparisonParams {
            risk_free_rate: rate,
            ..controls()
        };
        let model = ToggleExerciseModel::equity_comparison(params).expect("model");
        let result = model
            .compare_equity(&state(200.0, 5.0, 5.0))
            .expect("decision");
        assert!(
            (result.mean_difference - 5.0 * rate.exp_m1()).abs()
                <= 1e-15 * result.mean_difference.abs()
        );
        assert_eq!(result.should_pik, rate > 0.0);
    }
    let model = ToggleExerciseModel::equity_comparison(EquityComparisonParams {
        risk_free_rate: -1.0,
        ..controls()
    })
    .expect("model");
    let result = model
        .compare_equity(&state(110.0, 5.0, 3.0))
        .expect("both hit");
    assert!(!result.should_pik && !result.cash_breached && !result.pik_breached);
    assert_eq!(result.mean_difference, 0.0);
}

#[test]
fn one_path_major_pcg_stream_drives_both_actions() {
    let params = EquityComparisonParams {
        asset_vol: 0.2,
        ..controls()
    };
    let model = ToggleExerciseModel::equity_comparison(params).expect("model");
    let mut rng = Pcg64Rng::new(params.seed, params.stream);
    let mut total = 0.0;
    for _ in 0..params.paths {
        let mut growth = 1.0;
        let (mut cash, mut pik) = (true, true);
        for _ in 0..params.steps {
            growth *= (-0.005 + 0.1 * rng.normal(0.0, 1.0).expect("draw")).exp();
            cash &= 109.0 * growth > 100.0;
            pik &= 114.0 * growth > 103.0;
        }
        if pik {
            total += 114.0 * growth - 103.0;
        }
        if cash {
            total -= 109.0 * growth - 100.0;
        }
    }
    let result = model
        .compare_equity(&state(114.0, 5.0, 3.0))
        .expect("replay");
    assert!((result.mean_difference - total / params.paths as f64).abs() < 1e-12);
    assert_eq!(result.controls, params);
    let wire = serde_json::to_value(&model).expect("wire");
    assert_eq!(wire["equity_comparison"]["seed"], u64::MAX.to_string());
    assert_eq!(
        serde_json::from_value::<ToggleExerciseModel>(wire).expect("restore"),
        model
    );
    assert!(model.for_decision(u64::MAX).is_err());
}

#[test]
fn reject_invalid_controls_on_authoring_and_restore() {
    for params in [
        EquityComparisonParams {
            steps: 0,
            ..controls()
        },
        EquityComparisonParams {
            paths: 0,
            ..controls()
        },
        EquityComparisonParams {
            work_budget: 39,
            ..controls()
        },
        EquityComparisonParams {
            paths: usize::MAX,
            ..controls()
        },
        EquityComparisonParams {
            horizon: 0.0,
            ..controls()
        },
        EquityComparisonParams {
            asset_vol: -0.1,
            ..controls()
        },
    ] {
        assert!(ToggleExerciseModel::equity_comparison(params).is_err());
        assert!(
            serde_json::from_value::<ToggleExerciseModel>(json!({"equity_comparison":params}))
                .is_err()
        );
    }
    assert!(
        serde_json::from_value::<ToggleExerciseModel>(json!({"optimal_exercise":controls()}))
            .is_err()
    );
    let mut wire = json!({"equity_comparison":controls()});
    wire["equity_comparison"]["extra"] = json!(0);
    assert!(serde_json::from_value::<ToggleExerciseModel>(wire).is_err());
}

#[test]
fn only_logistic_rules_take_uniforms_and_feature_basis_is_required() {
    let variable = CreditStateVariable::Leverage;
    let feature = |value: f64| {
        CreditState::new(CreditStateInput::Feature {
            variable,
            value,
            basis: "debt / assets".into(),
        })
    };
    let observed = feature(0.5).expect("feature");
    assert!(feature(-1.0).is_err());
    let threshold = ToggleExerciseModel::threshold(variable, 0.5, ThresholdDirection::Above)
        .expect("threshold");
    assert!(!threshold.should_pik(&observed, None).expect("equal"));
    assert!(
        threshold
            .should_pik(&feature(0.6).expect("feature"), Some(f64::NAN))
            .expect("draw irrelevant")
    );
    let logistic = ToggleExerciseModel::stochastic(variable, -1000.0, 0.0).expect("logit");
    assert!(
        logistic
            .should_pik(&observed, Some(0.0))
            .expect("positive tail")
    );
    for u in [None, Some(-1.0), Some(1.0), Some(f64::NAN)] {
        assert!(logistic.should_pik(&observed, u).is_err());
    }
    assert!(
        logistic
            .should_pik(&state(200.0, 5.0, 3.0), Some(0.5))
            .is_err()
    );
    assert!(
        serde_json::from_value::<CreditState>(
            json!({"type":"feature","variable":"distance_to_default","basis":"terminal"})
        )
        .is_err()
    );
    assert!(
        serde_json::from_value::<CreditState>(
            json!({"type":"feature","variable":"leverage","value":-1.0,"basis":"debt / assets"})
        )
        .is_err()
    );
}

#[test]
fn signed_distance_and_hazard_rules_consume_only_the_selected_observation() {
    use finstack_quant_core::wire::serde_parse;
    let distance = serde_parse::<CreditStateVariable>("distance_to_default").expect("distance");
    let hazard = serde_parse::<CreditStateVariable>("hazard_rate").expect("hazard");
    let below = serde_parse::<ThresholdDirection>("below").expect("below");
    let rule = ToggleExerciseModel::threshold(distance, 0.0, below).expect("distance rule");
    let observation = |variable, value, basis: &str| {
        CreditState::new(CreditStateInput::Feature {
            variable,
            value,
            basis: basis.into(),
        })
    };
    let signed = observation(distance, -0.01, "risk-neutral terminal GBM, 1y").expect("observed");
    assert!(rule.should_pik(&signed, None).expect("below"));
    assert!(observation(distance, 0.0, "   ").is_err());
    assert!(observation(hazard, -0.01, "annual intensity").is_err());
    let intensity = observation(hazard, 0.03, "annual intensity").expect("hazard");
    assert!(rule.should_pik(&intensity, None).is_err());
    let logistic = ToggleExerciseModel::stochastic(hazard, -2.0, 100.0).expect("logit");
    assert!(
        logistic
            .should_pik(&intensity, Some(0.5))
            .expect("positive log odds")
    );
    let low = observation(hazard, 0.01, "annual intensity").expect("hazard");
    assert!(
        !logistic
            .should_pik(&low, Some(0.5))
            .expect("negative log odds")
    );
    assert!(ToggleExerciseModel::threshold(distance, f64::NAN, below).is_err());
    assert!(ToggleExerciseModel::stochastic(hazard, 0.0, f64::INFINITY).is_err());
}

#[test]
fn extreme_horizon_obeys_explicit_work_and_propagates_arithmetic_failure() {
    let params = EquityComparisonParams {
        horizon: 1e308,
        steps: 1,
        paths: 1,
        work_budget: 1,
        ..controls()
    };
    let actions = state(200.0, 5.0, 3.0);
    let flat = ToggleExerciseModel::equity_comparison(params).expect("one step");
    assert_eq!(
        flat.compare_equity(&actions).expect("flat").mean_difference,
        2.0
    );
    let exploding = ToggleExerciseModel::equity_comparison(EquityComparisonParams {
        risk_free_rate: 10.0,
        ..params
    })
    .expect("finite controls");
    assert!(exploding.compare_equity(&actions).is_err());
    assert!(
        CreditState::new(CreditStateInput::EquityComparison {
            asset_value: f64::MAX,
            debt: f64::MAX,
            cash_outflow: 1.0,
            pik_addition: f64::MAX,
        })
        .is_err()
    );
}
