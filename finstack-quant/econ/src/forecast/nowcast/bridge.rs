//! Vintage-matched quarterly bridge regressions. A partial monthly subtotal
//! is a separate predictor fitted on the same subset of historical months.
//! Replay errors reuse the current eligible equations, target lags and month positions.

use super::factor::{self, NowcastFactors};
use super::releases::{Release, check_releases, latest_available};
use crate::{check_names, check_workspace};
use finstack_quant_core::{
    Error, Result,
    math::{
        stats::{LeastSquares, covariance, median},
        summation::{scaled_dot, scaled_sum},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Upper bound on aligned-history replay work for bridge nowcasting.
const MAX_BRIDGE_WORK: usize = 10_000_000;

/// Fiscal period with an explicit closing day. Consecutive quarters differ by one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FiscalPeriod {
    /// Fiscal quarter ordinal, with Q1 divisible by four.
    pub period: i32,
    /// Final day of this quarter in days since 1970-01-01.
    pub period_end: i32,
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
    /// Three positive finite relative weights in month order, renormalized
    /// over visible months. Omit for equal weights or any rule except `Average`.
    pub weights: Option<Vec<f64>>,
    /// Compute decimal growth after aggregating the same months of both quarters.
    /// Requires a positive prior aggregate. Leave false for an indicator in rates.
    pub growth: bool,
}

/// Point-in-time inputs for [`crate::nowcast()`] across one or two fiscal quarters.
///
/// Choose a nonempty set of bridge rules or a joint factor model. The fiscal
/// ordinal identifies the observation. Its closing day sets the offset used
/// to replay earlier quarters, while `cutoff` determines release visibility.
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
    /// Inclusive final fiscal quarter ordinal, paired with `period_end`.
    pub last: i32,
    /// Closing day of `last` in whole days since 1970-01-01.
    pub period_end: i32,
    /// Inclusive information cutoff in whole days since 1970-01-01.
    pub cutoff: i32,
    /// Optional earlier cutoff strictly before `cutoff` for revision attribution.
    #[serde(default)]
    pub previous_cutoff: Option<i32>,
    /// Optional lookback in fiscal quarters. For each current or replay slot,
    /// the earliest permitted quarter is its last quarter minus this value.
    /// Omit to use the full history available at the slot cutoff.
    #[serde(default)]
    pub window: Option<usize>,
    /// At least four matched outcomes per bridge equation. With factors this
    /// minimum applies to each quarterly driver before `last` in the window.
    pub min_history: usize,
    /// Minimum aligned prior forecast errors for sample covariance, at least two.
    pub min_errors: usize,
}

/// Evidence for one slot-specific bridge, including unsupported equations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BridgeEquation {
    /// Monthly series whose visible positions define the matched predictor.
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
    /// Explanation of an unavailable estimate, absent for an eligible bridge equation.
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

