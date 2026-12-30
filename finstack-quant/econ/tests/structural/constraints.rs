//! Constrained paths cover binding floors, slack policies and agreement with the
//! unconstrained solution when bounds are inactive.
//! Fixed analytic and independent R controls from tests/reference/constraints.md.

use finstack_quant_core::Result;
use finstack_quant_econ::{
    MinimumBound, MinimumConstraint, MinimumSpec, ModelEquation, ModelOp::*, ModelSpec,
    ModelVariable, TransitionBound, TransitionMethod, TransitionShock, TransitionSpec,
    constrained_minimum, transition_path,
};

fn close(values: &[f64], expected: &[f64], tol: f64) {
    assert_eq!(values.len(), expected.len());
    for (&actual, &reference) in values.iter().zip(expected) {
        assert!((actual - reference).abs() <= tol, "{actual} vs {reference}");
    }
}

fn variable(name: &str) -> ModelVariable {
    ModelVariable {
        name: name.into(),
        initial: 0.,
        ..Default::default()
    }
}

fn event(shock: &str, date: usize, announced: usize, value: f64) -> TransitionShock {
    TransitionShock {
        shock: shock.into(),
        date,
        announced,
        value,
    }
}

fn floor() -> TransitionBound {
    TransitionBound {
        variable: "x".into(),
        equation: "law".into(),
        lower: Some(-1.),
        upper: None,
    }
}

fn scalar() -> TransitionSpec {
    TransitionSpec {
        model: ModelSpec::builder()
            .variable(variable("x"))
            .shock("e")
            .equation(ModelEquation {
                label: "law".into(),
                residual: vec![
                    Current("x".into()),
                    Lag("x".into()),
                    Constant(0.5),
                    Mul,
                    Sub,
                    Shock("e".into()),
                    Sub,
                ],
                ..Default::default()
            }),
        horizon: 3,
        method: TransitionMethod::OccBin,
        bounds: vec![floor()],
        shocks: vec![event("e", 0, 0, -2.)],
        ..Default::default()
    }
}

#[test]
fn binding_floor_and_implicit_slack_policy() -> Result<()> {
    let fit = transition_path(&scalar())?;
    assert_eq!(fit.active_dates, [vec![0]]);
    close(&fit.path[0], &[-1.], 1e-11);
    close(&fit.path[1], &[-0.5], 1e-11);
    close(&fit.path[2], &[-0.25], 1e-11);
    close(&fit.lower_multipliers[0], &[1.], 1e-11);
    close(&fit.terminal, &[-0.125], 1e-11);
    assert!(fit.max_error < 1e-11);
    assert!(fit.terminal_error < 1e-11);
    Ok(())
}

#[test]
fn slack_and_unconstrained_paths_recover_same_independent_solution() -> Result<()> {
    for spec in [
        TransitionSpec {
            initial: Some(vec![2.]),
            shocks: vec![event("e", 0, 0, 1.)],
            ..scalar()
        },
        TransitionSpec {
            initial: Some(vec![2.]),
            shocks: vec![event("e", 0, 0, 1.)],
            method: TransitionMethod::PerfectForesight,
            bounds: vec![],
            ..scalar()
        },
    ] {
        let fit = transition_path(&spec)?;
        close(&fit.path[0], &[2.], 1e-11);
        close(&fit.path[1], &[1.], 1e-11);
        close(&fit.path[2], &[0.5], 1e-11);
        assert!(fit.active_dates.iter().all(Vec::is_empty));
    }
    Ok(())
}

