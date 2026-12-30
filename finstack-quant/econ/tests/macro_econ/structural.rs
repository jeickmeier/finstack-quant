//! Equilibrium and policy checks on small economies. Simulated paths preserve shock dates
//! and units, while singular or unstable systems must fail before publication.

use finstack_quant_econ::{
    BellmanMethod, BellmanSpec, EconomySpec, EquilibriumFit, bellman, equilibrium,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

fn close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (i, (&x, &y)) in actual.iter().zip(expected).enumerate() {
        assert!((x - y).abs() < 1e-12, "entry {i}: expected {y}, got {x}");
    }
}

fn demand() -> EconomySpec {
    EconomySpec {
        variables: vec!["output".into()],
        shocks: vec!["demand".into()],
        current: vec![1.0],
        lagged: vec![0.8],
        constant: vec![2.0],
        loadings: vec![0.3],
        initial: None,
        innovations: vec![1.0, 0.0, 0.0],
        horizon: 3,
    }
}

fn multiplier() -> EconomySpec {
    // Resource identity Y = C + 2 + G. Households consume half of current
    // output and one quarter of prior consumption, plus a preference shock.
    EconomySpec {
        variables: vec!["output".into(), "consumption".into()],
        shocks: vec!["government".into(), "preference".into()],
        current: vec![1.0, -1.0, -0.5, 1.0],
        lagged: vec![0.0, 0.0, 0.0, 0.25],
        constant: vec![2.0, 0.0],
        loadings: vec![1.0, 0.0, 0.0, 2.0],
        initial: Some(vec![2.0, 0.0]),
        innovations: vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0],
        horizon: 3,
    }
}

#[test]
fn demand_shock_starts_at_steady_state_and_decays_geometrically() {
    let result = equilibrium(&demand()).unwrap();
    close(&result.steady_state, &[10.0]);
    close(&result.transition, &[0.8]);
    close(&result.impact, &[0.3]);
    close(&result.responses, &[0.3, 0.24, 0.192]);
    close(&result.simulation, &[10.3, 10.24, 10.192]);
    close(&[result.spectral_radius], &[0.8]);
    assert!(result.max_relative_residual < 1e-14);
}

#[test]
fn simultaneous_spending_multiplier_preserves_shocks_and_periods() {
    let spec = multiplier();
    let result = equilibrium(&spec).unwrap();
    assert_eq!(result.variables, spec.variables);
    assert_eq!(result.shocks, spec.shocks);
    assert_eq!(result.periods, 3);
    assert_eq!(result.horizon, 3);
    close(&result.steady_state, &[6.0, 4.0]);
    close(&result.transition, &[0.0, 0.5, 0.0, 0.5]);
    close(&result.impact, &[2.0, 4.0, 1.0, 4.0]);
    close(
        &result.responses,
        &[2.0, 4.0, 1.0, 4.0, 0.5, 2.0, 0.5, 2.0, 0.25, 1.0, 0.25, 1.0],
    );
    close(&result.simulation, &[4.0, 2.0, 7.0, 4.0, 10.0, 8.0]);
    close(&[result.spectral_radius], &[0.5]);
    assert!(result.max_relative_residual < 1e-14);
}

#[test]
fn one_supply_shock_propagates_through_three_production_stages() {
    let spec = EconomySpec {
        variables: vec!["final".into(), "intermediate".into(), "raw".into()],
        shocks: vec!["supply".into()],
        current: vec![1., 0., 0., 0., 1., 0., 0., 0., 1.],
        lagged: vec![0., 0.5, 0., 0., 0., 0.25, 0., 0., 0.],
        constant: vec![0.; 3],
        loadings: vec![0., 0., 4.],
        initial: None,
        innovations: vec![-2., 0.],
        horizon: 4,
    };
    let fit = equilibrium(&spec).unwrap();
    close(
        &fit.responses,
        &[0., 0., 4., 0., 1., 0., 0.5, 0., 0., 0., 0., 0.],
    );
    close(&fit.simulation, &[0., 0., -8., 0., -2., 0.]);
    close(&[fit.spectral_radius], &[0.]);
    assert_eq!(fit.periods, 2);
    assert_eq!(fit.horizon, 4);
}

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
    let suite =
        load_suite_from_str::<StructuralReference>(include_str!("../golden/structural.json"))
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

