//! Perturbation tests check linear responses at both orders and multiplicities of repeated
//! indices in cubic terms.
//! Independent scalar benchmarks and tolerances in reference/perturb.md.

use finstack_quant_core::Result;
use finstack_quant_econ::{
    ModelEquation,
    ModelOp::{self, *},
    ModelSpec, ModelVariable, PerturbationSpec, PolicySpec, perturbation,
};

fn input(residual: Vec<ModelOp>) -> PerturbationSpec {
    PerturbationSpec {
        policy: PolicySpec::new(
            ModelSpec::builder()
                .variable(ModelVariable {
                    name: "x".into(),
                    ..Default::default()
                })
                .shock("e")
                .equation(ModelEquation {
                    label: "law".into(),
                    residual,
                    ..Default::default()
                }),
        ),
        order: 3,
        scale: 1.,
        initial: None,
        impulse: vec![1.],
        horizon: 3,
        paths: 1,
        seed: 42,
        innovations: Some(vec![0., 0., 0.]),
    }
}

fn forward() -> PerturbationSpec {
    PerturbationSpec {
        initial: Some(vec![0.25]),
        scale: 0.5,
        paths: 2,
        innovations: Some(vec![1., 0., -0.5, -1., 2., 0.5]),
        ..input(vec![
            Current("x".into()),
            Constant(1.125),
            Mul,
            Lag("x".into()),
            Constant(0.5),
            Mul,
            Sub,
            Shock("e".into()),
            Sub,
            Lead("x".into()),
            Constant(0.25),
            Mul,
            Sub,
            Lead("x".into()),
            Pow(2.),
            Constant(0.1),
            Mul,
            Sub,
            Lead("x".into()),
            Pow(3.),
            Constant(0.05),
            Mul,
            Sub,
        ])
    }
}

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 2e-10, "{actual} vs {expected}");
}
fn row(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &e) in actual.iter().zip(expected) {
        near(a, e);
    }
}
fn path(actual: &[Vec<f64>], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (a, &e) in actual.iter().zip(expected) {
        row(a, &[e]);
    }
}

#[test]
fn linear_policy_keeps_exact_responses_at_both_orders() -> Result<()> {
    let mut spec = input(vec![
        Current("x".into()),
        Lag("x".into()),
        Constant(0.8),
        Mul,
        Sub,
        Shock("e".into()),
        Constant(0.3),
        Mul,
        Sub,
    ]);
    for order in [2, 3] {
        spec.order = order;
        let fit = perturbation(&spec)?;
        row(&fit.quadratic[0], &[0., 0., 0.]);
        if order == 2 {
            assert!(fit.cubic_terms.is_empty());
            assert!(fit.cubic[0].is_empty());
        } else {
            row(&fit.cubic[0], &[0., 0., 0., 0.]);
        }
        row(&fit.risk, &[0.]);
        row(&fit.risk_slope[0], &[0., 0.]);
        path(&fit.response, &[0.3, 0.24, 0.192]);
        row(&fit.mean.expect("stationary mean"), &[0.]);
        path(&fit.covariance.expect("stationary variance"), &[0.25]);
    }
    spec.paths = 16;
    spec.innovations = None;
    path(&perturbation(&spec)?.response, &[0.3, 0.24, 0.192]);
    Ok(())
}

#[test]
fn repeated_indices_and_mixed_cubic_match_centered_directions() -> Result<()> {
    let spec = PerturbationSpec {
        initial: Some(vec![2.]),
        horizon: 1,
        innovations: Some(vec![3.]),
        ..input(vec![
            Current("x".into()),
            Lag("x".into()),
            Constant(0.5),
            Mul,
            Sub,
            Shock("e".into()),
            Sub,
            Lag("x".into()),
            Pow(2.),
            Constant(0.25),
            Mul,
            Sub,
            Lag("x".into()),
            Pow(3.),
            Constant(0.125),
            Mul,
            Sub,
            Lag("x".into()),
            Pow(2.),
            Shock("e".into()),
            Mul,
            Sub,
            Lag("x".into()),
            Shock("e".into()),
            Pow(2.),
            Mul,
            Constant(3.),
            Mul,
            Sub,
        ])
    };
    let fit = perturbation(&spec)?;
    assert_eq!(
        fit.quadratic_terms,
        vec![vec![0, 0], vec![0, 1], vec![1, 1]]
    );
    assert_eq!(
        fit.cubic_terms,
        vec![vec![0, 0, 0], vec![0, 0, 1], vec![0, 1, 1], vec![1, 1, 1]]
    );
    row(&fit.quadratic[0], &[0.25, 0., 0.]);
    row(&fit.cubic[0], &[0.125, 1., 3., 0.]);
    path(&fit.first, &[4.]);
    path(&fit.second, &[1.]);
    path(&fit.third, &[67.]);
    path(&fit.simulation, &[72.]);
    Ok(())
}

