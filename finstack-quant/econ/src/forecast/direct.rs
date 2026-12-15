//! Direct quantiles using historical snapshots at the same distance from fiscal
//! close. When the cutoff equals the previous quarter's first publication of
//! this issuer's target, use each historical previous filing for the cutoff.
//! Both rules preserve the delay from cutoff to decision independently of
//! the name of the slot. The current lag of each predictor is held fixed.

use crate::{
    QuantileFit, check_workspace,
    forecast::simulation::{PredictiveDistribution, direct_quantiles},
    forecast::{Decision, QuarterlyForecastSpec, Release, Target},
};
use finstack_quant_core::{Error, Result};
use std::collections::BTreeMap;

// Keep the original vintages. Selecting one revision at today's cutoff would
// expose earlier origins to information unavailable on their decision dates.
#[derive(Default)]
struct Series<'a> {
    vintages: BTreeMap<(i32, i32), &'a Release>,
}

impl Series<'_> {
    fn at(&self, period: i32, cutoff: i32) -> Option<f64> {
        self.vintages
            .range((period, i32::MIN)..=(period, cutoff))
            .next_back()
            .map(|(_, row)| row.value)
    }

    fn previous_filing(&self, origin: i32) -> Option<i32> {
        let period = origin.checked_sub(1)?;
        self.vintages
            .range((period, i32::MIN)..=(period, i32::MAX))
            .next()
            .map(|(_, row)| row.available)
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
    calendar_rows: Vec<usize>,
}

fn historical_day(day: i32, end: i32, historical_end: i32) -> Result<i32> {
    i32::try_from(i64::from(historical_end) + i64::from(day) - i64::from(end))
        .map_err(|_| Error::Validation("Historical direct forecast day is out of range".into()))
}

fn sample(
    spec: &QuarterlyForecastSpec,
    decision: &Decision,
    issuer: &str,
    target: &Target,
    horizon: u32,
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

    let mut data = Sample {
        names: Vec::with_capacity(width),
        current: Vec::with_capacity(width),
        x: Vec::new(),
        y: Vec::new(),
        calendar_rows: Vec::new(),
    };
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
        data.names.push(format!("{name}[origin-{lag}]"));
        data.current.push(latest.value);
        features.push(Feature { series, lag });
    }

    let outcome = &features[0].series;
    // A review whose cutoff is the previous quarter's first publication
    // has an event time. An unusually early filing must not make otherwise
    // comparable historical releases disappear from the training sample.
    let filing_day = outcome.previous_filing(decision.origin) == Some(decision.cutoff);
    let mut calendar: Vec<_> = spec
        .calendar
        .iter()
        .enumerate()
        .filter(|(_, period)| period.period < decision.origin)
        .collect();
    calendar.sort_unstable_by_key(|(_, period)| period.period);
    let start = spec.window.map_or(i32::MIN, |length| {
        decision
            .origin
            .saturating_sub_unsigned(u32::try_from(length).unwrap_or(u32::MAX))
    });
    for (index, period) in calendar {
        let origin = period.period;
        let Some(label) = origin.checked_add_unsigned(horizon) else {
            continue;
        };
        let Some(y) = outcome.at(label, decision.cutoff) else {
            continue;
        };
        let cutoff = if filing_day {
            let Some(date) = outcome.previous_filing(origin) else {
                continue;
            };
            date
        } else {
            historical_day(decision.cutoff, decision.period_end, period.period_end)?
        };
        let day = historical_day(decision.decision, decision.cutoff, cutoff)?;
        if cutoff >= decision.cutoff || outcome.at(label, day).is_some() {
            continue;
        }
        let offset = data.x.len();
        for feature in &features {
            let Some(value) = origin
                .checked_sub(feature.lag)
                .filter(|&p| p >= start)
                .and_then(|p| feature.series.at(p, cutoff))
            else {
                break;
            };
            data.x.push(value);
        }
        if data.x.len() != offset + width {
            data.x.truncate(offset);
            continue;
        }
        data.y.push(y);
        data.calendar_rows.push(index);
    }
    Ok(data)
}

