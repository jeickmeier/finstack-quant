//! Frozen designs shared by the point projections and joint simulations.
use crate::{
    ArdlFit, Decision, DecisionResult, ForecastFit, MacroPath, Membership, PeerComparison,
    PredictiveDistribution, ProjectionPath, QuarterlyForecastSpec, Release, Target,
    forecast::{
        ardl, nowcast, peers as panel_forecast, scenarios as conditional,
        simulation as distribution,
    },
};
use finstack_quant_core::{Error, Result};
use std::collections::BTreeMap;

type Series = BTreeMap<i32, f64>;
type Matrix = BTreeMap<i32, Vec<f64>>;

pub(crate) struct Snapshot<'a> {
    pub spec: &'a QuarterlyForecastSpec,
    pub day: &'a Decision,
    pub members: BTreeMap<&'a str, &'a Membership>,
    pub data: BTreeMap<(&'a str, &'a str, i32), &'a Release>,
    pub start: i32,
    pub end: i32,
    pub history: Matrix,
}

impl<'a> Snapshot<'a> {
    pub fn new(spec: &'a QuarterlyForecastSpec, day: &'a Decision) -> Self {
        let mut members = BTreeMap::<&str, &Membership>::new();
        for m in spec.membership.iter().filter(|m| m.available <= day.cutoff) {
            let entry = members.entry(&m.entity).or_insert(m);
            if m.available > entry.available {
                *entry = m;
            }
        }
        members.retain(|_, m| m.active);
        let mut selected = BTreeMap::<_, &Release>::new();
        for r in &spec.releases {
            if r.available <= day.cutoff && r.period <= day.origin {
                let key = (r.entity.as_str(), r.name.as_str(), r.period);
                let entry = selected.entry(key).or_insert(r);
                if r.available > entry.available {
                    *entry = r;
                }
            }
        }
        let start = spec.window.map_or_else(
            || {
                selected
                    .values()
                    .map(|r| r.period)
                    .min()
                    .unwrap_or(day.origin)
            },
            |n| day.origin.saturating_sub_unsigned(n as u32),
        );
        let end = day
            .origin
            .saturating_add_unsigned(day.horizons.iter().copied().max().unwrap_or_default());
        let mut history = Matrix::new();
        if let Some(driver) = spec.drivers.first() {
            for r in selected
                .values()
                .filter(|r| r.entity == "macro" && r.name == driver.name && r.period >= start)
            {
                let row: Option<Vec<_>> = spec
                    .drivers
                    .iter()
                    .map(|d| {
                        selected
                            .get(&("macro", d.name.as_str(), r.period))
                            .map(|v| v.value)
                    })
                    .collect();
                if let Some(values) = row {
                    history.insert(r.period, values);
                }
            }
        }
        Self {
            spec,
            day,
            members,
            data: selected,
            start,
            end,
            history,
        }
    }

