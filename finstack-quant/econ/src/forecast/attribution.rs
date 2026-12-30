//! Ordered forecast updates and signed error decompositions for frozen models.
//! Hindsight inputs are only accepted here, outside forecasting and scoring.

use crate::{
    check_workspace,
    forecast::ardl::{ArdlFit, project},
};
use finstack_quant_core::{
    Error, Result,
    math::summation::{neumaier_sum, scaled_dot_pairs},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Contiguous inputs for replaying an ARDL projection in its original units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectionPath {
    /// Last observed borrower quarter, strictly before the target fiscal ordinal.
    pub last_period: i32,
    /// Consecutive observed responses through last_period, including all required lags.
    pub history: Vec<f64>,
    /// Consecutive driver rows ending at the target, including historical lags.
    /// Column order follows the frozen fit's driver names.
    pub drivers: Vec<Vec<f64>>,
}

/// Reproduce one original point and optionally substitute realized driver values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FrozenProjection {
    /// Original equation from [`crate::ardl`]. Hindsight calculations never re-estimate it.
    pub fit: ArdlFit,
    /// Original outcome history and full driver path at the decision.
    pub initial: ProjectionPath,
    /// Realized drivers from the first unreported quarter through the target,
    /// with known values unchanged. No borrower outcomes enter this substitution.
    pub realized: Option<Vec<Vec<f64>>>,
}

/// One frozen model in the original forecast.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastComponent {
    /// Distinct model identifier matched exactly across both decisions.
    pub model: String,
    /// Original nonnegative share. Shares sum to one over the decision.
    pub weight: f64,
    /// Original forecast in target units, before observing any actual release.
    pub forecast: f64,
    /// Externally rerun forecast with realized economic drivers and the original fit
    /// and borrower history. Omit for opaque forecasts or when supplying a projection.
    pub realized: Option<f64>,
    /// Optional ARDL rerun in place of an external realized level. Its
    /// original projection must reconcile to the supplied forecast.
    pub projection: Option<FrozenProjection>,
}

/// Successive ARDL counterfactuals, omitting steps with no change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdatePaths {
    /// Revised data on the old borrower calendar at the original coefficients.
    /// Omit to retain the original observations.
    pub revised: Option<ProjectionPath>,
    /// New releases, including newly observed quarters, at the old coefficients.
    /// Omit if no new observations enter after revisions.
    pub news: Option<ProjectionPath>,
    /// New assumed driver rows after the last observed quarter through the target.
    /// Omit to keep the driver assumptions from the previous step.
    pub assumptions: Option<Vec<Vec<f64>>>,
    /// New fit using the same driver columns. Omit to retain the original fit.
    pub refit: Option<ArdlFit>,
}

/// Component levels after each ordered change. Entrants supply only a final level.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdatedComponent {
    /// Model identifier for the new decision.
    pub model: String,
    /// Updated nonnegative share. Shares sum to one at the new decision.
    pub weight: f64,
    /// Final forecast after refitting, in original target units.
    pub forecast: f64,
    /// Optional forecast level in target units after historical revisions.
    /// Omit to keep the original level when supplying external reruns.
    pub revised: Option<f64>,
    /// Optional forecast level in target units after new observations.
    /// Omit to keep the level after revisions.
    pub news: Option<f64>,
    /// Optional forecast level in target units after changing assumptions
    /// or guidance, before refitting. Omit to keep the level after news.
    pub assumptions: Option<f64>,
    /// ARDL reruns for a continuing model with an original projection. When
    /// supplied, leave `revised`, `news` and `assumptions` absent.
    pub paths: Option<UpdatePaths>,
}

/// Forecast for the same period and target on a later pre-publication day.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastUpdate {
    /// New decision day in whole days since 1970-01-01.
    pub decision: i32,
    /// All new members including entrants. Omitted original members are exits.
    pub components: Vec<UpdatedComponent>,
}

