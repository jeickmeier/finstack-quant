//! Model-specific selections. Adapters only index and label stored results.
//!
//! Selectors run on a common series representation. Each branch preserves
//! the source's coordinate origin and units, including dimensionless influence
//! statistics and the difference between observed rows and future leads.

use super::{
    diagnostics, forecasts,
    layout::{budget, bytes, check_series, invalid},
    models::{self, block},
    paths,
    types::*,
};
use crate::{LinearFit, NetworkFit, ProjectionFit};
use finstack_quant_core::Result;

pub(super) type Coordinates = (&'static str, &'static str, Vec<ExhibitSeries>);

pub(super) fn axis(start: f64, n: usize) -> Vec<f64> {
    (0..n).map(|i| start + i as f64).collect()
}

pub(super) fn row(variable: &str, unit: &str, x: Vec<f64>, y: Vec<Option<f64>>) -> ExhibitSeries {
    ExhibitSeries {
        variable: variable.into(),
        unit: unit.into(),
        shock: None,
        group: None,
        x,
        x_labels: None,
        y,
        band: None,
    }
}

pub(super) fn plain(
    variable: &str,
    unit: &str,
    x: Vec<f64>,
    values: &[f64],
) -> Result<ExhibitSeries> {
    if x.len() != values.len() {
        return Err(invalid("result values do not match the requested axis"));
    }
    Ok(row(
        variable,
        unit,
        x,
        values.iter().copied().map(Some).collect(),
    ))
}

fn limits(level: f64, lower: Vec<Option<f64>>, upper: Vec<Option<f64>>) -> ExhibitBand {
    ExhibitBand {
        kind: ExhibitInterval::Confidence,
        level: Some(level),
        lower,
        upper,
    }
}

fn projection(
    f: &ProjectionFit,
    variable: &str,
    shock: &str,
    unit: &str,
    joint: bool,
) -> Result<Coordinates> {
    budget(
        3,
        f.responses.len(),
        variable
            .len()
            .saturating_add(shock.len())
            .saturating_add(unit.len())
            .saturating_mul(3),
    )?;
    let mut rows = Vec::new();
    for state in [None, Some(false), Some(true)] {
        let mut points: Vec<_> = f.responses.iter().filter(|p| p.state == state).collect();
        if points.is_empty() {
            continue;
        }
        points.sort_by_key(|p| p.horizon);
        let mut s = row(
            variable,
            unit,
            points.iter().map(|p| f64::from(p.horizon)).collect(),
            points.iter().map(|p| p.effect).collect(),
        );
        s.shock = Some(shock.to_owned());
        s.group = state.map(|v| v.to_string());
        let mut band = limits(f.spec.level, vec![], vec![]);
        for p in points {
            let bound = if joint { p.simultaneous } else { p.pointwise };
            band.lower.push(bound.map(|b| b.lower));
            band.upper.push(bound.map(|b| b.upper));
        }
        if joint {
            if band.lower.iter().all(Option::is_none) {
                return Err(invalid("no simultaneous interval available"));
            }
            band.kind = ExhibitInterval::Simultaneous;
        }
        s.band = Some(band);
        rows.push(s);
    }
    Ok((
        "projection",
        if f.spec.cumulative {
            "cumulative_response"
        } else {
            "response"
        },
        rows,
    ))
}

fn linear(
    model: &'static str,
    f: &LinearFit,
    view: ExhibitLinearView,
    unit: &str,
) -> Result<Coordinates> {
    use ExhibitLinearView::*;
    budget(
        1,
        f.names.len().saturating_add(f.rows.len()),
        bytes(&f.names).saturating_add(unit.len()),
    )?;
    let pos = || f.rows.iter().map(|&i| i as f64).collect();
    let s = match view {
        Coefficients => {
            let n = f.names.len();
            if f.lower.len() != n || f.upper.len() != n {
                return Err(invalid("coefficient intervals do not align with terms"));
            }
            let mut s = plain("coefficients", unit, axis(0., n), &f.coefficients)?;
            s.x_labels = Some(f.names.clone());
            s.band = Some(limits(f.level, f.lower.clone(), f.upper.clone()));
            s
        }
        Residuals => plain("residuals", unit, pos(), &f.residuals)?,
        Leverage => plain(
            "leverage",
            "ratio",
            pos(),
            f.leverage
                .as_deref()
                .ok_or_else(|| invalid("no leverage diagnostic"))?,
        )?,
        Cook => {
            let values = f
                .cooks_distance
                .as_ref()
                .ok_or_else(|| invalid("no Cook diagnostic"))?;
            if values.len() != f.rows.len() {
                return Err(invalid("Cook distances do not align with retained rows"));
            }
            row("cook", "ratio", pos(), values.clone())
        }
    };
    let label = match view {
        Coefficients => "coefficients",
        Residuals => "residuals",
        Leverage => "leverage",
        Cook => "cook",
    };
    Ok((model, label, vec![s]))
}

