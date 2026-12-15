//! Point-in-time portfolio membership, characteristics and realized outcomes.

use crate::{check_names, check_workspace};
use finstack_quant_core::{Error, Result, math::summation::NeumaierAccumulator};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

fn default_member() -> bool {
    true
}

/// Characteristic snapshot and universe membership for one investment decision.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SignalRelease {
    /// Security identifier, matched exactly to realized returns.
    pub entity: String,
    /// Decision period t, on the common consecutive integer grid.
    pub period: i32,
    /// First observable period. A release after t cannot revise the historical decision.
    pub available: i32,
    /// Membership at this release, defaulting to true.
    #[serde(default = "default_member")]
    pub member: bool,
    /// One finite value or explicit missing observation per characteristic in declared order.
    pub values: Vec<Option<f64>>,
}

/// Realized total return over a single period, including any distributions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReturnRelease {
    /// Security identifier, matched exactly to the investment universe.
    pub entity: String,
    /// Period ending the return interval, on the decision grid.
    pub period: i32,
    /// First observable period, at or after the end of the return interval.
    pub available: i32,
    /// Simple decimal return of at least −1, or an explicit missing value.
    pub value: Option<f64>,
}

/// Decision snapshots and realized paths for a common holding period.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForwardSpec {
    /// Unique nonempty characteristic names in signal column order.
    pub names: Vec<String>,
    /// Number of consecutive investment periods per holding window, at least one.
    pub horizon: usize,
    /// Distinct nonnegative waiting periods before entry. Use `[0]` for immediate entry.
    pub delays: Vec<usize>,
    /// Inclusive scoring period. Later realizations and revisions remain hidden.
    pub as_of: i32,
    /// Decision snapshots, possibly including multiple vintages at different availability dates.
    pub signals: Vec<SignalRelease>,
    /// One-period realized returns with publication dates.
    pub returns: Vec<ReturnRelease>,
}

/// A characteristic vector fixed at the decision, paired with a later outcome.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForwardRow {
    /// Universe member at the decision, including any subsequent delisting.
    pub entity: String,
    /// Decision period, the date used for inference.
    pub period: i32,
    /// Waiting periods between the decision and start of the holding window.
    pub delay: usize,
    /// Decision-time characteristic values in panel column order, including missing cells.
    pub values: Vec<Option<f64>>,
    /// Compounded decimal return over the holding window, absent when not fully observed.
    pub outcome: Option<f64>,
    /// Reason for a missing outcome, optional for caller-prepared panels.
    pub unavailable: Option<String>,
}

/// A decision snapshot excluded before forming forward returns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SignalExclusion {
    /// Index in the original signal release list.
    pub source_row: usize,
    /// Reason for exclusion from the decision universe.
    pub reason: String,
}

/// Prepared observations shared by signal research and Fama–MacBeth regressions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForwardReturns {
    /// Labels for predictors, excluding the regression intercept.
    pub names: Vec<String>,
    /// Number of periods held for every observation.
    pub horizon: usize,
    /// One row per entity, decision and delay. Retain rows with missing outcomes.
    pub rows: Vec<ForwardRow>,
    /// Excluded decision releases. Defaults to empty for caller-prepared panels.
    #[serde(default)]
    pub exclusions: Vec<SignalExclusion>,
}

fn valid_values(values: &[Option<f64>], width: usize) -> bool {
    values.len() == width && values.iter().flatten().all(|x| x.is_finite())
}

fn valid_return(value: Option<f64>) -> bool {
    value.is_none_or(|x| x.is_finite() && x >= -1.0)
}

pub(crate) fn end_period(period: i32, delay: usize, horizon: usize) -> Result<i32> {
    let end = period as i128 + delay as i128 + horizon as i128;
    i32::try_from(end)
        .map_err(|_| Error::Validation("Holding window exceeds the period grid".into()))
}

