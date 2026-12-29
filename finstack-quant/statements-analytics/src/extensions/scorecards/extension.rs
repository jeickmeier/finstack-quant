//! Scores a [`ScorecardConfig`] on an evaluated statement model.

use super::report::{
    MinimumCheck, ScorecardFactorResult, ScorecardGroupResult, ScorecardReport, ScorecardStatus,
};
use super::template::{
    FactorScoring, Resolved, ResolvedAggregation, ResolvedGroup, ResolvedScoring, ScorecardConfig,
    invalid,
};
use crate::run::verified_run;
use finstack_quant_core::dates::Period;
use finstack_quant_core::rating_scales::ScorecardScale;
use finstack_quant_statements::Result;
use finstack_quant_statements::evaluator::{EvaluationContext, StatementResult, evaluate_formula};
use finstack_quant_statements::types::{FinancialModelSpec, NodeId};
use indexmap::IndexMap;
use std::sync::Arc;

/// Rounding allowance when a weight share is compared with `min_evidence`.
const SHARE_TOLERANCE: f64 = 1e-12;

/// Gives a borrower an internal credit grade from a scorecard template.
pub struct CreditScorecardExtension {
    config: ScorecardConfig,
    resolved: Resolved,
}

/// What one factor gives before weights are applied.
#[derive(Default)]
struct Evidence {
    value: Option<f64>,
    /// Position on the group's scale; `None` when the factor has no evidence.
    level: Option<usize>,
    rationale: Option<String>,
    reason: Option<String>,
}

impl CreditScorecardExtension {
    /// Validate a scorecard and make it ready to run.
    ///
    /// # Arguments
    ///
    /// * `config` - Template, period to grade, analyst grades and adjustments.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`ScorecardConfig::validate`].
    pub fn new(config: ScorecardConfig) -> Result<Self> {
        let resolved = config.resolve()?;
        Ok(Self { config, resolved })
    }

    /// The scorecard this extension runs.
    pub fn config(&self) -> &ScorecardConfig {
        &self.config
    }

    /// Grade the configured period.
    ///
    /// A factor whose formula has no value, fails or falls outside its bands is
    /// reported with the reason and gives no evidence. Notch adjustments apply only
    /// to a grade that could be given.
    ///
    /// # Arguments
    ///
    /// * `model` - The model that gave `results`, with a source snapshot.
    /// * `results` - Its evaluation. Formulas read the configured period and the
    ///   periods before it, never later ones.
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error if `results` did not come from `model`, the
    /// model has no source snapshot, the period is not one of its periods, or a
    /// formula has units other than the factor declares or units that cannot be
    /// resolved. Returns a build error if a formula mixes units.
    pub fn execute(
        &self,
        model: &FinancialModelSpec,
        results: &StatementResult,
    ) -> Result<ScorecardReport> {
        let _span = tracing::info_span!("statements_analytics.credit_scorecard.execute").entered();
        verified_run(model, results)?;
        let period = model
            .periods
            .iter()
            .find(|period| period.get_id() == self.config.period)
            .ok_or_else(|| {
                invalid(format!(
                    "Scorecard period '{}' is not a period of the model",
                    self.config.period
                ))
            })?;
        let mut typed = model.clone();
        typed.validate_semantics()?;
        let context = context_at(&typed, results, period)?;

        let template = &self.config.template;
        let mut groups = Vec::with_capacity(template.groups.len());
        for (group, resolved) in template.groups.iter().zip(&self.resolved.groups) {
            let mut evidence = Vec::with_capacity(group.factors.len());
            for (factor, scoring) in group.factors.iter().zip(&resolved.factors) {
                evidence.push(if factor.weight == 0.0 {
                    Evidence {
                        reason: Some("has zero weight".to_string()),
                        ..Evidence::default()
                    }
                } else {
                    factor_evidence(&factor.name, scoring, &typed, &context)?
                });
            }
            groups.push(evidence);
        }
        self.report(period, groups)
    }

