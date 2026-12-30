//! Policy solution tests cover mixed forward and backward equations and changes in state
//! order.
//! Independent generalized Schur and analytic benchmarks in tests/reference/policy.md.
#[path = "../data/structural_controls.rs"]
mod controls;
pub(super) use controls::new_keynesian;
use controls::{equation, scalar, variable};
use finstack_quant_econ::{
    ModelOp::*,
    ModelSpec,
    PolicyMethod::{BlanchardKahn, Klein, Sims},
    PolicySpec, PolicyStatus, solve_policy,
};
fn close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        assert!((a - b).abs() < 2e-11, "{a} versus {b}");
    }
}

#[test]
fn mixed_forward_and_backward_equations_match_ordered_qz() {
    let model = ModelSpec::builder()
        .variable(variable("x"))
        .variable(variable("y"))
        .shock("e")
        .equation(equation(
            "law",
            vec![
                Current("x".into()),
                Lag("x".into()),
                Constant(0.8),
                Mul,
                Sub,
                Shock("e".into()),
                Constant(0.3),
                Mul,
                Sub,
            ],
        ))
        .equation(equation(
            "pricing",
            vec![
                Current("y".into()),
                Lead("y".into()),
                Constant(0.5),
                Mul,
                Sub,
                Current("x".into()),
                Constant(2.),
                Mul,
                Sub,
            ],
        ));
    for method in [Klein, Sims, BlanchardKahn] {
        for reduce in [true, false] {
            let mut spec = PolicySpec::new(model.clone());
            spec.method = method;
            spec.reduce = reduce;
            let f = solve_policy(&spec).unwrap();
            assert_eq!(f.status, PolicyStatus::Unique);
            assert!(f.unique && f.exists && f.stationary);
            assert_eq!(f.states, [0]);
            assert_eq!((f.unstable, f.infinite, f.expectational_rank), (1, 1, 2));
            assert!(f.schur_residual.unwrap() < 2e-12);
            assert!(f.residual.unwrap() < 2e-12);
            close(&f.transition.unwrap(), &[0.8, 0., 2.6666666666666665, 0.]);
            close(&f.impact.unwrap(), &[0.3, 1.]);
            close(&f.anticipation.unwrap(), &[0., 0., 0., 0.5]);
            if reduce {
                assert_eq!((f.reduced_order, f.stable, f.rank), (3, 1, 1));
                close(
                    &[f.roots[0].real.unwrap(), f.roots[1].real.unwrap()],
                    &[0.8, 2.],
                );
                assert!(f.roots[2].modulus.is_none());
                close(
                    &f.stable_projector.unwrap(),
                    &[
                        0.11427120365667846,
                        0.09141696292534278,
                        0.30472320975114264,
                        0.09141696292534278,
                        0.07313357034027422,
                        0.24377856780091411,
                        0.30472320975114264,
                        0.24377856780091411,
                        0.8125952260030471,
                    ],
                );
            } else {
                assert_eq!((f.reduced_order, f.stable, f.rank), (4, 2, 2));
            }
        }
    }
}

#[test]
fn independent_laws_follow_permuted_state_labels() {
    let mut model = ModelSpec::builder()
        .variable(variable("x"))
        .variable(variable("y"))
        .variable(variable("z"))
        .equation(equation(
            "pricing",
            vec![
                Current("z".into()),
                Current("x".into()),
                Sub,
                Current("y".into()),
                Sub,
                Lead("z".into()),
                Constant(0.5),
                Mul,
                Sub,
            ],
        ));
    for (name, rho) in [("x", 0.5), ("y", -0.5)] {
        model = model.equation(equation(
            name,
            vec![
                Current(name.into()),
                Lag(name.into()),
                Constant(rho),
                Mul,
                Sub,
            ],
        ));
    }
    let mut spec = PolicySpec::new(model);
    spec.state_order = Some(vec!["y".into(), "x".into()]);
    for reduce in [true, false] {
        spec.reduce = reduce;
        let fit = solve_policy(&spec).unwrap();
        assert_eq!(fit.status, PolicyStatus::Unique);
        assert_eq!(fit.states, [1, 0]);
        close(
            &fit.transition.unwrap(),
            &[0.5, 0., 0., 0., -0.5, 0., 0.6666666666666666, -0.4, 0.],
        );
    }
}

