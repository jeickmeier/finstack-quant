//! Stationarity transformations restart on every unit, missing cell and calendar gap.
//!
//! An output cell inherits the latest release day in its difference window.
//! The two-sided HP decomposition has a separate availability grid because
//! every fitted component can depend on the entire uninterrupted spell.

use super::{
    prepare::{invalid, summary},
    types::*,
};
use crate::{HpSpec, check_workspace, hp, inverse_transform, transform};
use finstack_quant_core::Result;
use std::collections::BTreeMap;

pub(super) fn units(code: u8, unit: &str) -> String {
    match code {
        4 => format!("ln({unit})"),
        5 | 6 => "log points".into(),
        7 => "decimal growth change".into(),
        _ => unit.into(),
    }
}

pub(super) fn analyze(
    fit: &mut PreparationFit,
    j: usize,
    column: &PreparationColumn,
    source: String,
    dates: &[Vec<i32>],
) -> Result<()> {
    let sample = &fit.calendar.sample;
    let rows = &sample.rows;
    let code = column.code;
    let lost = match code {
        1 | 4 => 0,
        2 | 5 => 1,
        _ => 2,
    };
    let name = &sample.names[j];
    let mut components = column.hp_lambda.map(|lambda| PreparedComponents {
        lambda,
        trend: vec![None; rows.len()],
        cycle: vec![None; rows.len()],
        usable: vec![None; rows.len()],
    });
    let mut start = 0;
    while start < rows.len() {
        if rows[start].values[j].is_none() {
            start += 1;
            continue;
        }
        let mut end = start + 1;
        while end < rows.len()
            && rows[end].entity == rows[start].entity
            && rows[end - 1].period.checked_add(1) == Some(rows[end].period)
            && rows[end].values[j].is_some()
        {
            end += 1;
        }
        let spell = &rows[start..end];
        let levels: Vec<_> = spell.iter().filter_map(|r| r.values[j]).collect();
        if code >= 4 && levels.iter().any(|&x| x <= 0.) {
            return Err(invalid(
                "stationarity codes 4 through 7 require positive levels",
            ));
        }
        if levels.len() > lost {
            let values = transform(&levels, code)?;
            for (i, &x) in (start + lost..end).zip(&values) {
                fit.matrix[i][j] = Some(x);
                fit.usable[i][j] = dates[i - lost..=i].iter().map(|d| d[j]).max();
            }
            fit.paths.push(RestorationPath {
                name: name.clone(),
                entity: rows[start].entity.clone(),
                unit: column.unit.clone(),
                code,
                anchors: levels[..lost].to_vec(),
                first: rows[start + lost].period,
                values,
            });
        }
        if let Some(c) = components.as_mut()
            && levels.len() >= 3
        {
            let usable = dates[start..end].iter().map(|d| d[j]).max();
            let result = hp(&HpSpec {
                y: levels,
                periods: Some(spell.iter().map(|r| r.period).collect()),
                lambda: c.lambda,
                iterations: 1,
            })?;
            for (i, (&trend, &cycle)) in (start..end).zip(result.trend.iter().zip(&result.cycle)) {
                c.trend[i] = Some(trend);
                c.cycle[i] = Some(cycle);
                c.usable[i] = usable;
            }
        }
        start = end;
    }
    let missing = sample
        .source_rows
        .iter()
        .copied()
        .filter(|&i| column.cell(i).is_none())
        .collect();
    let dropped = sample
        .source_rows
        .iter()
        .enumerate()
        .filter_map(|(i, &r)| fit.matrix[i][j].is_none().then_some(r))
        .collect();
    fit.variables.push(PreparedVariable {
        source,
        name: name.clone(),
        unit: column.unit.clone(),
        transformed_unit: units(code, &column.unit),
        description: column.description.clone(),
        code,
        missing,
        dropped,
        summary: summary(fit.matrix.iter().map(|row| row[j]))?,
        components,
    });
    Ok(())
}

/// Reconstruct separate labelled level histories and forecasts from dated transformations.
///
/// # Arguments
///
/// * `spec` - Supply a [`crate::RestorationSpec`] with one nonempty path per
///   entity, variable and uninterrupted spell. Reuse [`crate::PreparationFit::paths`]
///   or supply the original level anchors immediately before each first
///   transformed period, oldest first. Codes 1 and 4 take no anchors,
///   2 and 5 take one, and 3, 6 and 7 take two. Keep each variable's unit
///   and code fixed across entities. To extend the series, append consecutive
///   forecasts in transformed units. Paths for the same entity and variable
///   must have disjoint output periods.
///
/// # Returns
///
/// A separate path in original units for each input, in request order.
/// The first period is the first transformed observation. Each output
/// period has one level, including any appended forecasts. The anchor
/// levels initialize inversion and are excluded from the returned series.
///
/// # Errors
///
/// Rejects inconsistent labels, units or codes, duplicate periods for one entity and
/// variable, empty paths, incorrect anchors, unrepresentable dates or invalid levels.
pub fn restore_sample(spec: &RestorationSpec) -> Result<RestorationFit> {
    if spec.paths.is_empty() {
        return Err(invalid("at least one restoration path required"));
    }
    let cells = spec
        .paths
        .iter()
        .fold(0usize, |sum, p| sum.saturating_add(p.values.len()));
    check_workspace(
        cells
            .saturating_mul(8)
            .saturating_add(spec.paths.len().saturating_mul(40)),
    )?;
    let mut paths = Vec::with_capacity(spec.paths.len());
    let mut metadata = BTreeMap::new();
    let mut ordered = Vec::with_capacity(spec.paths.len());
    for p in &spec.paths {
        if p.name.trim().is_empty()
            || p.entity.trim().is_empty()
            || p.unit.trim().is_empty()
            || p.values.is_empty()
        {
            return Err(invalid(
                "nonempty named and dated restoration paths required",
            ));
        }
        let definition = (p.unit.as_str(), p.code);
        if metadata
            .insert(p.name.as_str(), definition)
            .is_some_and(|old| old != definition)
        {
            return Err(invalid(
                "one variable cannot change unit or code between paths",
            ));
        }
        let last = u32::try_from(p.values.len() - 1)
            .ok()
            .and_then(|d| p.first.checked_add_unsigned(d))
            .ok_or_else(|| invalid("restored period overflow"))?;
        if p.anchors.len() > 2
            || p.first
                .checked_sub_unsigned(p.anchors.len() as u32)
                .is_none()
        {
            return Err(invalid("invalid anchor range"));
        }
        ordered.push((p.entity.as_str(), p.name.as_str(), p.first, last));
        paths.push(RestoredPath {
            entity: p.entity.clone(),
            name: p.name.clone(),
            unit: p.unit.clone(),
            levels: inverse_transform(&p.values, p.code, &p.anchors)?,
            periods: (p.first..=last).collect(),
        });
    }
    ordered.sort_unstable();
    if ordered
        .windows(2)
        .any(|r| r[0].0 == r[1].0 && r[0].1 == r[1].1 && r[0].3 >= r[1].2)
    {
        return Err(invalid("overlapping restoration periods"));
    }
    Ok(RestorationFit { paths })
}
