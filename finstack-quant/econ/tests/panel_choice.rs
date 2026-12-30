//! Binary panel checks compare pooled probabilities and the sample retained after
//! conditioning out entity effects.
//! Independent panel and attention controls documented in reference/panel_choice.md.
use finstack_quant_econ::{
    AttentionEnvironment, AttentionLogitSpec, AttentionSpec, PanelChoiceModel, PanelChoiceSpec,
    PanelLink, attention, attention_logit, panel_choice,
};

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} vs {expected}"
    );
}

#[test]
fn pooled_indices_reproduce_the_sample_proportion() {
    for (link, target) in [
        (PanelLink::Logit, 1.0986122886681098),
        (PanelLink::Probit, 0.6744897501960817),
    ] {
        let spec = PanelChoiceSpec {
            names: vec![],
            x: vec![vec![]; 4],
            y: vec![0, 1, 1, 1],
            entities: vec![1, 1, 2, 2],
            periods: vec![1, 2, 1, 2],
            link,
            model: PanelChoiceModel::Pooled,
            quadrature: None,
        };
        let fit = panel_choice(&spec).unwrap();
        assert_eq!(fit.names, ["intercept"]);
        close(fit.coefficients[0], target, 1e-6);
        close(fit.log_likelihood, -2.249340578475233, 1e-8);
        assert!(fit.sigma.is_none());
        for p in fit.probabilities.unwrap() {
            close(p, 0.75, 1e-6);
        }
    }
}

fn switching_pairs() -> PanelChoiceSpec {
    PanelChoiceSpec {
        names: vec!["x".into()],
        x: vec![
            vec![0.],
            vec![1.],
            vec![0.],
            vec![1.],
            vec![0.],
            vec![1.],
            vec![0.],
            vec![1.],
            vec![0.],
            vec![1.],
        ],
        y: vec![0, 1, 0, 1, 0, 1, 1, 0, 0, 0],
        entities: vec![1, 1, 2, 2, 3, 3, 4, 4, 5, 5],
        periods: vec![0, 1, 0, 1, 0, 1, 0, 1, 0, 1],
        link: PanelLink::Logit,
        model: PanelChoiceModel::Conditional,
        quadrature: None,
    }
}

