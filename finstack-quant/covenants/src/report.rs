//! Self-describing covenant evaluation reports with truthful provenance and validation.

use crate::engine::types::CovenantScope;
use crate::engine::value::{
    ComparisonRounding, CovenantOutcome, CovenantValue, HeadroomOverflow, IndeterminateReason,
    ThresholdSource,
};
use crate::wire::{parse_strict_json, to_canonical_json_string};
use finstack_quant_core::config::ResultsMeta;
use finstack_quant_core::dates::Date;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::wire::serde_label;
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// Cure-period context reported independently of the assessment outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReportCureStatus {
    /// Active breach episode identifier.
    pub episode_id: String,
    /// Date on which the active episode opened.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub breach_date: Date,
    /// Inclusive cure deadline if the captured cure rule permits numerical recovery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub cure_deadline: Option<Date>,
    /// Whether `as_of` falls on or before an active inclusive cure deadline.
    pub in_cure_period: bool,
}

/// Self-describing result of evaluating one covenant on one observation date.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CovenantReport {
    /// Stable machine-readable covenant instance identifier (`Covenant::label`).
    pub covenant_id: String,
    /// Human-readable covenant condition aligned with its effective threshold.
    pub covenant_type: String,
    /// Calendar observation date on which the covenant was assessed.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// Contractual scope of the covenant (`maintenance` or `incurrence`).
    pub scope: CovenantScope,
    /// Explicit evaluation outcome (`passed`/`breached` only for assessed tests).
    pub outcome: CovenantOutcome,
    /// Source actual vs projected classification when supplied by the caller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_actual: Option<bool>,
    /// Observed value when numerically assessed (`None` for indeterminate/unassessed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actual_value: Option<CovenantValue>,
    /// Effective threshold after schedule and lender amendments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold: Option<CovenantValue>,
    /// Source that produced `threshold` (`static`, `schedule`, or `amendment`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold_source: Option<ThresholdSource>,
    /// Relative cushion divided by `|threshold|` (positive => passing buffer).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headroom: Option<f64>,
    /// Signed absolute cushion in the covenant metric's own units and precision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headroom_raw: Option<CovenantValue>,
    /// Overflow classification when headroom arithmetic exceeded representable range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headroom_overflow: Option<HeadroomOverflow>,
    /// Reason when a ratio domain was invalid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indeterminate_reason: Option<IndeterminateReason>,
    /// Missing metric identifier when `outcome` is `Incomplete`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing_metric: Option<String>,
    /// Separate cure-period context when an uncured episode exists on `as_of`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cure_status: Option<ReportCureStatus>,
    /// Agreement rounding actually applied during comparison, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied_rounding: Option<ComparisonRounding>,
    /// Optional caller-supplied source/run identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    /// Applied engine configuration metadata, preserved verbatim on restore (`None` if unknown).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<ResultsMeta>,
    /// Optional human-readable explanation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
}

impl CovenantReport {
    /// Return `Some(true)` for `Passed`, `Some(false)` for `Breached`, and `None`
    /// for all non-assessed/indeterminate outcomes.
    #[must_use]
    pub const fn passed(&self) -> Option<bool> {
        match self.outcome {
            CovenantOutcome::Passed => Some(true),
            CovenantOutcome::Breached => Some(false),
            CovenantOutcome::Indeterminate
            | CovenantOutcome::Inactive
            | CovenantOutcome::Waived
            | CovenantOutcome::Untriggered
            | CovenantOutcome::Incomplete
            | CovenantOutcome::RequiresExternalAssessment => None,
        }
    }

