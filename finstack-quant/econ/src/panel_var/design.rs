//! Common calendar support, Helmert transformation and instrument layout.
//!
//! The longest required history fixes the eligible equations for all
//! candidates. A missing date breaks the backward lag window and truncates the
//! forward mean. Keep the raw instrument layout aligned with each entity’s
//! transformed and optional level rows.

use super::types::{PanelVarData, PanelVarModel, PanelVarSpec, PanelVarTransform};
use crate::{
    check_names, check_work, check_workspace,
    dynamic_panel::{Equations, invalid},
    panel::sorted_rows,
};
use finstack_quant_core::Result;
use nalgebra::{DMatrix, DVector};
use std::{collections::BTreeMap, ops::Range};

pub(super) fn order(panel: &PanelVarData) -> Result<Vec<usize>> {
    let k = panel.names.len();
    if k < 2
        || panel.entities.len() != panel.values.len()
        || panel
            .values
            .iter()
            .any(|y| y.len() != k || y.iter().any(|value| !value.is_finite()))
    {
        return Err(invalid(
            "expected aligned finite vectors with at least two series",
        ));
    }
    check_workspace(panel.values.len().saturating_mul(k).saturating_mul(12))?;
    check_names(&panel.names, false)?;
    sorted_rows(&panel.entities, &panel.periods)
}

struct Date {
    position: usize,
    history: usize,
    end: usize,
}

pub(super) struct Sample {
    order: Vec<usize>,
    dates: Vec<Date>,
    groups: Vec<Range<usize>>,
}

impl Sample {
    pub(super) fn new(panel: &PanelVarData, history: usize) -> Result<Self> {
        let order = order(panel)?;
        let mut dates = Vec::new();
        let mut groups = Vec::new();
        let mut position = 0;
        for issuer in order.chunk_by(|&a, &b| panel.entities[a] == panel.entities[b]) {
            let start = dates.len();
            for run in
                issuer.chunk_by(|&a, &b| panel.periods[b].checked_sub(panel.periods[a]) == Some(1))
            {
                let end = position + run.len();
                dates.extend((history..run.len()).map(|h| Date {
                    position: position + h,
                    history: h,
                    end,
                }));
                position = end;
            }
            if start < dates.len() {
                groups.push(start..dates.len());
            }
        }
        if groups.is_empty() {
            return Err(invalid("no complete calendar runs support all models"));
        }
        Ok(Self {
            order,
            dates,
            groups,
        })
    }
}

pub(super) struct Design {
    pub(super) z: DMatrix<f64>,
    pub(super) instruments: Vec<String>,
    pub(super) names: Vec<String>,
    values: DMatrix<f64>,
    differences: Option<DMatrix<f64>>,
    rows: Vec<usize>,
    periods: Vec<i32>,
    groups: Vec<Range<usize>>,
    support: Vec<usize>,
    system: bool,
}

type DifferenceDesign = (DVector<f64>, DMatrix<f64>);

impl Design {
    pub(super) fn equation(&self, j: usize) -> (Equations, Option<DifferenceDesign>) {
        let split = |a: &DMatrix<f64>| {
            (
                a.column(j).into_owned(),
                a.columns(a.ncols() - self.names.len(), self.names.len())
                    .into_owned(),
            )
        };
        let (y, x) = split(&self.values);
        (
            Equations {
                y,
                x,
                z: self.z.clone(),
                rows: self.rows.clone(),
                groups: self.groups.clone(),
                periods: self.periods.clone(),
                support: self.support.clone(),
                system: self.system,
            },
            self.differences.as_ref().map(split),
        )
    }
}

// The deviation at t-1 is assigned to t, so both transforms use exactly
// the same lagged instruments. The backwards running mean restarts at gaps.
fn helmert(
    panel: &PanelVarData,
    sample: &Sample,
    model: PanelVarModel,
    values: &mut DMatrix<f64>,
    blocks: usize,
) {
    let k = panel.names.len();
    let mut means = vec![0.; (model.lags + 1) * k];
    for group in &sample.groups {
        for r in group.clone().rev() {
            let d = &sample.dates[r];
            let n = (d.end - d.position) as f64;
            let scale = (n / (n + 1.)).sqrt();
            let offset = group.start * (blocks - 1) + r;
            for (j, mean) in means.iter_mut().enumerate() {
                let pos = d.position - j / k;
                if d.position + 1 == d.end {
                    *mean = panel.values[sample.order[pos]][j % k];
                }
                let current = panel.values[sample.order[pos - 1]][j % k];
                let delta = current - *mean;
                values[(offset, j)] = scale * delta;
                *mean += delta / (n + 1.);
            }
        }
    }
}

