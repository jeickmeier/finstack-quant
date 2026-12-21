//! Vintage-matched quarterly bridge regressions. A partial monthly subtotal
//! is a separate predictor fitted on the same subset of historical months.
//! Replay errors reuse the current eligible equations, target lags and month positions.

use super::factor::{self, NowcastFactors};
use crate::{check_names, check_workspace};
use finstack_quant_core::{
    Error, Result,
    math::{
        stats::{LeastSquares, covariance, median},
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Fiscal period with an explicit closing day. Consecutive quarters differ by one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FiscalPeriod {
    /// Fiscal quarter ordinal, with Q1 divisible by four.
    pub period: i32,
    /// Final day of this quarter in days since 1970-01-01.
    pub period_end: i32,
}

/// One observed scalar, possibly revising an earlier release of the same series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Release {
    /// Unique source ID, stable under input reordering.
    pub id: String,
    /// Issuer key, or `macro` for a common economic series.
    pub entity: String,
    /// Series name. Keep one unit and accounting basis per name.
    pub name: String,
    /// Fiscal quarter being measured.
    pub period: i32,
    /// Final day covered, in days since 1970-01-01.
    pub period_end: i32,
    /// First publication day of this version, in days since 1970-01-01.
    pub available: i32,
    /// Observation in the declared series units, with genuine zeros retained.
    pub value: f64,
}

/// One vintage of an indicator already mapped to a fiscal quarter by date.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MonthlyRelease {
    /// Unique release ID, including the revision identity.
    pub id: String,
    /// Indicator name, with one consistent level unit across all vintages.
    pub name: String,
    /// Fiscal quarter ordinal, increasing by one between adjacent quarters.
    pub period: i32,
    /// One-based month within the mapped fiscal quarter, from 1 to 3.
    pub month: u8,
    /// First observable day in whole days since 1970-01-01.
    pub available: i32,
    /// Finite level in indicator units, or a decimal rate for a rate series.
    pub value: f64,
}

/// Conversion of monthly levels into the bridge predictor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Aggregation {
    /// Sum the visible flow months. A partial subtotal predicts the full quarter.
    Sum,
    /// Use the last visible month for a stock or end-of-period rate.
    Last,
    /// Normalize positive weights over the months in the slot.
    Average,
}

/// A quarterly equation using one indicator and a released lag of its target.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BridgeRule {
    /// Quarterly macro series in the release archive, in its original units.
    pub target: String,
    /// Monthly level series supplying the additional predictor.
    pub indicator: String,
    /// Level aggregation over the visible months in each vintage.
    pub aggregation: Aggregation,
    /// Three positive relative monthly weights for an average, equal when absent.
    pub weights: Option<Vec<f64>>,
    /// Compute decimal growth after aggregating the same months of both quarters.
    /// Requires a positive prior aggregate. Leave false for an indicator in rates.
    pub growth: bool,
}

/// Point-in-time bridge inputs for nowcasting one entity across one or two quarters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NowcastSpec {
    /// Entity key matching the target quarterly `releases` (for example `"macro"`).
    pub entity: String,
    /// Distinct nonblank target series names in output row order.
    pub targets: Vec<String>,
    /// Quarterly outcome releases including historical vintages and revisions.
    pub releases: Vec<Release>,
    /// Use jointly estimated monthly factors with an empty rules list. Omit for bridges.
    #[serde(default)]
    pub factor: Option<NowcastFactors>,
    /// Unsorted monthly releases. A later availability day denotes a revision.
    pub monthly: Vec<MonthlyRelease>,
    /// Distinct target and indicator pairs. Each eligible equation gets one vote.
    pub rules: Vec<BridgeRule>,
    /// Optional fiscal calendar mapping quarter ordinals to closing days.
    #[serde(default)]
    pub calendar: Vec<FiscalPeriod>,
    /// First requested fiscal quarter ordinal (`last` or `last - 1`).
    pub first: i32,
    /// Last requested fiscal quarter ordinal.
    pub last: i32,
    /// Closing day of `last` in whole days since 1970-01-01.
    pub period_end: i32,
    /// Inclusive information cutoff in whole days since 1970-01-01.
    pub cutoff: i32,
    /// Optional earlier cutoff strictly before `cutoff` for revision attribution.
    #[serde(default)]
    pub previous_cutoff: Option<i32>,
    /// Optional fixed training window in fiscal quarters. Omit for an expanding sample.
    #[serde(default)]
    pub window: Option<usize>,
    /// Minimum eligible quarterly outcomes per equation, at least four.
    pub min_history: usize,
    /// Minimum aligned prior forecast errors for sample covariance, at least two.
    pub min_errors: usize,
}

/// Evidence for one slot-specific bridge, including unsupported equations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BridgeEquation {
    /// Monthly series supplying the predictor.
    pub indicator: String,
    /// Visibility of months one through three of the target quarter.
    pub mask: Vec<bool>,
    /// Released target lag in quarters, absent if neither of the prior two is known.
    pub lag: Option<u8>,
    /// Predictor in aggregate units or decimal growth. No visible month gives a lag-only fit.
    pub signal: Option<f64>,
    /// Release IDs of the lagged target and contributing monthly observations.
    pub source_ids: Vec<String>,
    /// Retained historical response quarters, in chronological order.
    pub training_periods: Vec<i32>,
    /// IDs of historical labels, lagged targets and contributing monthly observations.
    pub training_ids: Vec<String>,
    /// Intercept, lag slope and, if present, monthly predictor slope in that order.
    pub coefficients: Vec<f64>,
    /// Point estimate in quarterly target units, absent for unavailable equations.
    pub value: Option<f64>,
    /// Explanation of an unavailable estimate.
    pub reason: Option<String>,
}

/// Sequential decomposition of a change in the same quarterly target.
/// The old training cutoff is held through the news step. A change of
/// visible months uses the corresponding historical slot under that cutoff.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BridgeUpdate {
    /// Estimate at the previous information cutoff.
    pub prior: f64,
    /// Old slot with only revisions of already visible predictor releases.
    pub after_revisions: f64,
    /// New slot with newly released predictors and the prior training cutoff.
    pub after_news: f64,
    /// New estimate after allowing newly matured or revised training labels.
    pub current: f64,
    /// Change due to predictor revisions in target units.
    pub revision: f64,
    /// Change due to new observations and moving to the new release slot.
    pub news: f64,
    /// Remaining change from refreshing the training sample.
    pub refit: f64,
}

/// A released component or the median of its eligible bridge equations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BridgeEstimate {
    /// Target quarter ordinal.
    pub period: i32,
    /// Name of the quarterly economic series.
    pub target: String,
    /// Latest visible outcome or median estimate in quarterly series units.
    pub value: Option<f64>,
    /// ID of the released quarterly outcome, absent for estimates.
    pub observed_id: Option<String>,
    /// Individual bridge results, empty when the outcome is known.
    pub equations: Vec<BridgeEquation>,
    /// Update when both cutoffs and all intermediate estimates are supported.
    pub update: Option<BridgeUpdate>,
    /// Diagnostic when a requested update could not be reconciled.
    pub update_reason: Option<String>,
    /// Diagnostic when the quarterly series could not be estimated.
    pub reason: Option<String>,
}

/// Outcome of one historical attempt to measure joint forecast errors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NowcastStatus {
    /// Refit succeeded and every scoreable target has matured.
    Accepted,
    /// The historical slot could not be reconstructed at the current cutoff.
    Cutoff,
    /// A first publication is unavailable or was already visible at the historical cutoff.
    Outcome,
    /// Historical monthly indicators cannot reproduce the current inputs.
    Mask,
    /// Quarterly availability or a required lag differs from the requested block.
    Lag,
    /// Too few eligible estimation rows were available at the historical cutoff.
    InsufficientHistory,
    /// A comparable historical fit exceeded its iteration budget.
    Convergence,
    /// A comparable fit or forecast error could not be computed reliably.
    Numerical,
}

