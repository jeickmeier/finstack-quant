//! Two-period treatment contrasts use unit-level uncertainty and exercise singleton groups.
//! Independent adoption-study fixtures and joint inference checks.

use finstack_quant_econ::{DidSpec, did};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-10 + 1e-8 * expected.abs(),
        "{actual} differs from {expected}"
    );
}

// Three groups adopt at dates 2, 3 and never. The common date shock is
// nonlinear and level differences across entities need not be parallel.
fn study(sizes: [usize; 3], noisy: bool) -> (Vec<f64>, Vec<bool>, DidSpec) {
    let mut spec = DidSpec {
        entities: Vec::new(),
        periods: Vec::new(),
        level: 0.95,
    };
    let mut y = Vec::new();
    let mut treated = Vec::new();
    let mut id = 0;
    for (g, size) in sizes.into_iter().enumerate() {
        let path = [[0., 2., 4., 6.], [0., 0., 10., 12.], [0.; 4]][g];
        for _ in 0..size {
            for (t, effect) in path.into_iter().enumerate() {
                spec.entities.push(id);
                spec.periods.push(t as i32 + 1);
                let noise = if noisy {
                    ((id as usize + 3) * (t + 7) % 13) as f64 / 4.0
                } else {
                    0.0
                };
                y.push(3.0 * f64::from(id) + [3., 1., 5., 8.][t] + effect + noise);
                treated.push(effect != 0.0);
            }
            id += 1;
        }
    }
    (y, treated, spec)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DidReference {
    y: Vec<f64>,
    treated: Vec<bool>,
    spec: DidSpec,
    labels: [String; 14],
    estimates: [f64; 14],
    std_errors: [f64; 14],
    lower: [f64; 14],
    upper: [f64; 14],
    covariance: [[f64; 14]; 14],
}

#[test]
fn noisy_study_matches_r_interactions_and_case_weight_inference() {
    let suite = load_suite_from_str::<DidReference>(include_str!("../../../data/econ/did.json"))
        .expect("R regression reference");
    assert_eq!(suite.meta.suite_id, "econ_did");
    assert_eq!(suite.cases.len(), 1);
    let case = &suite.cases[0];
    let (y, treated, spec) = study([7, 11, 13], true);
    assert_eq!(case.y, y);
    assert_eq!(case.treated, treated);
    assert_eq!(case.spec, spec);
    let fit = did(&y, &treated, &spec).expect("noisy panel");
    assert_eq!(fit.names, case.labels);
    let observed = fit
        .cells
        .iter()
        .map(|c| &c.effect)
        .chain(fit.events.iter().map(|e| &e.effect))
        .chain([&fit.simple]);
    // The R generator verifies sensitivity to doubling the derivative step.
    // Permit finite-difference noise in inference, including near-zero entries.
    let tolerance = suite.meta.extra["abs_tolerance"]
        .as_f64()
        .expect("tolerance");
    assert!(tolerance > 0.0 && tolerance <= 5e-9);
    let check = |actual: f64, expected: f64| {
        assert!(
            (actual - expected).abs() <= tolerance,
            "{actual} differs from R {expected}"
        );
    };
    for (i, effect) in observed.enumerate() {
        close(effect.estimate, case.estimates[i]);
        assert!(effect.unavailable.is_none());
        check(effect.std_error.unwrap(), case.std_errors[i]);
        check(effect.lower.unwrap(), case.lower[i]);
        check(effect.upper.unwrap(), case.upper[i]);
        for (j, &value) in case.covariance[i].iter().enumerate() {
            check(fit.covariance[i][j], value);
        }
    }
}

#[test]
fn noisy_joint_covariance_matches_independent_case_weight_derivatives() {
    let (y, treated, spec) = study([7, 11, 13], true);
    let fit = did(&y, &treated, &spec).expect("noisy panel");
    // Offline derivative reference from goldens/data/econ/did.R, which
    // perturbs each entity weight in all 14 contrasts at two step sizes.
    let suite =
        load_suite_from_str::<DidReference>(include_str!("../../../data/econ/did.json")).unwrap();
    let case = &suite.cases[0];
    let observed: Vec<_> = fit
        .cells
        .iter()
        .map(|c| &c.effect)
        .chain(fit.events.iter().map(|e| &e.effect))
        .chain([&fit.simple])
        .collect();
    assert_eq!(observed.len(), case.estimates.len());
    assert_eq!(fit.covariance.len(), 14);
    for (i, effect) in observed.iter().enumerate() {
        close(effect.estimate, case.estimates[i]);
        close(effect.std_error.unwrap(), case.std_errors[i]);
        assert_eq!(fit.covariance[i].len(), 14);
        for (j, &value) in case.covariance[i].iter().enumerate() {
            close(fit.covariance[i][j], value);
            assert_eq!(fit.covariance[i][j], fit.covariance[j][i]);
        }
    }
}
