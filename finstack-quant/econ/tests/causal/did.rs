//! Independent adoption-study fixtures and joint inference checks.

use finstack_quant_core::Error;
use finstack_quant_econ::{Covariance, DidSpec, FeSpec, PanelIndex, did, fixed_effects};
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

#[test]
fn two_period_contrast_has_analytic_unit_influence_interval() {
    let spec = DidSpec {
        entities: vec![0, 0, 1, 1, 2, 2, 3, 3],
        periods: vec![5, 6, 5, 6, 5, 6, 5, 6],
        level: 0.95,
    };
    let y = [3., 9., 2., 4., 1., 4., 3., 4.];
    let treated = [false, true, false, true, false, false, false, false];
    let fit = did(&y, &treated, &spec).expect("two-period balanced panel");
    // Mean changes are 4 and 2. Entity contributions are 1, −1, −1/2 and 1/2.
    close(fit.simple.estimate, 2.0);
    assert!(fit.simple.unavailable.is_none());
    close(fit.simple.std_error.unwrap(), 2.5_f64.sqrt());
    let radius = 1.959963984540054 * 2.5_f64.sqrt();
    close(fit.simple.lower.unwrap(), 2.0 - radius);
    close(fit.simple.upper.unwrap(), 2.0 + radius);
    assert_eq!(fit.cells[1].effect, fit.simple);
    assert_eq!(fit.events[1].effect, fit.simple);
    assert_eq!(
        fit.names,
        ["cell(6,5)", "cell(6,6)", "event(-1)", "event(0)", "simple"]
    );
    close(fit.covariance[1][4], 2.5);
    assert_eq!(fit.covariance[0], vec![0.0; 5]);
}

#[test]
fn singleton_treatment_and_control_keep_effect_and_deterministic_reference() {
    let spec = DidSpec {
        entities: vec![0, 0, 1, 1],
        periods: vec![1, 2, 1, 2],
        level: 0.95,
    };
    let fit = did(&[0., 4., 1., 2.], &[false, true, false, false], &spec).unwrap();
    assert_eq!(fit.simple.estimate, 3.);
    assert_eq!(fit.cells[1].effect, fit.simple);
    assert_eq!(fit.events[1].effect, fit.simple);
    assert_eq!(fit.simple.std_error, None);
    assert_eq!(fit.simple.lower, None);
    assert_eq!(fit.simple.upper, None);
    let reason = fit.simple.unavailable.as_deref().unwrap();
    assert!(reason.contains("control") && reason.contains("cohort"));
    let reference = &fit.events[0].effect;
    assert_eq!(fit.events[0].event_time, -1);
    assert_eq!(&fit.cells[0].effect, reference);
    assert_eq!(reference.estimate, 0.);
    assert_eq!(reference.std_error, Some(0.));
    assert_eq!(reference.lower, Some(0.));
    assert_eq!(reference.upper, Some(0.));
    assert_eq!(reference.unavailable, None);
}

#[test]
fn support_is_local_to_contributing_cohorts() {
    let (y, treated, spec) = study([2, 1, 2], true);
    let fit = did(&y, &treated, &spec).unwrap();
    assert!(
        fit.simple
            .unavailable
            .as_deref()
            .unwrap()
            .contains("cohort")
    );
    for cell in &fit.cells {
        let supported = cell.event_time == -1 || cell.cohort == 2;
        assert_eq!(cell.effect.std_error.is_some(), supported);
        assert_eq!(cell.effect.unavailable.is_none(), supported);
    }
    for event in &fit.events {
        // Only the first cohort contributes at +2. Both contribute to 0 and +1.
        let supported = matches!(event.event_time, -1 | 2);
        assert_eq!(event.effect.std_error.is_some(), supported);
        assert_eq!(event.effect.lower.is_some(), supported);
        assert_eq!(event.effect.upper.is_some(), supported);
        assert_eq!(event.effect.unavailable.is_none(), supported);
    }
    let (y, treated, spec) = study([2, 2, 1], true);
    let fit = did(&y, &treated, &spec).unwrap();
    assert!(
        fit.simple
            .unavailable
            .as_deref()
            .unwrap()
            .contains("control")
    );
    assert!(
        fit.events
            .iter()
            .all(|event| { event.effect.std_error.is_some() == (event.event_time == -1) })
    );
}