    pub fn evidence(&self) -> DecisionResult {
        let mut source_rows: Vec<_> = self
            .spec
            .releases
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                self.data
                    .get(&(r.entity.as_str(), r.name.as_str(), r.period))
                    .is_some_and(|s| s.id == r.id)
                    .then_some(i)
            })
            .collect();
        source_rows.sort_unstable_by_key(|&i| {
            let row = &self.spec.releases[i];
            (&row.entity, &row.name, row.period)
        });
        DecisionResult {
            id: self.day.id.clone(),
            start: self.start,
            source_ids: source_rows
                .iter()
                .map(|&i| self.spec.releases[i].id.clone())
                .collect(),
            source_rows,
            membership_ids: self.members.values().map(|m| m.id.clone()).collect(),
            paths: Vec::new(),
            nowcast: None,
            fits: Vec::new(),
            dependence: None,
            warnings: Vec::new(),
        }
    }

    pub fn series(&self, issuer: &str, name: &str) -> Series {
        self.data
            .range((issuer, name, self.start)..=(issuer, name, i32::MAX))
            .map(|(key, r)| (key.2, r.value))
            .collect()
    }

    pub fn macro_paths(&self, evidence: &mut DecisionResult) -> Result<Vec<MacroPath>> {
        let names: Vec<_> = self.spec.drivers.iter().map(|d| d.name.clone()).collect();
        let last = *self
            .history
            .last_key_value()
            .ok_or_else(|| Error::Validation("Missing common macro history".into()))?
            .0;
        let day = self.day;
        let bridge = if last < day.origin {
            let config = self.spec.nowcast.as_ref().ok_or_else(|| {
                Error::Validation("Missing monthly bridge for unfinished quarters".into())
            })?;
            let request = nowcast::NowcastRequest {
                calendar: &self.spec.calendar,
                first: last + 1,
                last: day.origin,
                cutoff: day.cutoff,
                period_end: day.period_end,
                previous_cutoff: day.previous_cutoff,
                window: self.spec.window,
            };
            let estimate =
                nowcast::nowcast(config, &self.spec.releases, "macro", &names, &request)?;
            evidence.nowcast = Some(estimate);
            evidence.nowcast.as_ref()
        } else {
            None
        };
        let means = bridge
            .map(|n| n.means.iter().copied().collect::<Option<Vec<_>>>())
            .unwrap_or_default();
        let initial = if let Some(b) = bridge {
            Some((
                means
                    .as_deref()
                    .ok_or_else(|| Error::Validation("Incomplete current-quarter bridge".into()))?,
                b.covariance.as_deref().ok_or_else(|| {
                    Error::Validation(
                        b.reason
                            .clone()
                            .unwrap_or_else(|| "Insufficient bridge error history".into()),
                    )
                })?,
            ))
        } else {
            None
        };
        let end = self
            .spec
            .scenarios
            .iter()
            .flat_map(|s| &s.restrictions)
            .fold(self.end, |end, r| {
                end.max(day.origin.saturating_add_unsigned(r.horizon))
            });
        let (paths, warnings) = conditional::macro_paths(
            &self.history,
            &names,
            initial,
            day.origin,
            end,
            self.spec.max_lags,
            &self.spec.scenarios,
        )?;
        evidence.warnings.extend(warnings);
        Ok(paths)
    }
}

pub(crate) struct Equation<'a> {
    pub issuer: &'a str,
    pub target: &'a Target,
    pub y: Series,
    pub last: Option<i32>,
    pub fit: Option<ArdlFit>,
    pub error: Option<String>,
    x: Matrix,
    columns: Vec<Column>,
    level: Option<f64>,
}

enum Column {
    Common(usize),
    Exposure(Series),
}

impl Column {
    fn value(&self, period: i32, drivers: &[f64], projected: bool) -> Option<f64> {
        match self {
            Self::Common(i) => drivers.get(*i).copied(),
            Self::Exposure(x) if projected => panel_forecast::exposure(x, period),
            Self::Exposure(x) => x.get(&period.checked_sub(1)?).copied(),
        }
    }
}

impl<'a> Equation<'a> {
    pub fn new(
        snapshot: &Snapshot<'a>,
        issuer: &'a str,
        target: &'a Target,
        evidence: &mut DecisionResult,
    ) -> Self {
        let y = snapshot.series(issuer, &target.name);
        let last = y.last_key_value().map(|(t, _)| *t);
        let level = target
            .growth_of
            .as_ref()
            .and_then(|s| snapshot.data.get(&(issuer, s.as_str(), last?)))
            .map(|v| v.value);
        let mut eq = Self {
            issuer,
            target,
            y,
            last,
            fit: None,
            error: None,
            x: Matrix::new(),
            columns: Vec::new(),
            level,
        };
        let Some(spec) = &target.dynamics else {
            return eq;
        };
        eq.columns = spec
            .names
            .iter()
            .map(|n| {
                snapshot
                    .spec
                    .drivers
                    .iter()
                    .position(|v| v.name == *n)
                    .map_or_else(
                        || Column::Exposure(snapshot.series(issuer, n)),
                        Column::Common,
                    )
            })
            .collect();
        if !snapshot
            .spec
            .models
            .iter()
            .any(|m| matches!(m.as_str(), "dynamic" | "arima"))
        {
            return eq;
        }
        for (&t, drivers) in &snapshot.history {
            let projected = last.is_some_and(|v| t > v);
            if let Some(row) = eq.row(t, drivers, projected) {
                eq.x.insert(t, row);
            }
        }
        match ardl::fit(spec, &eq.y, &eq.x, snapshot.start) {
            Ok(fit) => {
                evidence.fits.push(ForecastFit {
                    target: target.name.clone(),
                    model: "ardl".into(),
                    issuer: Some(issuer.into()),
                    observations: fit.residuals.len(),
                    terms: fit.terms.clone(),
                    coefficients: fit.coefficients.clone(),
                    excluded: fit.excluded.clone(),
                    orders: fit.scores.clone(),
                    spectral_radius: Some(fit.spectral_radius),
                    ardl: Some(fit.clone()),
                    ..Default::default()
                });
                eq.fit = Some(fit);
            }
            Err(e) => eq.error = Some(e.to_string()),
        }
        eq
    }