/// Actual observations used solely to explain the original forecast error.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastOutcome {
    /// First reported amount in the forecast's units and reporting basis.
    pub first: f64,
    /// First publication in days since 1970-01-01, later than all decisions.
    pub first_day: i32,
    /// Optional revised amount. Supply together with latest_day.
    pub latest: Option<f64>,
    /// Revision day since 1970-01-01, strictly later than `first_day`.
    /// Absent when only the first print is supplied.
    pub latest_day: Option<i32>,
}

/// Inputs to explain a forecast update, an observed error, or both.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExplanationSpec {
    /// Nonblank series identifier including issuer, measure, reporting basis and units.
    pub target: String,
    /// Fiscal ordinal of the outcome, common to all components and decisions.
    pub period: i32,
    /// Original decision in whole days since 1970-01-01.
    pub decision: i32,
    /// Original models and frozen weights. Use one model of weight one for a single fit.
    pub components: Vec<ForecastComponent>,
    /// Later decision, required unless an actual is supplied.
    pub update: Option<ForecastUpdate>,
    /// First publication and optional revision, required unless an update is supplied.
    pub actual: Option<ForecastOutcome>,
}

/// Weighted contributions in target units. A component absent from a calculation
/// contributes zero. The aggregate identifies which calculations were requested.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastContribution {
    /// Original or newly entered model identifier.
    pub model: String,
    /// Original forecast, absent for an entrant.
    pub forecast: Option<f64>,
    /// Original weight, absent for an entrant.
    pub weight: Option<f64>,
    /// Updated forecast, absent for an exit or without an update.
    pub updated: Option<f64>,
    /// Updated weight, absent for an exit or without an update.
    pub updated_weight: Option<f64>,
    /// Original projection with observed drivers only, absent for an opaque model.
    pub realized: Option<f64>,
    /// Effect of revised historical data.
    pub revisions: f64,
    /// Effect of new observations after revisions.
    pub news: f64,
    /// Effect of changed assumptions or management guidance.
    pub assumptions: f64,
    /// Remaining change from applying the new fit.
    pub refit: f64,
    /// Weight change times the updated level, for continuing members only.
    pub reweight: f64,
    /// New weighted forecast on entry or negative original weighted forecast on exit.
    pub membership: f64,
    /// Frozen weight times original forecast less the realized-driver projection.
    pub driver_error: f64,
    /// Frozen weight times the realized-driver projection less the first outcome.
    pub residual_error: f64,
    /// Weighted first-release error for a forecast without a driver rerun.
    pub unattributed: f64,
}

/// Ordered sequential attribution of a forecast update in target units.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastUpdateBreakdown {
    /// Later decision day in whole days since 1970-01-01.
    pub decision: i32,
    /// Updated weighted level in target units.
    pub forecast: f64,
    /// Updated less original weighted forecast.
    pub change: f64,
    /// Effect of revised historical inputs at the original coefficients and weights.
    pub revisions: f64,
    /// Old-weight effect of new observations after revisions.
    pub news: f64,
    /// Old-weight effect of changed assumptions or guidance.
    pub assumptions: f64,
    /// Effect of refitting after guidance changes, weighted by original shares.
    pub refit: f64,
    /// Weight changes evaluated at updated model levels for continuing members.
    pub reweight: f64,
    /// Net effect of model entry and exit.
    pub membership: f64,
}

/// Forecast-minus-actual error decomposition against first and revised releases.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastErrorBreakdown {
    /// First release day in whole days since 1970-01-01.
    pub first_day: i32,
    /// Revision day in whole days since 1970-01-01, absent without a revision.
    pub latest_day: Option<i32>,
    /// Original weighted forecast less the first published outcome in target units.
    pub first_error: f64,
    /// Original forecast minus revised publication, absent without a revision.
    pub latest_error: Option<f64>,
    /// Weighted error due to driver assumptions for rerunnable models only.
    pub driver_error: Option<f64>,
    /// Weighted remaining first-release error for rerunnable models only.
    pub residual_error: Option<f64>,
    /// Weighted first-release error without an available rerun.
    pub unattributed: f64,
    /// First minus revised publication, absent without a revision.
    pub revision: Option<f64>,
}

