//! Chronological replay and dated comparisons. Only the scorer reads future outcomes.
use crate::{
    Blend, Decision, DecisionResult, ForecastActual, ForecastFit, ForecastPoint, ForecastRow,
    ForecastRun, ForecastSchedule, PredictiveDistribution, QuarterlyForecastSpec, ReleasePolicy,
    forecast::projection::{self, Equation, Residuals, Simulation, Snapshot},
    forecast::{combination, direct, peers as panel_forecast, validation::TrainingDate},
};
use finstack_quant_core::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};

type Matrix = BTreeMap<i32, Vec<f64>>;

fn invalid(reason: &str) -> Error {
    Error::Validation(reason.into())
}

type Releases<'a> = BTreeMap<(&'a str, &'a str, i32, i32), &'a crate::Release>;

// Keep issue positions rather than copying forecast payloads. A period may have
// several attempts, and the latest complete one depends on the blend's models.
enum Points<'a> {
    Archived(&'a [ForecastPoint]),
    Emitted(std::ops::Range<usize>),
}

impl Points<'_> {
    fn value(&self, rows: &[ForecastRow], model: &str) -> Option<f64> {
        match self {
            Self::Archived(points) => points.iter().find(|p| p.model == model)?.value,
            Self::Emitted(range) => {
                rows[range.clone()]
                    .iter()
                    .find(|r| r.point.model == model)?
                    .point
                    .value
            }
        }
    }
}

struct Attempt<'a> {
    decision: i32,
    cutoff: i32,
    points: Points<'a>,
}

type Series = (String, String, String, String, String, i32, bool);
type Periods<'a> = BTreeMap<i32, Vec<Attempt<'a>>>;
type HistoryIndex<'a> = BTreeMap<Series, Periods<'a>>;

fn series(s: &ForecastSchedule) -> Series {
    (
        s.issuer.clone(),
        s.target.clone(),
        s.unit.clone(),
        s.scenario.clone(),
        s.slot.clone(),
        s.period - s.origin,
        s.decision > s.period_end,
    )
}

fn archive<'a>(
    spec: &'a QuarterlyForecastSpec,
    first: i32,
    releases: &Releases,
) -> Result<HistoryIndex<'a>> {
    let mut prior = HistoryIndex::new();
    if spec.archive.is_empty() {
        return Ok(prior);
    }
    let release_ids: BTreeMap<_, _> = releases.values().map(|r| (r.id.as_str(), *r)).collect();
    let mut ids = BTreeSet::new();
    let mut keys = BTreeSet::new();
    let mut calendar: BTreeMap<_, _> = spec
        .calendar
        .iter()
        .map(|q| (q.period, q.period_end))
        .collect();
    calendar.extend(spec.decisions.iter().map(|d| (d.origin, d.period_end)));
    let mut units: BTreeMap<_, _> = spec.targets.iter().map(|t| (&t.name, &t.unit)).collect();
    for entry in &spec.archive {
        let s = &entry.schedule;
        let mut names = BTreeSet::new();
        let key = |day| (s.issuer.as_str(), s.target.as_str(), s.period, day);
        if [
            &s.id,
            &s.issuer,
            &s.target,
            &s.unit,
            &s.scenario,
            &s.slot,
            &s.cohort,
        ]
        .iter()
        .any(|label| label.trim().is_empty())
            || !ids.insert(&s.id)
            || !keys.insert((
                &s.issuer,
                &s.target,
                &s.scenario,
                &s.slot,
                s.period,
                s.decision,
                s.cutoff,
            ))
            || units
                .insert(&s.target, &s.unit)
                .is_some_and(|unit| unit != &s.unit)
            || s.decision >= first
            || s.period < s.origin
            || s.period.checked_sub(s.origin).is_none_or(|h| h > 40)
            || releases
                .range(key(i32::MIN)..=key(i32::MAX))
                .next()
                .is_some_and(|(_, r)| r.available <= s.decision || r.period_end != s.period_end)
            || entry.forecasts.iter().any(|p| {
                p.schedule_id != s.id
                    || p.model.trim().is_empty()
                    || p.model == "__proto__"
                    || !names.insert(&p.model)
            })
        {
            return Err(invalid(
                "Archive needs distinct earlier decisions, dated finite forecasts and no published targets",
            ));
        }
        for point in &entry.forecasts {
            crate::evaluation::validate_point(point, s, |period, id| {
                if let Some(id) = id {
                    return release_ids
                        .get(id)
                        .filter(|a| {
                            a.entity == s.issuer && a.name == s.target && a.period == period
                        })
                        .map(|a| a.available);
                }
                let base = |day| (s.issuer.as_str(), s.target.as_str(), period, day);
                releases
                    .range(base(i32::MIN)..=base(i32::MAX))
                    .next()
                    .map(|(_, r)| r.available)
                    .or_else(|| calendar.get(&period).copied())
            })?;
        }
        if !spec.combinations.is_empty() {
            prior
                .entry(series(s))
                .or_default()
                .entry(s.period)
                .or_default()
                .push(Attempt {
                    decision: s.decision,
                    cutoff: s.cutoff,
                    points: Points::Archived(&entry.forecasts),
                });
        }
    }
    Ok(prior)
}

