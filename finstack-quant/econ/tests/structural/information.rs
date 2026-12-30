//! Information allocation tests cover a scalar Gaussian channel, its shadow price and
//! capacity boundaries.
//! Fixed analytic and independent R controls in reference/information.md.
use finstack_quant_econ::{
    AttentionSpec, InformationBudget as Budget, InformationCohort, InformationFit as Fit,
    InformationHousehold, InformationRegime, InformationSpec as Spec, information, kalman,
};

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() <= 1e-9, "{actual} vs {expected}");
}

fn scalar(budget: Budget) -> Spec {
    Spec::Gaussian {
        prior: vec![vec![4.]],
        loss: vec![vec![1.]],
        budget,
        transition: None,
        discount: None,
        target: None,
    }
}

#[test]
fn one_bit_and_dual_price_match_the_scalar_channel() {
    for budget in [Budget::Bits(1.), Budget::Price(2.)] {
        let spec = scalar(budget);
        let Fit::Gaussian(fit) = information(&spec).unwrap() else {
            panic!("expected allocation")
        };
        near(fit.posterior[0][0], 1.);
        near(fit.gain[0][0], 0.75);
        near(fit.price, 2.);
        near(fit.bits.unwrap(), 1.);
        near(fit.innovation[0][0], 3.);
        near(fit.private_noise[0][0], 0.75);
        assert_eq!(fit.rank, 1);
        let system = fit.system.unwrap();
        let filtered = kalman(&[Some(1.)], &system).unwrap();
        near(filtered.filtered_mean[0], 1.);
        near(filtered.filtered_covariance[0], 1.);
        let encoded = serde_json::to_string(&spec).unwrap();
        assert_eq!(serde_json::from_str::<Spec>(&encoded).unwrap(), spec);
    }
}

#[test]
fn capacity_boundaries_and_invalid_inputs() {
    let Fit::Gaussian(none) = information(&scalar(Budget::Bits(0.))).unwrap() else {
        panic!("expected allocation")
    };
    near(none.posterior[0][0], 4.);
    near(none.gain[0][0], 0.);
    assert_eq!(none.slope, None);
    for budget in [Budget::Price(0.), Budget::Full] {
        let Fit::Gaussian(full) = information(&scalar(budget)).unwrap() else {
            panic!("expected allocation")
        };
        near(full.posterior[0][0], 0.);
        near(full.gain[0][0], 1.);
        assert_eq!(full.bits, None);
    }
    for budget in [Budget::Bits(-1.), Budget::Bits(1000.), Budget::Price(-1.)] {
        assert!(information(&scalar(budget)).is_err());
    }
    let indefinite = Spec::Gaussian {
        prior: vec![vec![1., 2.], vec![2., 1.]],
        loss: vec![vec![1., 0.], vec![0., 1.]],
        budget: Budget::Bits(1.),
        transition: None,
        discount: None,
        target: None,
    };
    assert!(information(&indefinite).is_err());
}

#[test]
fn correlated_principal_axes_receive_unequal_attention() {
    let spec = Spec::Gaussian {
        prior: vec![vec![2.5, 1.5], vec![1.5, 2.5]],
        loss: vec![vec![1., 0.], vec![0., 1.]],
        budget: Budget::Bits(2.),
        transition: None,
        discount: None,
        target: None,
    };
    let Fit::Gaussian(fit) = information(&spec).unwrap() else {
        panic!("expected allocation")
    };
    near(fit.posterior[0][0], 0.5);
    near(fit.posterior[1][1], 0.5);
    near(fit.posterior[0][1], 0.);
    near(fit.gain[0][0], 0.6875);
    near(fit.gain[1][0], 0.1875);
    near(fit.bits.unwrap(), 2.);
}

#[test]
fn anticipated_regimes_move_marginal_values_before_the_shock() {
    let spec = Spec::Dynamic {
        initial: vec![vec![4.]],
        transition: vec![vec![0.5]],
        discount: 0.8,
        loss: vec![vec![1.]],
        regimes: vec![
            InformationRegime {
                covariance: vec![vec![4.]],
                budget: Budget::Bits(1.),
            },
            InformationRegime {
                covariance: vec![vec![1.]],
                budget: Budget::Bits(0.),
            },
            InformationRegime {
                covariance: vec![vec![4.]],
                budget: Budget::Bits(1.),
            },
        ],
    };
    let Fit::Dynamic { path, terminal } = information(&spec).unwrap() else {
        panic!("expected path")
    };
    near(terminal.shadow[0][0], 0.2631578947368421);
    near(terminal.posterior[0][0], 1.0666666666666667);
    near(path[0].shadow[0][0], 0.3026315789473684);
    near(path[1].posterior[0][0], 1.25);
    near(path[2].posterior[0][0], 1.078125);
    assert!(path[0].residual <= 1e-11);
}