fn coupled() -> TransitionSpec {
    // Equation order differs from variable order.
    TransitionSpec {
        model: ModelSpec::builder()
            .variable(variable("x"))
            .variable(variable("y"))
            .shock("u")
            .shock("v")
            .equation(ModelEquation {
                label: "y_rule".into(),
                residual: vec![
                    Current("y".into()),
                    Lag("x".into()),
                    Constant(0.2),
                    Mul,
                    Sub,
                    Lag("y".into()),
                    Constant(0.3),
                    Mul,
                    Sub,
                    Lead("y".into()),
                    Constant(0.2),
                    Mul,
                    Sub,
                    Shock("v".into()),
                    Sub,
                ],
                ..Default::default()
            })
            .equation(ModelEquation {
                label: "law".into(),
                residual: vec![
                    Current("x".into()),
                    Lag("x".into()),
                    Constant(0.4),
                    Mul,
                    Sub,
                    Lag("y".into()),
                    Constant(0.1),
                    Mul,
                    Sub,
                    Lead("x".into()),
                    Constant(0.1),
                    Mul,
                    Sub,
                    Shock("u".into()),
                    Sub,
                ],
                ..Default::default()
            }),
        method: TransitionMethod::OccBin,
        horizon: 3,
        terminal: Some(vec![0., 0.]),
        bounds: vec![
            floor(),
            TransitionBound {
                variable: "y".into(),
                equation: "y_rule".into(),
                lower: None,
                upper: Some(1.),
            },
        ],
        shocks: vec![
            event("u", 0, 0, -3.),
            event("v", 0, 0, 2.),
            event("u", 1, 0, -1.),
        ],
        ..Default::default()
    }
}

#[test]
fn simultaneous_events_match_the_only_feasible_of_64_regimes() -> Result<()> {
    for method in [TransitionMethod::OccBin, TransitionMethod::Complementarity] {
        let fit = transition_path(&TransitionSpec {
            method,
            ..coupled()
        })?;
        assert_eq!(fit.active_dates, [vec![0, 1], vec![0]]);
        close(&fit.path[0], &[-1., 1.], 1e-11);
        close(&fit.path[1], &[-1., 0.06382978723404252], 1e-11);
        close(
            &fit.path[2],
            &[-0.39361702127659576, -0.18085106382978725],
            1e-11,
        );
        close(&fit.lower_multipliers[0], &[2.1, 0.], 1e-11);
        close(&fit.lower_multipliers[1], &[0.3393617021276596, 0.], 1e-11);
        close(&fit.upper_multipliers[0], &[0., 1.012765957446808], 1e-11);
        close(&fit.residuals[0], &[-1.012765957446808, 2.1], 1e-11);
        assert!(fit.max_error < 1e-11);
    }
    Ok(())
}

fn forward() -> TransitionSpec {
    TransitionSpec {
        model: ModelSpec::builder()
            .variable(variable("x"))
            .shock("e")
            .equation(ModelEquation {
                label: "law".into(),
                residual: vec![
                    Current("x".into()),
                    Lead("x".into()),
                    Constant(0.5),
                    Mul,
                    Sub,
                    Shock("e".into()),
                    Sub,
                ],
                ..Default::default()
            }),
        terminal: Some(vec![2.]),
        ..scalar()
    }
}

#[test]
fn announcements_change_prior_decisions_without_lookahead() -> Result<()> {
    let news = transition_path(&TransitionSpec {
        shocks: vec![event("e", 1, 0, 4.)],
        ..forward()
    })?;
    let surprise = transition_path(&TransitionSpec {
        shocks: vec![event("e", 1, 1, 4.)],
        ..forward()
    })?;
    close(&news.path[0], &[2.25], 1e-12);
    close(&news.leads[0], &[4.5], 1e-12);
    close(&surprise.path[0], &[0.25], 1e-12);
    close(&surprise.leads[0], &[0.5], 1e-12);
    close(&surprise.path[1], &[4.5], 1e-12);
    close(&surprise.path[2], &[1.], 1e-12);
    assert_eq!(surprise.vintages, [0, 1, 1]);
    assert!(surprise.max_error < 1e-11);
    Ok(())
}