    /// Validate report identifiers, numeric finiteness, and cross-field outcome consistency.
    ///
    /// Does not re-run the underlying financial assessment.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when identifiers are blank, numbers are
    /// non-finite, or field presence conflicts with `outcome` or sibling fields.
    pub fn validate(&self) -> Result<()> {
        if self.covenant_id.trim().is_empty() || self.covenant_type.trim().is_empty() {
            return Err(Error::Validation(
                "covenant report covenant_id and covenant_type must not be empty".into(),
            ));
        }
        if let Some(source_id) = &self.source_id
            && source_id.trim().is_empty()
        {
            return Err(Error::Validation(
                "covenant report source_id must not be empty when specified".into(),
            ));
        }
        if let Some(v) = &self.actual_value {
            v.validate()?;
        }
        if let Some(t) = &self.threshold {
            t.validate()?;
        }
        if let Some(hr) = &self.headroom_raw {
            hr.validate()?;
        }
        if self.headroom.is_some_and(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "covenant report headroom must be finite".into(),
            ));
        }
        if self.threshold.is_some() != self.threshold_source.is_some() {
            return Err(Error::Validation(
                "covenant report threshold and threshold_source must both be present or both absent"
                    .into(),
            ));
        }
        if let (Some(v), Some(t)) = (&self.actual_value, &self.threshold)
            && !v.same_domain(t)
        {
            return Err(Error::Validation(
                "covenant report actual_value and threshold domains do not match".into(),
            ));
        }
        if let Some(rounding) = &self.applied_rounding {
            rounding.validate()?;
        }
        if let (Some(hr), Some(t)) = (&self.headroom_raw, &self.threshold) {
            let expected_threshold = match &self.applied_rounding {
                Some(rounding) => rounding.apply(*t)?,
                None => *t,
            };
            if !hr.same_domain(&expected_threshold) {
                return Err(Error::Validation(
                    "covenant report headroom_raw and threshold domains do not match".into(),
                ));
            }
        }
        if let Some(cure) = &self.cure_status {
            if cure.episode_id.trim().is_empty() {
                return Err(Error::Validation(
                    "covenant report cure_status episode_id must not be empty".into(),
                ));
            }
            if cure.cure_deadline.is_some_and(|d| d < cure.breach_date) {
                return Err(Error::Validation(
                    "covenant report cure_deadline precedes breach_date".into(),
                ));
            }
            if cure.in_cure_period && !cure.cure_deadline.is_some_and(|d| self.as_of <= d) {
                return Err(Error::Validation(
                    "covenant report in_cure_period is true outside the cure deadline".into(),
                ));
            }
        }
        if self.headroom_overflow == Some(HeadroomOverflow::AbsoluteAndRelative)
            && (self.headroom_raw.is_some() || self.headroom.is_some())
        {
            return Err(Error::Validation(
                "absolute_and_relative headroom overflow must omit headroom and headroom_raw"
                    .into(),
            ));
        }
        if self.headroom_overflow == Some(HeadroomOverflow::RelativeOnly)
            && (self.headroom_raw.is_none() || self.headroom.is_some())
        {
            return Err(Error::Validation(
                "relative_only headroom overflow must retain headroom_raw and omit headroom".into(),
            ));
        }

        match self.outcome {
            CovenantOutcome::Passed => {
                if self.actual_value.is_none()
                    || self.threshold.is_none()
                    || self.indeterminate_reason.is_some()
                    || self.missing_metric.is_some()
                {
                    return Err(Error::Validation(
                        "passed report requires actual_value and threshold and must omit indeterminate_reason and missing_metric".into(),
                    ));
                }
            }
            CovenantOutcome::Breached => {
                if self.threshold.is_none() || self.missing_metric.is_some() {
                    return Err(Error::Validation(
                        "breached report requires threshold and must omit missing_metric".into(),
                    ));
                }
                if self.indeterminate_reason.is_some() {
                    if self.actual_value.is_some()
                        || self.headroom.is_some()
                        || self.headroom_raw.is_some()
                        || self.headroom_overflow.is_some()
                    {
                        return Err(Error::Validation(
                            "indeterminate breach report must omit actual_value and headroom fields".into(),
                        ));
                    }
                } else if self.actual_value.is_none() {
                    return Err(Error::Validation(
                        "numeric breached report requires actual_value".into(),
                    ));
                }
            }
            CovenantOutcome::Indeterminate => {
                if self.indeterminate_reason.is_none()
                    || self.actual_value.is_some()
                    || self.headroom.is_some()
                    || self.headroom_raw.is_some()
                    || self.headroom_overflow.is_some()
                    || self.missing_metric.is_some()
                {
                    return Err(Error::Validation(
                        "indeterminate report requires indeterminate_reason and must omit actual_value, headroom, and missing_metric".into(),
                    ));
                }
            }
            CovenantOutcome::Incomplete => {
                let Some(missing) = &self.missing_metric else {
                    return Err(Error::Validation(
                        "incomplete report requires missing_metric".into(),
                    ));
                };
                if missing.trim().is_empty()
                    || self.actual_value.is_some()
                    || self.headroom.is_some()
                    || self.headroom_raw.is_some()
                    || self.headroom_overflow.is_some()
                    || self.indeterminate_reason.is_some()
                {
                    return Err(Error::Validation(
                        "incomplete report requires non-blank missing_metric and must omit numeric assessment fields".into(),
                    ));
                }
            }
            CovenantOutcome::Inactive
            | CovenantOutcome::Waived
            | CovenantOutcome::Untriggered
            | CovenantOutcome::RequiresExternalAssessment => {
                if self.actual_value.is_some()
                    || self.headroom.is_some()
                    || self.headroom_raw.is_some()
                    || self.headroom_overflow.is_some()
                    || self.indeterminate_reason.is_some()
                    || self.missing_metric.is_some()
                {
                    return Err(Error::Validation(
                        "unassessed report must omit actual_value, headroom, indeterminate_reason, and missing_metric".into(),
                    ));
                }
            }
        }
        Ok(())
    }

    /// Parse and validate a `CovenantReport` from strict JSON text, preserving provenance.
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON representation of the report.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, unknown fields, or inconsistent fields.
    pub fn from_json(json: &str) -> Result<Self> {
        let report: Self = parse_strict_json(json, "CovenantReport")?;
        report.validate()?;
        Ok(report)
    }

    /// Serialize this validated report to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if validation or canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        to_canonical_json_string(self)
    }

    /// Export this report as a single-row [`TableEnvelope`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if report validation or table assembly fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        let mut columns = CovenantReportColumns::with_capacity(1);
        columns.push(self)?;
        columns.finish(Vec::new(), Some(vec![self.covenant_id.clone()]))
    }
}

