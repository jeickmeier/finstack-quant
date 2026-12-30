//! Quarterly first-exit histories, empirical age curves and scenario paths.
//!
//! Calendar quarters determine which outcomes are available. Age aligns
//! risk sets across vintages. Predictions index steps from one, even for
//! a facility that enters the projected path partway through its life.

use super::hazards;
use crate::check_workspace;
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Maximum number of mutually exclusive exit causes supported in one survival model.
pub(crate) const MAX_CAUSES: usize = 4;

/// Risk set. Never pool issuer and loan records in one sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RiskPopulation {
    /// One history per borrower, followed across refinancings. Only default ends exposure.
    Borrower,
    /// Separate spells for each loan of a borrower.
    Facility,
}

/// Mutually exclusive first exit from the risk set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExitCause {
    /// Default of the entity at risk.
    Default,
    /// Scheduled loan payoff at the contractual term, applicable only to facilities.
    Maturity,
    /// Facility repaid before maturity without a replacement loan.
    Prepayment,
    /// Replacement of the loan by other funding.
    Refinancing,
}

/// One resolved quarter of exposure, with the information available at its start.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SurvivalQuarter {
    /// Integer calendar quarter ordinal, increasing by one per quarter.
    pub period: i32,
    /// First calendar quarter when the outcome was known, at or after period.
    pub available: i32,
    /// Last release quarter of the predictors, strictly before period.
    pub known: i32,
    /// Finite predictor levels in model order. Empty for baseline curves.
    pub x: Vec<f64>,
    /// Exit at quarter end. Null denotes survival through this quarter.
    pub event: Option<ExitCause>,
}

/// One contiguous spell observed until its first exit or last completed quarter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SurvivalHistory {
    /// Nonblank issuer identifier, shared across that issuer's loans.
    pub issuer: String,
    /// Required loan identifier within issuer for facility records, absent for borrowers.
    pub facility: Option<String>,
    /// One-based age in quarters at the first observed risk interval. Allows delayed entry.
    pub entry: u32,
    /// Consecutive intervals, oldest first. A final non-exit is right censored at the close.
    pub quarters: Vec<SurvivalQuarter>,
}

/// Histories to reconstruct at one cutoff for a Kaplan–Meier or competing-exit curve.
///
/// Each spell contributes its consecutive prefix of outcomes released by
/// `as_of`. The first unresolved outcome stops the prefix even if a later
/// quarter is already available. A retained prefix ending without an exit
/// is right censored at its final close. Use [`crate::survival()`] for
/// empirical curves or [`crate::competing_risks()`] to fit predictor effects.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SurvivalSpec {
    /// Unit at risk for all histories.
    pub population: RiskPopulation,
    /// Unique cause labels in output order. Borrowers admit default only.
    pub causes: Vec<ExitCause>,
    /// Inclusive calendar quarter when training outcomes must already be known.
    pub as_of: i32,
    /// One record per entity at risk, including censored entities.
    pub histories: Vec<SurvivalHistory>,
}

/// Conditional and cumulative probabilities at one quarter close.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SurvivalPoint {
    /// One-based age in the historical curve or forward step in a projection.
    pub quarter: u32,
    /// Cause-specific conditional exit probabilities given survival to this quarter.
    pub hazards: Vec<f64>,
    /// Cumulative probability of each first exit, in the same cause order.
    pub incidence: Vec<f64>,
    /// Probability of remaining at risk through this quarter, as a fraction.
    pub survival: f64,
}

/// Aalen–Johansen cumulative incidence and Kaplan–Meier all-exit survival by age.
///
/// Read `at_risk`, `censored` and `curve` in parallel. Each point's age
/// identifies the risk interval, which may begin after age one with delayed
/// entry. `pending` counts histories whose first interval is still unreleased.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SurvivalFit {
    /// Population of the observed risk sets.
    pub population: RiskPopulation,
    /// Cause order used throughout the result.
    pub causes: Vec<ExitCause>,
    /// Inclusive calendar quarter cutoff for released historical outcomes.
    pub as_of: i32,
    /// Number of histories whose first interval is still unreleased at the cutoff.
    pub pending: usize,
    /// Counts immediately before each quarter's exits.
    pub at_risk: Vec<usize>,
    /// Right censorings at the close, after exits.
    pub censored: Vec<usize>,
    /// Probabilities conditional on survival to the earliest observed age.
    pub curve: Vec<SurvivalPoint>,
}

pub(super) fn invalid(message: &str) -> Error {
    Error::Validation(format!("survival: {message}"))
}

