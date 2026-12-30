//! Horizon-specific accuracy under independent censoring, following
//! van Geloven et al. (2022), <https://doi.org/10.1136/bmj-2021-069249>.
//!
//! Freeze predictions at each origin but score only mature, released
//! follow-up. Exits at a close precede censoring at that close. The
//! jackknife removes every facility and origin of one issuer at a time.

use super::{ExitCause, RiskPopulation, check_entity, invalid};
use crate::{check_workspace, checks::map_core_numeric};
use finstack_quant_core::{
    Result,
    math::{
        elementary,
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One frozen prediction and first-exit follow-up through a common horizon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SurvivalForecast {
    /// Borrower key for ownership and uncertainty clustering.
    pub issuer: String,
    /// Required loan key within issuer for facilities, absent for borrowers.
    pub facility: Option<String>,
    /// Calendar quarter ordinal at whose close the forecast was frozen.
    pub origin: i32,
    /// Latest quarter of training information, at or before origin.
    pub trained_through: i32,
    /// Predicted cumulative probability of the specified cause by the horizon, from zero to one inclusive.
    pub probability: f64,
    /// Completed quarters after origin up to first exit, censoring or horizon.
    pub observed: u32,
    /// First exit after at least one observed quarter. Borrowers admit only
    /// `Default`. Null before the horizon indicates right censoring.
    pub event: Option<ExitCause>,
    /// First quarter when follow-up was known, at or after `origin + observed`.
    /// An early exit may be known before the forecast window matures.
    pub available: i32,
}

/// Score a fixed-horizon cumulative incidence forecast using mature cohorts.
///
/// Only rows satisfying both `origin + horizon <= as_of` and
/// `available <= as_of` enter the scores. The same borrower or facility
/// may appear at multiple origins. Within the mature sample all reported
/// first exits for that entity must agree in calendar quarter and cause.
/// An event-free record must end before any known exit for that entity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EvaluateSurvivalSpec {
    /// Common risk population of all predictions.
    pub population: RiskPopulation,
    /// Target exit, necessarily `Default` for borrowers. Competing first
    /// exits count as controls in facility forecasts.
    pub cause: ExitCause,
    /// Positive number of quarters in every forecast window.
    pub horizon: u32,
    /// Inclusive quarter ordinal through which results may be observed.
    pub as_of: i32,
    /// One record per risk entity and origin. Keep censored records.
    pub rows: Vec<SurvivalForecast>,
}

/// Inverse-probability-of-censoring weighted evaluation and issuer uncertainty.
///
/// The forecast mean uses all mature records, including censored ones.
/// The outcome scores require censoring support through the horizon.
/// Missing scores and jackknife estimates carry explanations in `warnings`.
/// A missing standard error does not invalidate the corresponding point estimate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EvaluateSurvivalFit {
    /// Number of mature and available records, including censored records.
    pub count: usize,
    /// Number awaiting horizon maturity or release.
    pub pending: usize,
    /// Number right censored before the horizon in the mature sample.
    pub censored: usize,
    /// Distinct issuer clusters among the evaluated records.
    pub issuers: usize,
    /// Mean forecast probability across mature records, absent when `count` is zero.
    pub expected: Option<f64>,
    /// Target cumulative incidence, absent without mature records or follow-up support.
    pub observed: Option<f64>,
    /// Mean squared probability error adjusted for censoring, absent when `observed` is absent.
    pub brier: Option<f64>,
    /// Weighted concordance, with half credit for ties. Requires supported
    /// follow-up, target exits and controls. Otherwise absent.
    pub auc: Option<f64>,
    /// Delete-issuer jackknife standard error of cumulative incidence.
    /// Withheld alongside `auc_se` when the full-sample or any delete-issuer
    /// replicate lacks a defined AUC (missing target exits or controls).
    pub observed_se: Option<f64>,
    /// Delete-issuer jackknife standard error of the Brier score. Can remain
    /// available without both outcome classes, unlike `auc_se`.
    pub brier_se: Option<f64>,
    /// Delete-issuer jackknife standard error of concordance, absent if any
    /// deletion loses a class or jackknife variation is zero.
    pub auc_se: Option<f64>,
    /// Reasons that particular scores or sampling uncertainties could not be resolved.
    pub warnings: Vec<String>,
}

#[derive(Default)]
struct AtTime {
    exits: usize,
    censored: usize,
    weight: f64,
}

struct Score {
    observed: f64,
    brier: f64,
    auc: Option<f64>,
}