#[test]
fn consensus_slope_matches_long_r_simulation_and_hac_uses_matching_targets() {
    let model = Spec::Gaussian {
        prior: vec![vec![4.]],
        loss: vec![vec![1.]],
        budget: Budget::Bits(1.),
        transition: Some(vec![vec![0.6]]),
        discount: Some(0.9),
        target: Some(vec![0.6]),
    };
    let Fit::Gaussian(fit) = information(&model).unwrap() else {
        panic!("expected allocation")
    };
    let slope = fit.slope.unwrap();
    near(slope, 0.3333333333333333);
    assert!((slope - 0.33126022669257904).abs() < 0.015);
    let sample = Spec::Revisions {
        previous: vec![0.; 8],
        current: vec![2., 1., -2., 0., 1., -1., 1., -2.],
        realized: vec![5., 2., -2., -2., 2., -2., 3., -3.],
        bandwidth: 1,
    };
    let report = information(&sample).unwrap();
    let encoded = serde_json::to_string(&report).unwrap();
    assert_eq!(serde_json::from_str::<Fit>(&encoded).unwrap(), report);
    let Fit::Revisions { fit: regression } = report else {
        panic!("expected regression")
    };
    near(regression.coefficients[0], 0.375);
    near(regression.coefficients[1], 0.8125);
    near(regression.covariance[1][1], 0.045257568359375);
}

#[test]
fn strategic_blocks_share_a_price_and_fail_on_explosive_feedback() {
    let spec = Spec::Strategic {
        prior: vec![vec![1.]],
        exposures: vec![vec![1.], vec![1.]],
        coupling: vec![vec![0., 0.5], vec![0.5, 0.]],
        weights: vec![1., 1.],
        budget: Budget::Bits(2.),
    };
    let Fit::Strategic {
        responses,
        bits,
        price,
        residual,
        ..
    } = information(&spec).unwrap()
    else {
        panic!("expected equilibrium")
    };
    near(responses[0][0], 1.2);
    near(responses[1][0], 1.2);
    near(price, 1.28);
    near(bits[0].unwrap(), 1.);
    assert!(residual <= 1e-11);
    let unstable = Spec::Strategic {
        prior: vec![vec![1.]],
        exposures: vec![vec![1.]],
        coupling: vec![vec![1.]],
        weights: vec![1.],
        budget: Budget::Full,
    };
    assert!(information(&unstable).is_err());
}

#[test]
fn household_news_and_discrete_actions_use_their_respective_constraints() {
    let household = InformationHousehold {
        mass: 1.,
        variance: 4.,
        exposure: 1.,
        curvature: 1.,
        budget: Budget::Price(2.),
        jacobian: vec![vec![1., 2.], vec![0., 1.]],
        choices: Some(AttentionSpec {
            choices: vec!["keep".into(), "adjust".into()],
            prior: vec![0.5, 0.5],
            price: Some(1.),
            values: vec![vec![1.0986122886681098, 0.], vec![0., 1.0986122886681098]],
            capacity: None,
            omit: None,
        }),
    };
    let spec = Spec::Household {
        persistence: 1.,
        households: vec![household],
    };
    let Fit::Household {
        gains,
        jacobian,
        choices,
    } = information(&spec).unwrap()
    else {
        panic!("expected households")
    };
    near(gains[0], 0.75);
    near(jacobian[0][1], 1.5);
    near(jacobian[1][1], 1.);
    near(
        choices[0].as_ref().unwrap().policy.probabilities[0][0],
        0.75,
    );
}

#[test]
fn household_transfer_news_reaches_the_attention_block() {
    use finstack_quant_econ::{HouseholdInput, HouseholdSpec, household};

    let fit = household(&HouseholdSpec {
        grid: vec![0., 0.25, 0.5, 1., 2., 4., 8.],
        income: vec![0.4, 1.4],
        transition: vec![vec![0.82, 0.18], vec![0.02, 0.98]],
        beta: 0.9,
        risk_aversion: 2.,
        rate: 0.02,
        market: None,
        search: None,
        initial: None,
        refinements: 0,
        horizon: 3,
        inputs: vec![HouseholdInput::Transfer],
        shocks: vec![],
        step: None,
        curvature_step: None,
    })
    .unwrap();
    let spec = Spec::Household {
        persistence: 1.,
        households: vec![InformationHousehold {
            mass: 1.,
            variance: 4.,
            exposure: 1.,
            curvature: 1.,
            budget: Budget::Bits(1.),
            jacobian: fit.jacobians[0].consumption.clone(),
            choices: None,
        }],
    };
    let Fit::Household { jacobian, .. } = information(&spec).unwrap() else {
        panic!("expected households")
    };
    assert!((jacobian[0][1] - 0.16444032215068274).abs() <= 2e-8);
    assert!((jacobian[1][1] - 0.25278289559060874).abs() <= 2e-8);
}

fn sticky(horizon: usize) -> Spec {
    Spec::Sticky {
        lag: vec![vec![0.25]],
        lead: vec![vec![0.2]],
        covariance: vec![vec![1.]],
        cohorts: vec![InformationCohort {
            probability: 0.5,
            loading: vec![vec![0.25]],
        }],
        horizon,
        observations: None,
    }
}

