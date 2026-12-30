//! Point-in-time data, borrower forecasting and evaluation adapters.

use super::input::{estimate, py_to_serde};
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_repr, tabular_methods, wire_methods,
};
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

#[doc = pydoc!("finstack_quant.econ._evaluation", "ArdlSimulation")]
#[pyclass(name = "ArdlSimulation", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyArdlSimulation {
    inner: econ::ArdlSimulation,
}

serde_repr!(PyArdlSimulation, "ArdlSimulation");
wire_methods!(
    PyArdlSimulation,
    econ::ArdlSimulation,
    "ArdlSimulation",
    module = "finstack_quant.econ._evaluation"
);
py_getters!(PyArdlSimulation("ArdlSimulation", module = "finstack_quant.econ._evaluation") |s| {
    steps -> Vec<PyArdlSimulationStep> = s.inner.steps.iter().cloned().map(|inner| PyArdlSimulationStep { inner }).collect();
    residual_dependence -> Option<PyResidualDependence> = s.inner.residual_dependence.map(|inner| PyResidualDependence { inner });
});
plot_accessor!(
    PyArdlSimulation,
    "ArdlSimulation",
    module = "finstack_quant.econ._evaluation"
);
tabular_methods!(
    PyArdlSimulation,
    "ArdlSimulation",
    module = "finstack_quant.econ._evaluation",
    table = to_table
);

#[doc = pydoc!("finstack_quant.econ._evaluation", "ArdlSimulationStep")]
#[pyclass(
    name = "ArdlSimulationStep",
    module = "finstack_quant.econ",
    frozen,
    eq
)]
#[derive(PartialEq)]
pub(super) struct PyArdlSimulationStep {
    inner: econ::ArdlSimulationStep,
}

serde_repr!(PyArdlSimulationStep, "ArdlSimulationStep");
wire_methods!(
    PyArdlSimulationStep,
    econ::ArdlSimulationStep,
    "ArdlSimulationStep",
    module = "finstack_quant.econ._evaluation"
);
py_getters!(PyArdlSimulationStep("ArdlSimulationStep", module = "finstack_quant.econ._evaluation") |s| {
    period -> i32 = s.inner.period;
    p10 -> Option<f64> = s.inner.p10;
    p50 -> Option<f64> = s.inner.p50;
    p90 -> Option<f64> = s.inner.p90;
    distribution -> PyPredictiveDistribution = PyPredictiveDistribution { inner: s.inner.distribution.clone() };
});

#[doc = pydoc!("finstack_quant.econ._evaluation", "PredictiveDistribution")]
#[pyclass(
    name = "PredictiveDistribution",
    module = "finstack_quant.econ",
    frozen,
    eq
)]
#[derive(PartialEq)]
pub(super) struct PyPredictiveDistribution {
    inner: econ::PredictiveDistribution,
}

serde_repr!(PyPredictiveDistribution, "PredictiveDistribution");
wire_methods!(
    PyPredictiveDistribution,
    econ::PredictiveDistribution,
    "PredictiveDistribution",
    module = "finstack_quant.econ._evaluation"
);
py_getters!(PyPredictiveDistribution("PredictiveDistribution", module = "finstack_quant.econ._evaluation") |s| {
    negative_frequency -> Option<f64> = s.inner.negative_frequency;
    seed -> Option<u32> = s.inner.seed;
    replications -> usize = s.inner.replications;
    successful -> usize = s.inner.successful;
    blocks -> usize = s.inner.blocks;
    failures -> std::collections::BTreeMap<String, usize> = s.inner.failures.clone();
    draws -> Option<Vec<f64>> = s.inner.draws.clone();
});

#[doc = pydoc!("finstack_quant.econ._evaluation", "ResidualDependence")]
#[pyclass(
    name = "ResidualDependence",
    module = "finstack_quant.econ",
    frozen,
    eq
)]
#[derive(PartialEq)]
pub(super) struct PyResidualDependence {
    inner: econ::ResidualDependence,
}

serde_repr!(PyResidualDependence, "ResidualDependence");
wire_methods!(
    PyResidualDependence,
    econ::ResidualDependence,
    "ResidualDependence",
    module = "finstack_quant.econ._evaluation"
);
py_getters!(PyResidualDependence("ResidualDependence", module = "finstack_quant.econ._evaluation") |s| {
    n_obs -> usize = s.inner.n_obs;
    pairs -> usize = s.inner.pairs;
    max_absolute_correlation -> Option<f64> = s.inner.max_absolute_correlation;
});

#[doc = pydoc!("finstack_quant.econ._evaluation", "simulate_ardl")]
#[pyfunction]
pub(super) fn simulate_ardl(
    py: Python<'_>,
    spec: &Bound<'_, PyDict>,
) -> PyResult<PyArdlSimulation> {
    let spec = py_to_serde(py, spec, "ArdlSimulationSpec")?;
    let inner = py
        .detach(move || econ::simulate_ardl(&spec))
        .map_err(core_to_py)?;
    Ok(PyArdlSimulation { inner })
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "explain_forecast")]
#[pyfunction]
pub(super) fn explain_forecast<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<super::results::PyForecastExplanation> {
    let spec = super::input::py_to_serde(py, spec, "ExplanationSpec")?;
    let inner = py
        .detach(move || econ::explain_forecast(&spec))
        .map_err(crate::errors::core_to_py)?;
    Ok(super::results::PyForecastExplanation { inner })
}

#[doc = pydoc!("finstack_quant.econ._evaluation", "evaluate_forecasts")]
#[pyfunction]
pub(super) fn evaluate_forecasts<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<super::results::PyForecastEvaluation> {
    let spec = super::input::py_to_serde(py, spec, "ForecastEvaluationSpec")?;
    let inner = py
        .detach(move || econ::evaluate_forecasts(&spec))
        .map_err(crate::errors::core_to_py)?;
    Ok(super::results::PyForecastEvaluation { inner })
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
