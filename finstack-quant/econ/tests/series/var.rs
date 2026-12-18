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
    // Independent NumPy least squares with constant, covariance divisor
    // eight, lower triangular Cholesky innovations and companion matrix powers.
    near(
        &fit.coefficients,
        &[
            16.666666666666675,
            -0.3333333333333333,
            -0.16666666666666682,
            21.666666666666654,
            0.5,
            -0.3333333333333324,
        ],
    );
    near(
        &fit.covariance,
        &[
            0.645833333333334,
            0.083333333333333,
            0.083333333333333,
            0.4791666666666667,
        ],
    );
    assert!(fit.stable);
    close(fit.spectral_radius, 0.44095855184409843);
    near(
        &fit.forecasts,
        &[
            10.166666666666666,
            20.333333333333332,
            9.88888888888889,
            19.97222222222222,
        ],
    );
    near(
        &fit.fitted,
        &[
            10.166666666666671,
            20.33333333333334,
            9.666666666666673,
            20.500000000000004,
            9.833333333333337,
            19.66666666666667,
            9.83333333333334,
            20.83333333333334,
            10.33333333333334,
            19.500000000000004,
            10.500000000000005,
            19.83333333333334,
            9.500000000000005,
            20.16666666666667,
            10.166666666666671,
            19.16666666666667,
        ],
    );
    near(
        &fit.innovations,
        &[
            0.8333333333333286,
            -0.33333333333333925,
            0.3333333333333268,
            0.49999999999999645,
            1.1666666666666625,
            -0.6666666666666714,
            -0.8333333333333393,
            -0.8333333333333393,
            -1.3333333333333393,
            -0.5000000000000036,
            0.49999999999999467,
            1.1666666666666607,
            -0.5000000000000053,
            0.8333333333333286,
            -0.1666666666666714,
            -0.1666666666666714,
        ],
    );
    near(
        &fit.irf,
        &[
            0.8036375634160801,
            0.0,
            0.10369516947304205,
            0.6844077574769473,
            -0.28516171605086704,
            -0.11406795957949131,
            0.3672537252170261,
            -0.2281359191589818,
            0.03384495114745127,
            0.07604530638632744,
            -0.26499876643110853,
            0.0190113265965814,
        ],
    );
    near(
        &fit.fevd,
        &[
            1.0,
            0.0,
            0.02244039270687216,
            0.9775596072931279,
            0.9824207420111478,
            0.017579257988852195,
            0.2186317648047984,
            0.7813682351952016,
        ],
    );
    near(
        &fit.forecast_covariance,
        &[
            0.6458333333333341,
            0.083333333333333,
            0.083333333333333,
            0.47916666666666674,
            0.740162037037038,
            0.004629629629629081,
            0.004629629629629081,
            0.6660879629629631,
        ],
    );
    // Dropping a lag adds six times its squared slope to residual SS.
    let g = &fit.granger;
    assert_eq!(g.len(), 2);
    assert_eq!(
        (g[0].cause, g[0].response, g[0].df_num, g[0].df_den),
        (0, 1, 1, 5)
    );
    assert_eq!((g[1].cause, g[1].response), (1, 0));
    close(g[0].statistic, 1.9565217391304348);
    close(g[1].statistic, 0.16129032258064516);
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
    // Dated contributions from a separate NumPy companion expansion.
    assert_eq!(fit.n_obs, 8);
    near(
        &fit.shocks,
        &[
            1.0369516947304187,
            -0.6441484776253688,
            0.4147806778921618,
            0.6677148853433592,
            1.4517323726225895,
            -1.1940313243787244,
            -1.036951694730432,
            -1.0604883473100553,
            -1.6591227115686868,
            -0.47918362359935995,
            0.6221710168382482,
            1.6103711940633973,
            -0.6221710168382615,
            1.3118633629687184,
            -0.20739033894609082,
            -0.21209766946201555,
        ],
    );
    near(
        &fit.initial,
        &[
            -6.500000000000003,
            -1.3333333333333162,
            2.388888888888887,
            -2.805555555555564,
            -0.3287037037037013,
            2.129629629629629,
            -0.24537037037037143,
            -0.874228395061725,
            0.22749485596707814,
            0.1687242798353885,
            -0.10395233196159082,
            0.057506001371743026,
            0.02506644375857309,
            -0.0711448331047097,
            0.0035019909312606,
            0.03624816624752305,
        ],
    );
    near(
        &fit.deterministic,
        &[
            16.666666666666675,
            21.666666666666654,
            7.5000000000000036,
            22.777777777777793,
            10.37037037037037,
            17.82407407407408,
            10.239197530864201,
            20.910493827160497,
            9.76851851851852,
            19.816100823045275,
            10.107810356652951,
            19.94555898491084,
            9.97313671696388,
            20.0720521833562,
            9.996945730452678,
            19.962550964029877,
        ],
    );
    near(
        &fit.history,
        &[
            0.8333333333333286,
            0.0,
            0.10752688172042893,
            -0.44086021505376816,
            0.037634408602145786,
            0.07347670250896143,
            0.4238351254480257,
            0.6039426523297478,
            1.0834826762246095,
            -0.12514934289127852,
            0.02807646356033222,
            -0.9817801672640402,
            -1.199173636001598,
            0.20534647550776633,
            0.4248556352050971,
            -0.46112106730386904,
            -1.0044180605336563,
            0.008404686048056127,
            -0.9132483738218522,
            -0.07157672905880977,
            0.9870140824815223,
            0.009127892827116266,
            -0.13327677662728787,
            1.1302117903447013,
            -0.8067918980559647,
            -0.1914112626664892,
            0.4734165044175984,
            0.5256761453309123,
            0.02336121528238372,
            -0.023808936666322424,
            -0.5827068268446013,
            -0.41609230343279974,
        ],
    );
    let short = var(&DATA, &spec()).expect("short forecast horizon");
    near(
        &short.history,
        &[
            0.8333333333333286,
            0.0,
            0.10752688172042893,
            -0.44086021505376816,
            0.037634408602145786,
            0.07347670250896143,
            0.4238351254480257,
            0.6039426523297478,
            1.0834826762246095,
            -0.12514934289127852,
            0.02807646356033222,
            -0.9817801672640402,
            -1.199173636001598,
            0.20534647550776633,
            0.4248556352050971,
            -0.46112106730386904,
            -1.0044180605336563,
            0.008404686048056127,
            -0.9132483738218522,
            -0.07157672905880977,
            0.9870140824815223,
            0.009127892827116266,
            -0.13327677662728787,
            1.1302117903447013,
            -0.8067918980559647,
            -0.1914112626664892,
            0.4734165044175984,
            0.5256761453309123,
            0.02336121528238372,
            -0.023808936666322424,
            -0.5827068268446013,
            -0.41609230343279974,
        ],
    );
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
        &[
            0.,
            -0.3333333333333333,
            0.,
            0.,
            0.,
            0.3333333333333333,
            0.3333333333333333,
            -0.5,
        ],
    );
    near(
        &fit.forecasts[..4],
        &[
            0.3333333333333333,
            0.16666666666666666,
            -0.05555555555555555,
            0.8888888888888888,
        ],
    );
    // At step three the response is (A1^3 + A1 A2 + A2 A1) L.
    near(
        &fit.irf[12..16],
        &[
            -0.09117888220691316,
            0.05996896323535584,
            0.12537096303450562,
            -0.18847388445397564,
        ],
    );
    // Joint exclusion of both lags. The F(2,4) tail is (1 + F/2)^(-2).
    let g = &fit.granger;
    assert_eq!((g[0].df_num, g[0].df_den), (2, 4));
    close(g[0].statistic, 0.36363636363636365);
    close(g[1].statistic, 0.18181818181818182);
    close(g[0].p_value, 0.7159763313609467);
    close(g[1].p_value, 0.8402777777777778);
    assert!(fit.deterministic.iter().all(|v| *v == 0.0));
    near(
        &fit.history,
        &[
            -1.3333333333333335,
            0.0,
            0.2424242424242424,
            0.0909090909090911,
            -0.08080808080808097,
            -0.030303030303030377,
            0.08080808080808086,
            0.5303030303030305,
            -0.6936026936026936,
            -0.17676767676767688,
            -0.41750841750841755,
            0.010101010101010097,
            0.13916947250280604,
            -0.003367003367003454,
            -0.20650953984287337,
            0.22811447811447802,
            0.06883651328095787,
            -0.07603815937149269,
            -0.09128320239431359,
            0.3453984287317621,
            -0.969572265868562,
            -0.11513280957725408,
            0.30103504177578255,
            -0.1818649457538345,
            -0.10034501392526085,
            0.06062164858461144,
            0.16893211954940365,
            -1.2586669160743233,
            0.6103559601501989,
            0.41955563869144125,
            -0.5386096908730652,
            -0.579121981128154,
        ],
    );
    near(
        &fit.initial,
        &[
            0.33333333333333337,
            -0.3333333333333335,
            0.11111111111111134,
            0.3888888888888887,
            -0.12962962962962954,
            0.40740740740740744,
            -0.13580246913580257,
            -0.021604938271604632,
            0.007201646090534807,
            -0.2541152263374484,
            0.08470507544581615,
            -0.11917009602194806,
            0.0397233653406494,
            0.08973479652491975,
            -0.02991159884163989,
            0.11773167200121933,
        ],
    );
}

