//! Credit scorecard rating extension.

use finstack_quant_core::rating_scales::{RatingScaleEntry, RatingScaleRegistry};
use finstack_quant_core::table::{JsonColumnKind, TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::wire::serde_label;
use finstack_quant_core::{Error as TableError, Result as TableResult};
use finstack_quant_statements::Result;
use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_statements::types::FinancialModelSpec;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Credit scorecard analysis extension for rating and stress testing.
///
/// **Features:**
/// - Credit rating assignment using weighted metric scores
/// - One caller-supplied scale, resolved once and snapshotted at construction
/// - Configurable thresholds per rating level, validated against that scale
/// - Minimum rating compliance checks on positions in that scale
pub struct CreditScorecardExtension {
    /// Extension configuration
    config: ScorecardConfig,
    /// Immutable snapshot of the selected registry entry.
    scale: RatingScaleEntry,
    /// Per metric (config order): threshold bounds keyed by band position.
    pub(super) thresholds: Vec<IndexMap<usize, (f64, f64)>>,
    /// Band position of `config.min_rating`, if configured.
    min_position: Option<usize>,
}

/// Configuration for credit scorecard analysis.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScorecardConfig {
    /// Id of the scale in the supplied registry; lookup ignores outer
    /// whitespace and ASCII case. Required: there is no default scale.
    pub rating_scale: String,

    /// List of metrics to evaluate
    #[serde(default)]
    pub metrics: Vec<ScorecardMetric>,

    /// Minimum acceptable rating. A complete grade below it fails the
    /// scorecard but remains available for diagnostics.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_rating: Option<String>,

    /// Period to rate, as a parseable `PeriodId` string (e.g. `"2025Q4"`).
    ///
    /// When `None`, the scorecard rates the last *actual* period in the model
    /// if any exists, otherwise the last model period. Metric formulas see
    /// only periods up to (and including) the rated period as history.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<String>,
}

impl ScorecardConfig {
    /// Validate this configuration against a registry without evaluating a model.
    ///
    /// # Arguments
    /// * `registry` - Caller-supplied rating scales used to resolve the
    ///   configured scale, threshold labels and minimum rating.
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error for a scale id the registry does not
    /// hold, a threshold or minimum-rating label the selected scale does not
    /// hold or that repeats after outer trim and ASCII case folding,
    /// negative/non-finite metric weights, implausible nonzero total weights,
    /// or an invalid explicit period ID.
    pub fn validate(&self, registry: &RatingScaleRegistry) -> Result<()> {
        self.resolve(registry).map(|_| ())
    }

    /// Validate the configuration and resolve its scale snapshot, per-metric threshold
    /// positions and minimum-rating position.
    fn resolve(&self, registry: &RatingScaleRegistry) -> Result<Resolved> {
        let invalid = |message: String| finstack_quant_statements::Error::invalid_input(message);
        let scale = registry
            .entry(&self.rating_scale)
            .map_err(|e| invalid(format!("Unsupported rating_scale: {e}")))?
            .clone();
        let mut thresholds = Vec::with_capacity(self.metrics.len());
        for metric in &self.metrics {
            let mut positions = IndexMap::new();
            for (label, bounds) in &metric.thresholds {
                let position = scale.get_scale().level_position(label).map_err(|e| {
                    invalid(format!("Scorecard metric '{}' threshold: {e}", metric.name))
                })?;
                if positions.insert(position, *bounds).is_some() {
                    return Err(invalid(format!(
                        "Scorecard metric '{}' repeats threshold label '{}'",
                        metric.name,
                        label.trim()
                    )));
                }
            }
            thresholds.push(positions);
        }
        let min_position = self
            .min_rating
            .as_deref()
            .map(|label| {
                scale
                    .get_scale()
                    .level_position(label)
                    .map_err(|e| invalid(format!("Scorecard min_rating: {e}")))
            })
            .transpose()?;
        self.validate_settings()?;
        Ok(Resolved {
            scale,
            thresholds,
            min_position,
        })
    }

