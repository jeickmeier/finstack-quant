//! Empirical quantile recalibration on prior released forecast errors.

use super::encompassing_example;
use crate::{
    ForecastEvaluationSpec, ForecastMatch, ForecastPoint, ForecastSchedule, check_workspace,
    evaluation::forecast::{align, alignment_workspace},
};
use finstack_quant_core::{Error, Result, math::stats::quantile_sorted};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One indicator's month availability and target lag at forecast issue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalibrationFeed {
    /// Distinct series label, including its aggregation convention.
    pub name: String,
    /// Visible indicator months in fiscal quarter order. All false means lag only.
    pub months: [bool; 3],
    /// Positive quarterly lag of the target release used alongside this indicator.
    pub lag: usize,
}

/// Information available to a frozen forecast.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalibrationVintage {
    /// Exact scheduled comparison to which this evidence belongs.
    pub schedule_id: String,
    /// Unordered indicators, empty for a model without monthly inputs.
    pub feeds: Vec<CalibrationFeed>,
}

/// One as-of adjustment of an archived point or central decile pair.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecalibrateSpec {
    /// One-model archive including the current forecast. Set as_of to the current
    /// cutoff. The release policy applies to prior errors. Omit cohort bootstrap.
    pub archive: ForecastEvaluationSpec,
    /// Current schedule ID. Its decision must follow the cutoff.
    pub schedule_id: String,
    /// One record per schedule, including the current forecast.
    pub vintages: Vec<CalibrationVintage>,
    /// Maximum number of most recent comparable, matured observations.
    pub window: usize,
    /// Required count of comparable historical errors, from two to window.
    pub min_errors: usize,
}

/// Raw prediction and adjusted P10/P90 with the matched release history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecalibrateFit {
    /// Original forecast, with any submitted quantiles and bounds unchanged.
    pub original: ForecastPoint,
    /// Forecast reissued at the cutoff with adjusted P10/P90 and interval bounds.
    /// Its point and any submitted median are preserved.
    pub adjusted: Option<ForecastPoint>,
    /// Zero-based input schedule indices in chronological order.
    pub rows: Vec<usize>,
    /// Zero-based input release indices, one per retained schedule index.
    pub actual_rows: Vec<usize>,
    /// Reason for withholding an adjusted interval.
    pub unavailable: Option<String>,
}

type Feeds<'a> = BTreeMap<&'a str, ([bool; 3], usize)>;

fn feeds(spec: &RecalibrateSpec) -> Result<BTreeMap<&str, Feeds<'_>>> {
    let mut by_id = BTreeMap::new();
    let mut count = 0usize;
    for vintage in &spec.vintages {
        let mut indicators = BTreeMap::new();
        count = count.saturating_add(vintage.feeds.len());
        check_workspace(count.saturating_mul(16))?;
        for feed in &vintage.feeds {
            if feed.name.trim().is_empty()
                || feed.lag == 0
                || indicators
                    .insert(feed.name.as_str(), (feed.months, feed.lag))
                    .is_some()
            {
                return Err(Error::Validation(
                    "Use distinct named feeds with positive lags".into(),
                ));
            }
        }
        if by_id
            .insert(vintage.schedule_id.as_str(), indicators)
            .is_some()
        {
            return Err(Error::Validation("Duplicate calibration vintage".into()));
        }
    }
    if by_id.len() != spec.archive.schedule.len()
        || spec
            .archive
            .schedule
            .iter()
            .any(|s| !by_id.contains_key(s.id.as_str()))
    {
        return Err(Error::Validation(
            "Supply one calibration vintage per schedule".into(),
        ));
    }
    Ok(by_id)
}

fn comparable(current: &ForecastSchedule, row: &ForecastMatch) -> bool {
    row.exclusion.is_none()
        && row.schedule.period < current.period
        && row.horizon == current.period.abs_diff(current.origin)
        && row.post_close == (current.decision > current.period_end)
        && row.schedule.issuer == current.issuer
        && row.schedule.target == current.target
        && row.schedule.unit == current.unit
        && row.schedule.scenario == current.scenario
        && row.schedule.slot == current.slot
        && row.schedule.cohort == current.cohort
}

fn tails(p: &ForecastPoint) -> Option<[f64; 2]> {
    if p.base_id.is_none() || p.has_crossing() {
        return None;
    }
    match (p.p10, p.p90) {
        (Some(lo), Some(hi)) => Some([lo, hi]),
        (None, None) => p.value.map(|v| [v, v]),
        _ => None,
    }
}

