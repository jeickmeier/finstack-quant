//! Variance analysis for financial statement results.
//!
//! This module provides tools to compare two evaluated statement results
//! (e.g., management case vs bank base case, forecast vs actuals) and
//! produce structured variance outputs.
//!
//! Key features:
//! - **Absolute and percentage variance** between a baseline and comparison
//! - **Per-metric, per-period rows** suitable for tabular export
//! - **Bridge decomposition** helpers for driver-level attribution
//! - Optional serializable table export for bindings and reports
//!
//! # Examples
//!
//! Basic usage with two `StatementResult`:
//!
//! ```rust
//! use finstack_quant_statements_analytics::analysis::{run_variance, VarianceConfig};
//! use finstack_quant_core::dates::PeriodId;
//! use finstack_quant_statements::builder::ModelBuilder;
//! use finstack_quant_statements::evaluator::Evaluator;
//!
//! # fn main() -> finstack_quant_statements::Result<()> {
//! // Build and evaluate a simple model twice (e.g., management vs bank case)
//! let model = {
//!     let mut model_builder = ModelBuilder::new("demo");
//!     model_builder.periods("2025Q1..Q2", None)?;
//!     model_builder.compute("revenue", "100000")?;
//!     model_builder.compute("ebitda", "60000")?;
//!     model_builder.build()?
//! };
//!
//! let mut evaluator = Evaluator::new();
//! let mgmt_results = evaluator.evaluate(&model)?;
//! let bank_results = evaluator.evaluate(&model)?;
//!
//! let config = VarianceConfig::new(
//!     "management_case",
//!     "bank_case",
//!     vec!["revenue", "ebitda"],
//!     vec![PeriodId::quarter(2025, 1).expect("valid period fixture")],
//! );
//!
//! let report = run_variance(&mgmt_results, &bank_results, &config)?;
//! assert_eq!(report.rows.len(), 2);
//! # Ok(())
//! # }
//! ```

use finstack_quant_core::Result as TableResult;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::math::ZERO_TOLERANCE;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_statements::{Error, Result};
use serde::{Deserialize, Serialize};

/// Configuration for variance analysis between two `StatementResult`.
///
/// The serde form names one baseline / comparison pair; every field is
/// required and unknown keys are rejected:
///
/// ```json
/// {
///   "baseline_label": "management_case",
///   "comparison_label": "bank_case",
///   "metrics": ["revenue", "ebitda", "free_cash_flow"],
///   "periods": ["2025Q1", "2025Q2"]
/// }
/// ```
///
/// Multi-comparison workflows can be built by running multiple analyzers.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct VarianceConfig {
    /// Human-readable name for the baseline (e.g. `"management_case"`).
    pub baseline_label: String,

    /// Human-readable name for the comparison (e.g. `"bank_case"`).
    pub comparison_label: String,

    /// Node identifiers to compare (e.g. `["revenue", "ebitda"]`).
    pub metrics: Vec<String>,

    /// Periods to include in the variance report.
    pub periods: Vec<PeriodId>,
}

impl VarianceConfig {
    /// Create a new variance configuration.
    pub fn new(
        baseline_label: impl Into<String>,
        comparison_label: impl Into<String>,
        metrics: Vec<impl Into<String>>,
        periods: Vec<PeriodId>,
    ) -> Self {
        Self {
            baseline_label: baseline_label.into(),
            comparison_label: comparison_label.into(),
            metrics: metrics.into_iter().map(|m| m.into()).collect(),
            periods,
        }
    }
}

/// One row of variance output.
///
/// Represents variance for a single `(metric, period)` pair.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct VarianceRow {
    /// Period identifier (e.g. `"2025Q1"`).
    pub period: PeriodId,

    /// Metric / node identifier (e.g. `"revenue"`).
    pub metric: String,

    /// Baseline value.
    pub baseline: f64,

    /// Comparison value.
    pub comparison: f64,

    /// Absolute variance: `comparison - baseline`.
    pub abs_var: f64,

    /// Percentage variance (fraction): `abs_var / baseline`.
    ///
    /// When the baseline is effectively zero this is `None` (Options
    /// serialize as JSON `null`) rather than a spurious `0.0`, which
    /// previously hid meaningful absolute deltas whenever the
    /// denominator was small. Reporting layers should interpret a
    /// `None` as "undefined / not meaningful" and fall back to the
    /// absolute variance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pct_var: Option<f64>,
}