pub(super) fn check_entity(
    population: RiskPopulation,
    issuer: &str,
    facility: Option<&str>,
) -> Result<()> {
    if issuer.trim().is_empty()
        || facility.is_some_and(|id| id.trim().is_empty())
        || (population == RiskPopulation::Facility) != facility.is_some()
    {
        return Err(invalid(
            "a facility identifier is required only for loan records, and all identifiers must be nonblank",
        ));
    }
    Ok(())
}

pub(super) fn check_causes(population: RiskPopulation, causes: &[ExitCause]) -> Result<()> {
    if causes.is_empty()
        || causes.len() > MAX_CAUSES
        || causes
            .iter()
            .enumerate()
            .any(|(i, cause)| causes[..i].contains(cause))
        || (population == RiskPopulation::Borrower && causes != [ExitCause::Default])
    {
        return Err(invalid(
            "supply unique exit causes, restricted to default for borrowers",
        ));
    }
    Ok(())
}

pub(super) struct Exposure<'a> {
    pub(super) age: u32,
    pub(super) x: &'a [f64],
    // Zero is continued exposure. Causes start at one.
    pub(super) outcome: usize,
    pub(super) censored: bool,
}

fn exposures(spec: &SurvivalSpec) -> Result<(Vec<Exposure<'_>>, usize)> {
    check_causes(spec.population, &spec.causes)?;
    let count = spec
        .histories
        .iter()
        .fold(0usize, |s, h| s.saturating_add(h.quarters.len()));
    check_workspace(
        count
            .saturating_add(spec.histories.len())
            .saturating_mul(48),
    )?;
    let mut seen = BTreeSet::new();
    let mut records = Vec::new();
    let mut pending = 0;
    for history in &spec.histories {
        check_entity(
            spec.population,
            &history.issuer,
            history.facility.as_deref(),
        )?;
        if !seen.insert((&history.issuer, &history.facility))
            || history.quarters.is_empty()
            || history.entry == 0
        {
            return Err(invalid(
                "expected one nonempty spell per entity with positive entry age",
            ));
        }
        let start = records.len();
        for (i, q) in history.quarters.iter().enumerate() {
            if q.known >= q.period
                || q.available < q.period
                || q.x.iter().any(|x| !x.is_finite())
                || (q.event.is_some() && i + 1 != history.quarters.len())
                || (i > 0 && history.quarters[i - 1].period.checked_add(1) != Some(q.period))
            {
                return Err(invalid(
                    "need consecutive quarters up to first exit, finite prior predictors and outcomes released at or after close",
                ));
            }
            let outcome = match q.event {
                None => 0,
                Some(cause) => {
                    1 + spec
                        .causes
                        .iter()
                        .position(|c| *c == cause)
                        .ok_or_else(|| invalid("exit outside the declared population or causes"))?
                }
            };
            // Stop at the first unresolved outcome even if later quarters have been released.
            if records.len() - start == i && q.available <= spec.as_of {
                let age = u32::try_from(i)
                    .ok()
                    .and_then(|offset| history.entry.checked_add(offset))
                    .ok_or_else(|| invalid("quarter age overflows"))?;
                records.push(Exposure {
                    age,
                    x: &q.x,
                    outcome,
                    censored: false,
                });
            }
        }
        if let Some(last) = records[start..].last_mut() {
            last.censored = last.outcome == 0;
        } else {
            pending += 1;
        }
    }
    if records.is_empty() {
        return Err(invalid("no resolved intervals by the cutoff"));
    }
    Ok((records, pending))
}

pub(super) fn append(curve: &mut Vec<SurvivalPoint>, quarter: u32, hazards: Vec<f64>, stay: f64) {
    let previous = curve.last();
    let risk = previous.map_or(1., |p| p.survival);
    let incidence = hazards
        .iter()
        .enumerate()
        .map(|(i, h)| previous.map_or(0., |p| p.incidence[i]) + risk * h)
        .collect();
    curve.push(SurvivalPoint {
        quarter,
        hazards,
        incidence,
        survival: risk * stay,
    });
}

