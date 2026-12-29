//! Point-in-time data, borrower forecasting and evaluation adapters.

use super::input::{estimate, py_to_serde};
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
    estimate(py, spec, "SampleSpec", econ::sample)
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "ardl")]
#[pyfunction]
pub(super) fn ardl<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    y: &Bound<'py, PyAny>,
    periods: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::ArdlSpec = py_to_serde(py, spec, "ArdlSpec")?;
    let x = super::input::model_rows(x, "x", spec.names.len())?;
    let y = super::input::opt_vector(y, "y")?;
    let periods = super::input::i32_vector(periods, "periods")?;
    let fit = py
        .detach(|| econ::ardl(&x, &y, &periods, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "predict_ardl")]
#[pyfunction]
pub(super) fn predict_ardl<'py>(
    py: Python<'py>,
    fit: &Bound<'py, PyDict>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let fit: econ::ArdlFit = py_to_serde(py, fit, "ArdlFit")?;
    let spec: econ::ArdlPredictionSpec = py_to_serde(py, spec, "ArdlPredictionSpec")?;
    let prediction = py
        .detach(|| econ::predict_ardl(&fit, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &prediction)
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "nowcast")]
#[pyfunction]
pub(super) fn nowcast<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "NowcastSpec", econ::nowcast)
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "nowcast_table")]
#[pyfunction]
pub(super) fn nowcast_table(
    py: Python<'_>,
    fit: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(py, fit, "NowcastFit", econ::NowcastFit::to_table)
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "conditional_var")]
#[pyfunction]
pub(super) fn conditional_var<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ConditionalVarSpec", econ::conditional_var)
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "releases_as_of")]
#[pyfunction]
pub(super) fn releases_as_of<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ReleasesAsOfSpec", econ::releases_as_of)
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "splice_drivers")]
#[pyfunction]
pub(super) fn splice_drivers<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "DriverSpliceSpec", econ::splice_drivers)
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "combine_forecasts")]
#[pyfunction]
pub(super) fn combine_forecasts<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "CombinationSpec", econ::combine_forecasts)
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "simulate_ardl")]
#[pyfunction]
pub(super) fn simulate_ardl<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ArdlSimulationSpec", econ::simulate_ardl)
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "explain_forecast")]
#[pyfunction]
pub(super) fn explain_forecast<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ExplanationSpec", econ::explain_forecast)
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "evaluate_forecasts")]
#[pyfunction]
pub(super) fn evaluate_forecasts<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ForecastEvaluationSpec", econ::evaluate_forecasts)
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "evaluate_events")]
#[pyfunction]
pub(super) fn evaluate_events<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "EventEvaluationSpec", econ::evaluate_events)
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "conditional_var_table")]
#[pyfunction]
pub(super) fn conditional_var_table(
    py: Python<'_>,
    fit: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(
        py,
        fit,
        "ConditionalVarFit",
        econ::ConditionalVarFit::to_table,
    )
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "ardl_simulation_table")]
#[pyfunction]
pub(super) fn ardl_simulation_table(
    py: Python<'_>,
    simulation: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(
        py,
        simulation,
        "ArdlSimulation",
        econ::ArdlSimulation::to_table,
    )
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "forecast_scores_table")]
#[pyfunction]
pub(super) fn forecast_scores_table(
    py: Python<'_>,
    evaluation: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(
        py,
        evaluation,
        "ForecastEvaluation",
        econ::ForecastEvaluation::to_scores_table,
    )
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "forecast_errors_table")]
#[pyfunction]
pub(super) fn forecast_errors_table(
    py: Python<'_>,
    evaluation: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(
        py,
        evaluation,
        "ForecastEvaluation",
        econ::ForecastEvaluation::to_errors_table,
    )
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "event_reviews_table")]
#[pyfunction]
pub(super) fn event_reviews_table(
    py: Python<'_>,
    evaluation: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(
        py,
        evaluation,
        "EventEvaluation",
        econ::EventEvaluation::to_table,
    )
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "explain_forecast_table")]
#[pyfunction]
pub(super) fn explain_forecast_table(
    py: Python<'_>,
    fit: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(
        py,
        fit,
        "ForecastExplanation",
        econ::ForecastExplanation::to_table,
    )
}