/// Export keyed covenant reports in caller order, preserving each report key.
///
/// # Arguments
///
/// * `reports` - Ordered covenant instance keys and their evaluation reports.
///
/// # Errors
///
/// Returns a validation error if any report is invalid or table construction fails.
pub fn reports_table<'a>(
    reports: impl IntoIterator<Item = (&'a str, &'a CovenantReport)>,
) -> Result<TableEnvelope> {
    let reports = reports.into_iter();
    let capacity = reports.size_hint().0;
    let mut keys = Vec::with_capacity(capacity);
    let mut columns = CovenantReportColumns::with_capacity(capacity);
    for (key, report) in reports {
        report.validate()?;
        keys.push(key.to_owned());
        columns.push(report)?;
    }
    columns.finish(
        vec![TableColumn::new("covenant", TableColumnData::String(keys))],
        None,
    )
}

pub(crate) struct CovenantReportColumns {
    covenant_types: Vec<String>,
    as_of: Vec<String>,
    scopes: Vec<String>,
    outcomes: Vec<String>,
    passed: Vec<Option<bool>>,
    is_actual: Vec<Option<bool>>,
    actual_values: Vec<Option<f64>>,
    thresholds: Vec<Option<f64>>,
    threshold_sources: Vec<Option<String>>,
    headrooms: Vec<Option<f64>>,
    headrooms_raw: Vec<Option<f64>>,
    currencies: Vec<Option<String>>,
    headroom_overflows: Vec<Option<String>>,
    indeterminate_reasons: Vec<Option<String>>,
    missing_metrics: Vec<Option<String>>,
    in_cure_period: Vec<Option<bool>>,
    details: Vec<Option<String>>,
}

impl CovenantReportColumns {
    pub(crate) fn with_capacity(rows: usize) -> Self {
        Self {
            covenant_types: Vec::with_capacity(rows),
            as_of: Vec::with_capacity(rows),
            scopes: Vec::with_capacity(rows),
            outcomes: Vec::with_capacity(rows),
            passed: Vec::with_capacity(rows),
            is_actual: Vec::with_capacity(rows),
            actual_values: Vec::with_capacity(rows),
            thresholds: Vec::with_capacity(rows),
            threshold_sources: Vec::with_capacity(rows),
            headrooms: Vec::with_capacity(rows),
            headrooms_raw: Vec::with_capacity(rows),
            currencies: Vec::with_capacity(rows),
            headroom_overflows: Vec::with_capacity(rows),
            indeterminate_reasons: Vec::with_capacity(rows),
            missing_metrics: Vec::with_capacity(rows),
            in_cure_period: Vec::with_capacity(rows),
            details: Vec::with_capacity(rows),
        }
    }