fn history(
    releases: &Releases,
    policy: ReleasePolicy,
    prior: &Periods,
    rows: &[ForecastRow],
    s: &ForecastSchedule,
    blend: &Blend,
) -> Vec<combination::History> {
    let mut selected = Vec::with_capacity(prior.len());
    for (&period, attempts) in prior {
        let best = attempts
            .iter()
            .filter(|a| a.decision <= s.cutoff)
            .map(|a| {
                let forecasts: Vec<_> = blend
                    .spec
                    .models
                    .iter()
                    .map(|model| a.points.value(rows, model))
                    .collect();
                let key = (forecasts.iter().all(Option::is_some), a.decision, a.cutoff);
                (key, forecasts)
            })
            .max_by_key(|(key, _)| *key);
        let Some(((_, decision, _), forecasts)) = best else {
            continue;
        };
        let key = |day| (s.issuer.as_str(), s.target.as_str(), period, day);
        let mut eligible = releases.range(key(i32::MIN)..=key(s.cutoff));
        let actual = match policy {
            ReleasePolicy::First => eligible.next(),
            ReleasePolicy::Latest => eligible.next_back(),
        }
        .map(|(_, r)| r.value);
        selected.push(combination::History {
            decision,
            actual,
            forecasts,
        });
    }
    selected
}

fn mix(
    row: &mut ForecastRow,
    blend: &Blend,
    records: &[combination::History],
    components: &[ForecastRow],
) -> Result<f64> {
    let fit = row
        .combination
        .insert(combination::weights(&blend.spec, records)?);
    let ordered: Vec<_> = fit
        .models
        .iter()
        .map(|m| components.iter().find(|p| p.point.model == *m))
        .collect();
    let points: Vec<_> = ordered
        .iter()
        .map(|item| item.and_then(|r| r.point.value))
        .collect();
    let value = combination::point(fit, &points)?;
    if blend.spec.distribution {
        let draws: Vec<_> = ordered
            .iter()
            .map(|r| r.and_then(|r| r.distribution.as_ref()?.draws.as_deref()))
            .collect::<Option<_>>()
            .ok_or_else(|| invalid("Mixture needs every component distribution"))?;
        let (q, negative) = combination::mixture(fit, &draws, &[0.1, 0.5, 0.9])?;
        let count = draws.iter().map(|s| s.len()).sum();
        row.point.p10 = Some(q[0]);
        row.point.p50 = Some(q[1]);
        row.point.p90 = Some(q[2]);
        row.distribution = Some(PredictiveDistribution {
            negative_frequency: Some(negative),
            replications: count,
            successful: count,
            ..Default::default()
        });
    }
    Ok(value)
}