#[test]
fn conditioning_excludes_only_constant_entities() {
    let fit = panel_choice(&switching_pairs()).unwrap();
    assert_eq!(fit.names, ["x"]);
    assert_eq!(fit.rows, [0, 1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(fit.dropped_entities, [5]);
    assert!(fit.probabilities.is_none());
    assert!(fit.marginal_effects.is_none() && fit.effect_std_errors.is_none());
    close(fit.coefficients[0], 1.0986122886681098, 1e-6);
    close(fit.std_errors[0], 1.1547005383792515, 1e-5);
    close(fit.log_likelihood, -2.249340578475233, 1e-8);
}

#[test]
fn conditioning_counts_every_two_success_subset() {
    let spec = PanelChoiceSpec {
        names: vec!["x".into()],
        x: vec![
            vec![0.],
            vec![0.],
            vec![1.],
            vec![0.],
            vec![0.],
            vec![1.],
            vec![0.],
            vec![0.],
            vec![1.],
        ],
        y: vec![1, 1, 0, 1, 0, 1, 0, 1, 1],
        entities: vec![1, 1, 1, 2, 2, 2, 3, 3, 3],
        periods: vec![1, 2, 3, 1, 2, 3, 1, 2, 3],
        link: PanelLink::Logit,
        model: PanelChoiceModel::Conditional,
        quadrature: None,
    };
    let fit = panel_choice(&spec).unwrap();
    close(fit.log_likelihood, -3.295836866004329, 1e-8);
    close(fit.coefficients[0], 0., 1e-6);
}

#[test]
fn reject_invalid_keys_models_and_separation() {
    let mut bad = switching_pairs();
    bad.periods[0] = 1;
    assert!(panel_choice(&bad).is_err());
    let mut bad = switching_pairs();
    bad.link = PanelLink::Probit;
    assert!(panel_choice(&bad).is_err());
    let mut bad = switching_pairs();
    bad.y = vec![0, 1, 0, 1, 0, 1, 0, 1, 0, 0];
    assert!(panel_choice(&bad).is_err());
    let mut bad = switching_pairs();
    bad.y[0] = 2;
    assert!(panel_choice(&bad).is_err());
    let mut bad = switching_pairs();
    bad.model = PanelChoiceModel::Random;
    bad.quadrature = Some(3);
    assert!(panel_choice(&bad).is_err());
}

#[test]
fn repeated_pairs_identify_gaussian_intercept_scale() {
    for (link, target) in [
        (PanelLink::Logit, 2.666677840621628),
        (PanelLink::Probit, 1.553414659746276),
    ] {
        let spec = PanelChoiceSpec {
            names: vec![],
            x: vec![vec![]; 16],
            y: vec![0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 0, 1, 1, 0],
            entities: vec![1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8],
            periods: vec![1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2],
            link,
            model: PanelChoiceModel::Random,
            quadrature: Some(20),
        };
        let fit = panel_choice(&spec).unwrap();
        close(fit.coefficients[0], 0., 1e-6);
        close(fit.log_likelihood, -10.043858601430028, 1e-8);
        close(fit.sigma.unwrap(), target, 1e-5);
        for p in fit.probabilities.unwrap() {
            close(p, 0.5, 1e-6);
        }
    }
}

#[test]
fn mundlak_uses_between_and_within_information() {
    for (link, target) in [
        (PanelLink::Logit, 2.666677840621628),
        (PanelLink::Probit, 1.553414659746276),
    ] {
        let spec = PanelChoiceSpec {
            names: vec!["x".into()],
            x: vec![
                vec![-1.5],
                vec![-0.5],
                vec![-1.5],
                vec![-0.5],
                vec![-1.5],
                vec![-0.5],
                vec![-1.5],
                vec![-0.5],
                vec![-1.5],
                vec![-0.5],
                vec![-1.5],
                vec![-0.5],
                vec![-1.5],
                vec![-0.5],
                vec![-1.5],
                vec![-0.5],
                vec![0.5],
                vec![1.5],
                vec![0.5],
                vec![1.5],
                vec![0.5],
                vec![1.5],
                vec![0.5],
                vec![1.5],
                vec![0.5],
                vec![1.5],
                vec![0.5],
                vec![1.5],
                vec![0.5],
                vec![1.5],
                vec![0.5],
                vec![1.5],
            ],
            y: vec![
                0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1,
                0, 1, 1, 0,
            ],
            entities: vec![
                1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
                13, 14, 14, 15, 15, 16, 16,
            ],
            periods: vec![
                1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2,
                1, 2, 1, 2,
            ],
            link,
            model: PanelChoiceModel::Correlated,
            quadrature: None,
        };
        let fit = panel_choice(&spec).unwrap();
        assert_eq!(fit.names, ["intercept", "x", "mean_x"]);
        for b in fit.coefficients {
            close(b, 0., 1e-6);
        }
        close(fit.sigma.unwrap(), target, 1e-5);
        close(fit.log_likelihood, -20.087717202860055, 1e-8);
    }
}

fn matching() -> AttentionSpec {
    AttentionSpec {
        choices: vec!["a".into(), "b".into()],
        prior: vec![0.5, 0.5],
        values: vec![vec![1.0986122886681098, 0.], vec![0., 1.0986122886681098]],
        price: Some(1.),
        capacity: None,
        omit: None,
    }
}

#[test]
fn price_and_capacity_recover_the_matching_policy() {
    let constrained = AttentionSpec {
        price: None,
        capacity: Some(0.130812035941137),
        ..matching()
    };
    for spec in [matching(), constrained] {
        let policy = attention(&spec).unwrap().policy;
        assert_eq!(policy.active, ["a", "b"]);
        close(policy.price, 1., 1e-9);
        close(policy.information, 0.130812035941137, 1e-9);
        close(policy.unconditional[0], 0.5, 1e-9);
        close(policy.unconditional[1], 0.5, 1e-9);
        close(policy.probabilities[0][0], 0.75, 1e-9);
        close(policy.probabilities[0][1], 0.25, 1e-9);
        close(policy.probabilities[1][0], 0.25, 1e-9);
        close(policy.probabilities[1][1], 0.75, 1e-9);
        assert!(policy.residual < 1e-9 && policy.optimality_gap < 1e-9);
    }
}

#[test]
fn deleting_an_option_can_move_log_odds() {
    let spec = AttentionSpec {
        choices: vec!["a".into(), "b".into(), "c".into()],
        prior: vec![0.4, 0.35, 0.25],
        values: vec![
            vec![1.3862943611198906, 0., 0.],
            vec![0., 1.3862943611198906, 0.],
            vec![0., 0., 1.3862943611198906],
        ],
        price: Some(1.),
        capacity: None,
        omit: Some("c".into()),
    };
    let fit = attention(&spec).unwrap();
    close(fit.policy.unconditional[0], 0.4666666666666667, 1e-9);
    let changed = fit.changed.unwrap();
    assert_eq!(changed.active, ["a", "b"]);
    close(changed.unconditional[0], 0.5555555555555556, 1e-9);
    close(fit.max_log_odds_change.unwrap(), 0.01801850550267828, 1e-9);
}

#[test]
fn dominated_choices_are_inactive_and_bad_priors_fail() {
    let spec = AttentionSpec {
        values: vec![vec![2., 1.], vec![3., 0.]],
        ..matching()
    };
    let policy = attention(&spec).unwrap().policy;
    assert_eq!(policy.active, ["a"]);
    close(policy.unconditional[1], 0., 1e-9);
    close(policy.information, 0., 1e-9);
    assert!(
        attention(&AttentionSpec {
            prior: vec![0.6, 0.6],
            ..matching()
        })
        .is_err()
    );
    assert!(
        attention(&AttentionSpec {
            capacity: Some(0.1),
            ..matching()
        })
        .is_err()
    );
    assert!(
        attention(&AttentionSpec {
            price: Some(-1.),
            ..matching()
        })
        .is_err()
    );
    assert!(
        attention(&AttentionSpec {
            omit: Some("missing".into()),
            ..matching()
        })
        .is_err()
    );
}

#[test]
fn utility_estimation_respects_environment_menu_order() {
    let mut spec = AttentionLogitSpec {
        names: vec!["match".into()],
        initial: vec![1.],
        price: 1.,
        environments: vec![
            AttentionEnvironment {
                choices: vec!["a".into(), "b".into()],
                prior: vec![0.5, 0.5],
                x: vec![vec![vec![1.], vec![0.]], vec![vec![0.], vec![1.]]],
                counts: vec![vec![3, 1], vec![1, 3]],
            },
            AttentionEnvironment {
                choices: vec!["b".into(), "a".into()],
                prior: vec![0.5, 0.5],
                x: vec![vec![vec![0.], vec![1.]], vec![vec![1.], vec![0.]]],
                counts: vec![vec![1, 3], vec![3, 1]],
            },
        ],
    };
    let fit = attention_logit(&spec).unwrap();
    close(fit.coefficients[0], 1.0986122886681098, 1e-6);
    close(fit.std_errors[0], 0.5773502691896257, 1e-5);
    close(fit.log_likelihood, -8.997362313900933, 1e-8);
    assert_eq!(fit.policies[1].choices, ["b", "a"]);
    close(fit.policies[1].probabilities[0][0], 0.25, 1e-6);
    spec.environments[0].x = vec![vec![vec![1.], vec![0.]], vec![vec![1.], vec![0.]]];
    assert!(attention_logit(&spec).is_err());
    spec.environments[0].counts.clear();
    assert!(attention_logit(&spec).is_err());
}

#[test]
fn different_mundlak_means_identify_separate_shift() {
    for (link, intercept, slope, sigma, effect, effect_se) in [
        (
            PanelLink::Logit,
            -0.34657359027997475,
            0.34657359027997475,
            1.3783849490336646,
            0.061946487705883735,
            0.07293687464578114,
        ),
        (
            PanelLink::Probit,
            -0.2061411372822753,
            0.2061411372822753,
            0.8210572400154297,
            0.06198631132817759,
            0.07308106794243663,
        ),
    ] {
        let spec = PanelChoiceSpec {
            names: vec!["x".into()],
            x: vec![
                vec![-1.],
                vec![1.],
                vec![-1.],
                vec![1.],
                vec![-1.],
                vec![1.],
                vec![-1.],
                vec![1.],
                vec![-1.],
                vec![1.],
                vec![-1.],
                vec![1.],
                vec![-1.],
                vec![1.],
                vec![-1.],
                vec![1.],
                vec![0.],
                vec![2.],
                vec![0.],
                vec![2.],
                vec![0.],
                vec![2.],
                vec![0.],
                vec![2.],
                vec![0.],
                vec![2.],
                vec![0.],
                vec![2.],
                vec![0.],
                vec![2.],
                vec![0.],
                vec![2.],
            ],
            y: vec![
                0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 1, 0, 1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 0, 1, 1, 0, 1, 1,
                1, 1, 1, 1,
            ],
            entities: vec![
                1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
                13, 14, 14, 15, 15, 16, 16,
            ],
            periods: vec![
                1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2,
                1, 2, 1, 2,
            ],
            link,
            model: PanelChoiceModel::Correlated,
            quadrature: None,
        };
        let fit = panel_choice(&spec).unwrap();
        close(fit.coefficients[0], intercept, 1e-6);
        close(fit.coefficients[1], slope, 1e-6);
        close(fit.coefficients[2], slope, 1e-6);
        close(fit.sigma.unwrap(), sigma, 1e-5);
        close(fit.marginal_effects.unwrap()[0], effect, 1e-6);
        close(fit.effect_std_errors.unwrap()[0], effect_se, 1e-5);
        close(fit.log_likelihood, -21.134213490389154, 1e-8);
    }
}

#[test]
fn subjective_state_prior_is_independent_of_observed_sample_counts() {
    let spec = AttentionLogitSpec {
        names: vec!["match".into()],
        initial: vec![1.],
        price: 1.,
        environments: vec![AttentionEnvironment {
            choices: vec!["a".into(), "b".into()],
            prior: vec![0.4, 0.6],
            x: vec![vec![vec![1.], vec![0.]], vec![vec![0.], vec![1.]]],
            counts: vec![vec![9, 7], vec![1, 7]],
        }],
    };
    let fit = attention_logit(&spec).unwrap();
    close(fit.coefficients[0], 1.0986122886681098, 1e-6);
    close(fit.policies[0].unconditional[0], 0.3, 1e-6);
    close(fit.policies[0].unconditional[1], 0.7, 1e-6);
    close(fit.log_likelihood, -13.979188606474825, 1e-8);
}

#[test]
fn unidentified_and_perfectly_predicting_utility_slopes_fail() {
    let mut spec = AttentionLogitSpec {
        names: vec!["match".into()],
        initial: vec![1.],
        price: 1.,
        environments: vec![AttentionEnvironment {
            choices: vec!["a".into(), "b".into()],
            prior: vec![0.5, 0.5],
            x: vec![vec![vec![1.], vec![0.]], vec![vec![0.], vec![1.]]],
            counts: vec![vec![5, 0], vec![0, 5]],
        }],
    };
    assert!(attention_logit(&spec).is_err());
    spec.environments[0].x = vec![vec![vec![1.], vec![1.]], vec![vec![2.], vec![2.]]];
    assert!(attention_logit(&spec).is_err());
}

#[test]
fn unrelated_large_fixed_offsets_do_not_obscure_switching_pairs() {
    let spec = PanelChoiceSpec {
        names: vec!["x".into()],
        x: vec![
            vec![1e12],
            vec![1000000000001.],
            vec![0.],
            vec![1.],
            vec![0.],
            vec![1.],
            vec![0.],
            vec![1.],
            vec![1e99],
            vec![1e99],
        ],
        y: vec![0, 1, 0, 1, 0, 1, 1, 0, 0, 0],
        entities: vec![i32::MIN, i32::MIN, 2, 2, 3, 3, 4, 4, i32::MAX, i32::MAX],
        periods: vec![i32::MIN, i32::MAX, 0, 1, 0, 1, 0, 1, 0, 1],
        link: PanelLink::Logit,
        model: PanelChoiceModel::Conditional,
        quadrature: None,
    };
    let fit = panel_choice(&spec).unwrap();
    assert_eq!(fit.dropped_entities, [i32::MAX]);
    close(fit.coefficients[0], 1.0986122886681098, 1e-6);
}