#[test]
fn two_sided_scalar_selects_the_stable_quadratic_root() {
    let mut spec = PolicySpec::new(
        ModelSpec::builder()
            .variable(variable("x"))
            .shock("e")
            .equation(equation(
                "law",
                vec![
                    Current("x".into()),
                    Lag("x".into()),
                    Constant(0.2),
                    Mul,
                    Sub,
                    Lead("x".into()),
                    Constant(0.3),
                    Mul,
                    Sub,
                    Shock("e".into()),
                    Constant(0.5),
                    Mul,
                    Sub,
                ],
            )),
    );
    for method in [Klein, Sims, BlanchardKahn] {
        spec.method = method;
        let fit = solve_policy(&spec).unwrap();
        close(&fit.transition.unwrap(), &[0.2137003521531089]);
        close(&fit.impact.unwrap(), &[0.534250880382772]);
        close(&fit.anticipation.unwrap(), &[0.32055052822966323]);
    }
}

#[test]
fn conjugate_pair_with_permuted_lags_and_no_shocks() {
    let mut spec = PolicySpec::new(
        ModelSpec::builder()
            .variable(variable("x"))
            .variable(variable("y"))
            .equation(equation(
                "first",
                vec![
                    Current("x".into()),
                    Lag("x".into()),
                    Constant(0.6),
                    Mul,
                    Sub,
                    Lag("y".into()),
                    Constant(0.4),
                    Mul,
                    Add,
                ],
            ))
            .equation(equation(
                "second",
                vec![
                    Current("y".into()),
                    Lag("x".into()),
                    Constant(0.4),
                    Mul,
                    Sub,
                    Lag("y".into()),
                    Constant(0.6),
                    Mul,
                    Sub,
                ],
            )),
    );
    spec.state_order = Some(vec!["y".into(), "x".into()]);
    let f = solve_policy(&spec).unwrap();
    assert_eq!(f.states, [1, 0]);
    assert_eq!((f.stable, f.infinite), (2, 2));
    close(
        &[f.roots[0].modulus.unwrap(), f.roots[1].modulus.unwrap()],
        &[0.7211102550927979, 0.7211102550927979],
    );
    close(&f.transition.unwrap(), &[0.6, -0.4, 0.4, 0.6]);
    assert!(f.impact.unwrap().is_empty());
    close(
        &f.stable_projector.unwrap(),
        &[
            0.6578947368421052,
            0.,
            -0.26315789473684215,
            0.3947368421052631,
            0.,
            0.6578947368421052,
            0.39473684210526305,
            0.2631578947368421,
            -0.26315789473684215,
            0.39473684210526305,
            0.3421052631578947,
            0.,
            0.3947368421052631,
            0.2631578947368421,
            0.,
            0.3421052631578947,
        ],
    );
    spec.state_order = Some(vec!["x".into(), "x".into()]);
    assert!(solve_policy(&spec).is_err());
}

#[test]
fn boundary_diagnostics_do_not_move_the_stability_cutoff() {
    for (rho, status, near) in [
        (0.8, PolicyStatus::Unique, 0),
        (0.999999999, PolicyStatus::Unique, 1),
        (1., PolicyStatus::Marginal, 1),
        (1.000000001, PolicyStatus::NoSolution, 1),
        (1.2, PolicyStatus::NoSolution, 0),
        (-1.5, PolicyStatus::NoSolution, 0),
    ] {
        let f = solve_policy(&scalar(Lag("x".into()), rho)).unwrap();
        assert_eq!((f.status, f.near_boundary, f.infinite), (status, near, 1));
        assert_eq!(f.stationary, status == PolicyStatus::Unique);
        if status == PolicyStatus::NoSolution {
            assert!(!f.exists && !f.unique && f.transition.is_none() && f.impact.is_none());
        } else {
            close(&f.impact.unwrap(), &[0.3]);
        }
    }
    let mut spec = scalar(Lag("x".into()), 0.8);
    spec.boundary = -1.;
    assert!(solve_policy(&spec).is_err());
}

