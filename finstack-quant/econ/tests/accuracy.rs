//! Forecast accuracy checks separate scale information available before cutoff from
//! realized losses and nested model comparisons.
//! Fixed R controls in reference/accuracy.R. All releases are explicit.
use finstack_quant_econ::{
    AccuracySpec, Combination, CombinationHistory, CombinationMethod, CombinationSpec,
    ForecastActual, ForecastEvaluationSpec, ForecastLoss, ForecastPoint, ForecastSchedule,
    ReleasePolicy, combine_forecasts, forecast_accuracy,
};

fn archive() -> AccuracySpec {
    let actuals = [5., 7., 8., 10., 12., 11., 14., 15., 13.]
        .into_iter()
        .enumerate()
        .map(|(i, value)| ForecastActual {
            id: format!("a{i}"),
            issuer: "A".into(),
            target: "flow".into(),
            period: i as i32,
            available: [2, 12, 22, 32, 42, 52, 62, 72, 82][i],
            value,
        })
        .collect();
    let mut evaluation = ForecastEvaluationSpec {
        as_of: 90,
        models: vec!["small".into(), "large".into()],
        loss: ForecastLoss::Squared,
        policy: ReleasePolicy::Latest,
        bootstrap: None,
        schedule: vec![],
        forecasts: vec![],
        actuals,
    };
    for (base, origin, period, cutoff, decision, end, x, y) in [
        (1, 2, 3, 19, 20, 30, 9., 10.),
        (2, 3, 4, 29, 30, 40, 14., 13.),
        (3, 4, 5, 39, 40, 50, 10., 12.),
        (4, 5, 6, 49, 50, 60, 12., 13.),
        (5, 6, 7, 59, 60, 70, 14., 16.),
        (6, 7, 8, 69, 70, 80, 14., 13.),
    ] {
        let id = format!("f{period}");
        evaluation.schedule.push(ForecastSchedule {
            id: id.clone(),
            issuer: "A".into(),
            target: "flow".into(),
            unit: "USD".into(),
            slot: "close".into(),
            scenario: "base".into(),
            cohort: "all".into(),
            origin,
            origin_end: decision,
            period,
            period_end: end,
            decision,
            cutoff,
        });
        for (model, value) in [("small", x), ("large", y)] {
            evaluation.forecasts.push(ForecastPoint {
                schedule_id: id.clone(),
                model: model.into(),
                issued: cutoff,
                value: Some(value),
                steps: Some(2),
                base_period: Some(base),
                base_id: Some(format!("a{base}")),
                ..Default::default()
            });
        }
    }
    AccuracySpec {
        evaluation,
        season: 1,
        nested: vec![["small".into(), "large".into()]],
    }
}

#[test]
fn frozen_scale_decomposition_and_nested_comparison() {
    let fit = forecast_accuracy(&archive()).unwrap();
    assert_eq!(fit.evaluation.matched, 6);
    let g = &fit.groups[0];
    assert_eq!(g.training_pairs, [["a0", "a1"]]);
    assert_eq!(g.scale, Some(2.));
    let m = &g.metrics[0];
    for (actual, expected) in [
        (m.mape.unwrap(), 10.733710733710733),
        (m.smape, 10.853885869009886),
        (m.mase.unwrap(), 0.6666666666666666),
        (m.theil_u1.unwrap(), 0.05667801579868782),
        (m.theil_u2.unwrap(), 0.5052911526399113),
        (g.nested[0].statistic.unwrap(), 9.04534033733291),
    ] {
        assert!((actual - expected).abs() < 2e-12);
    }
    for (actual, expected) in m.proportions.unwrap().into_iter().zip([
        0.055555555555555566,
        0.053334043989697155,
        0.8911104004547474,
    ]) {
        assert!((actual - expected).abs() < 2e-12);
    }
    assert!((g.nested[0].p_value.unwrap() - 7.459983198493408e-20).abs() < 1e-30);
}