fn schedule(
    snapshot: &Snapshot,
    eq: &Equation,
    scenario: &str,
    h: u32,
) -> Result<ForecastSchedule> {
    let d = snapshot.day;
    let period = d
        .origin
        .checked_add_unsigned(h)
        .ok_or_else(|| invalid("Invalid target period"))?;
    let period_end = if h == 0 {
        d.period_end
    } else {
        snapshot
            .spec
            .calendar
            .iter()
            .find(|p| p.period == period)
            .ok_or_else(|| invalid("Missing target fiscal end"))?
            .period_end
    };
    let id = [&d.id, eq.issuer, &eq.target.name, scenario]
        .iter()
        .map(|s| format!("{}:{s}", s.len()))
        .collect::<String>();
    // Keep dollar loss comparisons on the same scale as panel peer rankings.
    // Length-prefix the sector so embedded separators cannot merge groups.
    let cohort = match snapshot.members.get(eq.issuer) {
        Some(m) if eq.target.unit == "USD" => {
            format!("{}:{}:{}", m.sector.len(), m.sector, m.comparable)
        }
        Some(m) => m.sector.clone(),
        None => format!("unclassified:{}", eq.issuer),
    };
    Ok(ForecastSchedule {
        id: format!("{id}/{h}"),
        issuer: eq.issuer.into(),
        target: eq.target.name.clone(),
        unit: eq.target.unit.clone(),
        slot: d.slot.clone(),
        scenario: scenario.into(),
        cohort,
        origin: d.origin,
        origin_end: d.period_end,
        period,
        period_end,
        decision: d.decision,
        cutoff: d.cutoff,
    })
}

fn blank(s: &ForecastSchedule, eq: &Equation, model: &str) -> ForecastRow {
    ForecastRow {
        point: ForecastPoint {
            schedule_id: s.id.clone(),
            model: model.into(),
            ..Default::default()
        },
        issuer: s.issuer.clone(),
        target: s.target.clone(),
        scenario: s.scenario.clone(),
        decision: s.decision,
        period: s.period,
        horizon: (s.period - s.origin) as u32,
        last_reported: eq.last,
        ..Default::default()
    }
}

fn finish(row: &mut ForecastRow, value: Result<f64>) {
    match value {
        Ok(v) if v.is_finite() => row.point.value = Some(v),
        Ok(_) => row.point.reason = Some("Nonfinite forecast".into()),
        Err(e) => row.point.reason = Some(e.to_string()),
    }
}

fn external(snapshot: &Snapshot, row: &mut ForecastRow) -> Result<f64> {
    if row.point.model == "seasonal" {
        let t = row
            .period
            .checked_sub(4)
            .ok_or_else(|| invalid("No prior year"))?;
        let r = snapshot
            .data
            .get(&(row.issuer.as_str(), row.target.as_str(), t))
            .ok_or_else(|| invalid("Unreleased seasonal comparison quarter"))?;
        row.source = Some(r.id.clone());
        row.source_available = Some(r.available);
        Ok(r.value)
    } else {
        let g = snapshot
            .spec
            .guidance
            .iter()
            .filter(|g| {
                g.entity == row.issuer
                    && g.period == row.period
                    && g.name == row.target
                    && g.model == row.point.model
                    && g.available <= snapshot.day.cutoff
            })
            .max_by_key(|g| g.available)
            .ok_or_else(|| invalid("No eligible external forecast"))?;
        row.source = Some(g.id.clone());
        row.source_available = Some(g.available);
        Ok(g.value)
    }
}

// Model and rule predictions are frozen at the cutoff. Published guidance
// instead carries its own information set, which can precede the decision by months.
fn set_timing(snapshot: &Snapshot, releases: &Releases, rows: &mut [ForecastRow]) {
    for i in 0..rows.len() {
        let (prior, current) = rows.split_at_mut(i);
        let row = &mut current[0];
        let point = &mut row.point;
        point.issued = if point.model == "seasonal" {
            snapshot.day.cutoff
        } else {
            row.source_available.unwrap_or(snapshot.day.cutoff)
        };
        if point.value.is_none() {
            continue;
        }
        if let Some(fit) = &row.combination {
            // The earliest observable base determines overlap for the blend.
            let mut oldest: Option<&ForecastPoint> = None;
            for (model, weight) in fit.models.iter().zip(&fit.weights) {
                if *weight <= 0.0 {
                    continue;
                }
                let Some(component) = prior
                    .iter()
                    .map(|r| &r.point)
                    .find(|p| p.model == *model && p.steps.is_some())
                else {
                    oldest = None;
                    break;
                };
                if oldest.is_none_or(|prev| component.steps > prev.steps) {
                    oldest = Some(component);
                }
            }
            if let Some(base) = oldest {
                point.steps = base.steps;
                point.base_period = base.base_period;
                point.base_id.clone_from(&base.base_id);
            }
        } else {
            let key = |period, day| (row.issuer.as_str(), row.target.as_str(), period, day);
            if let Some((_, base)) = releases
                .range(key(i32::MIN, i32::MIN)..key(snapshot.day.origin, i32::MIN))
                .rev()
                .find(|(_, r)| r.available <= point.issued)
            {
                point.steps = Some(row.period.abs_diff(base.period) as usize);
                point.base_period = Some(base.period);
                point.base_id = Some(base.id.clone());
            }
        }
    }
}