#[test]
fn changing_equation_units_and_swapping_rows_preserves_levels() {
    let mut spec = multiplier();
    for row in [&mut spec.current, &mut spec.lagged, &mut spec.loadings] {
        row.rotate_left(2);
        row[0] *= 1e-120;
        row[1] *= 1e-120;
    }
    spec.constant.swap(0, 1);
    let result = equilibrium(&spec).unwrap();
    close(&result.steady_state, &[6.0, 4.0]);
    close(&result.simulation, &[4.0, 2.0, 7.0, 4.0, 10.0, 8.0]);
}

#[test]
fn complex_pair_uses_modulus_and_allows_an_empty_simulation() {
    let mut spec = multiplier();
    spec.current = vec![1.0, 0.0, 0.0, 1.0];
    spec.lagged = vec![0.0, -0.5, 0.5, 0.0];
    spec.innovations.clear();
    let result = equilibrium(&spec).unwrap();
    assert_eq!(result.periods, 0);
    assert!(result.simulation.is_empty());
    close(&[result.spectral_radius], &[0.5]);
    close(
        &result.responses,
        &[
            1.0, 0.0, 0.0, 2.0, 0.0, -1.0, 0.5, 0.0, -0.25, 0.0, 0.0, -0.5,
        ],
    );
    spec.lagged = vec![0.0, -2.0, 0.5, 0.0];
    assert!(equilibrium(&spec).is_err());
}

#[test]
fn refuses_singular_unstable_and_unresolved_systems() {
    for lag in [-1.2, -1.0, 1.0 - 1e-12, 1.0, 1.2] {
        let spec = EconomySpec {
            lagged: vec![lag],
            ..demand()
        };
        assert!(
            equilibrium(&spec)
                .unwrap_err()
                .to_string()
                .contains("spectral radius")
        );
    }
    for delta in [0.0, 1e-15] {
        let spec = EconomySpec {
            current: vec![1.0, 1.0, 1.0, 1.0 + delta],
            ..multiplier()
        };
        assert!(
            equilibrium(&spec)
                .unwrap_err()
                .to_string()
                .contains("singular")
        );
    }
}

#[test]
fn rejects_invalid_shape_labels_and_nonfinite_numbers_before_simulation() {
    for spec in [
        EconomySpec {
            variables: vec![" ".into()],
            ..demand()
        },
        EconomySpec {
            variables: vec!["y".into(), "y".into()],
            ..multiplier()
        },
        EconomySpec {
            shocks: vec!["e".into(), "e".into()],
            ..multiplier()
        },
        EconomySpec {
            shocks: vec![],
            ..demand()
        },
        EconomySpec {
            current: vec![1.0],
            ..multiplier()
        },
        EconomySpec {
            lagged: vec![],
            ..demand()
        },
        EconomySpec {
            constant: vec![f64::INFINITY],
            ..demand()
        },
        EconomySpec {
            initial: Some(vec![]),
            ..demand()
        },
        EconomySpec {
            initial: Some(vec![f64::NAN]),
            ..demand()
        },
        EconomySpec {
            innovations: vec![0.0],
            ..multiplier()
        },
        EconomySpec {
            loadings: vec![],
            ..demand()
        },
        EconomySpec {
            horizon: 0,
            ..demand()
        },
        EconomySpec {
            horizon: usize::MAX,
            ..multiplier()
        },
    ] {
        assert!(equilibrium(&spec).is_err(), "{spec:?}");
    }
}

