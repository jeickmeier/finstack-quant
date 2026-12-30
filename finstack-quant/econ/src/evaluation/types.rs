//! Wire types and row-level helpers shared by forecast alignment, scoring and cohorts.
//!
//! The fiscal grid uses integer ordinals. Publication, issue and decision
//! days instead count calendar days since 1970-01-01. Every row index
//! refers to the corresponding input vector before sorting.

use super::cohorts::ForecastCohort;
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Loss used to compare point predictions on the all-model matched sample.
///
/// The choice changes paired contrasts. Descriptive MAE and RMSE are
/// always reported and quantile comparisons always use pinball loss.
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
///
/// The spacing of matched fiscal origins selects the law. A recorded
/// adjustment does not imply that the statistic was estimable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ForecastAdjustment {
    /// Harvey–Leybourne–Newbold correction and Student t with matched count minus one degrees of freedom.
    Hln,
    /// Unadjusted statistic with a standard normal reference for nonconsecutive origins.
    Asymptotic,
}

/// Version of each outcome to use for scoring.
///
/// Selection is restricted to publications through the inclusive cutoff.
/// Under either policy a successful forecast must precede first publication.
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
///
/// Use a common information cutoff for every model. The target period must
/// be at least the origin period. A forward decision must occur no later
/// than the origin close. Decisions for a closed target keep its ordinal
/// as the origin and are grouped separately from pre-close decisions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastSchedule {
    /// Stable, unique identifier shared by the forecasts at this information cutoff.
    pub id: String,
    /// Entity identifier used to match forecasts with released actuals.
    pub issuer: String,
    /// Nonblank series key including reporting basis.
    pub target: String,
    /// Common unit of forecasts, actuals and errors for this issuer and
    /// target. Keep it fixed across schedules, scenarios and cohorts.
    pub unit: String,
    /// Recurring update label distinguishing successive estimates of a realization.
    pub slot: String,
    /// Scenario name. Conditional paths are scored separately from baseline forecasts.
    pub scenario: String,
    /// Nonblank label for comparable issuers in the equal-weight cohort.
    pub cohort: String,
    /// Fiscal decision ordinal. Use the original target ordinal for a post-close decision.
    pub origin: i32,
    /// Last day of the origin period, in whole days since 1970-01-01.
    pub origin_end: i32,
    /// Target fiscal ordinal on the issuer's consecutive integer calendar.
    pub period: i32,
    /// Last day of the target fiscal period, in whole days since 1970-01-01.
    pub period_end: i32,
    /// Day since 1970-01-01, after any earlier scheduled fiscal close
    /// preceding the origin. A successful forecast requires a decision
    /// strictly before first publication of the target.
    pub decision: i32,
    /// Inclusive information cutoff in days since 1970-01-01, strictly before the decision.
    pub cutoff: i32,
}

/// One frozen point prediction or an explicit failed attempt.
///
/// Supply exactly one of a finite value and a nonblank failure reason.
/// Failed attempts cannot carry intervals or predictive quantiles. A
/// verified depth requires a named base and matching period and steps.
/// Explicit bounds drive coverage in preference to P10/P90. Marginal
/// quantile scores still count submitted levels when the quantiles cross.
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
    /// Optional reporting depth in fiscal periods from the base actual
    /// to the target. The positive count must fit `u32` and subtract from
    /// the target ordinal to give a valid period strictly before `origin`.
    /// Without a named base, the implied period's first known release
    /// (or its scheduled close if no release exists) must be no later
    /// than issue when known. A count alone leaves depth unverified.
    /// Omit all three base fields when the reporting depth is unknown.
    pub steps: Option<usize>,
    /// Optional fiscal ordinal of the base actual, equal to the scheduled
    /// target period minus `steps`. Supply exactly when `base_id` is present.
    /// Both fields require `steps`, even for a current-period prediction.
    pub base_period: Option<i32>,
    /// Exact [`crate::ForecastActual`] ID for the same issuer, target and
    /// base period, released by `issued` inclusive. This identifies the
    /// vintage actually used, independent of the scoring release policy.
    /// Omit with `base_period` to forgo verified depth and the U2 benchmark.
    pub base_id: Option<String>,
    /// Inclusive finite lower endpoint in target units. Supply with `upper`
    /// for a successful point forecast only. Omit both for no explicit interval.
    pub lower: Option<f64>,
    /// Inclusive finite upper endpoint in target units, required exactly
    /// when `lower` is present and no smaller than it. If absent, coverage
    /// uses uncrossed P10 and P90 when both are available. Explicit bounds
    /// do not substitute for quantiles in central interval scoring.
    pub upper: Option<f64>,
    /// Set when quantiles crossed and either the submitted levels show
    /// an inversion or only the median survives suppression. Defaults to
    /// false. Inverted levels count as crossed regardless of this flag.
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
///
/// Identify each publication separately. An issuer and target may have
/// multiple releases for one period only on distinct publication days.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastActual {
    /// Stable identifier unique to this actual release.
    pub id: String,
    /// Entity whose fiscal calendar and reporting basis apply to this release.
    pub issuer: String,
    /// Series label matching the scheduled target, including reporting basis.
    pub target: String,
    /// Fiscal period measured by this release.
    pub period: i32,
    /// Publication day since 1970-01-01, at or after the target period end.
    pub available: i32,
    /// Finite observed outcome in target units, including legitimate zeros.
    pub value: f64,
}

