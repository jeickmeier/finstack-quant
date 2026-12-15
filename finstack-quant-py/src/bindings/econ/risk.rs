//! Volatility, regime inference and risk forecast evaluation bindings.

use super::input::{py_to_serde, vector};
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.econ._risk", "arch_lm")]
#[pyfunction]
pub(super) fn arch_lm<'py>(
    py: Python<'py>,
    residuals: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let residuals = vector(residuals, "residuals")?;
    let spec: econ::ArchLmSpec = py_to_serde(py, spec, "ArchLmSpec")?;
    let result = py
        .detach(|| econ::arch_lm(&residuals, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._risk", "distribution_fit")]
#[pyfunction]
pub(super) fn distribution_fit<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let y = vector(y, "y")?;
    let spec: econ::DistributionSpec = py_to_serde(py, spec, "DistributionSpec")?;
    let result = py
        .detach(|| econ::distribution_fit(&y, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._risk", "markov_switching")]
#[pyfunction]
pub(super) fn markov_switching<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let y = vector(y, "y")?;
    let result = py
        .detach(|| econ::markov_switching(&y))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._risk", "garch")]
#[pyfunction]
pub(super) fn garch<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let y = vector(y, "y")?;
    let spec: econ::GarchSpec = py_to_serde(py, spec, "GarchSpec")?;
    let result = py.detach(|| econ::garch(&y, &spec)).map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._risk", "volatility_forecast")]
#[pyfunction]
pub(super) fn volatility_forecast<'py>(
    py: Python<'py>,
    fit: &Bound<'py, PyDict>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let fit: econ::GarchFit = py_to_serde(py, fit, "GarchFit")?;
    let spec: econ::VolatilitySpec = py_to_serde(py, spec, "VolatilitySpec")?;
    let result = py
        .detach(|| econ::volatility_forecast(&fit, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._risk", "risk_backtest")]
#[pyfunction]
#[pyo3(signature = (actual, var, es, spec))]
pub(super) fn risk_backtest<'py>(
    py: Python<'py>,
    actual: &Bound<'py, PyAny>,
    var: &Bound<'py, PyAny>,
    es: Option<&Bound<'py, PyAny>>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let actual = vector(actual, "actual")?;
    let var = vector(var, "var")?;
    let es = es.map(|x| vector(x, "es")).transpose()?;
    let spec: econ::RiskSpec = py_to_serde(py, spec, "RiskSpec")?;
    let result = py
        .detach(|| econ::risk_backtest(&actual, &var, es.as_deref(), &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._risk", "risk_replay")]
#[pyfunction]
pub(super) fn risk_replay<'py>(
    py: Python<'py>,
    actual: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let actual = vector(actual, "actual")?;
    let spec: econ::RiskReplaySpec = py_to_serde(py, spec, "RiskReplaySpec")?;
    let result = py
        .detach(|| econ::risk_replay(&actual, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}
