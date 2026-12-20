//! Evaluate frozen borrower grade outcomes.

use super::{check_history, check_scale, probability_mass};
use crate::check_workspace;
use finstack_quant_core::math::elementary;
use finstack_quant_core::{Error, Result, math::summation::NeumaierAccumulator};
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
    /// Zero-based starting grade, excluding default.
    pub start: usize,
    /// Predicted probabilities for every grade including default, summing to one.
    pub probabilities: Vec<f64>,
    /// Realized grade including default, absent for incomplete follow-up.
    pub end: Option<usize>,
    /// Quarter the mature endpoint was available, required for observed states.
    pub available: Option<i32>,
}

/// Single-horizon evaluation using the same ordered scale on all dates.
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
    /// Issuer-clustered CR1 standard error of mean Brier loss.
    pub brier_se: Option<f64>,
    /// Reason for missing clustered uncertainty.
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
/// * `spec` - Ordered performing grades, common positive horizon, inclusive
///   publication cutoff and frozen probability rows including default last.
///
/// # Errors
///
/// Rejects duplicate issuer decisions, invalid dates, conflicting borrower states
/// and probability vectors outside the simplex.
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
    let mut clusters = BTreeMap::<&str, (NeumaierAccumulator, usize)>::new();
    let mut scored_rows = Vec::new();
    let mut observed = vec![vec![0; k + 1]; k];
    let mut expected = vec![vec![0.; k + 1]; k];
    let mut impossible = 0;
    let mut log_loss = 0.;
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
        let mut loss = 0.;
        for (j, &p) in row.probabilities.iter().enumerate() {
            expected[row.start][j] += p;
            loss += elementary::powi(p - f64::from(j == end), 2);
        }
        if row.probabilities[end] > 0. {
            log_loss -= elementary::log(row.probabilities[end]);
        } else {
            impossible += 1;
        }
        total.add(loss)?;
        let group = clusters.entry(&row.issuer).or_default();
        group.0.add(loss)?;
        group.1 += 1;
    }
    let n = scored_rows.len();
    let g = clusters.len();
    let total = total.get_total()?;
    let brier = (n > 0).then(|| total / n as f64);
    let brier_se = if let Some(m) = brier.filter(|_| g >= 2) {
        let mut meat = 0.;
        for &(sum, count) in clusters.values() {
            meat += elementary::powi(sum.get_total()? - count as f64 * m, 2);
        }
        let se = (g as f64 / (g - 1) as f64 * meat).sqrt() / n as f64;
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
            r.probabilities[r.start + 1..].iter().sum()
        },
        |i| spec.rows[i].end.is_some_and(|g| g > spec.rows[i].start),
    );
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
        log_loss: (n > 0 && impossible == 0).then(|| log_loss / n as f64),
    })
}

pub(crate) fn evaluate_migration_example() -> EvaluateMigrationSpec {
    EvaluateMigrationSpec {
        grades: vec!["A".into(), "B".into()],
        horizon: 1,
        as_of: 5,
        rows: [[0.6, 0.3, 0.1], [0.4, 0.5, 0.1], [0.2, 0.6, 0.2]]
            .into_iter()
            .enumerate()
            .map(|(i, row)| MigrationOutcome {
                issuer: if i == 2 { "Y" } else { "X" }.into(),
                origin: [3, 4, 4][i],
                start: 0,
                probabilities: row.to_vec(),
                end: Some(i),
                available: Some([4, 5, 5][i]),
            })
            .collect(),
    }
}
