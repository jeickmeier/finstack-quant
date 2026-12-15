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

fn direct_case() -> QuarterlyForecastSpec {
    let mut spec = fixture();
    spec.decisions.retain(|d| d.decision == SEP);
    spec.decisions[0].horizons = vec![1];
    spec.targets.retain(|t| t.name == "fcf");
    spec.models = vec!["quantile".into()];
    spec.combinations.clear();
    spec.scenarios.clear();
    spec.simulation = None;
    let old = spec.releases.iter().find(|r| r.id == "q56.0").unwrap();
    spec.releases.push(econ::Release {
        id: "revision".into(),
        available: 19911,
        ..old.clone()
    });
    spec
}

#[test]
fn juniper_direct_filing_lag_cannot_move_a_forward_origin_past_close() {
    let mut spec = direct_case();
    let d = &mut spec.decisions[0];
    d.id = "2025-08-08".into();
    d.slot = "filing".into();
    d.cutoff = 20307;
    d.decision = 20308;
    let on_time = econ::forecast(&spec).unwrap();
    // Q1 2024 filed on July 9. Its July 10 review is too late for Q2.
    spec.releases
        .iter_mut()
        .find(|r| r.id == "r0.56.00")
        .unwrap()
        .available = 19913;
    let late = econ::forecast(&spec).unwrap();
    let fit = &late.decisions[0].fits[0];
    assert_eq!(
        on_time.decisions[0].fits[0].observations,
        fit.observations + 1
    );
    let econ::ForecastEvidence::Direct {
        lineage: evidence, ..
    } = &fit.evidence
    else {
        panic!("expected direct equation")
    };
    let q2 = spec
        .calendar
        .iter()
        .position(|q| q.period == 2024 * 4 + 1)
        .unwrap();
    assert_eq!(
        evidence.exclusions[q2],
        Some(econ::DirectExclusion::InvalidSlot)
    );
    assert!(!evidence.calendar_rows.contains(&q2));
    // A July 7 revision now visible to the late filing cannot change training.
    spec.releases
        .iter_mut()
        .find(|r| r.id == "revision")
        .unwrap()
        .value = -0.12;
    let changed = econ::forecast(&spec).unwrap();
    assert_eq!(fit, &changed.decisions[0].fits[0]);
    assert_eq!(
        late.rows[0].point.p10.unwrap(),
        changed.rows[0].point.p10.unwrap()
    );
}