#[test]
fn staggered_paths_distinguish_simple_dynamic_and_twfe() {
    let (mut y, mut treated, mut spec) = study([1, 1, 1], false);
    let fit = did(&y, &treated, &spec).expect("staggered adoption");
    assert_eq!((fit.observations, fit.units, fit.controls), (12, 3, 1));
    let dynamic: Vec<_> = fit
        .events
        .iter()
        .map(|e| (e.event_time, e.effect.estimate))
        .collect();
    assert_eq!(dynamic, [(-2, 0.), (-1, 0.), (0, 6.), (1, 8.), (2, 6.)]);
    assert_eq!(fit.events[4].cohorts, 1);
    assert_eq!(fit.events[2].units, 2);
    assert_eq!(fit.cells[4].event_time, -2);
    assert!(fit.cells[4].pre);
    assert!(!fit.cells[6].pre);
    close(fit.cells[4].simple_weight, 0.);
    close(fit.cells[1].event_weight, 0.5);
    close(fit.cells[1].simple_weight, 0.2);
    close(fit.simple.estimate, 6.8);
    // Even with no within-group dispersion the estimated group shares vary.
    assert!(fit.events[2].effect.std_error.is_none());
    assert!(fit.simple.std_error.is_none());
    for (label, expected) in [("event(0)", 8.), ("simple", 2.0 * 1.68_f64.powi(2))] {
        let i = fit.names.iter().position(|name| name == label).unwrap();
        close(fit.covariance[i][i], expected);
    }

    // The static two-way FE coefficient assigns different timing weights.
    let exposure: Vec<_> = treated.iter().map(|&t| f64::from(t)).collect();
    let fe = FeSpec {
        names: vec!["treated".into()],
        panel: PanelIndex {
            entities: spec.entities.clone(),
            periods: spec.periods.clone(),
            time_effects: true,
        },
        covariance: Covariance::Classical,
        level: spec.level,
    };
    let twfe = fixed_effects(&exposure, &y, &fe).expect("static two-way FE comparison");
    close(twfe.fit.coefficients[0], 7.4);
    y.reverse();
    treated.reverse();
    spec.entities.reverse();
    spec.periods.reverse();
    assert_eq!(did(&y, &treated, &spec).expect("reversed rows"), fit);

    let (y, treated, spec) = study([2, 1, 1], false);
    let unequal = did(&y, &treated, &spec).expect("unequal cohorts");
    close(unequal.simple.estimate, 46. / 8.);
    close(unequal.events[2].effect.estimate, 14. / 3.);
    close(unequal.cells[1].event_weight, 2. / 3.);
    close(unequal.cells[1].simple_weight, 2. / 8.);
}

// Independent case-weight perturbation. Refit all contrasts, including the
// composition of each event time and of the set of treated observations.
fn weighted_study(y: &[f64], weights: &[f64]) -> Vec<f64> {
    let average = |begin: usize, end: usize, base: usize, t: usize| {
        let denominator = weights[begin..end].iter().sum::<f64>();
        (begin..end)
            .map(|i| (y[4 * i + t] - y[4 * i + base]) * weights[i])
            .sum::<f64>()
            / denominator
    };
    let mut out = Vec::new();
    for (begin, end, base) in [(0, 7, 0), (7, 18, 1)] {
        for t in 0..4 {
            out.push(average(begin, end, base, t) - average(18, 31, base, t));
        }
    }
    let a = weights[..7].iter().sum::<f64>();
    let b = weights[7..18].iter().sum::<f64>();
    out.push(out[4]);
    out.push(0.0);
    out.push((a * out[1] + b * out[6]) / (a + b));
    out.push((a * out[2] + b * out[7]) / (a + b));
    out.push(out[3]);
    out.push((a * (out[1] + out[2] + out[3]) + b * (out[6] + out[7])) / (3. * a + 2. * b));
    out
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
    let suite = load_suite_from_str::<DidReference>(include_str!("../golden/did.json"))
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
    let mut weights = vec![1.0; 31];
    let expected = weighted_study(&y, &weights);
    let observed: Vec<_> = fit
        .cells
        .iter()
        .map(|c| &c.effect)
        .chain(fit.events.iter().map(|e| &e.effect))
        .chain([&fit.simple])
        .collect();
    assert_eq!(observed.len(), expected.len());
    let mut covariance = vec![vec![0.0; expected.len()]; expected.len()];
    let step = 0.0001;
    for unit in 0..31 {
        weights[unit] = 1.0 + step;
        let plus = weighted_study(&y, &weights);
        weights[unit] = 1.0 - step;
        let minus = weighted_study(&y, &weights);
        weights[unit] = 1.0;
        let derivative: Vec<_> = plus
            .iter()
            .zip(&minus)
            .map(|(p, m)| (p - m) / (2. * step))
            .collect();
        for (row, a) in covariance.iter_mut().zip(&derivative) {
            for (entry, b) in row.iter_mut().zip(&derivative) {
                *entry += a * b;
            }
        }
    }
    for (i, effect) in observed.iter().enumerate() {
        close(effect.estimate, expected[i]);
        close(effect.std_error.unwrap().powi(2), covariance[i][i]);
        for (j, &value) in covariance[i].iter().enumerate() {
            close(fit.covariance[i][j], value);
            assert_eq!(fit.covariance[i][j], fit.covariance[j][i]);
        }
    }
}