#[test]
fn jump_only_model_can_be_unique_or_indeterminate() {
    for method in [Klein, Sims, BlanchardKahn] {
        let mut spec = scalar(Lead("x".into()), 0.9);
        spec.method = method;
        let f = solve_policy(&spec).unwrap();
        assert_eq!(f.status, PolicyStatus::Unique);
        close(&f.transition.unwrap(), &[0.]);
        close(&f.impact.unwrap(), &[0.3]);
        let mut spec = scalar(Lead("x".into()), 1.2);
        spec.method = method;
        let f = solve_policy(&spec).unwrap();
        assert_eq!(f.status, PolicyStatus::Indeterminate);
        assert!(f.exists && !f.unique && f.transition.is_none() && f.impact.is_none());
    }
}

#[test]
fn proportional_polynomial_rows_have_a_singular_pencil() {
    let spec = PolicySpec::new(
        ModelSpec::builder()
            .variable(variable("x"))
            .variable(variable("y"))
            .equation(equation(
                "sum",
                vec![Current("x".into()), Current("y".into()), Add],
            ))
            .equation(equation(
                "past_sum",
                vec![Lag("x".into()), Lag("y".into()), Add],
            )),
    );
    let f = solve_policy(&spec).unwrap();
    assert_eq!(f.status, PolicyStatus::SingularPencil);
    assert_eq!((f.coincident_zero, f.infinite), (1, 0));
    assert!(f.roots.is_empty() && f.transition.is_none());
}

#[test]
fn new_keynesian_monetary_rules_match_independent_impact_controls() {
    for method in [Klein, Sims, BlanchardKahn] {
        for reduce in [true, false] {
            let mut spec = new_keynesian(1.5);
            spec.method = method;
            spec.reduce = reduce;
            let f = solve_policy(&spec).unwrap();
            assert_eq!(f.status, PolicyStatus::Unique);
            assert_eq!((f.unstable, f.infinite), (2, 2));
            close(
                &f.transition.unwrap(),
                &[
                    0.5, 0., 0., 0., 0.5, 0., 0., 0., 0.125, 0., 0., 0., 0.3125, 0., 0., 0.,
                ],
            );
            close(
                &f.impact.unwrap(),
                &[
                    0.01,
                    0.,
                    0.01,
                    -0.0017301038062283738,
                    0.0025,
                    -0.0002249134948096886,
                    0.00625,
                    0.0017301038062283738,
                ],
            );
            let mut strong = new_keynesian(2.);
            strong.method = method;
            strong.reduce = reduce;
            let f = solve_policy(&strong).unwrap();
            assert_eq!(f.status, PolicyStatus::Unique);
            close(
                &f.impact.unwrap(),
                &[
                    0.01,
                    0.,
                    0.008888888888888887,
                    -0.001655629139072848,
                    0.0022222222222222222,
                    -0.0002152317880794701,
                    0.006666666666666666,
                    0.001655629139072848,
                ],
            );
        }
    }
}

#[test]
fn matching_root_count_still_requires_full_state_rank() {
    // The y indeterminacy supplies a stable root but cannot stabilize x.
    let spec = PolicySpec::new(
        ModelSpec::builder()
            .variable(variable("x"))
            .variable(variable("y"))
            .equation(equation(
                "explosive",
                vec![
                    Current("x".into()),
                    Lag("x".into()),
                    Constant(1.2),
                    Mul,
                    Sub,
                ],
            ))
            .equation(equation(
                "jump",
                vec![
                    Current("y".into()),
                    Lead("y".into()),
                    Constant(1.25),
                    Mul,
                    Sub,
                ],
            )),
    );
    let fit = solve_policy(&spec).unwrap();
    assert_eq!((fit.stable, fit.unstable, fit.infinite), (1, 1, 1));
    assert_eq!(fit.rank, 0);
    assert_eq!(fit.status, PolicyStatus::NoSolution);
    assert!(fit.transition.is_none());
}