#[test]
fn zero_denominators_and_pre_cutoff_scale() {
    let mut s = archive();
    s.evaluation.actuals[0].value = 7.;
    s.evaluation.actuals[4].value = 0.;
    s.evaluation.actuals.push(ForecastActual {
        id: "later".into(),
        issuer: "A".into(),
        target: "flow".into(),
        period: 0,
        available: 21,
        value: 999.,
    });
    let fit = forecast_accuracy(&s).unwrap();
    let g = &fit.groups[0];
    assert_eq!(g.scale, Some(0.));
    assert_eq!(g.metrics[0].mase, None);
    assert_eq!(g.metrics[0].mape, None);
    assert!(g.metrics[0].smape.is_finite());
    s.evaluation
        .forecasts
        .push(s.evaluation.forecasts[0].clone());
    assert!(forecast_accuracy(&s).is_err());
}

#[test]
fn constrained_weights_use_only_paired_training_errors() {
    // Errors (1,2) and (1,-2) are orthogonal with MSE 1 and 4.
    let mut data = CombinationSpec {
        combination: Combination {
            models: vec!["a".into(), "b".into()],
            method: CombinationMethod::GrangerRamanathan,
            window: 2,
        },
        history: vec![
            CombinationHistory {
                decision: 1,
                actual: Some(10.),
                forecasts: vec![Some(11.), Some(12.)],
            },
            CombinationHistory {
                decision: 2,
                actual: Some(10.),
                forecasts: vec![Some(11.), Some(8.)],
            },
            CombinationHistory {
                decision: 3,
                actual: None,
                forecasts: vec![Some(100.), Some(2.)],
            },
        ],
        current: Some(vec![Some(12.), Some(7.)]),
        draws: None,
        probabilities: None,
    };
    for method in [
        CombinationMethod::GrangerRamanathan,
        CombinationMethod::InverseMse,
    ] {
        data.combination.method = method;
        for current in [[Some(12.), Some(7.)], [Some(-400.), Some(775.)]] {
            data.current = Some(current.to_vec());
            let fit = combine_forecasts(&data).unwrap().fit;
            assert_eq!(fit.decisions, [1, 2]);
            assert_eq!(fit.excluded, [3]);
            assert_eq!(fit.mse, [1., 4.]);
            assert!((fit.weights[0] - 0.8).abs() < 1e-9);
            assert!((fit.weights[1] - 0.2).abs() < 1e-9);
        }
    }
}

#[test]
fn identical_predictions_withhold_both_tests() {
    let mut spec = archive();
    for row in spec.evaluation.forecasts.as_chunks_mut::<2>().0 {
        row[1].value = row[0].value;
    }
    let fit = forecast_accuracy(&spec).unwrap();
    let comparison = &fit.groups[0].nested[0];
    assert_eq!(comparison.statistic, None);
    assert!(comparison.unavailable.is_some());
    assert_eq!(fit.evaluation.summaries[0].comparisons[0].statistic, None);
}

#[test]
fn positively_correlated_training_errors_bind_the_simplex_constraint() {
    // The second forecast doubles the first error at every origin.
    let spec = CombinationSpec {
        combination: Combination {
            models: vec!["a".into(), "b".into()],
            method: CombinationMethod::GrangerRamanathan,
            window: 2,
        },
        history: vec![
            CombinationHistory {
                decision: 1,
                actual: Some(4.),
                forecasts: vec![Some(5.), Some(6.)],
            },
            CombinationHistory {
                decision: 2,
                actual: Some(6.),
                forecasts: vec![Some(5.), Some(4.)],
            },
        ],
        current: Some(vec![Some(7.), Some(2.)]),
        draws: None,
        probabilities: None,
    };
    let result = combine_forecasts(&spec).unwrap();
    assert!((result.fit.weights[0] - 1.).abs() < 1e-9);
    assert!(result.fit.weights[1].abs() < 1e-9);
    assert!((result.point.unwrap() - 7.).abs() < 1e-8);
}