#[test]
fn stability_and_variance_shares_are_independent_of_measurement_units() {
    let units = [2.037035976334486e90, 4.909093465297727e-91];
    let mut scaled = DATA;
    for (i, value) in scaled.iter_mut().enumerate() {
        *value *= units[i % 2];
    }
    let fit = var(&scaled, &spec()).expect("different series units");
    close(fit.spectral_radius, 0.44095855184409843);
    near(
        &fit.fevd,
        &[
            1.0,
            0.0,
            0.02244039270687216,
            0.9775596072931279,
            0.9824207420111478,
            0.017579257988852195,
            0.2186317648047984,
            0.7813682351952016,
        ],
    );
    near(
        &fit.shocks,
        &[
            1.0369516947304187,
            -0.6441484776253688,
            0.4147806778921618,
            0.6677148853433592,
            1.4517323726225895,
            -1.1940313243787244,
            -1.036951694730432,
            -1.0604883473100553,
            -1.6591227115686868,
            -0.47918362359935995,
            0.6221710168382482,
            1.6103711940633973,
            -0.6221710168382615,
            1.3118633629687184,
            -0.20739033894609082,
            -0.21209766946201555,
        ],
    );
    assert_eq!(fit.granger.len(), 2);
    close(fit.granger[0].statistic, 1.9565217391304348);
    close(fit.granger[1].statistic, 0.16129032258064516);
    // Scale the 2e-12 response tolerance into each coordinate offline.
    let responses = [
        (1.6370386286123421e+90, 4.074071952668972e+78),
        (0.0, 4.074071952668972e+78),
        (5.0904927884305104e-92, 9.818186930595453e-103),
        (3.359821649829153e-91, 9.818186930595453e-103),
        (-5.808846746688954e+89, 4.074071952668972e+78),
        (-2.3236053741049178e+89, 4.074071952668972e+78),
        (1.8028828625691497e-91, 9.818186930595453e-103),
        (-1.119940549943048e-91, 9.818186930595453e-103),
        (6.894338310464139e+88, 4.074071952668972e+78),
        (1.5490702494032764e+89, 4.074071952668972e+78),
        (-1.3009037125989134e-91, 9.818186930595453e-103),
        (9.332837916191862e-93, 9.818186930595453e-103),
    ];
    assert_eq!(fit.irf.len(), responses.len());
    for (&actual, (target, tol)) in fit.irf.iter().zip(responses) {
        assert!((actual - target).abs() < tol);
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
    // Four innovations 0.4, -0.2, 1.2, -0.6. The ML variance is 0.5.
    close(fit.covariance[0], 0.5);
    close(fit.forecast_covariance[1], 1.78);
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
    for (score, (lag, aic, hq, bic)) in selection.scores.iter().zip([
        (
            1,
            0.0997184821518281,
            -0.039215490920618795,
            0.0650117270231706,
        ),
        (
            2,
            -0.20880207068723322,
            -0.486670016832127,
            -0.27821558094454824,
        ),
    ]) {
        assert_eq!(score.lags, lag);
        close(score.aic, aic);
        close(score.hq, hq);
        close(score.bic, bic);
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
    close(selected.scores[0].aic, 0.30438338894474204);
    close(selected.scores[0].bic, 0.36396454520461874);
    close(selected.scores[0].hq, -0.09746755892559);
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