impl ForwardReturns {
    pub(super) fn validate(&self, bandwidth: usize) -> Result<()> {
        check_names(&self.names, true)?;
        if self.names.is_empty() || self.horizon == 0 || bandwidth < self.horizon - 1 {
            return Err(Error::Validation(
                "Research panels require named signals, a positive horizon and bandwidth at least horizon minus one".into(),
            ));
        }
        for row in &self.rows {
            end_period(row.period, row.delay, self.horizon)?;
            if row.entity.trim().is_empty()
                || !valid_values(&row.values, self.names.len())
                || !valid_return(row.outcome)
                || (row.outcome.is_some() && row.unavailable.is_some())
            {
                return Err(Error::Validation(
                    "Invalid entity, predictor row or forward return".into(),
                ));
            }
        }
        Ok(())
    }
}

fn validate(
    names: &[String],
    signals: &[SignalRelease],
    returns: &[ReturnRelease],
    delays: &[usize],
    horizon: usize,
) -> Result<()> {
    check_names(names, true)?;
    if names.is_empty()
        || signals.is_empty()
        || horizon == 0
        || delays.is_empty()
        || delays.iter().collect::<BTreeSet<_>>().len() != delays.len()
    {
        return Err(Error::Validation(
            "Provide signals with named columns, a positive horizon and distinct delays".into(),
        ));
    }
    let n = signals.len().saturating_mul(delays.len());
    if n.saturating_mul(horizon) > 1_000_000_000 {
        return Err(Error::Validation(
            "Forward return work limit exceeded".into(),
        ));
    }
    let label_bytes = signals
        .iter()
        .fold(0usize, |n, s| n.saturating_add(s.entity.len()));
    check_workspace(
        n.saturating_mul(32 + names.len() * 2)
            .saturating_add(label_bytes.saturating_mul(delays.len()).div_ceil(8))
            .saturating_add(returns.len().saturating_mul(16)),
    )?;
    for s in signals {
        if s.entity.trim().is_empty() || !valid_values(&s.values, names.len()) {
            return Err(Error::Validation(
                "Invalid decision entity or signal values".into(),
            ));
        }
    }
    for r in returns {
        if r.entity.trim().is_empty() || !valid_return(r.value) || r.available < r.period {
            return Err(Error::Validation(
                "Returns must be finite decimals of at least −1 and published no earlier than period end".into(),
            ));
        }
    }
    Ok(())
}

pub(crate) type History<'a> = BTreeMap<(&'a str, i32), &'a ReturnRelease>;

fn history(returns: &[ReturnRelease], as_of: i32) -> Result<History<'_>> {
    let mut seen = BTreeSet::new();
    let mut selected = History::new();
    for release in returns {
        let key = (release.entity.as_str(), release.period);
        if !seen.insert((key, release.available)) {
            return Err(Error::Validation("Duplicate return vintage".into()));
        }
        if release.available <= as_of
            && selected
                .get(&key)
                .is_none_or(|r| r.available < release.available)
        {
            selected.insert(key, release);
        }
    }
    Ok(selected)
}

pub(crate) fn holding_return(
    history: &History<'_>,
    entity: &str,
    period: i32,
    delay: usize,
    horizon: usize,
    as_of: i32,
    cash_after: Option<(i32, &str)>,
) -> Result<(Option<f64>, Option<String>)> {
    let end = end_period(period, delay, horizon)?;
    if end > as_of {
        return Ok((None, Some("Holding period has not matured".into())));
    }
    let mut logs = NeumaierAccumulator::new();
    let start = end_period(period, delay, 1)?;
    if cash_after.is_some_and(|(exit, _)| exit < start) {
        return Ok((None, Some("Security exited before entry".into())));
    }
    for t in start..=end {
        let source = match cash_after {
            Some((exit, cash)) if t > exit => cash,
            _ => entity,
        };
        let Some(x) = history.get(&(source, t)).and_then(|r| r.value) else {
            let label = match cash_after {
                Some((exit, _)) if t == exit => "Terminal return",
                Some((exit, _)) if t > exit => "Cash return",
                _ => "Return",
            };
            return Ok((
                None,
                Some(format!("{label} missing or unreleased at period {t}")),
            ));
        };
        if x == -1.0 {
            return Ok((Some(-1.0), None));
        }
        logs.add(x.ln_1p())?;
    }
    let value = logs.get_total()?.exp_m1();
    if !value.is_finite() {
        return Err(Error::Internal(
            "Compounded forward return overflowed".into(),
        ));
    }
    Ok((Some(value), None))
}

