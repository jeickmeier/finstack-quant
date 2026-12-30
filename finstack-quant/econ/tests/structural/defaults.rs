//! Default policy tests track debt prices, borrower choices and reentry after default.
//! Independent controls from tests/reference/defaults.R and analytic decision problems.
use finstack_quant_core::{Error, Result};
use finstack_quant_econ::{
    BellmanMethod, BellmanSpec, CollocationImpulse, CollocationSpec, DefaultMethod,
    DefaultSimulation, DefaultSpec, ProjectionGrid, ProjectionTerm, bellman, collocation,
    sovereign_default,
};

fn close(actual: f64, expected: f64, tol: f64) {
    assert!(
        (actual - expected).abs() <= tol,
        "{actual} vs {expected}, tolerance {tol}"
    );
}

fn vector(actual: &[f64], expected: &[f64], tol: f64) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &e) in actual.iter().zip(expected) {
        close(a, e, tol);
    }
}

fn country() -> DefaultSpec {
    DefaultSpec {
        income: vec![1.],
        transition: vec![vec![1.]],
        default_output: vec![0.5],
        debt: vec![0., 0.1],
        discount: 0.8,
        risk_aversion: 1.,
        rate: 0.04,
        maturity: 1.,
        coupon: 0.,
        recovery: 0.,
        reentry: 0.25,
        lender_risk: 0.,
        method: DefaultMethod::Discrete,
        damping: 1.,
        tolerance: 1e-10,
        max_iterations: 300,
        simulation: None,
    }
}

#[test]
fn short_unit_payoff_and_price_alone_is_not_a_stopping_test() -> Result<()> {
    let mut spec = country();
    let fit = sovereign_default(&spec)?;
    vector(
        &fit.prices[0],
        &[0.9615384615384616, 0.9615384615384616],
        1e-12,
    );
    vector(&fit.revenue[0], &[0., 0.09615384615384616], 1e-12);
    vector(&fit.default_probability[0], &[0., 0.], 0.);
    close(fit.spread[0][1].expect("positive quote"), 0., 1e-12);
    assert!(fit.bellman_residual <= 1e-10);
    assert!(fit.pricing_residual <= 1e-10);
    // Safe prices throughout. Starting from zero continuation values the
    // first update issues 0.4 at zero debt, but the second chooses zero.
    spec.debt = vec![0., 0.4];
    spec.default_output = vec![0.01];
    spec.discount = 0.99;
    spec.max_iterations = 3000;
    let patient = sovereign_default(&spec)?;
    assert_eq!(patient.policy[0], [Some(0.), Some(0.)]);
    vector(&patient.values[0], &[0., -0.5108256237659907], 1e-8);
    spec.max_iterations = 2;
    assert!(matches!(
        sovereign_default(&spec),
        Err(Error::Computation(_))
    ));
    Ok(())
}

#[test]
fn high_debt_defaults_once_then_reenters_without_debt() -> Result<()> {
    let mut spec = country();
    spec.debt = vec![0., 2.];
    spec.default_output = vec![0.95];
    spec.reentry = 1.;
    spec.simulation = Some(DefaultSimulation {
        seed: 13,
        initial_income: 0,
        initial_debt: 1,
        periods: 4,
        burn_in: 0,
        before: 0,
        after: 2,
    });
    let fit = sovereign_default(&spec)?;
    vector(&fit.default_probability[0], &[0., 1.], 0.);
    assert_eq!(fit.spread[0][1], None);
    assert_eq!(fit.policy[0][1], None);
    let study = fit.study.expect("simulated");
    assert_eq!(study.defaults, 1);
    assert_eq!(study.events, 1);
    close(study.default_rate, 0.25, 0.);
    close(study.exclusion_share, 0.25, 0.);
    close(study.profile[0].consumption, 0.95, 1e-12);
    close(study.profile[0].debt_to_output, 2.1052631578947367, 1e-12);
    close(study.profile[1].consumption, 1., 1e-12);
    close(study.profile[2].debt_to_output, 0., 0.);
    Ok(())
}

