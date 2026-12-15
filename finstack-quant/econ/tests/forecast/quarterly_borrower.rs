//! End-to-end checks on the dated, synthetic Juniper Packaging observations.

use finstack_quant_econ::{
    self as econ, ArchivedForecast, ForecastEvaluationSpec, ForecastFrequency, ForecastLoss,
    ForecastRow, ForecastRun, QuarterlyForecastSpec, ReleasePolicy,
};

const ISSUER: &str = "Juniper Packaging";
const Q4: i32 = 2025 * 4 + 3;
const SEP: i32 = 20361;
const OCT: i32 = 20364;
const JAN: i32 = 20469;
const FIRST: i32 = 20494;
const REVISION: i32 = 20518;

fn fixture() -> QuarterlyForecastSpec {
    serde_json::from_str(include_str!("../../examples/quarterly_borrower.json")).unwrap()
}

fn row<'a>(
    run: &'a ForecastRun,
    day: i32,
    target: &str,
    model: &str,
    scenario: &str,
) -> &'a ForecastRow {
    run.rows
        .iter()
        .find(|r| {
            r.issuer == ISSUER
                && r.decision == day
                && r.period == Q4
                && r.target == target
                && r.model == model
                && r.scenario == scenario
        })
        .unwrap_or_else(|| panic!("missing {day} {target} {model} {scenario}"))
}

fn short_replay() -> QuarterlyForecastSpec {
    let mut spec = fixture();
    spec.decisions.retain(|d| d.decision >= SEP);
    spec.targets
        .retain(|t| matches!(t.name.as_str(), "fcf" | "ebitda_margin"));
    spec.simulation.as_mut().unwrap().replications = 49;
    spec
}

fn scores(run: &ForecastRun) {
    let models = ["management", "seasonal", "supplied"];
    let id = &row(run, SEP, "fcf", "management", "base").schedule_id;
    let mut input = ForecastEvaluationSpec {
        as_of: FIRST - 1,
        policy: ReleasePolicy::First,
        frequency: ForecastFrequency::Quarterly,
        loss: ForecastLoss::Absolute,
        bootstrap: None,
        models: models.map(String::from).into(),
        schedule: run
            .schedule
            .iter()
            .filter(|s| s.id == *id)
            .cloned()
            .collect(),
        forecasts: run
            .forecasts
            .iter()
            .filter(|p| p.schedule_id == *id && models.contains(&p.model.as_str()))
            .cloned()
            .collect(),
        actuals: run.actuals.clone(),
    };
    let pending = econ::evaluate_forecasts(&input).unwrap();
    assert_eq!((pending.matched, pending.counts.pending), (0, 3));
    input.as_of = REVISION;
    for (policy, day, errors) in [
        (ReleasePolicy::First, FIRST, [6e6, 8e6, 2e6]),
        (ReleasePolicy::Latest, REVISION, [7e6, 9e6, 3e6]),
    ] {
        input.policy = policy;
        let result = econ::evaluate_forecasts(&input).unwrap();
        assert_eq!(result.matched, 1);
        assert_eq!(result.rows[0].actual_available, Some(day));
        assert_eq!(result.rows[0].errors, errors.map(Some));
        assert_eq!(result.rows[0].issued[0], Some(20098)); // January budget
    }
}