fn direct_point(
    subject: &Subject,
    row: &mut ForecastRow,
    info: &mut DecisionResult,
) -> Result<f64> {
    let (mut fit, dist, evidence) = direct::direct(
        subject.snapshot.spec,
        subject.snapshot.day,
        subject.eq.issuer,
        subject.eq.target,
        row.horizon,
        subject.calendar,
    )?;
    info.fits.push(ForecastFit {
        model: row.point.model.clone(),
        issuer: Some(row.issuer.clone()),
        target: row.target.clone(),
        observations: fit.n_obs,
        evidence: crate::ForecastEvidence::Direct {
            horizon: row.horizon,
            lineage: evidence,
            terms: fit.names,
            coefficients: fit.coefficients.into_iter().flatten().collect(),
            std_errors: fit
                .uncertainty
                .as_mut()
                .and_then(|u| u.std_errors.take())
                .unwrap_or_default(),
        },
        warnings: fit.uncertainty.map(|u| u.warnings).unwrap_or_default(),
    });
    let median = dist.p50.ok_or_else(|| invalid("Median unavailable"))?;
    row.point.p10 = dist.p10;
    row.point.p50 = dist.p50;
    row.point.p90 = dist.p90;
    row.point.crossed = dist.crossed;
    Ok(median)
}

struct Panels {
    pooled: Option<Result<panel_forecast::Model>>,
    within: Option<Result<panel_forecast::Model>>,
    mixed: Option<Result<panel_forecast::Model>>,
}

impl Panels {
    fn fit(snapshot: &Snapshot, target: &crate::Target, info: &mut DecisionResult) -> Self {
        let mut sample = None;
        let mut estimate = |name: &str| {
            if !snapshot.spec.models.iter().any(|m| m == name) {
                return None;
            }
            let result = sample
                .get_or_insert_with(|| panel_forecast::prepare(snapshot, target))
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|sample| sample.estimate(name));
            if let Ok(m) = &result {
                info.fits.push(ForecastFit {
                    target: target.name.clone(),
                    model: name.into(),
                    observations: m.residuals.len(),
                    warnings: m.warnings.clone(),
                    issuer: None,
                    evidence: crate::ForecastEvidence::Panel {
                        terms: m.terms.clone(),
                        coefficients: m.coefficients.clone(),
                        issuer_count: m.issuer_count,
                        period_count: m.period_count,
                        intercepts: m.intercepts.clone(),
                        random: m.random.clone(),
                        std_errors: m.std_errors.clone(),
                    },
                });
            }
            Some(result)
        };
        Self {
            pooled: estimate("pooled"),
            within: estimate("within"),
            mixed: estimate("mixed"),
        }
    }

    fn get(&self, which: &str) -> Result<&panel_forecast::Model> {
        let fit = match which {
            "within" => &self.within,
            "mixed" => &self.mixed,
            "pooled" => &self.pooled,
            _ => return Err(invalid("Unknown panel estimator")),
        };
        fit.as_ref()
            .ok_or_else(|| invalid("No panel specification"))?
            .as_ref()
            .map_err(|e| Error::Validation(e.to_string()))
    }
}

struct Path<'a> {
    name: &'a str,
    values: Option<Matrix>,
    arima: &'a projection::ArimaPaths,
    simulation: Option<Simulation<'a>>,
}

struct Subject<'a, 's> {
    snapshot: &'s Snapshot<'a>,
    calendar: &'s [TrainingDate],
    eq: &'s Equation<'a>,
    panels: &'s Panels,
    index: usize,
}