fn markov() -> DefaultSpec {
    DefaultSpec {
        income: vec![0.7, 1.3],
        transition: vec![vec![0.8, 0.2], vec![0.3, 0.7]],
        default_output: vec![0.65, 0.9],
        debt: vec![0., 0.15, 0.45, 0.75],
        coupon: 0.04,
        recovery: 0.2,
        damping: 0.5,
        tolerance: 1e-11,
        max_iterations: 1500,
        ..country()
    }
}

#[test]
fn recovery_and_resale_match_stacked_policy_evaluation() -> Result<()> {
    let mut spec = markov();
    let short = sovereign_default(&spec)?;
    close(short.prices[0][3], 0.3461538461539161, 1e-10);
    close(short.prices[1][3], 0.730769230769257, 1e-10);
    vector(
        &short.values[0],
        &[
            -0.5613503744038388,
            -0.7034069678517212,
            -1.06765876858001,
            -1.0933788667743611,
        ],
        1e-9,
    );
    vector(&short.default_probability[0], &[0., 0., 0., 1.], 0.);
    assert_eq!(
        short.policy[1],
        [Some(0.15), Some(0.15), Some(0.45), Some(0.45)]
    );
    spec.lender_risk = 1.;
    spec.maturity = 0.5;
    spec.damping = 0.1;
    let long = sovereign_default(&spec)?;
    vector(
        &long.prices[0],
        &[
            0.9629629629628058,
            0.9629629629628058,
            0.2023854362837227,
            0.1805703575300929,
        ],
        1e-9,
    );
    vector(
        &long.prices[1],
        &[
            0.9629629629628058,
            0.9629629629628058,
            0.5805134680133804,
            0.4781313370446405,
        ],
        1e-9,
    );
    vector(
        &long.values[1],
        &[
            0.1607743006896991,
            0.04380341275660178,
            -0.220348162284964,
            -0.458892897132546,
        ],
        1e-9,
    );
    vector(
        &long.excluded,
        &[-1.199676915190421, -0.597758364373362],
        1e-9,
    );
    assert_eq!(long.policy[0], [Some(0.15), Some(0.15), None, None]);
    assert!(
        long.pricing_residual <= 1e-11
            && long.policy_residual <= 1e-11
            && long.bellman_residual <= 1e-11
    );
    Ok(())
}

#[test]
fn continuous_issuance_can_choose_between_nodes() -> Result<()> {
    let mut spec = country();
    spec.method = DefaultMethod::Interpolated;
    spec.debt = vec![0., 0.4];
    spec.discount = 0.95;
    spec.max_iterations = 1000;
    let fit = sovereign_default(&spec)?;
    vector(
        &fit.values[0],
        &[0.06339027809572541, -0.31008374150348367],
        2e-6,
    );
    close(
        fit.policy[0][0].expect("repayment"),
        0.08739470360814144,
        2e-6,
    );
    close(fit.policy[0][1].expect("repayment"), 0.4, 1e-12);
    Ok(())
}

#[test]
fn integrated_shocks_match_independent_quadrature_and_logit() -> Result<()> {
    let mut spec = country();
    spec.debt = vec![0., 0.2, 0.5];
    spec.discount = 0.65;
    spec.recovery = 0.2;
    spec.damping = 0.2;
    spec.max_iterations = 1000;
    spec.default_output = vec![0.85];
    spec.method = DefaultMethod::ChatterjeeEyigungor { width: 0.2 };
    let fit = sovereign_default(&spec)?;
    vector(
        &fit.values[0],
        &[
            0.1440901218522122,
            -0.04164747740986498,
            -0.2532528755248702,
        ],
        2e-8,
    );
    close(fit.default_probability[0][2], 0.7272602443072919, 2e-8);
    close(fit.prices[0][2], 0.4021075043790869, 2e-8);
    spec.method = DefaultMethod::TasteShocks {
        debt_scale: 0.075,
        default_scale: 0.09,
    };
    spec.default_output = vec![0.8];
    let fit = sovereign_default(&spec)?;
    vector(
        &fit.default_probability[0],
        &[
            0.0004411282896766293,
            0.002931515658669199,
            0.07758785807944858,
        ],
        2e-8,
    );
    vector(
        &fit.values[0],
        &[0.3806464634009156, 0.21019194273833566, -0.084638280378913],
        2e-8,
    );
    close(
        fit.policy[0][0].expect("repayment"),
        0.29492367558591126,
        2e-8,
    );
    close(fit.prices[0][2], 0.901855493785138, 2e-8);
    Ok(())
}

