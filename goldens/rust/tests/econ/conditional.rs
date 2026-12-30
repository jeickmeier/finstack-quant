//! Conditional VAR paths under hard and noisy guidance, against a dense R solve.

use finstack_quant_econ::{
    ConditionalVarSpec, InitialMoments, MacroPath, Restriction, Scenario, VarSpec, conditional_var,
    var,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    known: bool,
    current: i32,
    end: i32,
    first: i32,
    history: Vec<f64>,
    initial: Vec<f64>,
    prior: Vec<f64>,
    p: usize,
    beta: Vec<f64>,
    sigma: Vec<f64>,
    innovations: Vec<f64>,
    base_mean: Vec<f64>,
    base_covariance: Vec<f64>,
    scenario_mean: Vec<f64>,
    scenario_covariance: Vec<f64>,
}

fn cases() -> Vec<Case> {
    load_suite_from_str::<Case>(include_str!("../../../data/econ/conditional.json"))
        .unwrap()
        .cases
}

fn names() -> Vec<String> {
    vec!["activity".into(), "rate".into()]
}

fn scenario() -> Scenario {
    Scenario {
        name: "downside".into(),
        restrictions: vec![
            Restriction {
                driver: "activity".into(),
                horizon: 1,
                unit: "decimal".into(),
                relative: true,
                value: -0.02,
                variance: 0.0,
            },
            Restriction {
                driver: "rate".into(),
                horizon: 2,
                unit: "decimal".into(),
                relative: false,
                value: 0.028,
                variance: 0.000009,
            },
        ],
    }
}

fn condition(case: &Case, end: i32, scenario: Scenario) -> Vec<MacroPath> {
    let fit = conditional_var(&ConditionalVarSpec {
        names: names(),
        history: (1..)
            .zip(case.history.as_chunks::<2>().0.iter().map(|r| r.to_vec()))
            .collect(),
        initial: (!case.known).then(|| InitialMoments {
            mean: case.initial.clone(),
            covariance: case.prior.clone(),
        }),
        current: case.current,
        end,
        max_lags: 2,
        scenarios: vec![scenario],
    })
    .unwrap();
    assert!(fit.warnings.is_empty());
    fit.paths
}

fn compare(got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len());
    for (i, (a, b)) in got.iter().zip(want).enumerate() {
        assert!(
            (a - b).abs() <= 1e-10 + 1e-8 * b.abs(),
            "coordinate {i}: {a} vs {b}"
        );
    }
}

#[test]
fn simultaneous_hard_and_noisy_guidance_match_independent_dense_r_solve() {
    let cases = cases();
    assert_eq!(cases.len(), 2);
    for case in cases {
        let paths = condition(&case, case.end, scenario());
        assert_eq!(paths.len(), 2);
        let base = &paths[0];
        let stress = &paths[1];
        assert_eq!((base.first, base.lags), (case.first, case.p));
        assert!(base.fixed_parameters && base.spectral_radius < 1.);
        assert_eq!(base.name, "base");
        assert_eq!(stress.name, "downside");
        assert_eq!(base.coefficients, stress.coefficients);
        compare(&base.coefficients, &case.beta);
        compare(&base.innovation_covariance, &case.sigma);
        compare(&base.innovations, &case.innovations);
        compare(&base.mean, &case.base_mean);
        compare(&base.covariance, &case.base_covariance);
        compare(&stress.mean, &case.scenario_mean);
        compare(&stress.covariance, &case.scenario_covariance);
        let r = &stress.restrictions[0];
        assert_eq!(r.period, case.current + 1);
        // R conditional.json records both the pre-guidance mean
        // and the exact activity restriction in original units.
        let activity = case.initial.len();
        compare(
            &[r.base, r.target],
            &[case.base_mean[activity], case.scenario_mean[activity]],
        );
        assert_eq!(r.residual, 0.0);
        assert!(stress.restrictions[1].residual.abs() > 0.);
        let d = base.mean.len();
        let hard = case.initial.len();
        for j in 0..d {
            assert_eq!(stress.covariance[hard * d + j], 0.);
            assert_eq!(stress.covariance[j * d + hard], 0.);
        }
        // Observed coordinates retain their released values even when
        // other bridge slots are correlated with the restriction.
        assert_eq!(base.mean[0], stress.mean[0]);
        if case.known {
            let fit = var(
                &case.history,
                &VarSpec {
                    names: names(),
                    lags: case.p,
                    intercept: true,
                    horizon: 3,
                },
            )
            .unwrap();
            assert!(fit.stable);
            assert_eq!(base.lags, fit.spec.lags);
            assert_eq!(base.spectral_radius, fit.spectral_radius);
            assert_eq!(base.n_obs, fit.n_obs);
            assert_eq!(base.coefficients, fit.coefficients);
            assert_eq!(base.innovations, fit.innovations);
            assert_eq!(base.innovation_covariance, fit.covariance);
            compare(&base.mean[2..], &fit.forecasts);
            for t in 1..=3 {
                for i in 0..2 {
                    let pos = (t * 2 + i) * d + t * 2;
                    let reference = (t - 1) * 4 + i * 2;
                    compare(
                        &base.covariance[pos..pos + 2],
                        &fit.forecast_covariance[reference..reference + 2],
                    );
                }
            }
        }
    }
}

#[test]
fn distant_guidance_preserves_the_conditioned_marginal_on_the_requested_dates() {
    for case in cases() {
        let restricted = |guidance| condition(&case, case.current + 1, guidance);
        let paths = restricted(scenario());
        let stress = &paths[1];
        let n = case.initial.len() + names().len();
        compare(&stress.mean, &case.scenario_mean[..n]);
        assert_eq!(stress.covariance.len(), n * n);
        for (i, row) in stress.covariance.chunks_exact(n).enumerate() {
            let start = i * case.scenario_mean.len();
            compare(row, &case.scenario_covariance[start..start + n]);
        }
        assert_eq!(stress.restrictions[1].period, case.current + 2);
        let mut near_only = scenario();
        near_only.restrictions.truncate(1);
        let near = restricted(near_only);
        assert_eq!(paths[0], near[0]);
        assert!((stress.mean[n - 1] - near[1].mean[n - 1]).abs() > 1e-10);
    }
}