    fn validate_settings(&self) -> Result<()> {
        for metric in &self.metrics {
            if !metric.weight.is_finite() || metric.weight < 0.0 {
                return Err(finstack_quant_statements::Error::invalid_input(format!(
                    "Scorecard metric '{}' weight must be finite and non-negative, got {}",
                    metric.name, metric.weight
                )));
            }
        }

        let total_weight: f64 = self.metrics.iter().map(|m| m.weight).sum();
        if total_weight > 0.0 && !(0.01..=100.0).contains(&total_weight) {
            return Err(finstack_quant_statements::Error::invalid_input(format!(
                "Total metric weights ({}) should be between 0.01 and 100.0",
                total_weight
            )));
        }

        if let Some(period) = &self.period {
            period
                .parse::<finstack_quant_core::dates::PeriodId>()
                .map_err(|e| {
                    finstack_quant_statements::Error::invalid_input(format!(
                        "Invalid scorecard period '{period}': {e}"
                    ))
                })?;
        }

        Ok(())
    }
}

/// Definition of a scorecard metric.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScorecardMetric {
    /// Metric name
    pub name: String,

    /// Formula to calculate the metric (DSL syntax)
    pub formula: String,

    /// Weight in overall score (0.0 to 1.0)
    #[serde(default = "default_weight")]
    pub weight: f64,

    /// Rating thresholds: rating → [min, max]
    #[serde(default)]
    pub thresholds: indexmap::IndexMap<String, (f64, f64)>,

    /// Description
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

fn default_weight() -> f64 {
    1.0
}

/// Status of a scorecard run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScorecardStatus {
    /// Scorecard executed successfully
    Success,
    /// Scorecard execution failed
    Failed,
}

/// Report produced by [`CreditScorecardExtension::execute`].
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ScorecardReport {
    /// Overall execution status
    pub status: ScorecardStatus,

    /// Human-readable summary
    pub message: String,

    /// Structured output (rating, total_score, metric_scores, rating_scale).
    /// With incomplete positive-weight evidence or a metric execution failure,
    /// rating and total_score are null, partial is true, and status is Failed.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub data: IndexMap<String, serde_json::Value>,

    /// Warnings (non-fatal)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,

    /// Errors (per-metric failures)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<String>,
}

const RATING: &str = "rating";
const RATING_SCALE: &str = "rating_scale";
const PERIOD: &str = "period";
const TOTAL_SCORE: &str = "total_score";
const PARTIAL: &str = "partial";
const WEIGHT_COVERAGE: &str = "weight_coverage";
const METRIC_SCORES: &str = "metric_scores";

impl ScorecardReport {
    /// Export one row of rating, coverage and diagnostic counts.
    ///
    /// The score is in native rating-scale points and weight coverage is a
    /// decimal fraction. Missing entries in the structured report remain null.
    ///
    /// # Errors
    ///
    /// Returns a validation error if a supplied summary value has an
    /// incompatible type or a count exceeds the signed 64-bit range.
    pub fn to_table(&self) -> TableResult<TableEnvelope> {
        let text = |name, value| {
            TableColumn::new(name, TableColumnData::NullableString(vec![Some(value)]))
        };
        let cell = |name, kind: JsonColumnKind| kind.to_column(name, [self.data.get(name)]);
        let columns = vec![
            text("status", serde_label(&self.status)?),
            text("message", self.message.clone()),
            cell(RATING, JsonColumnKind::Utf8)?,
            cell(RATING_SCALE, JsonColumnKind::Utf8)?,
            cell(PERIOD, JsonColumnKind::Utf8)?,
            cell(TOTAL_SCORE, JsonColumnKind::Float64)?,
            cell(PARTIAL, JsonColumnKind::Boolean)?,
            cell(WEIGHT_COVERAGE, JsonColumnKind::Float64)?,
            TableColumn::new("warning_count", diagnostic_count(self.warnings.len())?),
            TableColumn::new("error_count", diagnostic_count(self.errors.len())?),
        ];
        TableEnvelope::new(columns, Default::default())
    }