    fn row(&self, t: i32, drivers: &[f64], future: bool) -> Option<Vec<f64>> {
        self.columns
            .iter()
            .map(|c| c.value(t, drivers, future))
            .collect()
    }

    pub fn predict(
        &self,
        path: &Matrix,
        end: i32,
        shocks: Option<&[f64]>,
    ) -> Result<(Series, Matrix)> {
        let fit = self.fit.as_ref().ok_or_else(|| {
            Error::Validation(
                self.error
                    .clone()
                    .unwrap_or_else(|| "Missing dynamic equation".into()),
            )
        })?;
        let mut drivers = self.x.clone();
        for (&t, macro_row) in path.range(..=end) {
            let row = self
                .row(t, macro_row, self.last.is_some_and(|v| t > v))
                .ok_or_else(|| Error::Validation("Missing borrower exposure".into()))?;
            drivers.insert(t, row);
        }
        Ok((ardl::project(fit, &self.y, &drivers, end, shocks)?, drivers))
    }

    pub fn projection(&self, x: &Matrix, t: i32) -> Option<ProjectionPath> {
        let order = self.fit.as_ref()?.order;
        let last = self.last?;
        let first = last.checked_sub_unsigned(order.p.saturating_sub(1) as u32)?;
        let start = last.checked_add(1)?.checked_sub_unsigned(order.q as u32)?;
        Some(ProjectionPath {
            last_period: last,
            history: (first..=last)
                .map(|k| self.y.get(&k).copied())
                .collect::<Option<_>>()?,
            drivers: (start..=t)
                .map(|k| x.get(&k).cloned())
                .collect::<Option<_>>()?,
        })
    }

    pub fn level(&self, predicted: &Series, end: i32) -> Option<f64> {
        let start = self.last?.checked_add(1)?;
        let mut level = self.level.filter(|v| *v > 0.)?;
        for t in start..=end {
            level *= 1. + predicted.get(&t)?;
            if !level.is_finite() || level <= 0. {
                return None;
            }
        }
        Some(level)
    }

    pub fn panel_point(
        &self,
        model: &panel_forecast::Model,
        sector: &str,
        t: i32,
        values: &[f64],
    ) -> Result<f64> {
        let x = self
            .row(t, values, true)
            .ok_or_else(|| Error::Validation("Absent panel predictor".into()))?;
        model.predict(sector, self.issuer, &x)
    }

    pub fn compare(
        &self,
        snapshot: &Snapshot,
        model: &panel_forecast::Model,
        values: &[f64],
        period: i32,
    ) -> Result<PeerComparison> {
        let peers = panel_forecast::subjects(snapshot, self.target, values, period);
        model.compare(
            self.issuer,
            &peers,
            self.target.unit == "USD",
            self.target.higher_better,
        )
    }
}

pub(crate) fn as_matrix(path: &MacroPath, values: &[f64]) -> Matrix {
    values
        .chunks_exact(path.names.len())
        .enumerate()
        .map(|(i, x)| (path.first + i as i32, x.to_vec()))
        .collect()
}

pub(crate) struct Residuals {
    pub rows: Matrix,
    pub columns: BTreeMap<(usize, bool), usize>,
    pub first: i32,
}