/// One historical block considered for the joint quarterly error covariance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NowcastAttempt {
    /// Last fiscal quarter ordinal of the historical block.
    pub period: i32,
    /// Inclusive historical cutoff in days since 1970-01-01, absent if unrepresentable.
    pub cutoff: Option<i32>,
    /// First-release IDs collected for pending targets in quarterly row order.
    pub outcome_ids: Vec<String>,
    /// Accepted or the first reason the joint block was excluded.
    pub status: NowcastStatus,
    /// Specific exclusion diagnostic, absent for accepted dates.
    pub reason: Option<String>,
}

/// Ragged quarterly observations and estimates ordered by quarter then series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NowcastFit {
    /// Estimated dynamic factors and release provenance, absent for bridge equations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub factor: Option<crate::DynamicFactorFit>,
    /// Estimates or observations in original series units, null if unavailable.
    pub means: Vec<Option<f64>>,
    /// Row-major joint sample covariance in products of series units, conditional
    /// on each current contributing equation's month positions and target lag.
    /// Known components have zero variance. Absent for inadequate aligned history.
    pub covariance: Option<Vec<f64>>,
    /// Source and equation diagnostics in the order of the means.
    pub rows: Vec<BridgeEstimate>,
    /// All candidate historical blocks in fiscal order, including failures.
    pub attempts: Vec<NowcastAttempt>,
    /// Number of prior complete, matured out-of-sample error vectors.
    pub errors: usize,
    /// Last quarter of each historical forecast block in the error sample.
    pub error_periods: Vec<i32>,
    /// Last quarters excluded from error estimation because at least one pending
    /// component lacked a comparable fit or an eligible matured first release.
    pub excluded_error_periods: Vec<i32>,
    /// Explanation when joint uncertainty is unavailable.
    pub reason: Option<String>,
}

impl NowcastFit {
    /// Export one row per quarterly target estimate, in the order of
    /// [`means`](Self::means).
    ///
    /// Columns: `period` (fiscal quarter ordinal), `target`, `value` (latest
    /// outcome or estimate, series units), `observed` (whether `value` is a
    /// released outcome), `months_observed` (most visible months of the
    /// quarter among the target's equations; null for an observed outcome),
    /// `std_error` (square root of the joint covariance diagonal; null without
    /// a covariance) and `reason` (why no estimate, null otherwise).
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let n = self.rows.len();
        let std_error: Vec<Option<f64>> = (0..n)
            .map(|i| {
                self.covariance
                    .as_ref()
                    .and_then(|cov| cov.get(i * n + i))
                    .map(|variance| variance.max(0.0).sqrt())
            })
            .collect();
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "period",
                    TableColumnData::Int64(self.rows.iter().map(|r| i64::from(r.period)).collect()),
                ),
                TableColumn::new(
                    "target",
                    TableColumnData::String(self.rows.iter().map(|r| r.target.clone()).collect()),
                ),
                TableColumn::new(
                    "value",
                    TableColumnData::NullableFloat64(self.rows.iter().map(|r| r.value).collect()),
                ),
                TableColumn::new(
                    "observed",
                    TableColumnData::Boolean(
                        self.rows.iter().map(|r| r.observed_id.is_some()).collect(),
                    ),
                ),
                TableColumn::new(
                    "months_observed",
                    TableColumnData::NullableInt64(
                        self.rows
                            .iter()
                            .map(|r| {
                                r.equations
                                    .iter()
                                    .map(|eq| eq.mask.iter().filter(|seen| **seen).count() as i64)
                                    .max()
                            })
                            .collect(),
                    ),
                ),
                TableColumn::new("std_error", TableColumnData::NullableFloat64(std_error)),
                TableColumn::new(
                    "reason",
                    TableColumnData::NullableString(
                        self.rows.iter().map(|r| r.reason.clone()).collect(),
                    ),
                ),
            ],
            Default::default(),
        )
    }

    pub(super) fn new(rows: Vec<BridgeEstimate>, factor: Option<crate::DynamicFactorFit>) -> Self {
        Self {
            means: rows.iter().map(|row| row.value).collect(),
            factor,
            rows,
            covariance: None,
            errors: 0,
            attempts: Vec::new(),
            error_periods: Vec::new(),
            excluded_error_periods: Vec::new(),
            reason: None,
        }
    }
}

pub(crate) fn validate(spec: &NowcastSpec) -> Result<()> {
    check_workspace(
        spec.monthly
            .len()
            .saturating_add(spec.rules.len())
            .saturating_add(spec.releases.len())
            .saturating_add(spec.calendar.len())
            .saturating_mul(32),
    )?;
    if spec.entity.trim().is_empty()
        || spec.targets.is_empty()
        || spec.rules.is_empty() != spec.factor.is_some()
        || spec.min_history < 4
        || spec.min_errors < 2
    {
        return Err(Error::Validation(
            "Bridge equations require entity, targets, either rules or factors, at least four training quarters and two prior errors"
                .into(),
        ));
    }
    check_names(&spec.targets, false)?;
    let mut pairs = BTreeSet::new();
    for rule in &spec.rules {
        if rule.target.trim().is_empty()
            || rule.indicator.trim().is_empty()
            || !pairs.insert((&rule.target, &rule.indicator))
            || rule.weights.as_ref().is_some_and(|weights| {
                rule.aggregation != Aggregation::Average
                    || weights.len() != 3
                    || weights.iter().any(|w| !w.is_finite() || *w <= 0.0)
            })
        {
            return Err(Error::Validation(
                "Invalid bridge rule, duplicate target and indicator, or invalid averaging weights"
                    .into(),
            ));
        }
    }
    let mut ids = BTreeSet::new();
    let mut keys = BTreeSet::new();
    for row in &spec.monthly {
        if row.id.trim().is_empty()
            || row.name.trim().is_empty()
            || !row.value.is_finite()
            || !(1..=3).contains(&row.month)
            || !ids.insert(&row.id)
            || !keys.insert((&row.name, row.period, row.month, row.available))
        {
            return Err(Error::Validation(
                "Invalid monthly indicator, duplicate ID or ambiguous release day".into(),
            ));
        }
    }
    let mut ends = BTreeMap::new();
    for period in &spec.calendar {
        if ends.insert(period.period, period.period_end).is_some() {
            return Err(Error::Validation(
                "Duplicate fiscal period in nowcast calendar".into(),
            ));
        }
    }
    if ends
        .get(&spec.last)
        .is_some_and(|&end| end != spec.period_end)
    {
        return Err(Error::Validation(
            "Nowcast period_end disagrees with fiscal calendar".into(),
        ));
    }
    let mut release_ids = BTreeSet::new();
    let mut release_keys = BTreeSet::new();
    for row in &spec.releases {
        if row.id.trim().is_empty()
            || row.entity.trim().is_empty()
            || row.name.trim().is_empty()
            || !row.value.is_finite()
            || !release_ids.insert(&row.id)
            || !release_keys.insert((&row.entity, &row.name, row.period, row.available))
        {
            return Err(Error::Validation(
                "Invalid quarterly release, duplicate ID or ambiguous release day".into(),
            ));
        }
        if let Some(&end) = ends.get(&row.period) {
            if end != row.period_end {
                return Err(Error::Validation(
                    "Inconsistent quarterly period ends".into(),
                ));
            }
        } else {
            ends.insert(row.period, row.period_end);
        }
        if row.period == spec.last && row.period_end != spec.period_end {
            return Err(Error::Validation(
                "Nowcast period_end disagrees with quarterly releases".into(),
            ));
        }
    }
    Ok(())
}

