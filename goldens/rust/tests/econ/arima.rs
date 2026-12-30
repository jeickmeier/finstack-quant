//! Conditional ARIMA checks cover common scoring rows, moving average signs and the
//! accumulation of shocks when forecasts return to levels.

use finstack_quant_econ::{ArimaSpec, arima};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    y: Vec<f64>,
    spec: ArimaSpec,
    p: usize,
    coefficients: Vec<f64>,
    innovations: Vec<f64>,
    variance: f64,
    forecasts: Vec<f64>,
    forecast_variance: Vec<f64>,
    bic_by_order: Vec<f64>,
}

fn reference(spec: &ArimaSpec) -> Case {
    let suite = load_suite_from_str::<Case>(include_str!("../../../data/econ/arima.json")).unwrap();
    assert_eq!(suite.cases.len(), 4);
    suite
        .cases
        .into_iter()
        .find(|case| &case.spec == spec)
        .unwrap()
}

fn compare(case: &Case) {
    let fit = arima(&case.y, &case.spec).unwrap();
    let nonlinear = case.spec.q > 0;
    let tolerance = if nonlinear { 1e-6 } else { 1e-12 };
    assert_eq!(fit.p, case.p);
    assert_eq!(fit.n_obs, case.innovations.len());
    assert_eq!(fit.iterations > 0, nonlinear);
    close(&fit.coefficients, &case.coefficients, tolerance);
    close(&fit.innovations, &case.innovations, tolerance);
    close(
        &[fit.variance],
        &[case.variance],
        if nonlinear { 1e-9 } else { 1e-12 },
    );
    close(&fit.forecasts, &case.forecasts, tolerance);
    close(&fit.forecast_variance, &case.forecast_variance, tolerance);
    close(&fit.bic_by_order, &case.bic_by_order, 1e-12);
    if case.spec.select_p {
        close(&[fit.bic], &[case.bic_by_order[case.p]], 1e-12);
    }
}

fn spec(p: usize, d: usize, q: usize) -> ArimaSpec {
    ArimaSpec {
        p,
        d,
        q,
        intercept: false,
        select_p: false,
        horizon: 3,
    }
}

fn close(actual: &[f64], expected: &[f64], tolerance: f64) {
    assert_eq!(actual.len(), expected.len());
    for (&got, &want) in actual.iter().zip(expected) {
        assert!(
            (got - want).abs() <= tolerance * (1.0 + want.abs()),
            "{got} vs {want}"
        );
    }
}

#[test]
fn mixed_model_matches_independent_r_conditional_fit() {
    compare(&reference(&spec(1, 0, 1)));
}

#[test]
fn moving_average_intercept_and_variance_follow_response_units() {
    let mut model = spec(0, 0, 1);
    model.intercept = true;
    let case = reference(&model);
    compare(&case);
    // Moving-average rows of goldens/data/econ/arima.json converted offline to each reporting unit.
    for (scale, offset, variance, forecasts, atol, vtol) in [
        (
            1e-80,
            3.156832125241092e-81,
            1.9915316923899374e-160,
            [
                9.340927282469674e-81,
                3.156832125241092e-81,
                3.156832125241092e-81,
            ],
            9.999999999999999e-87,
            1e-169,
        ),
        (
            1e+80,
            3.156832125241092e+79,
            1.9915316923899373e+160,
            [
                9.340927282469674e+79,
                3.156832125241092e+79,
                3.156832125241092e+79,
            ],
            1e+74,
            1e+151,
        ),
    ] {
        let y: Vec<_> = case.y.iter().map(|value| value * scale).collect();
        let fit = arima(&y, &model).unwrap();
        assert_eq!(fit.coefficients.len(), 2);
        assert!((fit.coefficients[0] - offset).abs() <= atol + 1e-6 * offset.abs());
        close(&[fit.coefficients[1]], &[0.47744591035161804], 1e-6);
        assert!((fit.variance - variance).abs() <= vtol + 1e-9 * variance);
        assert_eq!(fit.forecasts.len(), 3);
        for (actual, target) in fit.forecasts.iter().zip(forecasts) {
            assert!((actual - target).abs() <= atol + 1e-6 * target.abs());
        }
    }
}

#[test]
fn integrated_mixed_model_accumulates_responses_before_squaring() {
    compare(&reference(&spec(1, 1, 1)));
}

#[test]
fn bic_compares_same_rows_against_independent_r_lm_fits() {
    let mut model = spec(3, 0, 0);
    model.select_p = true;
    model.intercept = true;
    compare(&reference(&model));
}