/// Estimate quarterly survival and first-exit probabilities from observed risk sets.
///
/// Delayed entrants contribute from their first observed age. Right censoring
/// removes exposure after the last known quarter. Assumes independent entry
/// and censoring. With one cause, cumulative incidence equals one minus survival.
///
/// # Arguments
///
/// * `spec` - Build [`crate::SurvivalSpec`] with one unique history per borrower or
///   facility, using a common list of causes in the desired column order. Borrower
///   histories allow default only. Record consecutive calendar quarters from the
///   first observed one-based age and keep right-censored histories. Set `as_of` to
///   the last quarter whose released outcomes are admissible, inclusive.
///
/// # Returns
///
/// A curve by observed age with risk counts before exits and censoring
/// counts after exits. Hazard and cumulative incidence vectors follow the
/// requested cause order.
/// For covariate-dependent hazards use [`crate::competing_risks()`].
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{survival, ExitCause, RiskPopulation, SurvivalHistory,
///     SurvivalQuarter, SurvivalSpec};
///
/// let fit = survival(&SurvivalSpec {
///     population: RiskPopulation::Borrower, causes: vec![ExitCause::Default], as_of: 8,
///     histories: vec![SurvivalHistory {
///         issuer: "A".into(), facility: None, entry: 1,
///         quarters: vec![SurvivalQuarter {
///             period: 8, available: 8, known: 7, x: vec![], event: None,
///         }],
///     }],
/// })?;
/// assert_eq!(fit.at_risk, [1]);
/// assert_eq!(fit.censored, [1]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid spells, missing risk sets between ages and an empty sample.
///
/// # References
///
/// Aalen and Johansen (1978), [An Empirical Transition Matrix for
/// Non-Homogeneous Markov Chains Based on Censored Observations](https://www.math.ku.dk/bibliotek/arkivet/preprints-fra-ims/1977/preprint_1977_-_no_6_aalen__odd__johansen__s_ren_-_an_empirical_transition_matrix_for_non-homogeneous---.pdf)
/// (preprint). Here every cause is an absorbing first exit.
pub fn survival(spec: &SurvivalSpec) -> Result<SurvivalFit> {
    let (records, pending) = exposures(spec)?;
    let mut sets = BTreeMap::new();
    for row in records {
        let (counts, censored) = sets
            .entry(row.age)
            .or_insert_with(|| (vec![0usize; spec.causes.len() + 1], 0usize));
        counts[row.outcome] += 1;
        *censored += usize::from(row.censored);
    }
    let mut result = SurvivalFit {
        population: spec.population,
        causes: spec.causes.clone(),
        as_of: spec.as_of,
        pending,
        curve: vec![],
        at_risk: vec![],
        censored: vec![],
    };
    for (age, (counts, censored)) in sets {
        if result
            .curve
            .last()
            .is_some_and(|p| p.quarter + 1 != age || p.survival == 0.)
        {
            return Err(invalid("disconnected ages in risk sets"));
        }
        let risk: usize = counts.iter().sum();
        let hazards = counts[1..]
            .iter()
            .map(|n| *n as f64 / risk as f64)
            .collect();
        append(
            &mut result.curve,
            age,
            hazards,
            counts[0] as f64 / risk as f64,
        );
        result.at_risk.push(risk);
        result.censored.push(censored);
    }
    Ok(result)
}

/// Discrete-time logit hazards conditional on the start of each interval.
///
/// Train on predictor rows available before each risk interval. Keep
/// one predictor order across all spells. The continued-exposure category
/// is the logit reference. When maturity is deterministic its payoff is
/// imposed at prediction, so only the remaining causes get fitted slopes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompetingRisksSpec {
    /// Training histories and inclusive outcome cutoff, with one predictor vector per interval.
    pub sample: SurvivalSpec,
    /// Ordered names of the raw predictors supplied in each quarter.
    pub names: Vec<String>,
    /// Include natural log age in quarters as the last predictor.
    pub duration: bool,
    /// Common contractual age in quarters. Require a maturity cause and
    /// settle survivors then. Omit to estimate all hazards from the data.
    pub maturity_age: Option<u32>,
    /// Nonnegative multiplier of half the squared raw slope norm on summed loss.
    pub ridge: f64,
}

/// Conditional log odds relative to continued exposure for each first exit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompetingRisksFit {
    /// Borrowers or facilities, determining the admissible exit causes at prediction.
    pub population: RiskPopulation,
    /// Probability column order for exits, excluding the continued-exposure reference.
    pub causes: Vec<ExitCause>,
    /// Last calendar quarter permitted for training information, inclusive.
    pub as_of: i32,
    /// Raw predictor labels, excluding the intercept and optional log age.
    pub names: Vec<String>,
    /// Whether the final slope multiplies log age.
    pub duration: bool,
    /// Fixed facility term in quarters when scheduled payoff is deterministic.
    pub maturity_age: Option<u32>,
    /// Nonnegative slope penalty used in training.
    pub ridge: f64,
    /// Rows in cause order excluding deterministic maturity. Each row holds
    /// the intercept, named slopes and optional log age slope.
    pub coefficients: Vec<Vec<f64>>,
    /// Counts in training, starting with continued exposure, then each cause.
    pub counts: Vec<usize>,
    /// Sum of unpenalized log probabilities over resolved intervals.
    pub log_likelihood: f64,
    /// Number of optimizer iterations used to fit the hazard coefficients.
    pub iterations: usize,
}

