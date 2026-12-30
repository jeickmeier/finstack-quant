//! Vintage bridge tests check quarterly growth against first releases and restrict
//! interpolation to visible data.
//! Fixed controls from reference/vintage_bridge.R and factors/tests.rs.
use finstack_quant_econ::{
    AccuracySpec, FactorRelease, GroupedNewsSpec, VintageBridgeSpec, forecast_accuracy,
    grouped_news, schema::ARTIFACTS, vintage_bridge,
};
use serde::de::DeserializeOwned;
use serde_json::json;

fn example<S: DeserializeOwned>(name: &str) -> S {
    let suffix = format!("/{name}_spec.schema.json");
    let mut schema = ARTIFACTS
        .iter()
        .find(|a| a.relative_path.ends_with(&suffix))
        .unwrap()
        .generate()
        .unwrap();
    serde_json::from_value(schema["examples"][0].take()).unwrap()
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-9, "{actual} vs {expected}");
}

#[test]
fn frozen_quarterly_growth_estimates_match_first_release_scores() {
    let mut spec: VintageBridgeSpec = example("vintage_bridge");
    let early = vintage_bridge(&spec).unwrap();
    assert_eq!(early.names, ["output", "orders", "survey"]);
    assert_eq!(early.source_ids[51..], [None, None, None]);
    assert_eq!(early.equations[0].training, [2, 5, 8, 11, 14]);
    assert_eq!(early.equations[0].carried, [17]);
    close(early.value.unwrap(), 11.885856079404467);
    spec.cutoff = 520;
    let late = vintage_bridge(&spec).unwrap();
    assert_eq!(late.source_ids[52].as_deref(), Some("orders-17"));
    assert!(late.equations[0].carried.is_empty());
    close(late.value.unwrap(), 12.611130804679192);
    let report = grouped_news(&example("grouped_news")).unwrap();
    close(report.groups[0].news, 0.1076674746230317);
    close(report.groups[0].revision, 1.003389673570609e-6);
    assert_eq!(
        report.groups[0].ids,
        ["revised-orders", "orders-17", "survey-17"]
    );
    assert!(report.groups[1].ids.is_empty());
    close(report.residual, 0.);
    let inputs:AccuracySpec=serde_json::from_value(json!({"season":4,"evaluation":{
        "models":["bridge","factor"],"policy":"first","loss":"squared","as_of":600,
        "actuals":[{"id":"first","issuer":"macro","target":"output","period":5,"available":550,"value":12.5},
                   {"id":"revised","issuer":"macro","target":"output","period":5,"available":600,"value":13.}],
        "schedule":[{"id":"early","slot":"early","issuer":"macro","target":"output","period":5,"origin":5,"period_end":539,"origin_end":539,"cutoff":500,"decision":501,"unit":"percent","scenario":"base","cohort":"all"},
        {"id":"late","slot":"late","issuer":"macro","target":"output","period":5,"origin":5,"period_end":539,"origin_end":539,"cutoff":520,"decision":521,"unit":"percent","scenario":"base","cohort":"all"}],
        "forecasts":[{"model":"bridge","schedule_id":"early","issued":500,"value":early.value},
        {"model":"factor","schedule_id":"early","issued":500,"value":report.update.prior},
        {"model":"bridge","schedule_id":"late","issued":520,"value":late.value},
        {"model":"factor","schedule_id":"late","issued":520,"value":report.update.current}]
    }})).unwrap();
    let scores = forecast_accuracy(&inputs).unwrap().evaluation;
    assert_eq!(scores.matched, 2);
    assert_eq!(scores.summaries[0].slot, "early");
    close(scores.summaries[0].scores["bridge"].mae, 0.6141439205955326);
    close(
        scores.summaries[0].scores["factor"].mae,
        0.31702759850071516,
    );
    close(scores.summaries[1].scores["bridge"].mae, 0.1111308046791919);
    close(scores.summaries[1].scores["factor"].mae, 0.2308439540389564);
}

