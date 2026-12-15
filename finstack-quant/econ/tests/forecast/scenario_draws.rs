//! Restrictions outside the requested projection must not change the paired draws.

use finstack_quant_econ::{QuarterlyForecastSpec, Restriction, Scenario, forecast};

fn scenario(name: &str, horizon: u32, value: f64) -> Scenario {
    Scenario {
        name: name.into(),
        restrictions: vec![Restriction {
            driver: "output".into(),
            horizon,
            unit: "decimal".into(),
            value,
            relative: true,
            variance: 0.,
        }],
    }
}

#[test]
fn adding_long_or_failed_restrictions_preserves_every_baseline_draw() {
    let mut spec: QuarterlyForecastSpec =
        serde_json::from_str(include_str!("../../examples/quarterly_borrower.json")).unwrap();
    spec.decisions.retain(|d| d.id == "2025-09-30");
    spec.decisions[0].horizons = vec![1];
    spec.targets.retain(|t| t.name == "fcf");
    spec.models = vec!["dynamic".into()];
    spec.combinations.clear();
    spec.scenarios.clear();
    let sim = spec.simulation.as_mut().unwrap();
    assert_eq!((sim.seed, sim.replications), (20261214, 199));
    sim.retain_draws = true;
    let reference = forecast(&spec).unwrap();
    let base = &reference.rows[0];
    let draws = base.distribution.as_ref().unwrap().draws.as_ref().unwrap();
    assert_eq!(draws.len(), 199);
    assert!(draws.iter().any(|x| *x < 0.));

    spec.scenarios = vec![scenario("near", 1, -0.02)];
    let near = forecast(&spec).unwrap();
    spec.scenarios.push(scenario("far", 12, -0.02));
    for add_failure in [false, true] {
        if add_failure {
            spec.scenarios.push(scenario("overflow", 20, f64::MAX));
            spec.scenarios.reverse();
        }
        let run = forecast(&spec).unwrap();
        assert_eq!(base, &run.rows[0]);
        let row = |label: &str| run.rows.iter().find(|r| r.scenario == label).unwrap();
        assert_eq!(row("near"), &near.rows[1]);
        let decision = &run.decisions[0];
        assert_eq!(decision.paths.len(), 3);
        assert_eq!(decision.paths[0], reference.decisions[0].paths[0]);
        let far = decision.paths.iter().find(|p| p.name == "far").unwrap();
        assert_eq!(far.mean.len(), decision.paths[0].mean.len());
        assert_eq!(far.covariance.len(), far.mean.len().pow(2));
        assert_eq!(far.restrictions[0].period, spec.decisions[0].origin + 12);
        assert_eq!(far.restrictions[0].residual, 0.);
        if add_failure {
            assert!(decision.warnings.iter().any(|w| w.contains("overflow")));
        }
    }
}
