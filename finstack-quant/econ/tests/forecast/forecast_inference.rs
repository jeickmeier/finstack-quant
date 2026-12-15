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
    fn specification(&self) -> ForecastEvaluationSpec {
        let mut forecasts = Vec::new();
        let mut actuals = Vec::new();
        let mut schedule = Vec::new();
        for (i, &origin) in self.origins.iter().enumerate() {
            let period = origin + i32::try_from(self.horizon).unwrap();
            let id = origin.to_string();
            schedule.push(ForecastSchedule {
                id: id.clone(),
                issuer: "sample".into(),
                target: "cash".into(),
                unit: "USD".into(),
                origin,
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
                    steps: Some(self.horizon as usize),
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
        let fit = evaluate_forecasts(&case.specification()).unwrap();
        assert_eq!(fit.models, case.models);
        assert_eq!(fit.loss, case.loss);
        assert_eq!(fit.summaries.len(), 1);
        let summary = &fit.summaries[0];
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
