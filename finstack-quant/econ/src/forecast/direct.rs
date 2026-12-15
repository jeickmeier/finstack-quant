//! Direct quantiles using historical snapshots at the same distance from fiscal
//! close. When the cutoff equals the previous quarter's first publication of
//! this issuer's target, use each historical previous filing for the cutoff.
//! Both rules preserve the delay from cutoff to decision independently of
//! the name of the slot. The current lag of each predictor is held fixed.

use crate::{
    QuantileFit, check_workspace,
    forecast::simulation::{Summary, direct_quantiles},
    forecast::validation::{TrainingDate, eligible_slot},
    forecast::{Decision, FiscalPeriod, QuarterlyForecastSpec, Release, Target},
};
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Why a historical origin was left out of one direct forecast fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum DirectExclusion {
    /// The target period or a reconstructed day was outside the supported integer range.
    OutOfRange,
    /// No label was available by the fitting cutoff.
    MissingLabel,
    /// A filing-aligned decision had no preceding filing to anchor its cutoff.
    MissingFiling,
    /// The reconstructed decision fell outside its fiscal slot or was not historical.
    InvalidSlot,
    /// The outcome had already been disclosed by the reconstructed decision.
    Published,
    /// A required lag was outside the window or unavailable at the historical cutoff.
    MissingPredictor,
}

/// Original release evidence for a direct quantile fit.
///
/// Training columns follow retained origins in chronological order. Source
/// positions are zero-based indices into this fit's `release_ids`, so moving
/// releases in the input archive does not change the evidence.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DirectEvidence {
    /// Distinct stable quarterly release IDs in first-use order.
    pub release_ids: Vec<String>,
    /// Current feature positions in fitted term order, excluding the intercept.
    pub current: Vec<usize>,
    /// Filing setting the current cutoff, absent for calendar-offset alignment.
    pub current_filing: Option<usize>,
    /// Original zero-based calendar indices retained for estimation and bootstrap groups.
    pub calendar_rows: Vec<usize>,
    /// Fiscal ordinals of retained training origins.
    pub origins: Vec<i32>,
    /// Inclusive historical information cutoffs in days since 1970-01-01.
    pub cutoffs: Vec<i32>,
    /// Reconstructed decision days since 1970-01-01.
    pub decisions: Vec<i32>,
    /// Historical feature positions by row, in term order excluding the intercept.
    pub features: Vec<Vec<usize>>,
    /// Label positions selected at the current fitting cutoff, one per retained origin.
    pub labels: Vec<usize>,
    /// Historical filing positions setting the cutoffs, absent for calendar-offset alignment.
    pub filings: Option<Vec<usize>>,
    /// Reason by original calendar index, null for retained and current or future origins.
    pub exclusions: Vec<Option<DirectExclusion>>,
}

// Keep the original vintages. Selecting one revision at today's cutoff would
// expose earlier origins to information unavailable on their decision dates.
#[derive(Default)]
struct Series<'a> {
    vintages: BTreeMap<(i32, i32), &'a Release>,
}

impl<'a> Series<'a> {
    fn at(&self, period: i32, cutoff: i32) -> Option<&'a Release> {
        self.vintages
            .range((period, i32::MIN)..=(period, cutoff))
            .next_back()
            .map(|(_, &row)| row)
    }

    fn previous_filing(&self, origin: i32) -> Option<&'a Release> {
        let period = origin.checked_sub(1)?;
        self.vintages
            .range((period, i32::MIN)..=(period, i32::MAX))
            .next()
            .map(|(_, &row)| row)
    }
}

struct Feature<'a> {
    series: Series<'a>,
    lag: i32,
}

struct Sample {
    names: Vec<String>,
    current: Vec<f64>,
    x: Vec<f64>,
    y: Vec<f64>,
    evidence: DirectEvidence,
}

fn historical_day(day: i32, end: i32, historical_end: i32) -> Option<i32> {
    i32::try_from(i64::from(historical_end) + i64::from(day) - i64::from(end)).ok()
}

struct TrainingRow<'a> {
    label: &'a Release,
    predictors: Vec<&'a Release>,
    filing: Option<&'a Release>,
    cutoff: i32,
    day: i32,
}

