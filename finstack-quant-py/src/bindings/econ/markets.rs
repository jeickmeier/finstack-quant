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
