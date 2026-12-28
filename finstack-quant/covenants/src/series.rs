//! Dated metric observations for covenant series evaluation and forecasting.

use crate::engine::{CovenantEngine, CovenantScope, CovenantSpec, CovenantValue};
use crate::forward::{
    BatchCovenantForecast, CovenantForecast, CovenantForecastConfig, ModelTimeSeries,
    forecast_breaches_generic, forecast_covenant_generic,
};
use crate::metric::CovenantMetricSource;
use crate::report::{CovenantReport, CovenantReportColumns};
use crate::wire::{parse_strict_json, to_canonical_json_string};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::dates::{Date, PeriodId, PeriodKind};
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, InputError, Result};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Covenant metric values observed or projected on one calendar date.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatedMetrics {
    /// Covenant test date the metric values belong to.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Optional actual/projected classification supplied by the source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_actual: Option<bool>,
    /// Typed metric values keyed by exact non-blank metric identifier.
    pub metrics: IndexMap<String, CovenantValue>,
}

impl DatedMetrics {
    /// Validate that metric keys are non-blank (values are validated on read).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if any metric key is empty or whitespace.
    pub fn validate(&self) -> Result<()> {
        for key in self.metrics.keys() {
            if key.trim().is_empty() {
                return Err(Error::Validation("Metric key must not be empty".into()));
            }
        }
        Ok(())
    }

    /// Parse and validate `DatedMetrics` from strict JSON text (rejects duplicate keys).
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON representation of one dated metrics row.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, unknown fields, or blank metric keys.
    pub fn from_json(json: &str) -> Result<Self> {
        let value: Self = parse_strict_json(json, "DatedMetrics")?;
        value.validate()?;
        Ok(value)
    }

    /// Serialize this dated row to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if validation or canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        to_canonical_json_string(self)
    }
}

/// Covenant reports produced for one test date of a series evaluation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatedCovenantReports {
    /// Test date the covenants were evaluated on.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// Source actual/projected classification carried forward from the observation row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_actual: Option<bool>,
    /// Reports keyed by stable covenant instance key, in engine order.
    pub reports: IndexMap<String, CovenantReport>,
}

impl DatedCovenantReports {
    /// Validate all contained reports and date consistency.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if any report is invalid or disagrees with `as_of` / `is_actual`.
    pub fn validate(&self) -> Result<()> {
        for (key, report) in &self.reports {
            report.validate()?;
            if report.covenant_id != *key || report.as_of != self.as_of {
                return Err(Error::Validation(format!(
                    "dated report entry '{key}' disagrees with report covenant_id or as_of"
                )));
            }
            if report.is_actual != self.is_actual {
                return Err(Error::Validation(format!(
                    "dated report entry '{key}' is_actual disagrees with row classification"
                )));
            }
        }
        Ok(())
    }

    /// Parse and validate `DatedCovenantReports` from strict JSON text.
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON representation of one dated report row.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, unknown fields, or inconsistent reports.
    pub fn from_json(json: &str) -> Result<Self> {
        let value: Self = parse_strict_json(json, "DatedCovenantReports")?;
        value.validate()?;
        Ok(value)
    }

    /// Serialize this dated report row to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if validation or canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        to_canonical_json_string(self)
    }

    /// Export one row per test date and covenant, preserving series and engine order.
    ///
    /// # Arguments
    ///
    /// * `series` - Dated covenant reports in evaluation order.
    ///
    /// # Errors
    ///
    /// Returns a validation error if any report fails validation or table assembly fails.
    pub fn to_table(series: &[Self]) -> Result<TableEnvelope> {
        let capacity = series.iter().map(|dated| dated.reports.len()).sum();
        let mut keys = Vec::with_capacity(capacity);
        let mut columns = CovenantReportColumns::with_capacity(capacity);
        for dated in series {
            dated.validate()?;
            for (key, report) in &dated.reports {
                keys.push(key.clone());
                columns.push(report)?;
            }
        }
        columns.finish(
            vec![TableColumn::new("covenant", TableColumnData::String(keys))],
            None,
        )
    }
}

/// Dated metric observations exposed as a [`ModelTimeSeries`].
///
/// Each observation date maps strictly to its daily [`PeriodId`]. Lookups check
/// both `PeriodKind::Daily` and exact membership in the stored map.
#[derive(Debug, Clone, PartialEq)]
pub struct DatedMetricSeries {
    periods: Vec<PeriodId>,
    values: FxHashMap<PeriodId, (Option<bool>, IndexMap<String, CovenantValue>)>,
}

impl DatedMetricSeries {
    /// Build a sorted, duplicate-free series from dated metric rows.
    ///
    /// # Arguments
    ///
    /// * `observations` - Non-empty rows in any order; sorted ascending by date.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `observations` is empty, dates repeat, or
    /// any metric key is blank.
    pub fn new(mut observations: Vec<DatedMetrics>) -> Result<Self> {
        if observations.is_empty() {
            return Err(Error::Validation(
                "metric series must contain at least one dated row".to_string(),
            ));
        }
        observations.sort_by_key(|row| row.date);
        let mut periods = Vec::with_capacity(observations.len());
        let mut values =
            FxHashMap::with_capacity_and_hasher(observations.len(), Default::default());
        for row in observations {
            row.validate()?;
            let period = PeriodId::day(row.date.year(), row.date.ordinal())?;
            if values
                .insert(period, (row.is_actual, row.metrics))
                .is_some()
            {
                return Err(Error::Validation(format!(
                    "metric series contains duplicate date {}",
                    row.date
                )));
            }
            periods.push(period);
        }
        Ok(Self { periods, values })
    }