    pub(crate) fn push(&mut self, report: &CovenantReport) -> Result<()> {
        self.covenant_types.push(report.covenant_type.clone());
        self.as_of.push(report.as_of.to_string());
        self.scopes.push(serde_label(&report.scope)?);
        self.outcomes.push(serde_label(&report.outcome)?);
        self.passed.push(report.passed());
        self.is_actual.push(report.is_actual);
        self.actual_values.push(
            report
                .actual_value
                .as_ref()
                .map(CovenantValue::to_f64_checked)
                .transpose()?,
        );
        self.thresholds.push(
            report
                .threshold
                .as_ref()
                .map(CovenantValue::to_f64_checked)
                .transpose()?,
        );
        self.threshold_sources.push(
            report
                .threshold_source
                .as_ref()
                .map(serde_label)
                .transpose()?,
        );
        self.headrooms.push(report.headroom);
        self.headrooms_raw.push(
            report
                .headroom_raw
                .as_ref()
                .map(CovenantValue::to_f64_checked)
                .transpose()?,
        );
        self.currencies.push(
            report
                .threshold
                .or(report.actual_value)
                .and_then(|v| v.currency())
                .map(|c| c.to_string()),
        );
        self.headroom_overflows.push(
            report
                .headroom_overflow
                .as_ref()
                .map(serde_label)
                .transpose()?,
        );
        self.indeterminate_reasons.push(
            report
                .indeterminate_reason
                .as_ref()
                .map(serde_label)
                .transpose()?,
        );
        self.missing_metrics.push(report.missing_metric.clone());
        self.in_cure_period
            .push(report.cure_status.as_ref().map(|c| c.in_cure_period));
        self.details.push(report.details.clone());
        Ok(())
    }

    pub(crate) fn finish(
        self,
        mut columns: Vec<TableColumn>,
        covenant_ids: Option<Vec<String>>,
    ) -> Result<TableEnvelope> {
        if let Some(ids) = covenant_ids {
            columns.push(TableColumn::new(
                "covenant_id",
                TableColumnData::String(ids),
            ));
        }
        columns.extend([
            TableColumn::new(
                "covenant_type",
                TableColumnData::String(self.covenant_types),
            ),
            TableColumn::new("as_of", TableColumnData::String(self.as_of)),
            TableColumn::new("scope", TableColumnData::String(self.scopes)),
            TableColumn::new("outcome", TableColumnData::String(self.outcomes)),
            TableColumn::new("passed", TableColumnData::NullableBoolean(self.passed)),
            TableColumn::new(
                "is_actual",
                TableColumnData::NullableBoolean(self.is_actual),
            ),
            TableColumn::new(
                "actual_value",
                TableColumnData::NullableFloat64(self.actual_values),
            ),
            TableColumn::new(
                "threshold",
                TableColumnData::NullableFloat64(self.thresholds),
            ),
            TableColumn::new(
                "threshold_source",
                TableColumnData::NullableString(self.threshold_sources),
            ),
            TableColumn::new("headroom", TableColumnData::NullableFloat64(self.headrooms)),
            TableColumn::new(
                "headroom_raw",
                TableColumnData::NullableFloat64(self.headrooms_raw),
            ),
            TableColumn::new("currency", TableColumnData::NullableString(self.currencies)),
            TableColumn::new(
                "headroom_overflow",
                TableColumnData::NullableString(self.headroom_overflows),
            ),
            TableColumn::new(
                "indeterminate_reason",
                TableColumnData::NullableString(self.indeterminate_reasons),
            ),
            TableColumn::new(
                "missing_metric",
                TableColumnData::NullableString(self.missing_metrics),
            ),
            TableColumn::new(
                "in_cure_period",
                TableColumnData::NullableBoolean(self.in_cure_period),
            ),
            TableColumn::new("details", TableColumnData::NullableString(self.details)),
        ]);
        TableEnvelope::new(columns, Default::default())
    }
}
