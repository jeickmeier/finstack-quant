//! Scorecard templates and the settings that apply one to a borrower.

use finstack_quant_core::dates::{Date, PeriodId};
use finstack_quant_core::rating_scales::{RatingScaleEntry, RatingScaleRegistry, ScorecardScale};
use finstack_quant_statements::dsl::{StmtExpr, compile, parse_formula};
use finstack_quant_statements::types::NodeValueType;
use finstack_quant_statements::{Error, Result};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub(super) fn invalid(message: impl Into<String>) -> Error {
    Error::invalid_input(message.into())
}

/// A versioned method for an internal credit score.
///
/// The result is an internal score, never an agency rating. A published agency
/// grid may be entered only by a caller who is licensed to use it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScorecardTemplate {
    /// Name of the method.
    pub name: String,
    /// Who published the method, or the policy it comes from.
    pub source: String,
    /// Edition or version.
    pub edition: String,
    /// Date of the edition.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Rating scales the method uses, by id.
    #[schemars(length(min = 1))]
    pub scales: Vec<RatingScaleEntry>,
    /// Id of the scale of the final grade. One notch is one level of it.
    pub rating_scale: String,
    /// Groups of factors.
    #[schemars(length(min = 1))]
    pub groups: Vec<ScorecardGroup>,
    /// How the groups give a grade.
    pub aggregation: ScorecardAggregation,
    /// Smallest share of the weight, above 0 and at most 1, that needs evidence for
    /// an advisory partial grade. Without it all evidence is required.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_evidence: Option<f64>,
    /// Notch adjustments the method allows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub adjustments: Vec<NotchRule>,
    /// Most notches, up or down, that all adjustments together may move the grade.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_total_notches: Option<u32>,
}

/// Factors that are scored together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScorecardGroup {
    /// Name, unique in the template.
    pub name: String,
    /// Scale of the group's factors and result. Defaults to the template's
    /// `rating_scale`, which a weighted aggregation requires.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating_scale: Option<String>,
    /// Factors of the group.
    #[schemars(length(min = 1))]
    pub factors: Vec<ScorecardFactor>,
}

/// One factor of a [`ScorecardGroup`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScorecardFactor {
    /// Name, unique in the template.
    pub name: String,
    /// Weight relative to the other factors of the group, not negative. Zero turns
    /// the factor off; each group needs one above zero.
    pub weight: f64,
    /// Where the factor's grade comes from.
    pub scoring: FactorScoring,
    /// What the factor measures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Where a factor's grade comes from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum FactorScoring {
    /// A formula on the statement model, graded by bands.
    Metric {
        /// Statement formula, such as `debt / ttm(ebitda)`.
        formula: String,
        /// Units the formula must have in the model.
        unit: NodeValueType,
        /// Which end of the values is better.
        direction: MetricDirection,
        /// Inclusive `[low, high]` range of each grade. The ranges must follow the
        /// scale's order and touch, so that they cover one domain. A value on a
        /// shared end gets the better grade, and one outside the domain has none.
        #[schemars(length(min = 1))]
        bands: IndexMap<String, (f64, f64)>,
    },
    /// A grade the analyst enters in [`ScorecardConfig::analyst_scores`].
    Analyst {},
}

/// Which end of a metric's values is better.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MetricDirection {
    /// Higher values are better, as for coverage.
    HigherIsBetter,
    /// Lower values are better, as for leverage.
    LowerIsBetter,
}

/// How group results give the grade.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ScorecardAggregation {
    /// The weighted average score, classified on the template's scale.
    Weighted {
        /// Weight of every group, not negative, with one above zero. Zero turns the
        /// group off.
        weights: IndexMap<String, f64>,
    },
    /// A table of two group results, such as business risk by financial risk.
    Matrix {
        /// Group whose grade picks the row.
        rows: String,
        /// Group whose grade picks the column.
        columns: String,
        /// Grade by row and then column. Every pair needs one.
        grades: IndexMap<String, IndexMap<String, String>>,
    },
}

