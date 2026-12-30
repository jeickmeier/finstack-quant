//! Freeze Juniper cash flow forecasts at each investment review.
//!
//! The latest visible publication determines both issuer membership and
//! the usable quarter history. Complete macro rows feed a conditional VAR.
//! An [ECB bridge equation](https://www.ecb.europa.eu/pub/pdf/scpwps/ecbwp949.pdf)
//! supplies initial moments when the latest quarter is still unpublished.
//! Scoring receives actual release records separately from the forecasts.

use super::{BTreeMap, Result, Trace, econ};
use finstack_quant_core::Error;
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeSet;

/// Preserve a missing optional fit as an absent estimate. An internal engine
/// failure must stop the replay even for a model used only as a comparator.
fn optional_estimate<T>(result: finstack_quant_core::Result<T>) -> Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(err @ Error::Internal(_)) => Err(err.into()),
        Err(_) => Ok(None),
    }
}

/// A review of an origin fiscal quarter. Calendar dates and publication
/// cutoffs use whole days from 1970-01-01. The cutoff day is included.
#[derive(Clone, Deserialize)]
pub(super) struct Decision {
    pub id: String,
    pub origin: i32,
    pub period_end: i32,
    pub decision: i32,
    pub cutoff: i32,
    #[serde(default)]
    pub previous_cutoff: Option<i32>,
    pub slot: String,
}

/// Issuer classification as published on a particular day. A later inactive
/// record removes an issuer from the active comparison group.
#[derive(Clone, Deserialize)]
pub(super) struct Membership {
    pub entity: String,
    pub available: i32,
    pub sector: String,
    pub comparable: String,
    pub active: bool,
    #[serde(default)]
    pub holdout: bool,
}

/// A macro series label in the order shared by the bridge and VAR.
#[derive(Clone, Deserialize)]
pub(super) struct Driver {
    pub name: String,
}

/// Outcome label and unit with issuer dynamics and panel interactions.
#[derive(Clone, Deserialize)]
pub(super) struct Target {
    pub name: String,
    pub unit: String,
    pub dynamics: econ::ArdlSpec,
    #[serde(default)]
    pub interactions: Vec<String>,
}

/// Dated monthly inputs and minimum history and error counts for the nowcast.
#[derive(Clone, Deserialize)]
pub(super) struct Bridge {
    pub monthly: Vec<econ::MonthlyRelease>,
    pub rules: Vec<econ::BridgeRule>,
    pub min_history: usize,
    pub min_errors: usize,
}

/// Complete synthetic input panel, including releases after the review.
/// Each decision applies its own publication cutoff.
#[derive(Clone, Deserialize)]
pub(super) struct StudyArchive {
    pub calendar: Vec<econ::FiscalPeriod>,
    pub decisions: Vec<Decision>,
    pub drivers: Vec<Driver>,
    pub targets: Vec<Target>,
    pub issuers: Vec<String>,
    pub releases: Vec<econ::Release>,
    pub membership: Vec<Membership>,
    pub nowcast: Bridge,
    pub scenarios: Vec<econ::Scenario>,
    pub max_lags: usize,
}

/// One model attempt. The horizon offsets the origin in quarters, while
/// the forecast's steps count from the filing used as its base.
#[derive(Clone)]
pub(super) struct ForecastRow {
    pub issuer: String,
    pub scenario: String,
    pub horizon: u32,
    pub period: i32,
    pub point: econ::ForecastPoint,
}

/// Frozen attempts and their target keys, with outcome and base releases
/// attached for later evaluation against the chosen scoring vintage.
pub(super) struct ForecastRun {
    pub rows: Vec<ForecastRow>,
    pub schedule: Vec<econ::ForecastSchedule>,
    pub actuals: Vec<econ::ForecastActual>,
}