/// Full variance report between a baseline and comparison.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct VarianceReport {
    /// Label for the baseline scenario (e.g. `"management_case"`).
    pub baseline_label: String,

    /// Label for the comparison scenario (e.g. `"bank_case"`).
    pub comparison_label: String,

    /// Per-metric, per-period variance rows.
    pub rows: Vec<VarianceRow>,
}

impl VarianceReport {
    /// Export the ordered per-period, per-metric variance rows.
    ///
    /// Baseline, comparison and absolute variance use the metric's native
    /// units. Percentage variance is a decimal fraction and is null when
    /// undefined.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table cannot be constructed.
    pub fn to_table(&self) -> TableResult<TableEnvelope> {
        let floats = |field: fn(&VarianceRow) -> Option<f64>| {
            TableColumnData::NullableFloat64(
                self.rows
                    .iter()
                    .map(|row| field(row).filter(|value| value.is_finite()))
                    .collect(),
            )
        };
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "period",
                    TableColumnData::NullableString(
                        self.rows
                            .iter()
                            .map(|row| Some(row.period.to_string()))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "metric",
                    TableColumnData::NullableString(
                        self.rows
                            .iter()
                            .map(|row| Some(row.metric.clone()))
                            .collect(),
                    ),
                ),
                TableColumn::new("baseline", floats(|row| Some(row.baseline))),
                TableColumn::new("comparison", floats(|row| Some(row.comparison))),
                TableColumn::new("abs_var", floats(|row| Some(row.abs_var))),
                TableColumn::new("pct_var", floats(|row| row.pct_var)),
            ],
            Default::default(),
        )
    }
}

/// Single driver contribution entry in a bridge chart.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct BridgeStep {
    /// Driver node identifier (e.g. `"revenue"`).
    pub driver: String,

    /// Contribution of this driver to the total variance, in the same units
    /// as the target metric.
    pub contribution: f64,
}

/// Bridge chart for a single target metric and period.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct BridgeChart {
    /// Target metric identifier (e.g. `"ebitda"`).
    pub target_metric: String,

    /// Period identifier.
    pub period: PeriodId,

    /// Baseline scenario label.
    pub baseline_label: String,

    /// Comparison scenario label.
    pub comparison_label: String,

    /// Baseline value of the target metric.
    pub baseline_value: f64,

    /// Comparison value of the target metric.
    pub comparison_value: f64,

    /// Ordered list of driver contributions.
    pub steps: Vec<BridgeStep>,

    /// Residual not explained by the driver deltas:
    /// `(comparison_value - baseline_value) - Σ steps.contribution`.
    ///
    /// Driver contributions are raw deltas in *driver* units, not
    /// sensitivities of the target metric, so they generally do not sum
    /// to the target variance; this term makes the gap explicit instead
    /// of leaving the bridge silently unbalanced.
    #[serde(default)]
    pub unexplained: f64,
}

impl BridgeChart {
    /// Export signed driver contributions in the report's step order.
    ///
    /// Contributions use the target metric's units. A nonfinite contribution
    /// is null in the table.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table cannot be constructed.
    pub fn to_table(&self) -> TableResult<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "driver",
                    TableColumnData::NullableString(
                        self.steps
                            .iter()
                            .map(|step| Some(step.driver.clone()))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "contribution",
                    TableColumnData::NullableFloat64(
                        self.steps
                            .iter()
                            .map(|step| step.contribution.is_finite().then_some(step.contribution))
                            .collect(),
                    ),
                ),
            ],
            Default::default(),
        )
    }
}