/// One notch adjustment a [`ScorecardTemplate`] allows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NotchRule {
    /// Name, unique in the template.
    pub name: String,
    /// Most notches it may raise the grade.
    pub max_up: u32,
    /// Most notches it may lower the grade.
    pub max_down: u32,
}

/// A [`ScorecardTemplate`] applied to one borrower and period.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScorecardConfig {
    /// Method.
    pub template: ScorecardTemplate,
    /// Period to grade. Formulas read it and the periods before it.
    pub period: PeriodId,
    /// Grades the analyst enters, by factor name.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub analyst_scores: IndexMap<String, AnalystScore>,
    /// Notch adjustments, at most one for each rule of the template.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub adjustments: Vec<NotchAdjustment>,
    /// Lowest acceptable final grade. Only a complete result can meet it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_rating: Option<String>,
}

/// A grade entered by an analyst.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalystScore {
    /// Grade on the scale of the factor's group.
    pub rating: String,
    /// Why, never blank.
    pub rationale: String,
}

/// A dated change of the grade by whole notches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NotchAdjustment {
    /// Name of the template's [`NotchRule`].
    pub name: String,
    /// Notches, positive to raise the grade.
    pub notches: i32,
    /// Date of the decision.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Why, never blank.
    pub rationale: String,
}

/// An illustrative method of our own for corporate borrowers.
///
/// A matrix of business risk, entered by the analyst, by financial risk, read from
/// `total_debt`, `ebitda` and `interest_expense`. Its numbers are examples and are
/// not calibrated to defaults.
///
/// # Errors
///
/// Returns an error only if the bundled data is invalid.
pub fn internal_scorecard_template() -> Result<ScorecardTemplate> {
    serde_json::from_str(include_str!(
        "../../../data/scorecards/internal_corporate.v1.json"
    ))
    .map_err(|error| invalid(format!("bundled scorecard template: {error}")))
}

/// A factor ready to be scored. Positions are levels of its group's scale.
pub(super) enum ResolvedScoring {
    Metric {
        ast: StmtExpr,
        expr: Box<finstack_quant_core::expr::Expr>,
        unit: NodeValueType,
        /// Bands from best to worst.
        bands: Vec<(usize, (f64, f64))>,
    },
    Analyst(Option<(usize, String)>),
}

pub(super) struct ResolvedGroup {
    pub scale: ScorecardScale,
    pub scale_id: String,
    /// Scoring of each factor, in template order.
    pub factors: Vec<ResolvedScoring>,
}

pub(super) enum ResolvedAggregation {
    /// Weight of each group, in template order.
    Weighted(Vec<f64>),
    Matrix {
        rows: usize,
        columns: usize,
        /// Final-scale position by row and column position.
        grades: Vec<Vec<usize>>,
    },
}

/// A validated [`ScorecardConfig`].
pub(super) struct Resolved {
    pub scale: RatingScaleEntry,
    pub groups: Vec<ResolvedGroup>,
    pub aggregation: ResolvedAggregation,
    /// Notches after every cap, positive to raise the grade.
    pub notches: i32,
    pub min_position: Option<usize>,
}

impl ScorecardConfig {
    /// Check the template and the settings without evaluating a model.
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error that names the item for a blank label, a
    /// repeated or unknown name, scale or grade, a negative weight or a zero
    /// total, bands out of order or with a gap or an overlap, a formula that does not
    /// parse, a matrix that leaves out a pair, `min_evidence` outside `(0, 1]`, an
    /// analyst grade or adjustment without a rationale, or an adjustment beyond its
    /// rule.
    pub fn validate(&self) -> Result<()> {
        self.resolve().map(|_| ())
    }

