//! Compare rolling forecasts on identical information sets and realized outcomes.
//!
//! The caller supplies frozen predictions for every model in the comparison.
//! See [rolling forecast origins](https://otexts.com/fpptr/tscv.html).

use super::{
    cohorts::cohorts,
    scoring::{groups, summarize},
    types::{
        ForecastActual, ForecastCounts, ForecastEvaluation, ForecastEvaluationSpec,
        ForecastExclusion, ForecastMatch, ForecastPoint, ForecastSchedule, ReleasePolicy, series,
    },
};
use crate::check_workspace;
use finstack_quant_core::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};

/// Evaluate forecasts on a complete schedule using information and release dates.
///
/// Match all models on the latest complete decision within a recurring slot for
/// one realization. Score each issuer separately before cohort aggregation.
/// Comparisons are ordered first model minus second model. Point inference
/// uses Bartlett covariance through verified reporting depth minus one.
/// The reporting depth starts at the base release period and can exceed
/// the decision-to-target horizon. No multiple-comparison adjustment is applied.
///
/// Only decisions through `as_of` appear in the output. Within each series
/// and target period the latest successful all-model decision wins, with
/// the later cutoff breaking a decision-day tie. A newer failed or missing
/// attempt leaves an earlier complete comparison eligible. Every supplied
/// row must pass validation, including decisions after `as_of`.
///
/// # References
///
/// * Diebold and Mariano (1995), [Comparing Predictive Accuracy](https://doi.org/10.1080/07350015.1995.10524599).
/// * Harvey, Leybourne and Newbold (1997), [Testing the Equality of Prediction Mean Squared Errors](https://doi.org/10.1016/S0169-2070%2896%2900719-4).
///   Only consecutive matched origins use the small-sample correction.
///
/// # Arguments
///
/// * `spec` - A [`crate::ForecastEvaluationSpec`] with at least two distinct
///   model names in comparison order and a nonempty decision schedule.
///   Link each [`crate::ForecastPoint`] to one schedule ID and model, leaving
///   missing attempts out of the forecast vector. Use consecutive fiscal
///   ordinals for periods and days since 1970-01-01 for publication, issue,
///   decision and cutoff dates. Supply actuals in the scheduled target units.
///   The release policy selects the first or latest publication available
///   through `as_of` (latest by default). Paired point losses default to
///   absolute error. Supply bootstrap settings to test cohort contrasts.
///
/// # Returns
///
/// A [`crate::ForecastEvaluation`] with one source-linked row per visible
/// schedule, totals per attempt, series summaries and equal-issuer cohort
/// comparisons. Only rows with no exclusion enter scores. Matched point
/// forecasts can be scored without verified base releases, in which case
/// fiscal inference is withheld. Empty groups retain their schedules.
///
/// # Errors
///
/// Rejects ambiguous schedules, revisions or attempts, inconsistent units or
/// dates, nonfinite inputs, proposed forecasts after publication and excessive
/// workspace. Unsupported tests preserve descriptive scores and carry reasons.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::*;
///
/// let schedule = ForecastSchedule {
///     id: "spring".into(), issuer: "A".into(), target: "sales".into(),
///     unit: "USD".into(), scenario: "base".into(), slot: "early".into(),
///     cohort: "shops".into(), origin: 1, origin_end: 90, period: 2,
///     period_end: 180, decision: 85, cutoff: 84,
/// };
/// let point = ForecastPoint {
///     schedule_id: "spring".into(), model: "trend".into(),
///     issued: 84, value: Some(12.), ..Default::default()
/// };
/// let archive = ForecastEvaluationSpec {
///     as_of: 185, models: vec!["trend".into(), "flat".into()],
///     loss: ForecastLoss::Absolute, policy: ReleasePolicy::First, bootstrap: None,
///     schedule: vec![schedule],
///     forecasts: vec![point.clone(), ForecastPoint {
///         model: "flat".into(), value: Some(10.), ..point
///     }],
///     actuals: vec![ForecastActual {
///         id: "first".into(), issuer: "A".into(), target: "sales".into(),
///         period: 2, available: 185, value: 11.,
///     }],
/// };
/// let fit = evaluate_forecasts(&archive)?;
/// assert_eq!(fit.matched, 1);
/// assert_eq!(fit.counts.matched, 2);
/// assert_eq!(fit.rows[0].actual_id.as_deref(), Some("first"));
/// assert!(fit.summaries[0].tested_depth.is_none());
///
/// // The same dated sample supports descriptive accuracy before inference.
/// let scores = forecast_accuracy(&AccuracySpec {
///     evaluation: archive.clone(), season: 4, nested: vec![],
/// })?;
/// assert!(scores.groups[0].metrics[0].mase.is_none());
/// let pairs = encompassing(&EncompassingSpec { evaluation: archive.clone() })?;
/// assert_eq!(pairs.groups[0].tests.len(), 2);
/// assert!(pairs.groups[0].tests[0].unavailable.is_some());
///
/// // A bootstrap cannot supply missing evidence of the reporting depth.
/// let sets = model_confidence_set(&ModelConfidenceSetSpec {
///     evaluation: ForecastEvaluationSpec {
///         bootstrap: Some(ForecastBootstrap { seed: 7, replications: 99, block_length: 2 }),
///         ..archive
///     },
///     level: 0.9,
/// })?;
/// assert!(sets.groups[0].retained.is_empty());
/// assert!(sets.groups[0].unavailable.is_some());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn evaluate_forecasts(spec: &ForecastEvaluationSpec) -> Result<ForecastEvaluation> {
    let k = spec.models.len();
    let rows = comparison_rows(spec)?;
    let mut counts = ForecastCounts::default();
    for row in &rows {
        for i in &row.forecast_rows {
            counts.planned += 1;
            let Some(i) = i else {
                counts.missing += 1;
                continue;
            };
            counts.attempted += 1;
            if spec.forecasts[*i].value.is_none() {
                counts.failed += 1;
            } else {
                match row.exclusion {
                    None => counts.matched += 1,
                    Some(ForecastExclusion::Unmatured | ForecastExclusion::ActualUnavailable) => {
                        counts.pending += 1
                    }
                    Some(_) => counts.excluded += 1,
                }
            }
        }
    }
    let matched = counts.matched / k;
    let summaries = groups(spec, &rows)
        .map(|group| summarize(group?, spec))
        .collect::<Result<_>>()?;
    Ok(ForecastEvaluation {
        as_of: spec.as_of,
        models: spec.models.clone(),
        loss: spec.loss,
        policy: spec.policy,
        bootstrap: spec.bootstrap,
        counts,
        matched,
        excluded: rows.len() - matched,
        cohorts: cohorts(spec, &rows)?,
        rows,
        summaries,
    })
}

