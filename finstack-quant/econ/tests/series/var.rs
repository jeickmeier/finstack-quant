//! Closed-form and independent R checks for VAR estimation and shock accounting.

use finstack_quant_core::Error;
use finstack_quant_econ::{LagSelection, VarFit, VarSpec, select_lags, var};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

// Both centred lag columns have squared length six and are orthogonal.
// The first observation is repeated at the end, so both samples have
// mean (10, 20) and the same covariance.
const DATA: [f64; 18] = [
    10., 19., 11., 20., 10., 21., 11., 19., 9., 20., 9., 19., 11., 21., 9., 21., 10., 19.,
];

fn spec() -> VarSpec {
    VarSpec {
        names: vec!["growth".into(), "rate".into()],
        lags: 1,
        intercept: true,
        horizon: 2,
    }
}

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
    // two-series VAR(3) without them. Regenerate with golden/var.R.
    let suite = load_suite_from_str::<Reference>(include_str!("../golden/var.json"))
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

#[test]
fn system_fit_preserves_order_divisor_shocks_and_horizons() {
    let fit = var(&DATA, &spec()).expect("full-rank bivariate system");
    assert_eq!(fit.n_obs, 8);
    assert_eq!(fit.spec, spec());
    near(
        &fit.coefficients,
        &[100. / 6., -2. / 6., -1. / 6., 130. / 6., 3. / 6., -2. / 6.],
    );
    near(&fit.covariance, &[31. / 48., 4. / 48., 4. / 48., 23. / 48.]);
    assert!(fit.stable);
    close(fit.spectral_radius, 7_f64.sqrt() / 6.);
    near(
        &fit.forecasts,
        &[10. + 1. / 6., 20. + 1. / 3., 10. - 1. / 9., 20. - 1. / 36.],
    );
    assert_eq!((fit.fitted.len(), fit.innovations.len()), (16, 16));
    for (i, &y) in DATA[2..].iter().enumerate() {
        close(fit.fitted[i] + fit.innovations[i], y);
    }
    near(&fit.fitted[..2], &fit.forecasts[..2]);

    let scale = (31_f64 * 48.).sqrt();
    let l22 = 697_f64.sqrt() / scale;
    assert_eq!(fit.irf.len(), 12);
    near(&fit.irf[..4], &[31. / scale, 0., 4. / scale, l22]);
    near(
        &fit.irf[4..8],
        &[-11. / scale, -l22 / 6., 85. / (6. * scale), -l22 / 3.],
    );
    near(&fit.fevd[..4], &[1., 0., 16. / 713., 697. / 713.]);
    assert_eq!(fit.fevd.len(), 8);
    close(fit.fevd[5], 697. / 39649.);
    for row in fit.fevd.chunks_exact(2) {
        close(row[0] + row[1], 1.);
    }
    // The two-step error is u(t+2) + A u(t+1), with independent terms.
    near(&fit.forecast_covariance[..4], &fit.covariance);
    near(
        &fit.forecast_covariance[4..],
        &[1279. / 1728., 8. / 1728., 8. / 1728., 1151. / 1728.],
    );
    // Dropping a lag adds six times its squared slope to residual SS.
    let g = &fit.granger;
    assert_eq!(g.len(), 2);
    assert_eq!(
        (g[0].cause, g[0].response, g[0].df_num, g[0].df_den),
        (0, 1, 1, 5)
    );
    assert_eq!((g[1].cause, g[1].response), (1, 0));
    close(g[0].statistic, 45. / 23.);
    close(g[1].statistic, 5. / 31.);
}