// Freeze membership once, before any holding-window outcome is observed.
pub(crate) fn prepare<'a>(
    names: &[String],
    signals: &[SignalRelease],
    returns: &'a [ReturnRelease],
    delays: &[usize],
    as_of: i32,
    horizon: usize,
) -> Result<(ForwardReturns, History<'a>)> {
    validate(names, signals, returns, delays, horizon)?;
    let history = history(returns, as_of)?;
    let mut order: Vec<_> = (0..signals.len()).collect();
    order.sort_unstable_by_key(|&i| {
        let s = &signals[i];
        (s.period, s.entity.as_str(), s.available)
    });
    let mut rows = Vec::new();
    let mut exclusions = Vec::new();
    for group in order.chunk_by(|&i, &j| {
        let (a, b) = (&signals[i], &signals[j]);
        a.entity == b.entity && a.period == b.period
    }) {
        let mut selected = false;
        let mut previous = None;
        for &i in group.iter().rev() {
            let s = &signals[i];
            if previous == Some(s.available) {
                return Err(Error::Validation("Duplicate signal vintage".into()));
            }
            previous = Some(s.available);
            let reason = if s.period > as_of {
                "Future decision"
            } else if s.available > s.period {
                "Unavailable at decision"
            } else if selected {
                "Superseded signal"
            } else {
                selected = true;
                if s.member {
                    for &delay in delays {
                        rows.push(ForwardRow {
                            entity: s.entity.clone(),
                            period: s.period,
                            delay,
                            values: s.values.clone(),
                            outcome: None,
                            unavailable: None,
                        });
                    }
                    continue;
                }
                "Outside decision universe"
            };
            exclusions.push(SignalExclusion {
                source_row: i,
                reason: reason.into(),
            });
        }
    }
    exclusions.sort_unstable_by_key(|e| e.source_row);
    Ok((
        ForwardReturns {
            names: names.to_vec(),
            horizon,
            rows,
            exclusions,
        },
        history,
    ))
}

/// Freeze each decision universe and compound simple returns over exact forward windows.
///
/// For decision t, delay d and horizon h, compound t+d+1 through t+d+h.
/// A total loss exhausts the position. Never carry a missing return forward.
/// Select the last signal snapshot visible at t and the last return vintage
/// visible at the scoring cutoff. Revisions replace all cells including nulls.
///
/// # Arguments
///
/// * `spec` - Security snapshots, realized decimal returns and evaluation periods
///   on a common equally spaced integer grid. Supply one membership decision per
///   entity and period, with distinct availability periods for revisions.
///
/// # Errors
///
/// Rejects ambiguous releases, invalid shapes, dates, returns, names, inconsistent
/// holding windows, excessive work or memory and unrepresentable compounding.
pub fn forward_returns(spec: &ForwardSpec) -> Result<ForwardReturns> {
    let (mut panel, history) = prepare(
        &spec.names,
        &spec.signals,
        &spec.returns,
        &spec.delays,
        spec.as_of,
        spec.horizon,
    )?;
    for row in &mut panel.rows {
        (row.outcome, row.unavailable) = holding_return(
            &history,
            &row.entity,
            row.period,
            row.delay,
            spec.horizon,
            spec.as_of,
            None,
        )?;
    }
    Ok(panel)
}