/// Reconciled sequential forecast changes and original forecast-minus-actual errors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastExplanation {
    /// Original target identifier including reporting basis and units.
    pub target: String,
    /// Fiscal ordinal of the forecasted outcome.
    pub period: i32,
    /// Original decision date in whole days since 1970-01-01, before first publication.
    pub decision: i32,
    /// Original weighted forecast in target units.
    pub forecast: f64,
    /// Sequential update attribution, absent without a later decision.
    pub update: Option<ForecastUpdateBreakdown>,
    /// Forecast-minus-actual decomposition, absent without a published actual.
    pub error: Option<ForecastErrorBreakdown>,
    /// One row per model ordered by model name, including entrants and exits.
    pub contributions: Vec<ForecastContribution>,
}

fn validate_components<T>(
    components: &[T],
    fields: impl Fn(&T) -> (&str, f64, f64),
) -> Result<BTreeMap<&str, &T>> {
    let mut models = BTreeMap::new();
    for row in components {
        let (name, weight, forecast) = fields(row);
        if name.trim().is_empty()
            || models.insert(name, row).is_some()
            || !(0.0..=1.0).contains(&weight)
            || !forecast.is_finite()
        {
            return Err(Error::Validation(
                "Forecast components require unique nonblank names, finite levels and shares in [0,1]".into(),
            ));
        }
    }
    let sum = neumaier_sum(components.iter().map(|row| fields(row).1))?;
    if (sum - 1.0).abs() > 16.0 * f64::EPSILON {
        return Err(Error::Validation("Forecast weights must sum to one".into()));
    }
    Ok(models)
}

fn validate_dates(spec: &ExplanationSpec) -> Result<()> {
    if spec.target.trim().is_empty() || (spec.update.is_none() && spec.actual.is_none()) {
        return Err(Error::Validation(
            "A forecast explanation needs a named target and an update or actual".into(),
        ));
    }
    let decision = spec.update.as_ref().map_or(spec.decision, |u| u.decision);
    if spec.update.is_some() && decision <= spec.decision {
        return Err(Error::Validation(
            "The update must follow the original decision".into(),
        ));
    }
    if let Some(a) = &spec.actual
        && (a.first_day <= decision
            || !a.first.is_finite()
            || a.latest.is_some() != a.latest_day.is_some()
            || a.latest_day.is_some_and(|day| day <= a.first_day)
            || a.latest.is_some_and(|v| !v.is_finite()))
    {
        return Err(Error::Validation(
            "Actuals require finite levels and dates ordered from decision to publication to revision".into(),
        ));
    }
    Ok(())
}

fn start_period(end: i32, len: usize) -> Result<i32> {
    i32::try_from(len)
        .ok()
        .and_then(|n| n.checked_sub(1))
        .filter(|offset| *offset >= 0)
        .and_then(|offset| end.checked_sub(offset))
        .ok_or_else(|| {
            Error::Validation("Projection requires a nonempty representable calendar".into())
        })
}

