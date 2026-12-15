use super::hazards;
use crate::check_workspace;
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Risk set. Never pool issuer and loan records in one sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RiskPopulation {
    /// One record per borrower, followed across refinancings.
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
    /// Scheduled payoff of a loan.
    Maturity,
    /// Early retirement without refinancing.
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SurvivalFit {
    /// Population of the observed risk sets.
    pub population: RiskPopulation,
    /// Cause order used throughout the result.
    pub causes: Vec<ExitCause>,
    /// Inclusive calendar quarter cutoff.
    pub as_of: i32,
    /// Number of histories without any known outcomes at the cutoff.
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
        || causes.len() > 4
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
/// * `spec` - One population of unique spells, ordered causes and inclusive
///   outcome cutoff in quarter ordinals. Histories must cover each intervening age.
///
/// # Errors
///
/// Rejects invalid spells, missing risk sets between ages and an empty sample.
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompetingRisksSpec {
    /// Training histories and outcome cutoff.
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
    /// Population of the training sample.
    pub population: RiskPopulation,
    /// Outcome order excluding continued exposure.
    pub causes: Vec<ExitCause>,
    /// Training cutoff in calendar quarters.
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
    /// Number of optimizer iterations.
    pub iterations: usize,
}

/// Estimate borrower default or mutually exclusive facility exit hazards by pooled logit.
///
/// # Arguments
///
/// * `spec` - Ordered predictor names, risk histories and nonnegative ridge
///   penalty. Every interval supplies the same predictors in the same units.
///   Enabling duration adds the log of one-based age in quarters to every equation.
///
/// # Errors
///
/// Rejects invalid risk sets, absent classes, inconsistent columns, unresolved
/// optimization and unpenalized samples without established outcome overlap.
pub fn competing_risks(spec: &CompetingRisksSpec) -> Result<CompetingRisksFit> {
    let (rows, _) = exposures(&spec.sample)?;
    hazards::fit(spec, rows)
}

/// Input path for one population and one named scenario.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PredictSurvivalSpec {
    /// Saved quarterly logit model.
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
    /// Original risk population.
    pub population: RiskPopulation,
    /// Cause order for probabilities.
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
/// * `spec` - Saved fit, starting age and named predictor path, with one
///   consecutive row for each forecast quarter starting at horizon one.
///
/// # Errors
///
/// Rejects malformed saved fits, predictor misalignment and nonfinite scores.
pub fn predict_survival(spec: &PredictSurvivalSpec) -> Result<PredictSurvivalFit> {
    hazards::project(spec)
}

pub(crate) fn survival_example() -> SurvivalSpec {
    SurvivalSpec {
        population: RiskPopulation::Facility,
        causes: vec![ExitCause::Default, ExitCause::Refinancing],
        as_of: 2,
        histories: [
            (1, Some(ExitCause::Default)),
            (1, Some(ExitCause::Refinancing)),
            (1, None),
            (2, Some(ExitCause::Default)),
            (2, Some(ExitCause::Refinancing)),
            (2, None),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (end, exit))| SurvivalHistory {
            issuer: format!("issuer-{i}"),
            facility: Some("loan".into()),
            entry: 1,
            quarters: (1..=end)
                .map(|period| SurvivalQuarter {
                    period,
                    available: period,
                    known: period - 1,
                    x: vec![],
                    event: if period == end { exit } else { None },
                })
                .collect(),
        })
        .collect(),
    }
}

pub(crate) fn competing_risks_example() -> CompetingRisksSpec {
    CompetingRisksSpec {
        sample: survival_example(),
        names: vec![],
        duration: false,
        maturity_age: None,
        ridge: 0.,
    }
}

pub(crate) fn predict_survival_example() -> PredictSurvivalSpec {
    PredictSurvivalSpec {
        fit: CompetingRisksFit {
            population: RiskPopulation::Borrower,
            causes: vec![ExitCause::Default],
            as_of: 10,
            names: vec!["stress".into()],
            duration: false,
            maturity_age: None,
            ridge: 0.,
            coefficients: vec![vec![-9f64.ln(), (9f64 / 4.).ln()]],
            counts: vec![17, 3],
            log_likelihood: -8.254854,
            iterations: 5,
        },
        scenario: "downside".into(),
        names: vec!["stress".into()],
        entry: 1,
        x: vec![vec![0.], vec![1.]],
    }
}