    pub(super) fn resolve(&self) -> Result<Resolved> {
        let template = &self.template;
        for (field, text) in [
            ("name", &template.name),
            ("source", &template.source),
            ("edition", &template.edition),
        ] {
            not_blank(text, || format!("Scorecard template {field}"))?;
        }
        let registry = RatingScaleRegistry::new(template.scales.clone())
            .map_err(|error| invalid(error.to_string()))?;
        let entry = |id: &str| {
            registry
                .entry(id)
                .cloned()
                .map_err(|error| invalid(format!("Unsupported rating_scale: {error}")))
        };
        let scale = entry(&template.rating_scale)?;

        unique("group", template.groups.iter().map(|group| &group.name))?;
        let factors = || template.groups.iter().flat_map(|group| &group.factors);
        unique("factor", factors().map(|factor| &factor.name))?;
        unique(
            "adjustment",
            template.adjustments.iter().map(|rule| &rule.name),
        )?;
        for name in self.analyst_scores.keys() {
            if !factors().any(|factor| {
                factor.name == *name && matches!(factor.scoring, FactorScoring::Analyst {})
            }) {
                return Err(invalid(format!(
                    "Scorecard analyst score '{name}' matches no analyst factor of the template"
                )));
            }
        }
        if let Some(share) = template.min_evidence
            && !(share > 0.0 && share <= 1.0)
        {
            return Err(invalid(format!(
                "Scorecard min_evidence must be above 0 and at most 1, got {share}"
            )));
        }

        let mut groups = Vec::with_capacity(template.groups.len());
        for group in &template.groups {
            let entry = entry(
                group
                    .rating_scale
                    .as_ref()
                    .unwrap_or(&template.rating_scale),
            )?;
            if group.factors.is_empty() {
                return Err(invalid(format!(
                    "Scorecard group '{}' has no factors",
                    group.name
                )));
            }
            check_weights(
                &format!("group '{}'", group.name),
                group
                    .factors
                    .iter()
                    .map(|factor| (&factor.name, factor.weight)),
            )?;
            let mut factors = Vec::with_capacity(group.factors.len());
            for factor in &group.factors {
                factors.push(self.resolve_factor(factor, entry.get_scale())?);
            }
            groups.push(ResolvedGroup {
                scale: entry.get_scale().clone(),
                scale_id: entry.get_id().to_string(),
                factors,
            });
        }

        let min_position = self
            .min_rating
            .as_deref()
            .map(|label| position(scale.get_scale(), label, || "min_rating".to_string()))
            .transpose()?;
        Ok(Resolved {
            aggregation: self.resolve_aggregation(&scale, &groups)?,
            notches: self.resolve_notches()?,
            scale,
            groups,
            min_position,
        })
    }

    fn resolve_factor(
        &self,
        factor: &ScorecardFactor,
        scale: &ScorecardScale,
    ) -> Result<ResolvedScoring> {
        let name = &factor.name;
        match &factor.scoring {
            FactorScoring::Metric {
                formula,
                unit,
                direction,
                bands,
            } => {
                let in_factor =
                    |error: Error| invalid(format!("Scorecard factor '{name}' formula: {error}"));
                let ast = parse_formula(formula).map_err(in_factor)?;
                let expr = Box::new(compile(&ast).map_err(in_factor)?);
                let mut resolved = Vec::with_capacity(bands.len());
                for (label, band) in bands {
                    let level = position(scale, label, || format!("factor '{name}' band"))?;
                    resolved.push((level, *band));
                }
                resolved.sort_by_key(|(level, _)| *level);
                check_bands(name, *direction, &resolved)?;
                Ok(ResolvedScoring::Metric {
                    ast,
                    expr,
                    unit: *unit,
                    bands: resolved,
                })
            }
            FactorScoring::Analyst {} => {
                let Some(score) = self.analyst_scores.get(name) else {
                    return Ok(ResolvedScoring::Analyst(None));
                };
                not_blank(&score.rationale, || {
                    format!("Rationale of scorecard analyst score '{name}'")
                })?;
                let level = position(scale, &score.rating, || format!("analyst score '{name}'"))?;
                Ok(ResolvedScoring::Analyst(Some((
                    level,
                    score.rationale.clone(),
                ))))
            }
        }
    }