// The slot is a day offset from the end of the last mapped quarter. Historical
// rows reapply that offset to each actual quarter end, including leap years.
#[derive(Clone, Copy)]
pub(super) struct Slot {
    pub(super) last: i32,
    end: i32,
    pub(super) cutoff: i32,
    revised_through: i32,
    train_through: i32,
}

impl Slot {
    fn new(last: i32, end: i32, cutoff: i32) -> Self {
        Self {
            last,
            end,
            cutoff,
            revised_through: cutoff,
            train_through: cutoff,
        }
    }

    pub(super) fn at(self, cutoff: i32) -> Self {
        Self::new(self.last, self.end, cutoff)
    }

    pub(super) fn historical(self, last: i32, end: i32) -> Option<Self> {
        let day =
            i32::try_from(i64::from(end) + i64::from(self.cutoff) - i64::from(self.end)).ok()?;
        (day < self.train_through).then(|| Self::new(last, end, day))
    }
}

pub(super) struct Archive<'a> {
    pub(super) spec: &'a NowcastSpec,
    window: Option<u32>,
    pub(super) quarterly: BTreeMap<(&'a str, i32), Vec<&'a Release>>,
    pub(super) monthly: BTreeMap<(&'a str, i32, u8), Vec<&'a MonthlyRelease>>,
    // The second day is when this period end was first known.
    pub(super) ends: BTreeMap<i32, (i32, i32)>,
}

impl<'a> Archive<'a> {
    fn new(spec: &'a NowcastSpec) -> Result<Self> {
        let cutoff = spec.cutoff;
        let mut data = Self {
            spec,
            window: spec.window.map(u32::try_from).transpose().map_err(|_| {
                Error::Validation("Bridge window exceeds the quarter calendar".into())
            })?,
            quarterly: BTreeMap::new(),
            monthly: BTreeMap::new(),
            ends: spec
                .calendar
                .iter()
                .map(|p| (p.period, (p.period_end, i32::MIN)))
                .collect(),
        };
        for row in spec
            .releases
            .iter()
            .filter(|r| r.entity == spec.entity && r.available <= cutoff)
        {
            let (end, known) = data
                .ends
                .entry(row.period)
                .or_insert((row.period_end, row.available));
            if *end != row.period_end {
                return Err(Error::Validation(
                    "Inconsistent quarterly macro period ends".into(),
                ));
            }
            *known = (*known).min(row.available);
            data.quarterly
                .entry((&row.name, row.period))
                .or_default()
                .push(row);
        }
        for rows in data.quarterly.values_mut() {
            rows.sort_unstable_by_key(|r| r.available);
        }
        for row in spec.monthly.iter().filter(|r| r.available <= cutoff) {
            data.monthly
                .entry((&row.name, row.period, row.month))
                .or_default()
                .push(row);
        }
        for rows in data.monthly.values_mut() {
            rows.sort_unstable_by_key(|r| r.available);
        }
        Ok(data)
    }

    pub(super) fn start(&self, last: i32) -> i32 {
        self.window
            .map_or(i32::MIN, |n| last.saturating_sub_unsigned(n))
    }

    pub(super) fn latest_available<T>(
        rows: &[&'a T],
        day: i32,
        available: impl Fn(&T) -> i32,
    ) -> Option<&'a T> {
        let n = rows.partition_point(|row| available(row) <= day);
        n.checked_sub(1).map(|i| rows[i])
    }

    pub(super) fn outcome(&self, name: &str, period: i32, day: i32) -> Option<&'a Release> {
        let rows = self.quarterly.get(&(name, period))?;
        Self::latest_available(rows, day, |row| row.available)
    }

    pub(super) fn months(
        &self,
        name: &str,
        period: i32,
        slot: Slot,
    ) -> [Option<&'a MonthlyRelease>; 3] {
        std::array::from_fn(|i| {
            let rows = self.monthly.get(&(name, period, i as u8 + 1))?;
            if rows.first()?.available > slot.cutoff {
                return None;
            }
            Self::latest_available(rows, slot.revised_through, |row| row.available)
        })
    }
}

// Normalize by the largest weight first to keep finite relative weights usable.
fn aggregate<'a>(
    rule: &BridgeRule,
    rows: [Option<&'a MonthlyRelease>; 3],
    mask: &[bool],
    ids: &mut Vec<&'a str>,
) -> Option<f64> {
    let mut values = [0.0; 3];
    let mut weights = [0.0; 3];
    let last = mask.iter().rposition(|present| *present)?;
    for (i, &visible) in mask.iter().enumerate() {
        if !visible || (rule.aggregation == Aggregation::Last && i != last) {
            continue;
        }
        let row = rows[i]?;
        ids.push(&row.id);
        values[i] = row.value;
        weights[i] = rule.weights.as_ref().map_or(1.0, |w| w[i]);
    }
    if rule.aggregation == Aggregation::Average {
        let scale = weights.iter().copied().fold(0.0_f64, f64::max);
        let scaled = weights.map(|w| w / scale);
        let norm = scaled.iter().sum::<f64>();
        for (value, weight) in values.iter_mut().zip(scaled) {
            *value *= weight / norm;
        }
    }
    neumaier_sum(values).ok()
}

pub(super) fn update(
    prior: f64,
    after_revisions: f64,
    after_news: f64,
    current: f64,
) -> Option<BridgeUpdate> {
    let revision = after_revisions - prior;
    let news = after_news - after_revisions;
    let refit = current - after_news;
    [revision, news, refit]
        .iter()
        .all(|x| x.is_finite())
        .then_some(BridgeUpdate {
            prior,
            after_revisions,
            after_news,
            current,
            revision,
            news,
            refit,
        })
}

impl<'a> Archive<'a> {
    fn predictors(
        &self,
        rule: &BridgeRule,
        period: i32,
        slot: Slot,
        lag: u8,
        mask: &[bool],
        ids: &mut Vec<&'a str>,
    ) -> Option<[f64; 2]> {
        let previous = period.checked_sub(i32::from(lag))?;
        self.outcome(&rule.target, previous, slot.cutoff)?;
        let label = self.outcome(&rule.target, previous, slot.revised_through)?;
        ids.push(&label.id);
        if !mask.iter().any(|&x| x) {
            return Some([label.value, 0.0]);
        }
        let level = aggregate(rule, self.months(&rule.indicator, period, slot), mask, ids)?;
        let signal = if rule.growth {
            let prior = self.months(&rule.indicator, period.checked_sub(1)?, slot);
            let base = aggregate(rule, prior, mask, ids)?;
            if base <= 0.0 {
                return None;
            }
            level / base - 1.0
        } else {
            level
        };
        signal.is_finite().then_some([label.value, signal])
    }

