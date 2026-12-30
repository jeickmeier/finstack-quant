//! Forecasts and policy paths with stored dates, units and uncertainty.
//!
//! Forecast leads, scenario dates and scheduled replay periods come from
//! different source axes. Missing intervals and failed attempts retain their
//! positions for the renderer.

use super::{
    adapters::{Coordinates, axis, plain, row},
    diagnostics::aligned,
    layout::{budget, bytes, invalid},
    paths::{Limits, Table},
    types::*,
};
use crate::{ArdlBoundsFit, ArdlSimulation, CounterfactualFit, RiskReplay, TransitionFit, VarSpec};
use finstack_quant_core::Result;

pub(super) fn predictive(
    model: &'static str,
    spec: &VarSpec,
    units: &[String],
    lower: &[f64],
    median: &[f64],
    upper: &[f64],
) -> Result<Coordinates> {
    let table = Table {
        names: &spec.names,
        units,
        shocks: &[],
        dates: None,
        steps: spec.horizon,
    };
    let limits = Limits {
        kind: ExhibitInterval::Prediction,
        level: Some(0.8),
        lower,
        upper,
    };
    Ok((
        model,
        "predictive_median",
        table.paths(1., false, median, Some(limits))?,
    ))
}

pub(super) fn transition(f: &TransitionFit, units: &[String]) -> Result<Coordinates> {
    let n = f.dates.len();
    let k = f.variables.len();
    budget(
        k,
        n.saturating_mul(k),
        bytes(&f.variables).saturating_add(bytes(units)),
    )?;
    aligned(&f.path, n, k)?;
    if units.len() != k || f.dates.iter().copied().ne(0..n) {
        return Err(invalid(
            "transition requires one unit per variable and consecutive dates from zero",
        ));
    }
    let rows = f
        .variables
        .iter()
        .zip(units)
        .enumerate()
        .map(|(j, (name, unit))| {
            row(
                name,
                unit,
                axis(0., n),
                f.path.iter().map(|v| Some(v[j])).collect(),
            )
        })
        .collect();
    Ok(("transition", "levels", rows))
}

pub(super) fn shifts(f: &CounterfactualFit) -> Result<Coordinates> {
    let k = f.instruments.len();
    let n = f.plans.len().saturating_add(1);
    budget(
        k,
        n.saturating_mul(k),
        bytes(&f.instruments).saturating_add(bytes(&f.units)),
    )?;
    if k == 0
        || f.units.len() != k
        || f.shifts.len() != k
        || f.plans.iter().any(|p| p.shifts.len() != k)
    {
        return Err(invalid(
            "policy decisions must match the instrument and unit axes",
        ));
    }
    let dates: Vec<_> = std::iter::once(f64::from(f.decision))
        .chain(f.plans.iter().map(|p| f64::from(p.decision)))
        .collect();
    let rows = f
        .instruments
        .iter()
        .zip(&f.units)
        .enumerate()
        .map(|(j, (name, unit))| {
            let values = std::iter::once(Some(f.shifts[j]))
                .chain(f.plans.iter().map(|p| Some(p.shifts[j])))
                .collect();
            row(name, unit, dates.clone(), values)
        })
        .collect();
    Ok(("counterfactual", "shifts", rows))
}

pub(super) fn multipliers(f: &ArdlBoundsFit, units: &[String]) -> Result<Coordinates> {
    let n = f.multipliers.first().map_or(0, Vec::len);
    let k = f.names.len();
    budget(
        k,
        n.saturating_mul(k),
        bytes(&f.names).saturating_add(bytes(units)),
    )?;
    aligned(&f.multipliers, k, n)?;
    if units.len() != k {
        return Err(invalid("supply one multiplier unit per expanded driver"));
    }
    let rows = f
        .names
        .iter()
        .zip(units)
        .zip(&f.multipliers)
        .map(|((name, unit), values)| plain(name, unit, axis(0., n), values))
        .collect::<Result<_>>()?;
    Ok(("ardl_bounds", "multipliers", rows))
}

pub(super) fn simulation(f: &ArdlSimulation, variable: &str, unit: &str) -> Result<Coordinates> {
    budget(1, f.steps.len(), variable.len().saturating_add(unit.len()))?;
    if f.steps
        .iter()
        .any(|r| r.p50.is_some() != r.p10.is_some() || r.p50.is_some() != r.p90.is_some())
    {
        return Err(invalid(
            "simulated prediction percentiles must be available together",
        ));
    }
    let mut s = row(
        variable,
        unit,
        f.steps.iter().map(|r| f64::from(r.period)).collect(),
        f.steps.iter().map(|r| r.p50).collect(),
    );
    s.band = Some(ExhibitBand {
        kind: ExhibitInterval::Prediction,
        level: Some(0.8),
        lower: f.steps.iter().map(|r| r.p10).collect(),
        upper: f.steps.iter().map(|r| r.p90).collect(),
    });
    Ok(("ardl_simulation", "predictive_median", vec![s]))
}

pub(super) fn replay(f: &RiskReplay, unit: &str) -> Result<Coordinates> {
    let n = f.forecasts.len();
    budget(3, n.saturating_mul(3), unit.len().saturating_mul(3))?;
    let series = |group: &str, value: fn(&crate::RiskAttempt) -> Option<f64>| {
        let mut s = row(
            "outcome",
            unit,
            f.forecasts.iter().map(|r| f64::from(r.period)).collect(),
            f.forecasts.iter().map(value).collect(),
        );
        s.group = Some(group.into());
        s
    };
    let mut rows = vec![
        series("actual", |v| Some(v.actual)),
        series("var", |v| v.var),
    ];
    if f.forecasts.iter().any(|v| v.es.is_some()) {
        rows.push(series("es", |v| v.es));
    }
    Ok(("risk_replay", "forecast", rows))
}
