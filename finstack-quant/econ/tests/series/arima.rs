//! Conditional ARIMA checks cover common scoring rows, moving average signs and the
//! accumulation of shocks when forecasts return to levels.

use finstack_quant_econ::{ArimaFit, ArimaSpec, arima};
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
    let suite = load_suite_from_str::<Case>(include_str!("../golden/arima.json")).unwrap();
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
fn autoregression_matches_exact_conditional_least_squares() {
    // Lagged sum of squares 8, cross product 4, errors [1,-1,0,...,0,4].
    let y = [2.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 4.0];
    let fit = arima(&y, &spec(1, 0, 0)).unwrap();
    assert_eq!((fit.p, fit.n_obs, fit.iterations), (1, 9, 0));
    close(&fit.coefficients, &[0.5], 1e-13);
    close(
        &[fit.variance, fit.ar_radius, fit.ma_radius],
        &[2.0, 0.5, 0.0],
        1e-13,
    );
    close(&fit.forecasts, &[2.0, 1.0, 0.5], 1e-13);
    close(&fit.forecast_variance, &[2.0, 2.5, 2.625], 1e-13);
    assert!(fit.bic_by_order.is_empty());
    close(
        &[fit.aic, fit.bic],
        &[35.779218222723614, 36.17366737739606],
        1e-13,
    );
}

#[test]
fn arima_rejects_unresolved_innovations_on_the_common_scoring_sample() {
    // x(t) = 100 + 0.5 x(t−1) exactly in binary arithmetic.
    let x = [100., 150., 175., 187.5, 193.75, 196.875, 198.4375];
    let model = ArimaSpec {
        intercept: true,
        ..spec(1, 0, 0)
    };
    // Independent 80-digit Python Decimal OLS AR(1) references evaluated on the
    // exact binary64-rounded inputs y[5] += 1e-8 * unit (n_obs=6, k=3). Residual
    // cancellation on ~200 levels is ~ulp(200)/1e-8 ≈ 2.84e-6 (so ~5.7e-6 relative
    // on variance and ~3.4e-5 additive on n * ln(variance) in BIC).
    for (unit, expected_var, expected_bic) in [
        (1., 1.980_576_466_204_918e-17, -208.360_810_997_972_24),
        (1e-60, 1.980_575_622_062_73e-137, -1_866.222_080_510_947_8),
        (1e60, 1.980_578_920_039_652_4e103, 1_449.500_463_391_434_6),
    ] {
        let mut y = x.map(|value| value * unit);
        for select_p in [false, true] {
            let settings = ArimaSpec { select_p, ..model };
            let error = arima(&y, &settings).unwrap_err();
            assert!(error.to_string().contains("innovation variance"), "{error}");
        }
        y[5] += 1e-8 * unit;
        let fit = arima(&y, &model).expect("resolved innovations");
        assert!(
            (fit.variance - expected_var).abs() <= 6e-6 * expected_var,
            "unit {unit}: variance {} vs {expected_var}",
            fit.variance
        );
        assert!(
            (fit.bic - expected_bic).abs() <= 4e-5,
            "unit {unit}: bic {} vs {expected_bic}",
            fit.bic
        );
    }
    let mut levels = vec![0.];
    for change in x {
        levels.push(levels.last().unwrap() + change);
    }
    assert!(arima(&levels, &ArimaSpec { d: 1, ..model }).is_err());
    assert!(arima(&x, &ArimaSpec { q: 1, ..model }).is_err());

    // The first value conditions the fit and is outside every scoring sample.
    // Independent 80-digit Python Decimal OLS BICs on t=1..6 (p=0: var=35/12, p=1: var=37/15).
    let grid = ArimaSpec {
        select_p: true,
        ..model
    };
    let fit = arima(&[1e20, 1., 3., 4., 2., 0., 5.], &grid).unwrap();
    close(
        &fit.bic_by_order,
        &[27.033_429_807_120_662, 27.819_747_075_392_325],
        1e-12,
    );
}

