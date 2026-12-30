//! Empirical quantile recalibration on prior released forecast errors.
//!
//! Freeze the current forecast at its information cutoff. Reuse the evaluation
//! calendar and supersession rules for the one-model history, then filter on
//! vintage evidence before selecting the most recent comparable periods.

use crate::{
    ForecastEvaluationSpec, ForecastMatch, ForecastPoint, ForecastSchedule, check_workspace,
    evaluation::forecast::{align, alignment_workspace},
};
use finstack_quant_core::{Error, Result, math::stats::quantile_sorted};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One indicator's month availability and target lag at forecast issue.
///
/// Use the same name only for the same series and aggregation. Even a lag-only
/// feed must match by name, visible months and lag across calibration rows.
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

/// Release evidence for a single scheduled forecast.
///
/// Provide one record per scheduled comparison, including unsuccessful attempts.
/// Feed order is immaterial. Within each record names must be unique and nonblank.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalibrationVintage {
    /// Exact ID from the archive schedule. Include a record even for
    /// an omitted or failed forecast so vintage coverage can be checked.
    pub schedule_id: String,
    /// Unordered indicators, empty for a model without monthly inputs.
    pub feeds: Vec<CalibrationFeed>,
}

/// One as-of adjustment of an archived point or central decile pair.
///
/// Include the original current attempt, earlier attempts, their target
/// releases and the specific base releases used at issue. A named base must
/// identify this issuer and target in the declared base period, already
/// published by issue. See [`crate::recalibrate()`] for the support rules.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecalibrateSpec {
    /// One-model archive including the current forecast. Set as_of to the current
    /// cutoff. The release policy applies to prior errors. Omit cohort bootstrap.
    pub archive: ForecastEvaluationSpec,
    /// Current schedule ID. Its decision must follow the cutoff.
    pub schedule_id: String,
    /// One record per schedule ID, in any order. Only histories matching
    /// the current feed names, visible-month masks and quarterly lags
    /// contribute to the adjustment.
    pub vintages: Vec<CalibrationVintage>,
    /// Maximum number of most recent comparable, matured observations.
    /// Count eligible target periods after filtering, without padding gaps.
    pub window: usize,
    /// Required count of comparable historical errors, from two to window.
    pub min_errors: usize,
}