impl Subject<'_, '_> {
    fn projections(&self, path: &Path, model: &str, rows: &mut [ForecastRow]) -> Result<()> {
        let eq = self.eq;
        let snapshot = self.snapshot;
        // A named stress must be feasible even for a locally driven equation.
        // The baseline only needs a VAR for terms bound to common series.
        let common = snapshot.spec.needs_macro(eq.target);
        if model != "arima" && (path.name != "base" || common) && path.values.is_none() {
            return Err(invalid("Unavailable economic path"));
        }
        if matches!(model, "arima" | "dynamic" | "nardl") {
            let (predictions, x) = if model == "arima" {
                eq.predict_arima(path.arima, snapshot.end)?
            } else {
                eq.predict(
                    path.values.as_ref().filter(|_| common),
                    snapshot.end,
                    model == "nardl",
                )?
            };
            for row in rows {
                row.point.value = predictions.get(&row.period).copied();
                row.projection = eq.projection(&x, row.period, model == "nardl");
                row.level = eq.level(&predictions, row.period);
            }
        } else {
            let fitted = self.panels.get(model)?;
            let member = snapshot
                .members
                .get(eq.issuer)
                .ok_or_else(|| invalid("No active peer membership"))?;
            let drivers = |t| -> Option<&[f64]> {
                if !common {
                    return Some(&[]);
                }
                path.values
                    .as_ref()
                    .and_then(|values| values.get(&t))
                    .or_else(|| snapshot.history.get(&t))
                    .map(Vec::as_slice)
            };
            let mut trajectory = BTreeMap::new();
            // A gap before the decision prevents level compounding but does
            // not invalidate a later quarter's standalone growth forecast.
            let mut first = snapshot.day.origin;
            if eq.target.growth_of.is_some()
                && let Some(last) = eq.last
                && last < first
            {
                first = last + 1;
            }
            for t in first..=snapshot.end {
                if let Some(inputs) = drivers(t) {
                    trajectory.insert(t, eq.panel_point(fitted, &member.sector, t, inputs)?);
                }
            }
            for row in rows {
                let inputs = drivers(row.period).ok_or_else(|| invalid("Missing macro quarter"))?;
                row.point.value = trajectory.get(&row.period).copied();
                row.level = eq.level(&trajectory, row.period);
                row.comparison = Some(eq.compare(snapshot, fitted, inputs, row.period)?);
            }
        }
        Ok(())
    }

    fn simulated(&self, path: &Path, model: &str, rows: &mut [ForecastRow]) -> Result<()> {
        let Some(sim) = &path.simulation else {
            return Ok(());
        };
        let panel = match model {
            "pooled" => Some((
                self.panels.get(model)?,
                self.snapshot
                    .members
                    .get(self.eq.issuer)
                    .ok_or_else(|| invalid("Missing membership"))?
                    .sector
                    .as_str(),
            )),
            "dynamic" => None,
            _ => return Ok(()),
        };
        let periods = rows.iter().map(|r| r.period).collect::<Vec<_>>();
        let mut simulated = sim.predict(self.eq, self.index, panel, &periods)?;
        for r in rows {
            if let Some(dist) = simulated.remove(&r.period) {
                r.point.p10 = dist.p10;
                r.point.p50 = dist.p50;
                r.point.p90 = dist.p90;
                r.distribution = Some(dist.diagnostics);
            }
        }
        Ok(())
    }

    fn predict(
        &self,
        path: &Path,
        schedules: &[ForecastSchedule],
        info: &mut DecisionResult,
    ) -> Vec<Vec<ForecastRow>> {
        let spec = self.snapshot.spec;
        let count = spec.models.len() + spec.combinations.len();
        let mut output: Vec<_> = schedules
            .iter()
            .map(|_| Vec::with_capacity(count))
            .collect();
        for model in &spec.models {
            let mut rows: Vec<_> = schedules.iter().map(|s| blank(s, self.eq, model)).collect();
            let conditional = super::engine::supports_scenario(model);
            if path.name != "base" && !conditional {
                for row in &mut rows {
                    row.point.reason =
                        Some("Model has no conditional scenario specification".into());
                }
            } else if conditional || model == "arima" {
                match self.projections(path, model, &mut rows) {
                    Err(e) => {
                        for r in &mut rows {
                            r.point.value = None;
                            r.point.reason = Some(e.to_string());
                        }
                    }
                    Ok(()) => {
                        if let Err(e) = self.simulated(path, model, &mut rows) {
                            info.warnings.push(format!(
                                "{} {} {model} simulation: {e}",
                                self.eq.issuer, self.eq.target.name
                            ));
                        }
                    }
                }
            } else {
                for r in &mut rows {
                    let value = if model == "quantile" {
                        direct_point(self, r, info)
                    } else {
                        external(self.snapshot, r)
                    };
                    finish(r, value);
                }
            }
            for (dest, row) in output.iter_mut().zip(rows) {
                dest.push(row);
            }
        }
        output
    }
}

