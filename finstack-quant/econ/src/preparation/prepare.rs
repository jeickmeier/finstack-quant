//! Input normalization and vintage-first orchestration.
use super::{repairs::repair, transforms::analyze, types::*, views::check_output_names};
use crate::{
    CalendarSpec, SampleRow, SampleSpec, calendar_sample, check_finite, check_names,
    check_workspace,
};
use finstack_quant_core::{
    Error, Result,
    math::stats::{mean, median, std_dev},
};
use std::collections::BTreeMap;

pub(super) fn invalid(message: &str) -> Error {
    Error::Validation(format!("Sample preparation: {message}"))
}

impl PreparationColumn {
    fn validate(&self, n: usize) -> Result<()> {
        let length = match &self.values {
            PreparationValues::Float(v) => {
                check_finite(v.iter().flatten())?;
                v.len()
            }
            PreparationValues::Integer(v) => {
                if v.iter()
                    .flatten()
                    .any(|&x| x.unsigned_abs() > 9_007_199_254_740_991)
                {
                    return Err(invalid("integer outside cross-host exact range"));
                }
                v.len()
            }
            PreparationValues::Boolean(v) => v.len(),
        };
        if length != n || self.present.as_ref().is_some_and(|p| p.len() != n) {
            return Err(invalid(
                "column length or presence mask differs from row count",
            ));
        }
        if self.unit.trim().is_empty()
            || self
                .description
                .as_ref()
                .is_some_and(|x| x.trim().is_empty())
            || self.rename.as_ref().is_some_and(|x| x.trim().is_empty())
            || !(1..=7).contains(&self.code)
            || self.hp_lambda.is_some_and(|x| !x.is_finite() || x < 0.)
        {
            return Err(invalid(
                "invalid metadata, transformation code or HP penalty",
            ));
        }
        if let Some(mask) = &self.present
            && mask
                .iter()
                .enumerate()
                .any(|(i, &b)| b && self.cell(i).is_none())
        {
            return Err(invalid("null cell cannot be marked present"));
        }
        Ok(())
    }

    pub(super) fn cell(&self, i: usize) -> Option<f64> {
        if self.present.as_ref().is_some_and(|p| !p[i]) {
            return None;
        }
        match &self.values {
            PreparationValues::Float(v) => v[i],
            PreparationValues::Integer(v) => v[i].map(|x| x as f64),
            PreparationValues::Boolean(v) => v[i].map(|x| f64::from(u8::from(x))),
        }
    }
}

pub(super) fn summary(
    values: impl ExactSizeIterator<Item = Option<f64>>,
) -> Result<PreparationSummary> {
    let n = values.len();
    let v: Vec<_> = values.flatten().collect();
    Ok(PreparationSummary {
        count: v.len(),
        missing: n - v.len(),
        mean: mean(&v)?,
        median: median(&v)?,
        std_dev: std_dev(&v)?,
        min: v.iter().copied().reduce(f64::min),
        max: v.iter().copied().reduce(f64::max),
    })
}

fn groups(sample: &crate::Sample) -> Result<Vec<PreparationGroup>> {
    let chunks: BTreeMap<_, _> = sample
        .rows
        .chunk_by(|a, b| a.entity == b.entity)
        .map(|rows| (rows[0].entity.as_str(), rows))
        .collect();
    sample
        .peers
        .iter()
        .map(|entity| {
            let rows = chunks.get(entity.as_str()).copied().unwrap_or(&[]);
            let first = rows.first().map(|r| r.period);
            let last = rows.last().map(|r| r.period);
            let gaps = first
                .zip(last)
                .map_or(0, |(x, y)| y.abs_diff(x) - (rows.len() - 1) as u32);
            let summaries = (0..sample.names.len())
                .map(|j| summary(rows.iter().map(|r| r.values[j])))
                .collect::<Result<_>>()?;
            Ok(PreparationGroup {
                entity: entity.clone(),
                first,
                last,
                gaps,
                count: rows.len(),
                summaries,
            })
        })
        .collect()
}