/// Compute absolute and percentage variance for the configured metrics
/// and periods.
///
/// - `abs_var = comparison - baseline`
/// - `pct_var = abs_var / baseline` (`None` when baseline is ~0 so
///   callers can distinguish a truly 0% change from an undefined
///   ratio with a non-trivial absolute move)
///
/// # Arguments
///
/// * `baseline` - Evaluated baseline scenario results.
/// * `comparison` - Evaluated comparison scenario results; each metric must
///   carry the same value type and currency as in `baseline`.
/// * `config` - Metrics, periods and scenario labels to compare.
///
/// # Errors
///
/// Returns an invalid-input error for empty metric or period selections,
/// and a missing-data error when either scenario lacks a requested value.
pub fn run_variance(
    baseline: &StatementResult,
    comparison: &StatementResult,
    config: &VarianceConfig,
) -> Result<VarianceReport> {
    VarianceAnalyzer {
        baseline,
        comparison,
    }
    .compute(config)
}

/// Compute a simple additive bridge decomposition for a target metric and period.
///
/// The current implementation uses a straightforward "delta driver" approach:
///
/// ```text
/// contribution(driver) = comparison(driver) - baseline(driver)
/// ```
///
/// This is intentionally conservative and does **not** attempt to enforce
/// that the sum of contributions must equal the total variance of the
/// target metric: contributions are deltas in *driver* units, not
/// target-metric sensitivities. The gap is reported explicitly in
/// [`BridgeChart::unexplained`]. More sophisticated attribution schemes
/// (including multiplicative drivers such as volume × price) can be
/// layered on top.
///
/// # Arguments
///
/// * `baseline` - Evaluated baseline scenario results.
/// * `comparison` - Evaluated comparison scenario results; each metric must
///   carry the same value type and currency as in `baseline`.
/// * `target_metric` - Node whose variance the bridge explains.
/// * `period` - Period the bridge is computed for.
/// * `drivers` - Driver nodes, in bridge order.
/// * `baseline_label` - Label stamped on the baseline side of the chart.
/// * `comparison_label` - Label stamped on the comparison side of the chart.
///
/// # Errors
///
/// Returns a missing-data error when the target or any requested driver is
/// absent from either baseline or comparison at `period`.
pub fn variance_bridge(
    baseline: &StatementResult,
    comparison: &StatementResult,
    target_metric: &str,
    period: PeriodId,
    drivers: &[&str],
    baseline_label: &str,
    comparison_label: &str,
) -> Result<BridgeChart> {
    VarianceAnalyzer {
        baseline,
        comparison,
    }
    .bridge_decomposition(
        target_metric,
        period,
        drivers,
        baseline_label,
        comparison_label,
    )
}

/// The two evaluated scenarios a variance compares.
struct VarianceAnalyzer<'a> {
    baseline: &'a StatementResult,
    comparison: &'a StatementResult,
}

impl<'a> VarianceAnalyzer<'a> {
    fn validate_units(&self, metric: &str) -> Result<()> {
        if self.baseline.node_value_types.get(metric)
            != self.comparison.node_value_types.get(metric)
        {
            return Err(Error::invalid_input(format!(
                "Variance metric '{metric}' must have matching types and currencies"
            )));
        }
        Ok(())
    }

    /// Compute the variance rows behind [`run_variance`].
    fn compute(&self, config: &VarianceConfig) -> Result<VarianceReport> {
        if config.metrics.is_empty() {
            return Err(Error::invalid_input(
                "VarianceConfig.metrics cannot be empty",
            ));
        }

        if config.periods.is_empty() {
            return Err(Error::invalid_input(
                "VarianceConfig.periods cannot be empty",
            ));
        }

        let mut rows = Vec::new();

        for metric in &config.metrics {
            self.validate_units(metric)?;
            for period in &config.periods {
                let baseline =
                    crate::cell_value(self.baseline, metric, period).ok_or_else(|| {
                        Error::missing_data(format!(
                            "Missing baseline value for '{}' @ {}",
                            metric, period
                        ))
                    })?;

                let comparison =
                    crate::cell_value(self.comparison, metric, period).ok_or_else(|| {
                        Error::missing_data(format!(
                            "Missing comparison value for '{}' @ {}",
                            metric, period
                        ))
                    })?;

                let abs_var = comparison - baseline;
                let pct_var = if baseline.abs() < ZERO_TOLERANCE {
                    None
                } else {
                    Some(abs_var / baseline)
                };

                rows.push(VarianceRow {
                    period: *period,
                    metric: metric.clone(),
                    baseline,
                    comparison,
                    abs_var,
                    pct_var,
                });
            }
        }

        Ok(VarianceReport {
            baseline_label: config.baseline_label.clone(),
            comparison_label: config.comparison_label.clone(),
            rows,
        })
    }