#[test]
fn uniform_utility_is_continuous_at_log_and_inverse_consumption() -> Result<()> {
    let mut spec = country();
    spec.debt = vec![0., 50.];
    spec.default_output = vec![0.01];
    spec.method = DefaultMethod::ChatterjeeEyigungor { width: 0.2 };
    for (g, expected) in [
        (1., -0.03374113494858306),
        (1.00000000000001, -0.03374113494858306),
        (2., -0.0683138513520548),
        (2.00000000000001, -0.0683138513520548),
    ] {
        spec.risk_aversion = g;
        let fit = sovereign_default(&spec)?;
        close(fit.values[0][0], expected, 1e-9);
        vector(&fit.default_probability[0], &[0., 1.], 0.);
    }
    Ok(())
}

#[test]
fn invalid_sovereign_controls_fail_closed() {
    for spec in [
        DefaultSpec {
            transition: vec![vec![0.9]],
            ..country()
        },
        DefaultSpec {
            debt: vec![0., 0.],
            ..country()
        },
        DefaultSpec {
            method: DefaultMethod::ChatterjeeEyigungor { width: 0. },
            ..country()
        },
        DefaultSpec {
            method: DefaultMethod::ChatterjeeEyigungor { width: 1. },
            ..country()
        },
        DefaultSpec {
            max_iterations: usize::MAX,
            ..country()
        },
    ] {
        assert!(matches!(
            sovereign_default(&spec),
            Err(Error::Validation(_))
        ));
    }
}

#[test]
fn anderson_accelerates_a_persistent_single_state() -> Result<()> {
    let spec = BellmanSpec {
        states: vec!["working".into()],
        actions: vec!["earn".into()],
        rewards: vec![1.],
        feasible: vec![true],
        transitions: vec![1.],
        discount: 0.99,
        method: BellmanMethod::Anderson,
        tolerance: 1e-10,
        max_iterations: 5,
    };
    let fit = bellman(&spec)?;
    close(fit.values[0], 100., 1e-8);
    assert!(fit.residual <= 1e-10);
    Ok(())
}

fn term(coefficient: f64, powers: &[usize]) -> ProjectionTerm {
    ProjectionTerm {
        coefficient,
        powers: powers.to_vec(),
    }
}

fn projection() -> CollocationSpec {
    CollocationSpec {
        states: vec!["capital".into()],
        control: "saving".into(),
        shocks: vec!["innovation".into()],
        bounds: vec![[-2., 2.]],
        control_bounds: [-2., 2.],
        reward: vec![
            term(0.75, &[2, 0, 0]),
            term(1., &[1, 1, 0]),
            term(-1., &[0, 2, 0]),
        ],
        transition: vec![vec![term(0.5, &[1, 0, 0]), term(0.25, &[0, 0, 1])]],
        discount: 0.5,
        grid: ProjectionGrid::Tensor,
        orders: vec![2],
        quadrature: 5,
        tolerance: 1e-9,
        max_iterations: 20,
        probes: vec![vec![0.5]],
        adaptive_refinements: 0,
        impulse: None,
    }
}

#[test]
fn normal_variance_and_analytic_discounted_polynomial() -> Result<()> {
    let fit = collocation(&projection())?;
    close(fit.quadrature_variance, 1., 1e-12);
    vector(&fit.probe_values, &[0.35714285714285715], 1e-11);
    vector(&fit.probe_policy, &[0.25], 1e-11);
    assert!(fit.accurate);
    assert_eq!(fit.domain_escapes, 0);
    Ok(())
}

#[test]
fn action_changes_next_state_and_matches_the_riccati_fixed_point() -> Result<()> {
    let mut s = projection();
    s.bounds = vec![[-1., 1.]];
    s.reward = vec![term(-1., &[2, 0, 0]), term(-1., &[0, 2, 0])];
    s.transition = vec![vec![term(1., &[1, 0, 0]), term(1., &[0, 1, 0])]];
    let fit = collocation(&s)?;
    close(fit.probe_values[0], -0.3535533905932738, 1e-9);
    close(fit.probe_policy[0], -0.20710678118654752, 1e-9);
    assert!(fit.accurate);
    Ok(())
}

