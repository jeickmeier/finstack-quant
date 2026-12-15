//! Compare rolling forecasts on identical information sets and realized outcomes.
//!
//! The caller supplies frozen predictions for every model in the comparison.
//! See [rolling forecast origins](https://otexts.com/fpptr/tscv.html).

use super::{
    cohorts::{ForecastCohort, cohorts},
    scoring::{groups, summarize},
};
use crate::check_workspace;
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Loss used to compare pairs of predictions on their common sample.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ForecastLoss {
    /// Absolute forecast error in target units.
    #[default]
    Absolute,
    /// Squared forecast error in squared target units.
    Squared,
}

/// Reference law and adjustment applied to the Diebold–Mariano statistic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ForecastAdjustment {
    /// Harvey–Leybourne–Newbold correction and Student t with matched count minus one degrees of freedom.
    Hln,
    /// Unadjusted statistic with a standard normal reference for nonconsecutive origins.
    Asymptotic,
}

/// Frequency of the fiscal ordinal grid used to calculate forecast horizons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ForecastFrequency {
    /// Each ordinal advances by one fiscal quarter.
    #[default]
    Quarterly,
    /// Each ordinal advances by one month.
    Monthly,
}

/// Version of each outcome to use for scoring.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReleasePolicy {
    /// Score the first publication once it has appeared.
    First,
    /// Score the latest revision available through the inclusive scoring day.
    #[default]
    Latest,
}

/// One expected comparison across all requested models, including missing attempts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastSchedule {
    /// Stable, unique identifier shared by the forecasts at this information cutoff.
    pub id: String,
    /// Entity identifier used to match forecasts with released actuals.
    pub issuer: String,
    /// Nonblank series key including reporting basis.
    pub target: String,
    /// Unit of forecasts, actuals and signed errors for this series.
    pub unit: String,
    /// Recurring update label distinguishing successive estimates of a realization.
    pub slot: String,
    /// Scenario name. Conditional paths are scored separately from baseline forecasts.
    pub scenario: String,
    /// Comparable group for equal-issuer aggregation.
    pub cohort: String,
    /// Fiscal decision ordinal. Use the original target ordinal for a post-close decision.
    pub origin: i32,
    /// Last day of the origin period, in whole days since 1970-01-01.
    pub origin_end: i32,
    /// Target fiscal ordinal on the calendar specified by frequency.
    pub period: i32,
    /// Last day of the target fiscal period, in whole days since 1970-01-01.
    pub period_end: i32,
    /// Decision day since 1970-01-01. Must precede the first release for a proposed forecast.
    pub decision: i32,
    /// Inclusive information cutoff in days since 1970-01-01, strictly before the decision.
    pub cutoff: i32,
}

/// One frozen point prediction or an explicit failed attempt.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastPoint {
    /// Stable identifier of the comparison this prediction belongs to.
    pub schedule_id: String,
    /// Model name from the evaluation specification, unique within each scheduled comparison.
    pub model: String,
    /// Issue day since 1970-01-01, at or before the common cutoff.
    pub issued: i32,
    /// Finite point forecast in the target units. Absent only for a failed attempt.
    pub value: Option<f64>,
    /// Nonblank reason for a failed fit. Must be absent when a forecast was supplied.
    pub reason: Option<String>,
    /// Fiscal steps from the observable reporting base at issue to the target.
    /// A count alone does not establish eligibility for inference.
    pub steps: Option<usize>,
    /// Fiscal ordinal of that base. Supply together with `base_id` and `steps`.
    pub base_period: Option<i32>,
    /// ID of the issuer and target release already available at issue.
    pub base_id: Option<String>,
    /// Inclusive lower endpoint. Supply both bounds or neither. A valid P10/P90 pair supplies coverage when omitted.
    pub lower: Option<f64>,
    /// Inclusive finite upper interval endpoint, at least as large as the lower endpoint.
    pub upper: Option<f64>,
    /// True if the submitted quantiles crossed, including when the endpoints were
    /// suppressed. Defaults to false. Raw inverted levels are also counted.
    #[serde(default)]
    pub crossed: bool,
    /// Optional predictive 10th percentile in target units.
    pub p10: Option<f64>,
    /// Optional predictive median in target units.
    pub p50: Option<f64>,
    /// Optional predictive 90th percentile in target units.
    pub p90: Option<f64>,
}

impl ForecastPoint {
    fn inverted(&self) -> bool {
        let levels = [self.p10, self.p50, self.p90].into_iter().flatten();
        !levels.is_sorted()
    }

    pub(crate) fn has_crossing(&self) -> bool {
        self.crossed || self.inverted()
    }

    /// Explicit interval bounds take precedence over a supported central 80% interval.
    pub(super) fn interval(&self) -> Option<(f64, f64)> {
        self.lower
            .zip(self.upper)
            .or_else(|| self.p10.zip(self.p90).filter(|_| !self.has_crossing()))
    }
}

/// A dated release or revision of one realized target.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastActual {
    /// Stable identifier unique to this actual release.
    pub id: String,
    /// Entity identifier from the schedule.
    pub issuer: String,
    /// Measure identifier from the schedule.
    pub target: String,
    /// Fiscal period measured by this release.
    pub period: i32,
    /// Publication day since 1970-01-01, at or after the target period end.
    pub available: i32,
    /// Finite observed outcome in target units, including legitimate zeros.
    pub value: f64,
}

/// Moving-block uncertainty for common-date cohort loss differences.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastBootstrap {
    /// Seed for deterministic resampling of aligned issuer panels.
    pub seed: u32,
    /// Number of replication draws, at least two.
    pub replications: usize,
    /// Positive number of consecutive fiscal periods in one block.
    pub block_length: usize,
}