#[test]
fn interpolation_only_uses_visible_points_and_does_not_change_the_mask() {
    let mut spec: VintageBridgeSpec = example("vintage_bridge");
    spec.releases.retain(|row| row.id != "orders-5");
    let baseline = vintage_bridge(&spec).unwrap();
    assert_eq!(baseline.equations[0].interpolated, [5]);
    assert_eq!(baseline.equations[0].values[5], Some(0.));
    assert_eq!(baseline.source_ids[16], None);
    spec.releases.push(FactorRelease {
        id: "future".into(),
        name: "orders".into(),
        month: 5,
        available: 501,
        value: 1e6,
    });
    spec.releases.reverse();
    assert_eq!(vintage_bridge(&spec).unwrap(), baseline);
    spec.carry = 0;
    let fit = vintage_bridge(&spec).unwrap();
    assert!(fit.equations[0].exclusion.is_some());
    close(fit.value.unwrap(), 12.387096774193548);
    spec.min_history = 6;
    assert_eq!(vintage_bridge(&spec).unwrap().value, None);
}

#[test]
fn zero_penalty_and_ineligible_publications() {
    let mut spec: VintageBridgeSpec = example("vintage_bridge");
    spec.ridge = 0.;
    close(
        vintage_bridge(&spec).unwrap().value.unwrap(),
        11.856221354608726,
    );
    spec.releases.push(FactorRelease {
        id: "target".into(),
        name: "output".into(),
        month: 17,
        available: 500,
        value: 12.5,
    });
    assert!(vintage_bridge(&spec).is_err());
    spec.first_month = i32::MIN;
    assert!(vintage_bridge(&spec).is_err());
}

#[test]
fn simultaneous_news_revision_only_and_unchanged_groups() {
    let mut spec: GroupedNewsSpec = example("grouped_news");
    spec.groups = vec!["orders".into(), "survey".into(), "target".into()];
    let fit = grouped_news(&spec).unwrap();
    close(fit.groups[0].news, 0.03726621664384133);
    close(fit.groups[1].news, 0.07040125797919039);
    spec.vintages.nowcast.model.cutoff = 505;
    let fit = grouped_news(&spec).unwrap();
    close(fit.groups[0].revision, 1.003389673570609e-6);
    assert_eq!(fit.groups[0].news, 0.);
    spec.vintages.nowcast.model.cutoff = 504;
    let flat = grouped_news(&spec).unwrap();
    assert!(flat.groups.iter().all(|g| g.ids.is_empty()));
    close(flat.change, 0.);
    spec.groups.clear();
    assert!(grouped_news(&spec).is_err());
}

// Fixed system generated independently by statsmodels DynamicFactorMQ in
// reference/vintage_mq.py. The quarterly observation aggregates both the common
// factor and its own monthly innovation across five months.
#[test]
fn dynamic_factor_mq_joint_release_updates_unpublished_quarter() {
    use finstack_quant_econ::{KalmanSpec, LinearStateSpec, StateInitialization, linear_states};
    let mut transition = vec![0.; 100];
    transition[0] = 0.5;
    for offset in [10, 21, 32, 43, 65, 76, 87, 98] {
        transition[offset] = 1.;
    }
    let mut process_covariance = vec![0.; 100];
    process_covariance[0] = 1.;
    process_covariance[55] = 1.;
    let mut spec = LinearStateSpec {
        system: KalmanSpec {
            initial_mean: vec![0.; 10],
            initial_covariance: nalgebra::DMatrix::identity(10, 10).as_slice().to_vec(),
            transition,
            process_covariance,
            state_offset: vec![0.; 10],
            observation: vec![
                1., 0., 0., 0., 0., 0., 0., 0., 0., 0., 2., 0., 0., 0., 0., 0., 0., 0., 0., 0., 1.,
                2., 3., 2., 1., 1., 2., 3., 2., 1.,
            ],
            measurement_covariance: vec![1., 0., 0., 0., 2., 0., 0., 0., 0.],
            observation_offset: vec![0.; 3],
            horizon: 0,
        },
        y: vec![
            1., 0., 0., 0., 1., 0., 0., 0.5, 2., 1., 1., 0., 2., 1., 0., 2., -0.5, 0.,
        ],
        observed: vec![
            true, false, false, true, true, false, false, true, true, true, true, false, true,
            true, false, false, false, false,
        ],
        cross: None,
        observation_path: None,
        regularization: 0.,
        initialization: StateInitialization::Explicit,
    };
    let first = linear_states(&spec).unwrap();
    assert_eq!(first.observed_per_date, [1, 2, 2, 2, 2, 0]);
    close(first.states.log_likelihood, -15.934446920410746);
    close(first.smoothed_signal[17], 4.700787301694685);
    spec.observed[15..17].fill(true);
    let update = linear_states(&spec).unwrap();
    close(update.states.log_likelihood, -20.525523314224813);
    close(update.smoothed_signal[17], 4.786331029260075);
}
