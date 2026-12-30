//! Point-in-time portfolio membership, characteristics and realized outcomes.
//!
//! Each decision uses its own information cutoff for predictors and membership. Outcomes
//! use a common scoring cutoff. A late release can complete a return path without rewriting
//! the original decision.

use crate::{check_names, check_workspace};
use finstack_quant_core::{Error, Result, math::growth};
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
    /// One nonblank name per characteristic column, unique after trimming. Supply at least one
    /// and reserve `intercept` for regression use.
    pub names: Vec<String>,
    /// Number of consecutive investment periods per holding window, at least one.
    pub horizon: usize,
    /// Nonempty list of distinct waiting periods before entry. Use `[0]` for immediate entry.
    /// Delay `d` starts with the return ending at decision period plus `d + 1`.
    pub delays: Vec<usize>,
    /// Inclusive scoring period. Later realizations and revisions remain hidden.
    pub as_of: i32,
    /// At least one decision snapshot. For each entity and decision period, use distinct
    /// availability periods for revisions. The last snapshot visible at the decision determines
    /// membership and all predictor cells.
    pub signals: Vec<SignalRelease>,
    /// Realized one-period returns keyed by entity, period and publication date. Each key must
    /// be unique. The latest vintage visible at `as_of` replaces earlier values even if
    /// missing.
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
    /// Reason for a missing outcome. Optional for caller-prepared panels and required to be
    /// absent when an outcome is supplied.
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
    /// Nonblank predictor labels in row-value order, unique after trimming. Provide at least
    /// one and exclude the reserved name `intercept`.
    pub names: Vec<String>,
    /// Common positive number of consecutive periods held after entry. This sets the minimum
    /// lag coverage required by the direct studies.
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
    crate::check_work(n.saturating_mul(horizon), "Forward return")?;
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
    let mut window = Vec::with_capacity(horizon);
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
        window.push(x);
        if x.total_cmp(&-1.0).is_eq() {
            return Ok((Some(-1.0), None));
        }
    }
    let value = growth::compound_total(&window)?
        .ok_or_else(|| Error::Internal("Empty holding window after matured horizon".into()))?;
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
/// * `spec` - [`crate::ForwardSpec`] combines named characteristic snapshots and simple
///   decimal returns on one integer period grid. Distinguish revisions by availability
///   period. Each decision uses the last snapshot observable then, while `as_of` limits the
///   return vintages used to score it. Supply at least one waiting delay and a positive
///   common horizon. A delay of zero starts with the next period’s return.
///
/// # Returns
///
/// A panel ordered by decision period, entity and the supplied delay order. Only excluded
/// snapshots enter the exclusions list. Selected members with immature or incomplete
/// outcomes remain in the panel with a reason.
///
/// # Errors
///
/// Rejects ambiguous releases, invalid shapes, dates, returns, names, inconsistent
/// holding windows, excessive work or memory and unrepresentable compounding.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{
///     FamaMacBethSpec, ForwardSpec, ReturnRelease, SignalRelease, SignalSpec,
///     fama_macbeth, forward_returns, signal_study,
/// };
///
/// // At period 11, only immediate entry from decision 10 has matured.
/// let mut signals = Vec::new();
/// let mut returns = Vec::new();
/// for (id, score, realized) in [("A", 1., -0.03), ("B", 2., 0.02), ("C", 3., 0.01)] {
///     signals.push(SignalRelease {
///         entity: id.into(), period: 10, available: 10, member: true, values: vec![Some(score)],
///     });
///     returns.push(ReturnRelease {
///         entity: id.into(), period: 11, available: 11, value: Some(realized),
///     });
/// }
/// // A revision published after the decision cannot change the sort or regression.
/// signals.push(SignalRelease {
///     entity: "A".into(), period: 10, available: 11, member: true, values: vec![Some(4.)],
/// });
/// let panel = forward_returns(&ForwardSpec {
///     names: vec!["value".into()], horizon: 1, delays: vec![0, 1], as_of: 11, signals, returns,
/// })?;
/// assert_eq!(panel.exclusions.len(), 1);
/// assert_eq!(panel.rows[0].values, vec![Some(1.)]);
///
/// let study = signal_study(&panel, &SignalSpec {
///     signal: "value".into(), quantiles: 2, bandwidth: 0, level: 0.95,
/// })?;
/// assert_eq!(study.delays[0].ic.n_dates, 1);
/// assert!(study.delays[0].ic.p_value.is_none()); // One date cannot support inference.
/// assert_eq!(study.delays[1].dates[0].matched, 0);
///
/// let fit = fama_macbeth(&panel, &FamaMacBethSpec { bandwidth: 0, level: 0.95 })?;
/// assert!(fit.delays[0].dates[0].coefficients.is_some());
/// assert!(fit.delays[1].dates[0].unavailable.is_some());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Fama and French (1992). [The Cross-Section of Expected Stock
///   Returns](https://doi.org/10.1111/j.1540-6261.1992.tb04398.x). Relating available
///   characteristics to subsequent returns motivates the timing convention. The release and
///   delay rules here are explicit inputs.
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
