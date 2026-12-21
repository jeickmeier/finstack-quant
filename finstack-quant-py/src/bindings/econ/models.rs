//! Principal component, time-series, input-output and equilibrium model adapters.

use super::input::{matrix, model_rows, opt_vector, py_to_serde, vector};
use crate::bindings::dataframe_utils::integer;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, value_error};
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.econ._models", "pca")]
#[pyfunction]
pub(super) fn pca<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::PcaSpec = py_to_serde(py, spec, "PcaSpec")?;
    let x = model_rows(x, "x", spec.names.len())?;
    let fit = py.detach(|| econ::pca(&x, &spec)).map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._models", "project_pca")]
#[pyfunction]
pub(super) fn project_pca<'py>(
    py: Python<'py>,
    fit: &Bound<'py, PyDict>,
    x: &Bound<'py, PyAny>,
    names: Vec<String>,
) -> PyResult<Vec<Vec<f64>>> {
    let fit: econ::PcaFit = py_to_serde(py, fit, "PcaFit")?;
    let x = model_rows(x, "x", names.len())?;
    py.detach(|| econ::project_pca(&fit, &x, &names))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.econ._models", "reconstruct_pca")]
#[pyfunction]
pub(super) fn reconstruct_pca<'py>(
    py: Python<'py>,
    fit: &Bound<'py, PyDict>,
    scores: &Bound<'py, PyAny>,
) -> PyResult<Vec<Vec<f64>>> {
    let fit: econ::PcaFit = py_to_serde(py, fit, "PcaFit")?;
    let (scores, _, width) = matrix(scores, "scores")?;
    if width != fit.components {
        return Err(value_error(
            "scores must have one column per retained component",
        ));
    }
    py.detach(|| econ::reconstruct_pca(&fit, &scores))
        .map_err(core_to_py)
}

fn var_inputs(
    x: &Bound<'_, PyAny>,
    spec: &Bound<'_, PyDict>,
) -> PyResult<(Vec<f64>, econ::VarSpec)> {
    let spec: econ::VarSpec = py_to_serde(spec.py(), spec, "VarSpec")?;
    let x = model_rows(x, "x", spec.names.len())?;
    Ok((x, spec))
}

#[doc = pydoc!("finstack_quant.econ._models", "var")]
#[pyfunction]
pub(super) fn var<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let (x, spec) = var_inputs(x, spec)?;
    let fit = py.detach(|| econ::var(&x, &spec)).map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._models", "select_lags")]
#[pyfunction]
pub(super) fn select_lags<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let (x, spec) = var_inputs(x, spec)?;
    let fit = py
        .detach(|| econ::select_lags(&x, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._models", "arima")]
#[pyfunction]
pub(super) fn arima<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::ArimaSpec = py_to_serde(py, spec, "ArimaSpec")?;
    let y = vector(y, "y")?;
    let fit = py.detach(|| econ::arima(&y, &spec)).map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._models", "balance")]
#[pyfunction]
pub(super) fn balance<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::BalanceSpec = py_to_serde(py, spec, "BalanceSpec")?;
    let fit = py.detach(|| econ::balance(&spec)).map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._models", "bellman")]
#[pyfunction]
pub(super) fn bellman<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::BellmanSpec = py_to_serde(py, spec, "BellmanSpec")?;
    let fit = py.detach(|| econ::bellman(&spec)).map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._models", "correlogram")]
#[pyfunction]
pub(super) fn correlogram<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::CorrelogramSpec = py_to_serde(py, spec, "CorrelogramSpec")?;
    let y = vector(y, "y")?;
    let fit = py
        .detach(|| econ::correlogram(&y, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._models", "decompose")]
#[pyfunction]
pub(super) fn decompose<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::DecompositionSpec = py_to_serde(py, spec, "DecompositionSpec")?;
    let fit = py.detach(|| econ::decompose(&spec)).map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._models", "kalman")]
#[pyfunction]
pub(super) fn kalman<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::KalmanSpec = py_to_serde(py, spec, "KalmanSpec")?;
    let y = opt_vector(y, "y")?;
    let fit = py.detach(|| econ::kalman(&y, &spec)).map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._models", "leontief")]
#[pyfunction]
pub(super) fn leontief<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::IoSpec = py_to_serde(py, spec, "IoSpec")?;
    let fit = py.detach(|| econ::leontief(&spec)).map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._models", "equilibrium")]
#[pyfunction]
pub(super) fn equilibrium<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::EconomySpec = py_to_serde(py, spec, "EconomySpec")?;
    let fit = py.detach(|| econ::equilibrium(&spec)).map_err(core_to_py)?;
    serde_to_py(py, &fit)
}

#[doc = pydoc!("finstack_quant.econ._models", "transform")]
#[pyfunction]
pub(super) fn transform(
    py: Python<'_>,
    values: &Bound<'_, PyAny>,
    #[pyo3(from_py_with = integer)] code: u8,
) -> PyResult<Vec<f64>> {
    let values = vector(values, "values")?;
    py.detach(|| econ::transform(&values, code))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.econ._models", "inverse_transform")]
#[pyfunction]
pub(super) fn inverse_transform(
    py: Python<'_>,
    values: &Bound<'_, PyAny>,
    #[pyo3(from_py_with = integer)] code: u8,
    anchors: &Bound<'_, PyAny>,
) -> PyResult<Vec<f64>> {
    let values = vector(values, "values")?;
    let anchors = vector(anchors, "anchors")?;
    py.detach(|| econ::inverse_transform(&values, code, &anchors))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.econ._models", "var_fevd_table")]
#[pyfunction]
pub(super) fn var_fevd_table(
    py: Python<'_>,
    fit: &Bound<'_, PyAny>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(py, fit, "VarFit", econ::VarFit::to_fevd_table)
}

#[doc = pydoc!("finstack_quant.econ._models", "pca_table")]
#[pyfunction]
pub(super) fn pca_table(
    py: Python<'_>,
    fit: &Bound<'_, PyAny>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(py, fit, "PcaFit", econ::PcaFit::to_table)
}

#[doc = pydoc!("finstack_quant.econ._models", "equilibrium_table")]
#[pyfunction]
pub(super) fn equilibrium_table(
    py: Python<'_>,
    fit: &Bound<'_, PyAny>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(py, fit, "EquilibriumFit", econ::EquilibriumFit::to_table)
}

#[doc = pydoc!("finstack_quant.econ._models", "balance_table")]
#[pyfunction]
pub(super) fn balance_table(
    py: Python<'_>,
    fit: &Bound<'_, PyAny>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(py, fit, "BalanceFit", econ::BalanceFit::to_table)
}
