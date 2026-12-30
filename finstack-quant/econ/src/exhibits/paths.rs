//! Date-major impulse, forecast and event-time result adapters.
//!
//! Impulse paths start on impact. Forecast levels and variance shares
//! start one step ahead. The adapter keeps shock and response indices
//! separate when unpacking the stored arrays.

use super::{
    adapters::{Coordinates, axis, row},
    layout::{budget, bytes, invalid},
    types::*,
};
use crate::{DynamicsFit, ShockFit, VarFit, check_names};
use finstack_quant_core::Result;

pub(super) struct Table<'a> {
    pub(super) names: &'a [String],
    pub(super) units: &'a [String],
    pub(super) shocks: &'a [String],
    pub(super) dates: Option<&'a [i32]>,
    pub(super) steps: usize,
}

#[derive(Clone, Copy)]
pub(super) struct Limits<'a> {
    pub(super) kind: ExhibitInterval,
    pub(super) level: Option<f64>,
    pub(super) lower: &'a [f64],
    pub(super) upper: &'a [f64],
}

impl Table<'_> {
    fn width(&self) -> Result<usize> {
        let n = self.names.len();
        let k = self.shocks.len().max(1);
        let width = n.saturating_mul(k);
        let text = bytes(self.names)
            .saturating_add(bytes(self.units))
            .saturating_mul(k)
            .saturating_add(bytes(self.shocks).saturating_mul(n));
        budget(width, self.steps.saturating_mul(width), text)?;
        if width == 0
            || self.steps == 0
            || self.units.len() != n
            || self
                .units
                .iter()
                .any(|u| u.trim().is_empty() || u.contains('\0'))
            || self.dates.is_some_and(|v| v.len() != self.steps)
        {
            return Err(invalid("empty or misaligned variable, unit or time axis"));
        }
        check_names(self.names, false)?;
        check_names(self.shocks, false)?;
        Ok(width)
    }

    pub(super) fn paths<T: Copy + Into<Option<f64>>>(
        &self,
        start: f64,
        shares: bool,
        values: &[T],
        limits: Option<Limits<'_>>,
    ) -> Result<Vec<ExhibitSeries>> {
        let width = self.width()?;
        if values.len() != width * self.steps
            || limits
                .is_some_and(|b| b.lower.len() != values.len() || b.upper.len() != values.len())
        {
            return Err(invalid("misaligned time by variable by shock block"));
        }
        // Policy requests can permute dates. Apply one calendar permutation
        // to every ordinate and both limits, preserving shock and outcome order.
        let mut order: Vec<_> = (0..self.steps).collect();
        let x = if let Some(dates) = self.dates {
            order.sort_unstable_by_key(|&i| dates[i]);
            order.iter().map(|&i| f64::from(dates[i])).collect()
        } else {
            axis(start, self.steps)
        };
        let k = self.shocks.len().max(1);
        let mut rows = Vec::with_capacity(width);
        for c in 0..width {
            let unit = if shares {
                "fraction"
            } else {
                &self.units[c / k]
            };
            let indices = order.iter().map(|&i| i * width + c);
            let mut s = row(
                &self.names[c / k],
                unit,
                x.clone(),
                indices.clone().map(|i| values[i].into()).collect(),
            );
            s.shock = self.shocks.get(c % k).cloned();
            s.band = limits.map(|b| ExhibitBand {
                kind: b.kind,
                level: b.level,
                lower: indices.clone().map(|i| Some(b.lower[i])).collect(),
                upper: indices.map(|i| Some(b.upper[i])).collect(),
            });
            rows.push(s);
        }
        Ok(rows)
    }
}

pub(super) fn shocks(
    f: &ShockFit,
    units: &[String],
    view: ExhibitShockView,
) -> Result<Coordinates> {
    use ExhibitShockView::*;
    let names = &f.spec.names;
    let response = matches!(view, Response | GeneralizedResponse);
    let mut table = Table {
        names,
        units,
        shocks: names,
        dates: None,
        steps: f.spec.horizon.saturating_add(usize::from(response)),
    };
    let (label, values, limits) = match view {
        Response => (
            if f.cumulative {
                "cumulative_response"
            } else {
                "response"
            },
            &f.responses,
            f.intervals.as_ref().map(|b| Limits {
                kind: ExhibitInterval::Confidence,
                level: Some(b.level),
                lower: &b.response_lower,
                upper: &b.response_upper,
            }),
        ),
        Fevd => (
            "fevd",
            &f.fevd,
            f.intervals.as_ref().map(|b| Limits {
                kind: ExhibitInterval::Confidence,
                level: Some(b.level),
                lower: &b.fevd_lower,
                upper: &b.fevd_upper,
            }),
        ),
        GeneralizedResponse => (
            if f.cumulative {
                "cumulative_generalized_response"
            } else {
                "generalized_response"
            },
            &f.generalized_responses,
            None,
        ),
        GeneralizedFevd => ("generalized_fevd", &f.generalized, None),
        NormalizedFevd => ("normalized_fevd", &f.normalized, None),
        History => {
            let h = f
                .history
                .as_ref()
                .ok_or_else(|| invalid("no historical decomposition"))?;
            table.dates = Some(&h.periods);
            table.steps = h.periods.len();
            let mut rows = table.paths(0., false, &h.contributions, None)?;
            for s in &mut rows {
                s.group = Some("contributions".into());
            }
            table.shocks = &[];
            for (group, values) in [
                ("initial", &h.initial),
                ("deterministic", &h.deterministic),
                ("observations", &h.observations),
            ] {
                let mut terms = table.paths(0., false, values, None)?;
                for s in &mut terms {
                    s.group = Some(group.into());
                }
                rows.extend(terms);
            }
            return Ok(("shocks", "history", rows));
        }
    };
    Ok((
        "shocks",
        label,
        table.paths(if response { 0. } else { 1. }, !response, values, limits)?,
    ))
}

pub(super) fn var(f: &VarFit, units: &[String], view: ExhibitDynamicView) -> Result<Coordinates> {
    use ExhibitDynamicView::*;
    let names = &f.spec.names;
    let table = Table {
        names,
        units,
        shocks: if view == Forecast { &[] } else { names },
        dates: None,
        steps: f.spec.horizon.saturating_add(usize::from(view == Response)),
    };
    let (label, values) = match view {
        Response => ("response", &f.irf),
        Fevd => ("fevd", &f.fevd),
        Forecast => ("forecast", &f.forecasts),
    };
    Ok((
        "var",
        label,
        table.paths(
            if view == Response { 0. } else { 1. },
            view == Fevd,
            values,
            None,
        )?,
    ))
}

pub(super) fn dynamics(
    f: &DynamicsFit,
    units: &[String],
    view: ExhibitDynamicView,
) -> Result<Coordinates> {
    use ExhibitDynamicView::*;
    let table = Table {
        names: &f.variables,
        units,
        shocks: if view == Forecast { &[] } else { &f.shocks },
        dates: None,
        steps: f.forecast.len(),
    };
    if view != Forecast && f.shocks.is_empty() {
        return Err(invalid("empty structural shock axis"));
    }
    let (label, rows) = match view {
        Response => ("response", table.paths(0., false, &f.responses, None)?),
        Fevd => ("fevd", table.paths(1., true, &f.shares, None)?),
        Forecast => {
            let n = table.width()?;
            if f.forecast.iter().any(|v| v.len() != n) {
                return Err(invalid("ragged structural forecast"));
            }
            let values: Vec<f64> = f.forecast.iter().flatten().copied().collect();
            ("forecast", table.paths(1., false, &values, None)?)
        }
    };
    Ok(("dynamics", label, rows))
}