    fn equation(
        &self,
        rule: &BridgeRule,
        period: i32,
        slot: Slot,
        audit: bool,
        basis: Option<&BridgeEquation>,
    ) -> (BridgeEquation, NowcastStatus) {
        let start = self.start(slot.last);
        // During error replay only the selection travels back in time. All values,
        // including the prior quarter of a growth signal, come from the old cutoff.
        let (mask, lag) = if let Some(current) = basis {
            (current.mask.clone(), current.lag)
        } else {
            let months = self.months(&rule.indicator, period, slot);
            let lag = (1_u8..=2).find(|&lag| {
                period
                    .checked_sub(i32::from(lag))
                    .filter(|&p| p >= start)
                    .and_then(|p| self.outcome(&rule.target, p, slot.cutoff))
                    .is_some()
            });
            (months.map(|row| row.is_some()).to_vec(), lag)
        };
        let mut fit = BridgeEquation {
            indicator: rule.indicator.clone(),
            mask,
            lag,
            signal: None,
            source_ids: Vec::new(),
            training_periods: Vec::new(),
            training_ids: Vec::new(),
            coefficients: Vec::new(),
            value: None,
            reason: None,
        };
        let Some(lag) = lag else {
            fit.reason = Some("Neither prior quarter has a released target".into());
            return (fit, NowcastStatus::Lag);
        };
        let mut ids = Vec::with_capacity(7);
        let inputs = self.predictors(rule, period, slot, lag, &fit.mask, &mut ids);
        if audit {
            fit.source_ids = ids.iter().map(|id| (*id).to_owned()).collect();
        }
        let Some(inputs) = inputs else {
            fit.reason = Some("Indicator aggregation or comparable prior level unavailable".into());
            return (fit, NowcastStatus::Mask);
        };
        let width = if fit.mask.contains(&true) {
            fit.signal = Some(inputs[1]);
            2
        } else {
            1
        };
        let mut design = Vec::new();
        let mut labels = Vec::new();
        let offset = slot.last - period;
        for (&last, &(end, known)) in self.ends.range(start..slot.last) {
            // A historical refit must see exactly the same calendar as a
            // standalone replay, even when its previous quarter is pending.
            if known > slot.train_through {
                continue;
            }
            let Some(history) = slot.historical(last, end) else {
                continue;
            };
            let Some(p) = last.checked_sub(offset) else {
                continue;
            };
            // A fixed window includes the inputs used to build each row.
            if p.checked_sub(i32::from(lag)).is_none_or(|q| q < start) {
                continue;
            }
            let Some(label) = self.outcome(&rule.target, p, slot.train_through) else {
                continue;
            };
            // Exclude historical cases already published at the simulated cutoff.
            if self.outcome(&rule.target, p, history.cutoff).is_some() {
                continue;
            }
            ids.clear();
            let Some(x) = self.predictors(rule, p, history, lag, &fit.mask, &mut ids) else {
                continue;
            };
            design.extend_from_slice(&x[..width]);
            labels.push(label.value);
            if audit {
                fit.training_periods.push(p);
                fit.training_ids.push(label.id.clone());
                fit.training_ids
                    .extend(ids.iter().map(|id| (*id).to_owned()));
            }
        }
        if labels.len() < self.spec.min_history {
            fit.reason = Some("Insufficient matched quarterly history".into());
            return (fit, NowcastStatus::InsufficientHistory);
        }
        match LeastSquares::fit(&design, width, &labels, true, None) {
            Ok(solution) => {
                let beta = solution.coefficients();
                fit.coefficients = beta.to_vec();
                let terms = std::iter::once(beta[0])
                    .chain(inputs.iter().zip(&beta[1..]).map(|(x, b)| x * b));
                fit.value = neumaier_sum(terms).ok().filter(|v| v.is_finite());
                if fit.value.is_none() {
                    fit.reason = Some("Bridge prediction cannot be represented".into());
                }
            }
            Err(error) => fit.reason = Some(error.to_string()),
        }
        let status = if fit.value.is_some() {
            NowcastStatus::Accepted
        } else {
            NowcastStatus::Numerical
        };
        (fit, status)
    }

    fn estimate(&self, name: &str, period: i32, slot: Slot, audit: bool) -> Result<BridgeEstimate> {
        let observed = self.outcome(name, period, slot.cutoff);
        let mut row = BridgeEstimate {
            period,
            target: name.to_owned(),
            value: observed.map(|r| r.value),
            observed_id: observed.map(|r| r.id.clone()),
            equations: Vec::new(),
            reason: None,
            update: None,
            update_reason: None,
        };
        if observed.is_some() {
            return Ok(row);
        }
        let mut values = Vec::new();
        for rule in self.spec.rules.iter().filter(|rule| rule.target == name) {
            let (equation, _) = self.equation(rule, period, slot, audit, None);
            values.extend(equation.value);
            row.equations.push(equation);
        }
        row.value = median(&values)?;
        if row.value.is_none() {
            row.reason = Some(
                if row.equations.is_empty() {
                    "No bridge rule for this series"
                } else {
                    "No eligible bridge equation"
                }
                .into(),
            );
        }
        Ok(row)
    }

    fn explain(&self, row: &mut BridgeEstimate, slot: Slot, previous: i32) -> Result<()> {
        if row.observed_id.is_some() {
            return Ok(());
        }
        let old = slot.at(previous);
        let revisions = Slot {
            revised_through: slot.cutoff,
            ..old
        };
        let news = Slot {
            train_through: previous,
            ..slot
        };
        let before = self.estimate(&row.target, row.period, old, false)?;
        let revised = self.estimate(&row.target, row.period, revisions, false)?;
        // With unchanged inputs a calendar shift alone is part of refitting.
        let same_inputs = revised
            .equations
            .iter()
            .zip(&row.equations)
            .all(|(a, b)| a.mask == b.mask && a.lag == b.lag && a.signal == b.signal);
        let after_news = if same_inputs {
            revised.value
        } else {
            self.estimate(&row.target, row.period, news, false)?.value
        };
        if let (Some(a), Some(b), Some(c), Some(d)) =
            (before.value, revised.value, after_news, row.value)
        {
            row.update = update(a, b, c, d);
        }
        if row.update.is_none() {
            row.update_reason =
                Some("A release step lacks an eligible bridge estimate or a finite change".into());
        }
        Ok(())
    }

    fn refit_bridge(
        &self,
        current: &BridgeEstimate,
        period: i32,
        slot: Slot,
    ) -> std::result::Result<f64, (NowcastStatus, String)> {
        let rules = self
            .spec
            .rules
            .iter()
            .filter(|rule| rule.target == current.target);
        let mut values = Vec::new();
        for (rule, basis) in rules.zip(&current.equations) {
            if basis.value.is_none() {
                continue;
            }
            if period
                .checked_sub(i32::from(basis.lag.unwrap_or_default()))
                .and_then(|p| self.outcome(&current.target, p, slot.cutoff))
                .is_none()
            {
                return Err((
                    NowcastStatus::Lag,
                    format!("Missing {} lag for {period}", current.target),
                ));
            }
            let (fit, status) = self.equation(rule, period, slot, false, Some(basis));
            let value = fit.value.ok_or_else(|| {
                (
                    status,
                    format!(
                        "{} in {period}: {}",
                        rule.indicator,
                        fit.reason.unwrap_or_default()
                    ),
                )
            })?;
            values.push(value);
        }
        median(&values)
            .map_err(|e| (NowcastStatus::Numerical, e.to_string()))?
            .ok_or_else(|| (NowcastStatus::Mask, "No matched bridge equations".into()))
    }

    fn historical_errors(
        &self,
        now: Slot,
        past: Slot,
        rows: &[BridgeEstimate],
        names: &[String],
        ids: &mut Vec<String>,
    ) -> std::result::Result<Vec<f64>, (NowcastStatus, String)> {
        let start = self.start(now.last);
        let mut outcomes = Vec::with_capacity(rows.len());
        for row in rows {
            if row.observed_id.is_some() {
                outcomes.push(None);
                continue;
            }
            let p = past
                .last
                .checked_sub(now.last - row.period)
                .filter(|&p| p >= start)
                .ok_or_else(|| (NowcastStatus::Lag, "Block precedes rolling window".into()))?;
            let first = self
                .quarterly
                .get(&(row.target.as_str(), p))
                .and_then(|rows| rows.first())
                .ok_or_else(|| {
                    (
                        NowcastStatus::Outcome,
                        format!("{} in {p} has not matured", row.target),
                    )
                })?;
            ids.push(first.id.clone());
            if first.available <= past.cutoff {
                return Err((
                    NowcastStatus::Outcome,
                    format!("{} already released at cutoff", first.id),
                ));
            }
            outcomes.push(Some((p, first.value)));
        }
        let predictions = if let Some(settings) = &self.spec.factor {
            Some(settings.refit(self, now, past, rows.len() / names.len(), names)?)
        } else {
            None
        };
        let mut errors = Vec::with_capacity(rows.len());
        for (i, outcome) in outcomes.into_iter().enumerate() {
            let Some((period, actual)) = outcome else {
                errors.push(0.);
                continue;
            };
            let value = match &predictions {
                Some(values) => values[i],
                None => self.refit_bridge(&rows[i], period, past)?,
            };
            let error = value - actual;
            if !error.is_finite() {
                return Err((
                    NowcastStatus::Numerical,
                    "Forecast error exceeds finite range".into(),
                ));
            }
            errors.push(error);
        }
        Ok(errors)
    }