fn training_row<'a>(
    features: &[Feature<'a>],
    decision: &Decision,
    period: &FiscalPeriod,
    previous_end: Option<i32>,
    horizon: u32,
    start: i32,
    filing_day: bool,
) -> std::result::Result<TrainingRow<'a>, DirectExclusion> {
    let origin = period.period;
    let outcome = &features[0].series;
    let label = origin
        .checked_add_unsigned(horizon)
        .ok_or(DirectExclusion::OutOfRange)?;
    let response = outcome
        .at(label, decision.cutoff)
        .ok_or(DirectExclusion::MissingLabel)?;
    let anchor = outcome.previous_filing(origin);
    let cutoff = if filing_day {
        anchor.ok_or(DirectExclusion::MissingFiling)?.available
    } else {
        historical_day(decision.cutoff, decision.period_end, period.period_end)
            .ok_or(DirectExclusion::OutOfRange)?
    };
    let day = historical_day(decision.decision, decision.cutoff, cutoff)
        .ok_or(DirectExclusion::OutOfRange)?;
    if cutoff >= decision.cutoff
        || !eligible_slot(cutoff, day, previous_end, period.period_end, horizon > 0)
    {
        return Err(DirectExclusion::InvalidSlot);
    }
    if outcome.at(label, day).is_some() {
        return Err(DirectExclusion::Published);
    }
    let row: Vec<_> = features
        .iter()
        .map(|feature| {
            origin
                .checked_sub(feature.lag)
                .filter(|&p| p >= start)
                .and_then(|p| feature.series.at(p, cutoff))
                .ok_or(DirectExclusion::MissingPredictor)
        })
        .collect::<std::result::Result<_, _>>()?;
    Ok(TrainingRow {
        label: response,
        predictors: row,
        filing: anchor,
        cutoff,
        day,
    })
}

fn sample<'a>(
    spec: &'a QuarterlyForecastSpec,
    decision: &Decision,
    issuer: &str,
    target: &Target,
    horizon: u32,
    calendar: &[TrainingDate],
) -> Result<Sample> {
    let is_macro = |name: &str| spec.drivers.iter().any(|driver| driver.name == name);
    let drivers: Vec<&str> = match &target.dynamics {
        Some(dynamics) => dynamics.names.iter().map(String::as_str).collect(),
        None => spec
            .drivers
            .iter()
            .map(|driver| driver.name.as_str())
            .collect(),
    };
    let width = drivers.len() + 1;
    check_workspace(
        spec.calendar
            .len()
            .saturating_mul(width.saturating_add(10))
            .saturating_add(spec.releases.len().saturating_mul(8)),
    )?;
    let mut columns = vec![(issuer, target.name.as_str())];
    columns.extend(
        drivers
            .into_iter()
            .map(|name| (if is_macro(name) { "macro" } else { issuer }, name)),
    );
    let mut archives: BTreeMap<_, Series<'_>> = columns
        .iter()
        .copied()
        .map(|key| (key, Series::default()))
        .collect();
    for row in &spec.releases {
        if row.available <= decision.cutoff
            && let Some(series) = archives.get_mut(&(row.entity.as_str(), row.name.as_str()))
            && series
                .vintages
                .insert((row.period, row.available), row)
                .is_some()
        {
            return Err(Error::Validation(
                "Ambiguous direct forecast release".into(),
            ));
        }
    }

    let mut evidence = DirectEvidence {
        exclusions: vec![None; spec.calendar.len()],
        ..Default::default()
    };
    // A label can subsequently be a lag or filing anchor. Store its ID once.
    let mut positions = BTreeMap::new();
    let mut position = |row: &'a Release| {
        let id = &row.id;
        *positions.entry(id.as_str()).or_insert_with(|| {
            evidence.release_ids.push(id.clone());
            evidence.release_ids.len() - 1
        })
    };
    let mut names = Vec::with_capacity(width);
    let mut current = Vec::with_capacity(width);
    let mut features = Vec::with_capacity(width);
    for (entity, name) in columns {
        let series = archives
            .remove(&(entity, name))
            .ok_or_else(|| Error::Validation(format!("Duplicate direct predictor {name}")))?;
        // Match the lag actually available today. An early-quarter decision
        // can precede the previous filing. Reuse that exact lag throughout
        // training rather than substituting older observations for missing rows.
        let limit = if entity == "macro" {
            decision.origin
        } else {
            decision
                .origin
                .checked_sub(1)
                .ok_or_else(|| Error::Validation("No preceding fiscal quarter".into()))?
        };
        let (_, latest) = series
            .vintages
            .range(..=(limit, decision.cutoff))
            .next_back()
            .ok_or_else(|| {
                Error::Validation(format!("No visible direct predictor {entity}/{name}"))
            })?;
        let lag = decision
            .origin
            .checked_sub(latest.period)
            .ok_or_else(|| Error::Validation("Direct forecast lag is out of range".into()))?;
        names.push(format!("{name}[origin-{lag}]"));
        current.push(latest.value);
        evidence.current.push(position(latest));
        features.push(Feature { series, lag });
    }

    let outcome = &features[0].series;
    // A review whose cutoff is the previous quarter's first publication
    // has an event time. An unusually early filing must not make otherwise
    // comparable historical releases disappear from the training sample.
    evidence.current_filing = outcome
        .previous_filing(decision.origin)
        .filter(|r| r.available == decision.cutoff)
        .map(&mut position);
    evidence.filings = evidence.current_filing.map(|_| Vec::new());
    let start = spec.window.map_or(i32::MIN, |length| {
        decision
            .origin
            .saturating_sub_unsigned(u32::try_from(length).unwrap_or(u32::MAX))
    });
    let mut x = Vec::new();
    let mut y = Vec::new();
    for &TrainingDate {
        index,
        previous_end,
    } in calendar
    {
        let period = &spec.calendar[index];
        if period.period >= decision.origin {
            break;
        }
        let row = match training_row(
            &features,
            decision,
            period,
            previous_end,
            horizon,
            start,
            evidence.filings.is_some(),
        ) {
            Ok(row) => row,
            Err(reason) => {
                evidence.exclusions[index] = Some(reason);
                continue;
            }
        };
        x.extend(row.predictors.iter().map(|r| r.value));
        y.push(row.label.value);
        evidence.calendar_rows.push(index);
        evidence.origins.push(period.period);
        evidence.cutoffs.push(row.cutoff);
        evidence.decisions.push(row.day);
        evidence
            .features
            .push(row.predictors.into_iter().map(&mut position).collect());
        evidence.labels.push(position(row.label));
        if let (Some(filings), Some(filing)) = (&mut evidence.filings, row.filing) {
            filings.push(position(filing));
        }
    }
    Ok(Sample {
        names,
        current,
        x,
        y,
        evidence,
    })
}