#[test]
fn juniper_frozen_quarterly_review_and_revisions() {
    let spec = short_replay();
    let run = econ::forecast(&spec).unwrap();
    assert_eq!(run.decisions.len(), 5);
    let september = &run.decisions[0];
    assert_eq!(september.id, "2025-09-30");
    assert!(!september.source_ids.is_empty());
    for (&index, id) in september.source_rows.iter().zip(&september.source_ids) {
        let source = &spec.releases[index];
        assert!(source.available < SEP);
        assert_eq!(&source.id, id);
    }
    assert_eq!(
        row(&run, SEP, "fcf", "management", "base").value,
        Some(10e6)
    );
    assert_eq!(row(&run, OCT, "fcf", "management", "base").value, Some(8e6));
    assert_eq!(row(&run, JAN, "fcf", "management", "base").horizon, 0);
    let dynamic = row(&run, SEP, "fcf", "dynamic", "base");
    assert_eq!(dynamic.last_reported, Some(Q4 - 2));
    assert_eq!(dynamic.horizon, 1);
    let attempt = run
        .forecasts
        .iter()
        .find(|p| p.schedule_id == dynamic.schedule_id && p.model == "dynamic")
        .unwrap();
    assert_eq!(attempt.steps, Some(2));
    let downside = row(&run, SEP, "fcf", "dynamic", "downside");
    assert_eq!(
        downside.base_delta,
        Some(downside.value.unwrap() - dynamic.value.unwrap())
    );
    let scenario = september
        .paths
        .iter()
        .find(|p| p.name == "downside")
        .unwrap();
    assert_eq!(scenario.restrictions.len(), 4);
    for condition in &scenario.restrictions {
        assert!(condition.residual.abs() < 1e-9);
    }
    let simulation = dynamic.distribution.as_ref().unwrap();
    assert_eq!(simulation.successful, 49, "{:?}", simulation.failures);
    assert!(simulation.p10.unwrap() <= simulation.p50.unwrap());
    assert!(simulation.p50.unwrap() <= simulation.p90.unwrap());
    assert!((0.0..=1.0).contains(&simulation.negative_frequency.unwrap()));
    let pooled = row(&run, SEP, "ebitda_margin", "pooled", "base");
    let peers = pooled.comparison.as_ref().unwrap();
    assert_eq!(peers.count, peers.peers.len());
    assert!(peers.count > 0 && peers.peers.iter().all(|name| name != ISSUER));
    let learned = row(&run, SEP, "fcf", "inverse_mse", "base");
    assert!(learned.value.is_none() && learned.reason.is_some());
    scores(&run);
}

#[test]
fn later_outcome_and_budget_do_not_enter_the_september_review() {
    let mut spec = short_replay();
    spec.decisions.truncate(1);
    let before = econ::forecast(&spec).unwrap();
    for release in &mut spec.releases {
        if release.available >= SEP {
            release.value *= 1.2;
        }
    }
    for guidance in &mut spec.guidance {
        if guidance.available >= SEP {
            guidance.value -= 0.1;
        }
    }
    for observation in &mut spec.nowcast.as_mut().unwrap().monthly {
        if observation.available >= SEP {
            observation.value *= 1.1;
        }
    }
    let after = econ::forecast(&spec).unwrap();
    assert_ne!(before.actuals, after.actuals);
    assert_eq!(before.decisions, after.decisions);
    assert_eq!(before.rows, after.rows);
}

#[test]
fn compound_through_a_released_macro_quarter_before_the_borrower_files() {
    let mut spec = fixture();
    spec.decisions.retain(|d| d.decision == OCT);
    let day = &mut spec.decisions[0];
    day.decision = 20388; // 27 October, after the first Q3 macro release.
    day.cutoff = day.decision - 1;
    spec.targets.retain(|t| t.name == "growth");
    spec.models = vec!["pooled".into(), "within".into()];
    spec.combinations.clear();
    spec.scenarios.clear();
    spec.simulation = None;
    let run = econ::forecast(&spec).unwrap();
    assert_eq!(run.decisions[0].paths[0].first, Q4);
    assert_eq!(run.rows.len(), 2);
    for r in &run.rows {
        let fit = run.decisions[0]
            .fits
            .iter()
            .find(|f| f.model == r.model)
            .unwrap();
        // Use the preliminary output reading, excluding the November revision.
        let output = 0.0239106661;
        let cost = -0.0060465517;
        let b = &fit.coefficients;
        let q3 = if r.model == "within" {
            fit.intercepts[ISSUER] + b[0] * output + b[1] * cost
        } else {
            b[0] + b[5] + (b[1] + b[6]) * output + b[2] * cost
        };
        let expected = 105e6 * (1. + q3) * (1. + r.value.unwrap());
        assert!((r.level.unwrap() - expected).abs() < 1e-6);
    }
}

#[test]
fn issuer_holdout_and_dollar_scale_survive_evaluation() {
    let mut spec = short_replay();
    spec.decisions.truncate(1);
    spec.decisions[0].horizons = vec![1];
    spec.issuers.extend(["Spruce".into(), "Late".into()]);
    spec.targets.retain(|t| t.name == "fcf");
    spec.models = vec!["pooled".into(), "seasonal".into()];
    spec.combinations.clear();
    spec.simulation = None;
    spec.scenarios.clear();
    let run = econ::forecast(&spec).unwrap();
    let pooled = run
        .rows
        .iter()
        .find(|r| r.model == "pooled" && r.issuer == "Spruce")
        .unwrap();
    assert!(pooled.value.is_some(), "{:?}", pooled.reason);
    let evaluation = econ::evaluate_forecasts(&ForecastEvaluationSpec {
        as_of: REVISION,
        policy: ReleasePolicy::First,
        frequency: ForecastFrequency::Quarterly,
        loss: ForecastLoss::Absolute,
        bootstrap: None,
        models: spec.models.clone(),
        schedule: run.schedule,
        forecasts: run.forecasts,
        actuals: run.actuals,
    })
    .unwrap();
    assert_eq!(evaluation.matched, 3);
    assert_eq!(evaluation.cohorts.len(), 2);
    let middle = evaluation
        .cohorts
        .iter()
        .find(|g| g.cohort.ends_with(":middle"))
        .unwrap();
    assert_eq!((middle.dates, middle.issuers, middle.matched), (1, 2, 2));
    for r in &mut spec.releases {
        if r.entity == "Spruce" && r.name == "fcf" {
            r.value *= 10.;
        }
    }
    let changed = econ::forecast(&spec).unwrap();
    assert_eq!(changed.decisions[0].fits, run.decisions[0].fits);
    assert_eq!(
        changed
            .rows
            .iter()
            .find(|r| r.model == "pooled" && r.issuer == "Spruce"),
        Some(pooled)
    );
}

