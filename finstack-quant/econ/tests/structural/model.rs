//! Structural equation checks cover root selection, residual validation and agreement
//! across nonlinear solvers.
//! Closed-form controls and numerical provenance in tests/reference/model.md.
use finstack_quant_econ::{
    ModelAgent, ModelBlock, ModelEquation, ModelGrid, ModelInformation,
    ModelOp::{self, *},
    ModelParameter, ModelRole, ModelSpec, ModelVariable, SteadySolver, steady_state,
};

fn close(value: f64, target: f64, tol: f64) {
    assert!(
        (value - target).abs() <= tol,
        "{value} expected {target} within {tol}"
    );
}
fn variable(name: &str, x: f64) -> ModelVariable {
    ModelVariable {
        name: name.into(),
        initial: x,
        ..Default::default()
    }
}
fn equation(label: &str, residual: Vec<ModelOp>) -> ModelEquation {
    ModelEquation {
        label: label.into(),
        residual,
        ..Default::default()
    }
}
fn square() -> ModelSpec {
    ModelSpec::builder()
        .variable(ModelVariable {
            name: "x".into(),
            initial: 0.01,
            lower: Some(0.),
            ..Default::default()
        })
        .equation(equation(
            "production",
            vec![Current("x".into()), Pow(2.), Constant(4.), Sub],
        ))
}

#[test]
fn positive_root_recovered_by_newton_and_trust_region() {
    for solver in [SteadySolver::Newton, SteadySolver::TrustRegion] {
        let spec = ModelSpec { solver, ..square() };
        let fit = steady_state(&spec).unwrap();
        close(fit.levels[0], 2., 3e-11);
        close(fit.residuals[0], 0., 1e-10);
        close(fit.current[0], 4., 6e-11);
        close(fit.jacobian[0], 4., 6e-11);
        assert_eq!(fit.rows[0].inputs, [1]);
        assert!(fit.iterations > 0);
        assert!(fit.workspace_bytes > 0);
    }
}

#[test]
fn analytic_levels_require_residual_and_open_domain() {
    let mut spec = ModelSpec {
        solver: SteadySolver::Analytic,
        ..square()
    };
    let err = steady_state(&spec).unwrap_err();
    assert!(err.to_string().contains("production"));
    spec.variables[0].initial = -2.;
    assert!(steady_state(&spec).is_err());
    spec.variables[0].initial = 2.;
    let fit = steady_state(&spec).unwrap();
    assert_eq!(fit.iterations, 0);
    assert_eq!(fit.max_residual, 0.);
    close(fit.current[0], 4., 1e-14);
}

#[test]
fn declared_scales_and_custom_block_dependencies_preserve_original_units() {
    let spec = ModelSpec::builder()
        .variable(ModelVariable {
            scale: 1e8,
            ..variable("stock", 0.)
        })
        .variable(ModelVariable {
            scale: 1e-6,
            ..variable("rate", 0.)
        })
        .block(ModelBlock {
            name: "market".into(),
            requires: vec!["target".into()],
            equations: vec![ModelEquation {
                source: Some("market.txt:7".into()),
                role: ModelRole::MarketClearing,
                scale: 1e8,
                ..equation(
                    "balance",
                    vec![
                        Current("stock".into()),
                        Current("rate".into()),
                        Constant(1e14),
                        Mul,
                        Sub,
                    ],
                )
            }],
        })
        .block(ModelBlock {
            name: "target".into(),
            requires: vec![],
            equations: vec![ModelEquation {
                role: ModelRole::Calibration,
                scale: 1e-6,
                ..equation("target", vec![Current("rate".into()), Constant(2e-6), Sub])
            }],
        })
        .build()
        .unwrap();
    let spec = spec
        .transform(|m| m.solver = SteadySolver::TrustRegion)
        .unwrap();
    let fit = steady_state(&spec).unwrap();
    assert_eq!(fit.equations, ["target", "balance"]);
    assert_eq!(fit.rows[1].source, "market.txt:7");
    assert_eq!(fit.rows[0].role, ModelRole::Calibration);
    close(fit.levels[0], 2e8, 0.011);
    close(fit.levels[1], 2e-6, 1e-16);
    close(fit.current[0], 0., 1e-14);
    close(fit.current[1], 1., 1e-14);
    close(fit.current[2], 1., 1e-14);
    close(fit.current[3], -1e14, 1e-14);
    assert!(
        spec.transform(|m| m.blocks[1].requires.push("market".into()))
            .is_err()
    );
}