/// Estimate each model on visible inputs and retain every requested target.
///
/// # Arguments
///
/// * `spec` - Calendar, reviews, driver order, model settings and dated releases.
/// * `issuers` - Entity keys whose forecasts enter the output.
/// * `horizons` - Nonnegative quarter offsets from each decision origin.
/// * `include_scenarios` - Include the archive's restrictions alongside the base path.
/// * `models` - Study keys such as `dynamic`, `seasonal` and `mixed`.
/// * `trace` - Optional record of production calls, extended during replay.
/// * `trace_label` - When supplied, label the nowcast and conditional VAR calls.
///
/// # Returns
///
/// The schedule, model attempts and releases for scoring. Missing estimates
/// carry a reason in the point record.
///
/// # Errors
///
/// Propagates invalid calendar and model inputs, missing common macro history,
/// incomplete bridge moments and failed required fits.
pub(super) fn run(
    spec: &StudyArchive,
    issuers: &[String],
    horizons: &[u32],
    include_scenarios: bool,
    models: &[&str],
    trace: &mut Trace,
    trace_label: Option<&str>,
) -> Result<ForecastRun> {
    let target = spec
        .targets
        .iter()
        .find(|t| t.name == "fcf")
        .ok_or("missing fcf target")?;
    let macro_names: Vec<_> = spec.drivers.iter().map(|d| d.name.clone()).collect();
    let max_horizon = horizons.iter().copied().max().unwrap_or(0);
    let mut rows = Vec::new();
    let mut schedule = Vec::new();
    let mut bases = BTreeSet::new();

    for day in &spec.decisions {
        let mut selected = BTreeMap::<(&str, &str, i32), &econ::Release>::new();
        for r in spec
            .releases
            .iter()
            .filter(|r| r.available <= day.cutoff && r.period <= day.origin)
        {
            let key = (r.entity.as_str(), r.name.as_str(), r.period);
            if selected
                .get(&key)
                .is_none_or(|prev| r.available > prev.available)
            {
                selected.insert(key, r);
            }
        }
        let mut members = BTreeMap::<&str, &Membership>::new();
        for m in spec.membership.iter().filter(|m| m.available <= day.cutoff) {
            if members
                .get(m.entity.as_str())
                .is_none_or(|prev| m.available > prev.available)
            {
                members.insert(m.entity.as_str(), m);
            }
        }
        members.retain(|_, m| m.active);
        let mut calendar_ends: BTreeMap<_, _> = spec
            .calendar
            .iter()
            .map(|p| (p.period, p.period_end))
            .collect();
        calendar_ends.insert(day.origin, day.period_end);

        let first = selected
            .values()
            .map(|r| r.period)
            .min()
            .unwrap_or(day.origin);
        let mut macro_rows = BTreeMap::<i32, Vec<f64>>::new();
        for p in first..=day.origin {
            if let Some(row) = macro_names
                .iter()
                .map(|name| selected.get(&("macro", name.as_str(), p)).map(|r| r.value))
                .collect::<Option<Vec<_>>>()
            {
                macro_rows.insert(p, row);
            }
        }
        let last_macro = *macro_rows
            .last_key_value()
            .ok_or("missing common macro history")?
            .0;
        let end = day.origin + i32::try_from(max_horizon)?;

        let initial = if last_macro < day.origin {
            let nowcast_spec = econ::NowcastSpec {
                entity: "macro".into(),
                targets: macro_names.clone(),
                releases: spec.releases.clone(),
                factor: None,
                monthly: spec.nowcast.monthly.clone(),
                rules: spec.nowcast.rules.clone(),
                calendar: spec.calendar.clone(),
                first: last_macro + 1,
                last: day.origin,
                period_end: day.period_end,
                cutoff: day.cutoff,
                previous_cutoff: day.previous_cutoff,
                window: None,
                min_history: spec.nowcast.min_history,
                min_errors: spec.nowcast.min_errors,
            };
            let bridge = if let Some(label) = trace_label {
                study!(trace, nowcast, label, &nowcast_spec)
            } else {
                econ::nowcast(&nowcast_spec)?
            };
            let mean: Vec<f64> = bridge
                .means
                .iter()
                .map(|v| v.ok_or("incomplete current-quarter bridge"))
                .collect::<std::result::Result<_, _>>()?;
            let covariance = bridge.covariance.ok_or("missing bridge covariance")?;
            Some(econ::InitialMoments { mean, covariance })
        } else {
            None
        };

        let cvar_spec = econ::ConditionalVarSpec {
            names: macro_names.clone(),
            history: macro_rows.iter().map(|(&p, v)| (p, v.clone())).collect(),
            initial,
            current: day.origin,
            end,
            max_lags: spec.max_lags,
            scenarios: if include_scenarios {
                spec.scenarios.clone()
            } else {
                Vec::new()
            },
        };
        let var_fit = if let Some(label) = trace_label {
            study!(trace, conditional_var, label, &cvar_spec)
        } else {
            econ::conditional_var(&cvar_spec)?
        };

        let mixed_fit = if models.contains(&"mixed") {
            let mut obs = Vec::new();
            for (&entity, member) in members.iter().filter(|(_, m)| !m.holdout) {
                for ((_, _, p), record) in selected.range(
                    (entity, target.name.as_str(), first)
                        ..(entity, target.name.as_str(), day.origin),
                ) {
                    if let Some(x) = macro_rows.get(p) {
                        obs.push(econ::MixedObservation {
                            issuer: entity.into(),
                            sector: member.sector.clone(),
                            x: x.clone(),
                            y: record.value,
                        });
                    }
                }
            }
            Some(econ::mixed_effects(&econ::MixedEffectsSpec {
                names: target.dynamics.names.clone(),
                interactions: target.interactions.clone(),
                rows: obs,
            })?)
        } else {
            None
        };

        let periods: Vec<_> = macro_rows.keys().copied().collect();
        let flat_x: Vec<_> = macro_rows.values().flatten().copied().collect();

        let ardl_fits: BTreeMap<_, _> = issuers
            .iter()
            .filter(|_| models.contains(&"dynamic"))
            .map(|issuer| {
                let y: Vec<_> = periods
                    .iter()
                    .map(|p| {
                        selected
                            .get(&(issuer.as_str(), target.name.as_str(), *p))
                            .map(|r| r.value)
                    })
                    .collect();
                let fit = optional_estimate(econ::ardl(&flat_x, &y, &periods, &target.dynamics))?;
                Ok((issuer.as_str(), fit))
            })
            .collect::<Result<_>>()?;

        for path in &var_fit.paths {
            let drivers = econ::splice_drivers(&econ::DriverSpliceSpec {
                names: macro_names.clone(),
                drivers: macro_rows
                    .iter()
                    .filter(|&(&p, _)| p < path.first)
                    .map(|(&p, row)| (p, row.clone()))
                    .collect(),
                path: path.clone(),
                end,
            })?;
            let path_map: BTreeMap<_, _> = drivers.iter().cloned().collect();

            for issuer in issuers {
                let fcf_history: Vec<_> = selected
                    .range(
                        (issuer.as_str(), target.name.as_str(), first)
                            ..=(issuer.as_str(), target.name.as_str(), day.origin),
                    )
                    .map(|((_, _, p), r)| (*p, r.value))
                    .collect();
                let latest_base = selected
                    .range(
                        (issuer.as_str(), target.name.as_str(), i32::MIN)
                            ..(issuer.as_str(), target.name.as_str(), day.origin),
                    )
                    .next_back()
                    .map(|((_, _, p), r)| (*p, r.id.clone()));

                let dynamic_pred = match ardl_fits.get(issuer.as_str()).and_then(Option::as_ref) {
                    Some(fit) => optional_estimate(econ::predict_ardl(
                        fit,
                        &econ::ArdlPredictionSpec {
                            history: fcf_history,
                            drivers: drivers.clone(),
                            end,
                        },
                    ))?,
                    None => None,
                };

                let cohort = match members.get(issuer.as_str()) {
                    Some(m) if target.unit == "USD" => {
                        format!("{}:{}:{}", m.sector.len(), m.sector, m.comparable)
                    }
                    Some(m) => m.sector.clone(),
                    None => format!("unclassified:{issuer}"),
                };

                for &h in horizons {
                    let period = day.origin + i32::try_from(h)?;
                    let sched = econ::ForecastSchedule {
                        id: format!("{}-{issuer}-{}-{}-{h}", day.id, path.name, target.name),
                        issuer: issuer.clone(),
                        target: target.name.clone(),
                        unit: target.unit.clone(),
                        slot: day.slot.clone(),
                        scenario: path.name.clone(),
                        cohort: cohort.clone(),
                        origin: day.origin,
                        origin_end: day.period_end,
                        period,
                        period_end: calendar_ends[&period],
                        decision: day.decision,
                        cutoff: day.cutoff,
                    };
                    for &model in models {
                        let (value, reason) = match model {
                            "dynamic" => {
                                let v = dynamic_pred.as_ref().and_then(|p| {
                                    p.periods
                                        .iter()
                                        .position(|&t| t == period)
                                        .map(|idx| p.mean[idx])
                                });
                                (v, v.is_none().then(|| "Missing dynamic forecast".into()))
                            }
                            "seasonal" => {
                                let v = period
                                    .checked_sub(4)
                                    .and_then(|t| {
                                        selected.get(&(issuer.as_str(), target.name.as_str(), t))
                                    })
                                    .map(|r| r.value);
                                (
                                    v,
                                    v.is_none()
                                        .then(|| "Unreleased seasonal comparison quarter".into()),
                                )
                            }
                            "mixed" => {
                                let v = match (
                                    mixed_fit.as_ref(),
                                    members.get(issuer.as_str()),
                                    path_map.get(&period),
                                ) {
                                    (Some(fit), Some(member), Some(x)) => optional_estimate(
                                        econ::predict_mixed(&econ::PredictMixedSpec {
                                            fit: fit.clone(),
                                            names: target.dynamics.names.clone(),
                                            issuer: issuer.clone(),
                                            sector: member.sector.clone(),
                                            x: x.clone(),
                                        }),
                                    )?
                                    .map(|p| p.mean),
                                    _ => None,
                                };
                                (v, v.is_none().then(|| "Unavailable mixed forecast".into()))
                            }
                            other => return Err(format!("unsupported model {other}").into()),
                        };
                        let (steps, base_period, base_id) = match (value.is_some(), &latest_base) {
                            (true, Some((bp, bid))) => {
                                bases.insert(bid.clone());
                                (
                                    Some(usize::try_from(period.abs_diff(*bp))?),
                                    Some(*bp),
                                    Some(bid.clone()),
                                )
                            }
                            _ => (None, None, None),
                        };
                        rows.push(ForecastRow {
                            issuer: issuer.clone(),
                            scenario: path.name.clone(),
                            horizon: h,
                            period,
                            point: econ::ForecastPoint {
                                schedule_id: sched.id.clone(),
                                model: model.into(),
                                issued: day.cutoff,
                                value,
                                steps,
                                base_period,
                                base_id,
                                reason,
                                ..Default::default()
                            },
                        });
                    }
                    schedule.push(sched);
                }
            }
        }
    }

    let requested: BTreeSet<_> = schedule
        .iter()
        .map(|s| (&s.issuer, &s.target, s.period))
        .collect();
    let actuals = spec
        .releases
        .iter()
        .filter(|r| requested.contains(&(&r.entity, &r.name, r.period)) || bases.contains(&r.id))
        .map(|r| econ::ForecastActual {
            id: r.id.clone(),
            issuer: r.entity.clone(),
            target: r.name.clone(),
            period: r.period,
            available: r.available,
            value: r.value,
        })
        .collect();

    Ok(ForecastRun {
        rows,
        schedule,
        actuals,
    })
}