    fn resolve_aggregation(
        &self,
        scale: &RatingScaleEntry,
        groups: &[ResolvedGroup],
    ) -> Result<ResolvedAggregation> {
        let names: Vec<&str> = self
            .template
            .groups
            .iter()
            .map(|group| group.name.as_str())
            .collect();
        match &self.template.aggregation {
            ScorecardAggregation::Weighted { weights } => {
                if let Some(name) = weights.keys().find(|name| !names.contains(&name.as_str())) {
                    return Err(invalid(format!(
                        "Scorecard weight for an unknown group '{name}'"
                    )));
                }
                check_weights(
                    "template",
                    weights.iter().map(|(name, weight)| (name, *weight)),
                )?;
                let mut resolved = Vec::with_capacity(names.len());
                for (name, group) in names.iter().zip(groups) {
                    let weight = *weights.get(*name).ok_or_else(|| {
                        invalid(format!("Scorecard group '{name}' has no weight"))
                    })?;
                    if group.scale_id != scale.get_id() {
                        return Err(invalid(format!(
                            "Scorecard group '{name}' uses scale '{}'; a weighted scorecard needs \
                             every group on '{}'",
                            group.scale_id,
                            scale.get_id()
                        )));
                    }
                    resolved.push(weight);
                }
                Ok(ResolvedAggregation::Weighted(resolved))
            }
            ScorecardAggregation::Matrix {
                rows,
                columns,
                grades,
            } => {
                let index = |name: &String| {
                    names.iter().position(|other| other == name).ok_or_else(|| {
                        invalid(format!("Scorecard matrix names an unknown group '{name}'"))
                    })
                };
                let (row_group, column_group) = (index(rows)?, index(columns)?);
                if names.len() != 2 || row_group == column_group {
                    return Err(invalid(
                        "A scorecard matrix needs exactly two groups, one for rows and one for \
                         columns",
                    ));
                }
                let table = by_position(&groups[row_group].scale, grades, rows)?;
                let mut resolved = Vec::with_capacity(table.len());
                for (row, cells) in table {
                    let what = format!("{columns}, row '{row}'");
                    let mut levels = Vec::new();
                    for (_, grade) in by_position(&groups[column_group].scale, cells, &what)? {
                        levels.push(position(scale.get_scale(), grade, || {
                            format!("matrix row '{row}'")
                        })?);
                    }
                    resolved.push(levels);
                }
                Ok(ResolvedAggregation::Matrix {
                    rows: row_group,
                    columns: column_group,
                    grades: resolved,
                })
            }
        }
    }

    fn resolve_notches(&self) -> Result<i32> {
        unique("adjustment", self.adjustments.iter().map(|item| &item.name))?;
        let mut total = 0_i64;
        for item in &self.adjustments {
            let name = &item.name;
            let rule = self
                .template
                .adjustments
                .iter()
                .find(|rule| rule.name == *name)
                .ok_or_else(|| {
                    invalid(format!(
                        "Scorecard adjustment '{name}' is not in the template"
                    ))
                })?;
            not_blank(&item.rationale, || {
                format!("Rationale of scorecard adjustment '{name}'")
            })?;
            let notches = i64::from(item.notches);
            if notches > i64::from(rule.max_up) || -notches > i64::from(rule.max_down) {
                return Err(invalid(format!(
                    "Scorecard adjustment '{name}' allows {} notches up and {} down, got {notches}",
                    rule.max_up, rule.max_down
                )));
            }
            total += notches;
        }
        let cap = self
            .template
            .max_total_notches
            .map_or(i64::from(i32::MAX), i64::from)
            .min(i64::from(i32::MAX));
        i32::try_from(total.clamp(-cap, cap)).map_err(|error| invalid(error.to_string()))
    }
}

