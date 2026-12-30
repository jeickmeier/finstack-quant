//! Shared sample preparation, numerical diagnostics, replication and reporting.

use super::input::{estimate, py_to_serde, table};
use crate::bindings::macros::{plot_accessor, serde_getters, serde_repr, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.econ._shared", "ExhibitFit")]
#[pyclass(name = "ExhibitFit", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyExhibitFit {
    pub(super) inner: econ::ExhibitFit,
}

serde_repr!(PyExhibitFit, "ExhibitFit");
wire_methods!(
    PyExhibitFit,
    econ::ExhibitFit,
    "ExhibitFit",
    module = "finstack_quant.econ._shared",
    validate
);
serde_getters!(
    PyExhibitFit("ExhibitFit", module = "finstack_quant.econ._shared") | s | {
        model = &s.inner.model;
        panels = &s.inner.panels;
        shared_x = &s.inner.shared_x;
        shared_y = &s.inner.shared_y;
        source = &s.inner.source;
        title = &s.inner.title;
        view = &s.inner.view;
        x_label = &s.inner.x_label;
        x_unit = &s.inner.x_unit;
    }
);
plot_accessor!(
    PyExhibitFit,
    "ExhibitFit",
    module = "finstack_quant.econ._shared"
);

#[doc = pydoc!("finstack_quant.econ._shared", "bounded_regression")]
#[pyfunction]
pub(super) fn bounded_regression<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "BoundedRegressionSpec", econ::bounded_regression)
}

#[doc = pydoc!("finstack_quant.econ._shared", "citations")]
#[pyfunction]
pub(super) fn citations<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "CitationSpec", econ::citations)
}

#[doc = pydoc!("finstack_quant.econ._shared", "dataset")]
#[pyfunction]
pub(super) fn dataset<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "DatasetSpec", econ::dataset)
}

#[doc = pydoc!("finstack_quant.econ._shared", "exhibit")]
#[pyfunction]
pub(super) fn exhibit(py: Python<'_>, spec: &Bound<'_, PyDict>) -> PyResult<PyExhibitFit> {
    let spec: econ::ExhibitSpec = py_to_serde(py, spec, "ExhibitSpec")?;
    let inner = py.detach(|| econ::exhibit(&spec)).map_err(core_to_py)?;
    Ok(PyExhibitFit { inner })
}

#[doc = pydoc!("finstack_quant.econ._shared", "expectation")]
#[pyfunction]
pub(super) fn expectation<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ExpectationSpec", econ::expectation)
}

#[doc = pydoc!("finstack_quant.econ._shared", "generate_batch")]
#[pyfunction]
pub(super) fn generate_batch<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "GeneratorBatchSpec", econ::generate_batch)
}

#[doc = pydoc!("finstack_quant.econ._shared", "generate_sample")]
#[pyfunction]
pub(super) fn generate_sample<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "GeneratorSpec", econ::generate_sample)
}

#[doc = pydoc!("finstack_quant.econ._shared", "matrix_diagnostics")]
#[pyfunction]
pub(super) fn matrix_diagnostics<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "MatrixDiagnosticsSpec", econ::matrix_diagnostics)
}

#[doc = pydoc!("finstack_quant.econ._shared", "prepare_sample")]
#[pyfunction]
pub(super) fn prepare_sample<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PreparationSpec", econ::prepare_sample)
}

#[doc = pydoc!("finstack_quant.econ._shared", "prepared_table")]
#[pyfunction]
pub(super) fn prepared_table(
    py: Python<'_>,
    fit: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    table(py, fit, "PreparationFit", econ::prepared_table)
}

#[doc = pydoc!("finstack_quant.econ._shared", "report")]
#[pyfunction]
pub(super) fn report<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ReportSpec", econ::report)
}

#[doc = pydoc!("finstack_quant.econ._shared", "report_prediction_table")]
#[pyfunction]
pub(super) fn report_prediction_table(
    py: Python<'_>,
    fit: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    table(py, fit, "ReportFit", econ::ReportFit::to_prediction_table)
}

#[doc = pydoc!("finstack_quant.econ._shared", "report_table")]
#[pyfunction]
pub(super) fn report_table(
    py: Python<'_>,
    fit: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    table(py, fit, "ReportFit", econ::ReportFit::to_table)
}

#[doc = pydoc!("finstack_quant.econ._shared", "restore_sample")]
#[pyfunction]
pub(super) fn restore_sample<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "RestorationSpec", econ::restore_sample)
}

#[doc = pydoc!("finstack_quant.econ._shared", "study_archive")]
#[pyfunction]
pub(super) fn study_archive<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "StudyArchiveSpec", econ::study_archive)
}
