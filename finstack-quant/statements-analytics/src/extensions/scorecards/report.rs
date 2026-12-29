//! Result of a credit scorecard.

use super::template::NotchAdjustment;
use finstack_quant_core::dates::{Date, PeriodId};
use finstack_quant_core::table::{JsonColumnKind, TableEnvelope};
use finstack_quant_core::{Error, Result};
use finstack_quant_statements::types::NodeValueType;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Whether a scorecard gave a grade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScorecardStatus {
    /// All weighted factors had evidence.
    Complete,
    /// Some evidence is missing but the elected minimum is met. The grade is advisory.
    Partial,
    /// Too little evidence for a grade.
    Incomplete,
}

/// Outcome of the minimum-grade check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MinimumCheck {
    /// The complete grade is the minimum or better.
    Passed,
    /// The complete grade is below the minimum.
    Failed,
    /// There is no complete grade to check.
    Incomplete,
}

/// An internal credit score. It is not an agency rating.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScorecardReport {
    /// Whether there is a grade.
    pub status: ScorecardStatus,
    /// One-line summary.
    pub message: String,
    /// Name of the template.
    pub template: String,
    /// Publisher or policy of the template.
    pub source: String,
    /// Edition of the template.
    pub edition: String,
    /// Date of the edition.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub edition_date: Date,
    /// Graded period.
    pub period: PeriodId,
    /// Whether the period is a forecast.
    pub forecast: bool,
    /// Id of the grade's scale.
    pub rating_scale: String,
    /// Source of the grade's scale.
    pub rating_scale_source: String,
    /// Weighted average score, 0 to 100. A matrix has none.
    pub total_score: Option<f64>,
    /// Grade before notch adjustments.
    pub anchor_rating: Option<String>,
    /// Notches applied after the caps and the ends of the scale, positive when up.
    pub notches: Option<i32>,
    /// Final grade, absent when evidence is too short.
    pub rating: Option<String>,
    /// Share of the weight with evidence, 0 to 1. For a matrix, that of the group
    /// with least.
    pub coverage: f64,
    /// Minimum grade that was set.
    pub min_rating: Option<String>,
    /// Whether the minimum is met, when one was set.
    pub minimum_check: Option<MinimumCheck>,
    /// Results by group.
    pub groups: Vec<ScorecardGroupResult>,
    /// Results by factor.
    pub factors: Vec<ScorecardFactorResult>,
    /// Notch adjustments as entered.
    pub adjustments: Vec<NotchAdjustment>,
}

/// Result of one group of factors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScorecardGroupResult {
    /// Group.
    pub group: String,
    /// Id of the group's scale.
    pub rating_scale: String,
    /// Share of the total weight, 0 to 1. Always 1 in a matrix.
    pub weight: f64,
    /// Share of the group's weight with evidence.
    pub coverage: f64,
    /// Weighted average score of the factors with evidence.
    pub score: Option<f64>,
    /// Grade of the score on the group's scale.
    pub rating: Option<String>,
}

/// Result of one factor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScorecardFactorResult {
    /// Group of the factor.
    pub group: String,
    /// Factor.
    pub factor: String,
    /// Value of the formula, absent for an analyst score.
    pub value: Option<f64>,
    /// Units of the value.
    pub unit: Option<NodeValueType>,
    /// Grade, absent without evidence.
    pub rating: Option<String>,
    /// Score of the grade, 0 to 100.
    pub score: Option<f64>,
    /// Share of the total weight, or of the group's weight in a matrix.
    pub weight: f64,
    /// Share after missing evidence is left out. Zero when there is no grade.
    pub effective_weight: f64,
    /// The analyst's reason for the score.
    pub rationale: Option<String>,
    /// Why there is no evidence.
    pub reason: Option<String>,
}

impl ScorecardReport {
    /// One row with the grade and how it was reached.
    ///
    /// # Errors
    ///
    /// Returns an error if a value cannot be put in the table.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        use JsonColumnKind::{Boolean, Float64, Int64, Utf8};
        TableEnvelope::from_json_rows(
            &[json!({
                "status": self.status,
                "message": self.message,
                "rating": self.rating,
                "anchor_rating": self.anchor_rating,
                "notches": self.notches,
                "total_score": self.total_score,
                "coverage": self.coverage,
                "min_rating": self.min_rating,
                "minimum_check": self.minimum_check,
                "period": self.period.to_string(),
                "forecast": self.forecast,
                "rating_scale": self.rating_scale,
                "template": self.template,
                "edition": self.edition,
            })],
            &[
                ("status", Utf8),
                ("message", Utf8),
                ("rating", Utf8),
                ("anchor_rating", Utf8),
                ("notches", Int64),
                ("total_score", Float64),
                ("coverage", Float64),
                ("min_rating", Utf8),
                ("minimum_check", Utf8),
                ("period", Utf8),
                ("forecast", Boolean),
                ("rating_scale", Utf8),
                ("template", Utf8),
                ("edition", Utf8),
            ],
        )
    }

    /// One row for each group.
    ///
    /// # Errors
    ///
    /// Returns an error if a value cannot be put in the table.
    pub fn to_groups_table(&self) -> Result<TableEnvelope> {
        use JsonColumnKind::{Float64, Utf8};
        TableEnvelope::from_json_rows(
            &rows(&self.groups)?,
            &[
                ("group", Utf8),
                ("rating_scale", Utf8),
                ("weight", Float64),
                ("coverage", Float64),
                ("score", Float64),
                ("rating", Utf8),
            ],
        )
    }

    /// One row for each factor, with its evidence or the reason there is none.
    ///
    /// # Errors
    ///
    /// Returns an error if a value cannot be put in the table.
    pub fn to_factors_table(&self) -> Result<TableEnvelope> {
        use JsonColumnKind::{Float64, Utf8};
        let mut rows = rows(&self.factors)?;
        for (row, factor) in rows.iter_mut().zip(&self.factors) {
            row["unit"] = json!(factor.unit.map(|unit| match unit {
                NodeValueType::Monetary { currency } => currency.to_string(),
                NodeValueType::Scalar => "scalar".to_string(),
            }));
        }
        TableEnvelope::from_json_rows(
            &rows,
            &[
                ("group", Utf8),
                ("factor", Utf8),
                ("value", Float64),
                ("unit", Utf8),
                ("rating", Utf8),
                ("score", Float64),
                ("weight", Float64),
                ("effective_weight", Float64),
                ("rationale", Utf8),
                ("reason", Utf8),
            ],
        )
    }
}

fn rows<T: Serialize>(items: &[T]) -> Result<Vec<Value>> {
    items
        .iter()
        .map(|item| {
            serde_json::to_value(item).map_err(|error| Error::Validation(error.to_string()))
        })
        .collect()
}