    /// Build the bridge chart behind [`variance_bridge`].
    fn bridge_decomposition(
        &self,
        target_metric: &str,
        period: PeriodId,
        drivers: &[&str],
        baseline_label: &str,
        comparison_label: &str,
    ) -> Result<BridgeChart> {
        self.validate_units(target_metric)?;
        let baseline_value =
            crate::cell_value(self.baseline, target_metric, &period).ok_or_else(|| {
                Error::missing_data(format!(
                    "Missing baseline value for '{}' @ {}",
                    target_metric, period
                ))
            })?;

        let comparison_value = crate::cell_value(self.comparison, target_metric, &period)
            .ok_or_else(|| {
                Error::missing_data(format!(
                    "Missing comparison value for '{}' @ {}",
                    target_metric, period
                ))
            })?;

        let mut steps = Vec::new();

        for driver in drivers {
            self.validate_units(driver)?;
            if self.baseline.node_value_types.get(*driver)
                != self.baseline.node_value_types.get(target_metric)
            {
                return Err(Error::invalid_input(
                    "Additive bridge drivers must have the target metric type and currency",
                ));
            }
            let base_drv = crate::cell_value(self.baseline, driver, &period).ok_or_else(|| {
                Error::missing_data(format!("Missing baseline driver '{}' @ {}", driver, period))
            })?;

            let cmp_drv = crate::cell_value(self.comparison, driver, &period).ok_or_else(|| {
                Error::missing_data(format!(
                    "Missing comparison driver '{}' @ {}",
                    driver, period
                ))
            })?;

            steps.push(BridgeStep {
                driver: (*driver).to_string(),
                contribution: cmp_drv - base_drv,
            });
        }

        let explained: f64 = steps.iter().map(|step| step.contribution).sum();
        let unexplained = (comparison_value - baseline_value) - explained;

        Ok(BridgeChart {
            target_metric: target_metric.to_string(),
            period,
            baseline_label: baseline_label.to_string(),
            comparison_label: comparison_label.to_string(),
            baseline_value,
            comparison_value,
            steps,
            unexplained,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::HandSetResult;
    use finstack_quant_core::dates::PeriodId;

    #[test]
    fn variance_config_rejects_unknown_keys() {
        let ok = r#"{"baseline_label": "base", "comparison_label": "bank",
            "metrics": ["revenue"], "periods": ["2025Q1"]}"#;
        serde_json::from_str::<VarianceConfig>(ok).expect("documented form parses");
        let extra = r#"{"baseline_label": "base", "comparison_label": "bank",
            "metrics": ["revenue"], "metric": ["ebitda"], "periods": ["2025Q1"]}"#;
        let err = serde_json::from_str::<VarianceConfig>(extra).expect_err("unknown key rejected");
        assert!(err.to_string().contains("metric"), "{err}");
    }

    fn make_results(values: &[(&str, PeriodId, f64)]) -> StatementResult {
        let mut results = StatementResult::new();

        for (node_id, period, value) in values {
            results
                .set_scalar(node_id, *period, *value)
                .expect("finite");
        }

        results
    }

    #[test]
    fn baseline_vs_baseline_yields_zero_variance() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");

        let baseline =
            make_results(&[("revenue", period, 100_000.0), ("ebitda", period, 60_000.0)]);
        let comparison = baseline.clone();

        let config = VarianceConfig::new(
            "baseline",
            "baseline",
            vec!["revenue", "ebitda"],
            vec![period],
        );

        let report =
            run_variance(&baseline, &comparison, &config).expect("variance should succeed");
        assert_eq!(report.rows.len(), 2);

        for row in report.rows {
            assert_eq!(row.abs_var, 0.0);
            // Non-zero baseline with zero delta → Some(0.0).
            assert_eq!(row.pct_var, Some(0.0));
        }
    }