impl ProjectionPath {
    fn run(&self, fit: &ArdlFit, end: i32, replace: Option<&[Vec<f64>]>) -> Result<f64> {
        let cols = fit.spec.names.len();
        let rows = self.drivers.len();
        check_workspace(
            rows.saturating_mul(cols.saturating_add(16))
                .saturating_add(self.history.len().saturating_mul(8)),
        )?;
        if !fit.spectral_radius.is_finite()
            || fit
                .scores
                .iter()
                .any(|s| !s.bic.is_finite() || !s.spectral_radius.is_finite())
            || fit
                .residuals
                .iter()
                .any(|&(period, residual)| period > self.last_period || !residual.is_finite())
            || fit.residuals.windows(2).any(|w| w[0].0 >= w[1].0)
        {
            return Err(Error::Validation(
                "Frozen fit needs finite diagnostics and chronological residuals through the observed history".into(),
            ));
        }
        let steps =
            usize::try_from(i64::from(end) - i64::from(self.last_period)).map_err(|_| {
                Error::Validation("Projection history extends beyond the target".into())
            })?;
        if steps == 0
            || steps > rows
            || self.history.iter().any(|v| !v.is_finite())
            || replace.is_some_and(|x| x.len() != steps)
        {
            return Err(Error::Validation(
                "Projection needs a pre-target history and every subsequent driver row".into(),
            ));
        }
        let y_start = start_period(self.last_period, self.history.len())?;
        let x_start = start_period(end, rows)?;
        let y = (y_start..=self.last_period)
            .zip(self.history.iter().copied())
            .collect();
        let mut x = BTreeMap::new();
        let (lags, projected) = self.drivers.split_at(rows - steps);
        let path = lags.iter().chain(replace.unwrap_or(projected));
        for (t, row) in (x_start..=end).zip(path) {
            if row.len() != cols || row.iter().any(|v| !v.is_finite()) {
                return Err(Error::Validation(
                    "Projection driver columns must match the fit and be finite".into(),
                ));
            }
            x.insert(t, row.clone());
        }
        let path = project(fit, &y, &x, end)?;
        path.get(&end)
            .copied()
            .ok_or_else(|| Error::Internal("Projection omitted the target quarter".into()))
    }
}

fn reconcile(level: f64, forecast: f64) -> Result<()> {
    if !level.is_finite()
        || (level - forecast).abs() > 1e-10 * level.abs().max(forecast.abs()).max(1.0)
    {
        return Err(Error::Validation(
            "Frozen projection does not reproduce the supplied forecast".into(),
        ));
    }
    Ok(())
}

impl ForecastComponent {
    fn rerun(&self, end: i32) -> Result<Option<f64>> {
        let Some(p) = &self.projection else {
            if self.realized.is_some_and(|g| !g.is_finite()) {
                return Err(Error::Validation("Driver rerun must be finite".into()));
            }
            return Ok(self.realized);
        };
        if self.realized.is_some() {
            return Err(Error::Validation(
                "Choose either an ARDL or an external driver rerun".into(),
            ));
        }
        reconcile(p.initial.run(&p.fit, end, None)?, self.forecast)?;
        p.realized
            .as_deref()
            .map(|x| p.initial.run(&p.fit, end, Some(x)))
            .transpose()
    }
}

impl UpdatedComponent {
    fn intermediate(&self) -> bool {
        self.revised.is_some() || self.news.is_some() || self.assumptions.is_some()
    }

