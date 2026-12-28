//! Wire types and row-level helpers shared by forecast alignment, scoring and cohorts.

use super::cohorts::ForecastCohort;
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
    /// Target fiscal ordinal on the issuer's consecutive integer calendar.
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
    pub(super) fn inverted(&self) -> bool {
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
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

impl ForecastExclusion {
    /// Wire tag for this exclusion reason.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Incomplete => "incomplete",
            Self::Failed => "failed",
            Self::Superseded => "superseded",
            Self::Unmatured => "unmatured",
            Self::ActualUnavailable => "actual_unavailable",
        }
    }
}

/// Source rows for one scheduled comparison. All indices are zero-based.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastMatch {
    /// Input schedule row before sorting.
    pub schedule_row: usize,
    /// Original scheduled comparison item.
    pub schedule: ForecastSchedule,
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

impl ForecastMatch {
    pub(super) fn actual_index(&self) -> Result<usize> {
        self.actual_row
            .ok_or_else(|| Error::Internal("Missing matched actual".into()))
    }

    pub(super) fn matched_forecasts<'a>(
        &self,
        forecasts: &'a [ForecastPoint],
        missing_msg: &'static str,
    ) -> Result<Vec<&'a ForecastPoint>> {
        self.forecast_rows
            .iter()
            .map(|i| {
                i.and_then(|j| forecasts.get(j))
                    .ok_or_else(|| Error::Internal(missing_msg.into()))
            })
            .collect()
    }
}

/// Scheduled model counts. Planned equals missing plus attempted. Attempted equals
/// failed plus pending plus matched plus excluded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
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
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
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
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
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

pub(super) fn series(row: &ForecastMatch) -> (&str, &str, u32, &str, &str, &str, bool) {
    (
        &row.schedule.issuer,
        &row.schedule.target,
        row.horizon,
        &row.schedule.scenario,
        &row.schedule.slot,
        &row.schedule.cohort,
        row.post_close,
    )
}