fn source_names(s: &PreparationSpec) -> Result<Vec<String>> {
    let n = s.rows.len();
    let k = s.columns.len();
    // A fragmented panel can emit one inversion path per cell. Bound
    // replicated names and units as well as the fixed-size path records.
    let labels = s.columns.iter().fold(0usize, |size, (key, c)| {
        size.saturating_add(c.rename.as_ref().unwrap_or(key).len())
            .saturating_add(c.unit.len())
    });
    let entities = s
        .rows
        .iter()
        .fold(0usize, |size, r| size.saturating_add(r.entity.len()));
    let repeated = labels
        .saturating_mul(n)
        .saturating_add(entities.saturating_mul(k));
    check_workspace(
        n.saturating_mul(k.saturating_mul(100).saturating_add(128))
            .saturating_add(repeated.div_ceil(size_of::<f64>()))
            .saturating_add(
                s.peers
                    .len()
                    .saturating_mul(k.saturating_mul(24).saturating_add(8)),
            )
            .saturating_add(s.select.len().saturating_mul(8)),
    )?;
    if n == 0 || k == 0 || s.select.len() > k {
        return Err(invalid("rows, columns and valid selection required"));
    }
    check_names(&s.peers, false)?;
    for row in &s.rows {
        if row.label.as_ref().is_some_and(|x| x.trim().is_empty()) {
            return Err(invalid("observation labels cannot be blank"));
        }
    }
    let all: Vec<_> = s.columns.keys().cloned().collect();
    check_names(&all, false)?;
    for column in s.columns.values() {
        column.validate(n)?;
    }
    let width = if s.select.is_empty() {
        k
    } else {
        s.select.len()
    };
    if let PreparationMissing::Factors { rank } = s.missing
        && (rank == 0 || rank >= width)
    {
        return Err(invalid(
            "factor rank must be positive and below the selected column count",
        ));
    }
    if s.select.is_empty() {
        return Ok(all);
    }
    check_names(&s.select, false)?;
    if s.select.iter().any(|x| !s.columns.contains_key(x)) {
        return Err(invalid("unknown column selected"));
    }
    Ok(s.select.clone())
}

/// Freeze dated releases before fitting any repairs, filters or stationarity transformations.
///
/// # Arguments
///
/// * `spec` - Original-order typed columns and observation keys, fixed peers and inclusive
///   period and day cutoffs. Selection precedes renaming. Missing observations remain null
///   unless explicitly repaired. Common-sample deletion acts on the dense view only.
///
/// # Errors
///
/// Rejects invalid keys, units, shapes, masks, nonfinite data, unsafe integers,
/// invalid transformation domains, failed factor repairs or excessive work.
pub fn prepare_sample(spec: &PreparationSpec) -> Result<PreparationFit> {
    let sources = source_names(spec)?;
    let cols: Vec<_> = sources.iter().map(|x| &spec.columns[x]).collect();
    let names: Vec<_> = sources
        .iter()
        .zip(&cols)
        .map(|(x, c)| c.rename.as_ref().unwrap_or(x).clone())
        .collect();
    check_output_names(&names)?;
    let mut calendar_spec = CalendarSpec {
        frequency: spec.frequency,
        origin: spec.origin,
        sample: SampleSpec {
            names,
            units: cols.iter().map(|c| c.unit.clone()).collect(),
            peers: spec.peers.clone(),
            data_cutoff: spec.data_cutoff,
            as_of: spec.as_of,
            lag: spec.lag,
            lead: spec.lead,
            rows: spec
                .rows
                .iter()
                .enumerate()
                .map(|(i, row)| SampleRow {
                    id: row.id.clone(),
                    entity: row.entity.clone(),
                    period: row.period,
                    period_end: row.period_end,
                    available: row.available,
                    revision: row.revision,
                    values: cols.iter().map(|c| c.cell(i)).collect(),
                })
                .collect(),
        },
    };
    let mut calendar = calendar_sample(&calendar_spec)?;
    let repairs = repair(&calendar.sample, spec.missing)?;
    let mut dates: Vec<_> = calendar
        .sample
        .rows
        .iter()
        .map(|r| vec![r.available; cols.len()])
        .collect();
    if !repairs.is_empty() {
        for item in &repairs {
            calendar_spec.sample.rows[item.source_row].values[item.column] = Some(item.value);
            let i = calendar.sample.positions[item.source_row]
                .ok_or_else(|| invalid("ineligible repair"))?;
            dates[i][item.column] = item.usable;
        }
        // Reuse the exact-period lag, lead and difference engine, preserving both permutations.
        calendar = calendar_sample(&calendar_spec)?;
    }
    let sample = &calendar.sample;
    let labels = sample
        .source_rows
        .iter()
        .map(|&i| spec.rows[i].label.clone())
        .collect();
    let groups = groups(sample)?;
    let balanced = groups.iter().all(|g| {
        g.count > 0 && g.gaps == 0 && g.first == groups[0].first && g.last == groups[0].last
    });
    let uses_future =
        repairs.iter().any(|r| r.uses_future) || cols.iter().any(|c| c.hp_lambda.is_some());
    let mut fit = PreparationFit {
        labels,
        groups,
        balanced,
        repairs,
        uses_future,
        matrix: vec![vec![None; cols.len()]; sample.rows.len()],
        usable: vec![vec![None; cols.len()]; sample.rows.len()],
        paths: vec![],
        variables: vec![],
        retained: vec![],
        dense: None,
        calendar,
    };
    for (j, source) in sources.into_iter().enumerate() {
        analyze(&mut fit, j, cols[j], source, &dates)?;
    }
    fit.retained = fit
        .matrix
        .iter()
        .enumerate()
        .filter_map(|(i, row)| {
            (!spec.common_sample || row.iter().all(Option::is_some)).then_some(i)
        })
        .collect();
    fit.dense = fit
        .retained
        .iter()
        .map(|&i| fit.matrix[i].iter().copied().collect::<Option<Vec<_>>>())
        .collect();
    Ok(fit)
}
