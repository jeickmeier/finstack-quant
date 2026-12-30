//! Shock responses, mixed-frequency estimation and multivariate forecasts.

use super::input::estimate;
use crate::bindings::pydoc::pydoc;
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.econ._dynamics", "bvar")]
#[pyfunction]
pub(super) fn bvar<'py>(py: Python<'py>, spec: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyAny>> {
    let model = spec
        .get_item("model")?
        .ok_or_else(|| crate::errors::value_error("BvarSpec requires model"))?;
    let input = super::models::var_record(spec, &model, &["x", "actuals"])?;
    estimate(py, &input, "BvarSpec", econ::bvar)
}

#[doc = pydoc!("finstack_quant.econ._dynamics", "dcc")]
#[pyfunction]
pub(super) fn dcc<'py>(py: Python<'py>, spec: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "DccSpec", econ::dcc)
}

#[doc = pydoc!("finstack_quant.econ._dynamics", "dynamic_factor")]
#[pyfunction]
pub(super) fn dynamic_factor<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "DynamicFactorSpec", econ::dynamic_factor)
}

#[doc = pydoc!("finstack_quant.econ._dynamics", "dynamic_regression")]
#[pyfunction]
pub(super) fn dynamic_regression<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "DynamicRegressionSpec", econ::dynamic_regression)
}

#[doc = pydoc!("finstack_quant.econ._dynamics", "ecm")]
#[pyfunction]
pub(super) fn ecm<'py>(py: Python<'py>, spec: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "EcmSpec", econ::ecm)
}

#[doc = pydoc!("finstack_quant.econ._dynamics", "factor_nowcast")]
#[pyfunction]
pub(super) fn factor_nowcast<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "FactorNowcastSpec", econ::factor_nowcast)
}

#[doc = pydoc!("finstack_quant.econ._dynamics", "local_projection")]
#[pyfunction]
pub(super) fn local_projection<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "LocalProjectionSpec", econ::local_projection)
}

#[doc = pydoc!("finstack_quant.econ._dynamics", "news")]
#[pyfunction]
pub(super) fn news<'py>(py: Python<'py>, spec: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "NewsSpec", econ::news)
}

#[doc = pydoc!("finstack_quant.econ._dynamics", "panel_projection")]
#[pyfunction]
pub(super) fn panel_projection<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "PanelProjectionSpec", econ::panel_projection)
}

#[doc = pydoc!("finstack_quant.econ._dynamics", "regime")]
#[pyfunction]
pub(super) fn regime<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<super::results::PyRegimeFit> {
    let spec = super::input::py_to_serde(py, spec, "RegimeSpec")?;
    let inner = py
        .detach(move || econ::regime(&spec))
        .map_err(crate::errors::core_to_py)?;
    Ok(super::results::PyRegimeFit { inner })
}

#[doc = pydoc!("finstack_quant.econ._dynamics", "threshold")]
#[pyfunction]
pub(super) fn threshold<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ThresholdSpec", econ::threshold)
}

#[doc = pydoc!("finstack_quant.econ._dynamics", "vecm")]
#[pyfunction]
pub(super) fn vecm<'py>(py: Python<'py>, spec: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "VecmSpec", econ::vecm)
}

#[doc = pydoc!("finstack_quant.econ._dynamics", "vecm_table")]
#[pyfunction]
pub(super) fn vecm_table(
    py: Python<'_>,
    fit: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(py, fit, "VecmFit", econ::VecmFit::to_table)
}

#[doc = pydoc!("finstack_quant.econ._dynamics", "news_table")]
#[pyfunction]
pub(super) fn news_table(
    py: Python<'_>,
    fit: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(py, fit, "NewsFit", econ::NewsFit::to_table)
}

#[doc = pydoc!("finstack_quant.econ._dynamics", "dynamic_factor_table")]
#[pyfunction]
pub(super) fn dynamic_factor_table(
    py: Python<'_>,
    fit: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(
        py,
        fit,
        "DynamicFactorFit",
        econ::DynamicFactorFit::to_table,
    )
}

#[doc = pydoc!("finstack_quant.econ._dynamics", "dcc_scores_table")]
#[pyfunction]
pub(super) fn dcc_scores_table(
    py: Python<'_>,
    fit: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(py, fit, "DccFit", econ::DccFit::to_scores_table)
}