#[test]
fn juniper_direct_refit_uses_superseded_releases_by_id() {
    let mut spec = direct_case();
    let before = econ::forecast(&spec).unwrap();
    spec.releases
        .iter_mut()
        .find(|r| r.id == "q56.0")
        .unwrap()
        .value = -0.12;
    let after = econ::forecast(&spec).unwrap();
    let point = &after.rows[0].point;
    assert_ne!(before.rows[0].point.p10.unwrap(), point.p10.unwrap());
    let decision = &after.decisions[0];
    assert!(decision.source_ids.iter().any(|id| id == "revision"));
    assert!(!decision.source_ids.iter().any(|id| id == "q56.0"));
    let fit = &decision.fits[0];
    let econ::ForecastEvidence::Direct {
        lineage: evidence,
        terms,
        coefficients,
        ..
    } = &fit.evidence
    else {
        panic!("expected direct equation")
    };
    assert!(
        evidence
            .features
            .iter()
            .flatten()
            .any(|&i| evidence.release_ids[i] == "q56.0")
    );
    spec.releases.reverse();
    assert_eq!(econ::forecast(&spec).unwrap().decisions[0].fits[0], *fit);

    // Rebuild from the saved evidence and the permuted archive alone.
    let resolve = |releases: &[econ::Release]| {
        let by_id: std::collections::BTreeMap<_, _> =
            releases.iter().map(|r| (&r.id, r.value)).collect();
        evidence
            .release_ids
            .iter()
            .map(|id| {
                by_id
                    .get(id)
                    .copied()
                    .ok_or_else(|| format!("Missing release {id}"))
            })
            .collect::<Result<Vec<_>, _>>()
    };
    let values = resolve(&spec.releases).unwrap();
    let x: Vec<_> = evidence
        .features
        .iter()
        .flatten()
        .map(|&i| values[i])
        .collect();
    let y: Vec<_> = evidence.labels.iter().map(|&i| values[i]).collect();
    let current: Vec<_> = evidence.current.iter().map(|&i| values[i]).collect();
    let settings = econ::QuantileSpec {
        names: terms[1..].to_vec(),
        intercept: true,
        quantiles: vec![0.1, 0.5, 0.9],
        bootstrap: None,
    };
    let refit = econ::quantile(&x, &y, &settings).unwrap();
    assert_eq!(&refit.coefficients.concat(), coefficients);
    let predicted = econ::predict_quantile(&refit, &current, &settings.names).unwrap();
    assert_eq!(
        predicted.predictions.concat(),
        [point.p10.unwrap(), point.p50.unwrap(), point.p90.unwrap()]
    );
    spec.releases.retain(|r| r.id != "q56.0");
    assert_eq!(
        resolve(&spec.releases).unwrap_err(),
        "Missing release q56.0"
    );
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
                && r.point.model == model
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
    let id = &row(run, SEP, "fcf", "management", "base").point.schedule_id;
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
            .rows
            .iter()
            .map(|row| &row.point)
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
        row(&run, SEP, "fcf", "management", "base").point.value,
        Some(10e6)
    );
    assert_eq!(
        row(&run, OCT, "fcf", "management", "base").point.value,
        Some(8e6)
    );
    assert_eq!(row(&run, JAN, "fcf", "management", "base").horizon, 0);
    let dynamic = row(&run, SEP, "fcf", "dynamic", "base");
    assert_eq!(dynamic.last_reported, Some(Q4 - 2));
    assert_eq!(dynamic.horizon, 1);
    assert_eq!(dynamic.point.steps, Some(2));
    assert_eq!(dynamic.point.base_period, Some(8101));
    let guidance = row(&run, SEP, "fcf", "management", "base");
    assert_eq!(guidance.last_reported, Some(8101));
    assert_eq!(guidance.point.issued, 20098);
    assert_eq!(guidance.point.base_period, Some(8098));
    assert_eq!(guidance.point.steps, Some(5));
    assert_eq!(guidance.point.base_id.as_deref(), Some("r0.58.00"));
    assert!(
        run.actuals
            .iter()
            .any(|r| r.id == "r0.58.00" && r.available == 20032)
    );
    let rule = row(&run, SEP, "fcf", "seasonal", "base");
    assert_eq!(rule.source_available, Some(20124));
    assert_eq!((rule.point.issued, rule.point.steps), (SEP - 1, Some(2)));
    let blend = row(&run, SEP, "fcf", "equal", "base");
    assert_eq!(blend.point.steps, Some(5));
    assert_eq!(blend.point.base_id, guidance.point.base_id);
    let downside = row(&run, SEP, "fcf", "dynamic", "downside");
    assert_eq!(
        downside.base_delta,
        Some(downside.point.value.unwrap() - dynamic.point.value.unwrap())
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
    assert!(dynamic.point.p10.unwrap() <= dynamic.point.p50.unwrap());
    assert!(dynamic.point.p50.unwrap() <= dynamic.point.p90.unwrap());
    assert!((0.0..=1.0).contains(&simulation.negative_frequency.unwrap()));
    let pooled = row(&run, SEP, "ebitda_margin", "pooled", "base");
    let peers = pooled.comparison.as_ref().unwrap();
    assert_eq!(peers.count, peers.peers.len());
    assert!(peers.count > 0 && peers.peers.iter().all(|name| name != ISSUER));
    let learned = row(&run, SEP, "fcf", "inverse_mse", "base");
    assert!(learned.point.value.is_none() && learned.point.reason.is_some());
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
            .find(|f| f.model == r.point.model)
            .unwrap();
        // Use the preliminary output reading, excluding the November revision.
        let output = 0.0239106661;
        let cost = -0.0060465517;
        let econ::ForecastEvidence::Panel {
            coefficients: b,
            intercepts,
            ..
        } = &fit.evidence
        else {
            panic!("expected panel equation")
        };
        let q3 = if r.point.model == "within" {
            intercepts[ISSUER] + b[0] * output + b[1] * cost
        } else {
            b[0] + b[5] + (b[1] + b[6]) * output + b[2] * cost
        };
        let expected = 105e6 * (1. + q3) * (1. + r.point.value.unwrap());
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
        .find(|r| r.point.model == "pooled" && r.issuer == "Spruce")
        .unwrap()
        .clone();
    assert!(pooled.point.value.is_some(), "{:?}", pooled.point.reason);
    let evaluation = econ::evaluate_forecasts(&ForecastEvaluationSpec {
        as_of: REVISION,
        policy: ReleasePolicy::First,
        frequency: ForecastFrequency::Quarterly,
        loss: ForecastLoss::Absolute,
        bootstrap: None,
        models: spec.models.clone(),
        schedule: run.schedule,
        forecasts: run.rows.into_iter().map(|row| row.point).collect(),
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
            .find(|r| r.point.model == "pooled" && r.issuer == "Spruce"),
        Some(&pooled)
    );
}

#[test]
fn a_blend_cannot_recover_missing_issue_time_evidence_from_later_reports() {
    let mut spec = short_replay();
    spec.decisions.truncate(1);
    spec.decisions[0].horizons = vec![1];
    spec.models = vec!["management".into(), "seasonal".into()];
    spec.combinations.truncate(1);
    spec.combinations[0].spec.models.clone_from(&spec.models);
    spec.simulation = None;
    spec.scenarios.clear();
    spec.guidance.retain(|g| g.id == "management-2025-01-10");
    spec.guidance[0].available = 0;
    let run = econ::forecast(&spec).unwrap();
    for model in ["management", "equal"] {
        let attempt = row(&run, SEP, "fcf", model, "base");
        assert!(attempt.point.value.is_some());
        assert_eq!(attempt.last_reported, Some(8101));
        assert_eq!(attempt.point.steps, None);
        assert_eq!(attempt.point.base_id, None);
        assert_eq!(attempt.point.base_period, None);
    }
    assert_eq!(
        row(&run, SEP, "fcf", "seasonal", "base").point.steps,
        Some(2)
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
            .rows
            .into_iter()
            .map(|row| row.point)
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
    spec.archive[0] = archived.clone();
    spec.archive[0].schedule.origin_end += 1;
    assert!(econ::forecast(&spec).is_err());
    spec.archive[0] = archived.clone();
    spec.archive[0].forecasts[0].base_id = Some("missing".into());
    assert!(econ::forecast(&spec).is_err());
    // The release history still supplies the previous quarter's close even
    // after removing its calendar row. A decision on that day is too early.
    spec.archive[0] = archived.clone();
    spec.calendar.retain(|q| q.period != Q4 - 2);
    spec.archive[0].schedule.decision = 20269;
    spec.archive[0].schedule.cutoff = 20268;
    spec.archive[0].forecasts.clear();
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
    // Juniper has one attempt per series and period, all visible to the
    // next review. Each visit therefore yields one included or excluded day.
    let visits: usize = run
        .rows
        .iter()
        .filter_map(|r| r.combination.as_ref())
        .map(|fit| fit.decisions.len() + fit.excluded.len())
        .sum();
    let schedules = run.schedule.len();
    let exhaustive = schedules * (schedules - 1) / 2 * spec.combinations.len();
    assert_eq!((visits, exhaustive), (71_424, 3_704_418));
    let sparse = run.decisions[0]
        .fits
        .iter()
        .find(|f| f.target == "working_capital_change" && f.model == "pooled")
        .unwrap();
    let econ::ForecastEvidence::Panel {
        terms, std_errors, ..
    } = &sparse.evidence
    else {
        panic!("expected panel equation")
    };
    let term = terms
        .iter()
        .position(|t| t == "sector[Materials] × output")
        .unwrap();
    assert_eq!(std_errors[term], None);
    assert!(sparse.warnings.iter().any(|w| w.contains(&terms[term])));
    let learned = row(&run, SEP, "fcf", "inverse_mse", "base");
    let fit = learned.combination.as_ref().unwrap();
    assert_eq!(fit.decisions.len(), 8, "{:?}", fit.reason);
    assert!(fit.decisions.iter().all(|&day| day < SEP));
    assert!((fit.weights.iter().sum::<f64>() - 1.).abs() < 1e-12);
    assert!(learned.point.value.is_some());
    let growth = row(&run, SEP, "growth", "dynamic", "base");
    assert!(growth.level.is_some_and(|level| level > 0.));
    spec.archive = run
        .schedule
        .iter()
        .filter(|s| s.decision < SEP)
        .map(|s| ArchivedForecast {
            schedule: s.clone(),
            forecasts: run
                .rows
                .iter()
                .map(|row| &row.point)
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

#[test]
fn matched_crossed_quantiles_survive_replay_and_wire_round_trip() {
    let mut spec = fixture();
    spec.models = vec!["quantile".into(), "dynamic".into()];
    spec.combinations.clear();
    spec.scenarios.clear();
    spec.simulation = None;
    let run = econ::forecast(&spec).unwrap();
    let encoded = serde_json::to_value(&run).unwrap();
    assert!(encoded.get("forecasts").is_none());
    assert!(encoded["rows"][0].get("value").is_none());
    let run: ForecastRun = serde_json::from_value(encoded).unwrap();
    let evaluation = ForecastEvaluationSpec {
        as_of: 21000,
        frequency: ForecastFrequency::Quarterly,
        policy: ReleasePolicy::Latest,
        loss: ForecastLoss::Absolute,
        models: spec.models,
        schedule: run.schedule,
        forecasts: run.rows.into_iter().map(|row| row.point).collect(),
        actuals: run.actuals,
        bootstrap: None,
    };
    let report = econ::evaluate_forecasts(&evaluation).unwrap();
    let crossed: Vec<_> = report
        .rows
        .iter()
        .filter(|m| m.exclusion.is_none())
        .filter(|m| {
            let p = &evaluation.forecasts[m.forecast_rows[0].unwrap()];
            if p.crossed {
                assert_eq!(p.p50, p.value);
                assert!(p.p10.is_none() && p.p90.is_none());
            }
            p.crossed
        })
        .collect();
    assert!(crossed.iter().any(|r| r.target == "fcf"));
    assert_eq!(
        crossed.len(),
        report
            .summaries
            .iter()
            .map(|s| s.scores["quantile"].crossings)
            .sum::<usize>()
    );
    assert_eq!(
        crossed.len(),
        report
            .cohorts
            .iter()
            .map(|s| s.crossings["quantile"])
            .sum::<usize>()
    );
    for summary in report.summaries {
        let score = &summary.scores["quantile"];
        assert_eq!(score.intervals + score.crossings, summary.matched);
        assert_eq!(
            score.interval.as_ref().map_or(0, |q| q.count),
            score.intervals
        );
    }

    // Score the original 13 crossed submissions independently of any changes
    // to the historical training sample. Only the archived median survived.
    let medians: std::collections::BTreeMap<String, f64> =
        serde_json::from_str(include_str!("../golden/crossed_medians.json")).unwrap();
    let mut archived = evaluation;
    archived.schedule.retain(|s| medians.contains_key(&s.id));
    archived
        .forecasts
        .retain(|p| medians.contains_key(&p.schedule_id));
    for p in &mut archived.forecasts {
        if p.model == "quantile" {
            let median = medians[&p.schedule_id];
            *p = econ::ForecastPoint {
                schedule_id: p.schedule_id.clone(),
                model: p.model.clone(),
                issued: p.issued,
                value: Some(median),
                p50: Some(median),
                crossed: true,
                ..Default::default()
            };
        }
    }
    let frozen = econ::evaluate_forecasts(&archived).unwrap();
    assert_eq!(frozen.matched, 13);
    assert_eq!(
        frozen
            .summaries
            .iter()
            .filter(|s| s.target == "fcf")
            .map(|s| s.scores["quantile"].crossings)
            .sum::<usize>(),
        3
    );
    assert_eq!(
        frozen
            .cohorts
            .iter()
            .map(|c| c.crossings["quantile"])
            .sum::<usize>(),
        13
    );
}
