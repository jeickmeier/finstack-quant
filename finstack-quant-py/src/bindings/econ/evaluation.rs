//! Point-in-time data, borrower forecasting and evaluation adapters.

use super::input::py_to_serde;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.econ._evaluation", "sample")]
#[pyfunction]
pub(super) fn sample<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::SampleSpec = py_to_serde(py, spec, "SampleSpec")?;
    let sample = py.detach(|| econ::sample(&spec)).map_err(core_to_py)?;
    serde_to_py(py, &sample)
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "forecast")]
#[pyfunction]
pub(super) fn forecast<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::QuarterlyForecastSpec = py_to_serde(py, spec, "QuarterlyForecastSpec")?;
    let run = py.detach(|| econ::forecast(&spec)).map_err(core_to_py)?;
    serde_to_py(py, &run)
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "explain_forecast")]
#[pyfunction]
pub(super) fn explain_forecast<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::ExplanationSpec = py_to_serde(py, spec, "ExplanationSpec")?;
    let result = py
        .detach(|| econ::explain_forecast(&spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "evaluate_forecasts")]
#[pyfunction]
pub(super) fn evaluate_forecasts<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::ForecastEvaluationSpec = py_to_serde(py, spec, "ForecastEvaluationSpec")?;
    let result = py
        .detach(|| econ::evaluate_forecasts(&spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "evaluate_events")]
#[pyfunction]
pub(super) fn evaluate_events<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::EventEvaluationSpec = py_to_serde(py, spec, "EventEvaluationSpec")?;
    let result = py
        .detach(|| econ::evaluate_events(&spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}
