//! Independent R comparisons for paired accuracy and calibration on matched dates.
use finstack_quant_econ::{
    ForecastActual, ForecastAdjustment, ForecastEvaluationSpec, ForecastFrequency, ForecastLoss,
    ForecastPoint, ForecastSchedule, ReleasePolicy, evaluate_forecasts,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Case {
    horizon: u32,
    loss: ForecastLoss,
    origins: Vec<i32>,
    actual: Vec<f64>,
    models: Vec<String>,
    predictions: BTreeMap<String, Vec<f64>>,
    adjustment: ForecastAdjustment,
    lag_pairs: Vec<usize>,
    calibration: BTreeMap<String, Calibration>,
    comparisons: Vec<Comparison>,
}

#[derive(Deserialize)]
struct Calibration {
    intercept: f64,
    slope: f64,
    statistic: f64,
    p_value: f64,
}

#[derive(Deserialize)]
struct Comparison {
    first: String,
    second: String,
    mean_difference: f64,
    relative_improvement: f64,
    statistic: f64,
    p_value: f64,
}

impl Case {
    fn specification(&self, depth: usize) -> ForecastEvaluationSpec {
        let mut forecasts = Vec::new();
        let mut actuals = Vec::new();
        let mut schedule = Vec::new();
        for (i, &origin) in self.origins.iter().enumerate() {
            // Publication is one day after close. The last observable outcome
            // at every issue day is therefore the preceding period.
            let period = origin + i32::try_from(depth).unwrap() - 1;
            let base = origin - 1;
            if !actuals.iter().any(|a: &ForecastActual| a.period == base) {
                actuals.push(ForecastActual {
                    id: format!("publication-{base}"),
                    issuer: "sample".into(),
                    target: "cash".into(),
                    period: base,
                    available: base * 90 + 1,
                    value: 0.,
                });
            }
            let id = origin.to_string();
            schedule.push(ForecastSchedule {
                id: id.clone(),
                issuer: "sample".into(),
                target: "cash".into(),
                unit: "USD".into(),
                origin,
                origin_end: origin * 90,
                period,
                period_end: period * 90,
                decision: origin * 90,
                cutoff: origin * 90 - 1,
                slot: "end".into(),
                cohort: "sample".into(),
                scenario: "base".into(),
            });
            actuals.push(ForecastActual {
                id: format!("publication-{period}"),
                issuer: "sample".into(),
                target: "cash".into(),
                period,
                available: period * 90 + 1,
                value: self.actual[i],
            });
            // Supply models in a different order from the requested comparisons.
            for (model, values) in &self.predictions {
                forecasts.push(ForecastPoint {
                    schedule_id: id.clone(),
                    issued: origin * 90 - 1,
                    model: model.clone(),
                    value: Some(values[i]),
                    steps: Some(depth),
                    base_period: Some(base),
                    base_id: Some(format!("publication-{base}")),
                    ..ForecastPoint::default()
                });
            }
        }
        forecasts.reverse();
        ForecastEvaluationSpec {
            as_of: actuals.last().unwrap().available,
            models: self.models.clone(),
            loss: self.loss,
            frequency: ForecastFrequency::Quarterly,
            policy: ReleasePolicy::First,
            bootstrap: None,
            schedule,
            forecasts,
            actuals,
        }
    }
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-10 + 1e-8 * expected.abs(),
        "{actual} vs {expected}"
    );
}

#[test]
fn matched_forecasts_agree_with_newey_west_dm_and_dense_calendar_kernels() {
    let suite =
        load_suite_from_str::<Case>(include_str!("../golden/forecast_inference.json")).unwrap();
    assert_eq!(suite.cases.len(), 3);
    for case in suite.cases {
        // The R kernel argument is a depth, independent of the fiscal
        // horizon. Its depth-one case has no eligible forward schedule.
        if case.horizon == 1 {
            let valid = case.specification(2);
            let summary = &evaluate_forecasts(&valid).unwrap().summaries[0];
            assert_eq!((summary.horizon, summary.tested_depth), (1, Some(2)));
            assert_eq!(summary.lag_pairs, [12, 11]);
            // Independent forecast_inference.R call using the same signals:
            // reference(11:22, 2L, 1L, forecasts[1:2])
            let pair = &summary.comparisons[0];
            close(pair.statistic.unwrap(), -1.1309596665849158);
            close(pair.p_value.unwrap(), 0.28212721952852954);
            let trend = &summary.scores["trend"].calibration;
            close(trend.statistic.unwrap(), 2.7330882903966067);
            close(trend.p_value.unwrap(), 0.25498663544970923);
            let analyst = &summary.scores["analyst"].calibration;
            close(analyst.statistic.unwrap(), 1.3709480585282208);
            close(analyst.p_value.unwrap(), 0.5038513326807877);
            let mut impossible = valid;
            for p in &mut impossible.forecasts {
                p.steps = Some(1);
                p.base_id = None;
                p.base_period = None;
            }
            assert!(evaluate_forecasts(&impossible).is_err());
            continue;
        }
        let fit = evaluate_forecasts(&case.specification(case.horizon as usize)).unwrap();
        assert_eq!(fit.models, case.models);
        assert_eq!(fit.loss, case.loss);
        assert_eq!(fit.summaries.len(), 1);
        let summary = &fit.summaries[0];
        assert_eq!(summary.horizon, case.horizon - 1);
        assert_eq!(summary.tested_depth, Some(case.horizon as usize));
        assert_eq!(summary.matched, case.origins.len());
        assert_eq!(summary.excluded, 0);
        assert_eq!(summary.lag_pairs, case.lag_pairs);
        assert_eq!(summary.scores.len(), case.calibration.len());
        for (name, expected) in case.calibration {
            let cal = &summary.scores[&name].calibration;
            assert_eq!(cal.unavailable, None);
            close(cal.intercept.unwrap(), expected.intercept);
            close(cal.slope.unwrap(), expected.slope);
            close(cal.statistic.unwrap(), expected.statistic);
            close(cal.p_value.unwrap(), expected.p_value);
        }
        assert_eq!(summary.comparisons.len(), case.comparisons.len());
        for (pair, expected) in summary.comparisons.iter().zip(case.comparisons) {
            assert_eq!(pair.first, expected.first);
            assert_eq!(pair.second, expected.second);
            assert_eq!(pair.adjustment, case.adjustment);
            assert_eq!(pair.unavailable, None);
            close(pair.mean_difference, expected.mean_difference);
            close(
                pair.relative_improvement.unwrap(),
                expected.relative_improvement,
            );
            close(pair.statistic.unwrap(), expected.statistic);
            close(pair.p_value.unwrap(), expected.p_value);
        }
    }
}
