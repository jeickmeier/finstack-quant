//! Python bindings for `finstack_quant_core::math::stats`.

use crate::bindings::dataframe_utils::extract_f64_vec;
use crate::bindings::extract::parse_label;
use finstack_quant_core::math::stats::{self, RealizedVarMethod};
use pyo3::prelude::*;
use pyo3::types::{PyList, PyModule};

use crate::errors::core_to_py;

/// Copy a one-dimensional series while holding the GIL, before detached Rust work.
fn extract_series(data: &Bound<'_, PyAny>) -> PyResult<Vec<f64>> {
    extract_f64_vec(data, "data")
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "OlsResult")]
#[pyclass(
    name = "OlsResult",
    module = "finstack_quant.core.math.stats",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(PartialEq)]
struct PyOlsResult {
    inner: stats::OlsResult,
}

crate::bindings::macros::serde_repr!(PyOlsResult, "OlsResult");
crate::bindings::macros::wire_methods!(
    PyOlsResult,
    stats::OlsResult,
    "OlsResult",
    module = "finstack_quant.core.math.stats"
);
crate::bindings::macros::tabular_methods!(
    PyOlsResult,
    "OlsResult",
    module = "finstack_quant.core.math.stats"
);

impl PyOlsResult {
    fn to_arrow_table(&self) -> PyResult<crate::bindings::core::table::PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        crate::bindings::core::table::PyArrowTable::from_envelope(&table)
    }
}

crate::bindings::macros::py_getters!(PyOlsResult |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "OlsResult.coefficients")]
    coefficients -> Vec<f64> = s.inner.coefficients.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "OlsResult.intercept")]
    intercept -> Option<f64> = s.inner.intercept;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "OlsResult.r_squared")]
    r_squared -> f64 = s.inner.r_squared;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "OlsResult.adj_r_squared")]
    adj_r_squared -> f64 = s.inner.adj_r_squared;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "OlsResult.residual_std_error")]
    residual_std_error -> f64 = s.inner.residual_std_error;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "OlsResult.residuals")]
    residuals -> Vec<f64> = s.inner.residuals.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "OlsResult.n_obs")]
    n_obs -> usize = s.inner.n_obs;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "OlsResult.n_features")]
    n_features -> usize = s.inner.n_features;
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "ols")]
#[pyfunction]
#[pyo3(signature = (x, y, *, add_intercept=true))]
fn ols(
    py: Python<'_>,
    x: &Bound<'_, PyAny>,
    y: &Bound<'_, PyAny>,
    add_intercept: bool,
) -> PyResult<PyOlsResult> {
    let (data, rows, columns) = super::linalg::extract_matrix(x)?;
    let responses = extract_series(y)?;
    py.detach(|| stats::ols(&data, rows, columns, &responses, add_intercept))
        .map(|inner| PyOlsResult { inner })
        .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "mean")]
#[pyfunction]
#[pyo3(text_signature = "(data)")]
fn mean(py: Python<'_>, data: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
    let data = extract_series(data)?;
    py.detach(|| stats::mean(&data))
        .map_err(crate::errors::core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "variance")]
#[pyfunction]
#[pyo3(text_signature = "(data)")]
fn variance(py: Python<'_>, data: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
    let data = extract_series(data)?;
    py.detach(|| stats::variance(&data))
        .map_err(crate::errors::core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "population_variance")]
#[pyfunction]
#[pyo3(text_signature = "(data)")]
fn population_variance(py: Python<'_>, data: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
    let data = extract_series(data)?;
    py.detach(|| stats::population_variance(&data))
        .map_err(crate::errors::core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "mean_var")]
#[pyfunction]
#[pyo3(text_signature = "(data)")]
fn mean_var(py: Python<'_>, data: &Bound<'_, PyAny>) -> PyResult<(Option<f64>, Option<f64>)> {
    let data = extract_series(data)?;
    py.detach(|| stats::mean_var(&data))
        .map_err(crate::errors::core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "std_dev")]
#[pyfunction]
#[pyo3(text_signature = "(data)")]
fn std_dev(py: Python<'_>, data: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
    let data = extract_series(data)?;
    py.detach(|| stats::std_dev(&data))
        .map_err(crate::errors::core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "median")]
#[pyfunction]
#[pyo3(text_signature = "(data)")]
fn median(py: Python<'_>, data: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
    let data = extract_series(data)?;
    py.detach(|| stats::median(&data))
        .map_err(crate::errors::core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "finite_min")]
#[pyfunction]
#[pyo3(text_signature = "(data)")]
fn finite_min(py: Python<'_>, data: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
    let data = extract_series(data)?;
    Ok(py.detach(|| stats::finite_min(&data)))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "finite_max")]
#[pyfunction]
#[pyo3(text_signature = "(data)")]
fn finite_max(py: Python<'_>, data: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
    let data = extract_series(data)?;
    Ok(py.detach(|| stats::finite_max(&data)))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "finite_count")]
#[pyfunction]
#[pyo3(text_signature = "(data)")]
fn finite_count(py: Python<'_>, data: &Bound<'_, PyAny>) -> PyResult<usize> {
    let data = extract_series(data)?;
    Ok(py.detach(|| stats::finite_count(&data)))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "correlation")]