#[test]
fn maintains_calendar_gaps_and_rejects_missing_baselines() {
    let (y, treated, mut spec) = study([2, 2, 2], false);
    for p in &mut spec.periods {
        if *p == 4 {
            *p = 8;
        }
    }
    let fit = did(&y, &treated, &spec).expect("common post-adoption gap");
    assert!(fit.events.iter().all(|e| e.event_time != 2));
    assert!(fit.events.iter().any(|e| e.event_time == 6));
    for p in &mut spec.periods {
        if *p == 1 {
            *p = -5;
        }
    }
    assert!(matches!(
        did(&y, &treated, &spec),
        Err(Error::Validation(_))
    ));
}

#[test]
fn rejects_invalid_designs_and_nonfinite_arithmetic() {
    let (y, treated, spec) = study([2, 2, 2], false);
    let reject = |outcomes: &[f64], flags: &[bool], keys: &DidSpec| {
        assert!(matches!(
            did(outcomes, flags, keys),
            Err(Error::Validation(_))
        ));
    };
    reject(&y[1..], &treated, &spec);
    reject(&y, &vec![false; y.len()], &spec);
    let mut bad = spec.clone();
    bad.level = 1.0;
    reject(&y, &treated, &bad);
    bad = spec.clone();
    bad.periods[1] = 1;
    reject(&y, &treated, &bad);
    bad.periods[1] = 0;
    reject(&y, &treated, &bad);
    let mut flags = treated.clone();
    flags[2] = false;
    reject(&y, &flags, &spec);
    flags = treated.clone();
    flags[0] = true;
    reject(&y, &flags, &spec);
    let mut values = y;
    values[2] = f64::NAN;
    reject(&values, &treated, &spec);
    values[0] = f64::MAX;
    values[2] = -f64::MAX;
    assert!(matches!(
        did(&values, &treated, &spec),
        Err(Error::Internal(_))
    ));
    let (y, treated, spec) = study([1, 1, 0], false);
    reject(&y, &treated, &spec);
}

#[test]
fn excessive_joint_output_is_rejected_before_covariance_allocation() {
    let periods: Vec<_> = (0..5_000).chain(0..5_000).collect();
    let spec = DidSpec {
        entities: (0..10_000).map(|i| i / 5_000).collect(),
        periods,
        level: 0.95,
    };
    let mut treated = vec![false; 10_000];
    treated[1..5_000].fill(true);
    let err = did(&vec![0.; 10_000], &treated, &spec).expect_err("joint output exceeds budget");
    assert!(matches!(err, Error::Internal(_)));
}

#[test]
fn mixed_scale_score_allows_other_units_and_rejects_total_underflow() {
    let spec = DidSpec {
        entities: vec![0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5],
        periods: vec![1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2],
        level: 0.95,
    };
    let treated = vec![
        false, true, false, true, false, true, false, true, false, false, false, false,
    ];
    let mixed = vec![
        0.0, 1.0, 0.0, -1.0, 0.0, 1e-165, 0.0, -1e-165, 0.0, 0.0, 0.0, 0.0,
    ];
    let fit = did(&mixed, &treated, &spec).unwrap();
    close(fit.simple.estimate, 0.0);
    assert!(fit.simple.std_error.unwrap() > 0.0);

    let underflowed = vec![
        0.0, 1e-165, 0.0, -1e-165, 0.0, 1e-165, 0.0, -1e-165, 0.0, 0.0, 0.0, 0.0,
    ];
    assert!(matches!(
        did(&underflowed, &treated, &spec),
        Err(Error::Internal(_))
    ));
}