#[test]
fn archived_cases_obey_the_same_fiscal_cutoffs_and_keys_as_live_decisions() {
    let mut spec = short_replay();
    spec.decisions.truncate(1);
    spec.models = vec!["seasonal".into()];
    spec.combinations.clear();
    spec.simulation = None;
    spec.scenarios.clear();
    let run = econ::forecast(&spec).unwrap();
    let s = run.schedule.iter().find(|s| s.period == Q4).unwrap();
    let archived = ArchivedForecast {
        schedule: s.clone(),
        forecasts: run
            .forecasts
            .into_iter()
            .filter(|p| p.schedule_id == s.id)
            .collect(),
    };
    spec.decisions = short_replay()
        .decisions
        .into_iter()
        .filter(|d| d.decision == OCT)
        .collect();
    spec.archive = vec![archived.clone()];
    econ::forecast(&spec).unwrap();
    let mut duplicate = archived.clone();
    duplicate.schedule.id.push_str("-other-id");
    for p in &mut duplicate.forecasts {
        p.schedule_id.clone_from(&duplicate.schedule.id);
    }
    spec.archive.push(duplicate);
    assert!(econ::forecast(&spec).is_err());
    spec.archive.pop();
    spec.archive[0].schedule.decision = SEP + 1;
    assert!(econ::forecast(&spec).is_err());
    spec.archive[0] = archived.clone();
    spec.archive[0].schedule.unit = "USD millions".into();
    assert!(econ::forecast(&spec).is_err());
    spec.archive[0] = archived;
    spec.calendar.retain(|q| q.period != Q4 - 1);
    assert!(econ::forecast(&spec).is_err());
}

#[test]
#[ignore = "full panel replay, learned forecast weights and archived September review"]
fn full_quarterly_replay_matches_one_review_with_the_same_history() {
    let mut spec = fixture();
    let run = econ::forecast(&spec).unwrap();
    assert_eq!(run.decisions.len(), spec.decisions.len());
    let sparse = run.decisions[0]
        .fits
        .iter()
        .find(|f| f.target == "working_capital_change" && f.model == "pooled")
        .unwrap();
    let term = sparse
        .terms
        .iter()
        .position(|t| t == "sector[Materials] × output")
        .unwrap();
    assert_eq!(sparse.std_errors[term], None);
    assert!(
        sparse
            .warnings
            .iter()
            .any(|w| w.contains(&sparse.terms[term]))
    );
    let learned = row(&run, SEP, "fcf", "inverse_mse", "base");
    let fit = learned.combination.as_ref().unwrap();
    assert_eq!(fit.decisions.len(), 8, "{:?}", fit.reason);
    assert!(fit.decisions.iter().all(|&day| day < SEP));
    assert!((fit.weights.iter().sum::<f64>() - 1.).abs() < 1e-12);
    assert!(learned.value.is_some());
    let growth = row(&run, SEP, "growth", "dynamic", "base");
    assert!(growth.level.is_some_and(|level| level > 0.));
    spec.archive = run
        .schedule
        .iter()
        .filter(|s| s.decision < SEP)
        .map(|s| ArchivedForecast {
            schedule: s.clone(),
            forecasts: run
                .forecasts
                .iter()
                .filter(|p| p.schedule_id == s.id)
                .cloned()
                .collect(),
        })
        .collect();
    spec.decisions.retain(|d| d.decision == SEP);
    let one = econ::forecast(&spec).unwrap();
    let sep_rows: Vec<_> = run.rows.into_iter().filter(|r| r.decision == SEP).collect();
    assert_eq!(one.rows, sep_rows);
}