/// Inputs for one reproducible as-of comparison over rolling origins.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastEvaluationSpec {
    /// Inclusive scoring day in whole days since 1970-01-01.
    pub as_of: i32,
    /// Ordered list of at least two unique nonblank names. Every comparison requires all named models.
    /// The key `__proto__` is reserved for JavaScript object transport.
    pub models: Vec<String>,
    /// Loss function for paired comparisons. Defaults to absolute error.
    #[serde(default)]
    pub loss: ForecastLoss,
    /// Fiscal grid, quarterly by default.
    #[serde(default)]
    pub frequency: ForecastFrequency,
    /// Actual revision rule, latest available by default.
    #[serde(default)]
    pub policy: ReleasePolicy,
    /// Optional common-date block bootstrap for cohort comparisons.
    pub bootstrap: Option<ForecastBootstrap>,
    /// Required schedule. Each row expects every named model at one common cutoff.
    pub schedule: Vec<ForecastSchedule>,
    /// Frozen attempts, possibly empty. Missing models remain visible as exclusions.
    pub forecasts: Vec<ForecastPoint>,
    /// Dated outcomes and revisions. May be empty before the first publication.
    pub actuals: Vec<ForecastActual>,
}

/// Diagnostic for a prediction set outside the common evaluation sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ForecastExclusion {
    /// At least one model has no prediction at this exact information cutoff.
    Incomplete,
    /// All models attempted but one or more failed.
    Failed,
    /// A later complete training vintage covers the same target, origin and horizon.
    Superseded,
    /// The forecasted period lies after the evaluation cutoff.
    Unmatured,
    /// The forecasted period has ended but no release was known at the cutoff.
    ActualUnavailable,
}

/// Source rows for one scheduled comparison. All indices are zero-based.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastMatch {
    /// Input schedule row before sorting.
    pub schedule_row: usize,
    /// Original schedule identifier.
    pub schedule_id: String,
    /// Entity identifier used to match forecasts with released actuals.
    pub issuer: String,
    /// Nonblank series key including reporting basis.
    pub target: String,
    /// Unit of forecasts, actuals and signed errors for this series.
    pub unit: String,
    /// Recurring update label distinguishing successive estimates of a realization.
    pub slot: String,
    /// Scenario name. Conditional paths are scored separately from baseline forecasts.
    pub scenario: String,
    /// Comparable group for equal-issuer aggregation.
    pub cohort: String,
    /// Fiscal decision ordinal. Use the original target ordinal for a post-close decision.
    pub origin: i32,
    /// Last day of the origin period, in whole days since 1970-01-01.
    pub origin_end: i32,
    /// Target fiscal ordinal on the calendar specified by frequency.
    pub period: i32,
    /// Last day of the target fiscal period, in whole days since 1970-01-01.
    pub period_end: i32,
    /// Decision day since 1970-01-01. Must precede the first release for a proposed forecast.
    pub decision: i32,
    /// Inclusive information cutoff in days since 1970-01-01, strictly before the decision.
    pub cutoff: i32,
    /// Target ordinal less decision ordinal, zero for current and post-close estimates.
    pub horizon: u32,
    /// Whether the decision was made after the target period closed.
    pub post_close: bool,
    /// Input prediction indices in model order, absent for missing attempts.
    pub forecast_rows: Vec<Option<usize>>,
    /// Original issue days by model in whole days since 1970-01-01.
    pub issued: Vec<Option<i32>>,
    /// Missing or failed attempt reasons by model.
    pub reasons: Vec<Option<String>>,
    /// Prediction minus realized outcome in target units for each available matched model.
    pub errors: Vec<Option<f64>>,
    /// First actual input row, absent before publication.
    pub first_actual_row: Option<usize>,
    /// Identifier of the first publication known at the scoring cutoff.
    pub first_actual_id: Option<String>,
    /// Input actual row selected by the release policy.
    pub actual_row: Option<usize>,
    /// Stable identifier of the scored version.
    pub actual_id: Option<String>,
    /// Publication day of the selected actual, in whole days since 1970-01-01.
    pub actual_available: Option<i32>,
    /// Reason for exclusion. An absent reason marks a scored comparison.
    pub exclusion: Option<ForecastExclusion>,
}

/// Scheduled model counts. Planned equals missing plus attempted. Attempted equals
/// failed plus pending plus matched plus excluded.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastCounts {
    /// Expected model attempts on decisions through the scoring day.
    pub planned: usize,
    /// Supplied forecasts or explicit failures.
    pub attempted: usize,
    /// Expected attempts with no corresponding row.
    pub missing: usize,
    /// Attempted predictions without usable values.
    pub failed: usize,
    /// Complete predictions awaiting maturity or first publication.
    pub pending: usize,
    /// Predictions used in common-sample comparisons.
    pub matched: usize,
    /// Usable predictions excluded for incomplete, failed or superseded comparison sets.
    pub excluded: usize,
}

/// Marginal quantile accuracy among forecasts carrying this level.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastQuantileScore {
    /// Quantile probability as a fraction.
    pub level: f64,
    /// Number of scored forecasts at this level.
    pub count: usize,
    /// Realizations strictly below the predicted quantile.
    pub below: usize,
    /// Realizations exactly at the predicted quantile.
    pub ties: usize,
    /// Fraction of outcomes at or below the quantile, including ties.
    pub coverage: f64,
    /// Mean asymmetric absolute loss in target units.
    pub pinball: f64,
}

/// Central 80% predictive interval accuracy, excluding crossed intervals.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastIntervalScore {
    /// Number of noncrossing intervals from P10 to P90.
    pub count: usize,
    /// Fraction of outcomes between the inclusive bounds.
    pub coverage: f64,
    /// Mean width in target units.
    pub width: f64,
    /// Mean width plus ten times each distance outside the interval.
    pub score: f64,
}

/// Point and interval accuracy on a model's matched sample.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastScore {
    /// Mean forecast minus actual. Positive bias indicates overprediction.
    pub bias: f64,
    /// Mean absolute error in the same units as the target.
    pub mae: f64,
    /// Root mean squared error in the same units as the target.
    pub rmse: f64,
    /// Matched predictions with explicit bounds or a valid central decile interval.
    pub intervals: usize,
    /// Fraction of those intervals containing the actual, absent for zero intervals.
    pub coverage: Option<f64>,
    /// Marginal P10, P50 and P90 scores on supplied observations.
    pub quantiles: Vec<ForecastQuantileScore>,
    /// Predictive 80% interval accuracy, absent without valid quantile pairs.
    pub interval: Option<ForecastIntervalScore>,
    /// Number of observations with any quantile inversion.
    pub crossings: usize,
    /// Regression of realized outcomes on this model's point forecasts.
    pub calibration: ForecastCalibration,
}