/// Estimate one issuer's conditional quantiles directly for the requested
/// fiscal horizon. Bootstrap group codes follow the original fiscal calendar,
/// including rows that later drop out of the complete matched sample.
pub(crate) fn direct(
    spec: &QuarterlyForecastSpec,
    decision: &Decision,
    issuer: &str,
    target: &Target,
    horizon: u32,
) -> Result<(QuantileFit, PredictiveDistribution)> {
    let data = sample(spec, decision, issuer, target, horizon)?;
    if data.y.len() <= data.names.len() + 1 {
        return Err(Error::Validation(
            "Insufficient matured observations for direct quantile regression".into(),
        ));
    }
    let mut bootstrap = spec.bootstrap.clone();
    if let Some(ids) = bootstrap.as_mut().and_then(|opts| opts.clusters.as_mut()) {
        if ids.len() != spec.calendar.len() {
            return Err(Error::Validation(
                "Direct forecast bootstrap needs one cluster code per fiscal calendar row".into(),
            ));
        }
        *ids = data.calendar_rows.iter().map(|&i| ids[i]).collect();
    }
    direct_quantiles(&data.x, &data.y, &data.names, &data.current, bootstrap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BootstrapSpec, forecast::FiscalPeriod};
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
        for period in 0..=18 {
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
        sample(spec, &spec.decisions[0], "A", &spec.targets[0], horizon).unwrap()
    }

    #[test]
    fn each_slot_freezes_predictors_but_uses_matured_labels_at_the_fit_cutoff() {
        let mut spec = fixture();
        let first = training(&spec, 1);
        assert_eq!(first.calendar_rows, (1..=14).collect::<Vec<_>>());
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
            training(&spec, 4).calendar_rows,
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
        assert_eq!(sample.calendar_rows, (1..=15).collect::<Vec<_>>());
        assert_eq!(sample.x[..4], [3., 0., 16., 4.]);
        assert_eq!(sample.current, [14., 225.]);
    }

    #[test]
    fn gaps_are_omissions_and_post_close_slots_exclude_published_labels() {
        let mut spec = fixture();
        spec.releases
            .retain(|r| r.name != "activity" || r.period != 4);
        let before = training(&spec, 0);
        assert_eq!(before.calendar_rows.len(), 14);
        assert!(!before.calendar_rows.contains(&5));
        let d = &mut spec.decisions[0];
        d.cutoff = end(16) + 10;
        d.decision = end(16) + 11;
        d.slot = "post_close".into();
        revision(&mut spec, "fcf", 7, end(7) + 11, 100.);
        let after = training(&spec, 0);
        assert_eq!(after.names, ["fcf[origin-1]", "activity[origin-0]"]);
        assert_eq!(after.current, [14., 256.]);
        assert!(after.calendar_rows.contains(&5));
        assert!(!after.calendar_rows.contains(&4));
        assert!(!after.calendar_rows.contains(&7));
        assert_eq!(after.calendar_rows.len(), 13);
    }

    #[test]
    fn quantiles_use_direct_horizon_labels_and_realign_bootstrap_groups() {
        let mut spec = fixture();
        spec.calendar.reverse();
        let run = |input: &QuarterlyForecastSpec| {
            direct(input, &input.decisions[0], "A", &input.targets[0], 1)
        };
        let (base, distribution) = run(&spec).unwrap();
        assert_eq!(base.quantiles, [0.1, 0.5, 0.9]);
        assert_eq!(base.n_obs, 14);
        assert!(distribution.p50.is_some());
        spec.bootstrap = Some(BootstrapSpec {
            seed: 97,
            replications: 8,
            level: 0.95,
            clusters: Some(spec.calendar.iter().map(|p| p.period / 4).collect()),
        });
        let (grouped, predicted) = run(&spec).unwrap();
        assert_eq!(base.coefficients, grouped.coefficients);
        assert_eq!(distribution, predicted);
        assert_eq!(grouped.uncertainty.unwrap().cluster_count, Some(4));
        spec.bootstrap.as_mut().unwrap().clusters = Some(vec![1]);
        assert!(run(&spec).is_err());
        spec.bootstrap.as_mut().unwrap().clusters = None;
        let (independent, _) = run(&spec).unwrap();
        assert_eq!(independent.uncertainty.unwrap().cluster_count, None);
        spec.window = Some(3);
        assert!(run(&spec).is_err());
    }
}