#[test]
fn explicit_ar_process_and_restricted_coefficient() {
    let mut spec = ModelSpec::builder()
        .variable(variable("x", 0.))
        .shock("e")
        .parameter(ModelParameter {
            name: "rho".into(),
            value: 0.8,
            lower: Some(-1.),
            upper: Some(1.),
        })
        .equation(ModelEquation {
            role: ModelRole::Process,
            ..equation(
                "law",
                vec![
                    Current("x".into()),
                    Lag("x".into()),
                    Parameter("rho".into()),
                    Mul,
                    Sub,
                    Shock("e".into()),
                    Constant(0.3),
                    Mul,
                    Sub,
                ],
            )
        });
    let fit = steady_state(&spec).unwrap();
    assert_eq!(fit.variables, ["x"]);
    assert_eq!(fit.shocks, ["e"]);
    assert_eq!(fit.rows[0].inputs, [0, 1, 3]);
    close(fit.lag[0], -0.8, 1e-14);
    close(fit.current[0], 1., 1e-14);
    close(fit.lead[0], 0., 1e-14);
    close(fit.innovation[0], -0.3, 1e-14);
    close(fit.jacobian[0], 0.2, 1e-14);
    spec.parameters[0].value = 1.;
    assert!(steady_state(&spec).unwrap_err().to_string().contains("law"));
    spec.parameters[0].upper = None;
    let unit = steady_state(&spec).unwrap();
    close(unit.jacobian[0], 0., 1e-14);
}

#[test]
fn flow_cost_and_adjacent_payoffs_enter_discounted_optimality() {
    let spec = ModelSpec::builder()
        .variable(variable("c", 0.))
        .agent(ModelAgent {
            name: "household".into(),
            controls: vec!["c".into()],
            discount: 0.5,
            objective: vec![
                Current("c".into()),
                Constant(2.),
                Sub,
                Pow(2.),
                Current("c".into()),
                Lag("c".into()),
                Sub,
                Pow(2.),
                Add,
                Constant(-0.5),
                Mul,
            ],
            information_cost: vec![Current("c".into()), Pow(2.), Constant(0.5), Mul],
            information: Some("public".into()),
            laws: vec![],
        });
    let fit = steady_state(&spec).unwrap();
    assert_eq!(fit.equations, ["household.foc.c"]);
    assert_eq!(fit.rows[0].role, ModelRole::Optimality);
    close(fit.levels[0], 1., 1e-14);
    close(fit.lag[0], 1., 1e-14);
    close(fit.current[0], -3.5, 1e-14);
    close(fit.lead[0], 0.5, 1e-14);
    let mut forward = spec;
    forward.agents[0].objective[5] = Lead("c".into());
    let fit = steady_state(&forward).unwrap();
    close(fit.lag[0], 2., 1e-14);
    close(fit.current[0], -5., 1e-14);
    close(fit.lead[0], 1., 1e-14);
    forward.agents[0].objective = vec![Lag("c".into()), Lead("c".into()), Mul];
    assert!(
        steady_state(&forward)
            .unwrap_err()
            .to_string()
            .contains("timing conflict")
    );
}

#[test]
fn agent_budget_and_log_utility_identify_the_shadow_price() {
    let spec = ModelSpec::builder()
        .variable(ModelVariable {
            lower: Some(0.),
            ..variable("c", 1.)
        })
        .variable(variable("lambda", 1.))
        .agent(ModelAgent {
            name: "consumer".into(),
            controls: vec!["c".into()],
            objective: vec![
                Current("c".into()),
                Log,
                Current("lambda".into()),
                Constant(2.),
                Current("c".into()),
                Sub,
                Mul,
                Add,
            ],
            information_cost: vec![],
            discount: 1.,
            information: None,
            laws: vec![ModelEquation {
                role: ModelRole::AgentLaw,
                ..equation("budget", vec![Constant(2.), Current("c".into()), Sub])
            }],
        });
    let fit = steady_state(&spec).unwrap();
    assert_eq!(fit.equations, ["consumer.foc.c", "budget"]);
    close(fit.levels[0], 2., 1e-13);
    close(fit.levels[1], 0.5, 1e-13);
    close(fit.current[0], -0.25, 1e-13);
    close(fit.current[1], -1., 1e-13);
}