fn network(f: &NetworkFit, unit: &str, view: ExhibitNetworkView) -> Result<Coordinates> {
    use ExhibitNetworkView::*;
    let n = f.sectors.len();
    if view == CostShares {
        let m = n.saturating_add(f.factors.len());
        let text = bytes(&f.sectors)
            .saturating_add(bytes(&f.factors))
            .saturating_add(m.saturating_mul(7));
        budget(
            n,
            n.saturating_mul(m),
            text.saturating_mul(n.saturating_add(1)),
        )?;
        if f.cost_shares.len() != n {
            return Err(invalid("input shares do not align with industries"));
        }
        let labels: Vec<_> = f
            .sectors
            .iter()
            .map(|s| format!("sector {s}"))
            .chain(f.factors.iter().map(|s| format!("factor {s}")))
            .collect();
        let mut rows = Vec::new();
        for (name, values) in f.sectors.iter().zip(&f.cost_shares) {
            let mut s = plain(name, "fraction", axis(0., m), values)?;
            s.x_labels = Some(labels.clone());
            rows.push(s);
        }
        return Ok(("network", "cost_shares", rows));
    }
    let labels = match view {
        Wages | FactorPayments | Endowments => &f.factors,
        _ => &f.sectors,
    };
    let n = labels.len();
    budget(1, n, bytes(labels).saturating_add(unit.len()))?;
    let (label, values, unit) = match view {
        Prices => ("prices", &f.prices, "ratio"),
        Sales => ("sales", &f.sales, unit),
        Profits => ("profits", &f.profits, unit),
        Quantities => ("quantities", &f.quantities, unit),
        Markups => ("markups", &f.markups, "ratio"),
        HouseholdShares => ("household_shares", &f.household_shares, "fraction"),
        Wages => ("wages", &f.wages, "ratio"),
        FactorPayments => ("factor_payments", &f.factor_payments, unit),
        Endowments => ("endowments", &f.endowments, unit),
        CostShares => return Err(invalid("inconsistent network view")),
    };
    let mut s = plain(label, unit, axis(0., n), values)?;
    s.x_labels = Some(labels.clone());
    Ok(("network", label, vec![s]))
}

