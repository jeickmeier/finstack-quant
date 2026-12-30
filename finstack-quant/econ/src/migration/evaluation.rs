//! Evaluate frozen borrower grade outcomes.
//!
//! Grade codes increase with deterioration. A downgrade pools every worse
//! grade, including default. Brier and log losses use the entire probability
//! vector, while clustered uncertainty groups all origins of an issuer.

use super::{check_history, check_scale, probability_mass};
use crate::{check_workspace, checks::map_core_numeric};
use finstack_quant_core::math::elementary;
use finstack_quant_core::{
    Error, Result,
    math::summation::{NeumaierAccumulator, neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Frozen borrower prediction and its observed horizon-end state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MigrationOutcome {
    /// Stable obligor identifier for clustered uncertainty.
    pub issuer: String,
    /// Decision quarter ordinal. Training and predictors must be frozen by then.
    pub origin: i32,
    /// Index of the performing grade at the decision date, zero for the best grade.
    pub start: usize,
    /// Predicted probabilities for every grade including default, summing to one.
    pub probabilities: Vec<f64>,
    /// Realized grade including default, absent for incomplete follow-up.
    pub end: Option<usize>,
    /// Release quarter at or after `origin + horizon`. Present exactly when `end` is observed.
    pub available: Option<i32>,
}

/// Single-horizon evaluation using the same ordered scale on all dates.
///
/// Use two to 32 performing grades and append the default probability to
/// each prediction. Validate each origin against any already released grade
/// for the same borrower and quarter. Only outcomes released by `as_of`
/// contribute to scores.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EvaluateMigrationSpec {
    /// Best-to-worst performing grade labels, excluding the implicit default state.
    pub grades: Vec<String>,
    /// Positive forecast horizon in quarters shared by every prediction.
    pub horizon: u32,
    /// Inclusive outcome publication cutoff as a quarter ordinal.
    pub as_of: i32,
    /// One frozen forecast for each issuer and origin.
    pub rows: Vec<MigrationOutcome>,
}

/// Calibration, discrimination and predictor losses on mature borrower forecasts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EvaluateMigrationFit {
    /// Grade labels in matrix order with default last.
    pub grades: Vec<String>,
    /// Zero-based indices used in all metrics.
    pub scored_rows: Vec<usize>,
    /// Pending or censored observations excluded from scoring.
    pub unavailable: usize,
    /// Distinct issuers represented among scored observations.
    pub issuers: usize,
    /// Realized counts by performing starting grade and all ending states.
    pub observed: Vec<Vec<usize>>,
    /// Sum of forecast probabilities in the same layout as observed counts.
    pub expected: Vec<Vec<f64>>,
    /// Mean sum of squared errors over grades, absent without mature observations.
    pub brier: Option<f64>,
    /// Issuer-clustered CR1 standard error of mean Brier loss. Absent with
    /// fewer than two scored issuers or unresolved between-issuer variation.
    pub brier_se: Option<f64>,
    /// Reason for withholding `brier_se`, absent when clustered uncertainty is available.
    pub uncertainty_unavailable: Option<String>,
    /// Mean negative log probability in nats, absent with no rows or any impossible outcome.
    pub log_loss: Option<f64>,
    /// Number of outcomes assigned zero probability.
    pub impossible: usize,
    /// Downgrade ROC area including defaults, absent unless both classes occur.
    pub downgrade_auc: Option<f64>,
}