#[test]
fn cohort_recursion_matches_direct_stacked_equations_and_reports_short_tails() {
    let Fit::Sticky(fit) = information(&sticky(40)).unwrap() else {
        panic!("expected cohorts")
    };
    near(fit.weights[0][1], 0.75);
    near(fit.coefficients[0][0][0], 1.2382167328505296);
    near(fit.coefficients[1][0][0], 0.41719820622106646);
    near(fit.coefficients[5][0][0], 0.0071301923664995);
    assert!(!fit.truncated);
    let Fit::Sticky(short) = information(&sticky(2)).unwrap() else {
        panic!("expected cohorts")
    };
    assert!(short.truncated);
    assert!(information(&sticky(usize::MAX)).is_err());
}

#[test]
fn full_updating_whittle_and_time_domain_state_space() {
    let spec = Spec::Sticky {
        lag: vec![vec![0.]],
        lead: vec![vec![0.]],
        covariance: vec![vec![1.]],
        cohorts: vec![InformationCohort {
            probability: 1.,
            loading: vec![vec![0.5]],
        }],
        horizon: 1,
        observations: Some(vec![vec![-2.], vec![0.], vec![2.], vec![0.]]),
    };
    let Fit::Sticky(fit) = information(&spec).unwrap() else {
        panic!("expected cohorts")
    };
    near(fit.coefficients[0][0][0], 2.);
    near(fit.autocovariance[0][0][0], 4.);
    near(fit.whittle.unwrap(), -5.836257141293855);
    let filtered = kalman(&[Some(-2.), Some(0.), Some(2.), Some(0.)], &fit.system).unwrap();
    near(filtered.filtered_mean[0], -1.);
}

fn dispersed(common: f64, private: f64) -> Spec {
    Spec::Dispersed {
        transition: vec![vec![0.]],
        covariance: vec![vec![4.]],
        common: vec![vec![common]],
        private: vec![vec![private]],
        feedback: vec![vec![0.5]],
        horizon: 2,
        observations: None,
    }
}

#[test]
fn common_noise_moves_consensus_while_private_noise_averages_out() {
    for (common, private, response, variance) in [
        (0., 0., 1., 4.),
        (4., 0., 0.5, 2.),
        (0., 4., 0.3333333333333333, 0.4444444444444444),
    ] {
        let Fit::Dispersed(fit) = information(&dispersed(common, private)).unwrap() else {
            panic!("expected consensus")
        };
        near(fit.coefficients[0][0][0], response);
        near(fit.coefficients[0][0][1], response);
        near(fit.autocovariance[0][0][0], variance);
        near(fit.autocovariance[1][0][0], 0.);
        assert!(!fit.truncated);
    }
    assert!(information(&dispersed(1., -1.)).is_err());
    let history = Spec::Dispersed {
        transition: vec![vec![0.5]],
        covariance: vec![vec![3.]],
        common: vec![vec![4.]],
        private: vec![vec![0.]],
        feedback: vec![vec![0.5]],
        horizon: 2,
        observations: None,
    };
    let Fit::Dispersed(fit) = information(&history).unwrap() else {
        panic!("expected consensus")
    };
    near(fit.coefficients[0][0][0], 0.4666666666666667);
    near(fit.coefficients[1][0][0], 0.3666666666666667);
    near(fit.coefficients[1][0][1], 0.13333333333333333);
    near(fit.truncation, 0.18333333333333335);
    assert!(fit.truncated);
}

#[test]
fn solved_systems_feed_the_structural_gaussian_likelihood() {
    let mut systems = Vec::new();
    for variance in [1., 4.] {
        let spec = Spec::Sticky {
            lag: vec![vec![0.]],
            lead: vec![vec![0.]],
            covariance: vec![vec![variance]],
            cohorts: vec![InformationCohort {
                probability: 1.,
                loading: vec![vec![0.]],
            }],
            horizon: 1,
            observations: None,
        };
        let Fit::Sticky(fit) = information(&spec).unwrap() else {
            panic!("expected cohorts")
        };
        systems.push(fit.system);
    }
    let spec = Spec::Estimate {
        systems,
        observations: vec![
            vec![Some(-2.)],
            vec![Some(0.)],
            vec![None],
            vec![Some(2.)],
            vec![Some(0.)],
        ],
    };
    let Fit::Estimate {
        log_likelihoods,
        selected,
    } = information(&spec).unwrap()
    else {
        panic!("expected likelihood")
    };
    near(log_likelihoods[0], -7.675754132818692);
    near(log_likelihoods[1], -7.448342855058472);
    assert_eq!(selected, 1);
}

#[test]
fn nonunique_fixed_points_are_rejected_even_at_zero_residual() {
    let bubble = Spec::Sticky {
        lag: vec![vec![0.]],
        lead: vec![vec![1.]],
        covariance: vec![vec![1.]],
        cohorts: vec![InformationCohort {
            probability: 1.,
            loading: vec![vec![0.]],
        }],
        horizon: 2,
        observations: None,
    };
    assert!(information(&bubble).is_err());
    let public = Spec::Dispersed {
        transition: vec![vec![0.]],
        covariance: vec![vec![4.]],
        common: vec![vec![1.]],
        private: vec![vec![0.]],
        feedback: vec![vec![1.]],
        horizon: 2,
        observations: None,
    };
    assert!(information(&public).is_err());
}