pub(super) fn coordinates(data: &ExhibitData) -> Result<Coordinates> {
    use ExhibitData::*;
    match data {
        Series(rows) => {
            check_series(rows)?;
            Ok(("series", "series", rows.clone()))
        }
        Shocks { fit, units, view } => paths::shocks(fit, units, *view),
        Dynamics { fit, units, view } => paths::dynamics(fit, units, *view),
        Var { fit, units, view } => paths::var(fit, units, *view),
        Bvar { fit, units } => {
            forecasts::predictive("bvar", &fit.model, units, &fit.p10, &fit.p50, &fit.p90)
        }
        TvpVar { fit, units } => {
            forecasts::predictive("tvp_var", &fit.model, units, &fit.p10, &fit.p50, &fit.p90)
        }
        BayesianVar { fit, units } => {
            let p = &fit.predictive;
            forecasts::predictive("bayesian_var", &fit.model, units, &p.p10, &p.p50, &p.p90)
        }
        DrawDiagnostics { fit, names } => diagnostics::draws(fit, names),
        Particle { fit, unit } => diagnostics::particle(fit, unit),
        Choice(fit) => diagnostics::choice(fit),
        Censored { fit, unit } => block(
            "censored",
            "fitted",
            0.,
            fit.fitted.len(),
            &[("expected_outcome", unit, &fit.fitted)],
        ),
        Rolling { fit, units } => diagnostics::rolling(fit, units),
        DynamicFactor(fit) => diagnostics::dynamic_factor(fit),
        Transition { fit, units } => forecasts::transition(fit, units),
        Ardl { fit, unit } => {
            budget(1, fit.residuals.len(), unit.len())?;
            let s = row(
                "residuals",
                unit,
                fit.residuals.iter().map(|r| f64::from(r.0)).collect(),
                fit.residuals.iter().map(|r| Some(r.1)).collect(),
            );
            Ok(("ardl", "residuals", vec![s]))
        }
        ArdlBounds { fit, units } => forecasts::multipliers(fit, units),
        ArdlPrediction {
            fit,
            variable,
            unit,
        } => {
            budget(
                1,
                fit.periods.len(),
                variable.len().saturating_add(unit.len()),
            )?;
            let s = plain(
                variable,
                unit,
                fit.periods.iter().map(|&i| f64::from(i)).collect(),
                &fit.mean,
            )?;
            Ok(("ardl_prediction", "forecast", vec![s]))
        }
        ArdlSimulation {
            fit,
            variable,
            unit,
        } => forecasts::simulation(fit, variable, unit),
        RiskReplay { fit, unit } => forecasts::replay(fit, unit),
        PolicyShifts(fit) => forecasts::shifts(fit),
        Decomposition { fit, unit } => diagnostics::decomposition(fit, unit),
        ConditionalVar { fit, units } => models::scenarios(fit, units),
        Quantile { fit, units } => models::quantiles(fit, units),
        Iv { fit, view, unit } => linear("iv", &fit.fit, *view, unit),
        FixedEffects { fit, view, unit } => linear("fixed_effects", &fit.fit, *view, unit),
        Logit(f) => block(
            "logit",
            "fitted",
            0.,
            f.n_obs,
            &[("probability", "probability", &f.probabilities)],
        ),
        Count(f) => block(
            "count",
            "fitted",
            0.,
            f.fitted.len(),
            &[("expected_count", "count", &f.fitted)],
        ),
        Robust { fit, unit } => block(
            "robust",
            "diagnostics",
            0.,
            fit.n_obs,
            &[
                ("fitted", unit, &fit.fitted),
                ("residuals", unit, &fit.residuals),
                ("weights", "ratio", &fit.weights),
            ],
        ),
        Hp {
            fit,
            variable,
            unit,
        } => {
            let n = fit.periods.len();
            budget(
                2,
                n.saturating_mul(2),
                variable.len().saturating_add(unit.len()).saturating_mul(2),
            )?;
            let mut rows = vec![];
            for (group, values) in [("trend", &fit.trend), ("cycle", &fit.cycle)] {
                let mut series = plain(
                    variable,
                    unit,
                    fit.periods.iter().map(|&v| f64::from(v)).collect(),
                    values,
                )?;
                series.group = Some(group.into());
                rows.push(series);
            }
            Ok(("hp", "components", rows))
        }
        Seasonal { fit, unit } => {
            let c = fit
                .components
                .as_ref()
                .ok_or_else(|| invalid("seasonal components unavailable"))?;
            let effect = match c.scale {
                crate::SeasonalScale::Additive => unit.as_str(),
                crate::SeasonalScale::Multiplicative => "ratio",
            };
            block(
                "seasonal",
                "components",
                0.,
                fit.n_obs,
                &[
                    ("original", unit, &c.original),
                    ("adjusted", unit, &c.adjusted),
                    ("trend", unit, &c.trend),
                    ("seasonal", effect, &c.seasonal),
                    ("calendar", effect, &c.calendar),
                    ("irregular", effect, &c.irregular),
                ],
            )
        }
        Garch { fit, variance_unit } => block(
            "garch",
            "diagnostics",
            0.,
            fit.n_obs,
            &[
                ("variance", variance_unit, &fit.variance),
                (
                    "standardized_residuals",
                    "ratio",
                    &fit.standardized_residuals,
                ),
            ],
        ),
        VolatilityForecast {
            fit,
            unit,
            variance_unit,
        } => block(
            "volatility_forecast",
            "forecast",
            1.,
            fit.spec.horizon,
            &[
                ("variance", variance_unit, &fit.variance),
                ("volatility", unit, &fit.volatility),
            ],
        ),
        Kalman {
            fit,
            names,
            units,
            view,
        } => models::states("kalman", fit, names, units, *view),
        LinearState {
            fit,
            names,
            units,
            view,
        } => models::states("linear_state", &fit.states, names, units, *view),
        Regime(f) => models::probabilities(
            "regime",
            2,
            f.first,
            None,
            &f.predicted,
            &f.filtered,
            &f.smoothed,
        ),
        Switching(f) => models::probabilities(
            "switching",
            f.initial.len(),
            f.first,
            Some(&f.periods),
            &f.predicted,
            &f.filtered,
            &f.smoothed,
        ),
        Pca(f) => block(
            "pca",
            "explained_variance",
            1.,
            f.components,
            &[("explained_variance", "fraction", &f.explained_variance)],
        ),
        StaticFactor { fit, units } => models::factors(fit, units),
        Sarima {
            fit,
            variable,
            unit,
        } => block(
            "sarima",
            "forecast",
            1.,
            fit.forecasts.len(),
            &[(variable, unit, &fit.forecasts)],
        ),
        Did {
            fit,
            variable,
            unit,
        } => {
            let events = &fit.events;
            budget(1, events.len(), variable.len().saturating_add(unit.len()))?;
            let mut s = row(
                variable,
                unit,
                events.iter().map(|e| f64::from(e.event_time)).collect(),
                events.iter().map(|e| Some(e.effect.estimate)).collect(),
            );
            s.band = Some(limits(
                fit.level,
                events.iter().map(|e| e.effect.lower).collect(),
                events.iter().map(|e| e.effect.upper).collect(),
            ));
            Ok(("did", "event_time", vec![s]))
        }
        Projection {
            fit,
            variable,
            shock,
            unit,
            simultaneous,
        } => projection(fit, variable, shock, unit, *simultaneous),
        Linear { fit, view, unit } => linear("linear", fit, *view, unit),
        Network { fit, unit, view } => network(fit, unit, *view),
        Correlogram(f) => {
            let n = f.acf.len();
            budget(3, n.saturating_mul(4), 0)?;
            let mut rows = vec![
                plain("acf", "correlation", axis(0., n), &f.acf)?,
                plain("pacf", "correlation", axis(0., n), &f.pacf)?,
            ];
            if let Some(cross) = &f.cross_correlation {
                rows.push(plain(
                    "cross_correlation",
                    "correlation",
                    axis(1. - n as f64, n.saturating_mul(2).saturating_sub(1)),
                    cross,
                )?);
            }
            Ok(("correlogram", "correlations", rows))
        }
        Transfer {
            fit,
            gain_unit,
            density_unit,
        } => diagnostics::response(
            "transfer",
            &fit.frequency,
            gain_unit,
            [&fit.real, &fit.imaginary, &fit.gain],
            &fit.phase,
            Some((density_unit, &fit.density)),
        ),
        FilterResponse(fit) => diagnostics::response(
            "filter_response",
            &fit.frequency,
            "ratio",
            [&fit.real, &fit.imaginary, &fit.gain],
            &fit.phase,
            None,
        ),
        Spectrum {
            fit: f,
            power_unit,
            other_power_unit,
            cross_unit,
            gain_unit,
        } => {
            let n = f.frequency.len();
            let text = other_power_unit
                .iter()
                .chain(cross_unit)
                .chain(gain_unit)
                .map(String::len)
                .fold(power_unit.len(), usize::saturating_add);
            budget(7, n.saturating_mul(7), text.saturating_mul(2))?;
            let mut rows = vec![plain("power", power_unit, f.frequency.clone(), &f.power)?];
            let paired = f.other_power.is_some();
            if [
                f.cross_real.is_some(),
                f.cross_imag.is_some(),
                f.coherence.is_some(),
                f.gain.is_some(),
                f.phase.is_some(),
                other_power_unit.is_some(),
                cross_unit.is_some(),
                gain_unit.is_some(),
            ]
            .iter()
            .any(|&v| v != paired)
            {
                return Err(invalid(
                    "paired power, cross statistics and their units must be supplied together",
                ));
            }
            for (name, unit, v) in [
                ("other_power", other_power_unit, &f.other_power),
                ("cross_real", cross_unit, &f.cross_real),
                ("cross_imag", cross_unit, &f.cross_imag),
            ] {
                if let (Some(unit), Some(values)) = (unit, v) {
                    rows.push(plain(name, unit, f.frequency.clone(), values)?);
                }
            }
            for (name, unit, v) in [
                ("coherence", "ratio", &f.coherence),
                ("phase", "radians", &f.phase),
                ("gain", gain_unit.as_deref().unwrap_or_default(), &f.gain),
            ] {
                if let Some(values) = v {
                    if values.len() != n {
                        return Err(invalid("cross statistics must align with frequencies"));
                    }
                    rows.push(row(name, unit, f.frequency.clone(), values.clone()));
                }
            }
            Ok(("spectrum", "frequency", rows))
        }
        Revision {
            fit,
            variable,
            unit,
        } => {
            let n = fit.previous.len();
            budget(
                2,
                n.saturating_mul(2),
                variable.len().saturating_add(unit.len()).saturating_mul(2),
            )?;
            let mut rows = vec![];
            for (group, v) in [("previous", &fit.previous), ("difference", &fit.difference)] {
                let mut s = plain(variable, unit, axis(fit.start as f64, n), v)?;
                s.group = Some(group.into());
                rows.push(s);
            }
            Ok(("seasonal", "revision", rows))
        }
        Policy { fit, units } => {
            let table = paths::Table {
                names: &fit.outcomes,
                units,
                shocks: &[],
                dates: Some(&fit.dates),
                steps: fit.dates.len(),
            };
            let bounds = match (&fit.lower, &fit.upper) {
                (Some(a), Some(b)) => Some(paths::Limits {
                    kind: ExhibitInterval::Sensitivity,
                    level: None,
                    lower: a,
                    upper: b,
                }),
                (None, None) => None,
                _ => return Err(invalid("incomplete policy sensitivity envelope")),
            };
            Ok((
                "counterfactual",
                "path",
                table.paths(0., false, &fit.path, bounds)?,
            ))
        }
        Arima {
            fit,
            variable,
            unit,
        } => block(
            "arima",
            "forecast",
            1.,
            fit.spec.horizon,
            &[(variable, unit, &fit.forecasts)],
        ),
    }
}