/// Entries of `table` in the order of `scale`, which must name every level once.
fn by_position<'a, T>(
    scale: &'a ScorecardScale,
    table: &'a IndexMap<String, T>,
    what: &str,
) -> Result<Vec<(&'a str, &'a T)>> {
    let mut found: IndexMap<usize, &T> = IndexMap::new();
    for (label, value) in table {
        let level = position(scale, label, || format!("matrix {what}"))?;
        if found.insert(level, value).is_some() {
            return Err(invalid(format!(
                "Scorecard matrix {what} repeats '{label}'"
            )));
        }
    }
    scale
        .get_ratings()
        .iter()
        .enumerate()
        .map(|(level, rating)| {
            let value = found.get(&level).ok_or_else(|| {
                invalid(format!(
                    "Scorecard matrix {what} leaves out '{}'",
                    rating.get_name()
                ))
            })?;
            Ok((rating.get_name(), *value))
        })
        .collect()
}

/// `bands` run from best to worst. Their ranges must touch in the same order.
fn check_bands(
    factor: &str,
    direction: MetricDirection,
    bands: &[(usize, (f64, f64))],
) -> Result<()> {
    if bands.is_empty() {
        return Err(invalid(format!("Scorecard factor '{factor}' has no bands")));
    }
    for (_, (low, high)) in bands {
        if !(low.is_finite() && high.is_finite() && low < high) {
            return Err(invalid(format!(
                "Scorecard factor '{factor}' band [{low}, {high}] must run from a lower to a \
                 higher finite value"
            )));
        }
    }
    for pair in bands.windows(2) {
        let [(better_level, better), (worse_level, worse)] = pair else {
            continue;
        };
        if better_level == worse_level {
            return Err(invalid(format!(
                "Scorecard factor '{factor}' repeats a grade in its bands"
            )));
        }
        let (end, start) = match direction {
            MetricDirection::LowerIsBetter => (better.1, worse.0),
            MetricDirection::HigherIsBetter => (worse.1, better.0),
        };
        // Bands share their written boundary exactly.
        if (end - start).abs() > 0.0 {
            return Err(invalid(format!(
                "Scorecard factor '{factor}' bands [{}, {}] and [{}, {}] leave a gap, overlap or \
                 run against the direction",
                better.0, better.1, worse.0, worse.1
            )));
        }
    }
    Ok(())
}

fn position(scale: &ScorecardScale, label: &str, what: impl Fn() -> String) -> Result<usize> {
    scale
        .level_position(label)
        .map_err(|error| invalid(format!("Scorecard {}: {error}", what())))
}

fn check_weights<'a>(what: &str, weights: impl Iterator<Item = (&'a String, f64)>) -> Result<()> {
    let mut total = 0.0;
    for (name, weight) in weights {
        if !(weight.is_finite() && weight >= 0.0) {
            return Err(invalid(format!(
                "Scorecard weight of '{name}' must be finite and not negative, got {weight}"
            )));
        }
        total += weight;
    }
    if total > 0.0 && f64::is_finite(total) {
        return Ok(());
    }
    Err(invalid(format!(
        "Scorecard {what} needs a positive, finite total weight, got {total}"
    )))
}

fn not_blank(text: &str, what: impl Fn() -> String) -> Result<()> {
    if text.trim().is_empty() {
        return Err(invalid(format!("{} is blank", what())));
    }
    Ok(())
}

fn unique<'a>(what: &str, names: impl Iterator<Item = &'a String>) -> Result<()> {
    let mut seen = HashSet::new();
    for name in names {
        not_blank(name, || format!("Scorecard {what} name"))?;
        if !seen.insert(name) {
            return Err(invalid(format!("Scorecard {what} '{name}' is repeated")));
        }
    }
    Ok(())
}