    fn report(&self, period: &Period, evidence: Vec<Vec<Evidence>>) -> Result<ScorecardReport> {
        let template = &self.config.template;
        let scale = self.resolved.scale.get_scale();
        let group_weights: Vec<f64> = match &self.resolved.aggregation {
            ResolvedAggregation::Weighted(weights) => {
                let total: f64 = weights.iter().sum();
                weights.iter().map(|weight| weight / total).collect()
            }
            // Each axis of a matrix is a scorecard of its own.
            ResolvedAggregation::Matrix { .. } => vec![1.0; evidence.len()],
        };

        let mut factors = Vec::new();
        let mut groups = Vec::with_capacity(evidence.len());
        for (index, items) in evidence.into_iter().enumerate() {
            let group = &template.groups[index];
            let resolved = &self.resolved.groups[index];
            let total: f64 = group.factors.iter().map(|factor| factor.weight).sum();
            let first = factors.len();
            for (factor, item) in group.factors.iter().zip(items) {
                let level = item
                    .level
                    .and_then(|at| resolved.scale.get_ratings().get(at));
                factors.push(ScorecardFactorResult {
                    group: group.name.clone(),
                    factor: factor.name.clone(),
                    value: item.value,
                    unit: match &factor.scoring {
                        FactorScoring::Metric { unit, .. } => Some(*unit),
                        FactorScoring::Analyst {} => None,
                    },
                    rating: level.map(|level| level.get_name().to_string()),
                    score: level.map(|level| level.get_score()),
                    weight: factor.weight / total * group_weights[index],
                    effective_weight: 0.0,
                    rationale: item.rationale,
                    reason: item.reason,
                });
            }
            groups.push(self.group_result(&group.name, resolved, &factors[first..])?);
        }

        let (total_score, anchor, coverage) = match &self.resolved.aggregation {
            ResolvedAggregation::Weighted(_) => {
                let share = coverage(&factors);
                let score = self
                    .enough(share)
                    .then(|| weighted_score(&factors))
                    .flatten();
                let anchor = score.map(|score| position(scale, score)).transpose()?;
                (score, anchor, share)
            }
            ResolvedAggregation::Matrix {
                rows,
                columns,
                grades,
            } => {
                let level = |group: usize| -> Result<Option<usize>> {
                    groups[group]
                        .rating
                        .as_deref()
                        .map(|label| self.resolved.groups[group].scale.level_position(label))
                        .transpose()
                        .map_err(Into::into)
                };
                let anchor = match (level(*rows)?, level(*columns)?) {
                    (Some(row), Some(column)) => {
                        grades.get(row).and_then(|cells| cells.get(column)).copied()
                    }
                    _ => None,
                };
                let share = groups
                    .iter()
                    .fold(1.0, |least: f64, group| least.min(group.coverage));
                (None, anchor, share)
            }
        };
        let by_group = matches!(
            self.resolved.aggregation,
            ResolvedAggregation::Matrix { .. }
        );
        if anchor.is_some() {
            set_effective_weights(&mut factors, by_group);
        }

        let last = i64::try_from(scale.get_ratings().len()).unwrap_or(i64::MAX) - 1;
        let graded = anchor
            .map(|at| -> Result<(usize, i32)> {
                let from = i64::try_from(at).map_err(|error| invalid(error.to_string()))?;
                let to = (from - i64::from(self.resolved.notches)).clamp(0, last);
                Ok((
                    usize::try_from(to).map_err(|error| invalid(error.to_string()))?,
                    i32::try_from(from - to).map_err(|error| invalid(error.to_string()))?,
                ))
            })
            .transpose()?;
        let label = |at: usize| {
            scale
                .get_ratings()
                .get(at)
                .map(|level| level.get_name().to_string())
        };
        let complete = factors
            .iter()
            .all(|factor| factor.weight == 0.0 || factor.score.is_some());
        let status = match (graded, complete) {
            (None, _) => ScorecardStatus::Incomplete,
            (Some(_), false) => ScorecardStatus::Partial,
            (Some(_), true) => ScorecardStatus::Complete,
        };
        let minimum_check = self.resolved.min_position.map(|minimum| match graded {
            Some((at, _)) if complete && at <= minimum => MinimumCheck::Passed,
            Some(_) if complete => MinimumCheck::Failed,
            _ => MinimumCheck::Incomplete,
        });
        let rating = graded.and_then(|(at, _)| label(at));
        Ok(ScorecardReport {
            status,
            message: message(status, rating.as_deref(), coverage),
            template: template.name.clone(),
            source: template.source.clone(),
            edition: template.edition.clone(),
            edition_date: template.date,
            period: period.get_id(),
            forecast: !period.is_actual(),
            rating_scale: self.resolved.scale.get_id().to_string(),
            rating_scale_source: self.resolved.scale.get_source().to_string(),
            total_score,
            anchor_rating: anchor.and_then(label),
            notches: graded.map(|(_, notches)| notches),
            rating,
            coverage,
            min_rating: self.config.min_rating.clone(),
            minimum_check,
            groups,
            factors,
            adjustments: self.config.adjustments.clone(),
        })
    }