// Common validation and workspace budget for every multiple-model operation.
// In particular, an encompassing test never needs to score a cohort bootstrap.
pub(crate) fn comparison_rows(spec: &ForecastEvaluationSpec) -> Result<Vec<ForecastMatch>> {
    let k = spec.models.len();
    if spec.schedule.is_empty() || k < 2 {
        return Err(Error::Validation(
            "Forecast evaluation requires a schedule and at least two models".into(),
        ));
    }
    if spec
        .bootstrap
        .as_ref()
        .is_some_and(|s| s.block_length == 0 || s.replications < 2)
    {
        return Err(Error::Validation(
            "Forecast bootstrap requires positive block length and at least two draws".into(),
        ));
    }
    let elements = alignment_workspace(spec);
    check_workspace(elements)?;
    let rows = align(spec)?;
    // A matched issuer summary produces one point comparison per pair.
    // The corresponding cohort adds at most four comparisons per pair,
    // including three quantiles. Charge once per series, not per date.
    let scored_groups = rows
        .chunk_by(|a, b| series(a) == series(b))
        .filter(|group| group.iter().any(|row| row.exclusion.is_none()))
        .count();
    let labels = spec
        .models
        .iter()
        .fold(0usize, |n, s| n.saturating_add(s.len()));
    let pairs = scored_groups
        .saturating_mul(k)
        .saturating_mul(k.saturating_mul(96).saturating_add(labels));
    check_workspace(elements.saturating_add(pairs))?;
    Ok(rows)
}

