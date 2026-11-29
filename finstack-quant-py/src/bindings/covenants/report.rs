//! `CovenantReport` Python wrapper.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::tabular_methods;
use crate::bindings::table_builders::TableBuilder;
use finstack_quant_covenants::CovenantReport;
use pyo3::prelude::*;

/// Shared outcome columns for scalar, keyed, and dated covenant reports.
pub(super) struct CovenantReportColumns {
    covenant_types: Vec<String>,
    passed: Vec<bool>,
    actual_values: Vec<Option<f64>>,
    thresholds: Vec<Option<f64>>,
    headrooms: Vec<Option<f64>>,
    headrooms_raw: Vec<Option<f64>>,
    details: Vec<Option<String>>,
}

impl CovenantReportColumns {
    pub(super) fn with_capacity(rows: usize) -> Self {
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

    pub(super) fn push(&mut self, report: &CovenantReport) {
        self.covenant_types.push(report.covenant_type.clone());
        self.passed.push(report.passed);
        self.actual_values.push(report.actual_value);
        self.thresholds.push(report.threshold);
        self.headrooms.push(report.headroom);
        self.headrooms_raw.push(report.headroom_raw);
        self.details.push(report.details.clone());
    }

    pub(super) fn build(
        self,
        prefix: TableBuilder,
        covenant_ids: Option<Vec<Option<String>>>,
    ) -> PyResult<PyArrowTable> {
        let mut table = prefix.utf8("covenant_type", self.covenant_types)?;
        if let Some(covenant_ids) = covenant_ids {
            table = table.nullable_utf8("covenant_id", covenant_ids)?;
        }
        table
            .bool("passed", self.passed)?
            .nullable_f64("actual_value", self.actual_values)?
            .nullable_f64("threshold", self.thresholds)?
            .nullable_f64("headroom", self.headrooms)?
            .nullable_f64("headroom_raw", self.headrooms_raw)?
            .nullable_utf8("details", self.details)?
            .build()
    }
}

/// Result of a single covenant evaluation.
///
/// Carries pass/fail status, the tested value against its threshold, the
/// headroom (positive is cushion, negative is deficit), an optional
/// human-readable explanation, and the audit stamp (numeric mode, rounding
/// context, FX policy) in force when the covenant was evaluated.
///
/// Construct via ``CovenantEngine.evaluate`` or
/// ``from_json``. Two reports compare equal when every field, including the
/// audit stamp, is equal.
#[pyclass(
    name = "CovenantReport",
    module = "finstack_quant.covenants",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyCovenantReport {
    pub(crate) inner: CovenantReport,
}

crate::bindings::macros::wire_methods!(
    PyCovenantReport,
    finstack_quant_covenants::CovenantReport,
    "CovenantReport"
);
crate::bindings::macros::py_getters!(PyCovenantReport |s| {
    /// Human-readable description of the covenant being tested
    /// (e.g. ``"Debt/EBITDA <= 5.00x"``).
    covenant_type -> &str = &s.inner.covenant_type;

    /// Stable machine-readable covenant instance identifier, or ``None`` when
    /// the report was produced without one.
    covenant_id -> Option<&str> = s.inner.covenant_id.as_deref();

    /// ``True`` when the covenant passed.
    ///
    /// Inactive covenants, unmet springing conditions, and full waivers also
    /// report ``True``; :attr:`details` carries the reason.
    passed -> bool = s.inner.passed;

    /// Tested metric value, or ``None`` when the covenant was not evaluated
    /// numerically (inactive, waived, or springing condition unmet).
    actual_value -> Option<f64> = s.inner.actual_value;

    /// Threshold the metric was tested against, or ``None`` when no numeric
    /// test was applied.
    threshold -> Option<f64> = s.inner.threshold;

    /// Explanation of the outcome, or ``None``.
    details -> Option<&str> = s.inner.details.as_deref();

    /// Cushion relative to the threshold: positive is a passing buffer,
    /// negative a deficit. ``None`` when no numeric test was applied.
    headroom -> Option<f64> = s.inner.headroom;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._report", "CovenantReport.headroom_raw")]
    headroom_raw -> Option<f64> = s.inner.headroom_raw;
});

#[pymethods]
impl PyCovenantReport {
    /// Audit stamp as a dict: numeric mode, rounding context, and FX policy in
    /// force for this evaluation.
    #[getter]
    fn meta<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.meta)
    }

    fn __repr__(&self) -> String {
        fn opt(value: Option<f64>) -> String {
            value.map_or("None".to_string(), |v| v.to_string())
        }
        format!(
            "CovenantReport(covenant_id={}, covenant_type={:?}, passed={}, actual_value={}, threshold={}, headroom={})",
            self.inner
                .covenant_id
                .as_deref()
                .map_or("None".to_string(), |id| format!("{id:?}")),
            self.inner.covenant_type,
            if self.inner.passed { "True" } else { "False" },
            opt(self.inner.actual_value),
            opt(self.inner.threshold),
            opt(self.inner.headroom),
        )
    }
}

impl PyCovenantReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let mut columns = CovenantReportColumns::with_capacity(1);
        columns.push(&self.inner);
        columns.build(
            TableBuilder::new(),
            Some(vec![self.inner.covenant_id.clone()]),
        )
    }
}

tabular_methods!(PyCovenantReport);