// Complete follow-up has unit weights for every deletion. Count twice
// the concordant pairs to keep half-credit ties exact at all supported sizes.
#[derive(Default)]
struct Totals {
    positive: usize,
    negative: usize,
    twice: u64,
    loss: NeumaierAccumulator,
}

impl Totals {
    fn without(&self, omitted: &Self) -> Result<Score> {
        let positive = (self.positive - omitted.positive) as f64;
        let negative = (self.negative - omitted.negative) as f64;
        let n = positive + negative;
        let mut loss = self.loss;
        loss.add(-omitted.loss.get_total()?)?;
        Ok(Score {
            observed: positive / n,
            brier: loss.get_total()? / n,
            auc: (positive > 0. && negative > 0.)
                .then(|| (self.twice - omitted.twice) as f64 / (2. * positive * negative)),
        })
    }
}

#[derive(Default)]
struct Cluster {
    totals: Totals,
    last_control: Option<f64>,
    tied_controls: usize,
}

// Each pair touches the control's issuer. Also charge the case's issuer
// when different. A mixed-outcome issuer thus loses each internal pair once.
fn complete_scores(
    cause: ExitCause,
    rows: &[&SurvivalForecast],
) -> Result<(Score, Option<Vec<Score>>)> {
    let cases = rows.iter().filter(|r| r.event == Some(cause)).count();
    let mut total = Totals::default();
    let mut groups = BTreeMap::<&str, Cluster>::new();
    for tied in rows.chunk_by(|a, b| {
        a.probability.partial_cmp(&b.probability) == Some(std::cmp::Ordering::Equal)
    }) {
        // Controls precede cases in each sorted tie block.
        let controls = tied.partition_point(|r| r.event != Some(cause));
        let events = tied.len() - controls;
        let control_credit = (2 * (cases - total.positive) - events) as u64;
        let case_credit = (2 * total.negative + controls) as u64;
        for row in tied {
            let group = groups.entry(&row.issuer).or_default();
            let p = row.probability;
            let case = row.event == Some(cause);
            let loss = elementary::powi(p - f64::from(case), 2);
            total.loss.add(loss)?;
            group.totals.loss.add(loss)?;
            if case {
                let same_ties = if group.last_control == Some(p) {
                    group.tied_controls
                } else {
                    0
                };
                let internal = 2 * group.totals.negative - same_ties;
                group.totals.twice += case_credit - internal as u64;
                group.totals.positive += 1;
                total.twice += case_credit;
                total.positive += 1;
            } else {
                if group.last_control != Some(p) {
                    group.last_control = Some(p);
                    group.tied_controls = 0;
                }
                group.tied_controls += 1;
                group.totals.twice += control_credit;
                group.totals.negative += 1;
                total.negative += 1;
            }
        }
    }
    let scores = (groups.len() > 1)
        .then(|| {
            groups
                .values()
                .map(|g| total.without(&g.totals))
                .collect::<Result<Vec<_>>>()
        })
        .transpose()?;
    Ok((total.without(&Totals::default())?, scores))
}

fn build_censoring_weights<'a>(
    horizon: u32,
    records: impl Iterator<Item = &'a SurvivalForecast>,
) -> Option<(usize, BTreeMap<u32, AtTime>)> {
    let mut at_time = BTreeMap::<u32, AtTime>::new();
    let mut n = 0;
    for r in records {
        n += 1;
        let at = at_time.entry(r.observed).or_default();
        if r.event.is_some() {
            at.exits += 1;
        } else if r.observed < horizon {
            at.censored += 1;
        }
    }
    if n == 0 {
        return None;
    }
    let mut risk = n;
    let mut weight = 1.;
    for at in at_time.values_mut() {
        at.weight = weight;
        risk -= at.exits;
        if at.censored > 0 {
            if at.censored == risk {
                return None;
            }
            weight *= risk as f64 / (risk - at.censored) as f64;
            risk -= at.censored;
        }
    }
    Some((n, at_time))
}

struct WeightedAccumulators {
    positive: NeumaierAccumulator,
    negative: NeumaierAccumulator,
    brier: NeumaierAccumulator,
    concordant: NeumaierAccumulator,
    equal_negative: NeumaierAccumulator,
    previous: Option<f64>,
}

impl WeightedAccumulators {
    fn new() -> Self {
        Self {
            positive: NeumaierAccumulator::new(),
            negative: NeumaierAccumulator::new(),
            brier: NeumaierAccumulator::new(),
            concordant: NeumaierAccumulator::new(),
            equal_negative: NeumaierAccumulator::new(),
            previous: None,
        }
    }