// Charge all expected attempts, including missing ones, before expanding
// the schedule. Include repeated release identifiers and failure reasons.
pub(crate) fn alignment_workspace(spec: &ForecastEvaluationSpec) -> usize {
    let common = spec.schedule.len().saturating_mul(spec.models.len());
    let longest_id = spec.actuals.iter().map(|a| a.id.len()).max().unwrap_or(0);
    let mut elements = common
        .saturating_mul(84)
        .saturating_add(spec.actuals.len().saturating_mul(12))
        .saturating_add(spec.bootstrap.as_ref().map_or(0, |b| b.replications));
    for s in &spec.schedule {
        let fields = [
            &s.id,
            &s.issuer,
            &s.target,
            &s.unit,
            &s.slot,
            &s.scenario,
            &s.cohort,
        ];
        elements = elements
            .saturating_add(longest_id.div_ceil(4))
            .saturating_add(fields.iter().map(|s| s.len()).sum::<usize>());
    }
    for p in &spec.forecasts {
        elements = elements.saturating_add(p.reason.as_ref().map_or(0, |r| r.len().div_ceil(8)));
    }
    elements
}

fn eligible_slot(
    cutoff: i32,
    decision: i32,
    previous_end: Option<i32>,
    origin_end: i32,
    forward: bool,
) -> bool {
    cutoff < decision
        && previous_end.is_none_or(|end| end < decision)
        && (!forward || decision <= origin_end)
}

fn validate_point(
    point: &ForecastPoint,
    window: &ForecastSchedule,
    available: impl FnOnce(i32, Option<&str>) -> Option<i32>,
) -> Result<()> {
    if point.issued > window.cutoff {
        return Err(Error::Validation(format!(
            "Forecast issued after schedule cutoff for {}",
            window.id
        )));
    }
    let inconsistent = || {
        Error::Validation(format!(
            "Inconsistent reporting depth or unavailable base release for {}",
            window.id
        ))
    };
    if point.base_period.is_some() != point.base_id.is_some()
        || (point.base_period.is_some() && point.steps.is_none())
    {
        return Err(inconsistent());
    }
    if let Some(steps) = point.steps {
        let base = u32::try_from(steps)
            .ok()
            .and_then(|n| window.period.checked_sub_unsigned(n))
            .ok_or_else(inconsistent)?;
        if steps == 0 || base >= window.origin || point.base_period.is_some_and(|p| p != base) {
            return Err(inconsistent());
        }
        let day = available(base, point.base_id.as_deref());
        if day.is_some_and(|d| d > point.issued) || (point.base_id.is_some() && day.is_none()) {
            return Err(inconsistent());
        }
    }
    let bounds = match (point.lower, point.upper) {
        (None, None) => true,
        (Some(a), Some(b)) => a.is_finite() && b.is_finite() && a <= b,
        _ => false,
    };
    let quantiles = [point.p10, point.p50, point.p90];
    let valid = match point.value {
        Some(v) => {
            v.is_finite()
                && point.reason.is_none()
                && quantiles.into_iter().flatten().all(f64::is_finite)
        }
        None => {
            point.reason.as_ref().is_some_and(|r| !r.trim().is_empty())
                && point.lower.is_none()
                && quantiles.iter().all(Option::is_none)
        }
    };
    let crossing_evidence = !point.crossed
        || (point.value.is_some()
            && (point.inverted()
                || (point.p50.is_some() && point.p10.is_none() && point.p90.is_none())));
    if !bounds || !valid || !crossing_evidence {
        return Err(Error::Validation(format!(
            "Invalid forecast value, reason or interval for {}",
            window.id
        )));
    }
    Ok(())
}

type ReleaseKey<'a> = (&'a str, &'a str, i32, i32);

struct IndexedSchedule<'a> {
    positions: BTreeMap<&'a str, usize>,
    calendar: BTreeMap<(&'a str, i32), i32>,
}