impl Residuals {
    pub fn new(end: i32) -> Self {
        Self {
            rows: Matrix::new(),
            columns: BTreeMap::new(),
            first: end,
        }
    }
    pub fn add(&mut self, eq: usize, pooled: bool, start: i32, errors: Series) {
        if errors.is_empty() {
            return;
        }
        self.first = self.first.min(start);
        let position = self.columns.len();
        self.columns.insert((eq, pooled), position);
        if position == 0 {
            self.rows = errors.into_iter().map(|(d, e)| (d, vec![e])).collect();
        } else {
            self.rows.retain(|t, row| {
                if let Some(&value) = errors.get(t) {
                    row.push(value);
                    true
                } else {
                    false
                }
            });
        }
    }

    pub fn draws(
        &self,
        snapshot: &Snapshot,
        path: &MacroPath,
        evidence: &mut DecisionResult,
    ) -> Result<distribution::ForecastPaths> {
        let simulation = snapshot
            .spec
            .simulation
            .as_ref()
            .ok_or_else(|| Error::Validation("Missing simulation configuration".into()))?;
        if evidence.dependence.is_none() {
            let innovations = path
                .innovations
                .chunks_exact(path.names.len())
                .rev()
                .zip(snapshot.history.keys().rev())
                .map(|(row, &t)| (t, row.to_vec()))
                .collect();
            evidence.dependence =
                Some(distribution::residual_dependence(&self.rows, &innovations)?);
        }
        let steps = usize::try_from(i64::from(snapshot.end) - i64::from(self.first) + 1)
            .map_err(|_| Error::Validation("Invalid simulation period span".into()))?;
        distribution::sample_paths(&path.mean, &path.covariance, &self.rows, steps, simulation)
    }
}

pub(crate) struct Simulation<'a> {
    pub spec: &'a crate::SimulationSpec,
    pub residuals: &'a Residuals,
    pub paths: &'a distribution::ForecastPaths,
    pub path: &'a MacroPath,
}

impl Simulation<'_> {
    pub fn predict(
        &self,
        eq: &Equation,
        index: usize,
        panel: Option<(&panel_forecast::Model, &str)>,
        periods: &[i32],
    ) -> Result<BTreeMap<i32, PredictiveDistribution>> {
        let &column = self
            .residuals
            .columns
            .get(&(index, panel.is_some()))
            .ok_or_else(|| {
                Error::Validation("No retained issuer residual history for simulation".into())
            })?;
        let last = eq
            .last
            .ok_or_else(|| Error::Validation("No prior borrower observation".into()))?;
        let end = periods
            .iter()
            .copied()
            .max()
            .ok_or_else(|| Error::Validation("No forecast period".into()))?;
        let mut outputs = vec![Vec::with_capacity(self.spec.replications); periods.len()];
        for draw in &self.paths.draws {
            let driver_matrix = as_matrix(self.path, &draw.macro_path);
            if let Some((model, sector)) = panel {
                for (&t, values) in periods.iter().zip(&mut outputs) {
                    let y = driver_matrix
                        .get(&t)
                        .ok_or_else(|| Error::Validation("Missing economic draw".into()))?;
                    values.push(eq.panel_point(model, sector, t, y).map(|v| {
                        v + draw.innovations[(t - self.residuals.first) as usize][column]
                    }));
                }
            } else {
                let shocks: Vec<_> = (last + 1..=end)
                    .map(|t| draw.innovations[(t - self.residuals.first) as usize][column])
                    .collect();
                let values = eq.predict(&driver_matrix, end, Some(&shocks));
                for (&period, out) in periods.iter().zip(&mut outputs) {
                    out.push(match &values {
                        Ok((pred, _)) => pred
                            .get(&period)
                            .copied()
                            .ok_or_else(|| Error::Validation("Missing simulated value".into())),
                        Err(e) => Err(Error::Internal(e.to_string())),
                    });
                }
            }
        }
        periods
            .iter()
            .zip(outputs)
            .map(|(&t, s)| {
                Ok((
                    t,
                    distribution::summarize(&s, self.paths.blocks, self.spec)?,
                ))
            })
            .collect()
    }
}
