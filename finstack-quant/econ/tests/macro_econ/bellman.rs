use finstack_quant_core::Error;
use finstack_quant_econ::{
    BellmanFit, BellmanMethod,
    BellmanMethod::{PolicyIteration, ValueIteration},
    BellmanSpec, bellman,
};

fn inventory(method: BellmanMethod) -> BellmanSpec {
    BellmanSpec {
        states: vec!["empty".into(), "stocked".into()],
        actions: vec!["hold".into(), "sell".into()],
        // The large reward is unavailable because an empty store cannot sell.
        rewards: vec![0., 1000., 0., 2.],
        feasible: vec![true, false, true, true],
        transitions: vec![0., 1., 0., 0., 0., 1., 1., 0.],
        discount: 0.5,
        method,
        tolerance: 1e-12,
        max_iterations: 100,
    }
}

fn crop(method: BellmanMethod) -> BellmanSpec {
    BellmanSpec {
        states: vec!["dry".into(), "wet".into()],
        actions: vec!["wait".into(), "irrigate".into(), "harvest".into()],
        rewards: vec![0., -0.5, 100., 0.5, 100., 2.],
        feasible: vec![true, true, false, true, false, true],
        transitions: vec![0.95, 0.05, 0.15, 0.85, 0., 0., 0.1, 0.9, 0., 0., 0.8, 0.2],
        discount: 0.9,
        method,
        tolerance: 1e-12,
        max_iterations: 500,
    }
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 2e-11,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn inventory_policy_matches_geometric_sales_stream() {
    for method in [ValueIteration, PolicyIteration] {
        let spec = inventory(method);
        let fit = bellman(&spec).unwrap();
        assert_eq!(fit.states, spec.states);
        assert_eq!(fit.actions, spec.actions);
        assert_eq!(fit.method, method);
        assert_eq!(fit.policy, [0, 1]);
        assert_eq!(fit.transition, [0., 1., 1., 0.]);
        assert!(fit.residual <= spec.tolerance);
        assert!((1..=spec.max_iterations).contains(&fit.iterations));
        // A full shop sells every other period, starting immediately.
        close(fit.values[1], 2.0 / (1.0 - spec.discount.powi(2)));
        close(fit.values[0], 4.0 / 3.0);
    }
}

#[test]
fn delayed_investment_matches_all_four_stationary_policies() {
    // Independently enumerate the policies by Cramer's rule. Each tuple
    // gives the immediate reward and probability of wet soil next period.
    let mut best = [f64::NEG_INFINITY; 2];
    for (r0, p0) in [(0., 0.05), (-0.5, 0.85)] {
        for (r1, p1) in [(0.5, 0.9), (2., 0.2)] {
            let a = 1.0 - 0.9 * (1.0 - p0);
            let b = -0.9 * p0;
            let c = -0.9 * (1.0 - p1);
            let d = 1.0 - 0.9 * p1;
            let det = a * d - b * c;
            best[0] = best[0].max((r0 * d - r1 * b) / det);
            best[1] = best[1].max((a * r1 - c * r0) / det);
        }
    }
    // R 4.6.1 solve(diag(2) - .9 * P, r) over the same four policies.
    close(best[0], 7.066246056782342);
    close(best[1], 8.6435331230284);
    for method in [ValueIteration, PolicyIteration] {
        let spec = crop(method);
        let fit = bellman(&spec).unwrap();
        assert_eq!(fit.policy, [1, 2]);
        assert_eq!(fit.transition, [0.15, 0.85, 0.8, 0.2]);
        for (&actual, expected) in fit.values.iter().zip(best) {
            close(actual, expected);
        }
        let dry = fit.values[0];
        let wet = fit.values[1];
        let dry_update =
            (0.9 * (0.95 * dry + 0.05 * wet)).max(-0.5 + 0.9 * (0.15 * dry + 0.85 * wet));
        let wet_update =
            (0.5 + 0.9 * (0.1 * dry + 0.9 * wet)).max(2.0 + 0.9 * (0.8 * dry + 0.2 * wet));
        let residual = (dry_update - dry).abs().max((wet_update - wet).abs());
        assert!((residual - fit.residual).abs() < 5e-15);
        assert!(fit.residual <= spec.tolerance);
        assert!(fit.iterations > 1);
    }
}

#[test]
fn zero_discount_handles_negative_rewards_and_breaks_ties_in_order() {
    for method in [ValueIteration, PolicyIteration] {
        let mut spec = inventory(method);
        spec.discount = 0.;
        spec.rewards = vec![-2., 0., -1., -1.];
        spec.max_iterations = 1;
        let fit = bellman(&spec).unwrap();
        assert_eq!(fit.policy, [0, 0]);
        assert_eq!(fit.values, [-2., -1.]);
        assert_eq!(fit.iterations, 1);
        assert_eq!(fit.residual, 0.);
    }
}

#[test]
fn value_iteration_tests_the_returned_values_after_the_final_update() {
    let spec = BellmanSpec {
        states: vec!["active".into()],
        actions: vec!["operate".into()],
        rewards: vec![1.],
        feasible: vec![true],
        transitions: vec![1.],
        discount: 0.5,
        method: ValueIteration,
        tolerance: 0.25,
        max_iterations: 2,
    };
    let fit = bellman(&spec).unwrap();
    assert_eq!(fit.iterations, 2);
    assert_eq!(fit.values, [1.5]);
    assert_eq!(fit.residual, 0.25);
}

#[test]
fn iteration_limit_and_overflow_return_errors_without_partial_results() {
    for method in [ValueIteration, PolicyIteration] {
        let mut spec = crop(method);
        spec.max_iterations = 1;
        assert!(
            matches!(bellman(&spec), Err(Error::Internal(s)) if s.contains("did not converge"))
        );
        let mut spec = inventory(method);
        spec.rewards.fill(f64::MAX);
        assert!(matches!(bellman(&spec), Err(Error::Internal(_))));
    }
}

#[test]
fn rounding_to_unchanged_values_does_not_certify_the_equations() {
    // State two pays 1e16 forever. The first state's one-time unit reward
    // is lost on rounding 1 + 0.5 * 2e16. The residual is still one.
    for method in [ValueIteration, PolicyIteration] {
        let spec = BellmanSpec {
            states: vec!["initial".into(), "permanent".into()],
            actions: vec!["hold".into()],
            rewards: vec![1., 1e16],
            feasible: vec![true, true],
            transitions: vec![0., 1., 0., 1.],
            discount: 0.5,
            method,
            tolerance: 0.25,
            max_iterations: 100,
        };
        assert!(matches!(bellman(&spec), Err(Error::Internal(s)) if s.contains("stalled")));
    }
}

#[test]
fn discount_product_roundoff_cannot_certify_tight_absolute_tolerance() {
    use finstack_quant_core::math::stats::exact::{rational, rational_to_f64};

    let mut spec = BellmanSpec {
        states: vec!["active".into()],
        actions: vec!["hold".into()],
        rewards: vec![1e8],
        feasible: vec![true],
        transitions: vec![1.],
        discount: 0.99,
        method: PolicyIteration,
        tolerance: 1e-8,
        max_iterations: 5000,
    };
    let fit = bellman(&spec).unwrap();
    let exact = rational(1e8).unwrap()
        + (rational(0.99).unwrap() - rational(1.).unwrap()) * rational(fit.values[0]).unwrap();
    let residual = rational_to_f64(&exact).unwrap().abs();
    assert!(residual > 6e-9 && residual < 7e-9);
    assert_eq!(fit.residual, residual);
    spec.tolerance = 1e-12;
    for method in [PolicyIteration, ValueIteration] {
        spec.method = method;
        assert!(matches!(bellman(&spec), Err(Error::Internal(s)) if s.contains("stalled")));
    }
}

#[test]
fn transition_product_rounding_preserves_exact_ties_and_close_alternatives() {
    let reward = 5e8_f64.next_up();
    let mut spec = BellmanSpec {
        states: vec!["A".into(), "B".into()],
        actions: vec!["first".into(), "second".into()],
        rewards: vec![reward, reward, reward, 0.],
        feasible: vec![true, true, true, false],
        transitions: vec![1., 0., 0.25, 0.75, 0., 1., 0., 0.],
        discount: 0.5,
        method: PolicyIteration,
        tolerance: 1e-12,
        max_iterations: 100,
    };
    // Both actions yield exactly the same reward stream. Rounding 0.75 v
    // before summing would give the second action an artificial advantage.
    let fit = bellman(&spec).unwrap();
    assert_eq!(fit.policy, [0, 0]);
    assert_eq!(fit.residual, 0.);

    // The two binary inputs now sum to 1 + 2^-55, within the row tolerance.
    // Their advantage is smaller than an ulp of the rounded values.
    spec.rewards[..3].fill(5e8);
    spec.transitions[2..4].copy_from_slice(&[0.1, 0.9]);
    spec.tolerance = 2e-8;
    let fit = bellman(&spec).unwrap();
    assert_eq!(fit.policy, [1, 0]);
    assert_eq!(fit.residual, 5e8 * 2.0_f64.powi(-55));
}

#[test]
fn every_available_transition_must_be_a_probability_row() {
    for (index, bad) in [
        (0, -0.01),
        (1, 0.9),
        (2, 1.),
        (3, f64::NAN),
        (5, f64::INFINITY),
        (6, 1.1),
    ] {
        let mut spec = inventory(PolicyIteration);
        spec.transitions[index] = bad;
        assert!(matches!(bellman(&spec), Err(Error::Validation(_))));
    }
    let mut spec = inventory(ValueIteration);
    spec.discount = 1.0 - f64::EPSILON;
    spec.transitions[0] = 1e-13;
    assert!(matches!(bellman(&spec), Err(Error::Validation(_))));
}

#[test]
fn rejects_unavailable_states_bad_controls_and_inconsistent_dimensions() {
    let base = || inventory(ValueIteration);
    for spec in [
        BellmanSpec {
            states: vec!["".into(), "full".into()],
            ..base()
        },
        BellmanSpec {
            actions: vec!["sell".into(), "sell".into()],
            ..base()
        },
        BellmanSpec {
            feasible: vec![false, false, true, true],
            ..base()
        },
        BellmanSpec {
            feasible: vec![true],
            ..base()
        },
        BellmanSpec {
            transitions: vec![],
            ..base()
        },
        BellmanSpec {
            rewards: vec![0., f64::NAN, 0., 2.],
            ..base()
        },
        BellmanSpec {
            rewards: vec![0.],
            ..base()
        },
        BellmanSpec {
            discount: -0.1,
            ..base()
        },
        BellmanSpec {
            discount: 1.,
            ..base()
        },
        BellmanSpec {
            discount: f64::NAN,
            ..base()
        },
        BellmanSpec {
            tolerance: 0.,
            ..base()
        },
        BellmanSpec {
            tolerance: f64::INFINITY,
            ..base()
        },
        BellmanSpec {
            max_iterations: 0,
            ..base()
        },
    ] {
        assert!(
            matches!(bellman(&spec), Err(Error::Validation(_))),
            "{spec:?}"
        );
    }
}

#[test]
fn serializes_snake_case_solver_choices_and_rejects_unknown_fields() {
    let spec = inventory(PolicyIteration);
    let mut wire = serde_json::to_value(&spec).unwrap();
    assert_eq!(wire["method"], "policy_iteration");
    assert_eq!(
        serde_json::from_value::<BellmanSpec>(wire.clone()).unwrap(),
        spec
    );
    wire["other"] = 1.into();
    assert!(serde_json::from_value::<BellmanSpec>(wire).is_err());
    let fit = bellman(&inventory(ValueIteration)).unwrap();
    let mut wire = serde_json::to_value(&fit).unwrap();
    assert_eq!(wire["method"], "value_iteration");
    assert_eq!(
        serde_json::from_value::<BellmanFit>(wire.clone()).unwrap(),
        fit
    );
    wire["other"] = 1.into();
    assert!(serde_json::from_value::<BellmanFit>(wire).is_err());
}

#[test]
fn large_reward_policy_iteration_converges_without_false_stall() {
    let mut pi = inventory(PolicyIteration);
    pi.rewards = pi.rewards.into_iter().map(|r| r * 1e12).collect();
    pi.tolerance = 1e-3;
    let mut vi = pi.clone();
    vi.method = ValueIteration;
    let fit_pi = bellman(&pi).unwrap();
    let fit_vi = bellman(&vi).unwrap();
    assert_eq!(fit_pi.policy, fit_vi.policy);
    assert!(fit_pi.residual <= pi.tolerance);
}