/// One target in the pending block, with its source or estimation diagnostics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BridgeEstimate {
    /// Fiscal quarter ordinal shared by the target and its mapped indicators.
    pub period: i32,
    /// Name of the quarterly economic series.
    pub target: String,
    /// Latest visible outcome, median eligible bridge estimate or joint factor
    /// estimate in quarterly units. Absent if no bridge can supply a value.
    pub value: Option<f64>,
    /// ID of the released quarterly outcome, absent for estimates.
    pub observed_id: Option<String>,
    /// Individual bridge results, empty for released outcomes and factor fits.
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
    /// Known components have zero variance. Absent if a mean is unavailable,
    /// fewer than `min_errors` blocks qualify, or a comparable historical
    /// refit fails numerically or exceeds its iteration budget.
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
    let distance = spec.last.checked_sub(spec.first);
    if !matches!(distance, Some(0 | 1))
        || spec.previous_cutoff.is_some_and(|day| day >= spec.cutoff)
    {
        return Err(Error::Validation(
            "A bridge requires one or two successive quarters and an earlier comparison cutoff"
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
    check_releases(&spec.releases, &mut ends)?;
    for row in &spec.releases {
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
    pub(super) fn new(last: i32, end: i32, cutoff: i32) -> Self {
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
    pub(super) fn new(spec: &'a NowcastSpec) -> Result<Self> {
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
            let (_, known) = data
                .ends
                .entry(row.period)
                .or_insert((row.period_end, row.available));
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

    pub(super) fn outcome(&self, name: &str, period: i32, day: i32) -> Option<&'a Release> {
        let rows = self.quarterly.get(&(name, period))?;
        latest_available(rows, day, |row| row.available)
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
            latest_available(rows, slot.revised_through, |row| row.available)
        })
    }
}

// Normalize by the largest weight first to keep finite relative weights usable.
pub(super) fn aggregate<'a>(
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
        return scaled_dot(&values, &scaled.map(|w| w / norm)).ok();
    }
    scaled_sum(&values).ok()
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
                // With no released indicator, the equation uses just the
                // intercept and the lagged target, exactly as in the design.
                let row = [1., inputs[0], inputs[1]];
                fit.value = scaled_dot(beta, &row[..=width]).ok();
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

/// Nowcast quarterly targets from monthly bridges or joint dynamic factors.
///
/// A release on the cutoff day is visible. Bridge equations match the current
/// month positions and the nearest available target lag of one or two quarters.
/// With no visible indicator months, the equation can still use the lag alone.
/// Replay uses the same day offset from each historical fiscal close. A pending
/// target must first be published after that replay cutoff and by the decision cutoff.
///
/// # Arguments
///
/// * `spec` - [`crate::NowcastSpec`] selects one entity and distinct target names in
///   output order for one or two adjacent fiscal quarters. Supply `period_end` for
///   `last` and the inclusive `cutoff` in days since 1970-01-01. Provide dated
///   quarterly and monthly releases plus either bridge rules or factor settings. Use
///   `previous_cutoff` for attribution and `window` to limit training. Set minimum
///   history to at least four outcomes and the covariance threshold to at least two
///   matched errors.
///
/// # Returns
///
/// One row per quarter then target in request order. Unsupported bridge
/// estimates remain absent with a row diagnostic. All-observed blocks have
/// zero covariance. Otherwise inspect `reason` and `attempts` before using
/// the joint covariance. Historical factor failures have individual statuses
/// and a numerical or convergence failure withholds the covariance even
/// when enough other historical blocks succeeded.
///
/// # Errors
///
/// Rejects malformed rules, duplicate release IDs or timestamps, invalid dates or
/// quarter windows, inconsistent period ends, nonfinite values or excessive workspace.
/// For the current factor vintage, insufficient released history is a validation
/// error and exhausting the EM iteration budget is a computation error.
///
/// # References
///
/// Angelini et al. (2008), [Short-term forecasts of euro area GDP growth](https://www.ecb.europa.eu/pub/pdf/scpwps/ecbwp949.pdf),
/// section 2, describe bridging monthly indicators to quarterly outcomes.
/// Matching month masks and requiring matured first releases are Econ
/// replay conventions. For the alternative factor model see
/// [`crate::dynamic_factor()`].
///
/// # Examples
///
/// The first print for the June quarter arrives on day 20292. On day
/// 20291 there is no released lag to support a bridge. Moving the cutoff
/// one day admits the print without requiring a historical fit.
///
/// ```
/// use finstack_quant_econ::{Aggregation, BridgeRule, NowcastSpec, Release, nowcast};
///
/// let mut request = NowcastSpec {
///     entity: "macro".into(), targets: vec!["output".into()],
///     first: 8101, last: 8101, period_end: 20269, cutoff: 20291,
///     previous_cutoff: None, window: None, min_history: 4, min_errors: 2,
///     releases: vec![Release {
///         id: "first".into(), entity: "macro".into(), name: "output".into(),
///         period: 8101, period_end: 20269, available: 20292, value: 0.010,
///     }],
///     rules: vec![BridgeRule {
///         target: "output".into(), indicator: "orders".into(),
///         aggregation: Aggregation::Sum, weights: None, growth: false,
///     }],
///     factor: None, monthly: vec![], calendar: vec![],
/// };
/// let pending = nowcast(&request)?;
/// assert_eq!(pending.means, [None]);
/// assert!(pending.rows[0].reason.is_some());
/// assert!(pending.covariance.is_none());
///
/// request.cutoff = 20292;
/// let published = nowcast(&request)?;
/// assert_eq!(published.means, [Some(0.010)]);
/// assert_eq!(published.rows[0].observed_id.as_deref(), Some("first"));
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn nowcast(spec: &NowcastSpec) -> Result<NowcastFit> {
    validate(spec)?;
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
    if work > MAX_BRIDGE_WORK {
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