    fn flush_ties(&mut self) -> Option<()> {
        self.negative
            .add(self.equal_negative.get_total().ok()?)
            .ok()?;
        self.equal_negative = NeumaierAccumulator::new();
        Some(())
    }

    fn observe(&mut self, row: &SurvivalForecast, cause: ExitCause, weight: f64) -> Option<()> {
        let p = row.probability;
        if self.previous != Some(p) {
            self.flush_ties()?;
            self.previous = Some(p);
        }
        if row.event == Some(cause) {
            self.positive.add(weight).ok()?;
            self.brier.add(weight * elementary::powi(1. - p, 2)).ok()?;
            self.concordant
                .add(
                    weight
                        * (self.negative.get_total().ok()?
                            + 0.5 * self.equal_negative.get_total().ok()?),
                )
                .ok()?;
        } else {
            self.equal_negative.add(weight).ok()?;
            self.brier.add(weight * p * p).ok()?;
        }
        Some(())
    }

    fn finalize(mut self, n: usize) -> Option<Score> {
        self.flush_ties()?;
        let positive = self.positive.get_total().ok()?;
        let negative = self.negative.get_total().ok()?;
        let brier = self.brier.get_total().ok()?;
        let concordant = self.concordant.get_total().ok()?;
        let auc = (positive > 0. && negative > 0.).then(|| concordant / (positive * negative));
        Some(Score {
            observed: positive / n as f64,
            brier: brier / n as f64,
            auc,
        })
    }
}

// Rows arrive sorted by probability. Exit ascertainment precedes censoring
// at the same close. Inverse survival of censoring thus changes *after*
// scoring exits, using the risk set that remained at that close.
fn score(
    spec: &EvaluateSurvivalSpec,
    rows: &[&SurvivalForecast],
    omit: Option<&str>,
) -> Option<Score> {
    let records = rows
        .iter()
        .copied()
        .filter(|r| Some(r.issuer.as_str()) != omit);
    let (n, at_time) = build_censoring_weights(spec.horizon, records.clone())?;
    let mut totals = WeightedAccumulators::new();
    for row in records {
        if row.event.is_none() && row.observed < spec.horizon {
            continue;
        }
        totals.observe(row, spec.cause, at_time[&row.observed].weight)?;
    }
    totals.finalize(n)
}

fn jackknife(scores: &[Score], metric: impl Fn(&Score) -> Option<f64>) -> Option<f64> {
    let count = scores.len() as f64;
    let values = scores.iter().map(metric).collect::<Option<Vec<_>>>()?;
    let avg = neumaier_sum(values.iter().copied()).ok()? / count;
    // Repeating a non-dyadic value can move the computed mean by a few
    // ulps. Such roundoff is not evidence of cross-issuer variation.
    let resolution = 8. * count * f64::EPSILON * avg.abs();
    if values.iter().all(|v| (v - avg).abs() <= resolution) {
        return None;
    }
    let ssd = neumaier_sum(values.iter().map(|v| elementary::powi(v - avg, 2))).ok()?;
    let se = ((count - 1.) / count * ssd).sqrt();
    (se > 0. && se.is_finite()).then_some(se)
}