    /// Whether `share` of the weight is enough evidence for a grade.
    fn enough(&self, share: f64) -> bool {
        share >= self.config.template.min_evidence.unwrap_or(1.0) - SHARE_TOLERANCE
    }

    fn group_result(
        &self,
        name: &str,
        resolved: &ResolvedGroup,
        factors: &[ScorecardFactorResult],
    ) -> Result<ScorecardGroupResult> {
        let coverage = coverage(factors);
        let score = self
            .enough(coverage)
            .then(|| weighted_score(factors))
            .flatten();
        let rating = match score {
            Some(score) => Some(resolved.scale.classify(score)?.get_name().to_string()),
            None => None,
        };
        Ok(ScorecardGroupResult {
            group: name.to_string(),
            rating_scale: resolved.scale_id.clone(),
            weight: factors.iter().map(|factor| factor.weight).sum(),
            coverage,
            score,
            rating,
        })
    }
}

/// Share of the weight of `factors` that has evidence.
fn coverage(factors: &[ScorecardFactorResult]) -> f64 {
    let total: f64 = factors.iter().map(|factor| factor.weight).sum();
    if total > 0.0 {
        usable_weight(factors) / total
    } else {
        0.0
    }
}

fn usable_weight(factors: &[ScorecardFactorResult]) -> f64 {
    factors
        .iter()
        .filter(|factor| factor.score.is_some())
        .map(|factor| factor.weight)
        .sum()
}

/// Average score of the factors with evidence, by weight.
fn weighted_score(factors: &[ScorecardFactorResult]) -> Option<f64> {
    let usable = usable_weight(factors);
    let total: f64 = factors
        .iter()
        .filter_map(|factor| factor.score.map(|score| score * factor.weight))
        .sum();
    (usable > 0.0).then(|| (total / usable).clamp(0.0, 100.0))
}

/// Scale the weights with evidence to 1, over each group or over all factors.
fn set_effective_weights(factors: &mut [ScorecardFactorResult], by_group: bool) {
    let mut rest = factors;
    while let Some(first) = rest.first() {
        let count = if by_group {
            let group = first.group.clone();
            rest.iter()
                .take_while(|factor| factor.group == group)
                .count()
        } else {
            rest.len()
        };
        let (part, tail) = rest.split_at_mut(count);
        let usable = usable_weight(part);
        for factor in part.iter_mut().filter(|factor| factor.score.is_some()) {
            factor.effective_weight = factor.weight / usable;
        }
        rest = tail;
    }
}

fn position(scale: &ScorecardScale, score: f64) -> Result<usize> {
    Ok(scale.level_position(scale.classify(score)?.get_name())?)
}