    /// All daily periods in ascending date order.
    #[must_use]
    pub fn periods(&self) -> &[PeriodId] {
        &self.periods
    }

    /// Periods classified as projected (`is_actual == Some(false)` or unclassified `None`).
    #[must_use]
    pub fn projected_periods(&self) -> Vec<PeriodId> {
        self.periods
            .iter()
            .copied()
            .filter(|p| {
                self.values
                    .get(p)
                    .is_some_and(|(is_actual, _)| *is_actual != Some(true))
            })
            .collect()
    }
}

impl ModelTimeSeries for DatedMetricSeries {
    fn get_metric(&self, node_id: &str, period: &PeriodId) -> Result<Option<CovenantValue>> {
        if period.kind() != PeriodKind::Daily {
            return Err(Error::Validation(format!(
                "period {period} has frequency {}; dated metric series requires daily periods",
                period.kind()
            )));
        }
        let Some((_, metrics)) = self.values.get(period) else {
            return Err(Error::Validation(format!(
                "period {period} is not present in this metric series"
            )));
        };
        Ok(metrics.get(node_id).copied())
    }

    fn period_end_date(&self, period: &PeriodId) -> Result<Date> {
        if period.kind() != PeriodKind::Daily {
            return Err(Error::Validation(format!(
                "period {period} has frequency {}; dated metric series requires daily periods",
                period.kind()
            )));
        }
        if !self.values.contains_key(period) {
            return Err(Error::Validation(format!(
                "period {period} is not present in this metric series"
            )));
        }
        Date::from_ordinal_date(period.year(), period.index())
            .map_err(|error| Error::Validation(error.to_string()))
    }

    fn period_start_date(&self, period: &PeriodId) -> Result<Date> {
        self.period_end_date(period)
    }

    fn period_is_actual(&self, period: &PeriodId) -> Result<Option<bool>> {
        if period.kind() != PeriodKind::Daily {
            return Err(Error::Validation(format!(
                "period {period} has frequency {}; dated metric series requires daily periods",
                period.kind()
            )));
        }
        self.values
            .get(period)
            .map(|(is_actual, _)| *is_actual)
            .ok_or_else(|| {
                Error::Validation(format!(
                    "period {period} is not present in this metric series"
                ))
            })
    }
}

/// Forecast one covenant over the projected dates of a [`DatedMetricSeries`].
///
/// # Arguments
///
/// * `covenant` - Validated covenant specification.
/// * `series` - Dated metric observations (sorted, unique daily dates).
/// * `config` - Explicit forecast mode, scope, and optional alert cutoff.
///
/// # Errors
///
/// Returns [`Error::Validation`] if no projected periods exist, config or terms
/// are invalid, or observations are invalid; returns [`Error::Computation`] on
/// numerical failure.
pub fn forecast_covenant(
    covenant: &CovenantSpec,
    series: &DatedMetricSeries,
    config: CovenantForecastConfig,
) -> Result<CovenantForecast> {
    let projected = series.projected_periods();
    forecast_covenant_generic(covenant, series, &projected, config)
}

/// Forecast every covenant in `config.scope` over the projected dates of a [`DatedMetricSeries`].
///
/// # Arguments
///
/// * `engine` - Valid covenant engine.
/// * `series` - Dated metric observations.
/// * `config` - Explicit scope, mode, and optional alert cutoff.
///
/// # Errors
///
/// Returns [`Error::Validation`] if no projected periods exist, engine/config/data
/// are invalid, and [`Error::Computation`] on numerical failure.
pub fn forecast_breaches(
    engine: &CovenantEngine,
    series: &DatedMetricSeries,
    config: CovenantForecastConfig,
) -> Result<BatchCovenantForecast> {
    let projected = series.projected_periods();
    forecast_breaches_generic(engine, series, &projected, config)
}

struct RowMetricSource<'a>(&'a IndexMap<String, CovenantValue>);

impl CovenantMetricSource for RowMetricSource<'_> {
    fn get_metric(&self, metric: &crate::metric::CovenantMetricId) -> Result<CovenantValue> {
        self.0
            .get(metric.as_str())
            .copied()
            .ok_or_else(|| InputError::NotFound {
                id: format!("metric:{}", metric.as_str()),
            })
            .map_err(Into::into)
    }
}

impl CovenantEngine {
    /// Evaluate the engine in `scope` across sorted, unique dated metric rows (read-only).
    ///
    /// Always validates the engine even when `observations` is empty (returning
    /// empty coverage). Preserves `is_actual` classification and surfaces missing
    /// required observations as `CovenantOutcome::Incomplete`.
    ///
    /// # Arguments
    ///
    /// * `observations` - Dated metric rows (sorted chronologically; duplicates rejected).
    /// * `scope` - Explicit `Maintenance` or `Incurrence` testing scope.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if the engine is invalid, dates repeat,
    /// metric keys are blank, or a read observation is invalid.
    pub fn evaluate_series(
        &self,
        observations: &[DatedMetrics],
        scope: CovenantScope,
    ) -> Result<Vec<DatedCovenantReports>> {
        self.validate()?;
        if observations.is_empty() {
            return Ok(Vec::new());
        }
        let series = DatedMetricSeries::new(observations.to_vec())?;
        series
            .periods()
            .iter()
            .map(|pid| {
                let date = series.period_end_date(pid)?;
                let (is_actual, metrics) = &series.values[pid];
                let source = RowMetricSource(metrics);
                let specs = self
                    .applicable_specs(date)
                    .iter()
                    .filter(|s| s.covenant.scope == scope);
                Ok(DatedCovenantReports {
                    as_of: date,
                    is_actual: *is_actual,
                    reports: self.evaluate_specs(specs, &source, date, *is_actual)?,
                })
            })
            .collect()
    }
}