pub(super) fn design(
    panel: &PanelVarData,
    spec: &PanelVarSpec,
    model: PanelVarModel,
    sample: &Sample,
) -> Result<Design> {
    let k = panel.names.len();
    let blocks = 1 + usize::from(spec.system);
    let m = blocks * sample.dates.len();
    let width = k * model.lags;
    check_work(
        m.saturating_mul(model.max_lag - model.min_lag + 1)
            .saturating_mul(k),
        "panel VAR instrument windows",
    )?;
    let mut keys = BTreeMap::new();
    let mut deepest = 0;
    for d in &sample.dates {
        let period = (!spec.collapse).then_some(panel.periods[sample.order[d.position]]);
        let depth = d.history.min(model.max_lag);
        deepest = deepest.max(depth);
        for lag in model.min_lag..=depth {
            keys.insert((false, period, lag), 0);
            if keys.len().saturating_mul(k) >= sample.groups.len() {
                return Err(invalid(
                    "more contributing issuers than instruments are required",
                ));
            }
        }
        if spec.system {
            keys.insert((true, period, 1), 0);
        }
    }
    let q = keys.len() * k;
    if deepest < model.max_lag || q < width || q >= sample.groups.len() {
        return Err(invalid(
            "unsupported lag, underidentification or excess panel instruments",
        ));
    }
    check_workspace(m.saturating_mul(q).saturating_mul(32))?;
    let fits = spec.models.len().saturating_add(spec.bootstrap.len());
    check_work(
        m.saturating_mul(q)
            .saturating_mul(q)
            .saturating_mul(k)
            .saturating_mul(fits),
        "panel VAR GMM",
    )?;
    let mut instruments = Vec::with_capacity(q);
    for (&(level, period, lag), index) in &mut keys {
        *index = instruments.len();
        let prefix = if level { "difference" } else { "level" };
        let suffix = period.map_or_else(String::new, |t| format!("@{t}"));
        instruments.extend(
            panel
                .names
                .iter()
                .map(|name| format!("{prefix}_{lag}{suffix}::{name}")),
        );
    }
    let names = (1..=model.lags)
        .flat_map(|lag| {
            panel
                .names
                .iter()
                .map(move |name| format!("lag_{lag}::{name}"))
        })
        .collect();
    let mut support = vec![0; q];
    let mut periods = vec![0; m];
    let mut rows = Vec::with_capacity(sample.dates.len());
    let mut groups = Vec::new();
    let mut values = DMatrix::zeros(m, width + k);
    let mut z = DMatrix::zeros(m, q);
    for g in &sample.groups {
        groups.push(g.start * blocks..g.end * blocks);
        for j in g.clone() {
            let d = &sample.dates[j];
            let r = g.start * (blocks - 1) + j;
            let level = r + g.len();
            let t = sample.order[d.position];
            let y = |lag: usize| &panel.values[sample.order[d.position - lag]];
            rows.push(t);
            periods[r] = panel.periods[t];
            let key = (!spec.collapse).then_some(periods[r]);
            for lag in 0..=model.lags {
                for v in 0..k {
                    values[(r, lag * k + v)] = y(lag)[v] - y(lag + 1)[v];
                    if spec.system {
                        values[(level, lag * k + v)] = y(lag)[v];
                    }
                }
            }
            for lag in model.min_lag..=model.max_lag.min(d.history) {
                let first = keys[&(false, key, lag)];
                for v in 0..k {
                    z[(r, first + v)] = y(lag)[v];
                    support[first + v] += 1;
                }
            }
            if spec.system {
                periods[level] = periods[r];
                let first = keys[&(true, key, 1)];
                for v in 0..k {
                    z[(level, first + v)] = y(1)[v] - y(2)[v];
                    support[first + v] += 1;
                }
            }
        }
    }
    let differences = if spec.transform == PanelVarTransform::Fod {
        let fd = values.clone();
        helmert(panel, sample, model, &mut values, blocks);
        Some(fd)
    } else {
        None
    };
    Ok(Design {
        z,
        instruments,
        names,
        values,
        differences,
        rows,
        periods,
        groups,
        support,
        system: spec.system,
    })
}