struct IndexedActuals<'a> {
    releases: BTreeMap<ReleaseKey<'a>, usize>,
    ids: BTreeMap<&'a str, &'a ForecastActual>,
}

fn index_models(models: &[String]) -> Result<BTreeMap<&str, usize>> {
    let mut positions = BTreeMap::new();
    for (i, name) in models.iter().enumerate() {
        if name == "__proto__"
            || name.trim().is_empty()
            || positions.insert(name.as_str(), i).is_some()
        {
            return Err(Error::Validation(
                "Forecast model names must be nonblank, unique and not __proto__".into(),
            ));
        }
    }
    Ok(positions)
}

fn index_schedule(spec: &ForecastEvaluationSpec) -> Result<IndexedSchedule<'_>> {
    let mut positions = BTreeMap::new();
    let mut calendar = BTreeMap::new();
    let mut units = BTreeMap::new();
    let mut keys = BTreeSet::new();
    for (i, s) in spec.schedule.iter().enumerate() {
        let labels = [
            &s.issuer,
            &s.id,
            &s.target,
            &s.unit,
            &s.cohort,
            &s.scenario,
            &s.slot,
        ];
        if labels.iter().any(|x| x.trim().is_empty())
            || positions.insert(s.id.as_str(), i).is_some()
            || !keys.insert((
                &s.issuer,
                &s.target,
                &s.scenario,
                &s.slot,
                s.period,
                s.decision,
                s.cutoff,
            ))
            || s.period < s.origin
        {
            return Err(Error::Validation(format!(
                "Invalid or duplicate forecast schedule at row {i}"
            )));
        }
        if calendar
            .insert((s.issuer.as_str(), s.period), s.period_end)
            .is_some_and(|end| end != s.period_end)
            || calendar
                .insert((s.issuer.as_str(), s.origin), s.origin_end)
                .is_some_and(|end| end != s.origin_end)
            || units
                .insert((&s.issuer, &s.target), &s.unit)
                .is_some_and(|unit| unit != &s.unit)
        {
            return Err(Error::Validation(format!(
                "Conflicting forecast calendar or unit at schedule row {i}"
            )));
        }
    }
    Ok(IndexedSchedule {
        positions,
        calendar,
    })
}

fn validate_calendar(
    calendar: &BTreeMap<(&str, i32), i32>,
    schedule: &[ForecastSchedule],
) -> Result<()> {
    let mut previous = None;
    for (&(issuer, _), &end) in calendar {
        if previous.is_some_and(|(last, day)| last == issuer && end <= day) {
            return Err(Error::Validation(
                "Fiscal period ends must increase within each issuer".into(),
            ));
        }
        previous = Some((issuer, end));
    }
    for s in schedule {
        let issuer = s.issuer.as_str();
        let previous = calendar
            .range((issuer, i32::MIN)..(issuer, s.origin))
            .next_back()
            .map(|(_, &end)| end);
        if !eligible_slot(
            s.cutoff,
            s.decision,
            previous,
            s.origin_end,
            s.period > s.origin,
        ) {
            return Err(Error::Validation(format!(
                "Decision outside the fiscal slot for {}",
                s.id
            )));
        }
    }
    Ok(())
}

fn index_actuals<'a>(
    actuals: &'a [ForecastActual],
    calendar: &BTreeMap<(&str, i32), i32>,
) -> Result<IndexedActuals<'a>> {
    let mut releases = BTreeMap::new();
    let mut ids = BTreeMap::new();
    for (i, a) in actuals.iter().enumerate() {
        let identity = (a.issuer.as_str(), a.target.as_str(), a.period, a.available);
        if a.id.trim().is_empty()
            || a.target.trim().is_empty()
            || a.issuer.trim().is_empty()
            || ids.insert(a.id.as_str(), a).is_some()
            || !a.value.is_finite()
            || calendar
                .get(&(a.issuer.as_str(), a.period))
                .is_some_and(|&end| a.available < end)
            || releases.insert(identity, i).is_some()
        {
            return Err(Error::Validation(format!(
                "Invalid or duplicate actual release at row {i}"
            )));
        }
    }
    Ok(IndexedActuals { releases, ids })
}