#[test]
fn nonlinear_stacked_path_honors_both_boundaries() -> Result<()> {
    let spec = TransitionSpec {
        model: ModelSpec::builder()
            .variable(ModelVariable {
                initial: 1.,
                lower: Some(0.),
                ..variable("x")
            })
            .shock("e")
            .equation(ModelEquation {
                label: "nonlinear".into(),
                residual: vec![
                    Current("x".into()),
                    Pow(2.),
                    Lag("x".into()),
                    Constant(0.5),
                    Mul,
                    Sub,
                    Lead("x".into()),
                    Constant(0.25),
                    Mul,
                    Sub,
                    Constant(0.25),
                    Sub,
                    Shock("e".into()),
                    Sub,
                ],
                ..Default::default()
            }),
        method: TransitionMethod::PerfectForesight,
        horizon: 2,
        initial: Some(vec![2.]),
        terminal: Some(vec![3.]),
        shocks: vec![event("e", 0, 0, 2.), event("e", 1, 0, 7.)],
        tolerance: 1e-10,
        ..Default::default()
    };
    let fit = transition_path(&spec)?;
    close(&fit.path[0], &[2.], 1e-10);
    close(&fit.path[1], &[3.], 1e-10);
    close(&fit.terminal, &[3.], 1e-12);
    assert!(fit.max_error <= 1e-10);
    assert!(
        transition_path(&TransitionSpec {
            max_iterations: 1,
            ..spec
        })
        .is_err()
    );
    Ok(())
}

#[test]
fn projected_nonlinear_path_resolves_both_sides_and_open_domain() -> Result<()> {
    let spec = TransitionSpec {
        model: ModelSpec::builder()
            .variable(ModelVariable {
                initial: 1.,
                lower: Some(0.),
                ..variable("x")
            })
            .shock("e")
            .equation(ModelEquation {
                label: "law".into(),
                residual: vec![
                    Current("x".into()),
                    Pow(2.),
                    Constant(1.),
                    Sub,
                    Shock("e".into()),
                    Sub,
                ],
                ..Default::default()
            }),
        method: TransitionMethod::Complementarity,
        horizon: 3,
        shocks: vec![
            event("e", 0, 0, -2.),
            event("e", 1, 0, 8.),
            event("e", 2, 0, 1.25),
        ],
        bounds: vec![TransitionBound {
            lower: Some(0.5),
            upper: Some(2.),
            ..floor()
        }],
        ..Default::default()
    };
    let fit = transition_path(&spec)?;
    close(&fit.path[0], &[0.5], 1e-8);
    close(&fit.path[1], &[2.], 1e-8);
    close(&fit.path[2], &[1.5], 1e-8);
    close(&fit.lower_multipliers[0], &[1.25], 1e-8);
    close(&fit.upper_multipliers[1], &[5.], 1e-8);
    assert_eq!(fit.active_dates, [vec![0, 1]]);
    Ok(())
}

#[test]
fn cyclic_wrong_sign_pair_fails_closed() {
    let model = ModelSpec::builder()
        .variable(variable("x"))
        .shock("e")
        .equation(ModelEquation {
            label: "law".into(),
            residual: vec![Current("x".into()), Neg, Shock("e".into()), Sub],
            ..Default::default()
        });
    let spec = TransitionSpec {
        model,
        terminal: Some(vec![0.]),
        shocks: vec![event("e", 0, 0, 2.)],
        ..scalar()
    };
    assert!(
        matches!(transition_path(&spec),Err(finstack_quant_core::Error::Computation(message)) if message.contains("cycle"))
    );
    assert!(
        transition_path(&TransitionSpec {
            method: TransitionMethod::Complementarity,
            ..spec
        })
        .is_err()
    );
}