/// Raw prediction and optional central 80% interval with its calibration sample.
///
/// `rows[i]` and `actual_rows[i]` are a pair of source indices into the
/// schedule and actuals, respectively. They survive insufficient support or
/// a rejected adjusted interval. An ineligible current attempt yields no pairs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecalibrateFit {
    /// Original forecast, with any submitted quantiles and bounds unchanged.
    pub original: ForecastPoint,
    /// Optional forecast reissued at `archive.as_of` with adjusted P10/P90
    /// as its lower and upper bounds in target units. The point and any
    /// submitted median are preserved. Absent if the current attempt is
    /// ineligible, support is insufficient or the adjustment would cross
    /// a submitted quantile.
    pub adjusted: Option<ForecastPoint>,
    /// Zero-based schedule indices, oldest first, up to the requested window.
    /// Each is a matched, earlier target period with the same issuer, target,
    /// units, scenario, slot, cohort, horizon and post-close status. Both
    /// forecasts need verified bases, equal steps, identical feed evidence
    /// and uncrossed quantiles with the same tail availability.
    pub rows: Vec<usize>,
    /// Zero-based target release indices selected under the archive policy
    /// through the current cutoff, paired one-to-one with `rows` in the same order.
    pub actual_rows: Vec<usize>,
    /// Reason for withholding the interval, present exactly when `adjusted` is absent.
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
/// endpoint. With neither tail supplied use actual minus point for both tails.
/// Explicit interval bounds do not substitute for P10 and P90. A submitted
/// median may be retained in either case. A crossing flag or an inversion
/// among any supplied quantiles disqualifies that forecast.
/// Only prior errors with the same reporting depth, input months, target lags,
/// series, horizon, scenario, slot and cohort count. The empirical adjustment
/// does not guarantee future coverage under dependence or structural change.
///
/// Each base ID names the release available to its own forecast. The IDs
/// may differ across periods, but the distance from base period to target
/// must match. Compare feed sets by name, month mask and target lag. The
/// decision is post-close only if strictly later than the target period end.
/// Apply the window after filtering earlier matched periods. See
/// [`crate::RecalibrateFit`] for the full set of matching keys.
///
/// # References
///
/// Hyndman and Fan (1996), [Sample Quantiles in Statistical Packages](https://robjhyndman.com/publications/quantiles/).
/// The endpoint corrections use type 7. The vintage matching and rolling
/// window are specific to this implementation.
///
/// # Arguments
///
/// * `spec` - A [`crate::RecalibrateSpec`] for exactly one model without
///   bootstrap settings. Identify the current scheduled attempt by ID and
///   set `archive.as_of` to its information cutoff, in days since 1970-01-01.
///   Include the issue-time base releases, earlier predictions and target
///   releases in the same units. Supply one [`crate::CalibrationVintage`] per
///   schedule, including the current one. Set `window` to the maximum number
///   of comparable prior errors to keep, and `min_errors` between two and
///   that limit inclusive. A short history leaves the forecast unadjusted.
///
/// # Returns
///
/// The original attempt, matched source indices and either a reissued
/// forecast or an `unavailable` reason. A failed current attempt, missing
/// base evidence, a lone tail, a crossing, too few eligible errors or
/// crossing adjusted quantiles can all produce `Ok` with `adjusted = None`.
///
/// # Errors
///
/// Rejects a missing current attempt, a scoring date different from the
/// current cutoff, invalid or future named releases, ambiguous schedules,
/// invalid feeds, a model count other than one, bootstrap settings,
/// malformed forecasts, excessive workspaces and nonrepresentable arithmetic.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::*;
///
/// let current = ForecastSchedule {
///     id: "q2".into(), issuer: "A".into(), target: "sales".into(),
///     unit: "USD".into(), scenario: "base".into(), slot: "early".into(),
///     cohort: "shops".into(), origin: 2, origin_end: 180, period: 2,
///     period_end: 180, decision: 102, cutoff: 101,
/// };
/// let result = recalibrate(&RecalibrateSpec {
///     archive: ForecastEvaluationSpec {
///         as_of: 101, models: vec!["bridge".into()], bootstrap: None,
///         loss: ForecastLoss::Absolute, policy: ReleasePolicy::First,
///         schedule: vec![current],
///         forecasts: vec![ForecastPoint {
///             schedule_id: "q2".into(), model: "bridge".into(), issued: 101,
///             value: Some(42.), steps: Some(1), base_period: Some(1),
///             base_id: Some("q1-release".into()), ..Default::default()
///         }],
///         actuals: vec![ForecastActual {
///             id: "q1-release".into(), issuer: "A".into(), target: "sales".into(),
///             period: 1, available: 100, value: 40.,
///         }],
///     },
///     schedule_id: "q2".into(), window: 8, min_errors: 2,
///     vintages: vec![CalibrationVintage { schedule_id: "q2".into(), feeds: vec![] }],
/// })?;
/// // The base release verifies depth but supplies no prior forecast error.
/// assert!(result.rows.is_empty());
/// assert!(result.adjusted.is_none() && result.unavailable.is_some());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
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
    let current_evidence = evidence
        .get(current.id.as_str())
        .ok_or_else(|| Error::Internal("Missing calibration vintage for current row".into()))?;
    let mut errors = [Vec::new(), Vec::new()];
    for row in history.iter().rev().filter(|r| comparable(current, r)) {
        let Some((i, j)) = row.forecast_rows[0].zip(row.actual_row) else {
            continue;
        };
        let prior = &archive.forecasts[i];
        let row_evidence = evidence.get(row.schedule.id.as_str()).ok_or_else(|| {
            Error::Internal("Missing calibration vintage for historical row".into())
        })?;
        if prior.steps != point.steps
            || prior.p10.is_some() != point.p10.is_some()
            || row_evidence != current_evidence
        {
            continue;
        }
        let Some(pair) = tails(prior) else { continue };
        result.rows.push(row.schedule_row);
        result.actual_rows.push(j);
        for (sample, endpoint) in errors.iter_mut().zip(pair) {
            let error = archive.actuals[j].value - endpoint;
            if !error.is_finite() {
                return Err(Error::Computation("Calibration error overflowed".into()));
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
            return Err(Error::Computation("Calibration endpoint overflowed".into()));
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
