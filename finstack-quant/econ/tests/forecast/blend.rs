//! The blend history uses the latest complete attempt for each target period.
use finstack_quant_econ::{
    ArchivedForecast, CombinationFit, Decision, ForecastSchedule, Guidance, QuarterlyForecastSpec,
    Release, ReleasePolicy, forecast,
};
use serde_json::json;

fn book(policy: ReleasePolicy) -> QuarterlyForecastSpec {
    let mut spec: QuarterlyForecastSpec = serde_json::from_value(json!({
        "issuers":["borrower","exiting"],
        "targets":[{"name":"fcf","unit":"USD","higher_better":true}],
        "decisions":[], "releases":[], "models":["a","b","c"],
        "combinations":[
            {"name":"ab","spec":{"models":["a","b"],"method":"equal","window":2}},
            {"name":"ac","spec":{"models":["c","a"],"method":"inverse_mse","window":2}}
        ]
    }))
    .unwrap();
    spec.policy = policy;
    for period in 1..=7 {
        let end = period * 90;
        for offset in [-8, -2, 1] {
            if period == 7 && offset != -2 {
                continue;
            }
            spec.decisions.push(Decision {
                id: format!("q{period}-{offset}"),
                origin: period,
                period_end: end,
                decision: end + offset,
                cutoff: end + offset - 1,
                slot: "review".into(),
                previous_cutoff: None,
                horizons: vec![0],
            });
        }
        for issuer in &spec.issuers {
            for delay in [2, 20, 89] {
                spec.releases.push(Release {
                    id: format!("{issuer}-{period}-{delay}"),
                    entity: issuer.clone(),
                    name: "fcf".into(),
                    period,
                    period_end: end,
                    // Quarter five is still unpublished at the final decision.
                    available: end + delay + if period == 5 { 200 } else { 0 },
                    value: f64::from(period * 10 + delay),
                });
            }
            for lag in [12, 4] {
                for (model, bias) in [("a", 1), ("b", 5), ("c", 8)] {
                    spec.guidance.push(Guidance {
                        id: format!("{issuer}-{period}-{model}-{lag}"),
                        entity: issuer.clone(),
                        name: "fcf".into(),
                        period,
                        model: model.into(),
                        available: end - lag,
                        value: f64::from(period * 10 + lag + bias),
                    });
                }
            }
        }
    }
    spec
}

// Exhaustive reference for this fixture. Filter by period, then prefer the
// newest complete candidate in that period, independently for each blend.
fn check_history(spec: &QuarterlyForecastSpec, current: &ForecastSchedule, fit: &CombinationFit) {
    let mut included = Vec::new();
    let mut excluded = Vec::new();
    let mut sums = [0.0; 2];
    for period in (1..current.period).rev() {
        let mut candidates: Vec<_> = spec
            .archive
            .iter()
            .filter(|a| {
                let old = &a.schedule;
                old.period == period
                    && old.issuer == current.issuer
                    && old.slot == current.slot
                    && old.decision <= old.period_end
                    && old.decision <= current.cutoff
            })
            .collect();
        candidates.sort_by_key(|a| (a.schedule.decision, a.schedule.cutoff));
        let newest = candidates.last().unwrap().schedule.decision;
        let complete = candidates.iter().rev().find_map(|a| {
            let values: Option<Vec<_>> = fit
                .models
                .iter()
                .map(|m| a.forecasts.iter().find(|f| f.model == *m)?.value)
                .collect();
            Some((a.schedule.decision, values?))
        });
        let mut actuals: Vec<_> = spec
            .releases
            .iter()
            .filter(|r| {
                r.entity == current.issuer && r.period == period && r.available <= current.cutoff
            })
            .collect();
        actuals.sort_by_key(|r| r.available);
        let actual = match spec.policy {
            ReleasePolicy::First => actuals.first(),
            ReleasePolicy::Latest => actuals.last(),
        };
        match (complete, actual) {
            (Some((day, values)), Some(release)) if included.len() < 2 => {
                included.push(day);
                for (sum, value) in sums.iter_mut().zip(values) {
                    *sum += (value - release.value).powi(2);
                }
            }
            (Some((day, _)), _) => excluded.push(day),
            _ => excluded.push(newest),
        }
    }
    included.reverse();
    excluded.reverse();
    assert_eq!(fit.decisions, included);
    assert_eq!(fit.excluded, excluded);
    assert_eq!(fit.mse.len(), sums.len());
    for (sum, mse) in sums.iter().zip(&fit.mse) {
        assert!((sum / 2.0 - mse).abs() < 1e-10);
    }
}

#[test]
fn blended_replay_matches_reordered_archives_and_exhaustive_selection() {
    for policy in [ReleasePolicy::First, ReleasePolicy::Latest] {
        let mut spec = book(policy);
        let full = forecast(&spec).unwrap();
        spec.issuers.truncate(1);
        spec.decisions
            .retain(|d| d.origin == 7 && d.decision == 628);
        spec.archive = full
            .schedule
            .iter()
            .filter(|s| s.period < 7)
            .map(|s| {
                let forecasts = full
                    .rows
                    .iter()
                    .rev()
                    .filter(|r| r.point.schedule_id == s.id)
                    .map(|r| r.point.clone())
                    .collect();
                ArchivedForecast {
                    schedule: s.clone(),
                    forecasts,
                }
            })
            .collect();
        spec.archive.reverse();
        spec.releases.reverse();
        let single = forecast(&spec).unwrap();
        let expected: Vec<_> = full
            .rows
            .iter()
            .filter(|r| r.issuer == "borrower" && r.decision == 628)
            .cloned()
            .collect();
        assert_eq!(single.rows, expected);

        // Lose b in the most recent update of Q4, but retain c. The two
        // combinations must select different Q4 decisions. Also leave one
        // wholly incomplete period to verify the exclusion record.
        for entry in &mut spec.archive {
            let s = &entry.schedule;
            if s.period == 4 && s.decision == 358 {
                entry.forecasts.retain(|p| p.model != "b");
            }
            if s.period == 2 {
                entry.forecasts.retain(|p| p.model != "a");
            }
        }
        let updated = forecast(&spec).unwrap();
        let fits: Vec<_> = updated
            .rows
            .iter()
            .filter_map(|r| r.combination.as_ref())
            .collect();
        assert_eq!(fits.len(), 2);
        assert_eq!(fits[0].decisions, [352, 538]);
        assert_eq!(fits[1].decisions, [358, 538]);
        for fit in fits {
            check_history(&spec, &updated.schedule[0], fit);
        }
        spec.archive.rotate_left(7);
        assert_eq!(forecast(&spec).unwrap().rows, updated.rows);
        spec.archive.push(spec.archive[0].clone());
        assert!(forecast(&spec).is_err());
    }
}