#[test]
fn rejects_bad_dates_mismatched_axes_bounds_and_truncation() {
    for case in [
        TransitionSpec {
            horizon: 1,
            ..scalar()
        },
        TransitionSpec {
            horizon: usize::MAX,
            ..scalar()
        },
        TransitionSpec {
            return_to_slack: Some(2),
            ..coupled()
        },
        TransitionSpec {
            terminal: Some(vec![-2.]),
            ..scalar()
        },
        TransitionSpec {
            initial: Some(vec![1., 2.]),
            ..scalar()
        },
        TransitionSpec {
            bounds: vec![TransitionBound {
                upper: Some(-2.),
                ..floor()
            }],
            ..scalar()
        },
        TransitionSpec {
            bounds: vec![TransitionBound {
                equation: "missing".into(),
                ..floor()
            }],
            ..scalar()
        },
        TransitionSpec {
            bounds: vec![floor(), floor()],
            ..coupled()
        },
        TransitionSpec {
            shocks: vec![event("e", 1, 2, 2.)],
            ..scalar()
        },
        TransitionSpec {
            shocks: vec![event("e", 3, 1, 2.)],
            ..scalar()
        },
        TransitionSpec {
            shocks: vec![event("missing", 0, 0, 2.)],
            ..scalar()
        },
    ] {
        assert!(transition_path(&case).is_err());
    }
}

fn quadratic() -> MinimumSpec {
    MinimumSpec {
        variables: vec!["x".into()],
        initial: vec![1.],
        objective: vec![
            Current("x".into()),
            Constant(2.),
            Add,
            Pow(2.),
            Constant(0.5),
            Mul,
        ],
        bounds: vec![MinimumBound {
            variable: "x".into(),
            lower: Some(0.),
            upper: None,
        }],
        ..Default::default()
    }
}

#[test]
fn interior_point_lower_multiplier_and_stationarity() -> Result<()> {
    let fit = constrained_minimum(&quadratic())?;
    close(&fit.levels, &[0.], 1e-8);
    close(&fit.lower_multipliers, &[2.], 1e-8);
    close(&fit.upper_multipliers, &[0.], 1e-8);
    close(&fit.stationarity, &[0.], 1e-8);
    assert!((fit.objective - 2.).abs() < 1e-8);
    assert!(fit.max_error <= 1e-8);
    assert!(fit.interior_iterations > 0);
    Ok(())
}

#[test]
fn nonlinear_resource_constraint_and_equalities() -> Result<()> {
    let fit = constrained_minimum(&MinimumSpec {
        variables: vec!["x".into(), "y".into()],
        initial: vec![0.5, 0.5],
        objective: vec![
            Current("x".into()),
            Constant(2.),
            Sub,
            Pow(2.),
            Current("y".into()),
            Pow(2.),
            Add,
            Constant(0.5),
            Mul,
        ],
        constraints: vec![
            MinimumConstraint {
                label: "cap".into(),
                formula: vec![
                    Current("x".into()),
                    Pow(2.),
                    Current("y".into()),
                    Pow(2.),
                    Add,
                ],
                lower: None,
                upper: Some(1.),
            },
            MinimumConstraint {
                label: "balance".into(),
                formula: vec![Current("y".into())],
                lower: Some(0.),
                upper: Some(0.),
            },
        ],
        ..Default::default()
    })?;
    close(&fit.levels, &[1., 0.], 1e-8);
    close(&fit.values, &[1., 0.], 1e-8);
    close(&fit.constraint_upper, &[0.5, 0.], 1e-8);
    close(&fit.constraint_lower, &[0., 0.], 1e-8);
    assert!((fit.objective - 0.5).abs() < 1e-8);
    assert!(fit.max_error <= 1e-8);
    Ok(())
}

#[test]
fn rejects_negative_curvature_malformed_and_infeasible_minima() {
    for case in [
        MinimumSpec {
            objective: vec![Current("x".into()), Pow(2.), Neg],
            initial: vec![0.],
            bounds: vec![],
            ..quadratic()
        },
        MinimumSpec {
            objective: vec![Lead("x".into())],
            ..quadratic()
        },
        MinimumSpec {
            objective: vec![Current("x".into()), Add],
            ..quadratic()
        },
        MinimumSpec {
            bounds: vec![MinimumBound {
                variable: "x".into(),
                lower: Some(1.),
                upper: Some(0.),
            }],
            ..quadratic()
        },
        MinimumSpec {
            constraints: vec![MinimumConstraint {
                label: "impossible".into(),
                formula: vec![Current("x".into())],
                lower: None,
                upper: Some(-1.),
            }],
            ..quadratic()
        },
    ] {
        assert!(constrained_minimum(&case).is_err());
    }
}

