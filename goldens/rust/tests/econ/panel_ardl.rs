//! Panel ARDL tests compare mean-group dispersion with individual regressions and check the
//! pooled profile optimum.
//! See goldens/data/econ/panel_ardl.md and goldens/data/econ/panel_ardl.R for independent references.

use finstack_quant_econ::{PanelArdlSpec, panel_ardl};

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "got {actual}, expected {expected} within {tolerance}"
    );
}

#[test]
fn multivariate_profile_matches_bfgs_and_full_nuisance_information() {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Case {
        spec: PanelArdlSpec,
        long_run: [f64; 2],
        covariance: [[f64; 2]; 2],
        short_run: [f64; 5],
        log_likelihood: f64,
    }
    let suite = finstack_quant_test_utils::golden::load_suite_from_str::<Case>(include_str!(
        "../../../data/econ/panel_ardl.json"
    ))
    .unwrap();
    assert_eq!(suite.cases.len(), 1);
    let case = &suite.cases[0];
    let fit = panel_ardl(&case.spec).unwrap();
    assert!(fit.converged);
    assert_eq!(fit.units.len(), 6);
    assert_eq!(fit.units[0].rows.len(), 38);
    assert_eq!(fit.names, ["x", "z"]);
    assert_eq!(
        fit.short_run_names,
        ["dy[1]", "d(x)[0]", "d(z)[0]", "d(x)[1]", "d(z)[1]"]
    );
    close(fit.log_likelihood, case.log_likelihood, 1e-9);
    for (actual, expected) in fit.short_run.iter().zip(case.short_run) {
        close(*actual, expected, 2e-7);
    }
    let slopes = fit.long_run.unwrap();
    let covariance = fit.covariance.unwrap();
    assert_eq!(slopes.len(), 2);
    assert_eq!(covariance.len(), 2);
    for (i, expected) in case.long_run.iter().enumerate() {
        close(slopes[i], *expected, 2e-7);
        assert_eq!(covariance[i].len(), 2);
        for (j, entry) in case.covariance[i].iter().enumerate() {
            close(covariance[i][j], *entry, 2e-7);
        }
    }
}