/// Block resampling settings shared by forecast and projection studies.
///
/// Cohort inference samples whole issuer panels by date. Projection bands
/// use circular date blocks. Each caller imposes additional support rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastBootstrap {
    /// Seed for drawing the same block sequence across the columns of
    /// a joint sample. Fix this and the data order for reproducible draws.
    pub seed: u32,
    /// Number of replication draws, at least two.
    pub replications: usize,
    /// Positive number of consecutive dates per draw, measured in fiscal
    /// periods for forecasts or on the observation grid for projections.
    /// Forecast contrasts need blocks at least as long as verified depth.
    /// Projection bands need blocks longer than every requested horizon.
    pub block_length: usize,
}

/// Inputs for one reproducible as-of comparison over rolling origins.
///
/// [`crate::evaluate_forecasts()`] expects at least two models and one
/// schedule. [`crate::recalibrate()`] uses the same archive with exactly
/// one model and no bootstrap. Include dated base releases for tests
/// requiring verified reporting depth.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastEvaluationSpec {
    /// Inclusive scoring day in whole days since 1970-01-01.
    pub as_of: i32,
    /// Ordered unique nonblank names. Each scored comparison requires all named models.
    /// The key `__proto__` is reserved for JavaScript object transport.
    pub models: Vec<String>,
    /// Loss function for paired comparisons. Defaults to absolute error.
    #[serde(default)]
    pub loss: ForecastLoss,
    /// Actual revision rule, latest available by default.
    #[serde(default)]
    pub policy: ReleasePolicy,
    /// Supply [`crate::ForecastBootstrap`] for paired 95% cohort intervals
    /// on balanced dates with adequate block support. Omit for descriptive
    /// cohort results. This does not control the issuer-level Bartlett tests.
    pub bootstrap: Option<ForecastBootstrap>,
    /// One [`crate::ForecastSchedule`] per expected comparison. Use unique
    /// IDs and distinct combinations of issuer, target, scenario, slot,
    /// target period, decision and cutoff. Origin and target period ends
    /// must agree across all rows on the same issuer's calendar.
    pub schedule: Vec<ForecastSchedule>,
    /// At most one [`crate::ForecastPoint`] per model and schedule ID,
    /// in any order. An explicit failure is distinguished from an omitted
    /// attempt. Both prevent a complete match for that comparison.
    pub forecasts: Vec<ForecastPoint>,
    /// Dated outcomes and revisions, including any named base releases.
    /// Use unique release IDs and distinct publication days per issuer,
    /// target and fiscal period. May be empty without published actuals.
    pub actuals: Vec<ForecastActual>,
}

/// Diagnostic for a prediction set outside the common evaluation sample.
///
/// Missing submissions take priority over explicit failures. Among
/// complete successful sets only the latest decision and cutoff can
/// proceed to the target maturity and release checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ForecastExclusion {
    /// At least one model has no prediction at this exact information cutoff.
    Incomplete,
    /// All models attempted but one or more failed.
    Failed,
    /// A later complete decision or cutoff covers the same target period and comparison group.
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
///
/// Per-model vectors follow the input model order. Errors can be present
/// for successful attempts on an excluded row. Use `exclusion` to select
/// common support before aggregating errors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastMatch {
    /// Original zero-based schedule index, independent of result ordering.
    pub schedule_row: usize,
    /// Copy of the decision and target metadata at this input index.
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
    /// Submitted point values in model order and target units. Missing or
    /// failed attempts are null. Successful submissions remain visible
    /// before publication and on comparisons excluded from scoring.
    pub predictions: Vec<Option<f64>>,
    /// Prediction minus selected actual in target units when both exist.
    /// Check `exclusion` to distinguish scored errors from other attempts.
    pub errors: Vec<Option<f64>>,
    /// First publication's input index, absent until a release is visible.
    pub first_actual_row: Option<usize>,
    /// ID of the first visible publication, absent before any release.
    pub first_actual_id: Option<String>,
    /// Selected release's input index, absent without a visible outcome.
    pub actual_row: Option<usize>,
    /// Selected release ID, absent without a visible outcome.
    pub actual_id: Option<String>,
    /// Target value from `actual_id` in the scheduled units, absent before
    /// publication. The release policy applies even on incomplete comparisons.
    pub actual_value: Option<f64>,
    /// Publication day since 1970-01-01, absent without a visible outcome.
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
    /// Submitted model rows, including failed fits with a recorded reason.
    pub attempted: usize,
    /// Expected attempts with no corresponding row.
    pub missing: usize,
    /// Submitted failures, including those in otherwise incomplete comparison sets.
    pub failed: usize,
    /// Complete predictions awaiting maturity or first publication.
    pub pending: usize,
    /// Individual predictions used in comparisons, counting each model separately.
    pub matched: usize,
    /// Usable predictions excluded for incomplete, failed or superseded comparison sets.
    pub excluded: usize,
}