    /// Export the scores and weights for each evaluated metric in report order.
    ///
    /// Raw values use the source metric's units, while scores and weighted
    /// scores use rating-scale points. Weights are decimal fractions.
    ///
    /// # Errors
    ///
    /// Returns a validation error for malformed metric-score rows or non-null
    /// numeric fields that cannot be represented in the declared columns.
    pub fn to_metric_scores_table(&self) -> TableResult<TableEnvelope> {
        let rows = self
            .data
            .get(METRIC_SCORES)
            .and_then(serde_json::Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        TableEnvelope::from_json_rows(
            rows,
            &[
                ("metric", JsonColumnKind::Utf8),
                ("value", JsonColumnKind::Float64),
                ("score", JsonColumnKind::Float64),
                ("weight", JsonColumnKind::Float64),
                ("weighted_score", JsonColumnKind::Float64),
            ],
        )
    }
}

fn diagnostic_count(count: usize) -> TableResult<TableColumnData> {
    let count = i64::try_from(count)
        .map_err(|_| TableError::Validation("scorecard diagnostic count exceeds int64".into()))?;
    Ok(TableColumnData::NullableInt64(vec![Some(count)]))
}

impl CreditScorecardExtension {
    /// Create a credit scorecard extension on a scale of the supplied registry.
    ///
    /// The selected entry (scale, id and source) is resolved once and kept
    /// as an immutable snapshot; threshold labels and the minimum rating are
    /// resolved against it here, before any evaluation.
    ///
    /// # Arguments
    /// * `config` - Pre-built [`ScorecardConfig`] driving the analysis
    /// * `registry` - Caller-supplied rating-scale registry holding
    ///   `config.rating_scale`
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error if [`ScorecardConfig::validate`] rejects the
    /// configuration.
    pub fn new(config: ScorecardConfig, registry: &RatingScaleRegistry) -> Result<Self> {
        let Resolved {
            scale,
            thresholds,
            min_position,
        } = config.resolve(registry)?;
        Ok(Self {
            config,
            scale,
            thresholds,
            min_position,
        })
    }

    /// The snapshot of the selected registry entry.
    pub fn rating_scale(&self) -> &RatingScaleEntry {
        &self.scale
    }

    /// Get the current configuration.
    pub fn config(&self) -> &ScorecardConfig {
        &self.config
    }

    /// Resolve the period to rate: explicit config period (must exist in the
    /// model), else the last actual period, else the last model period.
    fn resolve_target_period<'m>(
        config: &ScorecardConfig,
        model: &'m FinancialModelSpec,
    ) -> Result<&'m finstack_quant_core::dates::Period> {
        if let Some(period_str) = &config.period {
            let pid: finstack_quant_core::dates::PeriodId = period_str.parse().map_err(|e| {
                finstack_quant_statements::Error::invalid_input(format!(
                    "Invalid scorecard period '{period_str}': {e}"
                ))
            })?;
            return model
                .periods
                .iter()
                .find(|p| p.get_id() == pid)
                .ok_or_else(|| {
                    finstack_quant_statements::Error::invalid_input(format!(
                        "Scorecard period '{period_str}' not found in model periods"
                    ))
                });
        }