/// Estimate one issuer's conditional quantiles directly for the requested
/// fiscal horizon. Bootstrap group codes follow the original fiscal calendar,
/// including rows that later drop out of the complete matched sample.
pub(super) fn direct(
    spec: &QuarterlyForecastSpec,
    decision: &Decision,
    issuer: &str,
    target: &Target,
    horizon: u32,
    calendar: &[TrainingDate],
) -> Result<(QuantileFit, Summary, DirectEvidence)> {
    let data = sample(spec, decision, issuer, target, horizon, calendar)?;
    if data.y.len() <= data.names.len() + 1 {
        return Err(Error::Validation(
            "Insufficient matured observations for direct quantile regression".into(),
        ));
    }
    let mut bootstrap = spec.bootstrap.clone();
    if let Some(ids) = bootstrap.as_mut().and_then(|opts| opts.clusters.as_mut()) {
        *ids = data
            .evidence
            .calendar_rows
            .iter()
            .map(|&i| ids[i])
            .collect();
    }
    let (fit, distribution) =
        direct_quantiles(&data.x, &data.y, &data.names, &data.current, bootstrap)?;
    Ok((fit, distribution, data.evidence))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BootstrapSpec, forecast::validation::validate};
    use serde_json::json;

    fn end(period: i32) -> i32 {
        100 + period * 90
    }

    fn fixture() -> QuarterlyForecastSpec {
        let mut spec: QuarterlyForecastSpec = serde_json::from_value(json!({
            "issuers": ["A"], "models": ["quantile"],
            "decisions": [{
                "id": "close", "origin": 16, "period_end": end(16), "slot": "close",
                "cutoff": end(16)-1, "decision": end(16), "horizons": [0,1,2,4]
            }],
            "targets": [{"name":"fcf", "unit":"USD", "higher_better": true}],
            "drivers": [{"name": "activity", "unit": "index"}], "releases": []
        }))
        .unwrap();
        for period in 0..=20 {
            spec.calendar.push(FiscalPeriod {
                period,
                period_end: end(period),
            });
            for (entity, name, delay, value) in [
                ("A", "fcf", 25, f64::from((13 * period + 3) % 23)),
                ("macro", "activity", 5, f64::from(period * period)),
            ] {
                spec.releases.push(Release {
                    id: format!("{name}-{period}"),
                    name: name.into(),
                    entity: entity.into(),
                    period,
                    period_end: end(period),
                    available: end(period) + delay,
                    value,
                });
            }
        }
        spec
    }

    fn revision(
        spec: &mut QuarterlyForecastSpec,
        name: &str,
        period: i32,
        available: i32,
        value: f64,
    ) {
        let original = spec
            .releases
            .iter()
            .find(|r| r.name == name && r.period == period)
            .unwrap();
        spec.releases.push(Release {
            id: format!("{name}-{period}-{available}"),
            available,
            value,
            ..original.clone()
        });
    }

    fn training(spec: &QuarterlyForecastSpec, horizon: u32) -> Sample {
        sample(
            spec,
            &spec.decisions[0],
            "A",
            &spec.targets[0],
            horizon,
            &validate(spec).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn each_slot_freezes_predictors_but_uses_matured_labels_at_the_fit_cutoff() {
        let mut spec = fixture();
        let first = training(&spec, 1);
        assert_eq!(first.evidence.calendar_rows, (1..=14).collect::<Vec<_>>());
        assert_eq!(first.current, [14., 225.]);
        assert_eq!(first.x[..4], [3., 0., 16., 1.]);
        assert_eq!(first.y[..2], [6., 19.]);
        // The historical lag at origin 2 cannot see the later revision.
        revision(&mut spec, "activity", 1, end(2), 400.);
        // The period 3 response changed after it entered the origin 4
        // features but while it remained a training label for origin 2.
        revision(&mut spec, "fcf", 3, end(5), -100.);
        revision(&mut spec, "fcf", 15, end(16), 777.);
        spec.releases.reverse();
        let revised = training(&spec, 1);
        assert_eq!(first.x, revised.x);
        assert_eq!(first.current, revised.current);
        let mut expected = first.y;
        expected[1] = -100.;
        assert_eq!(revised.y, expected);
        assert_eq!(
            training(&spec, 4).evidence.calendar_rows,
            (1..=11).collect::<Vec<_>>()
        );
    }

    #[test]
    fn filing_day_reviews_align_to_each_historical_first_publication() {
        let mut spec = fixture();
        // Today's review follows a filing three days earlier than usual.
        // Forecast from the previous filing date in each historical quarter.
        let d = &mut spec.decisions[0];
        d.slot = "filing".into();
        d.cutoff = end(15) + 22;
        d.decision = d.cutoff + 1;
        revision(&mut spec, "fcf", 15, end(15) + 22, 14.);
        revision(&mut spec, "activity", 1, end(1) + 25, 4.);
        revision(&mut spec, "activity", 1, end(1) + 26, 400.);
        let sample = training(&spec, 0);
        assert_eq!(sample.evidence.calendar_rows, (1..=15).collect::<Vec<_>>());
        assert_eq!(sample.x[..4], [3., 0., 16., 4.]);
        assert_eq!(sample.current, [14., 225.]);
        let evidence = sample.evidence;
        assert_eq!(
            evidence.release_ids[evidence.current_filing.unwrap()],
            "fcf-15-1472"
        );
        assert_eq!(evidence.release_ids[evidence.filings.unwrap()[1]], "fcf-1");
        assert_eq!(evidence.cutoffs[1], end(1) + 25);
        assert_eq!(evidence.decisions[1], end(1) + 26);
    }

    #[test]
    fn reconstructed_days_respect_close_and_checked_calendar_arithmetic() {
        let mut spec = fixture();
        let d = &mut spec.decisions[0];
        d.cutoff = end(15) + 25;
        d.decision = d.cutoff + 2;
        let filing = spec.releases.iter().position(|r| r.id == "fcf-5").unwrap();
        spec.releases[filing].available = end(6) - 2;
        let on_time = training(&spec, 1).evidence;
        let row = on_time.origins.iter().position(|&o| o == 6).unwrap();
        assert_eq!(on_time.decisions[row], end(6));
        spec.releases[filing].available += 1;
        assert_eq!(
            training(&spec, 1).evidence.exclusions[6],
            Some(DirectExclusion::InvalidSlot)
        );
        // This same day is valid for a pre-publication nowcast.
        assert!(training(&spec, 0).evidence.calendar_rows.contains(&6));
        assert!(!eligible_slot(9, 9, None, 10, true));
        assert!(!eligible_slot(8, 9, Some(9), 10, true));
        assert_eq!(historical_day(i32::MAX, i32::MIN, i32::MAX), None);
        spec.releases[filing].available = i32::MAX;
        assert_eq!(
            training(&spec, 1).evidence.exclusions[6],
            Some(DirectExclusion::MissingFiling)
        );
    }

    #[test]
    fn gaps_are_omissions_and_post_close_slots_exclude_published_labels() {
        let mut spec = fixture();
        spec.releases
            .retain(|r| r.name != "activity" || r.period != 4);
        let before = training(&spec, 0);
        assert_eq!(before.evidence.calendar_rows.len(), 14);
        assert!(!before.evidence.calendar_rows.contains(&5));
        assert_eq!(
            before.evidence.exclusions[5],
            Some(DirectExclusion::MissingPredictor)
        );
        let d = &mut spec.decisions[0];
        d.cutoff = end(16) + 10;
        d.decision = end(16) + 11;
        d.slot = "post_close".into();
        d.horizons = vec![0];
        revision(&mut spec, "fcf", 7, end(7) + 11, 100.);
        let after = training(&spec, 0);
        assert_eq!(after.names, ["fcf[origin-1]", "activity[origin-0]"]);
        assert_eq!(after.current, [14., 256.]);
        assert!(after.evidence.calendar_rows.contains(&5));
        assert!(!after.evidence.calendar_rows.contains(&4));
        assert!(!after.evidence.calendar_rows.contains(&7));
        assert_eq!(
            after.evidence.exclusions[7],
            Some(DirectExclusion::Published)
        );
        assert_eq!(after.evidence.calendar_rows.len(), 13);
    }

    #[test]
    fn sparse_calendar_respects_prior_close_even_before_the_filing_arrives() {
        let mut spec = fixture();
        spec.drivers.clear();
        spec.calendar.retain(|q| q.period != 5);
        let d = &mut spec.decisions[0];
        d.cutoff = end(15) + 10;
        d.decision = d.cutoff + 1;
        // The historical quarter is shorter. Applying the same offset
        // would make its reconstructed decision land on the prior close.
        for r in spec.releases.iter_mut().filter(|r| r.period == 5) {
            r.period_end = end(5) + 11;
            r.available = i32::MAX;
        }
        let sample = training(&spec, 1);
        assert_eq!(
            sample.evidence.exclusions[5],
            Some(DirectExclusion::InvalidSlot)
        );
    }

    #[test]
    fn quantiles_use_direct_horizon_labels_and_realign_bootstrap_groups() {
        let mut spec = fixture();
        spec.calendar.reverse();
        let run = |input: &QuarterlyForecastSpec| {
            direct(
                input,
                &input.decisions[0],
                "A",
                &input.targets[0],
                1,
                &validate(input)?,
            )
        };
        let (base, distribution, _) = run(&spec).unwrap();
        assert_eq!(base.quantiles, [0.1, 0.5, 0.9]);
        assert_eq!(base.n_obs, 14);
        assert!(distribution.p50.is_some());
        spec.bootstrap = Some(BootstrapSpec {
            seed: 97,
            replications: 8,
            level: 0.95,
            clusters: Some(spec.calendar.iter().map(|p| p.period / 4).collect()),
        });
        let (grouped, predicted, _) = run(&spec).unwrap();
        assert_eq!(base.coefficients, grouped.coefficients);
        assert_eq!(distribution, predicted);
        assert_eq!(grouped.uncertainty.unwrap().cluster_count, Some(4));
        spec.bootstrap.as_mut().unwrap().clusters = Some(vec![1]);
        assert!(run(&spec).is_err());
        spec.bootstrap.as_mut().unwrap().clusters = None;
        let (independent, _, _) = run(&spec).unwrap();
        assert_eq!(independent.uncertainty.unwrap().cluster_count, None);
        spec.window = Some(3);
        assert!(run(&spec).is_err());
    }
}
