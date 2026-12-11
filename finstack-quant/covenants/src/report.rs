//! Covenant report types and structures.
//!
//! [`CovenantReport`] is the serializable result of a single covenant
//! evaluation, carrying pass/fail status, actual and threshold values,
//! headroom, and optional details.

use finstack_quant_core::Result;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use serde::{Deserialize, Serialize};

/// Covenant check result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CovenantReport {
    /// Type of covenant being checked
    pub covenant_type: String,

    /// Stable machine-readable covenant instance identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub covenant_id: Option<String>,

    /// Whether the covenant passed
    pub passed: bool,

    /// Actual value of the metric
    pub actual_value: Option<f64>,

    /// Required threshold
    pub threshold: Option<f64>,

    /// Details or explanation
    pub details: Option<String>,

    /// Cushion relative to threshold (positive => passing buffer)
    pub headroom: Option<f64>,

    /// Signed cushion in the covenant metric's own units when numerically meaningful.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headroom_raw: Option<f64>,

    /// Audit stamp: numeric mode and rounding context of the configuration in
    /// force. Engine reports echo the engine's
    /// [`CovenantEngine::with_config`](crate::CovenantEngine::with_config)
    /// configuration; hand-built reports carry the default configuration.
    #[serde(default)]
    pub meta: finstack_quant_core::config::ResultsMeta,
}

impl CovenantReport {
    fn new(covenant_type: &str, passed: bool) -> Self {
        Self {
            covenant_type: covenant_type.to_string(),
            covenant_id: None,
            passed,
            actual_value: None,
            threshold: None,
            details: None,
            headroom: None,
            headroom_raw: None,
            meta: finstack_quant_core::config::results_meta(
                &finstack_quant_core::config::FinstackConfig::default(),
            ),
        }
    }

    /// Create a passing covenant report.
    pub fn passed(covenant_type: &str) -> Self {
        Self::new(covenant_type, true)
    }

    /// Create a failing covenant report.
    pub fn failed(covenant_type: &str) -> Self {
        Self::new(covenant_type, false)
    }

    /// Attach the stable covenant identifier.
    #[must_use]
    pub fn with_covenant_id(mut self, id: &str) -> Self {
        self.covenant_id = Some(id.to_string());
        self
    }

    /// Add actual value to the report.
    #[must_use]
    pub fn with_actual(mut self, value: f64) -> Self {
        self.actual_value = Some(value);
        self
    }

    /// Add threshold to the report.
    #[must_use]
    pub fn with_threshold(mut self, threshold: f64) -> Self {
        self.threshold = Some(threshold);
        self
    }

    /// Add details to the report.
    #[must_use]
    pub fn with_details(mut self, details: &str) -> Self {
        self.details = Some(details.to_string());
        self
    }

    /// Attach headroom (positive = cushion, negative = deficit).
    #[must_use]
    pub fn with_headroom(mut self, headroom: f64) -> Self {
        self.headroom = Some(headroom);
        self
    }

    /// Export this report as one row, with its stable covenant ID when present.
    ///
    /// # Errors
    /// Returns a validation error if the columns cannot form a table.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let mut columns = CovenantReportColumns::with_capacity(1);
        columns.push(self);
        columns.finish(Vec::new(), Some(vec![self.covenant_id.clone()]))
    }
}

/// Export keyed covenant reports in caller order, preserving each report key.
///
/// # Arguments
/// * `reports` - Ordered covenant instance keys and their evaluation reports. An
///   empty input returns the standard column schema with no rows.
///
/// # Errors
/// Returns a validation error if the columns cannot form a table.
pub fn reports_table<'a>(
    reports: impl IntoIterator<Item = (&'a str, &'a CovenantReport)>,
) -> Result<TableEnvelope> {
    let reports = reports.into_iter();
    let capacity = reports.size_hint().0;
    let mut keys = Vec::with_capacity(capacity);
    let mut columns = CovenantReportColumns::with_capacity(capacity);
    for (key, report) in reports {
        keys.push(key.to_owned());
        columns.push(report);
    }
    columns.finish(
        vec![TableColumn::new("covenant", TableColumnData::String(keys))],
        None,
    )
}

pub(crate) struct CovenantReportColumns {
    covenant_types: Vec<String>,
    passed: Vec<bool>,
    actual_values: Vec<Option<f64>>,
    thresholds: Vec<Option<f64>>,
    headrooms: Vec<Option<f64>>,
    headrooms_raw: Vec<Option<f64>>,
    details: Vec<Option<String>>,
}

impl CovenantReportColumns {
    pub(crate) fn with_capacity(rows: usize) -> Self {
        Self {
            covenant_types: Vec::with_capacity(rows),
            passed: Vec::with_capacity(rows),
            actual_values: Vec::with_capacity(rows),
            thresholds: Vec::with_capacity(rows),
            headrooms: Vec::with_capacity(rows),
            headrooms_raw: Vec::with_capacity(rows),
            details: Vec::with_capacity(rows),
        }
    }

    pub(crate) fn push(&mut self, report: &CovenantReport) {
        self.covenant_types.push(report.covenant_type.clone());
        self.passed.push(report.passed);
        self.actual_values.push(report.actual_value);
        self.thresholds.push(report.threshold);
        self.headrooms.push(report.headroom);
        self.headrooms_raw.push(report.headroom_raw);
        self.details.push(report.details.clone());
    }

    pub(crate) fn finish(
        self,
        mut columns: Vec<TableColumn>,
        covenant_ids: Option<Vec<Option<String>>>,
    ) -> Result<TableEnvelope> {
        columns.push(TableColumn::new(
            "covenant_type",
            TableColumnData::String(self.covenant_types),
        ));
        if let Some(covenant_ids) = covenant_ids {
            columns.push(TableColumn::new(
                "covenant_id",
                TableColumnData::NullableString(covenant_ids),
            ));
        }
        columns.extend([
            TableColumn::new("passed", TableColumnData::Boolean(self.passed)),
            TableColumn::new(
                "actual_value",
                TableColumnData::NullableFloat64(self.actual_values),
            ),
            TableColumn::new(
                "threshold",
                TableColumnData::NullableFloat64(self.thresholds),
            ),
            TableColumn::new("headroom", TableColumnData::NullableFloat64(self.headrooms)),
            TableColumn::new(
                "headroom_raw",
                TableColumnData::NullableFloat64(self.headrooms_raw),
            ),
            TableColumn::new("details", TableColumnData::NullableString(self.details)),
        ]);
        TableEnvelope::new(columns, Default::default())
    }
}