/// Estimate borrower default or mutually exclusive facility exit hazards by pooled logit.
///
/// # Arguments
///
/// * `spec` - Use [`crate::CompetingRisksSpec`] to align each risk interval with a
///   finite vector of predictors in the named order, known strictly before that
///   quarter. Omit the intercept and any duration column. Enabling duration adds the
///   log of one-based age in quarters. Set a nonnegative ridge multiplier on the raw
///   slopes, zero for an unpenalized fit. For deterministic facility payoff, supply
///   the contractual age and include maturity in the exit list.
///
/// # Returns
///
/// Logit coefficients relative to continued exposure, training counts and
/// unpenalized log likelihood. A fixed maturity has no coefficient row.
/// Use the saved fit with [`crate::predict_survival()`] to obtain probabilities.
///
/// # Errors
///
/// Rejects invalid risk sets, absent classes, inconsistent columns, unresolved
/// optimization and unpenalized samples without established outcome overlap.
///
/// # References
///
/// Heyard et al. (2019), [Dynamic clinical prediction models for discrete
/// time-to-event data with competing risks](https://doi.org/10.1002/bimj.201700259)
/// provides the discrete competing-risk framework. The credit application
/// here uses quarterly intervals and can impose deterministic maturity.
pub fn competing_risks(spec: &CompetingRisksSpec) -> Result<CompetingRisksFit> {
    let (rows, _) = exposures(&spec.sample)?;
    hazards::fit(spec, rows)
}

/// Input path for one population and one named scenario.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PredictSurvivalSpec {
    /// Quarterly logit fit from `competing_risks`, including the predictor order and term rule.
    pub fit: CompetingRisksFit,
    /// Nonblank label such as base or downside.
    pub scenario: String,
    /// Predictor labels matching the fitted order.
    pub names: Vec<String>,
    /// One-based age at the first projected interval.
    pub entry: u32,
    /// One row per future quarter, with predictors in the fitted units.
    pub x: Vec<Vec<f64>>,
}

/// Quarterly conditional and cumulative first-exit probabilities.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PredictSurvivalFit {
    /// Risk population copied from the training histories.
    pub population: RiskPopulation,
    /// Column order shared by conditional hazards and cumulative incidence.
    pub causes: Vec<ExitCause>,
    /// Inclusive training cutoff in quarter ordinals.
    pub as_of: i32,
    /// Scenario label copied from the request.
    pub scenario: String,
    /// One row per future quarter in increasing horizon order.
    pub curve: Vec<SurvivalPoint>,
}

/// Project cause-specific exit probabilities and remaining exposure under a scenario.
///
/// With a fixed term, any surviving balance exits at maturity after other
/// quarter-end events. Later rows carry unchanged incidence and zero exposure
/// with all hazards set to zero to denote a closed facility.
///
/// # Arguments
///
/// * `spec` - Use [`crate::PredictSurvivalSpec`] with a saved quarterly hazard fit
///   and one named scenario. Set `entry` to the one-based age at the first projected
///   quarter. Supply one consecutive predictor row per step from horizon one, using
///   the fitted names, order and units. Leave the intercept and any log-age term to
///   the model.
///
/// # Returns
///
/// One probability record per future quarter, starting at step one.
/// Each contains conditional hazards and cumulative incidence in fitted
/// cause order, plus the probability of remaining exposed through that close.
///
/// # Errors
///
/// Rejects malformed saved fits, predictor misalignment and nonfinite scores.
///
/// # References
///
/// Heyard et al. (2019), [Dynamic clinical prediction models for discrete
/// time-to-event data with competing risks](https://doi.org/10.1002/bimj.201700259)
/// provides the discrete competing-risk framework. The credit application
/// here uses quarterly intervals and can impose deterministic maturity.
pub fn predict_survival(spec: &PredictSurvivalSpec) -> Result<PredictSurvivalFit> {
    hazards::project(spec)
}
