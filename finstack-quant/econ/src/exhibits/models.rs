//! Conditional paths, decompositions and coefficient curves.
//!
//! Use observation labels for forecasts and state labels for latent paths.
//! Quantile curves retain the stored probability grid and any marginal
//! bootstrap endpoints.

use super::{
    adapters::{Coordinates, axis, plain, row},
    layout::{budget, bytes, invalid},
    paths::Table,
    types::*,
};
use crate::{ConditionalVarFit, KalmanFit, QuantileFit, StaticFactorFit, check_names};
use finstack_quant_core::Result;

pub(super) fn block(
    model: &'static str,
    view: &'static str,
    first: f64,
    n: usize,
    columns: &[(&str, &str, &[f64])],
) -> Result<Coordinates> {
    let text = columns.iter().fold(0usize, |total, (name, unit, _)| {
        total.saturating_add(name.len()).saturating_add(unit.len())
    });
    budget(columns.len(), columns.len().saturating_mul(n), text)?;
    let rows = columns
        .iter()
        .map(|(name, unit, values)| plain(name, unit, axis(first, n), values))
        .collect::<Result<_>>()?;
    Ok((model, view, rows))
}

pub(super) fn scenarios(f: &ConditionalVarFit, units: &[String]) -> Result<Coordinates> {
    let base = f
        .paths
        .first()
        .ok_or_else(|| invalid("missing scenario paths"))?;
    let n = base.names.len();
    if n == 0 || !base.mean.len().is_multiple_of(n) {
        return Err(invalid("misaligned quarterly means"));
    }
    let count = f.paths.len();
    let mut text = bytes(&base.names)
        .saturating_add(bytes(units))
        .saturating_mul(count);
    for path in &f.paths {
        text = text.saturating_add(path.name.len().saturating_mul(n));
    }
    budget(
        count.saturating_mul(n),
        count.saturating_mul(base.mean.len()),
        text,
    )?;
    let table = Table {
        names: &base.names,
        units,
        shocks: &[],
        dates: None,
        steps: base.mean.len() / n,
    };
    let mut rows = vec![];
    for path in &f.paths {
        if path.names != base.names || path.first != base.first {
            return Err(invalid(
                "scenario paths must share driver order and starting quarter",
            ));
        }
        for mut series in table.paths(f64::from(path.first), false, &path.mean, None)? {
            series.group = Some(path.name.clone());
            rows.push(series);
        }
    }
    Ok(("conditional_var", "forecast", rows))
}

pub(super) fn states(
    model: &'static str,
    fit: &KalmanFit,
    names: &[String],
    units: &[String],
    view: ExhibitStateView,
) -> Result<Coordinates> {
    use ExhibitStateView::*;
    let (label, values) = match view {
        Predicted => ("predicted", &fit.predicted_mean),
        Filtered => ("filtered", &fit.filtered_mean),
        Smoothed => ("smoothed", &fit.smoothed_mean),
        Forecast => ("forecast", &fit.forecast_mean),
    };
    let forecast = view == Forecast;
    if names.is_empty() || names.len() != if forecast { fit.series } else { fit.states } {
        return Err(invalid(
            "name count does not match state or forecast dimension",
        ));
    }
    let table = Table {
        names,
        units,
        shocks: &[],
        dates: None,
        steps: if forecast {
            values.len() / names.len()
        } else {
            fit.periods
        },
    };
    Ok((
        model,
        label,
        table.paths(if forecast { 1. } else { 0. }, false, values, None)?,
    ))
}

pub(super) fn probabilities<T: AsRef<[f64]>>(
    model: &'static str,
    states: usize,
    first: usize,
    periods: Option<&[i32]>,
    predicted: &[T],
    filtered: &[T],
    smoothed: &[T],
) -> Result<Coordinates> {
    let n = predicted.len();
    let count = states.saturating_mul(3);
    budget(count, n.saturating_mul(count), count.saturating_mul(48))?;
    if states == 0 || periods.is_some_and(|v| v.len() != n) {
        return Err(invalid("misaligned modeled dates or missing states"));
    }
    let x = match periods {
        Some(dates) => dates.iter().map(|&i| f64::from(i)).collect(),
        None => axis(first as f64, n),
    };
    let mut rows = Vec::with_capacity(count);
    for (group, data) in [
        ("predicted", predicted),
        ("filtered", filtered),
        ("smoothed", smoothed),
    ] {
        if data.len() != n || data.iter().any(|v| v.as_ref().len() != states) {
            return Err(invalid(
                "state probabilities must align with dates and states",
            ));
        }
        for j in 0..states {
            let mut series = row(
                &format!("state {}", j + 1),
                "probability",
                x.clone(),
                data.iter().map(|v| Some(v.as_ref()[j])).collect(),
            );
            series.group = Some(group.into());
            rows.push(series);
        }
    }
    Ok((model, "probabilities", rows))
}

pub(super) fn quantiles(f: &QuantileFit, units: &[String]) -> Result<Coordinates> {
    let n = f.names.len();
    let steps = f.quantiles.len();
    let cells = n.saturating_mul(steps);
    budget(n, cells, bytes(&f.names).saturating_add(bytes(units)))?;
    if n == 0
        || n != units.len()
        || steps != f.coefficients.len()
        || f.coefficients.iter().any(|v| v.len() != n)
        || f.quantiles.iter().any(|&p| !(0. < p && p < 1.))
    {
        return Err(invalid(
            "quantile probabilities, terms and units must align",
        ));
    }
    check_names(&f.names, false)?;
    let limits = match &f.uncertainty {
        None => None,
        Some(b) => match (&b.lower, &b.upper) {
            (None, None) => None,
            (Some(lo), Some(hi)) if lo.len() == cells && hi.len() == cells => {
                Some((b.level, lo, hi))
            }
            _ => return Err(invalid("incomplete quantile bootstrap limits")),
        },
    };
    let mut rows = vec![];
    for (j, (term, unit)) in f.names.iter().zip(units).enumerate() {
        let mut series = row(
            term,
            unit,
            f.quantiles.clone(),
            f.coefficients.iter().map(|v| Some(v[j])).collect(),
        );
        series.band = limits.map(|(level, lo, hi)| ExhibitBand {
            kind: ExhibitInterval::Confidence,
            level: Some(level),
            lower: lo.iter().skip(j).step_by(n).copied().map(Some).collect(),
            upper: hi.iter().skip(j).step_by(n).copied().map(Some).collect(),
        });
        rows.push(series);
    }
    Ok(("quantile", "coefficients", rows))
}

pub(super) fn factors(f: &StaticFactorFit, units: &[String]) -> Result<Coordinates> {
    let n = f.names.len();
    let steps = f.scores.len();
    let count = n.saturating_mul(2);
    budget(
        count,
        count.saturating_mul(steps),
        bytes(&f.names)
            .saturating_add(bytes(units))
            .saturating_add(n.saturating_mul(9))
            .saturating_mul(2),
    )?;
    if n == 0 || n != units.len() {
        return Err(invalid("missing factor series or units"));
    }
    check_names(&f.names, false)?;
    let mut rows = vec![];
    for (group, data) in [("common", &f.common), ("residuals", &f.residuals)] {
        if data.len() != steps || data.iter().any(|v| v.len() != n) {
            return Err(invalid("misaligned factor reconstruction"));
        }
        for (j, (name, unit)) in f.names.iter().zip(units).enumerate() {
            let mut series = row(
                name,
                unit,
                axis(0., steps),
                data.iter().map(|v| Some(v[j])).collect(),
            );
            series.group = Some(group.into());
            rows.push(series);
        }
    }
    Ok(("static_factor", "components", rows))
}
