//! Closed-form and independent R checks for VAR estimation and shock accounting.

use finstack_quant_econ::{LagSelection, VarFit, select_lags, var};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 2e-12 * expected.abs().max(1.0),
        "expected {expected}, got {actual}"
    );
}

fn near(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        close(a, b);
    }
}

#[derive(Deserialize)]
struct Reference {
    x: Vec<f64>,
    fit: VarFit,
    selection: LagSelection,
}

#[test]
fn matches_r_multivariate_qr_anova_and_companion_powers() {
    // A stationary three-series VAR(2) with constants and a slightly explosive
    // two-series VAR(3) without them. Regenerate with goldens/data/econ/var.R.
    let suite = load_suite_from_str::<Reference>(include_str!("../../../data/econ/var.json"))
        .expect("R multivariate regression reference");
    assert_eq!(suite.cases.len(), 2);
    for case in suite.cases {
        let expected = case.fit;
        let fitted = var(&case.x, &expected.spec).expect("full-sample VAR");
        assert_eq!(fitted.spec, expected.spec);
        assert_eq!(fitted.n_obs, expected.n_obs);
        assert_eq!(fitted.stable, expected.stable);
        close(fitted.spectral_radius, expected.spectral_radius);
        near(&fitted.coefficients, &expected.coefficients);
        near(&fitted.fitted, &expected.fitted);
        near(&fitted.innovations, &expected.innovations);
        near(&fitted.covariance, &expected.covariance);
        near(&fitted.forecasts, &expected.forecasts);
        near(&fitted.forecast_covariance, &expected.forecast_covariance);
        near(&fitted.irf, &expected.irf);
        near(&fitted.fevd, &expected.fevd);
        near(&fitted.shocks, &expected.shocks);
        near(&fitted.initial, &expected.initial);
        near(&fitted.deterministic, &expected.deterministic);
        near(&fitted.history, &expected.history);
        assert_eq!(fitted.granger.len(), expected.granger.len());
        for (test, reference) in fitted.granger.iter().zip(&expected.granger) {
            assert_eq!(
                (test.cause, test.response),
                (reference.cause, reference.response)
            );
            assert_eq!(
                (test.df_num, test.df_den),
                (reference.df_num, reference.df_den)
            );
            close(test.statistic, reference.statistic);
            close(test.p_value, reference.p_value);
        }

        let actual = select_lags(&case.x, &expected.spec).expect("common-sample lag search");
        let reference = case.selection;
        assert_eq!(actual.n_obs, reference.n_obs);
        assert_eq!(
            (actual.aic, actual.hq, actual.bic),
            (reference.aic, reference.hq, reference.bic)
        );
        assert_eq!(actual.scores.len(), reference.scores.len());
        for (score, target) in actual.scores.iter().zip(&reference.scores) {
            assert_eq!(score.lags, target.lags);
            close(score.aic, target.aic);
            close(score.hq, target.hq);
            close(score.bic, target.bic);
        }
    }
}