#[test]
fn solve_conditional_residual_and_average_paired_paths() -> Result<()> {
    let fit = perturbation(&forward())?;
    row(&fit.transition, &[0.5]);
    row(&fit.impact, &[1.]);
    row(
        &fit.quadratic[0],
        &[
            0.006666666666666664,
            0.026666666666666658,
            0.026666666666666658,
        ],
    );
    row(
        &fit.cubic[0],
        &[
            0.001075985663082437,
            0.006455913978494624,
            0.012911827956989249,
            0.0086078853046595,
        ],
    );
    row(&fit.risk, &[0.03555555555555556]);
    row(
        &fit.risk_slope[0],
        &[0.01543362348523639, 0.03086724697047277],
    );
    row(&fit.mean.expect("stationary mean"), &[0.08888888888888888]);
    path(
        &fit.covariance.expect("stationary variance"),
        &[0.3333333333333333],
    );
    path(&fit.first, &[0.625, 0.3125, -0.09375]);
    path(
        &fit.second,
        &[
            0.04597222222222219,
            0.06114583333333331,
            0.06636284722222223,
        ],
    );
    path(
        &fit.third,
        &[
            0.02139356385475339,
            0.020988590269777264,
            0.007440533469142036,
        ],
    );
    path(
        &fit.simulation,
        &[0.6923657860769756, 0.3946344236031106, -0.01994661930863573],
    );
    path(
        &fit.response,
        &[0.5307463026967059, 0.2861572140616999, 0.1504116453786376],
    );
    near(fit.residual, 0.);
    Ok(())
}

#[test]
fn second_order_risk_and_zero_noise_limit() -> Result<()> {
    let mut spec = forward();
    spec.order = 2;
    let fit = perturbation(&spec)?;
    row(&fit.risk, &[0.03555555555555556]);
    row(&fit.risk_slope[0], &[0., 0.]);
    path(
        &fit.second,
        &[
            0.04597222222222219,
            0.06114583333333331,
            0.06636284722222223,
        ],
    );
    path(&fit.third, &[0., 0., 0.]);
    spec.order = 3;
    spec.scale = 0.;
    let fit = perturbation(&spec)?;
    row(&fit.risk, &[0.]);
    row(&fit.risk_slope[0], &[0., 0.]);
    row(&fit.mean.expect("stationary mean"), &[0.]);
    path(&fit.covariance.expect("stationary variance"), &[0.]);
    path(&fit.response, &[0., 0., 0.]);
    Ok(())
}

#[test]
fn reject_indeterminacy_bad_draws_and_unbounded_work() {
    let indeterminate = input(vec![
        Current("x".into()),
        Lead("x".into()),
        Constant(1.2),
        Mul,
        Sub,
        Shock("e".into()),
        Sub,
    ]);
    assert!(perturbation(&indeterminate).is_err());
    assert!(
        perturbation(&PerturbationSpec {
            order: 4,
            ..forward()
        })
        .is_err()
    );
    assert!(
        perturbation(&PerturbationSpec {
            scale: -1.,
            ..forward()
        })
        .is_err()
    );
    assert!(
        perturbation(&PerturbationSpec {
            innovations: Some(vec![1.]),
            ..forward()
        })
        .is_err()
    );
    assert!(
        perturbation(&PerturbationSpec {
            horizon: usize::MAX,
            innovations: None,
            ..forward()
        })
        .is_err()
    );
    assert!(
        perturbation(&PerturbationSpec {
            paths: usize::MAX,
            innovations: None,
            ..forward()
        })
        .is_err()
    );
}

#[test]
fn distinct_axes_and_forward_variance_in_a_triangular_system() -> Result<()> {
    let mut spec = input(vec![
        Current("x".into()),
        Lag("x".into()),
        Constant(0.5),
        Mul,
        Sub,
        Shock("e".into()),
        Sub,
    ]);
    spec.policy.model = spec
        .policy
        .model
        .variable(ModelVariable {
            name: "y".into(),
            ..Default::default()
        })
        .shock("u")
        .equation(ModelEquation {
            label: "forecast".into(),
            residual: vec![
                Current("y".into()),
                Lead("x".into()),
                Pow(2.),
                Sub,
                Lead("x".into()),
                Pow(3.),
                Sub,
                Lag("x".into()),
                Shock("e".into()),
                Mul,
                Shock("u".into()),
                Mul,
                Sub,
            ],
            ..Default::default()
        });
    spec.initial = Some(vec![2., 0.]);
    spec.horizon = 2;
    spec.innovations = Some(vec![1., -1., 0., 0.]);
    spec.impulse = vec![1., 0.];
    let fit = perturbation(&spec)?;
    row(&fit.risk, &[0., 1.]);
    row(&fit.risk_slope[1], &[0.75, 0., 1.5, 0.]);
    assert_eq!(fit.cubic_terms[8], vec![0, 2, 3]);
    near(fit.cubic[1][8], 1.);
    row(&fit.simulation[0], &[2., 4.]);
    row(&fit.simulation[1], &[1., 2.875]);
    row(
        &fit.mean.expect("stationary mean"),
        &[0., 1.3333333333333333],
    );
    Ok(())
}