    #[test]
    fn a_cell_without_a_value_is_missing_data() {
        use finstack_quant_statements::builder::ModelBuilder;
        use finstack_quant_statements::evaluator::Evaluator;
        let q1 = PeriodId::quarter(2025, 1).expect("quarter");
        let q2 = PeriodId::quarter(2025, 2).expect("quarter");
        let mut builder = ModelBuilder::new("gap");
        builder.periods("2025Q1..Q2", None).expect("periods");
        builder.value_scalar("revenue", &[(q1, 100.0)]);
        let results = Evaluator::new()
            .evaluate(&builder.build().expect("model"))
            .expect("evaluates");

        let config = VarianceConfig::new("base", "base", vec!["revenue"], vec![q2]);
        let error = run_variance(&results, &results, &config).expect_err("Q2 has no value");
        assert!(
            error.to_string().contains("Missing baseline value"),
            "{error}"
        );
    }

    #[test]
    fn handles_negative_variance_and_pct() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");

        let baseline = make_results(&[("revenue", period, 100.0)]);
        let comparison = make_results(&[("revenue", period, 95.0)]);

        let config = VarianceConfig::new("baseline", "comparison", vec!["revenue"], vec![period]);

        let report =
            run_variance(&baseline, &comparison, &config).expect("variance should succeed");
        assert_eq!(report.rows.len(), 1);

        let row = &report.rows[0];
        assert_eq!(row.abs_var, -5.0);
        let pct = row
            .pct_var
            .expect("pct_var should be defined for non-zero baseline");
        assert!((pct - (-0.05)).abs() < 1e-12);
    }

    #[test]
    fn pct_variance_is_none_when_baseline_is_zero() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");

        let baseline = make_results(&[("revenue", period, 0.0)]);
        let comparison = make_results(&[("revenue", period, 10.0)]);

        let config = VarianceConfig::new("baseline", "comparison", vec!["revenue"], vec![period]);

        let report =
            run_variance(&baseline, &comparison, &config).expect("variance should succeed");
        let row = &report.rows[0];

        // The absolute variance is still meaningful; the ratio is not.
        assert_eq!(row.abs_var, 10.0);
        assert!(row.pct_var.is_none());
    }

    #[test]
    fn bridge_decomposition_reports_unexplained_residual() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");

        let baseline = make_results(&[
            ("ebitda", period, 100.0),
            ("revenue", period, 200.0),
            ("cogs", period, 80.0),
        ]);
        let comparison = make_results(&[
            ("ebitda", period, 110.0),
            ("revenue", period, 210.0),
            ("cogs", period, 75.0),
        ]);

        let chart = variance_bridge(
            &baseline,
            &comparison,
            "ebitda",
            period,
            &["revenue", "cogs"],
            "base",
            "cmp",
        )
        .expect("bridge");

        // Target delta = 10; driver deltas = +10 (revenue) and -5 (cogs).
        let explained: f64 = chart.steps.iter().map(|s| s.contribution).sum();
        assert!((explained - 5.0).abs() < 1e-12);
        assert!(
            (chart.unexplained - 5.0).abs() < 1e-12,
            "unexplained must close the bridge: got {}",
            chart.unexplained
        );
        assert!(
            ((chart.comparison_value - chart.baseline_value) - (explained + chart.unexplained))
                .abs()
                < 1e-12
        );
    }

    #[test]
    fn bridge_decomposition_produces_expected_contributions() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");

        let baseline = make_results(&[
            ("ebitda", period, 100.0),
            ("revenue", period, 200.0),
            ("cogs", period, 80.0),
        ]);

        let comparison = make_results(&[
            ("ebitda", period, 110.0),
            ("revenue", period, 210.0),
            ("cogs", period, 75.0),
        ]);

        let chart = variance_bridge(
            &baseline,
            &comparison,
            "ebitda",
            period,
            &["revenue", "cogs"],
            "baseline",
            "comparison",
        )
        .expect("bridge should succeed");

        assert_eq!(chart.target_metric, "ebitda");
        assert_eq!(chart.baseline_value, 100.0);
        assert_eq!(chart.comparison_value, 110.0);
        assert_eq!(chart.steps.len(), 2);

        assert_eq!(chart.steps[0].driver, "revenue");
        assert!((chart.steps[0].contribution - 10.0).abs() < 1e-12);

        assert_eq!(chart.steps[1].driver, "cogs");
        assert!((chart.steps[1].contribution - (-5.0)).abs() < 1e-12);
    }
}
