//! Dated signal, return and announcement studies.

use super::input::estimate;
use crate::bindings::pydoc::pydoc;
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.econ._markets", "evaluate_signals")]
#[pyfunction]
pub(super) fn evaluate_signals<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "EvaluateSignalsSpec", econ::evaluate_signals)
}

#[doc = pydoc!("finstack_quant.econ._markets", "signals_table")]
#[pyfunction]
pub(super) fn signals_table(
    py: Python<'_>,
    fit: &Bound<'_, PyAny>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    let fit: econ::EvaluateSignalsFit =
        crate::bindings::json_bridge::py_to_serde(py, fit, "EvaluateSignalsFit")?;
    let table = fit.to_table().map_err(crate::errors::core_to_py)?;
    crate::bindings::core::table::PyArrowTable::from_envelope(&table)
}

#[doc = pydoc!("finstack_quant.econ._markets", "event_study")]
#[pyfunction]
pub(super) fn event_study<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "EventStudySpec", econ::event_study)
}

#[doc = pydoc!("finstack_quant.econ._markets", "predictive")]
#[pyfunction]
pub(super) fn predictive<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PredictiveSpec", econ::predictive)
}

#[doc = pydoc!("finstack_quant.econ._markets", "predictive_table")]
#[pyfunction]
pub(super) fn predictive_table(
    py: Python<'_>,
    fit: &Bound<'_, PyAny>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(py, fit, "PredictiveFit", econ::PredictiveFit::to_table)
}

#[doc = pydoc!("finstack_quant.econ._markets", "event_study_table")]
#[pyfunction]
pub(super) fn event_study_table(
    py: Python<'_>,
    fit: &Bound<'_, PyAny>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(py, fit, "EventStudyFit", econ::EventStudyFit::to_table)
}