#[test]
fn standardized_shocks_recompose_innovations_and_history_at_every_date() {
    let fit = var(
        &DATA,
        &VarSpec {
            horizon: 8,
            ..spec()
        },
    )
    .expect("orthogonal shocks");
    let n = fit.n_obs;
    assert_eq!(fit.shocks.len(), 2 * n);
    assert_eq!(fit.history.len(), 4 * n);
    for i in 0..2 {
        for j in 0..2 {
            let dot: f64 = fit.shocks.chunks_exact(2).map(|r| r[i] * r[j]).sum();
            close(dot, if i == j { 8. } else { 0. });
        }
    }
    near(&fit.initial[..2], &[-39. / 6., -8. / 6.]);
    near(&fit.deterministic[..2], &[100. / 6., 130. / 6.]);
    for t in 0..n {
        for i in 0..2 {
            let row = t * 2 + i;
            let shock = &fit.shocks[t * 2..t * 2 + 2];
            close(
                fit.irf[i * 2] * shock[0] + fit.irf[i * 2 + 1] * shock[1],
                fit.innovations[row],
            );
            let mut total = fit.initial[row] + fit.deterministic[row];
            for j in 0..2 {
                // Independent convolution over the entire dated response.
                let contribution: f64 = (0..=t)
                    .map(|h| fit.irf[4 * h + 2 * i + j] * fit.shocks[(t - h) * 2 + j])
                    .sum();
                close(fit.history[row * 2 + j], contribution);
                total += fit.history[row * 2 + j];
            }
            close(total, DATA[row + 2]);
        }
    }
    let short = var(&DATA, &spec()).expect("short forecast horizon");
    near(&short.history, &fit.history);
}

#[test]
fn noncommuting_lag_blocks_use_the_correct_history_and_matrix_orientation() {
    // The four columns of the lagged design have Gram matrix diag(3,3,3,2).
    let x = [
        0., 0., 0., -1., -1., 0., 0., 1., -1., 0., 0., 0., 0., 0., -1., 0., 0., -1., 1., -1.,
    ];
    let fit = var(
        &x,
        &VarSpec {
            lags: 2,
            intercept: false,
            horizon: 3,
            ..spec()
        },
    )
    .expect("VAR(2) without a constant");
    near(
        &fit.coefficients,
        &[0., -1. / 3., 0., 0., 0., 1. / 3., 1. / 3., -0.5],
    );
    near(&fit.forecasts[..4], &[1. / 3., 1. / 6., -1. / 18., 8. / 9.]);
    // At step three the response is (A1^3 + A1 A2 + A2 A1) L.
    for shock in 0..2 {
        let a = fit.irf[shock];
        let b = fit.irf[shock + 2];
        close(fit.irf[12 + shock], -a / 9. + 7. * b / 54.);
        close(fit.irf[14 + shock], a / 9. - 11. * b / 27.);
    }
    // Joint exclusion of both lags. The F(2,4) tail is (1 + F/2)^(-2).
    let g = &fit.granger;
    assert_eq!((g[0].df_num, g[0].df_den), (2, 4));
    close(g[0].statistic, 4. / 11.);
    close(g[1].statistic, 2. / 11.);
    close(g[0].p_value, 121. / 169.);
    close(g[1].p_value, 121. / 144.);
    assert!(fit.deterministic.iter().all(|v| *v == 0.0));
    for (i, &observed) in x[4..].iter().enumerate() {
        close(
            fit.initial[i] + fit.history[2 * i] + fit.history[2 * i + 1],
            observed,
        );
    }
}

#[test]
fn stability_and_variance_shares_are_independent_of_measurement_units() {
    let baseline = var(&DATA, &spec()).expect("baseline");
    let units = [2_f64.powi(300), 2_f64.powi(-300)];
    let mut scaled = DATA;
    for (i, value) in scaled.iter_mut().enumerate() {
        *value *= units[i % 2];
    }
    let fit = var(&scaled, &spec()).expect("different series units");
    close(fit.spectral_radius, baseline.spectral_radius);
    near(&fit.fevd, &baseline.fevd);
    near(&fit.shocks, &baseline.shocks);
    for (scaled, base) in fit.granger.iter().zip(&baseline.granger) {
        close(scaled.statistic, base.statistic);
    }
    for (i, &value) in fit.irf.iter().enumerate() {
        close(value / units[(i / 2) % 2], baseline.irf[i]);
    }
}