        model
            .periods
            .iter()
            .rev()
            .find(|p| p.is_actual())
            .or_else(|| model.periods.last())
            .ok_or_else(|| finstack_quant_statements::Error::invalid_input("No periods in model"))
    }

    /// Run scorecard analysis against the provided model and evaluation results.
    ///
    /// # Arguments
    /// * `model` - The evaluated financial model
    /// * `results` - Evaluation output to inspect
    ///
    /// Individual metric failures are collected in the returned report, rather
    /// than aborting the entire scorecard. A report with such failures has
    /// `ScorecardStatus::Failed`.
    ///
    /// # Errors
    ///
    /// Returns an error for missing/invalid extension configuration, an invalid
    /// or missing target period, or an invalid rating-scale/minimum-rating
    /// comparison. Per-metric evaluation errors are reported in `errors`.
    pub fn execute(
        &self,
        model: &FinancialModelSpec,
        results: &StatementResult,
    ) -> Result<ScorecardReport> {
        let _span = tracing::info_span!("statements_analytics.credit_scorecard.execute").entered();

        let config = &self.config;
        let target_period = Self::resolve_target_period(config, model)?;

        let mut scores = Vec::new();
        let mut errors = Vec::new();
        let mut warnings = Vec::new();
        let mut excluded = 0usize;

        let mut base_context = None;
        for (metric_config, thresholds) in config.metrics.iter().zip(&self.thresholds) {
            if metric_config.weight == 0.0 {
                continue;
            }
            match self.evaluate_metric(
                metric_config,
                thresholds,
                model,
                results,
                target_period,
                &mut base_context,
            ) {
                Ok(evaluation) => {
                    if let Some(warning) = evaluation.warning {
                        warnings.push(warning);
                    }
                    match evaluation.score {
                        Some(score) => scores.push(score),
                        None => excluded += 1,
                    }
                }
                Err(e) => errors.push(format!("Metric '{}': {}", metric_config.name, e)),
            }
        }

        if excluded > 0 {
            errors.push("Credit rating unavailable: incomplete positive-weight evidence".into());
        }
        let total_score = if errors.is_empty() {
            self.calculate_weighted_score(&scores)
        } else {
            None
        };
        if total_score.is_none() && errors.is_empty() {
            errors.push("Credit rating unavailable: no usable positive-weight evidence".into());
        }

        let scale = self.scale.get_scale();
        let rated = total_score
            .map(|score| {
                let level = scale.classify(score)?;
                Ok::<_, finstack_quant_core::Error>((
                    level.get_name().to_string(),
                    scale.level_position(level.get_name())?,
                ))
            })
            .transpose()?;
        let rating = rated.as_ref().map(|(name, _)| name.clone());
        let partial = excluded > 0 || !errors.is_empty();

        if let (Some(min_rating), Some(min_position), Some((rating, position))) =
            (&config.min_rating, self.min_position, &rated)
            && *position > min_position
        {
            errors.push(format!(
                "Credit rating {} is below minimum required {}",
                rating,
                min_rating.trim()
            ));
        }

        let (status, message) = if errors.is_empty() {
            (
                ScorecardStatus::Success,
                format!(
                    "Credit scorecard complete. Rating: {} (Score: {:.2})",
                    rating.as_deref().unwrap_or("unavailable"),
                    total_score.unwrap_or_default()
                ),
            )
        } else {
            (
                ScorecardStatus::Failed,
                format!("Credit scorecard failed with {} errors", errors.len()),
            )
        };

        let mut data = IndexMap::new();
        data.insert(RATING.into(), serde_json::json!(rating));
        data.insert(TOTAL_SCORE.into(), serde_json::json!(total_score));
        data.insert(
            METRIC_SCORES.into(),
            serde_json::Value::Array(
                scores
                    .iter()
                    .map(|s| {
                        serde_json::json!({
                            "metric": s.metric_name,
                            "value": s.value,
                            "score": s.score,
                            "weight": s.weight,
                            "weighted_score": s.score * s.weight,
                        })
                    })
                    .collect::<Vec<_>>(),
            ),
        );
        data.insert(RATING_SCALE.into(), serde_json::json!(self.scale.get_id()));
        data.insert(
            "rating_scale_source".into(),
            serde_json::json!(self.scale.get_source()),
        );
        data.insert(
            PERIOD.into(),
            serde_json::json!(target_period.get_id().to_string()),
        );

        // Retain usable weights and diagnostics even when no grade can be issued.
        let configured_weight: f64 = config.metrics.iter().map(|m| m.weight).sum();
        let included_weight: f64 = scores.iter().map(|s| s.weight).sum();
        let weight_coverage = if configured_weight > 0.0 {
            included_weight / configured_weight
        } else {
            0.0
        };
        data.insert(PARTIAL.into(), serde_json::json!(partial));
        data.insert(WEIGHT_COVERAGE.into(), serde_json::json!(weight_coverage));

        Ok(ScorecardReport {
            status,
            message,
            data,
            warnings,
            errors,
        })
    }

    /// Prepare the immutable history and target-period values once per scorecard.
    fn prepare_context(
        model: &FinancialModelSpec,
        results: &StatementResult,
        target_period: &finstack_quant_core::dates::Period,
    ) -> Result<finstack_quant_statements::evaluator::EvaluationContext> {
        let node_to_column: indexmap::IndexMap<finstack_quant_statements::types::NodeId, usize> =
            model
                .nodes
                .keys()
                .enumerate()
                .map(|(i, k)| (k.clone(), i))
                .collect();

        // History visible to time-series helpers: periods strictly before
        // the target period (no look-ahead past the rated period).
        let mut historical_results = indexmap::IndexMap::new();
        for period in &model.periods {
            if period.get_id() >= target_period.get_id() {
                continue;
            }
            let mut period_values = indexmap::IndexMap::new();
            for (node_id, node_periods) in &results.cells {
                if let Some(cell) = node_periods.get(&period.get_id()) {
                    period_values.insert(node_id.clone(), cell.numeric().unwrap_or(f64::NAN));
                }
            }
            if !period_values.is_empty() {
                historical_results.insert(period.get_id(), period_values);
            }
        }

        let mut eval_context = finstack_quant_statements::evaluator::EvaluationContext::new(
            target_period.get_id(),
            &model.periods,
            std::sync::Arc::new(node_to_column),
            std::sync::Arc::new(historical_results),
        );

        if let Some(ref cs) = results.cs_cashflows {
            eval_context.capital_structure_cashflows = Some(cs.clone());
        }

        for (node_id, node_values) in &results.cells {
            if let Some(cell) = node_values.get(&target_period.get_id())
                && eval_context.node_to_column.contains_key(node_id.as_str())
            {
                eval_context.set_value(node_id, cell.numeric().unwrap_or(f64::NAN))?;
            }
        }

        Ok(eval_context)
    }

    /// Evaluate a single metric at the target period.
    ///
    /// Returns `score: None` when the metric is non-finite or no threshold
    /// bucket matches. An excluded positive-weight factor blocks the grade.
    fn evaluate_metric(
        &self,
        metric: &ScorecardMetric,
        thresholds: &IndexMap<usize, (f64, f64)>,
        model: &FinancialModelSpec,
        results: &StatementResult,
        target_period: &finstack_quant_core::dates::Period,
        base_context: &mut Option<finstack_quant_statements::evaluator::EvaluationContext>,
    ) -> Result<MetricEvaluation> {
        let expr = finstack_quant_statements::dsl::parse_and_compile(&metric.formula)?;

        let context = match base_context {
            Some(context) => context,
            None => base_context.insert(Self::prepare_context(model, results, target_period)?),
        };
        let mut eval_context = context.clone();

        let value = finstack_quant_statements::evaluator::evaluate_formula(
            &expr,
            &mut eval_context,
            Some(metric.name.as_str()),
        )?;

        // Non-finite metric value → factor is not meaningful; exclude it.
        if !value.is_finite() {
            return Ok(MetricEvaluation {
                score: None,
                warning: Some(format!(
                    "Credit scorecard metric '{}' is not finite ({value}); excluding factor",
                    metric.name
                )),
            });
        }

        // An unmatched value is excluded rather than silently scoring
        // the registry default.
        match self.matching_threshold_score(value, thresholds) {
            Some(score) => Ok(MetricEvaluation {
                score: Some(MetricScore {
                    metric_name: metric.name.clone(),
                    value,
                    score,
                    weight: metric.weight,
                }),
                warning: None,
            }),
            None => Ok(MetricEvaluation {
                score: None,
                warning: Some(format!(
                    "Credit scorecard metric '{}' thresholds did not match value {} for {}; excluding factor",
                    metric.name,
                    value,
                    self.scale.get_id()
                )),
            }),
        }
    }

    /// Representative score of the best band whose threshold contains `value`.
    pub(super) fn matching_threshold_score(
        &self,
        value: f64,
        thresholds: &IndexMap<usize, (f64, f64)>,
    ) -> Option<f64> {
        // Boundary convention: buckets are matched in scale order (best
        // band first) and every bucket is closed on both ends `[min, max]`.
        // A value on the shared boundary between two adjacent buckets
        // therefore matches both, and best-first iteration resolves it to
        // the **better** band — regardless of whether the metric is
        // higher-is-better (coverage-style) or lower-is-better
        // (leverage-style).
        self.scale
            .get_scale()
            .get_ratings()
            .iter()
            .enumerate()
            .find_map(|(position, level)| {
                thresholds.get(&position).and_then(|(min, max)| {
                    (value >= *min && value <= *max).then_some(level.get_score())
                })
            })
    }

    /// Calculate weighted average score.
    pub(super) fn calculate_weighted_score(&self, scores: &[MetricScore]) -> Option<f64> {
        if scores.is_empty() {
            return None;
        }

        let total_weight: f64 = scores.iter().map(|s| s.weight).sum();
        if total_weight.abs() < f64::EPSILON {
            return None;
        }

        let score = scores.iter().map(|s| s.score * s.weight).sum::<f64>() / total_weight;
        score.is_finite().then_some(score)
    }
}

/// Scale snapshot and label positions resolved from a configuration.
struct Resolved {
    scale: RatingScaleEntry,
    thresholds: Vec<IndexMap<usize, (f64, f64)>>,
    min_position: Option<usize>,
}

/// Score for a single metric.
pub(super) struct MetricScore {
    pub(super) metric_name: String,
    pub(super) value: f64,
    pub(super) score: f64,
    pub(super) weight: f64,
}

struct MetricEvaluation {
    /// `None` when the factor was excluded (non-finite value or no matching
    /// threshold bucket).
    score: Option<MetricScore>,
    warning: Option<String>,
}