    fn errors(&self, fit: &mut NowcastFit, slot: Slot, names: &[String]) -> Vec<Vec<f64>> {
        let mut columns = vec![Vec::new(); fit.rows.len()];
        for (&last, &(end, known)) in self.ends.range(self.start(slot.last)..slot.last) {
            let history = slot.historical(last, end);
            let mut attempt = NowcastAttempt {
                period: last,
                cutoff: history.map(|s| s.cutoff),
                outcome_ids: Vec::new(),
                status: NowcastStatus::Accepted,
                reason: None,
            };
            let result = match history {
                Some(past) if known <= slot.train_through => {
                    self.historical_errors(slot, past, &fit.rows, names, &mut attempt.outcome_ids)
                }
                _ => Err((
                    NowcastStatus::Cutoff,
                    "Historical cutoff unavailable".into(),
                )),
            };
            match result {
                Ok(errors) => {
                    fit.error_periods.push(last);
                    for (column, error) in columns.iter_mut().zip(errors) {
                        column.push(error);
                    }
                }
                Err((status, reason)) => {
                    fit.excluded_error_periods.push(last);
                    attempt.status = status;
                    attempt.reason = Some(reason);
                }
            }
            fit.attempts.push(attempt);
        }
        columns
    }
}

/// Estimate a vintage-aligned bridge nowcast and joint covariance block.
///
/// # Arguments
///
/// * `spec` - Target entity key, requested quarterly targets, dated quarterly and
///   monthly releases, bridge rules, optional fiscal calendar, block quarters (`first`
///   and `last`), `period_end`, information `cutoff`, optional `previous_cutoff`
///   for revision attribution, optional training `window`, and minimum history/error counts.
///
/// # Errors
///
/// Rejects malformed rules, duplicate release IDs or timestamps, invalid dates or
/// quarter windows, inconsistent period ends, nonfinite values or excessive workspace.
pub fn nowcast(spec: &NowcastSpec) -> Result<NowcastFit> {
    validate(spec)?;
    let distance = spec.last.checked_sub(spec.first);
    if !matches!(distance, Some(0 | 1))
        || spec.previous_cutoff.is_some_and(|day| day >= spec.cutoff)
    {
        return Err(Error::Validation(
            "A bridge requires one or two successive quarters and an earlier comparison cutoff"
                .into(),
        ));
    }
    let quarters = usize::from(spec.first != spec.last) + 1;
    let d = spec.targets.len().saturating_mul(quarters);
    let history = spec.releases.len().saturating_add(spec.monthly.len());
    let index = history
        .saturating_mul(32)
        .saturating_add(d.saturating_mul(d).saturating_mul(3));
    check_workspace(index)?;
    let archive = Archive::new(spec)?;
    let n = spec
        .window
        .unwrap_or(usize::MAX)
        .min(archive.ends.len())
        .saturating_add(1);
    let equations = spec.rules.len().saturating_mul(quarters);
    let terms = equations.saturating_add(d);
    let work = n
        .saturating_mul(n)
        .saturating_mul(terms)
        .saturating_add(n.saturating_mul(d.saturating_mul(d)));
    if work > 10_000_000 {
        return Err(Error::Validation(
            "Bridge replay exceeds the aligned-history work limit".into(),
        ));
    }
    // Each retained equation row can own up to eight IDs: the label,
    // one lag and three monthly inputs from each of two quarters.
    let max_id = spec
        .releases
        .iter()
        .filter(|r| r.entity == spec.entity && r.available <= spec.cutoff)
        .map(|r| r.id.len())
        .chain(
            spec.monthly
                .iter()
                .filter(|r| r.available <= spec.cutoff)
                .map(|r| r.id.len()),
        )
        .max()
        .unwrap_or(0);
    let names_bytes = spec
        .targets
        .iter()
        .map(String::len)
        .chain(spec.rules.iter().map(|r| r.indicator.len()))
        .fold(0usize, usize::saturating_add);
    check_workspace(
        n.saturating_mul(terms)
            .saturating_mul(max_id.saturating_add(128))
            .saturating_add(names_bytes)
            .saturating_add(index),
    )?;
    let slot = Slot::new(spec.last, spec.period_end, spec.cutoff);
    let mut fit = if let Some(settings) = &spec.factor {
        factor::replay(
            settings,
            &archive,
            slot,
            quarters,
            &spec.targets,
            spec.previous_cutoff,
        )?
    } else {
        let mut rows = Vec::with_capacity(d);
        for period in spec.first..=spec.last {
            for name in &spec.targets {
                let mut row = archive.estimate(name, period, slot, true)?;
                if let Some(previous) = spec.previous_cutoff {
                    archive.explain(&mut row, slot, previous)?;
                }
                rows.push(row);
            }
        }
        NowcastFit::new(rows, None)
    };
    if fit.means.contains(&None) {
        fit.reason = Some("A quarterly component is unavailable".into());
    } else if fit.rows.iter().all(|r| r.observed_id.is_some()) {
        fit.covariance = Some(vec![0.0; d * d]);
    } else {
        let columns = archive.errors(&mut fit, slot, &spec.targets);
        aligned_covariance(&mut fit, &columns, spec.min_errors)?;
    }
    Ok(fit)
}