/// Mincer–Zarnowitz calibration on the common sample with Bartlett HAC inference.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastCalibration {
    /// Estimated constant in target units, absent if the regression cannot be fit.
    pub intercept: Option<f64>,
    /// Estimated forecast coefficient, absent if the regression cannot be fit.
    pub slope: Option<f64>,
    /// Joint Wald statistic for zero intercept and unit slope, when estimable.
    pub statistic: Option<f64>,
    /// Upper-tail probability under a chi-square distribution with two degrees of freedom.
    pub p_value: Option<f64>,
    /// Reason the joint test is undefined, absent on success.
    pub unavailable: Option<String>,
}

/// Paired accuracy and two-sided Diebold–Mariano test of equal expected losses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastComparison {
    /// Earlier model in the requested order.
    pub first: String,
    /// Later model in the requested order, the reference for relative improvement.
    pub second: String,
    /// Mean loss of the first minus that of the second. Negative favors the first.
    pub mean_difference: f64,
    /// Fraction of the second model's mean loss saved by the first, absent for zero baseline loss or overflow.
    pub relative_improvement: Option<f64>,
    /// Signed statistic under the indicated adjustment, absent when inference is unavailable.
    pub statistic: Option<f64>,
    /// Two-sided probability for equal expected loss, absent when inference is unavailable.
    pub p_value: Option<f64>,
    /// Adjustment selected according to the spacing of the matched origins.
    pub adjustment: ForecastAdjustment,
    /// Reason the paired test is undefined, absent on success.
    pub unavailable: Option<String>,
}

/// Accuracy and paired losses for a single series at one horizon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastSummary {
    /// Series identifier. Scores never pool dissimilar targets or units.
    pub target: String,
    /// Entity for this group of forecast errors.
    pub issuer: String,
    /// Unit of forecast and actual on this reporting basis.
    pub unit: String,
    /// Recurring update label.
    pub slot: String,
    /// Scenario name, separating conditional paths from baseline forecasts.
    pub scenario: String,
    /// Comparable group used for equal-issuer aggregation.
    pub cohort: String,
    /// Whether the group consists of post-close estimates.
    pub post_close: bool,
    /// Actual revision rule applied to this group.
    pub policy: ReleasePolicy,
    /// Reason fiscal-grid inference is suppressed, when applicable.
    pub inference_unavailable: Option<String>,
    /// Verified common reporting depth used for testing, absent when unsupported.
    pub tested_depth: Option<usize>,
    /// Number of calendar periods ahead.
    pub horizon: u32,
    /// Origins with all named predictions and an available actual.
    pub matched: usize,
    /// Candidate origin-vintage sets excluded from the common sample.
    pub excluded: usize,
    /// Accuracy and calibration keyed by model name, empty without matched observations.
    pub scores: BTreeMap<String, ForecastScore>,
    /// Every unordered pair in model-list order, empty without matched observations.
    pub comparisons: Vec<ForecastComparison>,
    /// Exact pair counts from lag zero through tested depth minus one, empty without eligible tests.
    pub lag_pairs: Vec<usize>,
}

/// Dated evaluation with common support and traceable exclusions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastEvaluation {
    /// Inclusive evaluation cutoff supplied by the caller.
    pub as_of: i32,
    /// Model names in the order used for source row vectors and pairwise comparisons.
    pub models: Vec<String>,
    /// Loss used in every pairwise comparison.
    pub loss: ForecastLoss,
    /// Frequency of the fiscal grid.
    pub frequency: ForecastFrequency,
    /// Actual revision rule applied to every comparison.
    pub policy: ReleasePolicy,
    /// Seed, replications and fiscal block length requested for cohort intervals.
    pub bootstrap: Option<ForecastBootstrap>,
    /// Accounting of all expected individual model attempts.
    pub counts: ForecastCounts,
    /// Comparable issuer groups with paired distribution and point comparisons.
    pub cohorts: Vec<ForecastCohort>,
    /// Total scored comparisons across targets and horizons.
    pub matched: usize,
    /// Total omitted candidate sets among origins known by the cutoff.
    pub excluded: usize,
    /// Comparisons in issuer, target, horizon, scenario and slot order.
    pub summaries: Vec<ForecastSummary>,
    /// All known candidate sets including superseded decisions and failed attempts.
    pub rows: Vec<ForecastMatch>,
}

/// Evaluate forecasts on a complete schedule using information and release dates.
///
/// Match all models on the latest complete cutoff within a recurring slot for
/// one realization. Score each issuer separately before cohort aggregation.
/// Comparisons are ordered first model minus second model. Point inference
/// uses Bartlett covariance up to fiscal lag horizon minus one for supported
/// positive horizons. No multiple-comparison adjustment is applied.
///
/// # Arguments
///
/// * `spec` - Ordered model names, nonempty decision schedule, supplied forecasts
///   and dated releases. Days are since 1970-01-01. Fiscal periods are consecutive
///   monthly or quarterly ordinals. First or latest publication is selected
///   through the inclusive scoring day. The loss defaults to absolute error.
///
/// # Errors
///
/// Rejects ambiguous schedules, revisions or attempts, inconsistent units or
/// dates, nonfinite inputs, proposed forecasts after publication and excessive
/// workspace. Unsupported tests preserve descriptive scores and carry reasons.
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
        bootstrap: spec.bootstrap.clone(),
        frequency: spec.frequency,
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
        .saturating_mul(80)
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

pub(super) fn series(row: &ForecastMatch) -> (&str, &str, u32, &str, &str, &str, bool) {
    (
        &row.issuer,
        &row.target,
        row.horizon,
        &row.scenario,
        &row.slot,
        &row.cohort,
        row.post_close,
    )
}