#[test]
fn integrated_paths_restore_levels_and_accumulate_shock_weights() {
    let mut model = spec(0, 1, 0);
    model.intercept = true;
    let fit = arima(&[1.0, 3.0, 4.0, 7.0, 9.0], &model).unwrap();
    close(&fit.coefficients, &[2.0], 1e-13);
    close(&fit.innovations, &[0.0, -1.0, 1.0, 0.0], 1e-13);
    close(&fit.forecasts, &[11.0, 13.0, 15.0], 1e-13);
    close(&fit.forecast_variance, &[0.5, 1.0, 1.5], 1e-13);
    model.d = 2;
    let fit = arima(&[3.0, 5.0, 8.0, 13.0, 19.0, 27.0], &model).unwrap();
    close(&fit.forecasts, &[36.5, 47.5, 60.0], 1e-13);
    close(&fit.forecast_variance, &[0.25, 1.25, 3.5], 1e-13);
}

#[test]
fn ma_sign_and_invertibility_follow_a_single_known_impulse() {
    // The first innovation is fixed at one. All later residuals can vanish
    // simultaneously only with these positive-convention MA coefficients.
    let fit = arima(&[1.0, 0.4, -0.35, 0.0, 0.0, 0.0], &spec(0, 0, 2)).unwrap();
    close(&fit.coefficients, &[0.4, -0.35], 1e-7);
    close(&[fit.ma_radius], &[0.8244997998398398], 1e-7);
    close(&fit.innovations, &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0], 1e-7);
    close(
        &fit.forecast_variance,
        &[0.16666666666666666, 0.19333333333333333, 0.21375],
        1e-7,
    );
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
    // Moving-average rows of golden/arima.json converted offline to each reporting unit.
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
fn unstable_order_stays_in_the_score_table_but_cannot_win() {
    let mut model = spec(1, 0, 0);
    model.select_p = true;
    let fit = arima(&[1.0, 2.0, 4.0, 8.0, 16.5], &model).unwrap();
    assert!(fit.bic_by_order[1] < fit.bic_by_order[0]);
    assert_eq!(fit.p, 0);
    assert_eq!(fit.n_obs, 4);
    assert_eq!(fit.innovations, [2.0, 4.0, 8.0, 16.5]);
}

#[test]
fn bic_compares_same_rows_against_independent_r_lm_fits() {
    let mut model = spec(3, 0, 0);
    model.select_p = true;
    model.intercept = true;
    compare(&reference(&model));
}

#[test]
fn drift_free_white_noise_and_strict_wire_format() {
    let model = spec(0, 0, 0);
    let fit = arima(&[-2.0, 2.0], &model).unwrap();
    assert!(fit.coefficients.is_empty());
    assert_eq!(fit.forecasts, [0.0; 3]);
    assert_eq!(fit.forecast_variance, [4.0; 3]);
    let restored: ArimaFit = serde_json::from_value(serde_json::to_value(&fit).unwrap()).unwrap();
    assert_eq!(restored, fit);
    let mut value = serde_json::to_value(model).unwrap();
    value["seasonal"] = true.into();
    assert!(serde_json::from_value::<ArimaSpec>(value).is_err());
}

#[test]
fn rejects_bad_orders_shapes_unstable_roots_and_degenerate_variance() {
    let series = [1.0; 32];
    assert!(arima(&series, &spec(1, 3, 0)).is_err());
    assert!(arima(&series, &spec(usize::MAX, 0, 1)).is_err());
    assert!(arima(&series, &spec(1, 0, usize::MAX)).is_err());
    assert!(arima(&[f64::NAN, 1.0], &spec(0, 0, 0)).is_err());
    assert!(arima(&[1.0, 2.0, 4.0, 8.0, 16.5], &spec(1, 0, 0)).is_err());
    assert!(arima(&[0.0; 8], &spec(0, 0, 0)).is_err());
    assert!(arima(&[1.0; 8], &spec(1, 0, 0)).is_err());
    assert!(arima(&[1.0; 3], &spec(1, 0, 1)).is_err());
    let mut model = spec(1, 0, 1);
    model.select_p = true;
    assert!(arima(&series, &model).is_err());
    model.select_p = false;
    model.horizon = usize::MAX;
    assert!(arima(&series, &model).is_err());
}