#[test]
fn global_control_beats_the_negative_local_optimum_and_respects_the_cap() -> Result<()> {
    let mut s = projection();
    s.discount = 0.;
    s.reward = vec![
        term(-1., &[0, 4, 0]),
        term(1.75, &[0, 2, 0]),
        term(0.5, &[0, 1, 0]),
    ];
    let fit = collocation(&s)?;
    close(fit.probe_values[0], 1.25, 1e-11);
    close(fit.probe_policy[0], 1., 1e-11);
    assert!(fit.accurate);
    s.control_bounds = [-2., 0.75];
    let bounded = collocation(&s)?;
    close(bounded.probe_values[0], 1.04296875, 1e-11);
    close(bounded.probe_policy[0], 0.75, 1e-11);
    assert!(bounded.accurate);
    Ok(())
}

#[test]
fn smolyak_refines_only_the_curved_direction() -> Result<()> {
    let mut s = projection();
    s.states = vec!["x".into(), "y".into()];
    s.shocks = vec![];
    s.bounds = vec![[-1., 1.], [-1., 1.]];
    s.probes = vec![vec![0.5, 0.25]];
    s.reward = vec![
        term(1., &[4, 0, 0]),
        term(1., &[0, 2, 0]),
        term(-1., &[0, 0, 2]),
    ];
    s.transition = vec![vec![], vec![]];
    s.discount = 0.;
    s.grid = ProjectionGrid::Smolyak;
    s.orders = vec![1, 1];
    let coarse = collocation(&s)?;
    assert!(!coarse.accurate);
    close(coarse.bellman_error, 0.1875, 1e-11);
    s.adaptive_refinements = 1;
    let fit = collocation(&s)?;
    assert_eq!(fit.history.len(), 2);
    assert_eq!(fit.history[1].added, Some(vec![2, 0]));
    close(fit.history[0].bellman_error, 0.1875, 1e-11);
    close(fit.probe_values[0], 0.125, 1e-11);
    assert!(fit.accurate);
    s.orders = vec![2, 1];
    s.adaptive_refinements = 0;
    let direct = collocation(&s)?;
    assert_eq!(direct.nodes.len(), 7);
    close(direct.probe_values[0], 0.125, 1e-11);
    Ok(())
}

#[test]
fn escaped_transitions_and_common_path_nonlinear_impulses_are_visible() -> Result<()> {
    let mut s = projection();
    s.discount = 0.;
    s.transition = vec![vec![term(1., &[2, 0, 0]), term(0.25, &[0, 0, 1])]];
    s.impulse = Some(CollocationImpulse {
        initial: vec![0.],
        shock: vec![1.],
        paths: vec![vec![vec![0.], vec![0.]], vec![vec![1.], vec![0.]]],
    });
    let fit = collocation(&s)?;
    assert_eq!(fit.domain_escapes, 10);
    let response = fit.impulse.expect("response");
    vector(&response.control, &[0.125, 0.0625], 1e-11);
    vector(&response.states[0], &[0.25], 1e-11);
    vector(&response.states[1], &[0.125], 1e-11);
    Ok(())
}

#[test]
fn reject_collapsed_nodes_oversized_tensor_and_bad_powers() {
    let mut s = projection();
    s.bounds = vec![[1., 1.0000000000000002]];
    s.probes = vec![vec![1.]];
    assert!(matches!(collocation(&s), Err(Error::Validation(_))));
    s = projection();
    s.reward[0].powers = vec![1];
    assert!(matches!(collocation(&s), Err(Error::Validation(_))));
    s = projection();
    s.states = vec!["one".into(), "two".into(), "three".into()];
    s.bounds = vec![[-1., 1.]; 3];
    s.transition = vec![vec![]; 3];
    s.reward = vec![term(1., &[0, 0, 0, 1, 0])];
    s.orders = vec![12; 3];
    s.probes = vec![vec![0.; 3]];
    assert!(matches!(collocation(&s), Err(Error::Validation(_))));
}