pub(crate) fn validate_point(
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

pub(crate) fn align(spec: &ForecastEvaluationSpec) -> Result<Vec<ForecastMatch>> {
    let mut positions = BTreeMap::new();
    for (i, name) in spec.models.iter().enumerate() {
        if name == "__proto__"
            || name.trim().is_empty()
            || positions.insert(name.as_str(), i).is_some()
        {
            return Err(Error::Validation(
                "Forecast model names must be nonblank, unique and not __proto__".into(),
            ));
        }
    }
    let mut schedule = BTreeMap::new();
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
            || schedule.insert(s.id.as_str(), i).is_some()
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
    let mut previous = None;
    for (&(issuer, _), &end) in &calendar {
        if previous.is_some_and(|(last, day)| last == issuer && end <= day) {
            return Err(Error::Validation(
                "Fiscal period ends must increase within each issuer".into(),
            ));
        }
        previous = Some((issuer, end));
    }
    for s in &spec.schedule {
        let issuer = s.issuer.as_str();
        let previous = calendar
            .range((issuer, i32::MIN)..(issuer, s.origin))
            .next_back()
            .map(|(_, &end)| end);
        if !crate::forecast::validation::eligible_slot(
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
    let mut releases = BTreeMap::new();
    let mut ids = BTreeMap::new();
    for (i, a) in spec.actuals.iter().enumerate() {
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
    let mut attempts = vec![vec![None; spec.models.len()]; spec.schedule.len()];
    for (i, p) in spec.forecasts.iter().enumerate() {
        let &entry = schedule
            .get(p.schedule_id.as_str())
            .ok_or_else(|| Error::Validation(format!("Unknown schedule at forecast row {i}")))?;
        let &model = positions
            .get(p.model.as_str())
            .ok_or_else(|| Error::Validation(format!("Undeclared model at forecast row {i}")))?;
        let s = &spec.schedule[entry];
        validate_point(p, s, |period, id| {
            if let Some(id) = id {
                return ids
                    .get(id)
                    .filter(|a| a.issuer == s.issuer && a.target == s.target && a.period == period)
                    .map(|a| a.available);
            }
            let key = |day| (s.issuer.as_str(), s.target.as_str(), period, day);
            releases
                .range(key(i32::MIN)..=key(i32::MAX))
                .next()
                .map(|(_, &i)| spec.actuals[i].available)
                .or_else(|| calendar.get(&(s.issuer.as_str(), period)).copied())
        })?;
        if attempts[entry][model].replace(i).is_some() {
            return Err(Error::Validation(format!(
                "Duplicate model attempt at forecast row {i}"
            )));
        }
    }
    let mut rows = Vec::with_capacity(spec.schedule.len());
    for (i, (s, forecast_rows)) in spec.schedule.iter().zip(attempts).enumerate() {
        let key = |day| (s.issuer.as_str(), s.target.as_str(), s.period, day);
        let first = releases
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
            ReleasePolicy::Latest => releases
                .range(key(i32::MIN)..=key(spec.as_of))
                .next_back()
                .map(|(_, &j)| j),
        };
        let exclusion = if forecast_rows.contains(&None) {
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
        };
        let mut errors = Vec::with_capacity(forecast_rows.len());
        let mut issued = Vec::with_capacity(forecast_rows.len());
        let mut reasons = Vec::with_capacity(forecast_rows.len());
        for index in &forecast_rows {
            let point = index.map(|j| &spec.forecasts[j]);
            let error = point
                .and_then(|p| p.value)
                .zip(actual)
                .map(|(v, j)| v - spec.actuals[j].value);
            if error.is_some_and(|v| !v.is_finite()) {
                return Err(Error::Internal(format!(
                    "Forecast error overflow for {}",
                    s.id
                )));
            }
            errors.push(error);
            issued.push(point.map(|p| p.issued));
            reasons
                .push(point.map_or_else(|| Some("Missing forecast".into()), |p| p.reason.clone()));
        }
        rows.push(ForecastMatch {
            schedule_row: i,
            schedule_id: s.id.clone(),
            issuer: s.issuer.clone(),
            target: s.target.clone(),
            unit: s.unit.clone(),
            slot: s.slot.clone(),
            scenario: s.scenario.clone(),
            cohort: s.cohort.clone(),
            origin: s.origin,
            origin_end: s.origin_end,
            period: s.period,
            decision: s.decision,
            period_end: s.period_end,
            cutoff: s.cutoff,
            horizon: s.period.abs_diff(s.origin),
            post_close: s.decision > s.period_end,
            forecast_rows,
            issued,
            reasons,
            errors,
            first_actual_row: known_first,
            first_actual_id: known_first.map(|j| spec.actuals[j].id.clone()),
            actual_row: actual,
            actual_id: actual.map(|j| spec.actuals[j].id.clone()),
            actual_available: actual.map(|j| spec.actuals[j].available),
            exclusion,
        });
    }
    rows.sort_unstable_by(|a, b| {
        (series(a), a.period, a.decision, a.cutoff).cmp(&(
            series(b),
            b.period,
            b.decision,
            b.cutoff,
        ))
    });
    // Keep every revision visible but use only the latest complete set per
    // target realization, horizon, scenario and recurring update slot.
    for group in rows.chunk_by_mut(|a, b| series(a) == series(b) && a.period == b.period) {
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
    Ok(rows)
}

pub(crate) fn evaluation_example() -> ForecastEvaluationSpec {
    let schedule = ForecastSchedule {
        id: "review".into(),
        issuer: "issuer".into(),
        target: "revenue".into(),
        unit: "USD".into(),
        slot: "quarter_end".into(),
        scenario: "base".into(),
        cohort: "peers".into(),
        origin: 2,
        origin_end: 20,
        period: 3,
        period_end: 30,
        decision: 20,
        cutoff: 19,
    };
    let point = |model: &str, value| ForecastPoint {
        schedule_id: "review".into(),
        model: model.into(),
        issued: 19,
        value: Some(value),
        ..ForecastPoint::default()
    };
    let release = |id: &str, available, value| ForecastActual {
        id: id.into(),
        issuer: "issuer".into(),
        target: "revenue".into(),
        period: 3,
        available,
        value,
    };
    ForecastEvaluationSpec {
        as_of: 50,
        models: vec!["challenger".into(), "management".into(), "seasonal".into()],
        loss: ForecastLoss::Absolute,
        frequency: ForecastFrequency::Quarterly,
        policy: ReleasePolicy::Latest,
        schedule: vec![schedule],
        bootstrap: None,
        forecasts: vec![
            point("management", 110.),
            point("seasonal", 96.),
            ForecastPoint {
                lower: Some(99.),
                upper: Some(103.),
                p10: Some(99.),
                p50: Some(101.),
                p90: Some(103.),
                ..point("challenger", 101.)
            },
        ],
        actuals: vec![release("first", 40, 100.), release("revision", 60, 999.)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::ErrorKind;

    fn two_models(horizon: u32) -> ForecastEvaluationSpec {
        let mut spec = ForecastEvaluationSpec {
            models: vec!["direct".into(), "benchmark".into()],
            as_of: 200,
            forecasts: Vec::new(),
            actuals: Vec::new(),
            schedule: Vec::new(),
            ..evaluation_example()
        };
        for (origin, x, benchmark) in [
            (1i32, 1., 7.),
            (2, 2., 4.),
            (4, 3., 13.),
            (5, 4., 12.),
            (6, 5., 25.),
        ] {
            let period = origin.checked_add_unsigned(horizon).unwrap();
            let id = origin.to_string();
            spec.schedule.push(ForecastSchedule {
                id: id.clone(),
                origin,
                origin_end: origin * 10,
                period,
                decision: origin * 10,
                cutoff: origin * 10 - 1,
                period_end: period * 10,
                ..evaluation_example().schedule.remove(0)
            });
            spec.actuals.push(ForecastActual {
                id: format!("report-{origin}"),
                issuer: "issuer".into(),
                target: "revenue".into(),
                period,
                available: period * 10,
                value: 2. + 3. * x,
            });
            for (model, value) in spec.models.iter().zip([x, benchmark]) {
                spec.forecasts.push(ForecastPoint {
                    schedule_id: id.clone(),
                    issued: origin * 10 - 1,
                    model: model.clone(),
                    value: Some(value),
                    ..ForecastPoint::default()
                });
            }
        }
        spec
    }

    fn with_bases(horizon: u32) -> ForecastEvaluationSpec {
        let mut spec = two_models(horizon);
        for (s, forecasts) in spec.schedule.iter().zip(spec.forecasts.chunks_exact_mut(2)) {
            let period = s.origin - 1;
            let id = if let Some(release) = spec.actuals.iter().find(|r| r.period == period) {
                release.id.clone()
            } else {
                let id = format!("base-{period}");
                spec.actuals.push(ForecastActual {
                    id: id.clone(),
                    period,
                    available: period * 10,
                    ..spec.actuals[0].clone()
                });
                id
            };
            for point in forecasts {
                point.steps = Some(horizon as usize + 1);
                point.base_period = Some(period);
                point.base_id = Some(id.clone());
            }
        }
        spec
    }

    #[test]
    fn test_direction_reverses_without_changing_support_or_p_value() {
        let mut spec = with_bases(2);
        for loss in [ForecastLoss::Absolute, ForecastLoss::Squared] {
            spec.loss = loss;
            let fit = evaluate_forecasts(&spec).unwrap();
            let group = &fit.summaries[0];
            assert_eq!(group.lag_pairs, [5, 3, 2]);
            assert_eq!(group.tested_depth, Some(3));
            let pair = &group.comparisons[0];
            assert_eq!(pair.first, "direct");
            assert_eq!(pair.second, "benchmark");
            assert_eq!(pair.adjustment, ForecastAdjustment::Asymptotic);
            assert!(pair.statistic.unwrap() > 0.);
            assert!(pair.relative_improvement.unwrap() < 0.);
            let calibration = &group.scores["direct"].calibration;
            assert!((calibration.intercept.unwrap() - 2.).abs() < 1e-12);
            assert!((calibration.slope.unwrap() - 3.).abs() < 1e-12);
            assert!(calibration.statistic.is_none());
            assert!(calibration.unavailable.is_some());
            spec.models.reverse();
            let reverse = evaluate_forecasts(&spec).unwrap();
            let flipped = &reverse.summaries[0].comparisons[0];
            assert_eq!(flipped.mean_difference, -pair.mean_difference);
            assert_eq!(flipped.statistic.unwrap(), -pair.statistic.unwrap());
            assert_eq!(flipped.p_value, pair.p_value);
            assert_eq!(reverse.summaries[0].scores, group.scores);
            assert_eq!(reverse.rows[0].forecast_rows, [Some(1), Some(0)]);
            spec.models.reverse();
        }
    }

    #[test]
    fn calibration_and_paired_losses_preserve_small_inputs_against_large_levels() {
        let mut spec = two_models(1);
        for (i, (row, outcome)) in spec
            .forecasts
            .chunks_exact_mut(2)
            .zip(&mut spec.actuals)
            .enumerate()
        {
            row[0].value = Some((i + 1) as f64 * 1e18);
            row[1].value = row[0].value.map(|x| -x);
            outcome.value = 1.;
        }
        let fit = evaluate_forecasts(&spec).unwrap();
        let group = &fit.summaries[0];
        let calibration = &group.scores["direct"].calibration;
        assert_eq!(calibration.intercept, Some(1.0));
        assert_eq!(calibration.slope, Some(0.0));
        assert_eq!(group.comparisons[0].mean_difference, -2.);
        for (row, outcome) in spec.forecasts.chunks_exact_mut(2).zip(&mut spec.actuals) {
            row[0].value = Some(1.);
            row[1].value = Some(2.);
            outcome.value = 1e18;
        }
        for (loss, expected) in [(ForecastLoss::Absolute, 1.), (ForecastLoss::Squared, 2e18)] {
            spec.loss = loss;
            let fit = evaluate_forecasts(&spec).unwrap();
            assert_eq!(fit.summaries[0].comparisons[0].mean_difference, expected);
        }
    }

    #[test]
    fn unavailable_tests_leave_descriptive_results_intact() {
        let mut spec = two_models(1);
        for (row, y) in spec.forecasts.chunks_exact_mut(2).zip(&spec.actuals) {
            row[0].value = Some(y.value);
            row[1].value = Some(y.value);
        }
        let fit = evaluate_forecasts(&spec).unwrap();
        let group = &fit.summaries[0];
        assert_eq!(group.scores["direct"].mae, 0.);
        assert!((group.scores["direct"].calibration.slope.unwrap() - 1.0).abs() < 1e-12);
        let pair = &group.comparisons[0];
        assert_eq!(pair.mean_difference, 0.);
        assert_eq!(pair.relative_improvement, None);
        assert!(pair.unavailable.is_some());
        assert!(pair.statistic.is_none() && pair.p_value.is_none());
        for row in &mut spec.forecasts {
            row.value = Some(2.);
        }
        let fit = evaluate_forecasts(&spec).unwrap();
        let model = &fit.summaries[0].scores["benchmark"];
        assert_eq!(model.mae, 9.);
        assert!(model.calibration.intercept.is_none());
        assert!(model.calibration.unavailable.is_some());
        let short = evaluate_forecasts(&with_bases(4)).unwrap();
        let group = &short.summaries[0];
        assert_eq!(group.matched, 5);
        assert!(group.lag_pairs.is_empty());
        assert!(group.comparisons[0].unavailable.is_some());
        assert!(group.scores["benchmark"].calibration.unavailable.is_some());
    }

    #[test]
    fn a_third_model_restricts_every_comparison_to_its_shared_sample() {
        let mut spec = two_models(1);
        spec.models.push("third".into());
        for i in [0, 4, 8] {
            let mut point = spec.forecasts[i].clone();
            point.model = "third".into();
            spec.forecasts.push(point);
        }
        let fit = evaluate_forecasts(&spec).unwrap();
        let group = &fit.summaries[0];
        assert_eq!((group.matched, group.excluded), (3, 2));
        assert_eq!(group.comparisons.len(), 3);
        assert_eq!(group.comparisons[0].mean_difference, 4.);
        assert_eq!(group.comparisons[1].mean_difference, 0.);
        assert_eq!(group.comparisons[2].mean_difference, -4.);
        assert_eq!(fit.rows[1].forecast_rows[2], None);
        assert_eq!(fit.rows[1].exclusion, Some(ForecastExclusion::Incomplete));
        assert_eq!(
            fit.counts,
            ForecastCounts {
                planned: 15,
                attempted: 13,
                missing: 2,
                failed: 0,
                matched: 9,
                pending: 0,
                excluded: 4
            }
        );
    }

    #[test]
    fn delayed_publication_and_revisions_preserve_issued_inputs() {
        let mut spec = evaluation_example();
        spec.forecasts[0].issued = 1;
        let report = evaluate_forecasts(&spec).unwrap();
        let row = &report.rows[0];
        assert_eq!((row.horizon, row.cutoff, row.decision), (1, 19, 20));
        assert_eq!(row.issued, [Some(19), Some(1), Some(19)]);
        assert_eq!(row.forecast_rows, [Some(2), Some(0), Some(1)]);
        assert_eq!(row.errors, [Some(1.), Some(10.), Some(-4.)]);
        assert_eq!(row.actual_row, Some(0));
        assert_eq!(row.actual_available, Some(40));
        let summary = &report.summaries[0];
        assert_eq!(summary.comparisons[0].mean_difference, -9.);
        assert_eq!(summary.comparisons[1].mean_difference, -3.);
        assert_eq!(summary.scores["challenger"].coverage, Some(1.));
        spec.actuals[1].value = 101.;
        assert_eq!(evaluate_forecasts(&spec).unwrap(), report);
        for (as_of, expected) in [
            (20, ForecastExclusion::Unmatured),
            (30, ForecastExclusion::ActualUnavailable),
        ] {
            spec.as_of = as_of;
            let waiting = evaluate_forecasts(&spec).unwrap();
            assert_eq!(waiting.counts.pending, 3);
            assert_eq!(waiting.rows[0].exclusion, Some(expected));
            assert!(waiting.rows[0].first_actual_id.is_none());
            assert!(waiting.summaries[0].scores.is_empty());
        }
        spec.as_of = 60;
        let latest = evaluate_forecasts(&spec).unwrap();
        assert_eq!(latest.rows[0].first_actual_id.as_deref(), Some("first"));
        assert_eq!(latest.rows[0].actual_id.as_deref(), Some("revision"));
        assert_eq!(latest.summaries[0].scores["challenger"].rmse, 0.);
        spec.policy = ReleasePolicy::First;
        spec.forecasts.reverse();
        spec.actuals.reverse();
        let first = evaluate_forecasts(&spec).unwrap();
        assert_eq!(first.rows[0].actual_id, row.actual_id);
        assert_eq!(first.rows[0].errors, row.errors);
        assert_eq!(first.rows[0].actual_row, Some(1));
        assert_eq!(first.rows[0].forecast_rows, [Some(0), Some(2), Some(1)]);
        assert_eq!(first.summaries[0].scores, summary.scores);
    }

    #[test]
    fn all_missing_and_failed_models_remain_in_the_schedule() {
        let mut spec = evaluation_example();
        let mut attempted = std::mem::take(&mut spec.forecasts);
        let missing = evaluate_forecasts(&spec).unwrap();
        assert_eq!(missing.counts.planned, 3);
        assert_eq!(missing.counts.missing, 3);
        assert_eq!(missing.rows[0].forecast_rows, [None, None, None]);
        assert_eq!(
            missing.rows[0].exclusion,
            Some(ForecastExclusion::Incomplete)
        );
        for p in &mut attempted {
            p.value = None;
            p.lower = None;
            p.upper = None;
            p.p10 = None;
            p.p50 = None;
            p.p90 = None;
            p.reason = Some("Insufficient history".into());
        }
        spec.forecasts = attempted;
        let failed = evaluate_forecasts(&spec).unwrap();
        assert_eq!(failed.counts.attempted, 3);
        assert_eq!(failed.counts.failed, 3);
        assert_eq!(
            failed.rows[0].reasons[1].as_deref(),
            Some("Insufficient history")
        );
        assert_eq!(failed.rows[0].exclusion, Some(ForecastExclusion::Failed));
    }

    #[test]
    fn compare_latest_complete_set_only_within_its_update_slot() {
        let mut spec = evaluation_example();
        for (id, cutoff, slot, n) in [
            ("earlier", 17, "quarter_end", 3),
            ("other", 17, "early", 3),
            ("incomplete", 18, "quarter_end", 1),
        ] {
            let mut schedule = spec.schedule[0].clone();
            schedule.id = id.into();
            schedule.slot = slot.into();
            schedule.cutoff = cutoff;
            spec.schedule.push(schedule);
            for i in 0..n {
                let mut point = spec.forecasts[i].clone();
                point.schedule_id = id.into();
                point.issued = cutoff;
                spec.forecasts.push(point);
            }
        }
        let fit = evaluate_forecasts(&spec).unwrap();
        assert_eq!((fit.matched, fit.excluded), (2, 2));
        assert_eq!(fit.rows[1].schedule_id, "earlier");
        assert_eq!(fit.rows[1].exclusion, Some(ForecastExclusion::Superseded));
        assert_eq!(fit.rows[2].exclusion, Some(ForecastExclusion::Incomplete));
        assert_eq!(fit.rows[3].schedule_id, "review");
        assert_eq!(fit.rows[3].exclusion, None);
        spec.schedule.reverse();
        let reordered = evaluate_forecasts(&spec).unwrap();
        assert_eq!(reordered.summaries, fit.summaries);
        assert_eq!(reordered.rows[3].schedule_row, 3);
    }

    #[test]
    fn post_close_nowcasts_and_delayed_labels_have_no_nominal_grid_tests() {
        let mut spec = two_models(0);
        for s in &mut spec.schedule {
            s.decision -= 1;
            s.cutoff -= 1;
        }
        for p in &mut spec.forecasts {
            p.issued -= 1;
        }
        let current = evaluate_forecasts(&spec).unwrap();
        assert!(current.summaries[0].lag_pairs.is_empty());
        assert!(current.summaries[0].comparisons[0].p_value.is_none());
        assert!(
            current.summaries[0].scores["direct"]
                .calibration
                .unavailable
                .is_some()
        );
        for s in &mut spec.schedule {
            s.decision += 2;
        }
        for a in &mut spec.actuals {
            a.available += 2;
        }
        let closed = evaluate_forecasts(&spec).unwrap();
        assert!(closed.summaries[0].post_close);
        assert!(
            closed.summaries[0].comparisons[0]
                .unavailable
                .as_ref()
                .unwrap()
                .contains("Post-close")
        );
        let mut spec = two_models(1);
        spec.forecasts[0].steps = Some(2);
        let delayed = evaluate_forecasts(&spec).unwrap();
        assert!(delayed.summaries[0].comparisons[0].statistic.is_none());
        spec.forecasts[0].steps = None;
        spec.actuals[0].available += 1;
        let delayed = evaluate_forecasts(&spec).unwrap();
        assert!(delayed.summaries[0].inference_unavailable.is_some());
    }

    #[test]
    fn quantile_loss_and_interval_width_use_only_available_distributions() {
        let mut spec = evaluation_example();
        let p = &mut spec.forecasts[2];
        p.p10 = Some(6.);
        p.p50 = Some(7.);
        p.p90 = Some(8.);
        spec.actuals[0].value = 4.;
        let fit = evaluate_forecasts(&spec).unwrap();
        let score = &fit.summaries[0].scores["challenger"];
        assert_eq!(score.quantiles[0].pinball, 1.8);
        assert_eq!(score.quantiles[0].below, 1);
        let interval = score.interval.as_ref().unwrap();
        assert_eq!(
            (interval.width, interval.score, interval.coverage),
            (2., 22., 0.)
        );
        assert!(fit.summaries[0].scores["management"].quantiles.is_empty());
        spec.forecasts[2].p50 = Some(4.);
        let crossed = evaluate_forecasts(&spec).unwrap();
        let score = &crossed.summaries[0].scores["challenger"];
        assert_eq!(score.crossings, 1);
        assert!(score.interval.is_none());
        assert_eq!(
            (
                score.quantiles[1].below,
                score.quantiles[1].ties,
                score.quantiles[1].coverage
            ),
            (0, 1, 1.)
        );
    }

    #[test]
    fn contradictory_evidence_is_rejected_and_unknown_or_mixed_depth_is_descriptive() {
        let valid = with_bases(1);
        for invalid in [0, 1, 3, usize::MAX] {
            let mut s = valid.clone();
            s.forecasts[0].steps = Some(invalid);
            assert!(evaluate_forecasts(&s).is_err());
        }
        let mut s = valid.clone();
        s.forecasts[0].base_id = Some("report-1".into());
        assert!(evaluate_forecasts(&s).is_err());
        let mut s = valid.clone();
        // The previous close is day 0. Even an on-time release is future
        // information for an issue one day before that close.
        s.forecasts[0].issued = -1;
        assert!(evaluate_forecasts(&s).is_err());
        s.forecasts[0].issued = 0;
        assert_eq!(
            evaluate_forecasts(&s).unwrap().summaries[0].tested_depth,
            Some(2)
        );
        let mut s = valid.clone();
        s.forecasts[0].base_id = None;
        s.forecasts[0].base_period = None;
        let unverified = evaluate_forecasts(&s).unwrap();
        assert_eq!(unverified.summaries[0].tested_depth, None);
        assert!(unverified.summaries[0].comparisons[0].p_value.is_none());
        let mut s = valid;
        let mut older = s.forecasts[0].clone();
        older.schedule_id.clone_from(&s.forecasts[2].schedule_id);
        older.steps = Some(3);
        s.forecasts[2] = older;
        let mixed = evaluate_forecasts(&s).unwrap();
        let summary = &mixed.summaries[0];
        assert_eq!(summary.tested_depth, None);
        assert!(
            summary
                .inference_unavailable
                .as_ref()
                .unwrap()
                .contains("differ")
        );
        assert!(summary.scores["benchmark"].calibration.p_value.is_none());
        assert_eq!(summary.matched, 5);
    }

    #[test]
    fn decisions_must_match_origin_and_target_fiscal_ends() {
        for frequency in [ForecastFrequency::Quarterly, ForecastFrequency::Monthly] {
            let mut spec = two_models(1);
            spec.frequency = frequency;
            // Two days before target close but 88 days after the origin closed.
            spec.schedule.truncate(1);
            spec.schedule[0].period_end = 100;
            spec.schedule[0].decision = 98;
            spec.forecasts.truncate(2);
            spec.actuals[0].available = 101;
            assert!(evaluate_forecasts(&spec).is_err());
            let mut spec = two_models(1);
            spec.frequency = frequency;
            spec.schedule[1].origin_end += 1;
            assert!(evaluate_forecasts(&spec).is_err());
            let mut spec = two_models(1);
            spec.frequency = frequency;
            spec.schedule[1].decision = spec.schedule[0].origin_end;
            spec.schedule[1].cutoff = spec.schedule[1].decision - 1;
            for p in &mut spec.forecasts[2..4] {
                p.issued = spec.schedule[1].cutoff;
            }
            assert!(evaluate_forecasts(&spec).is_err());
        }
    }

    #[test]
    fn malformed_forecasts_releases_and_duplicate_keys_fail_validation() {
        fn invalid(change: impl FnOnce(&mut ForecastEvaluationSpec)) {
            let mut spec = evaluation_example();
            change(&mut spec);
            assert_eq!(
                evaluate_forecasts(&spec).unwrap_err().kind(),
                ErrorKind::Validation
            );
        }
        invalid(|s| s.schedule.clear());
        invalid(|s| s.models.truncate(1));
        invalid(|s| s.models[0] = s.models[1].clone());
        invalid(|s| s.models[0] = "__proto__".into());
        invalid(|s| s.models[0] = " ".into());
        invalid(|s| s.forecasts[0].model = "undeclared".into());
        invalid(|s| s.schedule.push(s.schedule[0].clone()));
        invalid(|s| {
            let mut duplicate = s.schedule[0].clone();
            duplicate.id = "duplicate".into();
            s.schedule.push(duplicate);
        });
        invalid(|s| s.forecasts.push(s.forecasts[0].clone()));
        invalid(|s| s.actuals.push(s.actuals[0].clone()));
        invalid(|s| s.actuals[1].available = s.actuals[0].available);
        invalid(|s| {
            s.bootstrap = Some(ForecastBootstrap {
                seed: 1,
                block_length: 0,
                replications: 100,
            });
        });
        invalid(|s| {
            s.bootstrap = Some(ForecastBootstrap {
                seed: 1,
                block_length: 1,
                replications: usize::MAX,
            });
        });
        invalid(|s| s.actuals[0].available = 29);
        invalid(|s| s.actuals[0].value = f64::NAN);
        invalid(|s| s.forecasts[0].issued = 20);
        invalid(|s| s.schedule[0].cutoff = 20);
        invalid(|s| s.schedule[0].origin = 4);
        invalid(|s| {
            s.schedule[0].origin = 3;
            s.schedule[0].decision = 40;
        });
        invalid(|s| s.forecasts[0].value = None);
        invalid(|s| s.forecasts[0].value = Some(f64::INFINITY));
        invalid(|s| s.forecasts[2].upper = None);
        invalid(|s| s.forecasts[2].upper = Some(98.));
        invalid(|s| s.forecasts[2].p10 = Some(f64::NEG_INFINITY));
    }

    #[test]
    fn rmse_scales_before_squaring_and_rejects_unrepresentable_errors() {
        let mut spec = evaluation_example();
        spec.actuals[0].value = 0.;
        for size in [1e-240, 1e240] {
            spec.forecasts[0].value = Some(size);
            let fit = evaluate_forecasts(&spec).unwrap();
            assert_eq!(fit.summaries[0].scores["management"].rmse, size);
        }
        spec.forecasts[0].value = Some(f64::MAX);
        spec.actuals[0].value = -f64::MAX;
        assert_eq!(
            evaluate_forecasts(&spec).unwrap_err().kind(),
            ErrorKind::Computation
        );
    }
}

#[cfg(test)]
mod crossing_tests {
    use super::*;

    #[test]
    fn crossed_evidence_and_explicit_intervals_are_distinct() {
        let mut spec = evaluation_example();
        let p = &mut spec.forecasts[2];
        p.p10 = Some(7.);
        p.p50 = Some(6.);
        p.p90 = Some(5.);
        p.lower = Some(1.);
        p.upper = Some(11.);
        p.crossed = true;
        let check = |spec: &ForecastEvaluationSpec| {
            let fit = evaluate_forecasts(spec).unwrap();
            let score = &fit.summaries[0].scores["challenger"];
            assert_eq!(score.intervals, 1);
            assert_eq!(score.crossings, 1);
            assert!(score.interval.is_none());
            assert_eq!(fit.cohorts[0].crossings["challenger"], 1);
        };
        check(&spec);
        spec.forecasts[2].crossed = false;
        check(&spec);
        let p = &mut spec.forecasts[2];
        p.crossed = true;
        p.p10 = None;
        p.p90 = None;
        check(&spec);
        spec.forecasts[2].p50 = None;
        assert!(evaluate_forecasts(&spec).is_err());
        let p = &mut spec.forecasts[2];
        p.lower = None;
        p.upper = None;
        p.value = None;
        p.reason = Some("missing".into());
        assert!(evaluate_forecasts(&spec).is_err());
    }
}