/// Marginal quantile accuracy among forecasts carrying this level.
///
/// Counts can differ across levels. A crossing excludes the central
/// interval but retains each submitted quantile in its marginal score.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastQuantileScore {
    /// Submitted probability level, one of 0.1, 0.5 and 0.9.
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
///
/// Only matched forecasts carrying both P10 and P90 contribute. Explicit
/// bounds alone count toward general coverage but cannot supply this score.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastIntervalScore {
    /// Number of noncrossing intervals from P10 to P90.
    pub count: usize,
    /// Fraction of outcomes between the inclusive bounds.
    pub coverage: f64,
    /// Average P90 minus P10 over eligible pairs, in target units.
    pub width: f64,
    /// Mean width plus ten times each distance outside the interval.
    pub score: f64,
}

/// Point and interval accuracy on a model's matched sample.
///
/// `coverage` uses explicit bounds first. The separate `interval` score
/// always requires a valid central decile pair. Either may be absent.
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
    /// Marginal P10, P50 and P90 scores in that order, skipping levels never supplied.
    pub quantiles: Vec<ForecastQuantileScore>,
    /// Predictive 80% interval accuracy, absent without valid quantile pairs.
    pub interval: Option<ForecastIntervalScore>,
    /// Number of observations with any quantile inversion.
    pub crossings: usize,
    /// Regression of realized outcomes on this model's point forecasts.
    pub calibration: ForecastCalibration,
}

/// Mincer–Zarnowitz calibration on the common sample with Bartlett HAC inference.
///
/// The regression needs at least three matched points and varying forecasts.
/// Coefficients can remain available when inference lacks verified depth,
/// residual variation or nonsingular covariance.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastCalibration {
    /// Estimated constant in target units, absent if the regression cannot be fit.
    pub intercept: Option<f64>,
    /// Estimated forecast coefficient, absent if the regression cannot be fit.
    pub slope: Option<f64>,
    /// Joint Wald statistic for zero intercept and unit slope, when estimable.
    pub statistic: Option<f64>,
    /// Upper-tail chi-square probability with two degrees of freedom, absent without the Wald test.
    pub p_value: Option<f64>,
    /// Reason the joint test is undefined, absent on success.
    pub unavailable: Option<String>,
}

/// Paired accuracy and two-sided Diebold–Mariano test of equal expected losses.
///
/// The loss difference and relative improvement use opposite favorable
/// signs. A negative difference favors the first model, as does a positive
/// relative improvement. Missing inference leaves the descriptive contrast.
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
///
/// Fiscal inference needs a positive horizon, pre-close decisions, a
/// common verified depth across every matched attempt, and more matched
/// observations than that depth. Individual tests can need further support.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastSummary {
    /// Series identifier. Scores never pool dissimilar targets or units.
    pub target: String,
    /// Entity for this group of forecast errors.
    pub issuer: String,
    /// Unit of forecast and actual on this reporting basis.
    pub unit: String,
    /// Recurring decision slot, kept separate even for the same realization.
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
    /// Fiscal target ordinal minus origin ordinal, distinct from reporting depth.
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
///
/// `matched` and `excluded` count scheduled comparisons. The fields of
/// `counts` instead count model attempts. A matched comparison contributes
/// one prediction for every requested model.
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
    /// Requested cohort resampling settings, absent when no cohort intervals were requested.
    pub bootstrap: Option<ForecastBootstrap>,
    /// Accounting of all expected individual model attempts.
    pub counts: ForecastCounts,
    /// Comparable issuer groups with paired distribution and point comparisons.
    pub cohorts: Vec<ForecastCohort>,
    /// Total scored comparisons across targets and horizons.
    pub matched: usize,
    /// Total omitted candidate sets among origins known by the cutoff.
    pub excluded: usize,
    /// Series ordered by issuer, target, horizon, scenario, slot, cohort and post-close flag.
    pub summaries: Vec<ForecastSummary>,
    /// All visible schedules in summary order, then by target period,
    /// decision day and cutoff, including superseded and failed comparisons.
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