fn available_release_day(
    spec: &ForecastEvaluationSpec,
    schedule: &IndexedSchedule<'_>,
    actuals: &IndexedActuals<'_>,
    s: &ForecastSchedule,
    period: i32,
    id: Option<&str>,
) -> Option<i32> {
    if let Some(id) = id {
        return actuals
            .ids
            .get(id)
            .filter(|a| a.issuer == s.issuer && a.target == s.target && a.period == period)
            .map(|a| a.available);
    }
    let key = |day| (s.issuer.as_str(), s.target.as_str(), period, day);
    actuals
        .releases
        .range(key(i32::MIN)..=key(i32::MAX))
        .next()
        .map(|(_, &i)| spec.actuals[i].available)
        .or_else(|| schedule.calendar.get(&(s.issuer.as_str(), period)).copied())
}

fn index_attempts(
    spec: &ForecastEvaluationSpec,
    models: &BTreeMap<&str, usize>,
    schedule: &IndexedSchedule<'_>,
    actuals: &IndexedActuals<'_>,
) -> Result<Vec<Vec<Option<usize>>>> {
    let mut attempts = vec![vec![None; spec.models.len()]; spec.schedule.len()];
    for (i, p) in spec.forecasts.iter().enumerate() {
        let &entry = schedule
            .positions
            .get(p.schedule_id.as_str())
            .ok_or_else(|| Error::Validation(format!("Unknown schedule at forecast row {i}")))?;
        let &model = models
            .get(p.model.as_str())
            .ok_or_else(|| Error::Validation(format!("Undeclared model at forecast row {i}")))?;
        let s = &spec.schedule[entry];
        validate_point(p, s, |period, id| {
            available_release_day(spec, schedule, actuals, s, period, id)
        })?;
        if attempts[entry][model].replace(i).is_some() {
            return Err(Error::Validation(format!(
                "Duplicate model attempt at forecast row {i}"
            )));
        }
    }
    Ok(attempts)
}

fn row_exclusion(
    spec: &ForecastEvaluationSpec,
    s: &ForecastSchedule,
    forecast_rows: &[Option<usize>],
    actual: Option<usize>,
) -> Option<ForecastExclusion> {
    if forecast_rows.contains(&None) {
        Some(ForecastExclusion::Incomplete)
    } else if forecast_rows
        .iter()
        .flatten()
        .any(|&j| spec.forecasts[j].value.is_none())
    {
        Some(ForecastExclusion::Failed)
    } else if s.period_end > spec.as_of {
        Some(ForecastExclusion::Unmatured)
    } else if actual.is_none() {
        Some(ForecastExclusion::ActualUnavailable)
    } else {
        None
    }
}

struct PointArrays {
    predictions: Vec<Option<f64>>,
    errors: Vec<Option<f64>>,
    issued: Vec<Option<i32>>,
    reasons: Vec<Option<String>>,
}

fn point_arrays(
    spec: &ForecastEvaluationSpec,
    schedule_id: &str,
    forecast_rows: &[Option<usize>],
    actual_value: Option<f64>,
) -> Result<PointArrays> {
    let mut predictions = Vec::with_capacity(forecast_rows.len());
    let mut errors = Vec::with_capacity(forecast_rows.len());
    let mut issued = Vec::with_capacity(forecast_rows.len());
    let mut reasons = Vec::with_capacity(forecast_rows.len());
    for index in forecast_rows {
        let point = index.map(|j| &spec.forecasts[j]);
        let prediction = point.and_then(|p| p.value);
        let error = prediction.zip(actual_value).map(|(v, actual)| v - actual);
        if error.is_some_and(|v| !v.is_finite()) {
            return Err(Error::Computation(format!(
                "Forecast error overflow for {schedule_id}"
            )));
        }
        predictions.push(prediction);
        errors.push(error);
        issued.push(point.map(|p| p.issued));
        reasons.push(point.map_or_else(|| Some("Missing forecast".into()), |p| p.reason.clone()));
    }
    Ok(PointArrays {
        predictions,
        errors,
        issued,
        reasons,
    })
}