/// Evaluate frozen grade transitions with repeated decisions clustered by issuer.
///
/// Losses weight each mature observation equally. Calibration counts compare
/// forecast mass to observed destinations. Censored and pending rows have no
/// influence on scores, so these describe the observed follow-up population.
///
/// # Arguments
///
/// * `spec` - Use [`crate::EvaluateMigrationSpec`] with two to 32 best-to-worst
///   performing grades, a common positive forecast horizon in quarters and one frozen
///   row per issuer and origin. Give the starting grade as a zero-based performing
///   index and a probability vector summing to one with default last. Supply the
///   realized grade and release quarter together, or omit both for incomplete
///   follow-up. The `as_of` publication cutoff is inclusive.
///
/// # Returns
///
/// Observed counts and predicted mass by starting and ending state,
/// plus scores on `scored_rows`. An impossible outcome suppresses log loss
/// but leaves Brier loss available. Downgrade AUC requires both a downgrade
/// and a nondowngrade. See [`crate::EvaluateMigrationFit`] for uncertainty.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{evaluate_migration, EvaluateMigrationSpec, MigrationOutcome};
///
/// let report = evaluate_migration(&EvaluateMigrationSpec {
///     grades: vec!["A".into(), "B".into()], horizon: 1, as_of: 12,
///     rows: vec![MigrationOutcome {
///         issuer: "Apex".into(), origin: 11, start: 0,
///         probabilities: vec![0.8, 0.15, 0.05], end: Some(1), available: Some(12),
///     }],
/// })?;
/// assert_eq!(report.scored_rows, [0]);
/// assert!(report.brier.is_some());
/// assert!(report.brier_se.is_none()); // Only one issuer.
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects duplicate issuer decisions, invalid dates, conflicting borrower states
/// and probability vectors outside the simplex.
///
/// # References
///
/// Brier (1950), [Verification of Forecasts Expressed in Terms of
/// Probability](https://journals.ametsoc.org/view/journals/mwre/78/1/1520-0493_1950_078_0001_vofeit_2_0_co_2.xml).
/// The loss sums squared errors across every destination including default
/// before averaging over mature decisions.
pub fn evaluate_migration(spec: &EvaluateMigrationSpec) -> Result<EvaluateMigrationFit> {
    check_scale(&spec.grades)?;
    let k = spec.grades.len();
    if spec.horizon == 0 {
        return Err(Error::Validation(
            "migration needs a positive horizon".into(),
        ));
    }
    check_workspace(spec.rows.len().saturating_mul(24))?;
    check_history(
        spec.rows
            .iter()
            .map(|r| (r.issuer.as_str(), r.origin, r.start, r.end, r.available)),
        k,
        spec.horizon,
        spec.as_of,
    )?;
    let map_sum = |err| map_core_numeric("Migration evaluation sum overflowed", err);
    let mut clusters = BTreeMap::<&str, (NeumaierAccumulator, usize)>::new();
    let mut scored_rows = Vec::new();
    let mut observed = vec![vec![0; k + 1]; k];
    let mut expected = vec![vec![NeumaierAccumulator::new(); k + 1]; k];
    let mut impossible = 0;
    let mut log_loss = NeumaierAccumulator::new();
    let mut total = NeumaierAccumulator::new();
    let mut downgrades = 0;
    for (i, row) in spec.rows.iter().enumerate() {
        if row.probabilities.len() != k + 1 || !probability_mass(&row.probabilities) {
            return Err(Error::Validation(
                "expected one valid probability per grade".into(),
            ));
        }
        let (Some(end), Some(available)) = (row.end, row.available) else {
            continue;
        };
        if available > spec.as_of {
            continue;
        }
        scored_rows.push(i);
        observed[row.start][end] += 1;
        downgrades += usize::from(end > row.start);
        let mut loss = NeumaierAccumulator::new();
        for (j, &p) in row.probabilities.iter().enumerate() {
            expected[row.start][j].add(p).map_err(map_sum)?;
            loss.add(elementary::powi(p - f64::from(j == end), 2))
                .map_err(map_sum)?;
        }
        let loss = loss.get_total().map_err(map_sum)?;
        if row.probabilities[end] > 0. {
            log_loss
                .add(-elementary::log(row.probabilities[end]))
                .map_err(map_sum)?;
        } else {
            impossible += 1;
        }
        total.add(loss).map_err(map_sum)?;
        let group = clusters.entry(&row.issuer).or_default();
        group.0.add(loss).map_err(map_sum)?;
        group.1 += 1;
    }
    let n = scored_rows.len();
    let g = clusters.len();
    let total = total.get_total().map_err(map_sum)?;
    let expected = expected
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|acc| acc.get_total().map_err(map_sum))
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    let brier = (n > 0).then(|| total / n as f64);
    let brier_se = if let Some(m) = brier.filter(|_| g >= 2) {
        let mut meat = NeumaierAccumulator::new();
        for &(sum, count) in clusters.values() {
            meat.add(elementary::powi(
                sum.get_total().map_err(map_sum)? - count as f64 * m,
                2,
            ))
            .map_err(map_sum)?;
        }
        let se = (g as f64 / (g - 1) as f64 * meat.get_total().map_err(map_sum)?).sqrt() / n as f64;
        (se > 64. * f64::EPSILON * m).then_some(se)
    } else {
        None
    };
    let uncertainty_unavailable = brier_se.is_none().then(|| {
        "clustered uncertainty requires at least two issuers with distinct mean losses".to_owned()
    });
    let downgrade_auc = crate::evaluation::events::binary_auc(
        &scored_rows,
        downgrades,
        |i| {
            let r = &spec.rows[i];
            neumaier_sum(r.probabilities[r.start + 1..].iter().copied()).unwrap_or(f64::NAN)
        },
        |i| spec.rows[i].end.is_some_and(|g| g > spec.rows[i].start),
    );
    let log_loss = (n > 0 && impossible == 0)
        .then(|| log_loss.get_total().map(|sum| sum / n as f64))
        .transpose()
        .map_err(map_sum)?;
    let mut grades = spec.grades.clone();
    grades.push("default".into());
    Ok(EvaluateMigrationFit {
        grades,
        scored_rows,
        unavailable: spec.rows.len() - n,
        issuers: g,
        observed,
        expected,
        brier,
        brier_se,
        uncertainty_unavailable,
        impossible,
        downgrade_auc,
        log_loss,
    })
}
