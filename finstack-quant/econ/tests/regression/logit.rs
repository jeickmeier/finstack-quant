//! Independent logistic regression references and held-out event scoring.
use finstack_quant_core::{Error, dates::Date};
use finstack_quant_econ::{
    EventEvaluationSpec, EventObservation, LogitFit, LogitSpec, evaluate_events, logit,
    predict_logit,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    spec: LogitSpec,
    x: Vec<f64>,
    y: Vec<f64>,
    holdout: Vec<f64>,
    coefficients: Vec<f64>,
    std_errors: Option<Vec<f64>>,
    probabilities: Vec<f64>,
    prediction: Vec<f64>,
    log_likelihood: f64,
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-10 + 1e-8 * expected.abs(),
        "{actual} vs {expected}"
    );
}

fn compare(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        close(a, b);
    }
}

#[test]
fn likelihood_inference_and_reloaded_predictions_match_r_glm_and_nlm() {
    let suite = load_suite_from_str::<Case>(include_str!("../golden/logit.json")).unwrap();
    assert_eq!(suite.cases.len(), 4);
    for case in suite.cases {
        let fit = logit(&case.x, &case.y, &case.spec).unwrap();
        assert_eq!(fit.n_obs, case.y.len());
        assert_eq!(fit.intercept, case.spec.intercept);
        assert_eq!(fit.ridge, case.spec.ridge);
        if fit.intercept {
            assert_eq!(fit.names, ["intercept", "x", "z"]);
        } else {
            assert_eq!(fit.names, ["x", "z"]);
        }
        compare(&fit.coefficients, &case.coefficients);
        compare(&fit.probabilities, &case.probabilities);
        close(fit.log_likelihood, case.log_likelihood);
        if let Some(expected) = case.std_errors {
            compare(fit.std_errors.as_ref().unwrap(), &expected);
        } else {
            assert!(fit.std_errors.is_none());
        }

        let encoded = serde_json::to_vec(&fit).unwrap();
        let saved: LogitFit = serde_json::from_slice(&encoded).unwrap();
        let forecast = predict_logit(&saved, &case.holdout, &case.spec.names).unwrap();
        compare(&forecast, &case.prediction);
        assert!(predict_logit(&saved, &case.holdout, &["z".into(), "x".into()]).is_err());
    }
}

#[test]
fn three_events_in_four_identify_log_odds_and_information() {
    let spec = LogitSpec {
        names: vec![],
        intercept: true,
        ridge: 0.0,
    };
    let fit = logit(&[], &[1., 0., 1., 1.], &spec).unwrap();
    compare(&fit.coefficients, &[1.0986122886681098]);
    compare(fit.std_errors.as_ref().unwrap(), &[1.1547005383792517]);
    compare(&predict_logit(&fit, &[], &[]).unwrap(), &[0.75]);
}

#[test]
fn separated_data_require_explicit_regularization() {
    let mut spec = LogitSpec {
        names: vec!["group".into()],
        intercept: true,
        ridge: 0.0,
    };
    let x = [0., 0., 0., 0., 1., 1., 1., 1.];
    let complete = [0., 0., 0., 0., 1., 1., 1., 1.];
    let quasi = [0., 0., 0., 0., 1., 1., 1., 0.];
    for y in [complete, quasi] {
        assert!(matches!(logit(&x, &y, &spec), Err(Error::Validation(_))));
    }

    // At p(0) = 1/4 and p(1) = 1/2, the intercept score vanishes and the
    // slope score is 3 - 4/2 = 1. A penalty of 1/ln(3) balances it exactly.
    let b = 1.0986122886681098;
    spec.ridge = 0.9102392266268373;
    let fit = logit(&x, &quasi, &spec).unwrap();
    compare(&fit.coefficients, &[-b, b]);
    close(fit.log_likelihood, -3.9233170120469048);
    assert!(fit.std_errors.is_none());

    // Duplicating the column splits its slope and halves its squared norm.
    let duplicated = x.map(|v| [v, v]);
    spec.names.push("copy".into());
    spec.ridge = 1.8204784532536746;
    let split = logit(duplicated.as_flattened(), &quasi, &spec).unwrap();
    compare(
        &split.coefficients,
        &[-1.0986122886681098, 0.5493061443340549, 0.5493061443340549],
    );
    compare(
        &split.probabilities,
        &[0.25, 0.25, 0.25, 0.25, 0.5, 0.5, 0.5, 0.5],
    );
}

#[test]
fn rejects_separation_along_a_linear_combination_after_other_slopes_converge() {
    let spec = LogitSpec {
        names: vec!["x".into(), "z".into()],
        intercept: true,
        ridge: 0.0,
    };
    // z - a*x = (1 + a²) * side. The two outcomes coexist on the line
    // side = 0. Off that line the sign of side predicts the event perfectly.
    for a in [0., 1., 2., 4.] {
        let mut x = Vec::new();
        let mut y = Vec::new();
        for i in -5..=5 {
            let mut push = |side: f64, event: f64| {
                x.extend([f64::from(i) - a * side, a * f64::from(i) + side]);
                y.push(event);
            };
            push(0., 0.);
            if i <= 0 || a != 0. {
                push(0., 0.);
            }
            push(0., 1.);
            push(-1., 0.);
            push(1., 1.);
        }
        assert!(logit(&x, &y, &spec).is_err(), "separating slope {a}");
        // Adding one counterexample restores overlap.
        x.extend([-a, 1.]);
        y.push(0.);
        let fit = logit(&x, &y, &spec).unwrap();
        assert!(fit.std_errors.is_some());
    }
}