fn build_match_rows(
    spec: &ForecastEvaluationSpec,
    attempts: Vec<Vec<Option<usize>>>,
    actuals: &IndexedActuals<'_>,
) -> Result<Vec<ForecastMatch>> {
    let mut rows = Vec::with_capacity(spec.schedule.len());
    for (i, (s, forecast_rows)) in spec.schedule.iter().zip(attempts).enumerate() {
        let key = |day| (s.issuer.as_str(), s.target.as_str(), s.period, day);
        let first = actuals
            .releases
            .range(key(i32::MIN)..=key(i32::MAX))
            .next()
            .map(|(_, &index)| index);
        let has_forecast = forecast_rows
            .iter()
            .flatten()
            .any(|&j| spec.forecasts[j].value.is_some());
        if has_forecast && first.is_some_and(|j| spec.actuals[j].available <= s.decision) {
            return Err(Error::Validation(format!(
                "Forecast decision must precede first publication for {}",
                s.id
            )));
        }
        if s.decision > spec.as_of {
            continue;
        }
        let known_first = first.filter(|&j| spec.actuals[j].available <= spec.as_of);
        let actual = match spec.policy {
            ReleasePolicy::First => known_first,
            ReleasePolicy::Latest => actuals
                .releases
                .range(key(i32::MIN)..=key(spec.as_of))
                .next_back()
                .map(|(_, &j)| j),
        };
        let exclusion = row_exclusion(spec, s, &forecast_rows, actual);
        let actual_value = actual.map(|j| spec.actuals[j].value);
        let points = point_arrays(spec, &s.id, &forecast_rows, actual_value)?;
        rows.push(ForecastMatch {
            schedule_row: i,
            schedule: s.clone(),
            horizon: s.period.abs_diff(s.origin),
            post_close: s.decision > s.period_end,
            forecast_rows,
            issued: points.issued,
            reasons: points.reasons,
            predictions: points.predictions,
            errors: points.errors,
            first_actual_row: known_first,
            first_actual_id: known_first.map(|j| spec.actuals[j].id.clone()),
            actual_row: actual,
            actual_id: actual.map(|j| spec.actuals[j].id.clone()),
            actual_value,
            actual_available: actual.map(|j| spec.actuals[j].available),
            exclusion,
        });
    }
    Ok(rows)
}

// Keep every revision visible but use only the latest complete set per
// target realization, horizon, scenario and recurring update slot.
fn mark_superseded(rows: &mut [ForecastMatch]) {
    for group in
        rows.chunk_by_mut(|a, b| series(a) == series(b) && a.schedule.period == b.schedule.period)
    {
        let mut selected = false;
        for row in group.iter_mut().rev() {
            if matches!(
                row.exclusion,
                Some(ForecastExclusion::Incomplete | ForecastExclusion::Failed)
            ) {
                continue;
            }
            if selected {
                row.exclusion = Some(ForecastExclusion::Superseded);
            }
            selected = true;
        }
    }
}

pub(crate) fn align(spec: &ForecastEvaluationSpec) -> Result<Vec<ForecastMatch>> {
    let models = index_models(&spec.models)?;
    let schedule = index_schedule(spec)?;
    validate_calendar(&schedule.calendar, &spec.schedule)?;
    let actuals = index_actuals(&spec.actuals, &schedule.calendar)?;
    let attempts = index_attempts(spec, &models, &schedule, &actuals)?;
    let mut rows = build_match_rows(spec, attempts, &actuals)?;
    rows.sort_unstable_by(|a, b| {
        (
            series(a),
            a.schedule.period,
            a.schedule.decision,
            a.schedule.cutoff,
        )
            .cmp(&(
                series(b),
                b.schedule.period,
                b.schedule.decision,
                b.schedule.cutoff,
            ))
    });
    mark_superseded(&mut rows);
    Ok(rows)
}