/// Evaluate censored cumulative incidence predictions with issuer-clustered uncertainty.
///
/// Assumes independent censoring within the supplied cohort. Re-estimates
/// censoring weights for each issuer deleted in the cluster jackknife.
/// Require both `origin + horizon <= as_of` and `available <= as_of` even
/// after an early exit. Score exits before applying censoring at the same
/// quarter close.
/// For censored cohorts the two delete-issuer passes per replicate are
/// limited to one billion total row visits. A larger request retains point
/// estimates and a warning in place of jackknife standard errors.
///
/// # Arguments
///
/// * `spec` - Supply [`crate::EvaluateSurvivalSpec`] with a target first exit,
///   positive common horizon in quarters and inclusive release cutoff. Use default
///   for borrowers. For each unique entity and origin give a frozen cumulative
///   probability in `[0, 1]`, the completed follow-up length and the first exit if
///   observed. Retain early censorings and competing first exits so the censoring
///   weights and controls represent the full mature sample.
///
/// # Returns
///
/// Counts and warning messages remain available even with no mature rows.
/// Without censoring support through the horizon, incidence, Brier and AUC
/// are all absent. AUC additionally needs both cases and controls. See
/// [`crate::EvaluateSurvivalFit`] for delete-issuer uncertainty.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{
///     evaluate_survival, EvaluateSurvivalSpec, ExitCause, RiskPopulation, SurvivalForecast,
/// };
///
/// let mut spec = EvaluateSurvivalSpec {
///     population: RiskPopulation::Borrower,
///     cause: ExitCause::Default, horizon: 4, as_of: 11,
///     rows: vec![SurvivalForecast {
///         issuer: "A".into(), facility: None, origin: 10, trained_through: 10,
///         probability: 0.03, observed: 1, event: Some(ExitCause::Default), available: 11,
///     }],
/// };
/// assert_eq!(evaluate_survival(&spec)?.pending, 1);
/// spec.as_of = 14;
/// let scores = evaluate_survival(&spec)?;
/// assert_eq!(scores.count, 1);
/// assert!(scores.auc.is_none()); // No control borrower.
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid timing, probabilities, population keys, nondefault borrower
/// exits, duplicate decisions and inconsistent first-exit histories across
/// mature origins. Pending records still undergo row-level validation.
///
/// # References
///
/// Van Geloven et al. (2022), [Validation of prediction models in the
/// presence of competing risks: a guide through modern methods](https://doi.org/10.1136/bmj-2021-069249).
/// Here the unit of resampling for uncertainty is the issuer.
pub fn evaluate_survival(spec: &EvaluateSurvivalSpec) -> Result<EvaluateSurvivalFit> {
    if spec.horizon == 0
        || spec.rows.is_empty()
        || (spec.population == RiskPopulation::Borrower && spec.cause != ExitCause::Default)
    {
        return Err(invalid(
            "need forecasts, a positive horizon and a valid target cause",
        ));
    }
    check_workspace(spec.rows.len().saturating_mul(40))?;
    let mut seen = BTreeSet::new();
    let mut exits = BTreeMap::new();
    let mut issuers = BTreeSet::new();
    let mut rows = Vec::new();
    let mut censored = 0;
    for row in &spec.rows {
        check_entity(spec.population, &row.issuer, row.facility.as_deref())?;
        if !seen.insert((&row.issuer, &row.facility, row.origin))
            || !(0.0..=1.0).contains(&row.probability)
            || row.trained_through > row.origin
            || row.observed > spec.horizon
            || (row.observed == 0 && row.event.is_some())
            || row
                .origin
                .checked_add_unsigned(row.observed)
                .is_none_or(|q| q > row.available)
            || (spec.population == RiskPopulation::Borrower
                && row.event.is_some_and(|e| e != ExitCause::Default))
        {
            return Err(invalid(
                "invalid probability, outcome, timing or duplicate survival forecast",
            ));
        }
        let maturity = row
            .origin
            .checked_add_unsigned(spec.horizon)
            .ok_or_else(|| invalid("horizon overflows"))?;
        if maturity <= spec.as_of && row.available <= spec.as_of {
            if let Some(cause) = row.event {
                let end = i64::from(row.origin) + i64::from(row.observed);
                if exits
                    .insert((&row.issuer, &row.facility), (end, cause))
                    .is_some_and(|prior| prior != (end, cause))
                {
                    return Err(invalid("conflicting first exits for one risk entity"));
                }
            }
            issuers.insert(row.issuer.as_str());
            censored += usize::from(row.observed < spec.horizon && row.event.is_none());
            rows.push(row);
        }
    }
    for row in &rows {
        if row.event.is_none()
            && exits
                .get(&(&row.issuer, &row.facility))
                .is_some_and(|(end, _)| i64::from(row.origin) + i64::from(row.observed) >= *end)
        {
            return Err(invalid("follow-up extends through a known first exit"));
        }
    }
    drop(seen);
    drop(exits);
    // Controls precede cases at ties, so half of the completed tied control
    // mass is credited to each positive.
    rows.sort_by(|a, b| {
        (a.probability + 0.)
            .total_cmp(&(b.probability + 0.))
            .then_with(|| (a.event == Some(spec.cause)).cmp(&(b.event == Some(spec.cause))))
    });
    let count = rows.len();
    let mut fit = EvaluateSurvivalFit {
        count,
        pending: spec.rows.len() - count,
        censored,
        issuers: issuers.len(),
        expected: (count > 0)
            .then(|| neumaier_sum(rows.iter().map(|r| r.probability)).map(|s| s / count as f64))
            .transpose()
            .map_err(|err| map_core_numeric("Expected survival probability sum overflowed", err))?,
        observed: None,
        brier: None,
        auc: None,
        observed_se: None,
        brier_se: None,
        auc_se: None,
        warnings: vec![],
    };
    // Group buffers and the temporary censoring map are bounded by row
    // count. Charge deletion storage separately so points remain available.
    let mut omitted_for_cost = false;
    let (full, scores) = if censored == 0 && count > 0 {
        complete_scores(spec.cause, &rows)?
    } else {
        let Some(full) = score(spec, &rows, None) else {
            fit.warnings
                .push("No mature records or no follow-up support through the horizon".into());
            return Ok(fit);
        };
        let visits = count.saturating_mul(issuers.len()).saturating_mul(2);
        let elements = count
            .saturating_mul(40)
            .saturating_add(issuers.len().saturating_mul(10));
        let scores = if visits > crate::checks::MAX_WORK || check_workspace(elements).is_err() {
            omitted_for_cost = true;
            None
        } else {
            issuers
                .iter()
                .map(|id| score(spec, &rows, Some(id)))
                .collect::<Option<Vec<_>>>()
        };
        (full, scores)
    };
    fit.observed = Some(full.observed);
    fit.brier = Some(full.brier);
    fit.auc = full.auc;
    if fit.auc.is_none() {
        fit.warnings
            .push("AUC requires both target exits and controls".into());
    }
    if let Some(scores) = scores {
        if full.auc.is_some() && scores.iter().all(|s| s.auc.is_some()) {
            fit.observed_se = jackknife(&scores, |s| Some(s.observed));
            fit.auc_se = jackknife(&scores, |s| s.auc);
        }
        fit.brier_se = jackknife(&scores, |s| Some(s.brier));
    }
    if omitted_for_cost {
        fit.warnings
            .push("Censored issuer jackknife exceeds the work or memory limit".into());
    } else if fit.observed_se.is_none() || fit.auc_se.is_none() || fit.brier_se.is_none() {
        fit.warnings.push("Absent standard errors have unsupported issuer deletions, missing classes or zero jackknife variation".into());
    }
    Ok(fit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::credit::evaluate_survival_example;

    fn compare(a: Option<f64>, b: Option<f64>) {
        assert!(
            match (a, b) {
                (Some(x), Some(y)) => (x - y).abs() < 1e-12,
                (None, None) => true,
                _ => false,
            },
            "{a:?} vs {b:?}"
        );
    }

    #[test]
    fn complete_resampling_agrees_with_individual_issuer_deletion() -> Result<()> {
        for borrowers in [1, 2, 3, 11] {
            for target in [
                ExitCause::Default,
                ExitCause::Refinancing,
                ExitCause::Maturity,
            ] {
                let mut spec = evaluate_survival_example();
                spec.cause = target;
                let base = spec.rows[0].clone();
                spec.rows = (0..borrowers * 7)
                    .map(|i| SurvivalForecast {
                        issuer: format!("issuer-{}", i % borrowers),
                        facility: Some(format!("loan-{i}")),
                        event: match i % 5 {
                            0 => Some(ExitCause::Default),
                            1 => Some(ExitCause::Prepayment),
                            2 if i == 2 => Some(ExitCause::Refinancing),
                            _ => None,
                        },
                        observed: 2,
                        available: 12,
                        probability: [0.2, 0.8, 0.2, 0.5, 0.1, 0.7][i % 6],
                        ..base.clone()
                    })
                    .collect();
                let mut rows: Vec<_> = spec.rows.iter().collect();
                rows.sort_by(|a, b| {
                    a.probability
                        .total_cmp(&b.probability)
                        .then_with(|| (a.event == Some(target)).cmp(&(b.event == Some(target))))
                });
                let (full, exact) = complete_scores(target, &rows)?;
                let literal = score(&spec, &rows, None).unwrap();
                compare(Some(full.observed), Some(literal.observed));
                compare(Some(full.brier), Some(literal.brier));
                compare(full.auc, literal.auc);
                let fit = evaluate_survival(&spec)?;
                if borrowers == 1 {
                    assert!(exact.is_none() && fit.brier_se.is_none());
                    continue;
                }
                let keys: BTreeSet<_> = rows.iter().map(|r| &r.issuer).collect();
                let brute: Vec<_> = keys
                    .iter()
                    .map(|id| score(&spec, &rows, Some(id)).unwrap())
                    .collect();
                for (fast, slow) in exact.unwrap().iter().zip(&brute) {
                    compare(Some(fast.observed), Some(slow.observed));
                    compare(Some(fast.brier), Some(slow.brier));
                    compare(fast.auc, slow.auc);
                }
                compare(fit.brier_se, jackknife(&brute, |s| Some(s.brier)));
                compare(fit.auc_se, jackknife(&brute, |s| s.auc));
                let supported = brute.iter().all(|s| s.auc.is_some());
                compare(
                    fit.observed_se,
                    if supported {
                        jackknife(&brute, |s| Some(s.observed))
                    } else {
                        None
                    },
                );
            }
        }
        Ok(())
    }
}