#[test]
fn monetary_rule_under_demand_shocks_matches_independent_quant_floor_paths() -> Result<()> {
    let spec = TransitionSpec {
        model: super::structural_policy::new_keynesian(1.5).model,
        horizon: 6,
        method: TransitionMethod::OccBin,
        bounds: vec![TransitionBound {
            variable: "rate".into(),
            equation: "policy_rule".into(),
            lower: Some(-0.005),
            upper: None,
        }],
        shocks: vec![event("demand", 0, 0, -1.)],
        ..Default::default()
    };
    let binding = transition_path(&spec)?;
    assert_eq!(binding.active_dates, [vec![0]]);
    close(&binding.lower_multipliers[0], &[0.00180625], 1e-10);
    let expected = [
        [-0.01, -0.01125, -0.0026625, -0.005],
        [-0.005, -0.005, -0.00125, -0.003125],
        [-0.0025, -0.0025, -0.000625, -0.0015625],
        [-0.00125, -0.00125, -0.0003125, -0.00078125],
        [-0.000625, -0.000625, -0.00015625, -0.000390625],
        [-0.0003125, -0.0003125, -0.000078125, -0.0001953125],
    ];
    assert_eq!(binding.path.len(), 6);
    for (actual, target) in binding.path.iter().zip(expected) {
        close(actual, &target, 1e-10);
    }
    let slack = transition_path(&TransitionSpec {
        shocks: vec![event("demand", 0, 0, 1.)],
        horizon: 3,
        ..spec
    })?;
    assert!(slack.active_dates[0].is_empty());
    close(&slack.path[0], &[0.01, 0.01, 0.0025, 0.00625], 1e-10);
    close(&slack.path[1], &[0.005, 0.005, 0.00125, 0.003125], 1e-10);
    close(
        &slack.path[2],
        &[0.0025, 0.0025, 0.000625, 0.0015625],
        1e-10,
    );
    Ok(())
}

#[test]
fn long_horizon_stays_banded_and_well_scaled() -> Result<()> {
    // A dense 16,384-square Jacobian would exceed the workspace cap.
    let fit = transition_path(&TransitionSpec {
        model: ModelSpec::builder()
            .variable(variable("x"))
            .shock("e")
            .equation(ModelEquation {
                label: "law".into(),
                residual: vec![
                    Current("x".into()),
                    Lag("x".into()),
                    Constant(0.999),
                    Mul,
                    Sub,
                    Shock("e".into()),
                    Sub,
                ],
                ..Default::default()
            }),
        shocks: vec![event("e", 0, 0, 1.)],
        horizon: 16384,
        method: TransitionMethod::PerfectForesight,
        ..Default::default()
    })?;
    assert_eq!(fit.path.len(), 16384);
    close(&fit.path[1000], &[0.36769542477096406], 1e-12);
    close(&fit.path[16383], &[7.610156820731629e-8], 1e-12);
    assert!(fit.max_error < 1e-12);
    Ok(())
}

#[test]
fn rejects_iteration_overflow_and_invalid_expression_domains() {
    let mut bad = scalar();
    bad.max_iterations = usize::MAX;
    assert!(transition_path(&bad).is_err());
    let bad = MinimumSpec {
        initial: vec![-1.],
        objective: vec![Current("x".into()), Log],
        ..quadratic()
    };
    assert!(constrained_minimum(&bad).is_err());
    let bad = MinimumSpec {
        variables: vec!["x".into(); 2000],
        initial: vec![0.; 2000],
        ..quadratic()
    };
    assert!(constrained_minimum(&bad).is_err());
}