fn aligned_covariance(fit: &mut NowcastFit, columns: &[Vec<f64>], minimum: usize) -> Result<()> {
    fit.errors = fit.error_periods.len();
    let failures = fit
        .attempts
        .iter()
        .filter(|a| {
            matches!(
                a.status,
                NowcastStatus::Convergence | NowcastStatus::Numerical
            )
        })
        .count();
    if failures > 0 {
        fit.reason = Some(format!(
            "{failures} comparable historical refits failed. Review attempts before using covariance or simulation."
        ));
        return Ok(());
    }
    if fit.errors < minimum {
        let kind = if fit.factor.is_some() {
            "factor"
        } else {
            "bridge"
        };
        fit.reason = Some(format!(
            "Only {} aligned {kind} errors match current months, lags and equations, need {minimum}",
            fit.errors
        ));
        return Ok(());
    }
    let d = columns.len();
    let mut matrix = vec![0.0; d * d];
    for (i, x) in columns.iter().enumerate() {
        for (j, y) in columns[..=i].iter().enumerate() {
            let value = covariance(x, y)?
                .ok_or_else(|| Error::Internal("Missing aligned covariance".into()))?;
            matrix[i * d + j] = value;
            matrix[j * d + i] = value;
        }
    }
    fit.covariance = Some(matrix);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn indicator(period: i32, month: u8, delay: i32, value: f64) -> MonthlyRelease {
        MonthlyRelease {
            id: format!("indicator-{period}-{month}-{delay}"),
            name: "orders".into(),
            period,
            month,
            available: period * 90 + delay,
            value,
        }
    }

    fn study() -> (NowcastSpec, Vec<Release>) {
        let mut releases = Vec::new();
        let mut monthly = Vec::new();
        for p in 0..=15 {
            let first = f64::from((3 * p + 2) % 11 + 2);
            monthly.push(indicator(p, 1, -60, first));
            monthly.push(indicator(p, 2, -30, f64::from(p + 6)));
            monthly.push(indicator(p, 3, 2, 9.0));
            releases.push(Release {
                id: format!("quarter-{p}"),
                entity: "macro".into(),
                name: "output".into(),
                period: p,
                period_end: p * 90,
                available: p * 90 + 12,
                value: 2.0 + 0.4 * first + f64::from((p * p) % 7),
            });
        }
        let spec = NowcastSpec {
            entity: "macro".into(),
            targets: vec!["output".into()],
            releases: releases.clone(),
            factor: None,
            monthly,
            calendar: Vec::new(),
            first: 15,
            last: 15,
            period_end: 15 * 90,
            cutoff: 15 * 90,
            previous_cutoff: None,
            window: None,
            min_history: 4,
            min_errors: 3,
            rules: vec![BridgeRule {
                target: "output".into(),
                indicator: "orders".into(),
                aggregation: Aggregation::Sum,
                weights: None,
                growth: false,
            }],
        };
        (spec, releases)
    }

    fn run(
        spec: &NowcastSpec,
        releases: &[Release],
        offset: i32,
        first: i32,
        previous: Option<i32>,
    ) -> Result<NowcastFit> {
        let end = 15 * 90;
        let mut request = spec.clone();
        request.releases = releases.to_vec();
        request.first = first;
        request.last = 15;
        request.period_end = end;
        request.cutoff = end + offset;
        request.previous_cutoff = previous.map(|days| end + days);
        nowcast(&request)
    }

    #[test]
    fn factor_replay_refits_only_comparable_vintages() -> Result<()> {
        use crate::{FactorAggregation, FactorSeries};
        let (mut spec, releases) = study();
        spec.rules.clear();
        spec.factor = Some(NowcastFactors {
            series: [
                ("orders", FactorAggregation::Monthly),
                ("prices", FactorAggregation::Monthly),
                ("output", FactorAggregation::Average),
            ]
            .into_iter()
            .map(|(name, aggregation)| FactorSeries {
                name: name.into(),
                aggregation,
            })
            .collect(),
            factors: 1,
            max_iterations: 160,
            tolerance: 1e-3,
        });
        let prices: Vec<_> = spec
            .monthly
            .iter()
            .map(|row| MonthlyRelease {
                name: "prices".into(),
                id: format!("p-{}", row.id),
                value: (0.62 * row.value + f64::from(row.period)).sin(),
                ..row.clone()
            })
            .collect();
        spec.monthly.extend(prices);
        crate::factors::REPORTS.with(|n| n.set(0));
        let observed = run(&spec, &releases, 0, 15, None)?;
        crate::factors::REPORTS.with(|n| assert_eq!(n.get(), 1));
        let revised = run(&spec, &releases, 0, 15, Some(-10))?;
        assert!(revised.rows[0].update.is_some());
        let prior_missing = run(&spec, &releases, 0, 15, Some(-1350))?;
        assert!(prior_missing.rows[0].update_reason.is_some());
        assert_eq!(prior_missing.means, observed.means);
        assert!(observed.factor.is_some());
        assert!(observed.errors >= 3 && observed.covariance.is_some());
        let mut revised = releases.clone();
        revised[15].value = -1000.;
        assert_eq!(run(&spec, &revised, 0, 15, None)?, observed);
        let missing = observed.error_periods[0];
        // Force a comparable old fit to run out of iterations even if future
        // changes to the solver reduce the budget needed by the Juniper study.
        let mut refit_spec = spec.clone();
        refit_spec.releases = releases.clone();
        refit_spec.calendar.clear();
        refit_spec.first = 15;
        refit_spec.last = 15;
        refit_spec.period_end = 1350;
        refit_spec.cutoff = 1350;
        refit_spec.previous_cutoff = None;
        refit_spec.window = None;
        let archive = Archive::new(&refit_spec)?;
        let mut forced = spec.factor.clone().unwrap();
        forced.max_iterations = 1;
        let failure = forced
            .refit(
                &archive,
                Slot::new(15, 1350, 1350),
                Slot::new(missing, missing * 90, missing * 90),
                1,
                &["output".into()],
            )
            .unwrap_err();
        assert_eq!(failure.0, NowcastStatus::Convergence);
        spec.monthly
            .retain(|r| !(r.period == missing && r.month == 1 && r.name == "prices"));
        spec.min_errors = 100;
        let sparse = run(&spec, &releases, 0, 15, None)?;
        assert!(sparse.excluded_error_periods.contains(&missing));
        assert!(
            sparse
                .attempts
                .iter()
                .any(|a| a.period == missing && a.status == NowcastStatus::Mask)
        );
        assert!(
            sparse.means[0].is_some() && sparse.covariance.is_none() && sparse.reason.is_some()
        );
        Ok(())
    }

    #[test]
    fn quarterly_aggregation_uses_only_the_selected_months() {
        let (mut spec, _) = study();
        let rule = &mut spec.rules[0];
        let months = [
            indicator(1, 1, -20, 3.0),
            indicator(1, 2, -10, 6.0),
            indicator(1, 3, 0, 9.0),
        ];
        let rows = months.each_ref().map(Some);
        for (aggregation, expected) in [
            (Aggregation::Sum, 18.0),
            (Aggregation::Last, 9.0),
            (Aggregation::Average, 6.0),
        ] {
            rule.aggregation = aggregation;
            assert_eq!(
                aggregate(rule, rows, &[true; 3], &mut Vec::new()),
                Some(expected)
            );
        }
        rule.weights = Some(vec![1.0, 2.0, 3.0]);
        assert_eq!(
            aggregate(rule, rows, &[true; 3], &mut Vec::new()),
            Some(7.0)
        );
        let missing = [rows[0], None, rows[2]];
        assert_eq!(aggregate(rule, missing, &[true; 3], &mut Vec::new()), None);
        assert_eq!(
            aggregate(rule, missing, &[true, false, true], &mut Vec::new()),
            Some(7.5)
        );
    }

    #[test]
    fn median_uses_only_estimable_equations_on_matching_months() -> Result<()> {
        let (mut spec, mut labels) = study();
        // Construct exact historical responses by hand. Only month one is
        // published at these slots, so neither later month belongs in the fit.
        for p in 1..labels.len() {
            let level = spec.monthly[3 * p].value;
            labels[p].value = 2.0 + 0.5 * labels[p - 1].value + 0.4 * level;
        }
        let originals = spec.monthly.clone();
        for (name, value) in [("high", 15.0), ("low", 2.0), ("constant", 1.0)] {
            spec.rules.push(BridgeRule {
                indicator: name.into(),
                ..spec.rules[0].clone()
            });
            for old in originals.iter().filter(|r| r.month == 1) {
                spec.monthly.push(MonthlyRelease {
                    id: format!("{name}-{}", old.id),
                    name: name.into(),
                    value: if name == "constant" || old.period == 15 {
                        value
                    } else {
                        old.value
                    },
                    ..old.clone()
                });
            }
        }
        let fit = run(&spec, &labels, -40, 15, None)?;
        let row = &fit.rows[0];
        assert!((row.value.unwrap() - labels[15].value).abs() < 1e-11);
        assert!(row.equations[3].reason.is_some());
        for equation in &row.equations[..3] {
            assert_eq!(equation.training_periods, (1..15).collect::<Vec<_>>());
            assert_eq!(equation.coefficients.len(), 3);
            for (&actual, expected) in equation.coefficients.iter().zip([2.0, 0.5, 0.4]) {
                assert!((actual - expected).abs() < 1e-11);
            }
        }
        Ok(())
    }

    #[test]
    fn growth_uses_matched_level_subtotals_and_rejects_missing_base() -> Result<()> {
        let (mut spec, labels) = study();
        spec.rules[0].growth = true;
        spec.monthly.retain(|r| !(r.period == 15 && r.month == 2));
        let fit = run(&spec, &labels, 3, 15, None)?;
        let equation = &fit.rows[0].equations[0];
        assert_eq!(equation.mask, vec![true, false, true]);
        // Current and previous first-month levels are 5 and 2, both third months are 9.
        assert_eq!(equation.signal, Some(0.2727272727272727));
        assert_eq!(equation.source_ids.len(), 5);
        spec.monthly.retain(|r| !(r.period == 14 && r.month == 1));
        let missing = run(&spec, &labels, 3, 15, None)?;
        assert!(missing.means[0].is_none() && missing.covariance.is_none());
        assert!(missing.rows[0].equations[0].reason.is_some());
        Ok(())
    }

    #[test]
    fn revisions_then_news_then_refit_reconcile_without_future_data() -> Result<()> {
        let (mut spec, mut labels) = study();
        let before = run(&spec, &labels, -50, 15, None)?;
        spec.monthly.push(indicator(15, 1, -40, 7.0));
        let revised = run(&spec, &labels, -40, 15, Some(-50))?;
        let details = revised.rows[0].update.as_ref().unwrap();
        assert_eq!(Some(details.prior), before.means[0]);
        assert!(details.revision.abs() > 1e-6);
        assert_eq!(details.news, 0.0);
        // A revision and a first monthly observation on the same release day.
        spec.monthly.push(indicator(15, 1, -30, 7.5));
        let both = run(&spec, &labels, -30, 15, Some(-50))?;
        let change = both.rows[0].update.as_ref().unwrap();
        assert!(change.revision.abs() > 1e-6 && change.news.abs() > 1e-6);
        assert!(
            (change.prior + change.revision + change.news + change.refit - change.current).abs()
                < 1e-12
        );
        spec.monthly.push(indicator(13, 2, -5, 1e8));
        // A late revision to an old indicator cannot enter a historical predictor.
        assert_eq!(both, run(&spec, &labels, -30, 15, Some(-50))?);
        labels[15].value = 1e9;
        labels.reverse();
        spec.monthly.reverse();
        assert_eq!(before, run(&spec, &labels, -50, 15, None)?);
        let check = update(5.0, 4.7, 5.5, 5.6).unwrap();
        assert!((check.revision + 0.3).abs() < 1e-12);
        assert!((check.refit - 0.1).abs() < 1e-12);
        assert!((check.news - 0.8).abs() < 1e-12);
        Ok(())
    }

    #[test]
    fn joint_covariance_uses_aligned_matured_errors_and_zero_for_observed() -> Result<()> {
        let (mut spec, labels) = study();
        let fit = run(&spec, &labels, -85, 14, None)?;
        assert_eq!(fit.rows[1].equations[0].lag, Some(2));
        assert_eq!(fit.rows[1].equations[0].mask, vec![false; 3]);
        // Expanding-window NumPy SVD fits. At day -85 the older period
        // has all three orders months and lag one, the newer has only lag
        // two. Without a published calendar the most recent known close
        // is p-2, so training ends at p-3 and p-2 respectively. Four
        // training rows first exist in both models in period 7.
        assert_eq!(fit.error_periods, [7, 8, 9, 10, 11, 12, 13]);
        assert_eq!(fit.errors, 7);
        assert!((fit.means[0].unwrap() - 7.677218821990171).abs() < 1e-11);
        assert!((fit.means[1].unwrap() - 6.912031536283388).abs() < 1e-11);
        let matrix = fit.covariance.unwrap();
        assert_eq!(matrix.len(), 4);
        for (actual, expected) in matrix.iter().zip([
            8.815288647262937,
            3.767106010114564,
            3.767106010114564,
            4.307747925290906,
        ]) {
            assert!((actual - expected).abs() < 1e-11, "{actual} != {expected}");
        }
        let partly_known = run(&spec, &labels, -40, 14, None)?;
        assert_eq!(
            partly_known.rows[0].observed_id.as_deref(),
            Some("quarter-14")
        );
        assert_eq!(&partly_known.covariance.unwrap()[..3], &[0.0; 3]);
        spec.min_errors = 99;
        let unsupported = run(&spec, &labels, -40, 14, None)?;
        assert!(unsupported.means[1].is_some() && unsupported.covariance.is_none());
        assert!(unsupported.reason.is_some());
        let observed = run(&spec, &labels, 12, 15, None)?;
        assert_eq!(observed.covariance, Some(vec![0.0]));
        Ok(())
    }

    #[test]
    fn replay_matches_the_missing_feed_and_delayed_target_lag() -> Result<()> {
        let (mut spec, mut labels) = study();
        spec.monthly.retain(|r| r.period != 15);
        labels[14].available = 15 * 90 - 35;
        let fit = run(&spec, &labels, -40, 15, None)?;
        let current = &fit.rows[0].equations[0];
        assert_eq!(current.mask, [false; 3]);
        assert_eq!(current.lag, Some(2));
        assert_eq!(current.source_ids, ["quarter-13"]);
        assert_eq!(current.training_ids[..2], ["quarter-2", "quarter-0"]);
        assert_eq!(fit.error_periods, (6..=13).collect::<Vec<_>>());
        assert_eq!(fit.excluded_error_periods, [0, 1, 2, 3, 4, 5]);
        // Independent rational arithmetic on the study's fifths. At each t in
        // 6..=13 regress y[2..t] on y[0..t-2] with slope Sxy/Sxx and intercept.
        // Predict at y[t-2] and take the eight errors' centered sum of squares / 7.
        assert!((fit.covariance.as_ref().unwrap()[0] - 3.2092378796230023).abs() < 1e-11);
        spec.monthly.clear();
        assert_eq!(run(&spec, &labels, -40, 15, None)?, fit);
        Ok(())
    }

    #[test]
    fn replay_requires_each_current_equation_including_prior_growth_months() -> Result<()> {
        let (mut spec, labels) = study();
        let single = run(&spec, &labels, -40, 15, None)?;
        spec.rules.push(BridgeRule {
            indicator: "sales".into(),
            growth: true,
            ..spec.rules[0].clone()
        });
        for p in 0..=15 {
            spec.monthly.push(MonthlyRelease {
                id: format!("sales-{p}"),
                name: "sales".into(),
                // Month one at 10 arrives too late for either 10 or 11.
                ..indicator(p, 1, if p == 10 { 61 } else { -60 }, f64::from(p + 1))
            });
        }
        let joint = run(&spec, &labels, -40, 15, None)?;
        assert!(joint.rows[0].equations.iter().all(|e| e.value.is_some()));
        assert_eq!(joint.error_periods, [5, 6, 7, 8, 9, 12, 13, 14]);
        assert_eq!(joint.excluded_error_periods, [0, 1, 2, 3, 4, 10, 11]);
        spec.min_errors = 9;
        let unsupported = run(&spec, &labels, -40, 15, None)?;
        assert_eq!(unsupported.means, joint.means);
        assert!(unsupported.covariance.is_none());
        assert!(
            unsupported
                .reason
                .unwrap()
                .contains("8 aligned bridge errors")
        );

        // An unsupported current equation cannot enter a historical median.
        spec.monthly.retain(|r| r.id != "sales-14");
        let reduced = run(&spec, &labels, -40, 15, None)?;
        assert!(reduced.rows[0].equations[1].value.is_none());
        assert_eq!(reduced.covariance, single.covariance);
        assert_eq!(reduced.error_periods, single.error_periods);
        Ok(())
    }

    #[test]
    fn juniper_nowcast_uncertainty_tracks_the_current_monthly_outage() -> Result<()> {
        #[derive(Deserialize)]
        struct Bridge {
            monthly: Vec<MonthlyRelease>,
            rules: Vec<BridgeRule>,
            min_history: usize,
            min_errors: usize,
        }
        #[derive(Deserialize)]
        struct Fixture {
            calendar: Vec<FiscalPeriod>,
            releases: Vec<Release>,
            nowcast: Bridge,
        }
        let fixture: Fixture =
            serde_json::from_str(include_str!("../../../examples/quarterly_borrower.json"))
                .unwrap();
        let mut spec = NowcastSpec {
            entity: "macro".into(),
            targets: vec!["output".into(), "cost".into(), "rate".into()],
            releases: fixture.releases,
            monthly: fixture.nowcast.monthly,
            rules: fixture.nowcast.rules,
            calendar: fixture.calendar,
            first: 8102,
            last: 8102,
            period_end: 20361,
            cutoff: 20360,
            previous_cutoff: None,
            window: None,
            min_history: fixture.nowcast.min_history,
            min_errors: fixture.nowcast.min_errors,
            factor: None,
        };
        let full = nowcast(&spec)?;
        spec.monthly.retain(|r| r.period != 8102 || r.month == 1);
        let partial = nowcast(&spec)?;
        spec.monthly.retain(|r| r.period != 8102);
        let sparse = nowcast(&spec)?;
        // Independent expanding QR fits for output from tests/golden/bridge.R.
        for (fit, mean, variance) in [
            (&full, 0.021727210313002, 2.6344948356637e-5),
            (&partial, 0.019005422294573, 3.1614544168328e-5),
            (&sparse, 0.0088413557564358, 2.7729246988785e-4),
        ] {
            assert_eq!(fit.rows[0].target, "output");
            assert_eq!(fit.errors, 49);
            assert!((fit.means[0].unwrap() - mean).abs() < 1e-12);
            assert!((fit.covariance.as_ref().unwrap()[0] - variance).abs() < 1e-14);
        }
        spec.monthly.clear();
        let lag_only = nowcast(&spec)?;
        assert_eq!(lag_only, sparse);
        spec.min_errors = sparse.errors + 1;
        let short = nowcast(&spec)?;
        assert_eq!(short.means, sparse.means);
        assert!(short.covariance.is_none() && short.reason.is_some());
        Ok(())
    }

    #[test]
    fn rolling_window_bounds_every_training_input_and_prior_error() -> Result<()> {
        let (mut spec, _) = study();
        spec.first = 15;
        spec.last = 15;
        spec.period_end = 15 * 90;
        spec.cutoff = 15 * 90 - 40;
        spec.window = Some(6);
        let fit = nowcast(&spec)?;
        let equation = &fit.rows[0].equations[0];
        // The earliest bound is quarter 9. It enters as the lag for quarter 10.
        assert_eq!(equation.training_periods, vec![10, 11, 12, 13, 14]);
        assert_eq!(fit.error_periods, vec![9, 10, 11, 12, 13, 14]);
        assert!(fit.covariance.is_some());
        Ok(())
    }

    #[test]
    fn invalid_vintages_weights_and_missing_support_are_distinct() -> Result<()> {
        let (mut spec, labels) = study();
        spec.min_history = 99;
        let fit = run(&spec, &labels, -40, 15, None)?;
        assert_eq!(fit.means, vec![None]);
        assert!(fit.rows[0].equations[0].reason.is_some());
        let mut duplicate = spec.monthly[0].clone();
        duplicate.id = "second".into();
        spec.monthly.push(duplicate);
        assert!(validate(&spec).is_err());
        spec.monthly.pop();
        spec.rules[0].weights = Some(vec![1.0, 1.0, 1.0]);
        assert!(validate(&spec).is_err());
        spec.rules[0].aggregation = Aggregation::Average;
        spec.rules[0].weights = Some(vec![0.0, 1.0, 1.0]);
        assert!(validate(&spec).is_err());
        Ok(())
    }

    #[test]
    fn december_filtered_benchmark_preserves_each_monthly_slot() -> Result<()> {
        use crate::{
            ForecastActual, ForecastEvaluationSpec, ForecastFrequency, ForecastLoss, ForecastPoint,
            ForecastSchedule, KalmanSpec, ReleasePolicy, evaluate_forecasts, kalman,
        };
        #[derive(Deserialize)]
        struct MonthlyStudy {
            history: Vec<[f64; 2]>,
            releases: [String; 4],
            revised_output: f64,
            survey: f64,
            actual: f64,
            kalman: KalmanSpec,
        }
        let study: MonthlyStudy =
            serde_json::from_str(include_str!("../../../tests/golden/vintages.json")).unwrap();
        let mut inputs: Vec<_> = study
            .history
            .as_flattened()
            .iter()
            .copied()
            .map(Some)
            .collect();
        let last = inputs.len();
        inputs.extend([None, None]);
        let end = 20_453; // 2025-12-31 in days since 1970-01-01.
        let mut schedule = Vec::new();
        let mut forecasts = Vec::new();
        let mut states = [0.0; 3];
        for (i, day) in [3, 17, 29].into_iter().enumerate() {
            if i == 1 {
                inputs[last - 2] = Some(study.revised_output);
            } else if i == 2 {
                inputs[last + 1] = Some(study.survey);
            }
            let fit = kalman(&inputs, &study.kalman)?;
            states[i] = fit.filtered_mean[35];
            let state_variance = fit.filtered_covariance[35];
            let release_variance = state_variance + study.kalman.measurement_covariance[0];
            assert!(release_variance > state_variance);
            let cutoff = end - 31 + day;
            let id = study.releases[i].clone();
            for (name, value) in [("filtered", states[i]), ("frozen", states[0])] {
                forecasts.push(ForecastPoint {
                    schedule_id: id.clone(),
                    model: name.into(),
                    issued: if name == "frozen" { end - 28 } else { cutoff },
                    value: Some(value),
                    ..Default::default()
                });
            }
            schedule.push(ForecastSchedule {
                id,
                issuer: "macro".into(),
                target: "output".into(),
                unit: "percent".into(),
                slot: format!("day_{day}"),
                scenario: "base".into(),
                cohort: "macro".into(),
                origin: 35,
                origin_end: end,
                period: 35,
                period_end: end,
                decision: cutoff + 1,
                cutoff,
            });
        }
        for (actual, expected) in states.into_iter().zip([0.4920, 0.5493, 0.4230]) {
            assert!((actual - expected).abs() < 0.00005);
        }
        let evaluation = evaluate_forecasts(&ForecastEvaluationSpec {
            as_of: end + 9,
            models: vec!["filtered".into(), "frozen".into()],
            loss: ForecastLoss::Absolute,
            frequency: ForecastFrequency::Monthly,
            policy: ReleasePolicy::First,
            bootstrap: None,
            schedule,
            forecasts,
            actuals: vec![ForecastActual {
                id: study.releases[3].clone(),
                issuer: "macro".into(),
                target: "output".into(),
                period: 35,
                available: end + 9,
                value: study.actual,
            }],
        })?;
        assert_eq!(evaluation.matched, 3);
        assert_eq!(evaluation.summaries.len(), 3);
        assert!(
            evaluation
                .summaries
                .iter()
                .all(|s| s.horizon == 0 && s.lag_pairs.is_empty())
        );
        Ok(())
    }
}
