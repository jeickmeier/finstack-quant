//! Python wrapper for the coverage report of a model under construction
//! (`finstack_quant_statements::coverage`).

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{serde_getters, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_statements::coverage::{ItemStatus, MappingReport, MetricStatus};
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.statements._coverage", "MappingReport")]
#[pyclass(
    name = "MappingReport",
    module = "finstack_quant.statements",
    eq,
    frozen
)]
#[derive(Clone, PartialEq)]
pub struct PyMappingReport {
    pub(crate) inner: MappingReport,
}

impl PyMappingReport {
    pub(crate) fn from_inner(inner: MappingReport) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyMappingReport,
    MappingReport,
    "MappingReport",
    module = "finstack_quant.statements._coverage"
);

serde_getters!(
    PyMappingReport(
        "MappingReport",
        module = "finstack_quant.statements._coverage"
    ) | s
        | {
            taxonomy = &s.inner.taxonomy;
            items = &s.inner.items;
            metrics = &s.inner.metrics;
            unmapped = &s.inner.unmapped;
            findings = &s.inner.findings;
        }
);

#[pymethods]
impl PyMappingReport {
    #[doc = pydoc!("finstack_quant.statements._coverage", "MappingReport.to_items_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_items_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(
            &self
                .inner
                .to_items_table()
                .map_err(crate::errors::core_to_py)?,
        )
    }

    #[doc = pydoc!("finstack_quant.statements._coverage", "MappingReport.to_metrics_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_metrics_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(
            &self
                .inner
                .to_metrics_table()
                .map_err(crate::errors::core_to_py)?,
        )
    }

    #[doc = pydoc!("finstack_quant.statements._coverage", "MappingReport.to_unmapped_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_unmapped_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_unmapped_table().map_err(core_to_py)?)
    }

    #[doc = pydoc!("finstack_quant.statements._coverage", "MappingReport.to_findings_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_findings_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(
            &self
                .inner
                .to_findings_table()
                .map_err(crate::errors::core_to_py)?,
        )
    }

    fn __repr__(&self) -> String {
        let count = |status: MetricStatus| {
            self.inner
                .metrics
                .iter()
                .filter(|metric| metric.status == status)
                .count()
        };
        format!(
            "MappingReport(items={}, missing={}, available={}, no_data={}, blocked={}, \
             unmapped={}, findings={})",
            self.inner.items.len(),
            self.inner
                .items
                .iter()
                .filter(|item| item.status == ItemStatus::Missing)
                .count(),
            count(MetricStatus::Available),
            count(MetricStatus::NoData),
            count(MetricStatus::Blocked),
            self.inner.unmapped.len(),
            self.inner.findings.len(),
        )
    }
}

/// Register the coverage report class.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyMappingReport>()?;
    Ok(())
}