/// Recalibrate a central 80% interval using prior signed forecast errors.
///
/// For each endpoint add the type-7 sample quantile of actual minus that
/// endpoint. For a point-only forecast use actual minus point for both tails.
/// Only prior errors with the same reporting depth, input months, target lags,
/// series, horizon, scenario, slot and cohort count. The empirical adjustment
/// does not guarantee future coverage under dependence or structural change.
///
/// # Arguments
///
/// * `spec` - A single named model, current schedule ID, information vintages
///   and rolling support limits. All forecasts and outcomes share the declared
///   target units. Only releases through the current inclusive cutoff are used.
///
/// # Errors
///
/// Rejects ambiguous schedules, mismatched settings, invalid feed evidence,
/// malformed forecasts, excessive workspaces and nonrepresentable arithmetic.
pub fn recalibrate(spec: &RecalibrateSpec) -> Result<RecalibrateFit> {
    let archive = &spec.archive;
    if archive.models.len() != 1
        || archive.bootstrap.is_some()
        || spec.window < spec.min_errors
        || spec.min_errors < 2
    {
        return Err(Error::Validation(
            "Calibration needs one model, no bootstrap and window >= min_errors >= 2".into(),
        ));
    }
    check_workspace(
        alignment_workspace(archive).saturating_add(spec.vintages.len().saturating_mul(16)),
    )?;
    let current = archive
        .schedule
        .iter()
        .find(|s| s.id == spec.schedule_id)
        .ok_or_else(|| Error::Validation("Unknown current calibration schedule".into()))?;
    if archive.as_of != current.cutoff {
        return Err(Error::Validation(
            "Calibration must use the current schedule cutoff".into(),
        ));
    }
    let history = align(archive)?;
    let evidence = feeds(spec)?;
    let point = archive
        .forecasts
        .iter()
        .find(|p| p.schedule_id == current.id)
        .ok_or_else(|| Error::Validation("Missing current forecast".into()))?;
    let mut result = RecalibrateFit {
        original: point.clone(),
        adjusted: None,
        rows: Vec::new(),
        actual_rows: Vec::new(),
        unavailable: None,
    };
    let Some(base) = tails(point) else {
        result.unavailable = Some("Require a successful forecast, verified reporting depth and uncrossed tails or neither tail".into());
        return Ok(result);
    };
    let mut errors = [Vec::new(), Vec::new()];
    for row in history.iter().rev().filter(|r| comparable(current, r)) {
        let Some((i, j)) = row.forecast_rows[0].zip(row.actual_row) else {
            continue;
        };
        let prior = &archive.forecasts[i];
        if prior.steps != point.steps
            || prior.p10.is_some() != point.p10.is_some()
            || evidence[row.schedule.id.as_str()] != evidence[current.id.as_str()]
        {
            continue;
        }
        let Some(pair) = tails(prior) else { continue };
        result.rows.push(row.schedule_row);
        result.actual_rows.push(j);
        for (sample, endpoint) in errors.iter_mut().zip(pair) {
            let error = archive.actuals[j].value - endpoint;
            if !error.is_finite() {
                return Err(Error::Internal("Calibration error overflowed".into()));
            }
            sample.push(error);
        }
        if result.rows.len() == spec.window {
            break;
        }
    }
    result.rows.reverse();
    result.actual_rows.reverse();
    if result.rows.len() < spec.min_errors {
        result.unavailable =
            Some("Insufficient matured errors at the current information set".into());
        return Ok(result);
    }
    let mut adjusted = point.clone();
    adjusted.issued = archive.as_of;
    let mut endpoints = base;
    for ((values, endpoint), q) in errors.iter_mut().zip(&mut endpoints).zip([0.1, 0.9]) {
        values.sort_unstable_by(f64::total_cmp);
        *endpoint += quantile_sorted(values, q)?
            .ok_or_else(|| Error::Internal("Missing calibration quantile".into()))?;
        if !endpoint.is_finite() {
            return Err(Error::Internal("Calibration endpoint overflowed".into()));
        }
    }
    adjusted.p10 = Some(endpoints[0]);
    adjusted.p90 = Some(endpoints[1]);
    adjusted.lower = adjusted.p10;
    adjusted.upper = adjusted.p90;
    if adjusted.has_crossing() {
        result.unavailable = Some("Recalibration would cross the submitted quantiles".into());
    } else {
        result.adjusted = Some(adjusted);
    }
    Ok(result)
}

pub(crate) fn recalibrate_example() -> RecalibrateSpec {
    let mut archive = encompassing_example().evaluation;
    archive.as_of = 899;
    archive.models.truncate(1);
    archive.forecasts.retain(|p| p.model == "analyst");
    let vintages = archive
        .schedule
        .iter()
        .map(|s| CalibrationVintage {
            schedule_id: s.id.clone(),
            feeds: vec![CalibrationFeed {
                name: "orders".into(),
                months: [true, true, false],
                lag: 1,
            }],
        })
        .collect();
    RecalibrateSpec {
        archive,
        schedule_id: "review-10".into(),
        vintages,
        window: 8,
        min_errors: 6,
    }
}