#[test]
fn detects_arithmetic_overflow_and_unrepresentable_impact() {
    let mut spec = demand();
    spec.loadings = vec![f64::MAX];
    spec.innovations = vec![2.0];
    assert!(equilibrium(&spec).is_err());
    // A tiny nonzero structural loading would round to zero on division.
    spec.current = vec![4.0];
    spec.loadings = vec![f64::from_bits(1)];
    assert!(
        equilibrium(&spec)
            .unwrap_err()
            .to_string()
            .contains("residual")
    );
}

#[test]
fn round_trip_is_strict_and_rejects_future_terms() {
    let spec = multiplier();
    let mut value = serde_json::to_value(&spec).unwrap();
    assert_eq!(
        serde_json::from_value::<EconomySpec>(value.clone()).unwrap(),
        spec
    );
    value["leads"] = serde_json::json!([1.0, 0.0, 0.0, 0.0]);
    assert!(serde_json::from_value::<EconomySpec>(value).is_err());
    let fit = equilibrium(&spec).unwrap();
    let mut value = serde_json::to_value(&fit).unwrap();
    assert_eq!(
        serde_json::from_value::<EquilibriumFit>(value.clone()).unwrap(),
        fit
    );
    value["determinacy"] = serde_json::json!(true);
    assert!(serde_json::from_value::<EquilibriumFit>(value).is_err());
}

#[test]
fn mixed_unit_current_matrix_recovers_exact_solution() {
    // A = [[1e10, 1e-10], [1e10, -1e-10]], B = 0.5 * A, c = [2, 0], D = I.
    // Exact: A^-1 = [[0.5e-10, 0.5e-10], [0.5e10, -0.5e10]],
    // transition = 0.5 * I, steady_state = [2e-10, 2e10], spectral_radius = 0.5.
    let spec = EconomySpec {
        variables: vec!["dollars".into(), "rate".into()],
        shocks: vec!["e1".into(), "e2".into()],
        current: vec![1e10, 1e-10, 1e10, -1e-10],
        lagged: vec![0.5e10, 0.5e-10, 0.5e10, -0.5e-10],
        constant: vec![2.0, 0.0],
        loadings: vec![1.0, 0.0, 0.0, 1.0],
        initial: None,
        innovations: vec![1.0, 0.0],
        horizon: 2,
    };
    let fit = equilibrium(&spec).unwrap();
    let rel_close = |actual: &[f64], expected: &[f64]| {
        assert_eq!(actual.len(), expected.len());
        for (i, (&x, &y)) in actual.iter().zip(expected).enumerate() {
            assert!(
                (x - y).abs() <= 1e-14 * y.abs().max(1e-30),
                "entry {i}: expected {y}, got {x}"
            );
        }
    };
    rel_close(&fit.steady_state, &[2e-10, 2e10]);
    rel_close(&fit.transition, &[0.5, 0.0, 0.0, 0.5]);
    rel_close(&fit.impact, &[0.5e-10, 0.5e-10, 0.5e10, -0.5e10]);
    rel_close(
        &fit.responses,
        &[
            0.5e-10, 0.5e-10, 0.5e10, -0.5e10, 0.25e-10, 0.25e-10, 0.25e10, -0.25e10,
        ],
    );
    rel_close(&fit.simulation, &[2.5e-10, 2.5e10]);
    close(&[fit.spectral_radius], &[0.5]);
    assert!(fit.max_relative_residual < 1e-14);
}

#[test]
fn rejects_excessive_equation_check_work_budget() {
    let n = 400;
    let k = 5;
    let spec = EconomySpec {
        variables: (0..n).map(|i| format!("v{i}")).collect(),
        shocks: (0..k).map(|j| format!("s{j}")).collect(),
        current: vec![0.0; n * n],
        lagged: vec![0.0; n * n],
        constant: vec![0.0; n],
        loadings: vec![0.0; n * k],
        initial: None,
        innovations: vec![],
        horizon: 1500,
    };
    let err = equilibrium(&spec).unwrap_err();
    assert!(
        matches!(err, finstack_quant_core::Error::Validation(ref msg) if msg.contains("work limit")),
        "unexpected error: {err:?}"
    );
}