#[pyfunction]
#[pyo3(text_signature = "(x, y)")]
fn correlation(
    py: Python<'_>,
    x: &Bound<'_, PyAny>,
    y: &Bound<'_, PyAny>,
) -> PyResult<Option<f64>> {
    let x = extract_series(x)?;
    let y = extract_series(y)?;
    py.detach(|| stats::correlation(&x, &y))
        .map_err(crate::errors::core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "covariance")]
#[pyfunction]
#[pyo3(text_signature = "(x, y)")]
fn covariance(py: Python<'_>, x: &Bound<'_, PyAny>, y: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
    let x = extract_series(x)?;
    let y = extract_series(y)?;
    py.detach(|| stats::covariance(&x, &y))
        .map_err(crate::errors::core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "quantile")]
#[pyfunction]
#[pyo3(text_signature = "(data, q)")]
fn quantile(py: Python<'_>, data: &Bound<'_, PyAny>, q: f64) -> PyResult<Option<f64>> {
    let mut data = extract_series(data)?;
    py.detach(|| stats::quantile(&mut data, q))
        .map_err(crate::errors::core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "log_returns")]
#[pyfunction]
#[pyo3(text_signature = "(prices)")]
fn log_returns(py: Python<'_>, prices: &Bound<'_, PyAny>) -> PyResult<Vec<f64>> {
    let prices = extract_series(prices)?;
    py.detach(|| stats::log_returns(&prices))
        .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "realized_variance")]
#[pyfunction]
#[pyo3(signature = (prices, annualization_factor=None))]
#[pyo3(text_signature = "(prices, annualization_factor=None)")]
fn realized_variance(
    py: Python<'_>,
    prices: &Bound<'_, PyAny>,
    annualization_factor: Option<f64>,
) -> PyResult<Option<f64>> {
    let prices = extract_series(prices)?;
    py.detach(|| stats::realized_variance(&prices, annualization_factor))
        .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "realized_variance_ohlc")]
#[pyfunction]
#[pyo3(signature = (open, high, low, close, method=None, annualization_factor=None, previous_close=None))]
#[pyo3(
    text_signature = "(open, high, low, close, method=None, annualization_factor=None, previous_close=None)"
)]
fn realized_variance_ohlc(
    open: &Bound<'_, PyAny>,
    high: &Bound<'_, PyAny>,
    low: &Bound<'_, PyAny>,
    close: &Bound<'_, PyAny>,
    method: Option<&str>,
    annualization_factor: Option<f64>,
    previous_close: Option<f64>,
) -> PyResult<Option<f64>> {
    let py = open.py();
    let open = extract_series(open)?;
    let high = extract_series(high)?;
    let low = extract_series(low)?;
    let close = extract_series(close)?;
    let method = method
        .map(|method| parse_label::<RealizedVarMethod>(method, "method"))
        .transpose()?;
    py.detach(|| {
        stats::realized_variance_ohlc(
            &open,
            &high,
            &low,
            &close,
            method,
            annualization_factor,
            previous_close,
        )
    })
    .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "expected_shortfall")]
#[pyfunction]
fn expected_shortfall(py: Python<'_>, data: &Bound<'_, PyAny>, confidence: f64) -> PyResult<f64> {
    let data = extract_series(data)?;
    py.detach(|| stats::expected_shortfall(&data, confidence))
        .map_err(core_to_py)
}

/// Build the `finstack_quant.core.math.stats` submodule.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "stats")?;
    m.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.core.math.stats", "__module__"),
    )?;

    m.add_function(wrap_pyfunction!(correlation, &m)?)?;
    m.add_function(wrap_pyfunction!(covariance, &m)?)?;
    m.add_function(wrap_pyfunction!(expected_shortfall, &m)?)?;
    m.add_function(wrap_pyfunction!(ols, &m)?)?;
    m.add_class::<PyOlsResult>()?;
    m.add_function(wrap_pyfunction!(finite_count, &m)?)?;
    m.add_function(wrap_pyfunction!(finite_max, &m)?)?;
    m.add_function(wrap_pyfunction!(finite_min, &m)?)?;
    m.add_function(wrap_pyfunction!(log_returns, &m)?)?;
    m.add_function(wrap_pyfunction!(mean, &m)?)?;
    m.add_function(wrap_pyfunction!(mean_var, &m)?)?;
    m.add_function(wrap_pyfunction!(median, &m)?)?;
    m.add_function(wrap_pyfunction!(population_variance, &m)?)?;
    m.add_function(wrap_pyfunction!(quantile, &m)?)?;
    m.add_function(wrap_pyfunction!(realized_variance, &m)?)?;
    m.add_function(wrap_pyfunction!(realized_variance_ohlc, &m)?)?;
    m.add_function(wrap_pyfunction!(std_dev, &m)?)?;
    m.add_function(wrap_pyfunction!(variance, &m)?)?;

    let all = PyList::new(
        py,
        [
            "correlation",
            "covariance",
            "expected_shortfall",
            "ols",
            "OlsResult",
            "finite_count",
            "finite_max",
            "finite_min",
            "log_returns",
            "mean",
            "mean_var",
            "median",
            "population_variance",
            "quantile",
            "realized_variance",
            "realized_variance_ohlc",
            "std_dev",
            "variance",
        ],
    )?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;

    Ok(())
}