#[test]
fn conditional_expectation_integrates_only_hidden_shocks() {
    let mut spec = ModelSpec::builder()
        .variable(variable("x", 1.))
        .shock("a")
        .shock("b")
        .equation(equation(
            "pricing",
            vec![
                Current("x".into()),
                Shock("a".into()),
                Constant(1.),
                Add,
                Pow(2.),
                Shock("b".into()),
                Add,
                Expect("private".into()),
                Sub,
                Point("nodes".into()),
                Pow(2.),
                Integrate("nodes".into()),
                Sub,
            ],
        ))
        .grid(ModelGrid {
            name: "nodes".into(),
            points: vec![-1., 1.],
            weights: vec![0.5, 0.5],
        })
        .information_set(ModelInformation {
            name: "private".into(),
            hidden: vec!["a".into()],
            outcomes: vec![vec![-1.], vec![3.]],
            weights: vec![0.75, 0.25],
        });
    let fit = steady_state(&spec).unwrap();
    close(fit.levels[0], 5., 1e-13);
    close(fit.innovation[0], 0., 1e-14);
    close(fit.innovation[1], -1., 1e-14);
    spec.information[0].weights = vec![0.6, 0.5];
    assert!(steady_state(&spec).is_err());
}

#[test]
fn log_exponential_and_ratio_are_differentiated_in_levels() {
    let mut s = ModelSpec::builder()
        .variable(variable("x", 1.))
        .equation(equation(
            "ratio",
            vec![
                Current("x".into()),
                Log,
                Lag("x".into()),
                Constant(1.),
                Sub,
                Exp,
                Add,
                Constant(1.),
                Lead("x".into()),
                Div,
                Sub,
            ],
        ));
    let fit = steady_state(&s).unwrap();
    close(fit.jacobian[0], 3., 1e-14);
    s.variables[0].initial = 0.;
    assert!(steady_state(&s).unwrap_err().to_string().contains("ratio"));
}

#[test]
fn incomplete_systems_domains_and_unresolved_roots_are_errors() {
    let mut spec = square();
    spec.equations[0].residual = vec![Current("x".into()), Pow(2.), Constant(1.), Add];
    spec.variables[0].lower = None;
    spec.variables[0].initial = 0.;
    spec.solver = SteadySolver::TrustRegion;
    assert!(
        steady_state(&spec)
            .unwrap_err()
            .to_string()
            .contains("production")
    );
    let mut impossible = square();
    impossible.variables[0].upper = Some(1.);
    assert!(
        steady_state(&impossible)
            .unwrap_err()
            .to_string()
            .contains("production")
    );
    let mut short = square();
    short.max_iterations = 1;
    assert!(steady_state(&short).is_err());
    let mut singular = ModelSpec::builder()
        .variable(variable("x", 1.))
        .variable(variable("y", 1.))
        .equation(equation(
            "balance",
            vec![Current("x".into()), Current("y".into()), Sub],
        ));
    assert!(
        steady_state(&singular)
            .unwrap_err()
            .to_string()
            .contains("balance")
    );
    singular.equations.push(equation(
        "duplicate",
        vec![Current("x".into()), Current("y".into()), Sub],
    ));
    assert!(
        steady_state(&singular)
            .unwrap_err()
            .to_string()
            .contains("duplicate")
    );
    for formula in [
        vec![Current("unknown".into())],
        vec![Shock("x".into())],
        vec![Current("x".into()), Mul],
        vec![Current("x".into()), Constant(1.)],
    ] {
        let mut bad = square();
        bad.equations[0].residual = formula;
        assert!(
            steady_state(&bad)
                .unwrap_err()
                .to_string()
                .contains("production")
        );
    }
}

#[test]
fn rejects_oversized_derivative_system_before_allocating_matrices() {
    let spec = ModelSpec {
        variables: vec![variable("x", 0.); 5000],
        ..Default::default()
    };
    assert!(
        steady_state(&spec)
            .unwrap_err()
            .to_string()
            .contains("workspace")
    );
}