#[test]
fn nilpotent_forward_chain_is_two_infinite_roots() {
    let spec = PolicySpec::new(
        ModelSpec::builder()
            .variable(variable("x"))
            .variable(variable("y"))
            .shock("e")
            .equation(equation(
                "one_step",
                vec![Current("x".into()), Lead("y".into()), Sub],
            ))
            .equation(equation(
                "process",
                vec![
                    Current("y".into()),
                    Lag("y".into()),
                    Constant(0.5),
                    Mul,
                    Sub,
                    Shock("e".into()),
                    Sub,
                ],
            )),
    );
    let f = solve_policy(&spec).unwrap();
    assert_eq!((f.stable, f.infinite, f.coincident_zero), (1, 2, 0));
    close(&f.transition.unwrap(), &[0., 0.25, 0., 0.5]);
    close(&f.impact.unwrap(), &[0.5, 1.]);
}

fn chain(names: &[&str], coefficient: f64) -> PolicySpec {
    let mut model = ModelSpec::builder().shock("e");
    for &name in names {
        model = model.variable(variable(name));
    }
    for (i, &name) in names.iter().enumerate() {
        let input = match names.get(i + 1) {
            Some(next) => Lag((*next).into()),
            None => Shock("e".into()),
        };
        model = model.equation(equation(
            &format!("law_{name}"),
            vec![
                Current(name.into()),
                Lag(name.into()),
                Constant(coefficient),
                Mul,
                Sub,
                input,
                Sub,
            ],
        ));
    }
    PolicySpec::new(model)
}

#[test]
fn repeated_backward_roots_remain_stable_under_lag_permutations() {
    let mut large = chain(
        &[
            "x0", "x1", "x2", "x3", "x4", "x5", "x6", "x7", "x8", "x9", "x10", "x11",
        ],
        0.98,
    );
    for order in [
        None,
        Some(
            [
                "x11", "x10", "x9", "x8", "x7", "x6", "x5", "x4", "x3", "x2", "x1", "x0",
            ]
            .map(String::from)
            .to_vec(),
        ),
    ] {
        large.state_order = order;
        let fit = solve_policy(&large).unwrap();
        assert_eq!(fit.status, PolicyStatus::Unique);
        assert_eq!(
            (fit.stable, fit.infinite, fit.unstable, fit.rank),
            (12, 12, 0, 12)
        );
        assert!(fit.schur_residual.unwrap() < 2e-12);
        for root in &fit.roots[..12] {
            close(&[root.real.unwrap(), root.imaginary.unwrap()], &[0.98, 0.]);
        }
        close(
            &fit.impact.unwrap(),
            &[0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 1.],
        );
        close(
            &fit.transition.unwrap()[..12],
            &[0.98, 1., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0.],
        );
    }
    let small = chain(&["x0", "x1", "x2", "x3", "x4", "x5"], 0.9999);
    let fit = solve_policy(&small).unwrap();
    assert_eq!(fit.status, PolicyStatus::Unique);
    assert_eq!(
        (fit.stable, fit.infinite, fit.unstable, fit.rank),
        (6, 6, 0, 6)
    );
    for root in &fit.roots[..6] {
        close(
            &[root.real.unwrap(), root.imaginary.unwrap()],
            &[0.9999, 0.],
        );
    }
    let explosive = chain(&["x0", "x1", "x2", "x3", "x4", "x5"], 1.0001);
    let fit = solve_policy(&explosive).unwrap();
    assert_eq!(fit.status, PolicyStatus::NoSolution);
    assert_eq!((fit.stable, fit.infinite, fit.unstable), (0, 6, 6));
}