#[test]
fn var_stationarity_decision_has_a_margin_at_unit_roots() {
    // x(t) = 1 + x(t−1) + u(t). The only nonzero innovations (-1, 1)
    // follow the same predictor row, hence the exact first slope is one.
    let rows = [1., 6., 2., 0., 3., 17., 3., 17., 5., 5., 6., 22., 7., 16.];
    let fit = var(&rows, &spec()).unwrap();
    close(fit.spectral_radius, 1.);
    assert!(!fit.stable);

    let model = VarSpec {
        names: vec!["x".into()],
        ..spec()
    };
    for unit in [1., 100.] {
        let fit = var(&[1., 2., 3., 3., 5.].map(|x| x * unit), &model).unwrap();
        close(fit.spectral_radius, 1.);
        assert!(!fit.stable);
    }
    // The centred lag/response cross product changes by 3/4 times
    // the final observation's perturbation. The centred lag SS is 11/4.
    for (eps, stable) in [(-512., true), (-16., false), (16., false)] {
        let last = 5. + eps * f64::EPSILON;
        let fit = var(&[1., 2., 3., 3., last], &model).unwrap();
        assert_eq!(fit.stable, stable, "radius {}", fit.spectral_radius);
    }
}

#[test]
fn unstable_scalar_fit_keeps_finite_forecasts_and_rejects_overflow() {
    let mut scalar = VarSpec {
        names: vec!["level".into()],
        lags: 1,
        intercept: false,
        horizon: 2,
    };
    let x = [1., 2., 3., 6., 9.];
    let fit = var(&x, &scalar).expect("explosive AR(1)");
    assert!(!fit.stable);
    close(fit.spectral_radius, 1.6);
    near(&fit.forecasts, &[14.4, 23.04]);
    near(&fit.fevd, &[1., 1.]);
    assert!(fit.granger.is_empty());
    close(
        fit.forecast_covariance[1],
        fit.covariance[0] * (1. + 1.6 * 1.6),
    );
    scalar.horizon = 2000;
    assert!(matches!(var(&x, &scalar), Err(Error::Internal(_))));
    scalar.horizon = 1;
    assert!(var(&[1., 2., 4., 8., 16.], &scalar).is_err());
    assert!(var(&[1e-200, 2e-200, 3e-200, 6e-200, 9e-200], &scalar).is_err());
}

#[test]
fn lag_selection_holds_the_estimation_period_fixed_for_every_candidate() {
    let mut x = [1., 0., -1., 1., 1., 0., -1., 1.];
    let settings = VarSpec {
        names: vec!["x".into()],
        lags: 2,
        intercept: false,
        horizon: 2,
    };
    let selection = select_lags(&x, &settings).expect("compare orders");
    assert_eq!((selection.aic, selection.hq, selection.bic), (2, 2, 2));
    assert_eq!(selection.n_obs, 6);
    assert_eq!(selection.scores.len(), 2);
    // The lag columns are orthogonal, have squared length four, and their
    // inner products with y are -1 and -3. The outcome sum of squares is 5.
    for (score, variance) in selection.scores.iter().zip([19_f64 / 24., 5. / 12.]) {
        let factor = score.lags as f64 / 6.;
        close(score.aic, variance.ln() + 2. * factor);
        close(score.hq, variance.ln() + 2. * 6_f64.ln().ln() * factor);
        close(score.bic, variance.ln() + 6_f64.ln() * factor);
    }
    x[0] = 4.;
    let changed = select_lags(&x, &settings).expect("changed pre-sample row");
    assert_eq!(changed.scores[0], selection.scores[0]);
    assert!((changed.scores[1].aic - selection.scores[1].aic).abs() > 1e-4);
    // The common-window log-likelihood gain per extra slope, 2.3015
    // on the deviance scale, is smaller than ln(12) but larger than 2.
    let mixed = [
        5., 3., -3., 4., -3., 4., -2., -4., 4., -5., -3., 5., 3., -3.,
    ];
    let split = select_lags(&mixed, &settings).expect("criteria disagree");
    assert_eq!((split.aic, split.hq, split.bic), (2, 2, 1));
    assert!(select_lags(&x[..4], &settings).is_err());
    assert!(select_lags(&[1., 2., 4., 8., 16., 32.], &settings).is_err());
}