fn residuals(snapshot: &Snapshot, equations: &[Equation], panels: &[Panels]) -> Residuals {
    let mut residuals = Residuals::new(snapshot.end);
    for (i, eq) in equations.iter().enumerate() {
        let Some(first) = eq.last.and_then(|v| v.checked_add(1)) else {
            continue;
        };
        if let Some(fit) = &eq.fit
            && snapshot.spec.models.iter().any(|n| n == "dynamic")
        {
            residuals.add(i, false, first, fit.residuals.iter().copied().collect());
        }
        let panel = &panels[i / snapshot.spec.issuers.len()];
        if let Some(Ok(fit)) = &panel.pooled {
            residuals.add(
                i,
                true,
                first,
                fit.residuals
                    .iter()
                    .filter_map(|((entity, t), &v)| (entity == eq.issuer).then_some((*t, v)))
                    .collect(),
            );
        }
    }
    residuals
}

struct Replay<'a> {
    run: ForecastRun,
    calendar: Vec<TrainingDate>,
    releases: Releases<'a>,
    prior: HistoryIndex<'a>,
    spec: &'a QuarterlyForecastSpec,
}

impl Replay<'_> {
    fn append(
        &mut self,
        snapshot: &Snapshot,
        eq: &Equation,
        s: ForecastSchedule,
        mut rows: Vec<ForecastRow>,
        base: &mut BTreeMap<(i32, String), f64>,
    ) -> Result<()> {
        if !self.spec.combinations.is_empty() {
            let prior = self.prior.entry(series(&s)).or_default();
            for blend in &self.spec.combinations {
                let mut row = blank(&s, eq, &blend.name);
                let records = history(
                    &self.releases,
                    self.spec.policy,
                    prior,
                    &self.run.rows,
                    &s,
                    blend,
                );
                let value = mix(&mut row, blend, &records, &rows);
                finish(&mut row, value);
                rows.push(row);
            }
            let start = self.run.rows.len();
            prior.entry(s.period).or_default().push(Attempt {
                decision: s.decision,
                cutoff: s.cutoff,
                points: Points::Emitted(start..start + rows.len()),
            });
        }
        let guidance = self
            .spec
            .guidance
            .iter()
            .filter(|g| {
                g.model == "management"
                    && g.available <= s.cutoff
                    && g.name == s.target
                    && g.period == s.period
                    && g.entity == s.issuer
            })
            .max_by_key(|g| g.available);
        set_timing(snapshot, &self.releases, &mut rows);
        for row in &mut rows {
            if let Some(value) = row.point.value {
                let key = (s.period, row.point.model.clone());
                if s.scenario == "base" {
                    base.insert(key.clone(), value);
                }
                row.base_delta = base.get(&key).map(|b| value - b);
                row.guidance_gap = guidance.map(|g| value - g.value);
                if !value.is_finite()
                    || [row.base_delta, row.guidance_gap]
                        .into_iter()
                        .flatten()
                        .any(|x| !x.is_finite())
                {
                    return Err(Error::Internal("Forecast comparison overflow".into()));
                }
            }
            if let Some(dist) = &mut row.distribution
                && !self
                    .spec
                    .simulation
                    .as_ref()
                    .is_some_and(|c| c.retain_draws)
            {
                dist.draws = None;
            }
        }
        self.run.rows.extend(rows);
        self.run.schedule.push(s);
        Ok(())
    }

    fn decision(&mut self, day: &Decision) -> Result<()> {
        let snapshot = Snapshot::new(self.spec, day);
        let mut info = snapshot.evidence();
        let paths = if self.spec.needs_var() {
            snapshot.macro_paths(&mut info).unwrap_or_else(|e| {
                info.warnings.push(e.to_string());
                Vec::new()
            })
        } else {
            Vec::new()
        };
        let mut panels = Vec::new();
        let mut equations = Vec::new();
        for target in &self.spec.targets {
            panels.push(Panels::fit(&snapshot, target, &mut info));
            for issuer in &self.spec.issuers {
                equations.push(Equation::new(&snapshot, issuer, target, &mut info));
            }
        }
        let arima = snapshot.arima_paths(&equations);
        let residuals = residuals(&snapshot, &equations, &panels);
        let mut bases = vec![BTreeMap::new(); equations.len()];
        let mut sim_spec = self.spec.simulation.clone();
        if let Some(spec) = &mut sim_spec
            && self.spec.combinations.iter().any(|b| b.spec.distribution)
        {
            spec.retain_draws = true;
        }
        for name in
            std::iter::once("base").chain(self.spec.scenarios.iter().map(|p| p.name.as_str()))
        {
            let path = paths.iter().find(|p| p.name == name);
            let draws = if let Some(p) = path
                && sim_spec.is_some()
                && !residuals.columns.is_empty()
            {
                match residuals.draws(&snapshot, p, &mut info) {
                    Ok(draws) => Some(draws),
                    Err(e) => {
                        info.warnings.push(format!("Simulation {name}: {e}"));
                        None
                    }
                }
            } else {
                None
            };
            let simulation = match (draws.as_ref(), path, sim_spec.as_ref()) {
                (Some(paths), Some(path), Some(spec)) => Some(Simulation {
                    paths,
                    spec,
                    path,
                    residuals: &residuals,
                }),
                _ => None,
            };
            let context = Path {
                name,
                values: path.map(|p| projection::as_matrix(p, &p.mean)),
                arima: &arima,
                simulation,
            };
            for (index, eq) in equations.iter().enumerate() {
                let inputs = Subject {
                    snapshot: &snapshot,
                    calendar: &self.calendar,
                    eq,
                    panels: &panels[index / self.spec.issuers.len()],
                    index,
                };
                let requests = day
                    .horizons
                    .iter()
                    .map(|&h| schedule(&snapshot, eq, name, h))
                    .collect::<Result<Vec<_>>>()?;
                let outputs = inputs.predict(&context, &requests, &mut info);
                for (s, rows) in requests.into_iter().zip(outputs) {
                    self.append(&snapshot, eq, s, rows, &mut bases[index])?;
                }
            }
        }
        info.paths = paths;
        self.run.decisions.push(info);
        Ok(())
    }
}