#[test]
fn held_out_predictions_feed_dated_event_evaluation() {
    let spec = LogitSpec {
        names: vec!["group".into()],
        intercept: true,
        ridge: 0.0,
    };
    let train = [0., 0., 0., 0., 1., 1., 1., 1.];
    let outcomes = [0., 0., 0., 1., 1., 0., 1., 1.];
    let fit = logit(&train, &outcomes, &spec).unwrap();
    let forecasts = predict_logit(&fit, &[0., 1.], &spec.names).unwrap();
    compare(&forecasts, &[0.25, 0.75]);

    let day = |ordinal| Date::from_ordinal_date(2025, ordinal).unwrap();
    let rows = forecasts
        .into_iter()
        .enumerate()
        .map(|(i, probability)| EventObservation {
            entity: format!("holdout-{i}"),
            decision: day(10),
            trained_through: Some(day(9)),
            maturity: day(20),
            segment: "all".into(),
            vintage: "2025Q1".into(),
            grade: None,
            probability,
            policy_flag: i == 0,
            override_flag: None,
            override_reason: None,
            event_date: (i == 1).then(|| day(15)),
            outcome_available: Some(day(21)),
            censored: false,
        })
        .collect();
    let mut events = EventEvaluationSpec {
        as_of: day(20),
        capacity: 1,
        outcome: "event".into(),
        rows,
    };
    let pending = evaluate_events(&events).unwrap();
    assert_eq!(pending.overall.count, 0);
    assert!(pending.decisions[1].model);
    events.as_of = day(21);
    let scored = evaluate_events(&events).unwrap().overall;
    assert_eq!(scored.count, 2);
    assert_eq!((scored.model.hits, scored.policy.missed), (1, 1));
    close(scored.brier.unwrap(), 0.0625);
    close(scored.log_loss.unwrap(), 0.2876820724517809);
    close(scored.auc.unwrap(), 1.0);
}

#[test]
fn convergence_respects_predictor_units_and_saturated_rows() {
    let spec = LogitSpec {
        names: vec!["x".into()],
        intercept: false,
        ridge: 0.0,
    };
    // For tiny logits the score equation reduces to b = 2(x1-x0)/(x0²+x1²)
    // up to terms smaller than rounding error in the score.
    let x = [1e-12, 1e-12 + 1e-23];
    let fit = logit(&x, &[0., 1.], &spec).unwrap();
    let expected = 10.00008046191192;
    assert!((fit.coefficients[0] - expected).abs() < 0.001);
    let saturated = logit(&[1e8, 1., 1., 1., 1.], &[1., 1., 1., 1., 0.], &spec).unwrap();
    compare(&saturated.coefficients, &[1.0986122886681098]);
    compare(&saturated.probabilities, &[1., 0.75, 0.75, 0.75, 0.75]);
    compare(
        &predict_logit(&saturated, &[-1000., 1000.], &spec.names).unwrap(),
        &[0., 1.],
    );
}

#[test]
fn rejects_malformed_designs_and_saved_fits() {
    let mut spec = LogitSpec {
        names: vec!["x".into()],
        intercept: true,
        ridge: 0.0,
    };
    let x = [0., 0., 1., 1.];
    let y = [0., 1., 1., 0.];
    assert!(logit(&x[..3], &y, &spec).is_err());
    assert!(logit(&[0., 0., 0., 0.], &y, &spec).is_err());
    assert!(logit(&x, &[0., 1., 0.2, 1.], &spec).is_err());
    assert!(logit(&x, &[0.; 4], &spec).is_err());
    assert!(logit(&[f64::INFINITY, 0., 1., 1.], &y, &spec).is_err());
    let mut fit = logit(&x, &y, &spec).unwrap();
    assert!(predict_logit(&fit, &[f64::NAN], &spec.names).is_err());
    assert!(predict_logit(&fit, &[], &spec.names).is_err());
    fit.std_errors = None;
    assert!(predict_logit(&fit, &x, &spec.names).is_err());
    spec.ridge = 1.0;
    let mut wide = logit(&x[..2], &y[..2], &spec).unwrap();
    compare(&wide.coefficients, &[0., 0.]);
    wide.names.clear();
    assert!(predict_logit(&wide, &x, &spec.names).is_err());
    spec.ridge = f64::NAN;
    assert!(logit(&x, &y, &spec).is_err());
}

#[test]
fn intercept_only_ridge_reports_std_errors_and_large_margins_stay_finite() {
    let intercept_only = LogitSpec {
        names: vec![],
        intercept: true,
        ridge: 2.5,
    };
    let fit = logit(&[], &[0., 0., 1., 1., 1., 0.], &intercept_only).unwrap();
    assert!(fit.std_errors.is_some());
    compare(&predict_logit(&fit, &[], &[]).unwrap(), &[0.5]);

    // First-step scale reaches large negative margins on an overlapping ridge problem without overflow.
    let ridge_spec = LogitSpec {
        names: vec!["x".into()],
        intercept: true,
        ridge: 0.01,
    };
    let extreme = logit(
        &[-1000., -10., 0., 10., 1000., 0.1],
        &[1., 0., 0., 1., 1., 0.],
        &ridge_spec,
    )
    .unwrap();
    // Independent 80-digit Python Decimal Newton-Raphson (unpenalized intercept,
    // ridge=0.01 on slope, |grad| < 1e-62); close() allows 1e-10 + 1e-8*|expected|.
    compare(
        &extreme.coefficients,
        &[-3.316_553_806_597_870_7e-7, 1.989_866_621_104_898_6e-5],
    );
    close(extreme.log_likelihood, -4.158_784_089_126_351);
}
