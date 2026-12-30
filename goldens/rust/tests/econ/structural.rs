//! Equilibrium and policy checks on small economies. Simulated paths preserve shock dates
//! and units, while singular or unstable systems must fail before publication.

use finstack_quant_econ::{BellmanMethod, BellmanSpec, EconomySpec, bellman, equilibrium};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(tag = "model", rename_all = "snake_case", deny_unknown_fields)]
enum StructuralReference {
    Equilibrium {
        spec: EconomySpec,
        steady_state: Vec<f64>,
        transition: Vec<f64>,
        impact: Vec<f64>,
        responses: Vec<f64>,
        simulation: Vec<f64>,
        spectral_radius: f64,
    },
    Bellman {
        spec: BellmanSpec,
        policies: usize,
        values: Vec<f64>,
        policy: Vec<usize>,
        transition: Vec<f64>,
    },
}

#[test]
fn matches_r_stacked_equations_and_exhaustive_policy_enumeration() {
    let suite = load_suite_from_str::<StructuralReference>(include_str!(
        "../../../data/econ/structural.json"
    ))
    .expect("R structural reference");
    let abs = suite.meta.extra["abs_tolerance"].as_f64().unwrap();
    let rel = suite.meta.extra["rel_tolerance"].as_f64().unwrap();
    let compare = |actual: &[f64], expected: &[f64]| {
        assert_eq!(actual.len(), expected.len());
        for (i, (&x, &y)) in actual.iter().zip(expected).enumerate() {
            assert!(
                (x - y).abs() <= abs + rel * y.abs(),
                "entry {i}: expected {y}, got {x}"
            );
        }
    };
    let mut economies = 0;
    let mut policy_counts = Vec::new();
    for case in suite.cases {
        match case {
            StructuralReference::Equilibrium {
                spec,
                steady_state,
                transition,
                impact,
                responses,
                simulation,
                spectral_radius,
            } => {
                economies += 1;
                let fit = equilibrium(&spec).expect("stable economy");
                assert_eq!(fit.variables, spec.variables);
                assert_eq!(fit.shocks, spec.shocks);
                assert_eq!(fit.periods, spec.innovations.len() / spec.shocks.len());
                assert_eq!(fit.horizon, spec.horizon);
                compare(&fit.steady_state, &steady_state);
                compare(&fit.transition, &transition);
                compare(&fit.impact, &impact);
                compare(&fit.responses, &responses);
                compare(&fit.simulation, &simulation);
                compare(&[fit.spectral_radius], &[spectral_radius]);
                assert!(fit.max_relative_residual <= abs);
            }
            StructuralReference::Bellman {
                mut spec,
                policies,
                values,
                policy,
                transition,
            } => {
                policy_counts.push(policies);
                for method in [
                    BellmanMethod::PolicyIteration,
                    BellmanMethod::ValueIteration,
                ] {
                    spec.method = method;
                    let fit = bellman(&spec).expect("discounted decision problem");
                    assert_eq!(fit.states, spec.states);
                    assert_eq!(fit.actions, spec.actions);
                    assert_eq!(fit.policy, policy);
                    assert_eq!(fit.method, method);
                    assert!((1..=spec.max_iterations).contains(&fit.iterations));
                    assert!(fit.residual <= spec.tolerance);
                    compare(&fit.values, &values);
                    compare(&fit.transition, &transition);
                }
            }
        }
    }
    assert_eq!(economies, 2);
    assert_eq!(policy_counts, [4, 12]);
}
