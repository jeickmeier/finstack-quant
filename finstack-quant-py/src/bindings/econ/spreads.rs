//! Persistence, stationarity and relative-value study bindings.

use super::input::{model_rows, py_to_serde, vector};
use crate::bindings::dataframe_utils::{integer, real};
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

#[doc = pydoc!("finstack_quant.econ._spreads", "pair_distances")]
#[pyfunction]
pub(super) fn pair_distances(
    py: Python<'_>,
    x: &Bound<'_, PyAny>,
    names: Vec<String>,
) -> PyResult<Vec<Vec<f64>>> {
    let x = model_rows(x, "x", names.len())?;
    py.detach(|| econ::pair_distances(&x, &names))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "least_predictable_basket")]
#[pyfunction]
pub(super) fn least_predictable_basket(
    py: Python<'_>,
    x: &Bound<'_, PyAny>,
    names: Vec<String>,
) -> PyResult<Vec<f64>> {
    let x = model_rows(x, "x", names.len())?;
    py.detach(|| econ::least_predictable_basket(&x, &names))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "basket_spread")]
#[pyfunction]
pub(super) fn basket_spread(
    py: Python<'_>,
    data: &Bound<'_, PyAny>,
    weights: &Bound<'_, PyAny>,
) -> PyResult<Vec<f64>> {
    let weights = vector(weights, "weights")?;
    let data = model_rows(data, "data", weights.len())?;
    py.detach(|| econ::basket_spread(&data, &weights))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "spread_scores")]
#[pyfunction]
pub(super) fn spread_scores(
    py: Python<'_>,
    training: &Bound<'_, PyAny>,
    holdout: &Bound<'_, PyAny>,
) -> PyResult<Vec<f64>> {
    let holdout = vector(holdout, "holdout")?;
    let training = vector(training, "training")?;
    py.detach(|| econ::spread_scores(&training, &holdout))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "rolling_spread_scores")]
#[pyfunction]
pub(super) fn rolling_spread_scores(
    py: Python<'_>,
    y: &Bound<'_, PyAny>,
    #[pyo3(from_py_with = integer)] window: usize,
) -> PyResult<Vec<f64>> {
    let y = vector(y, "y")?;
    py.detach(|| econ::rolling_spread_scores(&y, window))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "band_positions")]
#[pyfunction]
pub(super) fn band_positions(
    py: Python<'_>,
    scores: &Bound<'_, PyAny>,
    #[pyo3(from_py_with = real)] entry: f64,
    #[pyo3(from_py_with = real)] exit: f64,
) -> PyResult<Vec<i8>> {
    let scores = vector(scores, "scores")?;
    py.detach(|| econ::band_positions(&scores, entry, exit))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "constrained_basket")]
#[pyfunction]
pub(super) fn constrained_basket<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::BasketSpec = py_to_serde(py, spec, "BasketSpec")?;
    let x = model_rows(x, "x", spec.names.len())?;
    let result = py
        .detach(|| econ::constrained_basket(&x, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "partial_cointegration")]
#[pyfunction]
pub(super) fn partial_cointegration<'py>(
    py: Python<'py>,
    y: &Bound<'_, PyAny>,
    x: &Bound<'_, PyAny>,
    #[pyo3(from_py_with = integer)] training: usize,
    persistence: &Bound<'_, PyAny>,
    shares: &Bound<'_, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let y = vector(y, "y")?;
    let x = vector(x, "x")?;
    let persistence = vector(persistence, "persistence")?;
    let shares = vector(shares, "shares")?;
    let result = py
        .detach(|| econ::partial_cointegration(&y, &x, training, &persistence, &shares))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "vine_scores")]
#[pyfunction]
pub(super) fn vine_scores<'py>(
    py: Python<'py>,
    x: &Bound<'_, PyAny>,
    names: Vec<String>,
    #[pyo3(from_py_with = integer)] training: usize,
) -> PyResult<Bound<'py, PyAny>> {
    let x = model_rows(x, "x", names.len())?;
    let result = py
        .detach(|| econ::vine_scores(&x, &names, training))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "ou_passage")]
#[pyfunction]
pub(super) fn ou_passage(
    py: Python<'_>,
    #[pyo3(from_py_with = real)] start: f64,
    #[pyo3(from_py_with = real)] target: f64,
    #[pyo3(from_py_with = real)] mean: f64,
    #[pyo3(from_py_with = real)] speed: f64,
    #[pyo3(from_py_with = real)] diffusion: f64,
) -> PyResult<f64> {
    py.detach(|| econ::ou_passage(start, target, mean, speed, diffusion))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "ou_thresholds")]
#[pyfunction]
pub(super) fn ou_thresholds<'py>(
    py: Python<'py>,
    #[pyo3(from_py_with = real)] mean: f64,
    #[pyo3(from_py_with = real)] speed: f64,
    #[pyo3(from_py_with = real)] diffusion: f64,
    #[pyo3(from_py_with = real)] cost: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let result = py
        .detach(|| econ::ou_thresholds(mean, speed, diffusion, cost))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "sparse_basket")]
#[pyfunction]
pub(super) fn sparse_basket<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::SparseSpec = py_to_serde(py, spec, "SparseSpec")?;
    let x = model_rows(x, "x", spec.names.len())?;
    let result = py
        .detach(|| econ::sparse_basket(&x, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "mixed_vine")]
#[pyfunction]
pub(super) fn mixed_vine<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::VineSpec = py_to_serde(py, spec, "VineSpec")?;
    let x = model_rows(x, "x", spec.names.len())?;
    let result = py
        .detach(|| econ::mixed_vine(&x, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "pair_clusters")]
#[pyfunction]
pub(super) fn pair_clusters<'py>(
    py: Python<'py>,
    x: &Bound<'_, PyAny>,
    names: Vec<String>,
    #[pyo3(from_py_with = real)] cutoff: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let x = model_rows(x, "x", names.len())?;
    let result = py
        .detach(|| econ::pair_clusters(&x, &names, cutoff))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._spreads", "kernel_residuals")]
#[pyfunction]
pub(super) fn kernel_residuals(
    py: Python<'_>,
    x: &Bound<'_, PyAny>,
    names: Vec<String>,
    #[pyo3(from_py_with = integer)] training: usize,
    #[pyo3(from_py_with = real)] bandwidth: f64,
    #[pyo3(from_py_with = real)] penalty: f64,
) -> PyResult<Vec<f64>> {
    let x = model_rows(x, "x", names.len())?;
    py.detach(|| econ::kernel_residuals(&x, &names, training, bandwidth, penalty))
        .map_err(core_to_py)
}