    fn levels(&self, old: &ForecastComponent, end: i32) -> Result<[f64; 3]> {
        let Some(steps) = &self.paths else {
            let revised = self.revised.unwrap_or(old.forecast);
            let news = self.news.unwrap_or(revised);
            let assumptions = self.assumptions.unwrap_or(news);
            if !revised.is_finite() || !news.is_finite() || !assumptions.is_finite() {
                return Err(Error::Validation(
                    "Forecast update levels must be finite".into(),
                ));
            }
            return Ok([revised, news, assumptions]);
        };
        let Some(p) = &old.projection else {
            return Err(Error::Validation(
                "Update paths need the original ARDL projection".into(),
            ));
        };
        if self.intermediate() {
            return Err(Error::Validation(
                "Choose either ARDL update paths or external levels".into(),
            ));
        }
        let mut path = &p.initial;
        let mut revised = old.forecast;
        if let Some(next) = &steps.revised {
            if next.last_period != path.last_period {
                return Err(Error::Validation(
                    "Revisions cannot change the last observed quarter".into(),
                ));
            }
            revised = next.run(&p.fit, end, None)?;
            path = next;
        }
        let mut news = revised;
        if let Some(next) = &steps.news {
            let new_quarters =
                usize::try_from(i64::from(next.last_period) - i64::from(path.last_period))
                    .map_err(|_| {
                        Error::Validation("News cannot move the last observation backward".into())
                    })?;
            if next.history.len() < new_quarters
                || next
                    .history
                    .iter()
                    .rev()
                    .skip(new_quarters)
                    .zip(path.history.iter().rev())
                    .any(|(new, old)| new.partial_cmp(old) != Some(std::cmp::Ordering::Equal))
            {
                return Err(Error::Validation(
                    "Changes to existing borrower observations belong in the revision step".into(),
                ));
            }
            news = next.run(&p.fit, end, None)?;
            let prev_start = start_period(end, path.drivers.len())?;
            let next_start = start_period(end, next.drivers.len())?;
            let overlap_start = prev_start.max(next_start);
            for t in overlap_start..=end {
                let prev_row = &path.drivers[(i64::from(t) - i64::from(prev_start)) as usize];
                let next_row = &next.drivers[(i64::from(t) - i64::from(next_start)) as usize];
                if prev_row != next_row {
                    if t <= path.last_period {
                        return Err(Error::Validation(
                            "Changes to historical drivers belong in the revision step".into(),
                        ));
                    }
                    if t > next.last_period {
                        return Err(Error::Validation(
                            "Changes to future drivers belong in the assumptions step".into(),
                        ));
                    }
                }
            }
            path = next;
        }
        let replacement = steps.assumptions.as_deref();
        let assumptions = if replacement.is_some() {
            path.run(&p.fit, end, replacement)?
        } else {
            news
        };
        let forecast = if let Some(fit) = &steps.refit {
            if fit.spec.names != p.fit.spec.names {
                return Err(Error::Validation(
                    "ARDL refit requires the original driver names in order".into(),
                ));
            }
            path.run(fit, end, replacement)?
        } else {
            assumptions
        };
        reconcile(forecast, self.forecast)?;
        Ok([revised, news, assumptions])
    }
}

fn difference(a: f64, b: f64) -> Result<f64> {
    let difference = a - b;
    if !difference.is_finite() {
        return Err(Error::Computation(
            "Forecast difference cannot be represented".into(),
        ));
    }
    Ok(difference)
}

fn contribution(
    spec: &ExplanationSpec,
    model: &str,
    original: Option<&ForecastComponent>,
    updated: Option<&UpdatedComponent>,
) -> Result<ForecastContribution> {
    let mut c = ForecastContribution {
        model: model.to_owned(),
        forecast: original.map(|r| r.forecast),
        weight: original.map(|r| r.weight),
        updated: updated.map(|r| r.forecast),
        updated_weight: updated.map(|r| r.weight),
        ..Default::default()
    };
    if let Some(old) = original {
        c.realized = old.rerun(spec.period)?;
        match (&spec.actual, c.realized) {
            (Some(a), Some(g)) => {
                c.driver_error = old.weight * difference(old.forecast, g)?;
                c.residual_error = old.weight * difference(g, a.first)?;
            }
            (Some(a), None) => c.unattributed = old.weight * difference(old.forecast, a.first)?,
            (None, Some(_)) => {
                return Err(Error::Validation(
                    "A hindsight rerun needs a published actual".into(),
                ));
            }
            (None, None) => {}
        }
        if let Some(new) = updated {
            let [revised, news, assumptions] = new.levels(old, spec.period)?;
            c.revisions = old.weight * difference(revised, old.forecast)?;
            c.news = old.weight * difference(news, revised)?;
            c.assumptions = old.weight * difference(assumptions, news)?;
            c.refit = old.weight * difference(new.forecast, assumptions)?;
            c.reweight = (new.weight - old.weight) * new.forecast;
        } else if spec.update.is_some() {
            c.membership = -old.weight * old.forecast;
        }
    } else if let Some(new) = updated {
        if new.intermediate() || new.paths.is_some() {
            return Err(Error::Validation(
                "An entrant cannot have intermediate update levels".into(),
            ));
        }
        c.membership = new.weight * new.forecast;
    }
    Ok(c)
}