#[test]
fn new_keynesian_demand_innovation_preserves_all_four_responses() -> Result<()> {
    for order in [2, 3] {
        let fit = perturbation(&PerturbationSpec {
            policy: super::structural_policy::new_keynesian(1.5),
            order,
            scale: 1.,
            initial: None,
            impulse: vec![1., 0.],
            horizon: 3,
            paths: 1,
            seed: 42,
            innovations: Some(vec![0.; 6]),
        })?;
        row(&fit.response[0], &[0.01, 0.01, 0.0025, 0.00625]);
        row(&fit.response[1], &[0.005, 0.005, 0.00125, 0.003125]);
        row(&fit.response[2], &[0.0025, 0.0025, 0.000625, 0.0015625]);
        row(&fit.risk, &[0.; 4]);
    }
    Ok(())
}

#[test]
fn unit_root_retains_finite_paths_without_stationary_moments() -> Result<()> {
    let spec = input(vec![
        Current("x".into()),
        Lag("x".into()),
        Sub,
        Shock("e".into()),
        Sub,
    ]);
    let fit = perturbation(&spec)?;
    assert!(fit.mean.is_none());
    assert!(fit.covariance.is_none());
    path(&fit.response, &[1., 1., 1.]);
    Ok(())
}

#[test]
fn strict_level_bounds_apply_to_initial_baseline_and_paired_states() {
    let mut spec = PerturbationSpec {
        horizon: 1,
        innovations: Some(vec![0.]),
        impulse: vec![0.],
        ..input(vec![
            Current("x".into()),
            Constant(1.),
            Sub,
            Shock("e".into()),
            Sub,
        ])
    };
    spec.policy.model.variables[0].initial = 1.;
    spec.policy.model.variables[0].lower = Some(0.);
    spec.policy.model.variables[0].upper = Some(2.);
    spec.initial = Some(vec![-1.]);
    assert!(
        perturbation(&spec)
            .unwrap_err()
            .to_string()
            .contains("open domain")
    );
    spec.initial = None;
    spec.innovations = Some(vec![-2.]);
    assert!(
        perturbation(&spec)
            .unwrap_err()
            .to_string()
            .contains("open domain")
    );
    spec.innovations = Some(vec![0.]);
    spec.impulse = vec![1.];
    assert!(
        perturbation(&spec)
            .unwrap_err()
            .to_string()
            .contains("open domain")
    );
}

#[test]
fn cubic_expansion_cannot_cross_the_log_domain() -> Result<()> {
    let mut spec = PerturbationSpec {
        horizon: 1,
        innovations: Some(vec![-1.]),
        impulse: vec![0.],
        ..input(vec![Current("x".into()), Log, Shock("e".into()), Sub])
    };
    spec.policy.model.variables[0].initial = 1.;
    // A positive approximation is admissible even with truncation error.
    path(&perturbation(&spec)?.simulation, &[0.3333333333333333]);
    spec.innovations = Some(vec![-2.]);
    let err = perturbation(&spec).unwrap_err().to_string();
    assert!(
        err.contains("law") && err.contains("undefined operation"),
        "{err}"
    );
    Ok(())
}

#[test]
fn lead_domain_uses_the_next_draw_in_the_same_path() -> Result<()> {
    let mut spec = PerturbationSpec {
        order: 2,
        horizon: 2,
        paths: 2,
        innovations: Some(vec![0., 0., -2., 0.]),
        impulse: vec![0.],
        ..input(vec![
            Current("x".into()),
            Constant(1.),
            Sub,
            Shock("e".into()),
            Sub,
        ])
    };
    spec.policy.model.variables[0].initial = 1.;
    spec.policy.model = spec
        .policy
        .model
        .variable(ModelVariable {
            name: "forecast".into(),
            ..Default::default()
        })
        .equation(ModelEquation {
            label: "forecast_log".into(),
            residual: vec![Current("forecast".into()), Lead("x".into()), Log, Sub],
            ..Default::default()
        });
    // The first draw on path two cannot serve as a lead for path one.
    row(&perturbation(&spec)?.simulation[0], &[1., -0.5]);
    spec.innovations = Some(vec![0., 0., 0., -2.]);
    let err = perturbation(&spec).unwrap_err().to_string();
    assert!(
        err.contains("forecast_log") && err.contains("undefined operation"),
        "{err}"
    );
    Ok(())
}