fn message(status: ScorecardStatus, rating: Option<&str>, coverage: f64) -> String {
    let share = coverage * 100.0;
    match (status, rating) {
        (ScorecardStatus::Complete, Some(rating)) => format!("Internal score: {rating}"),
        (ScorecardStatus::Partial, Some(rating)) => {
            format!("Advisory internal score on {share:.0}% of the evidence: {rating}")
        }
        _ => format!("No internal score: evidence covers {share:.0}% of the weight"),
    }
}

fn factor_evidence(
    name: &str,
    scoring: &ResolvedScoring,
    model: &FinancialModelSpec,
    context: &EvaluationContext,
) -> Result<Evidence> {
    let (ast, expr, unit, bands) = match scoring {
        ResolvedScoring::Analyst(Some((level, rationale))) => {
            return Ok(Evidence {
                level: Some(*level),
                rationale: Some(rationale.clone()),
                ..Evidence::default()
            });
        }
        ResolvedScoring::Analyst(None) => {
            return Ok(Evidence {
                reason: Some("has no analyst score".to_string()),
                ..Evidence::default()
            });
        }
        ResolvedScoring::Metric {
            ast,
            expr,
            unit,
            bands,
        } => (ast, expr, unit, bands),
    };
    let actual = model.formula_value_type(ast).map_err(|error| {
        invalid(format!(
            "Scorecard factor '{name}' formula '{ast}': {error}"
        ))
    })?;
    match actual {
        Some(actual) if actual == *unit => {}
        Some(actual) => {
            return Err(invalid(format!(
                "Scorecard factor '{name}' declares {unit:?} but '{ast}' returns {actual:?}"
            )));
        }
        None => {
            return Err(invalid(format!(
                "Cannot resolve the units of scorecard factor '{name}' ('{ast}'): it reads a node \
                 the model does not have"
            )));
        }
    }
    let value = match evaluate_formula(expr, &mut context.clone(), Some(name)) {
        Ok(value) if value.is_finite() => value,
        Ok(_) => {
            return Ok(Evidence {
                reason: Some("has no value in the period".to_string()),
                ..Evidence::default()
            });
        }
        Err(error) => {
            return Ok(Evidence {
                reason: Some(error.to_string()),
                ..Evidence::default()
            });
        }
    };
    // Bands run from best to worst, so a shared end gives the better grade.
    let level = bands
        .iter()
        .find(|(_, (low, high))| (*low..=*high).contains(&value))
        .map(|(level, _)| *level);
    Ok(Evidence {
        value: Some(value),
        level,
        rationale: None,
        reason: level
            .is_none()
            .then(|| format!("{value} is outside the scored range")),
    })
}

/// Values of `period` and the history before it, without look-ahead.
fn context_at(
    model: &FinancialModelSpec,
    results: &StatementResult,
    period: &Period,
) -> Result<EvaluationContext> {
    let columns: IndexMap<NodeId, usize> = model
        .nodes
        .keys()
        .enumerate()
        .map(|(index, id)| (id.clone(), index))
        .collect();
    let mut history = IndexMap::new();
    for earlier in &model.periods {
        if earlier.get_id() >= period.get_id() {
            continue;
        }
        let values: IndexMap<_, _> = results
            .cells
            .iter()
            .filter_map(|(node, cells)| {
                let cell = cells.get(&earlier.get_id())?;
                Some((node.clone(), cell.numeric().unwrap_or(f64::NAN)))
            })
            .collect();
        if !values.is_empty() {
            history.insert(earlier.get_id(), values);
        }
    }
    let mut context = EvaluationContext::new(
        period.get_id(),
        &model.periods,
        Arc::new(columns),
        Arc::new(history),
    );
    context
        .capital_structure_cashflows
        .clone_from(&results.cs_cashflows);
    for (node, cells) in &results.cells {
        if let Some(cell) = cells.get(&period.get_id())
            && context.node_to_column.contains_key(node.as_str())
        {
            context.set_value(node, cell.numeric().unwrap_or(f64::NAN))?;
        }
    }
    Ok(context)
}