/// Explain a later forecast or the original forecast's signed miss in target units.
///
/// The update applies historical revisions, new information, assumptions,
/// refitting and weight changes in that order. Contributions depend on this
/// order. Membership changes enter separately. The miss holds original
/// weights and history fixed and separates economic drivers from
/// remaining residual error and revisions. No forecast from this call enters training.
///
/// # Arguments
///
/// * `spec` - [`crate::ExplanationSpec`] fixes one target, fiscal quarter and reporting
///   basis. Give distinct model names, finite forecast levels and nonnegative weights
///   summing to one at each decision. Supply a later decision, first publication or
///   both in days since 1970-01-01. Both decisions must precede publication. External
///   rerun levels are caller attestations. Omit realized-driver reruns for opaque
///   models to leave their first-release errors unattributed.
///
/// # Returns
///
/// One contribution per model in name order, including entrants and exits.
/// The update reconciles the new forecast less the original. The error uses
/// original forecast less actual. Either breakdown is absent if its inputs
/// were omitted. All contributions use the target's reporting units.
///
/// # Errors
///
/// Rejects malformed dates, weights, component names, nonfinite levels,
/// invalid projection inputs or a failed reconciliation. Returns a computation
/// error when contributions or their sums cannot be represented.
///
/// # References
///
/// Hyndman and Athanasopoulos (2021), *Forecasting: Principles and Practice*, 3rd ed.,
/// [Forecasting with regression](https://otexts.com/fpptr/forecasting-regression.html),
/// distinguish ex-ante and ex-post forecasts. The ordered update and the
/// signed contribution ledger are accounting conventions of this function.
pub fn explain_forecast(spec: &ExplanationSpec) -> Result<ForecastExplanation> {
    validate_dates(spec)?;
    let later = spec
        .update
        .as_ref()
        .map_or(&[][..], |u| u.components.as_slice());
    check_workspace(
        spec.components
            .len()
            .saturating_add(later.len())
            .saturating_mul(80),
    )?;
    let original = validate_components(&spec.components, |m| (&m.model, m.weight, m.forecast))?;
    let actual = spec.actual.as_ref();
    let update = spec.update.as_ref();
    let updated = update
        .map(|u| validate_components(&u.components, |m| (&m.model, m.weight, m.forecast)))
        .transpose()?
        .unwrap_or_default();
    let mut models = original
        .keys()
        .chain(updated.keys())
        .copied()
        .collect::<Vec<_>>();
    models.sort_unstable();
    models.dedup();
    let contributions = models
        .into_iter()
        .map(|model| {
            contribution(
                spec,
                model,
                original.get(model).copied(),
                updated.get(model).copied(),
            )
        })
        .collect::<Result<Vec<_>>>()?;
    let forecast = scaled_dot_pairs(original.values().map(|m| (m.weight, m.forecast)))?;
    let sum = |pick: fn(&ForecastContribution) -> f64| neumaier_sum(contributions.iter().map(pick));
    let update_breakdown = update
        .map(|u| {
            let next = scaled_dot_pairs(updated.values().map(|m| (m.weight, m.forecast)))?;
            Ok::<_, Error>(ForecastUpdateBreakdown {
                decision: u.decision,
                forecast: next,
                change: difference(next, forecast)?,
                revisions: sum(|c| c.revisions)?,
                news: sum(|c| c.news)?,
                assumptions: sum(|c| c.assumptions)?,
                refit: sum(|c| c.refit)?,
                reweight: sum(|c| c.reweight)?,
                membership: sum(|c| c.membership)?,
            })
        })
        .transpose()?;
    let rerun = contributions.iter().any(|c| c.realized.is_some());
    let error_breakdown = actual
        .map(|a| {
            Ok::<_, Error>(ForecastErrorBreakdown {
                first_day: a.first_day,
                latest_day: a.latest_day,
                first_error: difference(forecast, a.first)?,
                latest_error: a.latest.map(|v| difference(forecast, v)).transpose()?,
                driver_error: rerun.then(|| sum(|c| c.driver_error)).transpose()?,
                residual_error: rerun.then(|| sum(|c| c.residual_error)).transpose()?,
                unattributed: sum(|c| c.unattributed)?,
                revision: a.latest.map(|v| difference(a.first, v)).transpose()?,
            })
        })
        .transpose()?;
    Ok(ForecastExplanation {
        target: spec.target.clone(),
        period: spec.period,
        decision: spec.decision,
        forecast,
        update: update_breakdown,
        error: error_breakdown,
        contributions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forecast::ardl::{ArdlOrder, ArdlSpec};
    use crate::schema::forecast::explanation_example;

    fn close(actual: Option<f64>, expected: f64) {
        assert!(
            actual.is_some_and(|v| (v - expected).abs() < 1e-12),
            "{actual:?} vs {expected}"
        );
    }

    fn update() -> ForecastUpdate {
        ForecastUpdate {
            decision: 15,
            components: vec![
                UpdatedComponent {
                    model: "management".into(),
                    weight: 0.5,
                    forecast: 8.0,
                    revised: None,
                    news: None,
                    assumptions: Some(8.0),
                    paths: None,
                },
                UpdatedComponent {
                    model: "entrant".into(),
                    weight: 0.5,
                    forecast: 3.0,
                    revised: None,
                    news: None,
                    assumptions: None,
                    paths: None,
                },
            ],
        }
    }

    #[test]
    fn first_publication_and_revision_keep_the_original_weights() -> Result<()> {
        let mut spec = explanation_example();
        let fit = explain_forecast(&spec)?;
        close(Some(fit.forecast), 9.2);
        let err = fit.error.unwrap();
        close(Some(err.first_error), 5.2);
        close(err.latest_error, 6.2);
        close(err.revision, 1.0);
        close(err.driver_error, 0.2);
        close(err.residual_error, 0.2);
        close(Some(err.unattributed), 4.8);
        assert!(fit.update.is_none());
        spec.components[1].realized = None;
        let opaque = explain_forecast(&spec)?;
        let opaque_err = opaque.error.unwrap();
        close(Some(opaque_err.unattributed), 5.2);
        assert!(opaque_err.driver_error.is_none() && opaque_err.residual_error.is_none());
        Ok(())
    }

    #[test]
    fn changing_membership_is_separate_from_reweighting() -> Result<()> {
        let mut spec = explanation_example();
        spec.update = Some(update());
        let fit = explain_forecast(&spec)?;
        let upd = fit.update.unwrap();
        close(Some(upd.forecast), 5.5);
        close(Some(upd.change), -3.7);
        close(Some(upd.assumptions), -1.6);
        close(Some(upd.reweight), -2.4);
        close(Some(upd.membership), 0.3);
        close(Some(fit.error.unwrap().first_error), 5.2);
        assert_eq!(fit.contributions.len(), 3);
        spec.components.reverse();
        assert_eq!(fit, explain_forecast(&spec)?);
        Ok(())
    }

    fn equation(lag: f64) -> ArdlFit {
        let order = ArdlOrder { p: 1, q: 0 };
        ArdlFit {
            spec: ArdlSpec {
                names: vec!["orders".into()],
                orders: vec![order],
                seasonal: false,
                start: None,
            },
            order,
            terms: vec![
                "intercept".into(),
                "outcome[1]".into(),
                "orders[t-0]".into(),
            ],
            coefficients: vec![0.0, lag, 1.0],
            rank: 3,
            residuals: vec![],
            excluded: vec![],
            scores: vec![],
            spectral_radius: lag,
        }
    }

    fn initial(y: f64) -> ProjectionPath {
        ProjectionPath {
            last_period: 2,
            history: vec![y],
            drivers: vec![vec![2.0], vec![1.0]],
        }
    }

    #[test]
    fn ardl_reruns_use_only_the_original_history_for_driver_error() -> Result<()> {
        // F = .5 * (.5 * 4 + 2) + 1 = 3. With realized zero driver values
        // G = .5 * (.5 * 4) = 1 irrespective of the new Q3 outcome.
        let mut spec = explanation_example();
        spec.components = vec![ForecastComponent {
            model: "dynamic".into(),
            forecast: 3.0,
            weight: 1.0,
            realized: None,
            projection: Some(FrozenProjection {
                fit: equation(0.5),
                initial: initial(4.0),
                realized: Some(vec![vec![0.0], vec![0.0]]),
            }),
        }];
        let stages = UpdatePaths {
            revised: Some(initial(8.0)),
            news: Some(ProjectionPath {
                last_period: 3,
                history: vec![8.0, 4.0],
                drivers: vec![vec![2.0], vec![1.0]],
            }),
            assumptions: Some(vec![vec![4.0]]),
            refit: Some(equation(0.25)),
        };
        spec.update = Some(ForecastUpdate {
            decision: 15,
            components: vec![UpdatedComponent {
                model: "dynamic".into(),
                forecast: 5.0,
                weight: 1.0,
                revised: None,
                news: None,
                assumptions: None,
                paths: Some(stages),
            }],
        });
        let fit = explain_forecast(&spec)?;
        let upd = fit.update.unwrap();
        let err = fit.error.unwrap();
        close(Some(upd.change), 2.0);
        close(Some(upd.revisions), 1.0);
        close(Some(upd.news), -1.0);
        close(Some(upd.assumptions), 3.0);
        close(Some(upd.refit), -1.0);
        close(err.driver_error, 2.0);
        close(err.residual_error, -3.0);
        close(Some(err.first_error), -1.0);
        close(err.latest_error, 0.0);
        spec.components[0].forecast = 100.0;
        assert!(explain_forecast(&spec).is_err());
        Ok(())
    }

    #[test]
    fn news_step_rejects_driver_changes_outside_newly_observed_quarters() {
        let make_spec = |historical_driver: f64, future_driver: f64, forecast: f64| {
            let mut spec = explanation_example();
            spec.actual = None;
            spec.components = vec![ForecastComponent {
                model: "dynamic".into(),
                forecast: 3.0,
                weight: 1.0,
                realized: None,
                projection: Some(FrozenProjection {
                    fit: equation(0.5),
                    initial: ProjectionPath {
                        last_period: 2,
                        history: vec![4.0],
                        drivers: vec![vec![5.0], vec![2.0], vec![1.0]],
                    },
                    realized: None,
                }),
            }];
            spec.update = Some(ForecastUpdate {
                decision: 15,
                components: vec![UpdatedComponent {
                    model: "dynamic".into(),
                    forecast,
                    weight: 1.0,
                    revised: None,
                    news: None,
                    assumptions: None,
                    paths: Some(UpdatePaths {
                        revised: None,
                        news: Some(ProjectionPath {
                            last_period: 3,
                            history: vec![4.0, 4.0],
                            drivers: vec![vec![historical_driver], vec![9.0], vec![future_driver]],
                        }),
                        assumptions: None,
                        refit: None,
                    }),
                }],
            });
            spec
        };
        let update = explain_forecast(&make_spec(5., 1., 3.))
            .unwrap()
            .update
            .unwrap();
        close(Some(update.forecast), 3.);
        close(Some(update.news), 0.);
        assert!(explain_forecast(&make_spec(6., 1., 3.)).is_err());
        assert!(explain_forecast(&make_spec(5., 2., 4.)).is_err());
    }

    #[test]
    fn invalid_weights_duplicate_labels_timing_and_lookahead_are_rejected() {
        fn invalid(change: impl FnOnce(&mut ExplanationSpec)) {
            let mut spec = explanation_example();
            spec.update = Some(update());
            change(&mut spec);
            assert!(explain_forecast(&spec).is_err());
        }
        invalid(|s| s.components[0].weight = 0.9);
        invalid(|s| s.components[1].model = "management".into());
        invalid(|s| s.decision = 16);
        invalid(|s| s.actual = None);
        invalid(|s| s.update.as_mut().unwrap().decision = 20);
        invalid(|s| s.actual.as_mut().unwrap().latest_day = None);
        invalid(|s| s.update.as_mut().unwrap().components[1].news = Some(3.0));
        invalid(|s| s.components[0].forecast = f64::NAN);
        invalid(|s| s.components[0].realized = Some(f64::INFINITY));
    }
}
