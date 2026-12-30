//! Persistence, stationarity and relative-value study bindings.

use super::input::{model_rows, py_to_serde, vector};
use crate::bindings::dataframe_utils::real;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.econ._spreads", "kpss")]
#[pyfunction]
pub(super) fn kpss<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let y = vector(y, "y")?;
    let spec: econ::KpssSpec = py_to_serde(py, spec, "KpssSpec")?;
    let result = py.detach(|| econ::kpss(&y, &spec)).map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "variance_ratio")]
#[pyfunction]
pub(super) fn variance_ratio<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
    horizons: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let y = vector(y, "y")?;
    let horizons = super::input::usize_vector(horizons, "horizons")?;
    let result = py
        .detach(|| econ::variance_ratio(&y, &horizons))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "half_life_interval")]
#[pyfunction]
pub(super) fn half_life_interval<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let y = vector(y, "y")?;
    let spec: econ::HalfLifeSpec = py_to_serde(py, spec, "HalfLifeSpec")?;
    let result = py
        .detach(|| econ::half_life_interval(&y, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "ou_fit")]
#[pyfunction]
pub(super) fn ou_fit<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
    #[pyo3(from_py_with = real)] time_step: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let y = vector(y, "y")?;
    let result = py
        .detach(|| econ::ou_fit(&y, time_step))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "engle_granger")]
#[pyfunction]
pub(super) fn engle_granger<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
    x: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let y = vector(y, "y")?;
    let x = vector(x, "x")?;
    let spec: econ::EngleGrangerSpec = py_to_serde(py, spec, "EngleGrangerSpec")?;
    let result = py
        .detach(|| econ::engle_granger(&y, &x, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "johansen")]
#[pyfunction]
pub(super) fn johansen<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::JohansenSpec = py_to_serde(py, spec, "JohansenSpec")?;
    let x = model_rows(x, "x", spec.names.len())?;
    let result = py
        .detach(|| econ::johansen(&x, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "reversion_report")]
#[pyfunction]
pub(super) fn reversion_report<'py>(
    py: Python<'py>,
    y: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let y = vector(y, "y")?;
    let spec: econ::ReversionSpec = py_to_serde(py, spec, "ReversionSpec")?;
    let result = py
        .detach(|| econ::reversion_report(&y, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "spread_study")]
#[pyfunction]
pub(super) fn spread_study<'py>(
    py: Python<'py>,
    data: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<super::results::PySpreadStudy> {
    let spec: econ::SpreadStudySpec = py_to_serde(py, spec, "SpreadStudySpec")?;
    let data = model_rows(data, "data", spec.names.len())?;
    let result = py
        .detach(|| econ::spread_study(&data, &spec))
        .map_err(core_to_py)?;
    Ok(super::results::PySpreadStudy { inner: result })
}

#[doc = pydoc!("finstack_quant.econ._spreads", "variance_ratio_table")]
#[pyfunction]
pub(super) fn variance_ratio_table(
    py: Python<'_>,
    test: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(
        py,
        test,
        "VarianceRatioTest",
        econ::VarianceRatioTest::to_table,
    )
}

#[doc = pydoc!("finstack_quant.econ._spreads", "reversion_table")]
#[pyfunction]
pub(super) fn reversion_table(
    py: Python<'_>,
    report: &Bound<'_, PyDict>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(
        py,
        report,
        "ReversionReport",
        econ::ReversionReport::to_table,
    )
}