#[test]
fn system_lag_scores_use_log_determinant_and_count_all_equations() {
    let selected = select_lags(&DATA, &spec()).expect("system fit");
    assert_eq!(selected.n_obs, 8);
    let log_det = (697_f64 / (48. * 48.)).ln();
    close(selected.scores[0].aic, log_det + 2. * 6. / 8.);
    close(selected.scores[0].bic, log_det + 8_f64.ln() * 6. / 8.);
    close(
        selected.scores[0].hq,
        log_det + 2. * 8_f64.ln().ln() * 6. / 8.,
    );
}

#[test]
fn invalid_samples_dimensions_and_unidentified_shocks_fail_before_publication() {
    assert!(var(&DATA[..17], &spec()).is_err());
    assert!(var(&DATA[..10], &spec()).is_err());
    assert!(var(&[0.0; 18], &spec()).is_err());
    // The first variable is exactly predicted by the second at lag one.
    let shift = [1., 2., 2., 4., 4., 1., 1., 3., 3., 4., 4., -1., -1., 1.];
    assert!(var(&shift, &spec()).is_err());
    let mut dirty = DATA;
    dirty[4] = f64::NAN;
    assert!(var(&dirty, &spec()).is_err());
    for size in [0, usize::MAX] {
        assert!(
            var(
                &DATA,
                &VarSpec {
                    lags: size,
                    ..spec()
                }
            )
            .is_err()
        );
        assert!(
            var(
                &DATA,
                &VarSpec {
                    horizon: size,
                    ..spec()
                }
            )
            .is_err()
        );
    }
    for names in [
        vec![],
        vec!["a".into(), "a".into()],
        vec!["a".into(), " ".into()],
    ] {
        assert!(var(&DATA, &VarSpec { names, ..spec() }).is_err());
    }
}

#[test]
fn strict_wire_contract_round_trips_observation_and_shock_axes() {
    let fit = var(&DATA, &spec()).expect("fit");
    let mut value = serde_json::to_value(&fit).expect("outgoing result");
    assert_eq!(
        serde_json::from_value::<VarFit>(value.clone()).expect("result"),
        fit
    );
    value["spec"]["extra"] = true.into();
    assert!(serde_json::from_value::<VarFit>(value).is_err());
}

#[test]
fn var_reused_design_is_equivariant_under_target_permutation_and_extreme_scales() {
    let base = var(&DATA, &spec()).expect("baseline VAR fit");
    let mut swapped_data = Vec::with_capacity(DATA.len());
    for chunk in DATA.chunks_exact(2) {
        swapped_data.push(chunk[1]);
        swapped_data.push(chunk[0]);
    }
    let swapped = var(
        &swapped_data,
        &VarSpec {
            names: vec!["y".into(), "x".into()],
            ..spec()
        },
    )
    .expect("permuted VAR fit");
    close(swapped.covariance[0], base.covariance[3]);
    close(swapped.covariance[3], base.covariance[0]);
    close(swapped.covariance[1], base.covariance[1]);
    close(swapped.spectral_radius, base.spectral_radius);

    // Rescale series 1 by 1e100 relative to series 0; shared design retains both scales.
    let mut scaled_data = Vec::with_capacity(DATA.len());
    for chunk in DATA.chunks_exact(2) {
        scaled_data.push(chunk[0] * 1.0e-50);
        scaled_data.push(chunk[1] * 1.0e50);
    }
    let scaled = var(&scaled_data, &spec()).expect("mixed-scale VAR fit");
    close(scaled.covariance[0] / 1.0e-100, base.covariance[0]);
    close(scaled.covariance[3] / 1.0e100, base.covariance[3]);
    close(scaled.covariance[1], base.covariance[1]);
}