pub(super) fn run(
    spec: &QuarterlyForecastSpec,
    calendar: Vec<TrainingDate>,
) -> Result<ForecastRun> {
    let mut dates: Vec<_> = spec.decisions.iter().collect();
    dates.sort_by_key(|d| (d.decision, d.cutoff, &d.id));
    let first = dates.first().ok_or_else(|| invalid("Empty replay"))?;
    let releases = spec
        .releases
        .iter()
        .map(|r| {
            (
                (r.entity.as_str(), r.name.as_str(), r.period, r.available),
                r,
            )
        })
        .collect();
    let mut replay = Replay {
        spec,
        calendar,
        prior: archive(spec, first.decision, &releases)?,
        releases,
        run: ForecastRun {
            decisions: Vec::new(),
            rows: Vec::new(),
            schedule: Vec::new(),
            actuals: Vec::new(),
        },
    };
    for decision in dates {
        replay.decision(decision)?;
    }
    let requested: BTreeSet<_> = replay
        .run
        .schedule
        .iter()
        .map(|s| (&s.issuer, &s.target, s.period))
        .collect();
    let bases: BTreeSet<_> = replay
        .run
        .rows
        .iter()
        .filter_map(|r| r.point.base_id.as_deref())
        .collect();
    replay.run.actuals = spec
        .releases
        .iter()
        .filter(|r| {
            requested.contains(&(&r.entity, &r.name, r.period)) || bases.contains(r.id.as_str())
        })
        .map(|r| ForecastActual {
            id: r.id.clone(),
            issuer: r.entity.clone(),
            target: r.name.clone(),
            period: r.period,
            available: r.available,
            value: r.value,
        })
        .collect();
    Ok(replay.run)
}
